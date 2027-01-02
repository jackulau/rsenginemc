use std::collections::{BTreeMap, BTreeSet};

use crate::fast_hash::{fast_map, fast_set, DenseGrid3D, FastMap, FastSet};
use crate::mechanics::{get_block, FastCell, FC_ENV_CHECK_MASK};
use crate::storage::{default_max_stack, sync_block_from_inventory, Inventory};
use crate::types::*;
use crate::versions::{MinecraftVersion, VersionRules};
use crate::world_logic::{
    compute_light_grid_with_water_opacity, crop_growth_speed, is_farmland_hydrated,
    is_spawnable_surface, sky_darken_for_time, Dimension, Precipitation, Weather,
    WorldEnvironment,
};

#[inline(always)]
pub(crate) fn note_dirty_opt(
    dirty: &mut Option<&mut FastMap<Pos, Option<Block>>>,
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
) {
    if let Some(d) = dirty.as_deref_mut() {
        d.entry(pos).or_insert_with(|| blocks.get(&pos).cloned());
    }
}

#[inline(always)]
pub(crate) fn is_wl_at(blk: &Block, pos: Pos, waterlogged: &BTreeSet<Pos>) -> bool {
    blk.is_waterlogged() || (!waterlogged.is_empty() && waterlogged.contains(&pos))
}

#[inline(always)]
pub(crate) fn is_water_at(blk: &Block, pos: Pos, waterlogged: &BTreeSet<Pos>) -> bool {
    blk.is_water() || (!waterlogged.is_empty() && waterlogged.contains(&pos))
}

/// Pre-cached slices passed from `Simulator` into `physics.rs` so mob AI & waterlogging never scan `blocks.iter()`.
#[derive(Clone, Copy)]
pub struct PhysicsCaches<'a> {
    pub flowers: &'a [Pos],
    pub beehives: &'a [Pos],
    pub turtle_eggs: &'a [Pos],
    pub waterlogged: &'a BTreeSet<Pos>,
    pub fast_grid: Option<&'a DenseGrid3D<FastCell>>,
    pub hoppers_eligible_suck: &'a [Pos],
}

/// Vibration frequencies matching vanilla Minecraft Java 1.20–1.21.11 `VibrationSystem.VIBRATION_FREQUENCY_FOR_EVENT`.
pub const VIB_STEP: u8 = 1;
pub const VIB_PROJECTILE_LAND: u8 = 2;
pub const VIB_PROJECTILE_SHOOT: u8 = 3;
pub const VIB_EQUIP: u8 = 5;
pub const VIB_SHEAR: u8 = 6;
pub const VIB_ENTITY_DAMAGE: u8 = 7;
pub const VIB_DEACTIVATE: u8 = 9; // block_deactivate, block_close, piston retract
pub const VIB_PISTON_RETRACT: u8 = 9;
pub const VIB_NOTE_BLOCK: u8 = 10; // note_block_play (1.20+ freq 10!)
pub const VIB_ACTIVATE: u8 = 10; // lever, button, door, trapdoor, fence gate, block_activate
pub const VIB_PISTON: u8 = 10; // piston extend (block_activate)
pub const VIB_BLOCK_CHANGE: u8 = 11; // lectern, composter, cauldron, chiseled bookshelf, bell
pub const VIB_BLOCK_DESTROY: u8 = 12; // block_destroy, fluid_pickup
pub const VIB_BLOCK_PLACE: u8 = 13; // block_place, fluid_place
pub const VIB_ENTITY_PLACE: u8 = 13; // entity_place (spawner, armor stand, boat, minecart)
pub const VIB_TELEPORT: u8 = 14; // teleport (ender pearl, chorus fruit, enderman)
pub const VIB_EXPLOSION: u8 = 15;

/// Vanilla `#minecraft:dampenable_vibrations`: wool/carpet beneath source ONLY silences step/landing vibrations!
#[inline(always)]
pub const fn is_dampenable_vibration(freq: u8) -> bool {
    matches!(freq, VIB_STEP | VIB_PROJECTILE_LAND)
}

#[derive(Debug, Clone)]
pub struct ExplosionRecord {
    pub gt: u64,
    pub pos: [f64; 3],
    pub blocks_destroyed: usize,
    pub destroyed_positions: Vec<Pos>,
    pub entities_pushed: usize,
}

#[derive(Debug, Clone)]
pub struct WaterFloodRecord {
    pub gt: u64,
    pub pos: Pos,
    pub destroyed_kind: String,
}

/// Exact 3D Amanatides–Woo Voxel DDA (`BlockGetter.traverseBlocks`) for Wool occlusion between `a` and `b`!
/// Eliminates fixed-step diagonal corner tunneling through 1-block Wool baffles!
pub fn is_wool_occluded(blocks: &BTreeMap<Pos, Block>, a: [f64; 3], b: [f64; 3]) -> bool {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    if dx * dx + dy * dy + dz * dz < 1e-8 {
        return false;
    }
    let start_pos = Pos::new(a[0].floor() as i32, a[1].floor() as i32, a[2].floor() as i32);
    let end_pos = Pos::new(b[0].floor() as i32, b[1].floor() as i32, b[2].floor() as i32);
    let mut x = start_pos.x;
    let mut y = start_pos.y;
    let mut z = start_pos.z;

    let step_x = if dx > 0.0 { 1 } else if dx < 0.0 { -1 } else { 0 };
    let step_y = if dy > 0.0 { 1 } else if dy < 0.0 { -1 } else { 0 };
    let step_z = if dz > 0.0 { 1 } else if dz < 0.0 { -1 } else { 0 };

    let t_delta_x = if step_x != 0 { (1.0 / dx).abs() } else { f64::INFINITY };
    let t_delta_y = if step_y != 0 { (1.0 / dy).abs() } else { f64::INFINITY };
    let t_delta_z = if step_z != 0 { (1.0 / dz).abs() } else { f64::INFINITY };

    let mut t_max_x = if step_x > 0 {
        ((x as f64 + 1.0) - a[0]) / dx
    } else if step_x < 0 {
        (x as f64 - a[0]) / dx
    } else {
        f64::INFINITY
    };
    let mut t_max_y = if step_y > 0 {
        ((y as f64 + 1.0) - a[1]) / dy
    } else if step_y < 0 {
        (y as f64 - a[1]) / dy
    } else {
        f64::INFINITY
    };
    let mut t_max_z = if step_z > 0 {
        ((z as f64 + 1.0) - a[2]) / dz
    } else if step_z < 0 {
        (z as f64 - a[2]) / dz
    } else {
        f64::INFINITY
    };

    for _ in 0..256 {
        let t_next = t_max_x.min(t_max_y).min(t_max_z);
        if t_next > 1.0 + 1e-9 {
            break;
        }
        const EPS: f64 = 1e-7;
        let tie_x = (t_max_x - t_next).abs() <= EPS && step_x != 0;
        let tie_y = (t_max_y - t_next).abs() <= EPS && step_y != 0;
        let tie_z = (t_max_z - t_next).abs() <= EPS && step_z != 0;
        if (tie_x as u8 + tie_y as u8 + tie_z as u8) >= 2 {
            if tie_x {
                let p = Pos::new(x + step_x, y, z);
                if p != start_pos && p != end_pos && get_block(blocks, p).is_wool() {
                    return true;
                }
            }
            if tie_y {
                let p = Pos::new(x, y + step_y, z);
                if p != start_pos && p != end_pos && get_block(blocks, p).is_wool() {
                    return true;
                }
            }
            if tie_z {
                let p = Pos::new(x, y, z + step_z);
                if p != start_pos && p != end_pos && get_block(blocks, p).is_wool() {
                    return true;
                }
            }
        }
        if t_max_x <= t_max_y && t_max_x <= t_max_z {
            x += step_x;
            t_max_x += t_delta_x;
        } else if t_max_y <= t_max_z {
            y += step_y;
            t_max_y += t_delta_y;
        } else {
            z += step_z;
            t_max_z += t_delta_z;
        }
        let p = Pos::new(x, y, z);
        if p == end_pos {
            break;
        }
        if p != start_pos && get_block(blocks, p).is_wool() {
            return true;
        }
    }
    false
}

/// Exact 3D Amanatides–Woo Voxel DDA + slab-test line-of-sight check for explosion exposure (`Explosion.getSeenPercent`):
/// checks every voxel traversed along `[a -> b]` against the block's exact local collision AABB!
pub fn has_blast_los(blocks: &BTreeMap<Pos, Block>, a: [f64; 3], b: [f64; 3]) -> bool {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    if dx * dx + dy * dy + dz * dz < 1e-6 {
        return true;
    }
    let start_p = Pos::new(a[0].floor() as i32, a[1].floor() as i32, a[2].floor() as i32);
    let end_p = Pos::new(b[0].floor() as i32, b[1].floor() as i32, b[2].floor() as i32);
    let mut x = start_p.x;
    let mut y = start_p.y;
    let mut z = start_p.z;

    let step_x = if dx > 0.0 { 1 } else if dx < 0.0 { -1 } else { 0 };
    let step_y = if dy > 0.0 { 1 } else if dy < 0.0 { -1 } else { 0 };
    let step_z = if dz > 0.0 { 1 } else if dz < 0.0 { -1 } else { 0 };

    let inv_dx = if step_x != 0 { 1.0 / dx } else { f64::INFINITY };
    let inv_dy = if step_y != 0 { 1.0 / dy } else { f64::INFINITY };
    let inv_dz = if step_z != 0 { 1.0 / dz } else { f64::INFINITY };

    let t_delta_x = inv_dx.abs();
    let t_delta_y = inv_dy.abs();
    let t_delta_z = inv_dz.abs();

    let mut t_max_x = if step_x > 0 {
        ((x as f64 + 1.0) - a[0]) * inv_dx
    } else if step_x < 0 {
        (x as f64 - a[0]) * inv_dx
    } else {
        f64::INFINITY
    };
    let mut t_max_y = if step_y > 0 {
        ((y as f64 + 1.0) - a[1]) * inv_dy
    } else if step_y < 0 {
        (y as f64 - a[1]) * inv_dy
    } else {
        f64::INFINITY
    };
    let mut t_max_z = if step_z > 0 {
        ((z as f64 + 1.0) - a[2]) * inv_dz
    } else if step_z < 0 {
        (z as f64 - a[2]) * inv_dz
    } else {
        f64::INFINITY
    };

    #[inline]
    fn ray_hits_aabb(a: [f64; 3], d: [f64; 3], p: Pos, bmin: [f64; 3], bmax: [f64; 3]) -> bool {
        let mut tmin = 0.0_f64;
        let mut tmax = 1.0_f64;
        let coords = [p.x as f64, p.y as f64, p.z as f64];
        for axis in 0..3 {
            // Exact AABB slab test with tiny outward seam guard (1e-7) so stacked/adjacent solid blocks NEVER leak at integer seams!
            let lo = coords[axis] + bmin[axis] - 1e-7;
            let hi = coords[axis] + bmax[axis] + 1e-7;
            if d[axis].abs() < 1e-12 {
                if a[axis] < lo || a[axis] > hi {
                    return false;
                }
            } else {
                let mut t0 = (lo - a[axis]) / d[axis];
                let mut t1 = (hi - a[axis]) / d[axis];
                if t0 > t1 {
                    std::mem::swap(&mut t0, &mut t1);
                }
                tmin = tmin.max(t0);
                tmax = tmax.min(t1);
                if tmax < tmin {
                    return false;
                }
            }
        }
        tmax > 1e-5 && tmin < 1.0 - 1e-5
    }

    let dvec = [dx, dy, dz];
    for _ in 0..256 {
        let t_next = t_max_x.min(t_max_y).min(t_max_z);
        if t_next > 1.0 + 1e-9 {
            break;
        }
        const EPS: f64 = 1e-7;
        let tie_x = (t_max_x - t_next).abs() <= EPS && step_x != 0;
        let tie_y = (t_max_y - t_next).abs() <= EPS && step_y != 0;
        let tie_z = (t_max_z - t_next).abs() <= EPS && step_z != 0;
        if (tie_x as u8 + tie_y as u8 + tie_z as u8) >= 2 {
            for (cond, cp) in [
                (tie_x, Pos::new(x + step_x, y, z)),
                (tie_y, Pos::new(x, y + step_y, z)),
                (tie_z, Pos::new(x, y, z + step_z)),
            ] {
                if cond && cp != start_p {
                    if let Some((bmin, bmax)) = get_block(blocks, cp).collision_aabb_in(blocks, cp) {
                        if ray_hits_aabb(a, dvec, cp, bmin, bmax) {
                            return false;
                        }
                    }
                }
            }
        }
        if t_max_x <= t_max_y && t_max_x <= t_max_z {
            x += step_x;
            t_max_x += t_delta_x;
        } else if t_max_y <= t_max_z {
            y += step_y;
            t_max_y += t_delta_y;
        } else {
            z += step_z;
            t_max_z += t_delta_z;
        }
        let p = Pos::new(x, y, z);
        if p == start_p {
            continue;
        }
        let blk = get_block(blocks, p);
        if let Some((bmin, bmax)) = blk.collision_aabb_in(blocks, p) {
            if ray_hits_aabb(a, dvec, p, bmin, bmax) {
                return false;
            }
        }
        if p == end_p {
            break;
        }
    }
    true
}

/// Wave 14 Gap #1: Spawn `2..=3` `resin_clump` blocks on open air faces adjacent to `pale_oak_log`/`pale_oak_wood`
/// within 2 blocks of a `creaking_heart` whenever its linked invulnerable Creaking is hit!
pub fn spawn_creaking_resin_near_heart(
    heart_pos: Pos,
    blocks: &mut BTreeMap<Pos, Block>,
    rng_state: &mut u64,
    changed: &mut Vec<Pos>,
    dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
) -> usize {
    let mut cands: Vec<Pos> = Vec::new();
    for dy in -2..=2 {
        for dz in -2..=2 {
            for dx in -2..=2 {
                let lp = heart_pos.add(dx, dy, dz);
                let is_pale_log = matches!(
                    get_block(blocks, lp),
                    Block::Custom { id, .. }
                        if matches!(
                            id.as_str(),
                            "pale_oak_log" | "stripped_pale_oak_log" | "pale_oak_wood" | "stripped_pale_oak_wood"
                        )
                );
                if !is_pale_log {
                    continue;
                }
                for d in Dir::ALL {
                    let ap = lp.offset(d);
                    if get_block(blocks, ap).is_air() && !cands.contains(&ap) {
                        cands.push(ap);
                    }
                }
            }
        }
    }
    if cands.is_empty() {
        return 0;
    }
    let want = 2 + (splitmix64(rng_state) % 2) as usize;
    let mut placed = 0usize;
    for ap in cands.into_iter().take(want) {
        note_dirty_opt(dirty_orig, blocks, ap);
        blocks.insert(ap, Block::custom("resin_clump", BTreeMap::new()));
        changed.push(ap);
        placed += 1;
    }
    placed
}

/// Exact Mojang `Explosion.getSeenPercent(Vec3, Entity)`: samples an AABB grid across the entity's
/// bounding box to compute fractional blast exposure `[0.0 ..= 1.0]` (handles partial slab/wall cover!).
pub fn blast_exposure_fraction(blocks: &BTreeMap<Pos, Block>, center: [f64; 3], ent: &Entity) -> f64 {
    let hw = ent.half_width();
    let w = (hw * 2.0).max(0.1);
    let h = ent.height().max(0.1);
    let dx = 1.0 / (w * 2.0 + 1.0);
    let dy = 1.0 / (h * 2.0 + 1.0);
    let dz = 1.0 / (w * 2.0 + 1.0);
    let x_off = (1.0 - (1.0 / dx).floor() * dx) * 0.5;
    let z_off = (1.0 - (1.0 / dz).floor() * dz) * 0.5;
    if dx < 0.0 || dy < 0.0 || dz < 0.0 {
        return 0.0;
    }
    let min_x = ent.pos[0] - hw;
    let min_y = ent.pos[1];
    let min_z = ent.pos[2] - hw;
    let mut visible = 0u32;
    let mut total = 0u32;
    let mut fx = 0.0_f64;
    while fx <= 1.0001 {
        let mut fy = 0.0_f64;
        while fy <= 1.0001 {
            let mut fz = 0.0_f64;
            while fz <= 1.0001 {
                let sx = min_x + fx * w + x_off;
                let sy = min_y + fy * h;
                let sz = min_z + fz * w + z_off;
                if has_blast_los(blocks, center, [sx, sy, sz]) {
                    visible += 1;
                }
                total += 1;
                fz += dz;
            }
            fy += dy;
        }
        fx += dx;
    }
    if total == 0 {
        0.0
    } else {
        (visible as f64) / (total as f64)
    }
}

/// The falling kind of a block that drops when nothing holds it: sand, gravel, concrete powder, anvils,
/// the dragon egg and hanging pointed dripstone.
pub fn gravity_kind_of(b: &Block) -> Option<GravityKind> {
    match b {
        Block::Falling { kind } => Some(*kind),
        Block::Custom { id, props, .. } => match id.as_str() {
            "pointed_dripstone" if props.get("vertical_direction").map(String::as_str) == Some("down") => {
                Some(GravityKind::PointedDripstone)
            }
            "dragon_egg" => Some(GravityKind::DragonEgg),
            "anvil" | "chipped_anvil" | "damaged_anvil" => GravityKind::from_str(id),
            s if s.ends_with("_concrete_powder") => GravityKind::from_str(id),
            _ => None,
        },
        _ => None,
    }
}

/// Ticks between the block update and the fall (vanilla `getDelayAfterPlace`).
pub const fn gravity_delay(kind: GravityKind) -> u64 {
    match kind {
        GravityKind::DragonEgg => 5,
        _ => 2,
    }
}

/// True when nothing holds the block. Torches, dust and rails do hold sand, as in the game.
pub fn gravity_unsupported(blocks: &BTreeMap<Pos, Block>, pos: Pos, kind: GravityKind) -> bool {
    if kind != GravityKind::PointedDripstone {
        return get_block(blocks, pos.offset(Dir::Down)).is_replaceable_by_falling();
    }
    let above = get_block(blocks, pos.offset(Dir::Up));
    !above.is_collidable()
        && !matches!(
            above,
            Block::Custom { id, props, .. }
                if id == "pointed_dripstone"
                    && props.get("vertical_direction").map(String::as_str) == Some("down")
        )
}

/// Harden `ConcretePowder` touching water and list every unsupported gravity block.
pub fn scan_gravity_and_concrete(
    blocks: &mut BTreeMap<Pos, Block>,
    waterlogged: &BTreeSet<Pos>,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> (Vec<Pos>, Vec<Pos>) {
    let gravity: Vec<(Pos, GravityKind)> = blocks
        .iter()
        .filter_map(|(&p, b)| gravity_kind_of(b).map(|k| (p, k)))
        .collect();
    let mut hardened = Vec::new();
    let mut unsupported = Vec::new();
    for (pos, kind) in gravity {
        if let GravityKind::ConcretePowder(col) = kind {
            // Every side except the one below counts (vanilla `touchesLiquid`).
            let wet = [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up].iter().any(|&d| {
                let np = pos.offset(d);
                is_water_at(get_block(blocks, np), np, waterlogged)
            });
            if wet {
                note_dirty_opt(&mut dirty_orig, blocks, pos);
                blocks.insert(pos, Block::Solid { material: Material::Concrete(col) });
                hardened.push(pos);
                continue;
            }
        }
        if gravity_unsupported(blocks, pos, kind) {
            unsupported.push(pos);
        }
    }
    (hardened, unsupported)
}

/// Highest speed a classic minecart keeps while each step stays at 0.4 blocks.
const CART_MAX_KEPT_SPEED: f64 = 2.0;

/// Start velocity of TNT lit by anything: up 0.2, and sideways 0.02 at a random angle.
pub fn primed_tnt_velocity(seed: u64, id: u32) -> [f64; 3] {
    let mut s = seed ^ (id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let angle = (splitmix64(&mut s) >> 11) as f64 / (1u64 << 53) as f64 * std::f64::consts::TAU;
    [-crate::detmath::sin(angle) * 0.02, 0.2, -crate::detmath::cos(angle) * 0.02]
}

/// Update Bubble Columns above SoulSand / MagmaBlock inside water stacks (1.13+).
pub fn update_bubble_columns(blocks: &mut BTreeMap<Pos, Block>, rules: VersionRules) -> Vec<Pos> {
    update_bubble_columns_dirty(blocks, rules, None)
}

pub fn update_bubble_columns_dirty(
    blocks: &mut BTreeMap<Pos, Block>,
    rules: VersionRules,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> Vec<Pos> {
    if !rules.has_bubble_columns {
        return Vec::new();
    }
    let mut changed = Vec::new();
    let mut active_bubble_cols: FastSet<Pos> = fast_set();

    // Find all SoulSand / MagmaBlock bases (both typed Solid and Custom variants!)
    let bases: Vec<(Pos, bool)> = blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Solid {
                material: Material::SoulSand,
            } => Some((p, true)),
            Block::Solid {
                material: Material::MagmaBlock,
            } => Some((p, false)),
            Block::Custom { id, .. } if id == "soul_sand" => Some((p, true)),
            Block::Custom { id, .. } if id == "magma_block" => Some((p, false)),
            _ => None,
        })
        .collect();

    for (base, upward) in bases {
        let mut cur = base.offset(Dir::Up);
        for _ in 0..64 {
            match get_block(blocks, cur) {
                Block::Fluid {
                    kind: FluidKind::Water,
                    level: 0,
                } => {
                    note_dirty_opt(&mut dirty_orig, blocks, cur);
                    blocks.insert(cur, Block::BubbleColumn { upward });
                    active_bubble_cols.insert(cur);
                    changed.push(cur);
                    cur = cur.offset(Dir::Up);
                }
                Block::BubbleColumn { upward: u2 } => {
                    active_bubble_cols.insert(cur);
                    if *u2 != upward {
                        note_dirty_opt(&mut dirty_orig, blocks, cur);
                        blocks.insert(cur, Block::BubbleColumn { upward });
                        changed.push(cur);
                    }
                    cur = cur.offset(Dir::Up);
                }
                _ => break,
            }
        }
    }

    // Revert any orphaned BubbleColumn (when SoulSand/Magma was pushed away!) back to Water source!
    let orphans: Vec<Pos> = blocks
        .iter()
        .filter_map(|(&p, b)| {
            if matches!(b, Block::BubbleColumn { .. }) && !active_bubble_cols.contains(&p) {
                Some(p)
            } else {
                None
            }
        })
        .collect();
    for p in orphans {
        note_dirty_opt(&mut dirty_orig, blocks, p);
        blocks.insert(
            p,
            Block::Fluid {
                kind: FluidKind::Water,
                level: 0,
            },
        );
        changed.push(p);
    }

    changed
}

/// Resolve Mojang Java 1.21.4 fluid & block mixing rules:
/// - Lava flowing DOWN onto Water -> replaces the Water cell (`lpos.Down`) with `Stone`
/// - Water adjacent on Up/N/E/S/W of Lava -> replaces `lpos` with `Obsidian` (source) or `Cobblestone` (flowing)
/// - Lava over `soul_soil` adjacent to `blue_ice` -> replaces `lpos` with `basalt`
/// - `ConcretePowder` adjacent to Water -> solidifies into matching `Concrete`
fn resolve_fluid_mixing_wl(
    blocks: &mut BTreeMap<Pos, Block>,
    waterlogged: &mut BTreeSet<Pos>,
    env: &WorldEnvironment,
    lava_flow_tick: bool,
    changed: &mut Vec<Pos>,
    dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
) {
    if env.dimension == Dimension::Nether {
        let waters: Vec<(Pos, bool)> = blocks
            .iter()
            .filter_map(|(&p, b)| {
                if matches!(b, Block::Fluid { kind: FluidKind::Water, .. } | Block::BubbleColumn { .. }) {
                    Some((p, false))
                } else if is_wl_at(b, p, waterlogged) {
                    Some((p, true))
                } else {
                    None
                }
            })
            .collect();
        for (wp, is_wl) in waters {
            note_dirty_opt(dirty_orig, blocks, wp);
            if is_wl {
                waterlogged.remove(&wp);
                if let Some(Block::Custom { props, .. }) = blocks.get_mut(&wp) {
                    props.insert("waterlogged".into(), "false".into());
                }
            } else {
                blocks.remove(&wp);
            }
            changed.push(wp);
        }
    }

    let lava_positions: Vec<(Pos, u8)> = blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Fluid {
                kind: FluidKind::Lava,
                level,
            } => Some((p, *level)),
            Block::Custom { id, props, .. } if id == "lava" => {
                let lvl = props
                    .get("level")
                    .and_then(|s| s.parse::<u8>().ok())
                    .unwrap_or(0);
                Some((p, lvl))
            }
            _ => None,
        })
        .collect();

    for (lpos, llevel) in lava_positions {
        let down_pos = lpos.offset(Dir::Down);
        let down_blk = get_block(blocks, down_pos);
        // Exact Mojang `LavaFluid.spreadTo`: Lava flowing DOWN into Water converts the Water cell into Stone
        // on Lava's flow tick (30 GT Overworld, 10 GT Nether), NEVER deleting waterlogged blocks!
        if lava_flow_tick
            && matches!(down_blk, Block::Fluid { kind: FluidKind::Water, .. } | Block::BubbleColumn { .. })
        {
            note_dirty_opt(dirty_orig, blocks, down_pos);
            blocks.insert(down_pos, Block::Solid { material: Material::Stone });
            changed.push(down_pos);
        }

        let up_pos = lpos.offset(Dir::Up);
        let water_touch = is_water_at(get_block(blocks, up_pos), up_pos, waterlogged)
            || Dir::HORIZONTAL.iter().any(|&d| {
                let np = lpos.offset(d);
                is_water_at(get_block(blocks, np), np, waterlogged)
            });
        if water_touch {
            note_dirty_opt(dirty_orig, blocks, lpos);
            if llevel == 0 {
                blocks.insert(lpos, Block::Obsidian);
            } else {
                blocks.insert(
                    lpos,
                    Block::Solid {
                        material: Material::Cobblestone,
                    },
                );
            }
            changed.push(lpos);
            continue;
        }

        if get_block(blocks, down_pos).is_soul_soil() {
            // Exact Mojang `LiquidBlock.shouldSpreadLiquid`: Basalt forms ONLY when blue_ice is HORIZONTALLY adjacent!
            let near_blue_ice = Dir::HORIZONTAL
                .iter()
                .any(|&d| get_block(blocks, lpos.offset(d)).is_blue_ice());
            if near_blue_ice {
                note_dirty_opt(dirty_orig, blocks, lpos);
                blocks.insert(lpos, Block::custom("basalt", BTreeMap::new()));
                changed.push(lpos);
            }
        }
    }

    let powders: Vec<(Pos, u8)> = blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Falling {
                kind: GravityKind::ConcretePowder(col),
            } => Some((p, *col)),
            Block::Custom { id, .. } if id.ends_with("_concrete_powder") => {
                match GravityKind::from_str(id) {
                    Some(GravityKind::ConcretePowder(col)) => Some((p, col)),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect();
    for (ppos, col) in powders {
        if [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up]
            .iter()
            .any(|&d| {
                let np = ppos.offset(d);
                is_water_at(get_block(blocks, np), np, waterlogged)
            })
        {
            note_dirty_opt(dirty_orig, blocks, ppos);
            blocks.insert(
                ppos,
                Block::Solid {
                    material: Material::Concrete(col),
                },
            );
            changed.push(ppos);
        }
    }
}

/// Step Water (every 5 GT) and Lava (30 GT Overworld, 10 GT Nether) flow,
/// cobblestone/stone/obsidian/basalt generation, and redstone wash-away!
pub fn tick_fluids(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    bounds_limit: Bounds,
) -> (Vec<Pos>, Vec<WaterFloodRecord>) {
    tick_fluids_env(gt, blocks, bounds_limit, &WorldEnvironment::default())
}

pub fn tick_fluids_env(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    bounds_limit: Bounds,
    env: &WorldEnvironment,
) -> (Vec<Pos>, Vec<WaterFloodRecord>) {
    tick_fluids_rules(gt, blocks, bounds_limit, env, MinecraftVersion::Java1_21_4.rules())
}

pub fn tick_fluids_rules(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    bounds_limit: Bounds,
    env: &WorldEnvironment,
    rules: VersionRules,
) -> (Vec<Pos>, Vec<WaterFloodRecord>) {
    let mut empty_wl = BTreeSet::new();
    tick_fluids_rules_wl(gt, blocks, &mut empty_wl, bounds_limit, env, rules, None)
}

#[allow(clippy::too_many_arguments)]
pub fn tick_fluids_rules_wl(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    waterlogged: &mut BTreeSet<Pos>,
    bounds_limit: Bounds,
    env: &WorldEnvironment,
    rules: VersionRules,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> (Vec<Pos>, Vec<WaterFloodRecord>) {
    let mut changed = Vec::new();
    let mut floods = Vec::new();

    let (lava_interval, lava_max_lvl) = if env.dimension == Dimension::Nether {
        (10u64, 7u8)
    } else {
        (30u64, 3u8)
    };
    let lava_flow_tick = gt % lava_interval == 0;

    resolve_fluid_mixing_wl(
        blocks,
        waterlogged,
        env,
        lava_flow_tick,
        &mut changed,
        &mut dirty_orig,
    );

    for (fkind, interval, max_lvl) in [
        (FluidKind::Water, 5u64, 7u8),
        (FluidKind::Lava, lava_interval, lava_max_lvl),
    ] {
        if fkind == FluidKind::Water && env.dimension == Dimension::Nether {
            continue;
        }
        if gt % interval != 0 {
            continue;
        }
        let sources: Vec<(Pos, u8, bool)> = blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::Fluid { kind, level } if *kind == fkind => Some((p, *level, false)),
                Block::BubbleColumn { .. } if fkind == FluidKind::Water => Some((p, 0, false)),
                _ if fkind == FluidKind::Water && is_wl_at(b, p, waterlogged) => Some((p, 0, true)),
                _ => None,
            })
            .collect();

        // Pass A: Decay/drain orphaned flowing fluid cells when their upstream source was removed (e.g. Dispenser bucket scoop!)
        let mut decay_updates: Vec<(Pos, Option<u8>)> = Vec::new();
        for &(pos, lvl, is_wl) in &sources {
            if lvl == 0 || is_wl {
                continue;
            }
            let up_pos = pos.offset(Dir::Up);
            let up_blk = get_block(blocks, up_pos);
            let fed_from_above = match fkind {
                FluidKind::Water => {
                    matches!(up_blk, Block::Fluid { kind: FluidKind::Water, .. } | Block::BubbleColumn { .. })
                        || (is_wl_at(up_blk, up_pos, waterlogged) && up_blk.waterlogged_can_flow_out(Dir::Down, rules))
                }
                FluidKind::Lava => matches!(up_blk, Block::Fluid { kind: FluidKind::Lava, .. }),
            };
            if lvl == 8 && fed_from_above {
                continue;
            }
            // Check minimum horizontal feeder level (falling water losing overhead feed falls back to min_feeder + 1!)
            let mut min_feeder = u8::MAX;
            for d in Dir::HORIZONTAL {
                let npos = pos.offset(d);
                let nb = get_block(blocks, npos);
                let nlvl = match nb {
                    Block::Fluid { kind, level } if *kind == fkind => {
                        if *level == 8 { Some(0) } else { Some(*level) }
                    }
                    Block::BubbleColumn { .. } if fkind == FluidKind::Water => Some(0),
                    _ if fkind == FluidKind::Water && is_wl_at(nb, npos, waterlogged) && nb.waterlogged_can_flow_out(d.opposite(), rules) => {
                        Some(0)
                    }
                    _ => None,
                };
                if let Some(nl) = nlvl {
                    if nl < min_feeder {
                        min_feeder = nl;
                    }
                }
            }
            let desired = if fed_from_above {
                Some(8)
            } else if min_feeder < max_lvl {
                Some(min_feeder + 1)
            } else {
                None
            };
            if lvl == 8 {
                // Falling fluid that lost its overhead source: either degrade to horizontal feeder or drain to air!
                decay_updates.push((pos, desired));
                continue;
            }
            match desired {
                None => {
                    let nl = lvl + 1;
                    decay_updates.push((pos, if nl > max_lvl { None } else { Some(nl) }));
                }
                Some(d_lvl) if d_lvl > lvl => {
                    let nl = (lvl + 1).min(d_lvl);
                    decay_updates.push((pos, if nl > max_lvl { None } else { Some(nl) }));
                }
        _ => {}
            }
        }
        for (dp, next_opt) in decay_updates {
            note_dirty_opt(&mut dirty_orig, blocks, dp);
            match next_opt {
                Some(nl) => {
                    blocks.insert(dp, Block::Fluid { kind: fkind, level: nl });
                }
                None => {
                    blocks.remove(&dp);
                }
            }
            changed.push(dp);
        }

        // Pass B: Spread active fluid & waterlogged sources
        let active_sources: Vec<(Pos, u8, bool)> = blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::Fluid { kind, level } if *kind == fkind => Some((p, *level, false)),
                Block::BubbleColumn { .. } if fkind == FluidKind::Water => Some((p, 0, false)),
                _ if fkind == FluidKind::Water && is_wl_at(b, p, waterlogged) => Some((p, 0, true)),
                _ => None,
            })
            .collect();

        let mut placements: Vec<(Pos, u8)> = Vec::new();
        let mut extinguish_campfires: Vec<Pos> = Vec::new();

        for (pos, lvl, is_wl) in active_sources {
            let src_blk = get_block(blocks, pos);
            let below_pos = pos.offset(Dir::Down);
            if bounds_limit.contains(below_pos) && (!is_wl || src_blk.waterlogged_can_flow_out(Dir::Down, rules)) {
                let below = get_block(blocks, below_pos);
                if below.is_air() || below.is_water_breakable_in(rules) {
                    placements.push((below_pos, 8));
                    continue;
                }
                if matches!(below, Block::Fluid { kind: k2, level: 8 } if *k2 == fkind) {
                    continue;
                }
            }
            let next_lvl = if lvl == 8 { 1 } else { lvl + 1 };
            if next_lvl <= max_lvl {
                // Exact vanilla `FlowingFluid.getSlopeDistance`: Water & Nether Lava seek dropoffs up to 4 blocks, Overworld Lava 2!
                let slope_search = if fkind == FluidKind::Water || env.dimension == Dimension::Nether {
                    4
                } else {
                    2
                };
                let mut dir_dist = [99u8; 4];
                let mut best_dist = 99u8;
                for (di, &d) in Dir::HORIZONTAL.iter().enumerate() {
                    if is_wl && !src_blk.waterlogged_can_flow_out(d, rules) {
                        continue;
                    }
                    let npos = pos.offset(d);
                    if !bounds_limit.contains(npos) {
                        continue;
                    }
                    let nblk = get_block(blocks, npos);
                    let passable = nblk.is_air()
                        || nblk.is_water_breakable_in(rules)
                        || matches!(nblk, Block::Fluid { kind: k2, level: l2 } if *k2 == fkind && *l2 != 0 && *l2 != 8);
                    if !passable {
                        continue;
                    }
                    let nb_below = get_block(blocks, npos.offset(Dir::Down));
                    let mut dist_found = if nb_below.is_air()
                        || nb_below.is_water_breakable_in(rules)
                        || matches!(nb_below, Block::Fluid { kind: k2, .. } if *k2 == fkind)
                    {
                        1u8
                    } else {
                        99u8
                    };
                    if dist_found > 1 && slope_search > 1 {
                        let mut q: [(Pos, u8); 32] = [(npos, 1); 32];
                        let mut qh = 0usize;
                        let mut qt = 1usize;
                        'sbfs: while qh < qt {
                            let (cp, cd) = q[qh];
                            qh += 1;
                            if cd >= slope_search {
                                continue;
                            }
                            for sd in Dir::HORIZONTAL {
                                let sp = cp.offset(sd);
                                if sp == pos || !bounds_limit.contains(sp) {
                                    continue;
                                }
                                let sb = get_block(blocks, sp);
                                let sp_ok = sb.is_air()
                                    || sb.is_water_breakable_in(rules)
                                    || matches!(sb, Block::Fluid { kind: k2, level: l2 } if *k2 == fkind && *l2 != 0);
                                if !sp_ok {
                                    continue;
                                }
                                let sb_below = get_block(blocks, sp.offset(Dir::Down));
                                if sb_below.is_air()
                                    || sb_below.is_water_breakable_in(rules)
                                    || matches!(sb_below, Block::Fluid { kind: k2, .. } if *k2 == fkind)
                                {
                                    dist_found = cd + 1;
                                    break 'sbfs;
                                }
                                if qt < 32 && !q[..qt].iter().any(|&(xp, _)| xp == sp) {
                                    q[qt] = (sp, cd + 1);
                                    qt += 1;
                                }
                            }
                        }
                    }
                    dir_dist[di] = dist_found;
                    if dist_found < best_dist {
                        best_dist = dist_found;
                    }
                }
                for (di, &d) in Dir::HORIZONTAL.iter().enumerate() {
                    if is_wl && !src_blk.waterlogged_can_flow_out(d, rules) {
                        continue;
                    }
                    if best_dist < 99 && dir_dist[di] > best_dist {
                        continue;
                    }
                    let npos = pos.offset(d);
                    if !bounds_limit.contains(npos) {
                        continue;
                    }
                    let nblk = get_block(blocks, npos);
                    if fkind == FluidKind::Water
                        && matches!(nblk, Block::Custom { id, props, .. } if matches!(id.as_str(), "campfire" | "soul_campfire") && props.get("lit").map(String::as_str) != Some("false"))
                    {
                        if !extinguish_campfires.contains(&npos) {
                            extinguish_campfires.push(npos);
                        }
                    } else if nblk.is_air() || nblk.is_water_breakable_in(rules) {
                        placements.push((npos, next_lvl));
                    } else if let Block::Fluid {
                        kind: k2,
                        level: l2,
                    } = nblk
                    {
                        if *k2 == fkind && *l2 != 0 && *l2 != 8 && *l2 > next_lvl {
                            placements.push((npos, next_lvl));
                        }
                    }
                }
            }
        }

        for cp in extinguish_campfires {
            note_dirty_opt(&mut dirty_orig, blocks, cp);
            if let Some(Block::Custom { props, .. }) = blocks.get_mut(&cp) {
                props.insert("lit".into(), "false".into());
            }
            changed.push(cp);
        }

        let mut best_map: BTreeMap<Pos, u8> = BTreeMap::new();
        for (p, l) in placements {
            best_map
                .entry(p)
                .and_modify(|cur| {
                    if l < *cur {
                        *cur = l;
                    }
                })
                .or_insert(l);
        }

        for (p, l) in best_map {
            let old = get_block(blocks, p).clone();
            if old.is_water_breakable_in(rules) {
                floods.push(WaterFloodRecord {
                    gt,
                    pos: p,
                    destroyed_kind: old.kind_name(),
                });
            }
            note_dirty_opt(&mut dirty_orig, blocks, p);
            blocks.insert(
                p,
                Block::Fluid {
                    kind: fkind,
                    level: l,
                },
            );
            changed.push(p);
        }

        // Pass C: Exact vanilla 2x2 infinite Water source formation!
        if fkind == FluidKind::Water {
            let flowing_water: Vec<Pos> = blocks
                .iter()
                .filter_map(|(&p, b)| match b {
                    Block::Fluid { kind: FluidKind::Water, level } if *level > 0 => Some(p),
                    _ => None,
                })
                .collect();
            let mut new_sources = Vec::new();
            for wp in flowing_water {
                let below = get_block(blocks, wp.offset(Dir::Down));
                let solid_or_src_below = below.is_collidable()
                    || matches!(below, Block::Fluid { kind: FluidKind::Water, level: 0 } | Block::BubbleColumn { .. });
                if !solid_or_src_below {
                    continue;
                }
                let adj_sources = Dir::HORIZONTAL
                    .iter()
                    .filter(|&&d| {
                        let npos = wp.offset(d);
                        let nb = get_block(blocks, npos);
                        matches!(nb, Block::Fluid { kind: FluidKind::Water, level: 0 } | Block::BubbleColumn { .. })
                            || (is_wl_at(nb, npos, waterlogged) && nb.waterlogged_can_flow_out(d.opposite(), rules))
                    })
                    .count();
                if adj_sources >= 2 {
                    new_sources.push(wp);
                }
            }
            for sp in new_sources {
                note_dirty_opt(&mut dirty_orig, blocks, sp);
                blocks.insert(sp, Block::Fluid { kind: FluidKind::Water, level: 0 });
                changed.push(sp);
            }
        }
    }

    if !changed.is_empty() {
        resolve_fluid_mixing_wl(blocks, waterlogged, env, lava_flow_tick, &mut changed, &mut dirty_orig);
    }

    (changed, floods)
}

/// Compute horizontal water push vector at `pos` based on neighboring fluid levels.
pub fn fluid_flow_vector(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> [f64; 3] {
    let cur = get_block(blocks, pos);
    if let Block::BubbleColumn { upward } = cur {
        let vy = if *upward { 0.09 } else { -0.04 };
        // Also flow horizontally into adjacent flowing water streams (e.g. top of Soul Sand bubble elevator!)
        let mut vx = 0.0;
        let mut vz = 0.0;
        for d in Dir::HORIZONTAL {
            if let Block::Fluid { kind: FluidKind::Water, level } = get_block(blocks, pos.offset(d)) {
                if *level > 0 && *level < 8 {
                    let (dx, _, dz) = d.delta();
                    vx += dx as f64 * (*level as f64);
                    vz += dz as f64 * (*level as f64);
                }
            }
        }
        let mag = (vx * vx + vz * vz).sqrt();
        if mag > 1e-6 {
            return [vx / mag * 0.022, vy, vz / mag * 0.022];
        }
        return [0.0, vy, 0.0];
    }
    let Block::Fluid { kind, level } = cur else {
        return [0.0, 0.0, 0.0];
    };
    let cur_h = if *level == 8 { 8 } else { 8 - (*level as i32) };
    let mut vx = 0.0;
    let mut vz = 0.0;
    for d in Dir::HORIZONTAL {
        let npos = pos.offset(d);
        let nblk = get_block(blocks, npos);
        if nblk.is_collidable() {
            continue;
        }
        let nh = match nblk {
            Block::Fluid { kind: k2, level: l2 } if *k2 == *kind => {
                if *l2 == 8 { 8 } else { 8 - (*l2 as i32) }
            }
            Block::BubbleColumn { .. } if *kind == FluidKind::Water => 8,
            _ => 0,
        };
        let diff = (cur_h - nh) as f64;
        if diff > 0.0 {
            let (dx, _, dz) = d.delta();
            vx += dx as f64 * diff;
            vz += dz as f64 * diff;
        }
    }
    let mag = (vx * vx + vz * vz).sqrt();
    let strength = if *kind == FluidKind::Water { 0.018 } else { 0.005 };
    if mag > 1e-6 {
        [vx / mag * strength, 0.0, vz / mag * strength]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// Horizontal push of flowing water on primed TNT (vanilla `updateFluidHeightAndDoFluidPushing`): the flow of every
/// water cell the box touches, summed, as a unit vector times 0.014. Counts higher neighbours too, so the last cell
/// before a wall still pushes against the wall.
fn tnt_water_push(blocks: &BTreeMap<Pos, Block>, waterlogged: &BTreeSet<Pos>, ent: &Entity) -> [f64; 2] {
    let (hw, h) = (ent.half_width() - 0.001, ent.height() - 0.001);
    let amount = |p: Pos| -> Option<i32> {
        match get_block(blocks, p) {
            Block::Fluid { kind: FluidKind::Water, level } => Some(if *level >= 8 { 8 } else { 8 - *level as i32 }),
            Block::BubbleColumn { .. } => Some(8),
            b if b.is_waterlogged() || waterlogged.contains(&p) => Some(8),
            _ => None,
        }
    };
    let f = |v: f64| v.floor() as i32;
    let mut sum = [0.0f64; 2];
    for x in f(ent.pos[0] - hw)..=f(ent.pos[0] + hw) {
        for y in f(ent.pos[1] + 0.001)..=f(ent.pos[1] + h) {
            for z in f(ent.pos[2] - hw)..=f(ent.pos[2] + hw) {
                let p = Pos::new(x, y, z);
                let Some(own) = amount(p) else { continue };
                if (y as f64) + own as f64 / 9.0 < ent.pos[1] + 0.001 {
                    continue;
                }
                let mut v = [0.0f64; 2];
                for d in Dir::HORIZONTAL {
                    let q = p.offset(d);
                    let diff = match amount(q) {
                        Some(a) => (own - a) as f64,
                        None if get_block(blocks, q).is_collidable() => 0.0,
                        None => match amount(q.offset(Dir::Down)) {
                            Some(a) => (own - (a - 8)) as f64,
                            None => 0.0,
                        },
                    };
                    let (dx, _, dz) = d.delta();
                    v[0] += dx as f64 * diff;
                    v[1] += dz as f64 * diff;
                }
                let m = (v[0] * v[0] + v[1] * v[1]).sqrt();
                if m > 1e-9 {
                    sum[0] += v[0] / m;
                    sum[1] += v[1] / m;
                }
            }
        }
    }
    let m = (sum[0] * sum[0] + sum[1] * sum[1]).sqrt();
    if m > 1e-9 { [sum[0] / m * 0.014, sum[1] / m * 0.014] } else { [0.0, 0.0] }
}

/// Execute a vanilla-faithful Minecraft Explosion (power=4.0):
/// - Spherical raycasting with blast resistance attenuation
/// - Water absorbs -30.0 immediately -> ZERO block damage underwater!
/// - Chain-ignites neighboring TNT blocks (fuse=15 GT)
/// - Applies exact exposure-scaled directional impulse knockback to nearby entities!
pub fn execute_explosion(
    gt: u64,
    center: [f64; 3],
    power: f32,
    blocks: &mut BTreeMap<Pos, Block>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
) -> (ExplosionRecord, Vec<Pos>) {
    let empty_wl = BTreeSet::new();
    execute_explosion_wl(gt, center, power, blocks, &empty_wl, entities, next_entity_id, None)
}

#[allow(clippy::too_many_arguments)]
pub fn execute_explosion_wl(
    gt: u64,
    center: [f64; 3],
    power: f32,
    blocks: &mut BTreeMap<Pos, Block>,
    waterlogged: &BTreeSet<Pos>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> (ExplosionRecord, Vec<Pos>) {
    let mut rng = gt.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA076_1D64_78BD_642F;
    execute_explosion_full(
        gt,
        center,
        power,
        false,
        &mut rng,
        blocks,
        waterlogged,
        entities,
        next_entity_id,
        dirty_orig,
    )
}

/// Options controlling exact vanilla explosion behavior (fire ignition, Java 1.14+ 100%-drop TNT vs decay, Blue Wither Skull obsidian-breaking, Bedrock Underwater TNT!).
#[derive(Debug, Clone, Copy)]
pub struct ExplosionOpts {
    pub causes_fire: bool,
    pub drop_decay: bool,
    pub is_wither_blue: bool,
    pub ignore_water: bool,
}

impl Default for ExplosionOpts {
    fn default() -> Self {
        Self {
            causes_fire: false,
            drop_decay: true,
            is_wither_blue: false,
            ignore_water: false,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn execute_explosion_full(
    gt: u64,
    center: [f64; 3],
    power: f32,
    causes_fire: bool,
    rng_state: &mut u64,
    blocks: &mut BTreeMap<Pos, Block>,
    waterlogged: &BTreeSet<Pos>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> (ExplosionRecord, Vec<Pos>) {
    execute_explosion_ex(
        gt,
        center,
        power,
        ExplosionOpts {
            causes_fire,
            drop_decay: true,
            is_wither_blue: false,
            ignore_water: false,
        },
        rng_state,
        blocks,
        waterlogged,
        None,
        entities,
        None,
        next_entity_id,
        dirty_orig,
    )
}

/// Wave 20 Perf P2.1: Precomputed 1,352 normalized 0.3-scaled vanilla explosion ray steps (zero `sqrt()`/divides per blast!).
fn explosion_ray_steps() -> &'static [[f64; 3]] {
    static STEPS: std::sync::OnceLock<Vec<[f64; 3]>> = std::sync::OnceLock::new();
    STEPS.get_or_init(|| {
        let mut v = Vec::with_capacity(1352);
        let n = 15i32;
        for ix in 0..=n {
            for iy in 0..=n {
                for iz in 0..=n {
                    if ix != 0 && ix != n && iy != 0 && iy != n && iz != 0 && iz != n {
                        continue;
                    }
                    let dx = (ix as f64 / n as f64) * 2.0 - 1.0;
                    let dy = (iy as f64 / n as f64) * 2.0 - 1.0;
                    let dz = (iz as f64 / n as f64) * 2.0 - 1.0;
                    let len = (dx * dx + dy * dy + dz * dz).sqrt();
                    if len >= 1e-6 {
                        let s = 0.3 / len;
                        v.push([dx * s, dy * s, dz * s]);
                    }
                }
            }
        }
        v
    })
}

#[allow(clippy::too_many_arguments)]
pub fn execute_explosion_ex(
    gt: u64,
    center: [f64; 3],
    power: f32,
    opts: ExplosionOpts,
    rng_state: &mut u64,
    blocks: &mut BTreeMap<Pos, Block>,
    waterlogged: &BTreeSet<Pos>,
    mut inventories: Option<&mut BTreeMap<Pos, Inventory>>,
    entities: &mut Vec<Entity>,
    mut entity_meta: Option<&mut FastMap<u32, EntityMeta>>,
    next_entity_id: &mut u32,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> (ExplosionRecord, Vec<Pos>) {
    let mut worklist: Vec<([f64; 3], f32, ExplosionOpts)> = vec![(center, power, opts)];
    let mut total_changed = Vec::new();
    let mut total_destroyed = Vec::new();
    let mut total_pushed = 0usize;
    let mut wi = 0usize;
    let ray_steps = explosion_ray_steps();

    // Reusable L1 flat blast-resistance grid (0.0 = air/ignored water, INF = fluid, <0 = chain TNT, >0 = block atten).
    let mut atten_grid: Vec<f32> = Vec::new();

    while wi < worklist.len() && wi < 32 {
        let (cur_center, cur_power, cur_opts) = worklist[wi];
        let cur_fire = cur_opts.causes_fire;
        wi += 1;

        let mut to_destroy: FastSet<Pos> = fast_set();
        let mut chain_tnt: FastSet<Pos> = fast_set();

        let cx = cur_center[0].floor() as i32;
        let cy = cur_center[1].floor() as i32;
        let cz = cur_center[2].floor() as i32;
        let max_steps = ((cur_power as f64 / 0.225).ceil() as i32).max(1);
        let rad = (((max_steps as f64) * 0.3).ceil() as i32 + 2).min(24);
        let use_local_grid = rad <= 20;
        let side = (2 * rad + 1) as usize;
        let side2 = side * side;
        let bx0 = cx - rad;
        let by0 = cy - rad;
        let bz0 = cz - rad;

        if use_local_grid {
            let need = side * side2;
            if atten_grid.len() < need {
                atten_grid.resize(need, 0.0);
            } else {
                atten_grid[..need].fill(0.0);
            }
            for (&p, blk) in blocks.iter() {
                if blk.is_air() {
                    continue;
                }
                let lx = p.x - bx0;
                let ly = p.y - by0;
                let lz = p.z - bz0;
                if (lx as u32) < (side as u32) && (ly as u32) < (side as u32) && (lz as u32) < (side as u32) {
                    let is_water_blk = is_water_at(blk, p, waterlogged)
                        || matches!(blk, Block::Fluid { kind: FluidKind::Water, .. } | Block::BubbleColumn { .. })
                        || matches!(blk, Block::Custom { id, .. } if id == "water");
                    let is_lava_blk = matches!(blk, Block::Fluid { kind: FluidKind::Lava, .. })
                        || matches!(blk, Block::Custom { id, .. } if id == "lava");
                    let is_fluid = is_lava_blk || (!cur_opts.ignore_water && is_water_blk);
                    let enc = if is_fluid {
                        f32::INFINITY
                    } else if cur_opts.ignore_water && is_water_blk {
                        0.0
                    } else {
                        let res = if cur_opts.is_wither_blue {
                            if blk.is_wither_immune() {
                                3_600_000.0
                            } else {
                                blk.blast_resistance().min(0.8)
                            }
                        } else {
                            blk.blast_resistance()
                        };
                        let att = (res + 0.3) * 0.3;
                        let is_tnt = matches!(blk, Block::Tnt)
                            || matches!(blk, Block::Custom { id, .. } if id == "tnt" || id == "underwater_tnt");
                        if is_tnt { -(att + 1.0) } else { att }
                    };
                    atten_grid[(ly as usize) * side2 + (lz as usize) * side + (lx as usize)] = enc;
                }
            }
            for &[sdx, sdy, sdz] in ray_steps {
                let mut ray_power = cur_power;
                let mut rx = cur_center[0];
                let mut ry = cur_center[1];
                let mut rz = cur_center[2];
                let mut prev_pos = Pos::new(i32::MIN, i32::MIN, i32::MIN);
                let mut cached_enc = 0.0f32;
                while ray_power > 0.0 {
                    let bpos = Pos::new(rx.floor() as i32, ry.floor() as i32, rz.floor() as i32);
                    if bpos != prev_pos {
                        prev_pos = bpos;
                        let lx = bpos.x - bx0;
                        let ly = bpos.y - by0;
                        let lz = bpos.z - bz0;
                        cached_enc = if (lx as u32) < (side as u32)
                            && (ly as u32) < (side as u32)
                            && (lz as u32) < (side as u32)
                        {
                            atten_grid[(ly as usize) * side2 + (lz as usize) * side + (lx as usize)]
                        } else {
                            0.0
                        };
                    }
                    if cached_enc != 0.0 {
                        if cached_enc.is_infinite() {
                            ray_power -= 30.0;
                        } else if cached_enc < 0.0 {
                            ray_power -= -cached_enc - 1.0;
                            if ray_power > 0.0 {
                                chain_tnt.insert(bpos);
                            }
                        } else {
                            ray_power -= cached_enc;
                            if ray_power > 0.0 {
                                to_destroy.insert(bpos);
                            }
                        }
                    }
                    rx += sdx;
                    ry += sdy;
                    rz += sdz;
                    ray_power -= 0.225;
                }
            }
        } else {
            for &[sdx, sdy, sdz] in ray_steps {
                let mut ray_power = cur_power;
                let mut rx = cur_center[0];
                let mut ry = cur_center[1];
                let mut rz = cur_center[2];
                while ray_power > 0.0 {
                    let bpos = Pos::new(rx.floor() as i32, ry.floor() as i32, rz.floor() as i32);
                    let blk = get_block(blocks, bpos);
                    if !blk.is_air() {
                        let is_water_blk = is_water_at(blk, bpos, waterlogged)
                            || matches!(blk, Block::Fluid { kind: FluidKind::Water, .. } | Block::BubbleColumn { .. })
                            || matches!(blk, Block::Custom { id, .. } if id == "water");
                        let is_lava_blk = matches!(blk, Block::Fluid { kind: FluidKind::Lava, .. })
                            || matches!(blk, Block::Custom { id, .. } if id == "lava");
                        let is_fluid = is_lava_blk || (!cur_opts.ignore_water && is_water_blk);
                        if is_fluid {
                            ray_power -= 30.0;
                        } else if !(cur_opts.ignore_water && is_water_blk) {
                            let res = if cur_opts.is_wither_blue {
                                if blk.is_wither_immune() {
                                    3_600_000.0
                                } else {
                                    blk.blast_resistance().min(0.8)
                                }
                            } else {
                                blk.blast_resistance()
                            };
                            ray_power -= (res + 0.3) * 0.3;
                            if ray_power > 0.0 {
                                if matches!(blk, Block::Tnt)
                                    || matches!(blk, Block::Custom { id, .. } if id == "tnt" || id == "underwater_tnt")
                                {
                                    chain_tnt.insert(bpos);
                                } else {
                                    to_destroy.insert(bpos);
                                }
                            }
                        }
                    }
                    rx += sdx;
                    ry += sdy;
                    rz += sdz;
                    ray_power -= 0.225;
                }
            }
        }

        // Apply impulse knockback + exposure-scaled blast damage BEFORE spawning newly dropped block items!
        let radius = (cur_power as f64) * 2.0;
        for ent in entities.iter_mut() {
            if !ent.alive {
                continue;
            }
            let eye_h = match &ent.kind {
                EntityKind::PrimedTnt { .. } => 0.0,
                EntityKind::Projectile { .. } | EntityKind::Item { .. } => 0.2125,
                EntityKind::Mob { mob_type, .. } => mob_type.height() * 0.85,
                _ => 0.49,
            };
            let ex = ent.pos[0] - cur_center[0];
            let ey = (ent.pos[1] + eye_h) - cur_center[1];
            let ez = ent.pos[2] - cur_center[2];
            // The distance goes to the feet; only the push direction uses the eyes (vanilla `hurtEntities`).
            let fy = ent.pos[1] - cur_center[1];
            let dist = (ex * ex + fy * fy + ez * ez).sqrt();
            let eye_dist = (ex * ex + ey * ey + ez * ez).sqrt();
            if dist >= radius || eye_dist < 1e-6 {
                continue;
            }
            let exposure = blast_exposure_fraction(blocks, cur_center, ent);
            if exposure <= 0.0 {
                continue;
            }
            let impact = (1.0 - dist / radius) * exposure;
            let blast_dmg = (((impact * impact + impact) / 2.0) * 7.0 * radius + 1.0) as f32;

            if matches!(ent.kind, EntityKind::EndCrystal { .. }) {
                ent.alive = false;
                worklist.push((
                    [ent.pos[0], ent.pos[1] + 0.5, ent.pos[2]],
                    6.0,
                    ExplosionOpts::default(),
                ));
                total_pushed += 1;
                continue;
            }
            if matches!(&ent.kind, EntityKind::Item { name, .. } if name == "nether_star") {
                total_pushed += 1;
                continue;
            }
            if matches!(
                ent.kind,
                EntityKind::Item { .. }
                    | EntityKind::XpOrb { .. }
                    | EntityKind::ArmorStand
                    | EntityKind::ItemFrame { .. }
            ) {
                ent.alive = false;
                total_pushed += 1;
                continue;
            }
            let is_invuln_wither = matches!(ent.kind, EntityKind::Mob { mob_type: MobKind::Wither, .. })
                && entity_meta
                    .as_deref()
                    .and_then(|em| em.get(&ent.id))
                    .map(|m| m.wither_invuln_ticks > 0)
                    .unwrap_or(false);
            let is_linked_creaking = matches!(ent.kind, EntityKind::Mob { mob_type: MobKind::Creaking, .. })
                && entity_meta
                    .as_deref()
                    .and_then(|em| em.get(&ent.id))
                    .and_then(|m| m.creaking_heart_pos)
                    .is_some();
            if !is_invuln_wither && !is_linked_creaking {
                if let EntityKind::Mob {
                    health,
                    hurt_cooldown,
                    ..
                } = &mut ent.kind
                {
                    *health -= blast_dmg;
                    *hurt_cooldown = 10;
                }
            }
            if let EntityKind::Minecart {
                variant: MinecartKind::Tnt,
                fuse,
                ..
            } = &mut ent.kind
            {
                *fuse = Some(1);
            }
            let kb_mult = match ent.kind {
                EntityKind::Mob { mob_type, .. } => (1.0 - mob_type.knockback_resistance()).max(0.0),
                _ => 1.0,
            };
            if kb_mult > 0.0 {
                ent.vel[0] += (ex / eye_dist) * impact * kb_mult;
                ent.vel[1] += (ey / eye_dist) * impact * kb_mult;
                ent.vel[2] += (ez / eye_dist) * impact * kb_mult;
                ent.on_ground = false;
            }
            total_pushed += 1;
        }

        let mut destroyed_sorted: Vec<Pos> = to_destroy.into_iter().collect();
        destroyed_sorted.sort_unstable();
        let decay_mod = (cur_power.ceil().max(1.0) as u64).max(1);
        for &p in &destroyed_sorted {
            note_dirty_opt(&mut dirty_orig, blocks, p);
            let removed_blk = blocks.remove(&p);
            total_destroyed.push(p);
            total_changed.push(p);

            let is_shulker = match removed_blk.as_ref() {
                Some(Block::Container { kind: ContainerKind::ShulkerBox, .. }) => true,
                Some(Block::Custom { id, .. }) if id == "shulker_box" || id.ends_with("_shulker_box") => true,
                _ => false,
            };
            let removed_inv = inventories.as_deref_mut().and_then(|invs| invs.remove(&p));
            if is_shulker {
                let sid = *next_entity_id;
                *next_entity_id += 1;
                entities.push(Entity {
                    id: sid,
                    pos: [p.x as f64 + 0.5, p.y as f64 + 0.25, p.z as f64 + 0.5],
                    vel: [0.0, 0.1, 0.0],
                    kind: EntityKind::Item { name: "shulker_box".into(), count: 1 },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                if let (Some(inv), Some(em)) = (removed_inv, entity_meta.as_deref_mut()) {
                    em.entry(sid).or_default().shulker_contents = Some(inv);
                }
            } else {
                if let Some(inv) = removed_inv {
                    for st in inv.slots.into_iter().flatten() {
                        if st.count > 0 {
                            let sid = *next_entity_id;
                            *next_entity_id += 1;
                            entities.push(Entity {
                                id: sid,
                                pos: [p.x as f64 + 0.5, p.y as f64 + 0.25, p.z as f64 + 0.5],
                                vel: [0.0, 0.1, 0.0],
                                kind: EntityKind::Item { name: st.item, count: st.count as u16 },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                        }
                    }
                }
                if let Some(ref b) = removed_blk {
                    if is_infested_block(b) {
                        let sid = *next_entity_id;
                        *next_entity_id += 1;
                        entities.push(Entity::new_mob(
                            sid,
                            [p.x as f64 + 0.5, p.y as f64 + 0.05, p.z as f64 + 0.5],
                            [0.0, 0.1, 0.0],
                            MobKind::Silverfish,
                        ));
                    } else if let Some(drop_name) = b.blast_drop_item() {
                        let should_drop = !cur_opts.drop_decay || (splitmix64(rng_state) % decay_mod) == 0;
                        if should_drop {
                            let did = *next_entity_id;
                            *next_entity_id += 1;
                            entities.push(Entity {
                                id: did,
                                pos: [p.x as f64 + 0.5, p.y as f64 + 0.25, p.z as f64 + 0.5],
                                vel: [0.0, 0.1, 0.0],
                                kind: EntityKind::Item { name: drop_name.into(), count: 1 },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                        }
                    }
                }
            }
        }
        let mut chain_sorted: Vec<Pos> = chain_tnt.into_iter().collect();
        chain_sorted.sort_unstable();
        for p in chain_sorted {
            note_dirty_opt(&mut dirty_orig, blocks, p);
            blocks.remove(&p);
            let id = *next_entity_id;
            *next_entity_id += 1;
            let chain_fuse = (10 + (splitmix64(rng_state) % 20)) as u16;
            entities.push(Entity {
                id,
                pos: [p.x as f64 + 0.5, p.y as f64, p.z as f64 + 0.5],
                vel: primed_tnt_velocity(*rng_state, id),
                kind: EntityKind::PrimedTnt { fuse: chain_fuse },
                age: 0,
                on_ground: false,
                alive: true,
            });
            total_changed.push(p);
        }

        if cur_fire {
            let r_i = (cur_power.ceil() as i32).min(6);
            let cx = cur_center[0].floor() as i32;
            let cy = cur_center[1].floor() as i32;
            let cz = cur_center[2].floor() as i32;
            let mut fire_cands: Vec<Pos> = destroyed_sorted.clone();
            for dy in -r_i..=r_i {
                for dz in -r_i..=r_i {
                    for dx in -r_i..=r_i {
                        if dx * dx + dy * dy + dz * dz <= r_i * r_i {
                            let cp = Pos::new(cx + dx, cy + dy, cz + dz);
                            if get_block(blocks, cp).is_air()
                                && get_block(blocks, cp.offset(Dir::Down)).has_sturdy_face()
                            {
                                fire_cands.push(cp);
                            }
                        }
                    }
                }
            }
            fire_cands.sort_unstable();
            fire_cands.dedup();
            for fp in fire_cands {
                if get_block(blocks, fp).is_air()
                    && get_block(blocks, fp.offset(Dir::Down)).has_sturdy_face()
                    && (splitmix64(rng_state) % 3) == 0
                {
                    note_dirty_opt(&mut dirty_orig, blocks, fp);
                    blocks.insert(fp, Block::custom("fire", BTreeMap::new()));
                    total_changed.push(fp);
                }
            }
        }
    }

    let rec = ExplosionRecord {
        gt,
        pos: center,
        blocks_destroyed: total_destroyed.len(),
        destroyed_positions: total_destroyed,
        entities_pushed: total_pushed,
    };
    (rec, total_changed)
}

/// Step all 3D entities for 1 game tick (FallingBlock, PrimedTnt, Item, Arrow, Projectiles incl. EnderPearl & WindCharge, Minecarts, Mobs incl. Allay & CopperGolem, Boats, ArmorStands, XP Orbs).
/// Returns `(changed_blocks, explosions, vibrations)`.
pub fn tick_entities(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    inventories: &mut BTreeMap<Pos, Inventory>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    items_lost: &mut u32,
) -> (Vec<Pos>, Vec<ExplosionRecord>, Vec<(Pos, u8)>) {
    let mut teleports = Vec::new();
    tick_entities_env(
        gt,
        blocks,
        inventories,
        entities,
        next_entity_id,
        items_lost,
        &WorldEnvironment::default(),
        MinecraftVersion::Java1_21_4,
        &mut teleports,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn tick_entities_env(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    inventories: &mut BTreeMap<Pos, Inventory>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    items_lost: &mut u32,
    env: &WorldEnvironment,
    version: MinecraftVersion,
    pearl_teleports: &mut Vec<[f64; 3]>,
) -> (Vec<Pos>, Vec<ExplosionRecord>, Vec<(Pos, u8)>) {
    let mut meta: FastMap<u32, EntityMeta> = fast_map();
    let mut portals: Vec<(Pos, String)> = Vec::new();
    tick_entities_full(
        gt,
        blocks,
        inventories,
        entities,
        next_entity_id,
        items_lost,
        env,
        version,
        pearl_teleports,
        &mut meta,
        &mut portals,
    )
}

/// Bitmask flags summarizing active `EntityMeta` sidecar states so `tick_entities_full_cached`
/// performs ZERO `entity_meta` hash probes per tick on normal farm simulations!
pub const EM_HAS_STATUS: u8 = 1 << 0;
pub const EM_HAS_PASSENGER: u8 = 1 << 1;
pub const EM_HAS_PORTAL_CD: u8 = 1 << 2;
/// Something only `Simulator::tick_living_extras` handles: love, a lead, an egg to lay.
pub const EM_HAS_LIVING: u8 = 1 << 3;
/// A mob with `NoAI`.
pub const EM_HAS_NO_AI: u8 = 1 << 4;

#[inline]
pub fn is_infested_block(blk: &Block) -> bool {
    matches!(
        blk,
        Block::Custom { id, .. }
            if matches!(
                id.as_str(),
                "infested_stone"
                    | "infested_cobblestone"
                    | "infested_stone_bricks"
                    | "infested_mossy_stone_bricks"
                    | "infested_cracked_stone_bricks"
                    | "infested_chiseled_stone_bricks"
                    | "infested_deepslate"
            )
    )
}

#[inline]
pub fn uninfested_to_infested(blk: &Block) -> Option<&'static str> {
    match blk {
        Block::Solid { material: Material::Stone } => Some("infested_stone"),
        Block::Solid { material: Material::Cobblestone } => Some("infested_cobblestone"),
        Block::Solid { material: Material::Deepslate } => Some("infested_deepslate"),
        Block::Custom { id, .. } => match id.as_str() {
            "stone" => Some("infested_stone"),
            "cobblestone" => Some("infested_cobblestone"),
            "stone_bricks" => Some("infested_stone_bricks"),
            "mossy_stone_bricks" => Some("infested_mossy_stone_bricks"),
            "cracked_stone_bricks" => Some("infested_cracked_stone_bricks"),
            "chiseled_stone_bricks" => Some("infested_chiseled_stone_bricks"),
            "deepslate" => Some("infested_deepslate"),
            _ => None,
        },
        _ => None,
    }
}

#[inline]
pub fn armadillo_shell_damage(dmg: f32) -> f32 {
    ((dmg - 1.0).max(0.0)) * 0.5
}

#[inline]
pub const fn is_undead_mob(mk: MobKind) -> bool {
    mk.is_undead_mob()
}

/// Wave 19 Bug #4: Vanilla Spider & CaveSpider (`Spider.canBeAffected`) plus all undead are 100% Poison-immune.
#[inline]
pub const fn is_poison_immune(mk: MobKind) -> bool {
    mk.is_undead_mob() || matches!(mk, MobKind::Spider | MobKind::CaveSpider)
}

/// Wave 19 Gap #6: Vanilla `#minecraft:snaps_goat_horn` solid block check.
pub fn is_snaps_goat_horn_block(b: &Block) -> bool {
    match b {
        Block::Solid {
            material: Material::Stone | Material::PackedIce | Material::OakLog,
        } => true,
        Block::Custom { id, .. } => {
            matches!(
                id.as_str(),
                "stone" | "packed_ice" | "iron_ore" | "coal_ore" | "copper_ore" | "emerald_ore"
            ) || id.ends_with("_log")
        }
        _ => false,
    }
}

/// Wave 19 Gap #5: Exact Mojang `CampfireBlock.isSmokeyPos` — scans `dy in 1..=5` below `hive_pos`
/// for a lit `campfire`/`soul_campfire` with zero full-cube solid occluders in between (carpets/trapdoors allow smoke!).
pub fn is_beehive_pacified(blocks: &BTreeMap<Pos, Block>, hive_pos: Pos) -> Option<Pos> {
    for dy in 1..=5 {
        let p = Pos::new(hive_pos.x, hive_pos.y - dy, hive_pos.z);
        let blk = get_block(blocks, p);
        if let Block::Custom { id, props, .. } = blk {
            if matches!(id.as_str(), "campfire" | "soul_campfire")
                && props.get("lit").map(String::as_str) != Some("false")
            {
                return Some(p);
            }
        }
        if blk.is_suffocating() {
            return None;
        }
    }
    None
}

/// Wave 19 Gap #4: Apply Resistance status reduction & Absorption HP buffer before depleting `health`.
pub fn apply_damage_with_status(
    base_dmg: f32,
    health: &mut f32,
    mob_id: u32,
    bypass_resistance: bool,
    entity_meta: &mut FastMap<u32, EntityMeta>,
) -> f32 {
    let mut dmg = base_dmg.max(0.0);
    if dmg <= 0.0 {
        return 0.0;
    }
    if let Some(m) = entity_meta.get_mut(&mob_id) {
        if !bypass_resistance && m.resistance_ticks > 0 {
            let mult = (1.0 - 0.2 * ((m.resistance_amp as f32) + 1.0)).max(0.0);
            dmg *= mult;
        }
        if dmg > 0.0 && m.absorption_hp > 0.0 {
            let absorbed = m.absorption_hp.min(dmg);
            m.absorption_hp -= absorbed;
            dmg -= absorbed;
        }
    }
    if dmg > 0.0 {
        *health -= dmg;
    }
    dmg
}

/// Wave 19 Gap #4: Vanilla Totem of Undying resurrection (`health <= 0` outside void when holding `totem_of_undying`).
pub fn try_totem_resurrection(
    health: &mut f32,
    mob_id: u32,
    pos_y: f64,
    rules: VersionRules,
    entity_meta: &mut FastMap<u32, EntityMeta>,
    meta_flags: &mut u8,
) -> bool {
    if !rules.has_evoker_and_totem || *health > 0.0 || pos_y < (rules.min_world_y as f64) {
        return false;
    }
    let has_totem = entity_meta.get(&mob_id).map(|m| {
        m.offhand_item.as_deref() == Some("totem_of_undying")
            || m.allay_held_item.as_deref() == Some("totem_of_undying")
    }).unwrap_or(false);
    if !has_totem {
        return false;
    }
    let m = entity_meta.entry(mob_id).or_default();
    if m.offhand_item.as_deref() == Some("totem_of_undying") {
        m.offhand_item = None;
    } else if m.allay_held_item.as_deref() == Some("totem_of_undying") {
        m.allay_held_item = None;
    }
    *health = 1.0;
    // Clear ALL active status effects before granting Totem buffs!
    m.poison_ticks = 0;
    m.wither_ticks = 0;
    m.weakness_ticks = 0;
    m.slowness_ticks = 0;
    m.levitation_ticks = 0;
    m.infested_ticks = 0;
    m.oozing_ticks = 0;
    m.weaving_ticks = 0;
    m.wind_charged_ticks = 0;
    m.glowing_ticks = 0;
    m.strength_ticks = 0;
    m.resistance_ticks = 0;
    m.swiftness_ticks = 0;
    m.water_breathing_ticks = 0;
    m.dolphins_grace_ticks = 0;
    // Vanilla Totem buffs: Regeneration II (900 GT), Absorption II (8.0 HP, 100 GT), Fire Resistance I (800 GT in 1.16+ & Bedrock)
    m.regeneration_ticks = 900;
    m.regeneration_amp = 1;
    m.absorption_ticks = 100;
    m.absorption_hp = 8.0;
    if rules.totem_grants_fire_resistance {
        m.fire_resistance_ticks = 800;
    }
    *meta_flags |= EM_HAS_STATUS;
    true
}

/// Wave 19 Gap #1: Spawn an `AreaEffectCloud` (Lingering Potion, Dragon Breath, or Status Creeper explosion).
pub fn make_area_effect_cloud(
    id: u32,
    pos: [f64; 3],
    effect: String,
    radius: f32,
    duration: u16,
    wait_time: u16,
    is_dragon_breath: bool,
) -> Entity {
    let rpt = if is_dragon_breath {
        4.0 / (duration.max(1) as f32)
    } else {
        -radius / (duration.max(1) as f32)
    };
    Entity {
        id,
        pos,
        vel: [0.0, 0.0, 0.0],
        kind: EntityKind::AreaEffectCloud {
            effect,
            radius,
            radius_per_tick: rpt,
            radius_on_use: -0.5,
            duration,
            wait_time,
            reapplication_delay: if is_dragon_breath { 10 } else { 20 },
            is_dragon_breath,
        },
        age: 0,
        on_ground: true,
        alive: true,
    }
}

/// Wave 19 Gap #3: Spawn vanilla Evoker Fangs spell (5+8 ring when `<= 3.0` blk or 16-fang line when `> 3.0` blk).
pub fn spawn_evoker_fangs_spell(
    caster_pos: [f64; 3],
    target_pos: [f64; 3],
    owner_id: u32,
    force_mode: Option<&str>,
    blocks: &BTreeMap<Pos, Block>,
    next_entity_id: &mut u32,
    out: &mut Vec<Entity>,
) -> Vec<u32> {
    let mut ids = Vec::new();
    let dx = target_pos[0] - caster_pos[0];
    let dz = target_pos[2] - caster_pos[2];
    let dist = (dx * dx + dz * dz).sqrt();
    let base_angle = crate::detmath::atan2(dz, dx);
    let snap_y = |x: f64, y_hint: f64, z: f64| -> f64 {
        let bx = x.floor() as i32;
        let bz = z.floor() as i32;
        let by = y_hint.floor() as i32;
        for dy in (-1..=2).rev() {
            let bp = Pos::new(bx, by + dy, bz);
            if get_block(blocks, bp).is_collidable() && !get_block(blocks, bp.offset(Dir::Up)).is_collidable() {
                return (by + dy + 1) as f64;
            }
        }
        y_hint
    };
    let use_ring = match force_mode {
        Some("fangs_ring") => true,
        Some("fangs_line") => false,
        _ => dist <= 3.0,
    };
    if use_ring {
        for k in 0..5 {
            let a = base_angle + (k as f64) * std::f64::consts::TAU / 5.0;
            let fx = caster_pos[0] + crate::detmath::cos(a) * 1.5;
            let fz = caster_pos[2] + crate::detmath::sin(a) * 1.5;
            let fy = snap_y(fx, caster_pos[1], fz);
            let fid = *next_entity_id;
            *next_entity_id += 1;
            out.push(Entity {
                id: fid,
                pos: [fx, fy, fz],
                vel: [0.0, 0.0, 0.0],
                kind: EntityKind::EvokerFangs { warmup: 0, life: 22, owner_id },
                age: 0,
                on_ground: true,
                alive: true,
            });
            ids.push(fid);
        }
        for k in 0..8 {
            let a = base_angle + (k as f64) * std::f64::consts::TAU / 8.0 + 0.3927;
            let fx = caster_pos[0] + crate::detmath::cos(a) * 2.5;
            let fz = caster_pos[2] + crate::detmath::sin(a) * 2.5;
            let fy = snap_y(fx, caster_pos[1], fz);
            let fid = *next_entity_id;
            *next_entity_id += 1;
            out.push(Entity {
                id: fid,
                pos: [fx, fy, fz],
                vel: [0.0, 0.0, 0.0],
                kind: EntityKind::EvokerFangs { warmup: 3, life: 22, owner_id },
                age: 0,
                on_ground: true,
                alive: true,
            });
            ids.push(fid);
        }
    } else {
        for k in 0..16u8 {
            let d = 1.25 * ((k as f64) + 1.0);
            let fx = caster_pos[0] + crate::detmath::cos(base_angle) * d;
            let fz = caster_pos[2] + crate::detmath::sin(base_angle) * d;
            let fy = snap_y(fx, target_pos[1], fz);
            let fid = *next_entity_id;
            *next_entity_id += 1;
            out.push(Entity {
                id: fid,
                pos: [fx, fy, fz],
                vel: [0.0, 0.0, 0.0],
                kind: EntityKind::EvokerFangs { warmup: k, life: 22, owner_id },
                age: 0,
                on_ground: true,
                alive: true,
            });
            ids.push(fid);
        }
    }
    ids
}

/// Wave 19 Gap #3: Spawn batch of 3 Vexes with exact vanilla `30..=119s` (`600..=2380 GT`) starvation lifetime.
pub fn spawn_evoker_vex_batch(
    caster_pos: [f64; 3],
    next_entity_id: &mut u32,
    entity_meta: &mut FastMap<u32, EntityMeta>,
    meta_flags: &mut u8,
    rng: &mut u64,
    out: &mut Vec<Entity>,
) -> Vec<u32> {
    let mut ids = Vec::with_capacity(3);
    let offsets = [[-0.5, 1.2, 0.0], [0.5, 1.2, 0.0], [0.0, 1.4, 0.5]];
    for off in offsets {
        let vid = *next_entity_id;
        *next_entity_id += 1;
        let life_gt = (20 * (30 + (splitmix64(rng) % 90))) as u16; // 600..=2380 GT!
        out.push(Entity::new_mob(
            vid,
            [caster_pos[0] + off[0], caster_pos[1] + off[1], caster_pos[2] + off[2]],
            [0.0, 0.04, 0.0],
            MobKind::Vex,
        ));
        entity_meta.entry(vid).or_default().vex_life_ticks = Some(life_gt);
        *meta_flags |= EM_HAS_STATUS;
        ids.push(vid);
    }
    ids
}

/// Extract the primary active status effect & half remaining duration from a Creeper for explosion cloud spawning.
pub fn creeper_status_cloud_effect(m: &EntityMeta) -> Option<(&'static str, u16)> {
    if m.poison_ticks > 0 { return Some(("poison", (m.poison_ticks / 2).max(20))); }
    if m.slowness_ticks > 0 { return Some(("slowness", (m.slowness_ticks / 2).max(20))); }
    if m.weakness_ticks > 0 { return Some(("weakness", (m.weakness_ticks / 2).max(20))); }
    if m.wither_ticks > 0 { return Some(("wither", (m.wither_ticks / 2).max(20))); }
    if m.regeneration_ticks > 0 { return Some(("regeneration", (m.regeneration_ticks / 2).max(20))); }
    if m.swiftness_ticks > 0 { return Some(("swiftness", (m.swiftness_ticks / 2).max(20))); }
    if m.strength_ticks > 0 { return Some(("strength", (m.strength_ticks / 2).max(20))); }
    if m.resistance_ticks > 0 { return Some(("resistance", (m.resistance_ticks / 2).max(20))); }
    if m.fire_resistance_ticks > 0 { return Some(("fire_resistance", (m.fire_resistance_ticks / 2).max(20))); }
    if m.water_breathing_ticks > 0 { return Some(("water_breathing", (m.water_breathing_ticks / 2).max(20))); }
    if m.levitation_ticks > 0 { return Some(("levitation", (m.levitation_ticks / 2).max(20))); }
    if m.oozing_ticks > 0 { return Some(("oozing", (m.oozing_ticks / 2).max(20))); }
    if m.weaving_ticks > 0 { return Some(("weaving", (m.weaving_ticks / 2).max(20))); }
    if m.wind_charged_ticks > 0 { return Some(("wind_charged", (m.wind_charged_ticks / 2).max(20))); }
    if m.infested_ticks > 0 { return Some(("infested", (m.infested_ticks / 2).max(20))); }
    None
}

/// Exact vanilla `PointedDripstoneBlock` vertical column `thickness` sync (`tip`, `tip_merge`, `frustum`, `middle`, `base`).
pub fn recompute_dripstone_thickness_column(
    blocks: &mut BTreeMap<Pos, Block>,
    anchor: Pos,
    changed: &mut Vec<Pos>,
    dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
) {
    let mut y_lo = anchor.y;
    for _ in 0..16 {
        let p = Pos::new(anchor.x, y_lo - 1, anchor.z);
        if matches!(get_block(blocks, p), Block::Custom { id, .. } if id == "pointed_dripstone") {
            y_lo -= 1;
        } else {
            break;
        }
    }
    let mut y_hi = anchor.y;
    for _ in 0..16 {
        let p = Pos::new(anchor.x, y_hi + 1, anchor.z);
        if matches!(get_block(blocks, p), Block::Custom { id, .. } if id == "pointed_dripstone") {
            y_hi += 1;
        } else {
            break;
        }
    }
    for y in y_lo..=y_hi {
        let p = Pos::new(anchor.x, y, anchor.z);
        let dir_is_down = match get_block(blocks, p) {
            Block::Custom { id, props, .. } if id == "pointed_dripstone" => {
                props.get("vertical_direction").map(String::as_str) == Some("down")
            }
            _ => continue,
        };
        let tip_step: i32 = if dir_is_down { -1 } else { 1 };
        let base_step: i32 = -tip_step;
        let ahead_p = Pos::new(anchor.x, y + tip_step, anchor.z);
        let ahead_state = match get_block(blocks, ahead_p) {
            Block::Custom { id, props, .. } if id == "pointed_dripstone" => {
                Some(props.get("vertical_direction").map(String::as_str) == Some("down"))
            }
            _ => None,
        };
        let new_thick: &'static str = match ahead_state {
            Some(ahead_down) if ahead_down != dir_is_down => "tip_merge",
            None => "tip",
            Some(_) => {
                // Check if 1 step ahead is itself a free `tip` (no same-direction dripstone 2 steps ahead)
                let ahead2_p = Pos::new(anchor.x, y + tip_step * 2, anchor.z);
                let ahead2_same = match get_block(blocks, ahead2_p) {
                    Block::Custom { id, props, .. } if id == "pointed_dripstone" => {
                        (props.get("vertical_direction").map(String::as_str) == Some("down")) == dir_is_down
                    }
                    _ => false,
                };
                if !ahead2_same {
                    "frustum"
                } else {
                    let behind_p = Pos::new(anchor.x, y + base_step, anchor.z);
                    let behind_same = match get_block(blocks, behind_p) {
                        Block::Custom { id, props, .. } if id == "pointed_dripstone" => {
                            (props.get("vertical_direction").map(String::as_str) == Some("down")) == dir_is_down
                        }
                        _ => false,
                    };
                    if !behind_same {
                        "base"
                    } else {
                        "middle"
                    }
                }
            }
        };
        let cur_thick = match get_block(blocks, p) {
            Block::Custom { props, .. } => props.get("thickness").map(String::as_str).unwrap_or(""),
            _ => "",
        };
        if cur_thick != new_thick {
            note_dirty_opt(dirty_orig, blocks, p);
            if let Some(Block::Custom { props, .. }) = blocks.get_mut(&p) {
                props.insert("thickness".into(), new_thick.into());
            }
            changed.push(p);
        }
    }
}

#[inline]
pub fn recompute_entity_meta_flags(meta: &FastMap<u32, EntityMeta>) -> u8 {
    let mut f = 0u8;
    for m in meta.values() {
        if m.freeze_ticks > 0
            || m.wither_ticks > 0
            || m.infested_ticks > 0
            || m.oozing_ticks > 0
            || m.weaving_ticks > 0
            || m.wind_charged_ticks > 0
            || m.dismount_cooldown > 0
            || m.wind_launch_y.is_some()
            || m.resin_cooldown > 0
            || m.weakness_ticks > 0
            || m.glowing_ticks > 0
            || m.warden_sonic_cd > 0
            || m.boots.is_some()
            || m.leather_armor_pieces > 0
            || m.arrow_on_fire
            || m.slowness_ticks > 0
            || m.poison_ticks > 0
            || m.frost_walker_level > 0
            || m.silverfish_call_ticks > 0
            || m.gold_armor_pieces > 0
            || m.piglin_angry_ticks > 0
            || m.armadillo_rolled
            || m.scute_shed_timer > 0
            || m.fireball_reflected
            || m.arrow_shooter_kind.is_some()
            || m.air_lost > 0
            || m.drown_dmg_timer > 0
            || m.water_breathing_ticks > 0
            || m.fire_resistance_ticks > 0
            || m.swiftness_ticks > 0
            || m.levitation_ticks > 0
            || m.dolphins_grace_ticks > 0
            || m.witch_drink_ticks > 0
            || m.witch_drinking_potion.is_some()
            || m.blaze_attack_step > 0
            || m.blaze_charge_ticks > 0
            || m.zombified_piglin_anger > 0
            || m.last_hurt_by_player_ticks > 0
            || m.shulker_peek > 0
            || m.shulker_bullet_target.is_some()
            || m.dolphin_dry_ticks > 0
            || m.strider_shivering
            || m.sniffer_dig_ticks > 0
            || m.sniffer_cooldown > 0
            || m.enderman_held_block.is_some()
            || m.underwater_tnt
            || m.helmet.as_deref() == Some("turtle_helmet")
            || m.allay_duplication_cooldown > 0
            || m.fatal_poison_ticks > 0
            || m.hunger_ticks > 0
            || m.axolotl_dry_ticks > 0
            || m.play_dead_ticks > 0
            || m.mining_fatigue_ticks > 0
            || m.rabbit_more_carrot_ticks > 0
            || m.arrow_piercing > 0
            || m.arrow_is_spectral
            || m.shield_raised_ticks > 0
            || m.shield_disabled_ticks > 0
            || m.trident_impaling > 0
            || m.trident_loyalty > 0
            || m.trident_returning
            || m.strength_ticks > 0
            || m.resistance_ticks > 0
            || m.absorption_ticks > 0
            || m.regeneration_ticks > 0
            || m.evoker_spell_cd > 0
            || m.evoker_vex_cd > 0
            || m.evoker_wololo_cd > 0
            || m.ravager_attack_cd > 0
            || m.goat_ram_cd > 0
            || m.bee_angry_ticks > 0
            || m.bee_has_stung
            || m.vex_life_ticks.is_some()
            || m.breed_cooldown > 0
        {
            f |= EM_HAS_STATUS;
        }
        if m.passenger.is_some() || m.passenger2.is_some() || m.vehicle.is_some() {
            f |= EM_HAS_PASSENGER;
        }
        if m.portal_cooldown > 0 {
            f |= EM_HAS_PORTAL_CD;
        }
        if m.in_love_ticks > 0 || m.tamed || m.has_egg || m.frog_pregnant || m.leash_holder.is_some() || m.leash_knot.is_some() {
            f |= EM_HAS_LIVING;
        }
        if m.no_ai {
            f |= EM_HAS_NO_AI;
        }
        if f == (EM_HAS_STATUS | EM_HAS_PASSENGER | EM_HAS_PORTAL_CD | EM_HAS_LIVING | EM_HAS_NO_AI) {
            break;
        }
    }
    f
}

#[inline]
pub fn stuck_projectile_still_supported_fast(
    blocks: &BTreeMap<Pos, Block>,
    fg: Option<&DenseGrid3D<FastCell>>,
    pos: [f64; 3],
) -> bool {
    let bp = Pos::new(pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32);
    for cand in [
        bp,
        bp.offset(Dir::Down),
        bp.offset(Dir::Up),
        bp.offset(Dir::North),
        bp.offset(Dir::South),
        bp.offset(Dir::East),
        bp.offset(Dir::West),
    ] {
        if let Some(g) = fg {
            if let Some(&c) = g.get(cand) {
                if !c.is_collidable() && c.tag() != crate::mechanics::FC_FALLBACK {
                    continue;
                }
                if c.is_full_cube() {
                    let fx = pos[0] - (cand.x as f64);
                    let fy = pos[1] - (cand.y as f64);
                    let fz = pos[2] - (cand.z as f64);
                    if fx + 0.16 >= 0.0
                        && fx - 0.16 <= 1.0
                        && fy + 0.16 >= 0.0
                        && fy - 0.16 <= 1.0
                        && fz + 0.16 >= 0.0
                        && fz - 0.16 <= 1.0
                    {
                        return true;
                    }
                    continue;
                }
            }
        }
        if let Some((bmin, bmax)) = get_block(blocks, cand).collision_aabb_in(blocks, cand) {
            let fx = pos[0] - (cand.x as f64);
            let fy = pos[1] - (cand.y as f64);
            let fz = pos[2] - (cand.z as f64);
            if fx + 0.16 >= bmin[0]
                && fx - 0.16 <= bmax[0]
                && fy + 0.16 >= bmin[1]
                && fy - 0.16 <= bmax[1]
                && fz + 0.16 >= bmin[2]
                && fz - 0.16 <= bmax[2]
            {
                return true;
            }
        }
    }
    false
}

/// Exact Mojang Enderman random ±32 XZ / ±16 Y teleport (64 attempts; double carpet / fluid blocked)!
pub fn try_enderman_random_teleport(
    ent: &mut Entity,
    blocks: &BTreeMap<Pos, Block>,
    min_world_y: i32,
    rng_state: &mut u64,
    vibrations: &mut Vec<(Pos, u8)>,
) -> bool {
    let feet_bp = ent.block_pos();
    let is_carpet = |b: &Block| matches!(b, Block::Custom { id, .. } if id == "carpet" || id.ends_with("_carpet"));
    for _ in 0..64 {
        let r1 = splitmix64(rng_state);
        let r2 = splitmix64(rng_state);
        let rx = feet_bp.x + ((r1 & 63) as i32) - 32;
        let rz = feet_bp.z + (((r1 >> 8) & 63) as i32) - 32;
        let mut ry = feet_bp.y + (((r2 & 31) as i32) - 16);
        let mut steps = 0;
        while ry > min_world_y && steps < 24 {
            let below = get_block(blocks, Pos::new(rx, ry - 1, rz));
            if below.is_collidable() || is_carpet(below) {
                break;
            }
            ry -= 1;
            steps += 1;
        }
        let cand = Pos::new(rx, ry, rz);
        if cand == feet_bp {
            continue;
        }
        let floor = get_block(blocks, cand.offset(Dir::Down));
        let floor_ok = floor.is_collidable() && !is_carpet(floor);
        let b0 = get_block(blocks, cand);
        let b1 = get_block(blocks, cand.add(0, 1, 0));
        let b2 = get_block(blocks, cand.add(0, 2, 0));
        if floor_ok && b0.is_air() && b1.is_air() && b2.is_air() {
            ent.pos = [cand.x as f64 + 0.5, cand.y as f64, cand.z as f64 + 0.5];
            ent.vel = [0.0, 0.0, 0.0];
            ent.on_ground = true;
            vibrations.push((cand, VIB_TELEPORT));
            return true;
        }
    }
    false
}

/// Shared vanilla Mojang Slime / MagmaCube death split (`2..=4` children of `size / 2` with `(size/2)^2` HP)!
pub fn spawn_slime_split_children(
    mob_type: MobKind,
    pos: [f64; 3],
    split_sz: u8,
    next_entity_id: &mut u32,
    entity_meta: &mut FastMap<u32, EntityMeta>,
    rng_state: &mut u64,
    out_spawned: &mut Vec<Entity>,
) {
    if !matches!(mob_type, MobKind::Slime | MobKind::MagmaCube) || split_sz <= 1 {
        return;
    }
    let next_sz = (split_sz / 2).max(1);
    let child_hp = (next_sz as f32) * (next_sz as f32);
    let count = 2usize + (splitmix64(rng_state) % 3) as usize; // Exact vanilla 2..=4 split!
    let spread = 0.25 * (split_sz as f64) * 0.5;
    for k in 0..count {
        let ox = if (k & 1) == 0 { -spread } else { spread };
        let oz = if k >= 2 { spread } else { -spread * 0.5 };
        let cid = *next_entity_id;
        *next_entity_id += 1;
        let mut child = Entity::new_mob(
            cid,
            [pos[0] + ox, pos[1] + 0.1, pos[2] + oz],
            [ox * 0.35, 0.15, oz * 0.35],
            mob_type,
        );
        if let EntityKind::Mob { health: ref mut ch, max_health: ref mut cmh, .. } = child.kind {
            *ch = child_hp;
            *cmh = child_hp;
        }
        entity_meta.entry(cid).or_default().slime_size = next_sz;
        out_spawned.push(child);
    }
}

/// Presence flags passed by `Simulator` so `tick_entities_full_fast` skips O(N) dirt/fluid/cactus/catalyst/dripleaf checks when absent!
#[derive(Debug, Clone, Copy)]
pub struct WorldFastFlags {
    pub has_fluids: bool,
    pub has_dirt: bool,
    pub has_grass_block: bool,
    pub has_cactus: bool,
    pub has_nether_portal: bool,
    pub has_end_portal: bool,
    pub has_hoppers: bool,
    pub has_sculk_catalyst: bool,
    pub has_big_dripleaf: bool,
    pub has_redstone_ore: bool,
    pub has_slippery_blocks: bool,
}

impl Default for WorldFastFlags {
    fn default() -> Self {
        Self {
            has_fluids: true,
            has_dirt: true,
            has_grass_block: true,
            has_cactus: true,
            has_nether_portal: true,
            has_end_portal: true,
            has_hoppers: true,
            has_sculk_catalyst: true,
            has_big_dripleaf: true,
            has_redstone_ore: true,
            has_slippery_blocks: true,
        }
    }
}

/// Side-channel Wave 11–20 physics events consumed by `Simulator` (zero allocations when unused!).
#[derive(Debug, Default, Clone)]
pub struct PhysicsStepExtra {
    pub dripleaf_stepped: Vec<Pos>,
    pub dripleaf_proj_hit: Vec<Pos>,
    /// `(catalyst_pos, death_block_pos, xp_value)` for intercepted mob deaths!
    pub catalyst_kills: Vec<(Pos, Pos, u16)>,
    /// Channeling Trident strikes during Thunder under open sky!
    pub lightning_strikes: Vec<Pos>,
    /// Redstone Ore / Deepslate Redstone Ore cells newly lit by entity step or projectile hit!
    pub redstone_ore_lit: Vec<Pos>,
    /// Buttons (`(pos, is_wood)`) pressed by Wind Bursts that require scheduled `ButtonRelease`!
    pub wind_pressed_buttons: Vec<(Pos, bool)>,
    /// Wave 15: Positions where `SmallFireball` hit air/obsidian and should try Nether Portal ignition!
    pub portal_ignitions: Vec<Pos>,
    /// Wave 15: Positions where falling `Scaffolding` landed and need `ScaffoldingTick`!
    pub scaffolding_ticks: Vec<Pos>,
    /// Wave 15: Positions where `fire` was placed and need `FireTick`!
    pub fire_ticks: Vec<Pos>,
    /// Wave 16: `(pos, entity_kind)` for entities entering `end_portal` blocks!
    pub end_portal_transfers: Vec<(Pos, String)>,
    /// Wave 16: Positions of campfires newly ignited by flaming arrows!
    pub campfires_lit: Vec<Pos>,
    /// Wave 17: Positions where Frost Walker boots froze Water -> `frosted_ice` (need `TickKind::FrostedIceMelt`).
    pub frosted_ice_places: Vec<Pos>,
    /// Wave 15 Perf P3: true iff any entity died or spawned (lets `Simulator` skip `compute_entity_presence_mask`!).
    pub entities_changed: bool,
    /// Wave 20 Gap #10: XP collected by player (`env.player_pos`) for Mending repair + XP pool!
    pub xp_collected: u32,
    /// Wave 20 Gap #4: Axolotl kill-assist Regeneration I ticks & Mining Fatigue clear signal!
    pub axolotl_assist_regen: u16,
    pub axolotl_cleared_fatigue: bool,
}

impl PhysicsStepExtra {
    #[inline]
    pub fn clear(&mut self) {
        self.dripleaf_stepped.clear();
        self.dripleaf_proj_hit.clear();
        self.catalyst_kills.clear();
        self.lightning_strikes.clear();
        self.redstone_ore_lit.clear();
        self.wind_pressed_buttons.clear();
        self.portal_ignitions.clear();
        self.scaffolding_ticks.clear();
        self.fire_ticks.clear();
        self.end_portal_transfers.clear();
        self.campfires_lit.clear();
        self.frosted_ice_places.clear();
        self.entities_changed = false;
        self.xp_collected = 0;
        self.axolotl_assist_regen = 0;
        self.axolotl_cleared_fatigue = false;
    }
}

/// Exact vanilla Mojang `MinecartTNT.explode(double speedSqr)`:
/// `power = 4.0 + rand[0..1) * 1.5 * sqrt(min(speed_sq, 5.0))`.
#[inline]
pub fn tnt_minecart_power(speed_sq: f64, rng: &mut u64) -> f32 {
    let clamped = speed_sq.clamp(0.0, 5.0);
    let r = ((splitmix64(rng) & 0xFFFF) as f64) / 65536.0;
    (4.0 + r * 1.5 * clamped.sqrt()) as f32
}

/// Exact vanilla Minecraft 13 Villager Job-Site Workstations -> Profession mapping.
#[inline]
pub fn workstation_profession(blk: &Block) -> Option<&'static str> {
    match blk {
        Block::Container { kind: ContainerKind::Barrel, .. } => Some("fisherman"),
        Block::Container { kind: ContainerKind::Composter, .. } => Some("farmer"),
        Block::Container { kind: ContainerKind::Lectern, .. } => Some("librarian"),
        Block::Container { kind: ContainerKind::Cauldron, .. } => Some("leatherworker"),
        Block::Custom { id, .. } => match id.as_str() {
            "barrel" => Some("fisherman"),
            "composter" => Some("farmer"),
            "lectern" => Some("librarian"),
            "cauldron" | "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron" => Some("leatherworker"),
            "blast_furnace" => Some("armorer"),
            "smoker" => Some("butcher"),
            "cartography_table" => Some("cartographer"),
            "brewing_stand" => Some("cleric"),
            "fletching_table" => Some("fletcher"),
            "stonecutter" => Some("mason"),
            "loom" => Some("shepherd"),
            "smithing_table" => Some("toolsmith"),
            "grindstone" => Some("weaponsmith"),
            _ => None,
        },
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tick_entities_full(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    inventories: &mut BTreeMap<Pos, Inventory>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    items_lost: &mut u32,
    env: &WorldEnvironment,
    version: MinecraftVersion,
    pearl_teleports: &mut Vec<[f64; 3]>,
    entity_meta: &mut FastMap<u32, EntityMeta>,
    portal_triggers: &mut Vec<(Pos, String)>,
) -> (Vec<Pos>, Vec<ExplosionRecord>, Vec<(Pos, u8)>) {
    let mut inv_changed = Vec::new();
    let (mut ch, exps, vibs) = tick_entities_full_fast(
        gt,
        blocks,
        inventories,
        entities,
        next_entity_id,
        items_lost,
        env,
        version,
        pearl_teleports,
        entity_meta,
        portal_triggers,
        &mut inv_changed,
        WorldFastFlags::default(),
    );
    ch.extend(inv_changed);
    (ch, exps, vibs)
}

#[allow(clippy::too_many_arguments)]
pub fn tick_entities_full_fast(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    inventories: &mut BTreeMap<Pos, Inventory>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    items_lost: &mut u32,
    env: &WorldEnvironment,
    version: MinecraftVersion,
    pearl_teleports: &mut Vec<[f64; 3]>,
    entity_meta: &mut FastMap<u32, EntityMeta>,
    portal_triggers: &mut Vec<(Pos, String)>,
    inv_changed: &mut Vec<Pos>,
    fast_flags: WorldFastFlags,
) -> (Vec<Pos>, Vec<ExplosionRecord>, Vec<(Pos, u8)>) {
    let empty_wl = BTreeSet::new();
    let mut meta_flags = recompute_entity_meta_flags(entity_meta);
    tick_entities_full_cached(
        gt,
        blocks,
        inventories,
        entities,
        next_entity_id,
        items_lost,
        env,
        version,
        pearl_teleports,
        entity_meta,
        portal_triggers,
        inv_changed,
        fast_flags,
        None,
        &empty_wl,
        None,
        &mut meta_flags,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn tick_entities_full_cached(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    inventories: &mut BTreeMap<Pos, Inventory>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    items_lost: &mut u32,
    env: &WorldEnvironment,
    version: MinecraftVersion,
    pearl_teleports: &mut Vec<[f64; 3]>,
    entity_meta: &mut FastMap<u32, EntityMeta>,
    portal_triggers: &mut Vec<(Pos, String)>,
    inv_changed: &mut Vec<Pos>,
    fast_flags: WorldFastFlags,
    caches: Option<PhysicsCaches<'_>>,
    waterlogged: &BTreeSet<Pos>,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
    meta_flags: &mut u8,
    mut extra: Option<&mut PhysicsStepExtra>,
) -> (Vec<Pos>, Vec<ExplosionRecord>, Vec<(Pos, u8)>) {
    let fg_opt = caches.and_then(|c| c.fast_grid);
    let rules = version.rules();
    let mut changed = Vec::new();
    let mut explosions = Vec::new();
    let mut vibrations = Vec::new();
    let mut explode_events: Vec<([f64; 3], f32, ExplosionOpts)> = Vec::new();
    let mut phys_rng: u64 = env.world_seed.map(|s| s as u64).unwrap_or(0x517C_C1B7_2722_0A95)
        ^ gt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut wind_bursts: Vec<([f64; 3], f64)> = Vec::new();
    let mut newly_spawned: Vec<Entity> = Vec::new();
    // Mob entity IDs damaged by external sources (arrows/tridents/fireballs/anvils/iron golem/etc.) this tick!
    let mut external_damaged_mobs: Vec<u32> = Vec::new();

    // Deterministic grass regrowth on dirt adjacent to grass_block (every 25 GT, authentic auto wool farm cycle!)
    // Wave 20 Perf P1.3: Gate on `has_grass_block` so builds with Dirt but no GrassBlock (like `qc_tree_farm_utf`) skip O(B) scan!
    if fast_flags.has_dirt && fast_flags.has_grass_block && gt > 0 && gt % 25 == 0 {
        let dirt_to_regrow: Vec<Pos> = blocks
            .iter()
            .filter_map(|(&p, b)| {
                if !b.is_dirt() {
                    return None;
                }
                let above = get_block(blocks, p.offset(Dir::Up));
                if above.is_collidable() {
                    return None;
                }
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            if dx == 0 && dy == 0 && dz == 0 {
                                continue;
                            }
                            if get_block(blocks, p.add(dx, dy, dz)).is_grass_block() {
                                return Some(p);
                            }
                        }
                    }
                }
                None
            })
            .collect();
        for gp in dirt_to_regrow {
            note_dirty_opt(&mut dirty_orig, blocks, gp);
            blocks.insert(gp, Block::solid_mat(Material::GrassBlock));
            changed.push(gp);
        }
    }

    // Compute world max Y LAZILY only when an undead mob actually checks sunlight (avoids O(B) scan every tick!)
    let mut max_world_y_cache: Option<i32> = None;

    // Only allocate entity cramming map when >= 24 entities exist (cramming threshold is > 24!)
    let mob_cell_counts: Option<FastMap<Pos, usize>> = if entities.len() >= 24 {
        let mut map = fast_map();
        for e in entities.iter() {
            if e.alive
                && matches!(
                    e.kind,
                    EntityKind::Mob { .. } | EntityKind::Minecart { .. } | EntityKind::Boat { .. }
                )
            {
                *map.entry(e.block_pos()).or_insert(0) += 1;
            }
        }
        Some(map)
    } else {
        None
    };

    #[derive(Clone, Copy)]
    enum EntityDispatch {
        FallingBlock(GravityKind),
        PrimedTnt(u16),
        Item,
        Arrow(bool),
        Projectile(ProjectileKind, bool),
        Minecart {
            axis: RailAxis,
            variant: MinecartKind,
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
        Boat,
        ItemFrame,
        ArmorStand,
        XpOrb,
        EndCrystal,
        AreaEffectCloud,
        EvokerFangs,
    }

    let orig_len = entities.len();
    for i in 0..orig_len {
        if !entities[i].alive {
            continue;
        }
        entities[i].age += 1;

        let dispatch = match &entities[i].kind {
            EntityKind::FallingBlock { kind } => EntityDispatch::FallingBlock(*kind),
            EntityKind::PrimedTnt { fuse } => EntityDispatch::PrimedTnt(*fuse),
            EntityKind::Item { .. } => EntityDispatch::Item,
            EntityKind::Arrow { stuck } => EntityDispatch::Arrow(*stuck),
            EntityKind::Projectile { kind, stuck } => EntityDispatch::Projectile(*kind, *stuck),
            EntityKind::Minecart { axis, variant, fuse, .. } => EntityDispatch::Minecart {
                axis: *axis,
                variant: *variant,
                fuse: *fuse,
            },
            EntityKind::Mob {
                mob_type,
                health,
                max_health,
                sheared,
                baby,
                ai_timer,
                fall_distance,
                hurt_cooldown,
                on_fire,
            } => EntityDispatch::Mob {
                mob_type: *mob_type,
                health: *health,
                max_health: *max_health,
                sheared: *sheared,
                baby: *baby,
                ai_timer: *ai_timer,
                fall_distance: *fall_distance,
                hurt_cooldown: *hurt_cooldown,
                on_fire: *on_fire,
            },
            EntityKind::Boat { .. } => EntityDispatch::Boat,
            EntityKind::ItemFrame { .. } => EntityDispatch::ItemFrame,
            EntityKind::ArmorStand => EntityDispatch::ArmorStand,
            EntityKind::XpOrb { .. } => EntityDispatch::XpOrb,
            EntityKind::EndCrystal { .. } => EntityDispatch::EndCrystal,
            EntityKind::AreaEffectCloud { .. } => EntityDispatch::AreaEffectCloud,
            EntityKind::EvokerFangs { .. } => EntityDispatch::EvokerFangs,
        };

        match dispatch {
            EntityDispatch::FallingBlock(kind) => {
                let cur_bp = entities[i].block_pos();
                if let GravityKind::ConcretePowder(col) = kind {
                    if is_water_at(get_block(blocks, cur_bp), cur_bp, waterlogged) {
                        note_dirty_opt(&mut dirty_orig, blocks, cur_bp);
                        blocks.insert(
                            cur_bp,
                            Block::Solid {
                                material: Material::Concrete(col),
                            },
                        );
                        entities[i].alive = false;
                        changed.push(cur_bp);
                        vibrations.push((cur_bp, VIB_BLOCK_PLACE));
                        continue;
                    }
                }

                entities[i].vel[1] -= 0.04;
                if fast_flags.has_fluids {
                    let flow = fluid_flow_vector(blocks, cur_bp);
                    entities[i].vel[0] += flow[0];
                    entities[i].vel[1] += flow[1];
                    entities[i].vel[2] += flow[2];
                }

                let eid_fb = entities[i].id;
                let pre_y = entities[i].pos[1];
                move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                // The move that lands does not count (vanilla `checkFallDamage`).
                if !entities[i].on_ground && entities[i].pos[1] < pre_y {
                    entity_meta.entry(eid_fb).or_default().fall_distance += (pre_y - entities[i].pos[1]) as f32;
                }

                entities[i].vel[0] *= 0.98;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= 0.98;

                let void_y = rules.min_world_y as f64;
                if entities[i].on_ground || entities[i].pos[1] < void_y {
                    let land_pos = Pos::new(
                        entities[i].pos[0].floor() as i32,
                        entities[i].pos[1].floor() as i32,
                        entities[i].pos[2].floor() as i32,
                    );
                    let fb_fall = entity_meta.get(&eid_fb).map(|m| m.fall_distance).unwrap_or(0.0);
                    entities[i].alive = false;
                    if entities[i].pos[1] >= void_y {
                        // Exact Mojang Falling Anvil & Falling Pointed Dripstone crush damage:
                        // i = ceil(fall_distance - 1.0), dmg = min(40.0, i * 2.0), helmet 0.75x + durability wear!
                        let fall_steps = (fb_fall - 1.0).ceil().max(0.0) as i32;
                        if (kind.is_anvil() || kind == GravityKind::PointedDripstone) && fb_fall > 1.0 && fall_steps > 0 {
                            let base_dmg = ((fall_steps as f32) * 2.0).min(40.0);
                            let lx = land_pos.x as f64 + 0.5;
                            let ly = land_pos.y as f64;
                            let lz = land_pos.z as f64 + 0.5;
                            for j in 0..orig_len {
                                if j == i || !entities[j].alive {
                                    continue;
                                }
                                let hw = entities[j].half_width() + 0.5;
                                if (entities[j].pos[0] - lx).abs() <= hw
                                    && (entities[j].pos[2] - lz).abs() <= hw
                                    && entities[j].pos[1] >= ly - 0.5
                                    && entities[j].pos[1] <= ly + 1.2
                                {
                                    let victim_id = entities[j].id;
                                    if let EntityKind::Mob { health, hurt_cooldown, .. } = &mut entities[j].kind {
                                        let mut dmg = base_dmg;
                                        if let Some(vm) = entity_meta.get_mut(&victim_id) {
                                            if let Some(ref helm) = vm.helmet {
                                                let is_armor_helm = helm.ends_with("_helmet");
                                                if is_armor_helm {
                                                    dmg *= 0.75;
                                                    if vm.helmet_durability < u16::MAX {
                                                        let wear = dmg.ceil().max(1.0) as u16;
                                                        vm.helmet_durability = vm.helmet_durability.saturating_sub(wear);
                                                        if vm.helmet_durability == 0 {
                                                            vm.helmet = None;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        *health -= dmg;
                                        *hurt_cooldown = 10;
                                        external_damaged_mobs.push(victim_id);
                                    }
                                }
                            }
                        }

                        let existing = get_block(blocks, land_pos).clone();
                        if kind == GravityKind::PointedDripstone
                            || !existing.is_replaceable_by_falling()
                        {
                            let id = *next_entity_id;
                            *next_entity_id += 1;
                            newly_spawned.push(Entity {
                                id,
                                pos: [land_pos.x as f64 + 0.5, land_pos.y as f64 + 0.25, land_pos.z as f64 + 0.5],
                                vel: [0.0, 0.05, 0.0],
                                kind: EntityKind::Item {
                                    name: kind.as_str(),
                                    count: 1,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            vibrations.push((land_pos, VIB_BLOCK_DESTROY));
                        } else if kind.is_anvil() {
                            // Exact vanilla Anvil landing chipping: prob = 0.05 + 0.05 * ceil(fall - 1)
                            // Anvil -> ChippedAnvil -> DamagedAnvil -> Shatter (Air, ZERO item drop!)
                            let chip_chance = if fb_fall > 1.0 && fall_steps > 0 {
                                (0.05 + (fall_steps as f64) * 0.05).min(1.0)
                            } else {
                                0.0
                            };
                            let roll = ((splitmix64(&mut phys_rng) & 0xFFFF) as f64) / 65536.0;
                            let next_stage = if chip_chance > 0.0 && roll < chip_chance {
                                match kind {
                                    GravityKind::Anvil => Some(GravityKind::ChippedAnvil),
                                    GravityKind::ChippedAnvil => Some(GravityKind::DamagedAnvil),
                                    _ => None, // DamagedAnvil shatters into Air with 0 drops!
                                }
                            } else {
                                Some(kind)
                            };
                            if let Some(st) = next_stage {
                                note_dirty_opt(&mut dirty_orig, blocks, land_pos);
                                blocks.insert(land_pos, Block::Falling { kind: st });
                                changed.push(land_pos);
                                vibrations.push((land_pos, VIB_BLOCK_PLACE));
                            } else {
                                vibrations.push((land_pos, VIB_BLOCK_DESTROY));
                            }
                        } else if kind == GravityKind::Scaffolding {
                            note_dirty_opt(&mut dirty_orig, blocks, land_pos);
                            let mut sp = BTreeMap::new();
                            sp.insert("distance".into(), "0".into());
                            sp.insert("bottom".into(), "false".into());
                            blocks.insert(land_pos, Block::custom("scaffolding", sp));
                            changed.push(land_pos);
                            if let Some(ex) = extra.as_deref_mut() {
                                ex.scaffolding_ticks.push(land_pos);
                            }
                            vibrations.push((land_pos, VIB_BLOCK_PLACE));
                        } else {
                            let placed = if let GravityKind::ConcretePowder(col) = kind {
                                if [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up]
                                    .iter()
                                    .any(|&d| {
                                        let np = land_pos.offset(d);
                                        is_water_at(get_block(blocks, np), np, waterlogged)
                                    })
                                {
                                    Block::Solid { material: Material::Concrete(col) }
                                } else {
                                    Block::Falling { kind }
                                }
                            } else if kind == GravityKind::DragonEgg {
                                Block::custom("dragon_egg", BTreeMap::new())
                            } else {
                                Block::Falling { kind }
                            };
                            note_dirty_opt(&mut dirty_orig, blocks, land_pos);
                            blocks.insert(land_pos, placed);
                            changed.push(land_pos);
                            vibrations.push((land_pos, VIB_BLOCK_PLACE));
                        }
                    }
                }
            }
            EntityDispatch::PrimedTnt(fuse) => {
                entities[i].vel[1] -= 0.04;
                move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });

                entities[i].vel[0] *= 0.98;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= 0.98;
                if entities[i].on_ground {
                    entities[i].vel[0] *= 0.7;
                    entities[i].vel[2] *= 0.7;
                    entities[i].vel[1] *= -0.5;
                }

                let next_fuse = fuse.saturating_sub(1);
                if next_fuse == 0 {
                    entities[i].alive = false;
                    let is_uw = entity_meta
                        .get(&entities[i].id)
                        .map(|m| m.underwater_tnt)
                        .unwrap_or(false);
                    // Goes off right here, so TNT that ticks after it still moves this tick (vanilla order)
                    let c = [entities[i].pos[0], entities[i].pos[1] + 0.98 * 0.0625, entities[i].pos[2]];
                    let (rec, ch) = execute_explosion_ex(
                        gt,
                        c,
                        4.0,
                        ExplosionOpts {
                            causes_fire: false,
                            drop_decay: rules.tnt_explosion_drop_decay,
                            is_wither_blue: false,
                            ignore_water: is_uw && rules.has_underwater_tnt,
                        },
                        &mut phys_rng,
                        blocks,
                        waterlogged,
                        Some(&mut *inventories),
                        entities,
                        Some(&mut *entity_meta),
                        next_entity_id,
                        dirty_orig.as_deref_mut(),
                    );
                    vibrations.push((Pos::new(c[0].floor() as i32, c[1].floor() as i32, c[2].floor() as i32), VIB_EXPLOSION));
                    explosions.push(rec);
                    changed.extend(ch);
                } else {
                    if fast_flags.has_fluids || !waterlogged.is_empty() {
                        let flow = tnt_water_push(blocks, waterlogged, &entities[i]);
                        entities[i].vel[0] += flow[0];
                        entities[i].vel[2] += flow[1];
                    }
                    entities[i].kind = EntityKind::PrimedTnt { fuse: next_fuse };
                }
            }
            EntityDispatch::Item => {
                let cur_count = match entities[i].kind {
                    EntityKind::Item { count, .. } => count,
                    _ => unreachable!(),
                };
                // 5-minute (6000 GT) vanilla item despawn
                if entities[i].age >= 6000 {
                    *items_lost = items_lost.saturating_add(cur_count as u32);
                    entities[i].alive = false;
                    continue;
                }
                let cur_bp = entities[i].block_pos();
                let is_fireproof_item = match &entities[i].kind {
                    EntityKind::Item { name, .. } => {
                        let clean = name.strip_prefix("minecraft:").unwrap_or(name);
                        clean.starts_with("netherite_") || clean == "ancient_debris"
                    }
                    _ => false,
                };
                // Lava, Lava Cauldron, Fire, Soul Fire (non-netherite), or Cactus destroys items!
                // Wave 17 Perf P6: L1 FastGrid bypass avoids BTreeMap::get when cur_bp is Air/Static(non-hazard)/Hopper/Leaves/Piston!
                let fg_item_cur = if changed.is_empty() { fg_opt } else { None };
                let cur_cell = fg_item_cur.map(|fg| fg.get(cur_bp).copied().unwrap_or(FastCell::AIR));
                let cur_safe_fast = cur_cell.map_or(false, |c| {
                    (c.0 & (crate::mechanics::FC_BIT_LAVA | crate::mechanics::FC_BIT_HAZARD)) == 0
                        && matches!(
                            c.tag(),
                            crate::mechanics::FC_AIR
                                | crate::mechanics::FC_STATIC
                                | crate::mechanics::FC_HOPPER
                                | crate::mechanics::FC_PISTON
                                | crate::mechanics::FC_LEAVES
                        )
                });
                let in_lava = if is_fireproof_item || cur_safe_fast {
                    false
                } else {
                    let cur_blk_item = get_block(blocks, cur_bp);
                    (fast_flags.has_fluids
                        && matches!(cur_blk_item, Block::Fluid { kind: FluidKind::Lava, .. }))
                        || matches!(cur_blk_item, Block::Custom { id, .. } if matches!(id.as_str(), "lava_cauldron" | "fire" | "soul_fire"))
                };
                let hit_cactus = fast_flags.has_cactus
                    && ((!cur_safe_fast && matches!(get_block(blocks, cur_bp), Block::Custom { id, .. } if id == "cactus"))
                        || Dir::HORIZONTAL.iter().any(|&d| {
                            let np = cur_bp.offset(d);
                            if matches!(get_block(blocks, np), Block::Custom { id, .. } if id == "cactus") {
                                let c = np.center();
                                let dx = (entities[i].pos[0] - c[0]).abs();
                                let dz = (entities[i].pos[2] - c[2]).abs();
                                dx < 0.65 && dz < 0.65
                            } else {
                                false
                            }
                        }));
                if in_lava || hit_cactus {
                    *items_lost = items_lost.saturating_add(cur_count as u32);
                    entities[i].alive = false;
                    continue;
                }

                // Zero-clone Vanilla Item Stack Merging (merge into nearby same-item stack within 0.75 blocks!)
                {
                    let (head, tail) = entities.split_at_mut(i + 1);
                    let ei = &mut head[i];
                    if let EntityKind::Item { ref name, ref mut count } = ei.kind {
                        let max_s = default_max_stack(name) as u16;
                        if *count < max_s {
                            for ej in &mut tail[..(orig_len - i - 1)] {
                                if !ej.alive {
                                    continue;
                                }
                                if let EntityKind::Item { name: ref n2, count: ref mut c2 } = ej.kind {
                                    if n2 == name && *c2 < max_s {
                                        let dx = ei.pos[0] - ej.pos[0];
                                        let dy = ei.pos[1] - ej.pos[1];
                                        let dz = ei.pos[2] - ej.pos[2];
                                        if dx * dx + dy * dy + dz * dz <= 0.5625 {
                                            let take = max_s.saturating_sub(*count).min(*c2);
                                            if take > 0 {
                                                *count += take;
                                                if take >= *c2 {
                                                    ej.alive = false;
                                                } else {
                                                    *c2 -= take;
                                                }
                                                if *count >= max_s {
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Unlocked Hopper AABB suction: covers directly underneath, through low blocks (SoulSand/Honey/Farmland/Slab),
                // AND adjacent-seam overhang from 0.875 Honey/Chest edge item alignment on Blue Ice highways!
                // Fast-skipped when world has zero hoppers OR L1 FastCell shows no nearby FC_HOPPER!
                let eligible_suck = caches.map(|c| c.hoppers_eligible_suck).unwrap_or(&[]);
                let mut hopper_target: Option<Pos> = None;
                if fast_flags.has_hoppers {
                    let ihw = entities[i].half_width();
                    let ix0 = (entities[i].pos[0] - ihw).floor() as i32;
                    let ix1 = (entities[i].pos[0] + ihw).floor() as i32;
                    let iz0 = (entities[i].pos[2] - ihw).floor() as i32;
                    let iz1 = (entities[i].pos[2] + ihw).floor() as i32;
                    let iy = entities[i].pos[1];
                    let fg_item = if changed.is_empty() { fg_opt } else { None };
                    let is_hopper_ready = |p: Pos| -> bool {
                        if let Some(fg) = fg_item {
                            if let Some(&c) = fg.get(p) {
                                if c.tag() != crate::mechanics::FC_HOPPER || c.b0() {
                                    return false;
                                }
                            }
                        }
                        match blocks.get(&p) {
                            Some(Block::Hopper {
                                locked: false,
                                cooldown,
                                ..
                            }) => *cooldown == 0 || eligible_suck.contains(&p),
                            _ => false,
                        }
                    };
                    'hscan: for hx in ix0..=ix1 {
                        for hz in iz0..=iz1 {
                            let same_y = Pos::new(hx, cur_bp.y, hz);
                            let direct = Pos::new(hx, cur_bp.y - 1, hz);
                            let below2 = Pos::new(hx, cur_bp.y - 2, hz);
                            // Quick L1 FastCell pre-check: if none of {same_y, direct, below2} is an unlocked FC_HOPPER, skip BTreeMap!
                            if let Some(fg) = fg_item {
                                let c0 = fg.get(same_y).copied().unwrap_or(FastCell::AIR);
                                let c1 = fg.get(direct).copied().unwrap_or(FastCell::AIR);
                                let c2 = fg.get(below2).copied().unwrap_or(FastCell::AIR);
                                let any_h = (c0.tag() == crate::mechanics::FC_HOPPER && !c0.b0())
                                    || (c1.tag() == crate::mechanics::FC_HOPPER && !c1.b0())
                                    || (c2.tag() == crate::mechanics::FC_HOPPER && !c2.b0());
                                if !any_h {
                                    continue;
                                }
                            }
                            let cur_blk = get_block(blocks, same_y);
                            // Vanilla `HopperBlockEntity.suckInItems`: if ANY container sits at `same_y` (e.g. Chest with
                            // 0.875 hitbox so items rest inside `same_y`), the hopper below CANNOT suck world items through it!
                            let cur_allows_below_suck = Inventory::slot_spec_for_block(cur_blk).is_none()
                                && (!cur_blk.is_collidable() || cur_blk.hopper_can_pull_through());
                            if cur_allows_below_suck && is_hopper_ready(direct) {
                                hopper_target = Some(direct);
                                break 'hscan;
                            }
                            if iy - (cur_bp.y as f64) <= 0.375 && is_hopper_ready(same_y) {
                                hopper_target = Some(same_y);
                                break 'hscan;
                            }
                            if iy <= (below2.y as f64) + 2.0 && cur_allows_below_suck && is_hopper_ready(below2) {
                                let direct_blk = get_block(blocks, direct);
                                if direct_blk.hopper_can_pull_through()
                                    && Inventory::slot_spec_for_block(direct_blk).is_none()
                                {
                                    hopper_target = Some(below2);
                                    break 'hscan;
                                }
                            }
                        }
                    }
                }

                if let Some(hbp) = hopper_target {
                    let ent = &mut entities[i];
                    let ent_id = ent.id;
                    if let EntityKind::Item { ref name, ref mut count } = ent.kind {
                        let shulk_box = if name == "shulker_box" || name.ends_with("_shulker_box") {
                            entity_meta.get(&ent_id).and_then(|m| m.shulker_contents.clone())
                        } else {
                            None
                        };
                        if let Some(inv) = inventories.get_mut(&hbp) {
                            let ms = default_max_stack(name);
                            let inserted = if let Some(sc) = shulk_box {
                                if inv.insert_one_stack(crate::storage::ItemStack::with_contents(name, ms, Some(sc))) {
                                    entity_meta.remove(&ent_id);
                                    1
                                } else {
                                    0
                                }
                            } else {
                                inv.insert_many(name, *count, ms)
                            };
                            if inserted > 0 {
                                note_dirty_opt(&mut dirty_orig, blocks, hbp);
                                if let Some(blk) = blocks.get_mut(&hbp) {
                                    sync_block_from_inventory(blk, inv);
                                    if let Block::Hopper { cooldown, .. } = blk {
                                        *cooldown = 8;
                                    }
                                }
                                if inserted >= *count {
                                    ent.alive = false;
                                } else {
                                    *count -= inserted;
                                }
                                inv_changed.push(hbp);
                                if !ent.alive {
                                    continue;
                                }
                            }
                        } else {
                            let any_typed = !inventories.is_empty();
                            if any_typed {
                                let mut inv = Inventory::new(5);
                                let ms = default_max_stack(name);
                                let inserted = if let Some(sc) = shulk_box {
                                    if inv.insert_one_stack(crate::storage::ItemStack::with_contents(name, ms, Some(sc))) {
                                        entity_meta.remove(&ent_id);
                                        1
                                    } else {
                                        0
                                    }
                                } else {
                                    inv.insert_many(name, *count, ms)
                                };
                                if inserted > 0 {
                                    note_dirty_opt(&mut dirty_orig, blocks, hbp);
                                    if let Some(blk) = blocks.get_mut(&hbp) {
                                        sync_block_from_inventory(blk, &inv);
                                        if let Block::Hopper { cooldown, .. } = blk {
                                            *cooldown = 8;
                                        }
                                    }
                                    inventories.insert(hbp, inv);
                                    if inserted >= *count {
                                        ent.alive = false;
                                    } else {
                                        *count -= inserted;
                                    }
                                    inv_changed.push(hbp);
                                    if !ent.alive {
                                        continue;
                                    }
                                }
                            } else {
                                note_dirty_opt(&mut dirty_orig, blocks, hbp);
                                if let Some(Block::Hopper { items, cooldown, locked: false, .. }) = blocks.get_mut(&hbp) {
                                    if *items < 320 {
                                        *items = items.saturating_add(*count);
                                        *cooldown = 8;
                                        ent.alive = false;
                                        inv_changed.push(hbp);
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }

                // Fast resting-item short-circuit: stationary grounded item with no fluids and solid support below skips 3D collision sweep!
                let item_resting_fast = entities[i].on_ground
                    && !fast_flags.has_fluids
                    && entities[i].vel[0].abs() < 1e-6
                    && entities[i].vel[1].abs() < 1e-6
                    && entities[i].vel[2].abs() < 1e-6
                    && changed.is_empty()
                    && fg_opt
                        .and_then(|fg| {
                            let below = Pos::new(
                                entities[i].pos[0].floor() as i32,
                                (entities[i].pos[1] - 0.05).floor() as i32,
                                entities[i].pos[2].floor() as i32,
                            );
                            fg.get(below).copied()
                        })
                        .map(|c| c.is_full_cube() && !c.is_slime())
                        .unwrap_or(false);
                if !item_resting_fast {
                    entities[i].vel[1] -= 0.04;
                    if fast_flags.has_fluids {
                        let flow = fluid_flow_vector(blocks, cur_bp);
                        entities[i].vel[0] += flow[0] * 1.4;
                        entities[i].vel[1] = (entities[i].vel[1] + flow[1]).clamp(-0.6, 0.45);
                        entities[i].vel[2] += flow[2] * 1.4;
                    }

                    move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                    let slip = if entities[i].on_ground {
                        if !fast_flags.has_slippery_blocks {
                            0.6_f64 * 0.91
                        } else {
                            let ground_bp = Pos::new(
                                entities[i].pos[0].floor() as i32,
                                (entities[i].pos[1] - 0.05).floor() as i32,
                                entities[i].pos[2].floor() as i32,
                            );
                            get_block(blocks, ground_bp).slipperiness() as f64 * 0.91
                        }
                    } else {
                        0.98
                    };
                    entities[i].vel[0] *= slip;
                    entities[i].vel[1] *= 0.98;
                    entities[i].vel[2] *= slip;
                }
            }
            EntityDispatch::Arrow(stuck) => {
                if stuck {
                    if !stuck_projectile_still_supported_fast(
                        blocks,
                        if changed.is_empty() { fg_opt } else { None },
                        entities[i].pos,
                    ) {
                        entities[i].kind = EntityKind::Arrow { stuck: false };
                        entities[i].vel[1] = -0.05;
                    }
                    continue;
                }
                entities[i].vel[1] -= 0.05;
                let p0 = entities[i].pos;
                let ivx = entities[i].vel[0];
                let ivy = entities[i].vel[1];
                let ivz = entities[i].vel[2];
                let speed = (ivx * ivx + ivy * ivy + ivz * ivz).sqrt();
                let substeps = ((speed / 0.25).ceil() as usize).clamp(1, 32);
                let mut hit_mob = false;
                let mut hit_block_pos: Option<(Pos, [f64; 3])> = None;

                let arrow_eid = entities[i].id;
                let mut arrow_on_fire = (*meta_flags & EM_HAS_STATUS) != 0
                    && entity_meta.get(&arrow_eid).map(|m| m.arrow_on_fire).unwrap_or(false);
                let fg_arrow = if changed.is_empty() { fg_opt } else { None };
                'asweep: for step in 1..=substeps {
                    let frac = (step as f64) / (substeps as f64);
                    let sx = p0[0] + ivx * frac;
                    let sy = p0[1] + ivy * frac;
                    let sz = p0[2] + ivz * frac;

                    if orig_len > 1 {
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive {
                                continue;
                            }
                            let epos = entities[j].pos;
                            let hw = entities[j].half_width() + 0.15;
                            let h = entities[j].height();
                            if (sx - epos[0]).abs() <= hw
                                && (sz - epos[2]).abs() <= hw
                                && sy >= epos[1]
                                && sy <= epos[1] + h
                            {
                                // Vanilla Flaming Arrow hitting a TNT Minecart detonates it immediately (speed-scaled power)!
                                if arrow_on_fire
                                    && matches!(
                                        entities[j].kind,
                                        EntityKind::Minecart {
                                            variant: MinecartKind::Tnt,
                                            ..
                                        }
                                    )
                                {
                                    entities[j].alive = false;
                                    entities[i].alive = false;
                                    let speed_sq = ivx * ivx + ivy * ivy + ivz * ivz;
                                    let pwr = tnt_minecart_power(speed_sq, &mut phys_rng);
                                    explode_events.push((
                                        [epos[0], epos[1] + 0.25, epos[2]],
                                        pwr,
                                        ExplosionOpts {
                                            causes_fire: false,
                                            drop_decay: rules.tnt_explosion_drop_decay,
                                            is_wither_blue: false,
                                            ignore_water: false,
                                        },
                                    ));
                                    hit_mob = true;
                                    break 'asweep;
                                }
                                // Wave 17: Arrow intercepting a Ghast LargeFireball reflects it back ("Return to Sender")!
                                if matches!(
                                    entities[j].kind,
                                    EntityKind::Projectile {
                                        kind: ProjectileKind::LargeFireball,
                                        ..
                                    }
                                ) {
                                    let fb_id = entities[j].id;
                                    let src_opt = entity_meta.get(&fb_id).and_then(|m| m.fireball_source_id);
                                    let mut rvel = if speed > 1e-4 {
                                        [(ivx / speed) * 0.6, (ivy / speed) * 0.6, (ivz / speed) * 0.6]
                                    } else {
                                        [-entities[j].vel[0], -entities[j].vel[1], -entities[j].vel[2]]
                                    };
                                    if let Some(src_id) = src_opt {
                                        if let Some(gh) = entities.iter().find(|e| e.alive && e.id == src_id) {
                                            let dx = gh.pos[0] - epos[0];
                                            let dy = (gh.pos[1] + 2.0) - (epos[1] + 0.5);
                                            let dz = gh.pos[2] - epos[2];
                                            let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
                                            rvel = [(dx / d) * 0.6, (dy / d) * 0.6, (dz / d) * 0.6];
                                        }
                                    }
                                    entities[j].vel = rvel;
                                    entity_meta.entry(fb_id).or_default().fireball_reflected = true;
                                    *meta_flags |= EM_HAS_STATUS;
                                    entities[i].alive = false;
                                    hit_mob = true;
                                    break 'asweep;
                                }
                                if let EntityKind::EndCrystal { beam_target, .. } = entities[j].kind {
                                    entities[j].alive = false;
                                    entities[i].alive = false;
                                    explode_events.push(([epos[0], epos[1] + 0.5, epos[2]], 6.0, ExplosionOpts::default()));
                                    // Vanilla End Crystal shatter while healing boss deals 10.0 feedback damage!
                                    if beam_target.is_some() {
                                        for k in 0..orig_len {
                                            if entities[k].alive {
                                                let kpos = entities[k].pos;
                                                let kid = entities[k].id;
                                                let dx = kpos[0] - epos[0];
                                                let dy = kpos[1] - epos[1];
                                                let dz = kpos[2] - epos[2];
                                                if dx * dx + dy * dy + dz * dz <= 1024.0 {
                                                    if let EntityKind::Mob { mob_type: MobKind::Wither, health: ref mut wh, hurt_cooldown: ref mut whc, .. } = &mut entities[k].kind {
                                                        *wh -= 10.0;
                                                        *whc = 10;
                                                        external_damaged_mobs.push(kid);
                                                        break;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    hit_mob = true;
                                    break 'asweep;
                                }
                                let target_eid = entities[j].id;
                                let is_enderman_arrow = matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Enderman, .. });
                                if is_enderman_arrow {
                                    try_enderman_random_teleport(
                                        &mut entities[j],
                                        blocks,
                                        rules.min_world_y,
                                        &mut phys_rng,
                                        &mut vibrations,
                                    );
                                    continue;
                                }
                                if let EntityKind::Mob { mob_type, health, max_health, hurt_cooldown, on_fire: mob_on_fire, .. } = &mut entities[j].kind {
                                    if *mob_type == MobKind::Shulker
                                        && entity_meta.get(&target_eid).map(|m| m.shulker_peek).unwrap_or(0) == 0
                                    {
                                        // Wave 18 Gap #5: Closed Shulker deflects arrows with 0 damage!
                                        let rmag = (ivx * ivx + ivy * ivy + ivz * ivz).sqrt().max(0.1);
                                        entities[i].vel = [-ivx * 0.5, -ivy * 0.5 + 0.1, -ivz * 0.5];
                                        let nudge = hw + 0.3;
                                        entities[i].pos = [
                                            epos[0] - (ivx / rmag) * nudge,
                                            (sy - (ivy / rmag) * 0.2).clamp(epos[1], epos[1] + h),
                                            epos[2] - (ivz / rmag) * nudge,
                                        ];
                                        hit_mob = true;
                                        break 'asweep;
                                    }
                                    if *mob_type == MobKind::Breeze {
                                        let rmag = (ivx * ivx + ivy * ivy + ivz * ivz).sqrt().max(0.1);
                                        entities[i].vel = [-ivx * 0.65, -ivy * 0.65, -ivz * 0.65];
                                        let nudge = hw + 0.35;
                                        entities[i].pos = [
                                            epos[0] - (ivx / rmag) * nudge,
                                            (sy - (ivy / rmag) * 0.25).clamp(epos[1], epos[1] + h),
                                            epos[2] - (ivz / rmag) * nudge,
                                        ];
                                        hit_mob = true;
                                        break 'asweep;
                                    }
                                    if *mob_type == MobKind::Creaking {
                                        let heart_opt = entity_meta.get(&target_eid).and_then(|m| m.creaking_heart_pos);
                                        if let Some(hp) = heart_opt {
                                            let cd_ok = entity_meta.get(&target_eid).map(|m| m.resin_cooldown == 0).unwrap_or(true);
                                            if cd_ok {
                                                entity_meta.entry(target_eid).or_default().resin_cooldown = 100;
                                                *meta_flags |= EM_HAS_STATUS;
                                                spawn_creaking_resin_near_heart(hp, blocks, &mut phys_rng, &mut changed, &mut dirty_orig);
                                            }
                                            entities[i].alive = false;
                                            hit_mob = true;
                                            break 'asweep;
                                        }
                                    }
                                    if *mob_type == MobKind::Wither && *health <= *max_health * 0.5 {
                                        entities[i].alive = false;
                                        hit_mob = true;
                                        break 'asweep;
                                    }
                                    // Wave 20 Gap #8: Crossbow Piercing I-IV, Java-only Spectral Arrow Glowing & Raised Shield Blocking!
                                    let (piercing_lvl, is_spectral, already_pierced) = if (*meta_flags & EM_HAS_STATUS) != 0 {
                                        entity_meta
                                            .get(&arrow_eid)
                                            .map(|m| (m.arrow_piercing, m.arrow_is_spectral, m.arrow_pierced_ids.contains(&target_eid)))
                                            .unwrap_or((0, false, false))
                                    } else {
                                        (0, false, false)
                                    };
                                    if already_pierced {
                                        continue;
                                    }
                                    let shield_blocks = piercing_lvl == 0
                                        && entity_meta.get(&target_eid).map_or(false, |tm| {
                                            tm.offhand_item.as_deref() == Some("shield")
                                                && tm.shield_raised_ticks >= 5
                                                && tm.shield_disabled_ticks == 0
                                        });
                                    if shield_blocks {
                                        entities[i].vel = [-ivx * 0.1, -ivy * 0.1 + 0.05, -ivz * 0.1];
                                        entities[i].pos = [sx - ivx * 0.1, sy, sz - ivz * 0.1];
                                        hit_mob = true;
                                        break 'asweep;
                                    }
                                    if *hurt_cooldown == 0 {
                                        let (shooter_k, eff_opt) = if (*meta_flags & EM_HAS_STATUS) != 0 {
                                            entity_meta
                                                .get(&arrow_eid)
                                                .map(|m| (m.arrow_shooter_kind, m.arrow_effect.clone().or_else(|| m.potion_effect.clone())))
                                                .unwrap_or((None, None))
                                        } else {
                                            (None, None)
                                        };
                                        let raw_dmg = if *mob_type == MobKind::Armadillo
                                            && entity_meta.get(&target_eid).map(|m| m.armadillo_rolled).unwrap_or(false)
                                        {
                                            armadillo_shell_damage(4.0)
                                        } else {
                                            4.0
                                        };
                                        apply_damage_with_status(raw_dmg, health, target_eid, false, entity_meta);
                                        *hurt_cooldown = 10;
                                        external_damaged_mobs.push(target_eid);
                                        if let Some(sk) = shooter_k {
                                            entity_meta.entry(target_eid).or_default().last_attacker_kind = Some(sk);
                                        }
                                        if is_spectral && rules.has_spectral_arrows {
                                            let tm = entity_meta.entry(target_eid).or_default();
                                            tm.glowing_ticks = tm.glowing_ticks.max(200);
                                            *meta_flags |= EM_HAS_STATUS;
                                        }
                                        if let Some(eff) = eff_opt {
                                            // Wave 19 Gap #7: Live Tipped Arrows apply 1/8 drinkable duration (or full instant potency)!
                                            let eclean = eff.strip_prefix("tipped_arrow_").unwrap_or(&eff);
                                            if eclean.contains("healing") {
                                                if mob_type.is_undead_mob() {
                                                    *health -= 6.0;
                                                } else {
                                                    *health = (*health + 4.0).min(*max_health);
                                                }
                                            } else if eclean.contains("harming") {
                                                if mob_type.is_undead_mob() {
                                                    *health = (*health + 6.0).min(*max_health);
                                                } else {
                                                    let hdmg = if *mob_type == MobKind::Witch { 6.0 * 0.15 } else { 6.0 };
                                                    *health -= hdmg;
                                                }
                                            } else {
                                                let tm = entity_meta.entry(target_eid).or_default();
                                                if eclean.contains("slowness") {
                                                    tm.slowness_ticks = tm.slowness_ticks.max(if shooter_k == Some(MobKind::Stray) { 600 } else { 225 });
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("poison") {
                                                    if !is_poison_immune(*mob_type) {
                                                        tm.poison_ticks = tm.poison_ticks.max(if shooter_k == Some(MobKind::Bogged) { 80 } else { 112 });
                                                        *meta_flags |= EM_HAS_STATUS;
                                                    }
                                                } else if eclean.contains("swiftness") {
                                                    tm.swiftness_ticks = tm.swiftness_ticks.max(450);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("weakness") {
                                                    tm.weakness_ticks = tm.weakness_ticks.max(225);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("regeneration") {
                                                    if !mob_type.is_undead_mob() {
                                                        tm.regeneration_ticks = tm.regeneration_ticks.max(112);
                                                        *meta_flags |= EM_HAS_STATUS;
                                                    }
                                                } else if eclean.contains("strength") {
                                                    tm.strength_ticks = tm.strength_ticks.max(450);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("resistance") {
                                                    tm.resistance_ticks = tm.resistance_ticks.max(225);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("fire_resistance") {
                                                    tm.fire_resistance_ticks = tm.fire_resistance_ticks.max(450);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("water_breathing") {
                                                    tm.water_breathing_ticks = tm.water_breathing_ticks.max(450);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("wither") {
                                                    tm.wither_ticks = tm.wither_ticks.max(100);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("oozing") && rules.has_trial_spawner && *mob_type != MobKind::Slime {
                                                    tm.oozing_ticks = tm.oozing_ticks.max(450);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("weaving") && rules.has_trial_spawner {
                                                    tm.weaving_ticks = tm.weaving_ticks.max(450);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("wind_charged") && rules.has_trial_spawner {
                                                    tm.wind_charged_ticks = tm.wind_charged_ticks.max(450);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                } else if eclean.contains("infested") && rules.has_trial_spawner && *mob_type != MobKind::Silverfish {
                                                    tm.infested_ticks = tm.infested_ticks.max(450);
                                                    *meta_flags |= EM_HAS_STATUS;
                                                }
                                            }
                                        }
                                        if *mob_type == MobKind::Silverfish && *health > 0.0 {
                                            entity_meta.entry(target_eid).or_default().silverfish_call_ticks = 20;
                                            *meta_flags |= EM_HAS_STATUS;
                                        }
                                        if *mob_type == MobKind::Armadillo && *health > 0.0 {
                                            let tm = entity_meta.entry(target_eid).or_default();
                                            tm.armadillo_rolled = true;
                                            tm.armadillo_unroll_timer = 80;
                                            *meta_flags |= EM_HAS_STATUS;
                                        }
                                    }
                                    if arrow_on_fire && !mob_type.immune_to_fire() {
                                        *mob_on_fire = (*mob_on_fire).max(100);
                                    }
                                    if piercing_lvl > 0 {
                                        let am = entity_meta.entry(arrow_eid).or_default();
                                        am.arrow_pierced_ids.push(target_eid);
                                        if am.arrow_pierced_ids.len() > piercing_lvl as usize {
                                            entities[i].alive = false;
                                            hit_mob = true;
                                            break 'asweep;
                                        }
                                    } else {
                                        entities[i].alive = false;
                                        hit_mob = true;
                                        break 'asweep;
                                    }
                                }
                            }
                        }
                    }

                    let sbp = Pos::new(sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
                    // O(1) L1 FastCell air/out-of-bounds skip eliminates BTreeMap probes on open-air arrow flight!
                    if let Some(fg) = fg_arrow {
                        let fc = fg.get(sbp).copied().unwrap_or(crate::mechanics::FastCell::AIR);
                        if fc.is_air() {
                            continue;
                        }
                    }
                    // Vanilla Arrow activates Wooden Buttons along its flight path!
                    if matches!(get_block(blocks, sbp), Block::Button { wood: true, powered: false, .. }) {
                        note_dirty_opt(&mut dirty_orig, blocks, sbp);
                        if let Some(Block::Button { powered, .. }) = blocks.get_mut(&sbp) {
                            *powered = true;
                            changed.push(sbp);
                            vibrations.push((sbp, VIB_ACTIVATE));
                        }
                    }
                    let tblk = get_block(blocks, sbp);
                    // Vanilla Flaming Arrow: flying through Lava/Fire ignites arrow; Water extinguishes!
                    if matches!(tblk, Block::Fluid { kind: FluidKind::Lava, .. })
                        || matches!(tblk, Block::Custom { id, .. } if matches!(id.as_str(), "fire" | "soul_fire"))
                    {
                        if !arrow_on_fire {
                            arrow_on_fire = true;
                            entity_meta.entry(arrow_eid).or_default().arrow_on_fire = true;
                            *meta_flags |= EM_HAS_STATUS;
                        }
                    } else if is_water_at(tblk, sbp, waterlogged) && arrow_on_fire {
                        arrow_on_fire = false;
                        if let Some(m) = entity_meta.get_mut(&arrow_eid) {
                            m.arrow_on_fire = false;
                        }
                    }
                    if let Some((bmin, bmax)) = tblk.collision_aabb_in(blocks, sbp) {
                        let fx = sx - (sbp.x as f64);
                        let fy = sy - (sbp.y as f64);
                        let fz = sz - (sbp.z as f64);
                        if fx + 0.08 >= bmin[0]
                            && fx - 0.08 <= bmax[0]
                            && fy + 0.08 >= bmin[1]
                            && fy - 0.08 <= bmax[1]
                            && fz + 0.08 >= bmin[2]
                            && fz - 0.08 <= bmax[2]
                        {
                            hit_block_pos = Some((sbp, [sx, sy, sz]));
                            break 'asweep;
                        }
                    }
                }
                if hit_mob {
                    continue;
                }
                if let Some((target_bp, [hx, hy, hz])) = hit_block_pos {
                    note_dirty_opt(&mut dirty_orig, blocks, target_bp);
                    if arrow_on_fire {
                        let hit_tnt = matches!(get_block(blocks, target_bp), Block::Tnt)
                            || matches!(get_block(blocks, target_bp), Block::Custom { id, .. } if id == "tnt");
                        if hit_tnt {
                            blocks.remove(&target_bp);
                            changed.push(target_bp);
                            vibrations.push((target_bp, VIB_BLOCK_DESTROY));
                            let tid = *next_entity_id;
                            *next_entity_id += 1;
                            newly_spawned.push(Entity {
                                id: tid,
                                pos: [target_bp.x as f64 + 0.5, target_bp.y as f64, target_bp.z as f64 + 0.5],
                                vel: primed_tnt_velocity(phys_rng, tid),
                                kind: EntityKind::PrimedTnt { fuse: 80 },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            entities[i].alive = false;
                            continue;
                        }
                        if !is_wl_at(get_block(blocks, target_bp), target_bp, waterlogged) {
                            let is_unlit_cf = matches!(
                                get_block(blocks, target_bp),
                                Block::Custom { id, props, .. }
                                    if matches!(id.as_str(), "campfire" | "soul_campfire")
                                        && props.get("lit").map(String::as_str) == Some("false")
                            );
                            if is_unlit_cf {
                                if let Some(Block::Custom { props, .. }) = blocks.get_mut(&target_bp) {
                                    props.insert("lit".into(), "true".into());
                                }
                                changed.push(target_bp);
                                vibrations.push((target_bp, VIB_BLOCK_CHANGE));
                                if let Some(ex) = extra.as_deref_mut() {
                                    ex.campfires_lit.push(target_bp);
                                }
                            } else if matches!(
                                get_block(blocks, target_bp),
                                Block::Custom { id, props, .. }
                                    if (id == "candle" || id.ends_with("_candle") || id.ends_with("_candle_cake"))
                                        && props.get("lit").map(String::as_str) != Some("true")
                            ) {
                                if let Some(Block::Custom { props, .. }) = blocks.get_mut(&target_bp) {
                                    props.insert("lit".into(), "true".into());
                                }
                                changed.push(target_bp);
                                vibrations.push((target_bp, VIB_BLOCK_CHANGE));
                            }
                        }
                    }
                    let hit_pot = matches!(get_block(blocks, target_bp), Block::Custom { id, .. } if id == "decorated_pot");
                    let hit_chorus = matches!(get_block(blocks, target_bp), Block::Custom { id, .. } if id == "chorus_flower");
                    if hit_chorus {
                        blocks.remove(&target_bp);
                        changed.push(target_bp);
                        vibrations.push((target_bp, VIB_BLOCK_DESTROY));
                        let cid = *next_entity_id;
                        *next_entity_id += 1;
                        newly_spawned.push(Entity {
                            id: cid,
                            pos: [target_bp.x as f64 + 0.5, target_bp.y as f64 + 0.3, target_bp.z as f64 + 0.5],
                            vel: [0.0, 0.08, 0.0],
                            kind: EntityKind::Item { name: "chorus_flower".into(), count: 1 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        entities[i].alive = false;
                        continue;
                    }
                    if hit_pot {
                        blocks.remove(&target_bp);
                        changed.push(target_bp);
                        vibrations.push((target_bp, VIB_BLOCK_DESTROY));
                        let bid = *next_entity_id;
                        *next_entity_id += 1;
                        newly_spawned.push(Entity {
                            id: bid,
                            pos: [target_bp.x as f64 + 0.5, target_bp.y as f64 + 0.3, target_bp.z as f64 + 0.5],
                            vel: [0.0, 0.08, 0.0],
                            kind: EntityKind::Item { name: "brick".into(), count: 4 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        if let Some(pinv) = inventories.remove(&target_bp) {
                            for st in pinv.slots.into_iter().flatten() {
                                if st.count > 0 {
                                    let sid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: sid,
                                        pos: [target_bp.x as f64 + 0.5, target_bp.y as f64 + 0.3, target_bp.z as f64 + 0.5],
                                        vel: [0.0, 0.1, 0.0],
                                        kind: EntityKind::Item { name: st.item, count: st.count as u16 },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                }
                            }
                        }
                        entities[i].pos = [hx, hy, hz];
                        entities[i].vel = [0.0, -0.05, 0.0];
                        continue;
                    }
                    entities[i].pos = [hx, hy, hz];
                    entities[i].vel = [0.0, 0.0, 0.0];
                    entities[i].kind = EntityKind::Arrow { stuck: true };
                    let hit_bell = matches!(get_block(blocks, target_bp), Block::Custom { id, .. } if id == "bell");
                    if let Some(Block::Target { power }) = blocks.get_mut(&target_bp) {
                        *power = target_bullseye_power([hx, hy, hz], target_bp);
                        changed.push(target_bp);
                    }
                    if fast_flags.has_big_dripleaf
                        && rules.has_big_dripleaf
                        && matches!(get_block(blocks, target_bp), Block::Custom { id, .. } if id == "big_dripleaf")
                    {
                        if let Some(ex) = extra.as_deref_mut() {
                            ex.dripleaf_proj_hit.push(target_bp);
                        }
                    }
                    if fast_flags.has_redstone_ore && get_block(blocks, target_bp).is_redstone_ore() {
                        if let Some(Block::Custom { props, .. }) = blocks.get_mut(&target_bp) {
                            if props.get("lit").map(String::as_str) != Some("true") {
                                props.insert("lit".into(), "true".into());
                                changed.push(target_bp);
                                if let Some(ex) = extra.as_deref_mut() {
                                    ex.redstone_ore_lit.push(target_bp);
                                }
                            }
                        }
                    }
                    vibrations.push((target_bp, if hit_bell { VIB_BLOCK_CHANGE } else { VIB_PROJECTILE_LAND }));
                } else {
                    let nx = p0[0] + ivx;
                    let ny = p0[1] + ivy;
                    let nz = p0[2] + ivz;
                    entities[i].pos = [nx, ny, nz];
                    // Vanilla AbstractArrow.getWaterInertia() = 0.6 in water, 0.99 in air!
                    let drag = if fast_flags.has_fluids
                        && get_block(blocks, Pos::new(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32)).is_water()
                    {
                        0.6
                    } else {
                        0.99
                    };
                    entities[i].vel[0] *= drag;
                    entities[i].vel[1] *= drag;
                    entities[i].vel[2] *= drag;
                }
            }
            EntityDispatch::Projectile(pkind, stuck) => {
                // Wave 20 Gap #9: Loyalty I-III Trident noclip return flight toward `trident_owner_pos.or(env.player_pos)`!
                if pkind == ProjectileKind::Trident && (*meta_flags & EM_HAS_STATUS) != 0 {
                    let trid_id = entities[i].id;
                    let (loyalty, mut returning, owner_pos) = entity_meta
                        .get(&trid_id)
                        .map(|m| (m.trident_loyalty, m.trident_returning, m.trident_owner_pos))
                        .unwrap_or((0, false, None));
                    if loyalty > 0 && (returning || stuck || entities[i].pos[1] < rules.min_world_y as f64) {
                        returning = true;
                        let target = owner_pos.or(env.player_pos);
                        if let Some(op) = target {
                            entities[i].kind = EntityKind::Projectile { kind: pkind, stuck: false };
                            let dx = op[0] - entities[i].pos[0];
                            let dy = (op[1] + 1.0) - entities[i].pos[1];
                            let dz = op[2] - entities[i].pos[2];
                            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                            if dist <= 1.0 {
                                let m = entity_meta.entry(trid_id).or_default();
                                m.trident_returning = false;
                                m.trident_returned = true;
                                entities[i].alive = false;
                                if let Some(ex) = extra.as_deref_mut() {
                                    ex.entities_changed = true;
                                }
                            } else {
                                let m = entity_meta.entry(trid_id).or_default();
                                m.trident_returning = returning;
                                let accel = 0.05 * (loyalty as f64);
                                entities[i].vel[0] = entities[i].vel[0] * 0.95 + (dx / dist) * accel;
                                entities[i].vel[1] = entities[i].vel[1] * 0.95 + (dy / dist) * accel;
                                entities[i].vel[2] = entities[i].vel[2] * 0.95 + (dz / dist) * accel;
                                entities[i].pos[0] += entities[i].vel[0];
                                entities[i].pos[1] += entities[i].vel[1];
                                entities[i].pos[2] += entities[i].vel[2];
                                // Check arrival post-move as well
                                let ndx = op[0] - entities[i].pos[0];
                                let ndy = (op[1] + 1.0) - entities[i].pos[1];
                                let ndz = op[2] - entities[i].pos[2];
                                if ndx * ndx + ndy * ndy + ndz * ndz <= 1.0 {
                                    let m = entity_meta.entry(trid_id).or_default();
                                    m.trident_returning = false;
                                    m.trident_returned = true;
                                    entities[i].alive = false;
                                    if let Some(ex) = extra.as_deref_mut() {
                                        ex.entities_changed = true;
                                    }
                                }
                            }
                            continue;
                        }
                    }
                }
                if stuck {
                    if !stuck_projectile_still_supported_fast(
                        blocks,
                        if changed.is_empty() { fg_opt } else { None },
                        entities[i].pos,
                    ) {
                        entities[i].kind = EntityKind::Projectile { kind: pkind, stuck: false };
                        entities[i].vel[1] = -0.05;
                    }
                    continue;
                }
                if pkind == ProjectileKind::WindCharge && entities[i].age >= 200 {
                    entities[i].alive = false;
                    continue;
                }
                if pkind == ProjectileKind::FireworkRocket {
                    let (life, max_life) = {
                        let m = entity_meta.entry(entities[i].id).or_default();
                        if m.firework_lifetime == 0 {
                            m.firework_lifetime = 25;
                        }
                        m.firework_life = m.firework_life.saturating_add(1);
                        (m.firework_life, m.firework_lifetime)
                    };
                    if entities[i].vel[0].abs() + entities[i].vel[1].abs() + entities[i].vel[2].abs() < 1e-4 {
                        entities[i].vel[1] = 0.25;
                    }
                    entities[i].pos[0] += entities[i].vel[0];
                    entities[i].pos[1] += entities[i].vel[1];
                    entities[i].pos[2] += entities[i].vel[2];
                    let fbp = entities[i].block_pos();
                    let hit_solid = get_block(blocks, fbp).is_collidable();
                    if life >= max_life || hit_solid {
                        entities[i].alive = false;
                        vibrations.push((fbp, VIB_EXPLOSION));
                    }
                    continue;
                }
                if pkind == ProjectileKind::FishingBobber {
                    let cur_bp = entities[i].block_pos();
                    let in_water = get_block(blocks, cur_bp).is_water();
                    if in_water {
                        entities[i].vel[1] = (entities[i].vel[1] + 0.04).clamp(-0.1, 0.06);
                    } else {
                        entities[i].vel[1] -= 0.03;
                    }
                    move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                    entities[i].vel[0] *= 0.88;
                    entities[i].vel[1] *= 0.92;
                    entities[i].vel[2] *= 0.88;
                    let already_hooked = entity_meta.get(&entities[i].id).and_then(|m| m.hooked_entity).is_some();
                    if !already_hooked {
                        let bp0 = entities[i].pos;
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive { continue; }
                            if matches!(entities[j].kind, EntityKind::Mob { .. } | EntityKind::Item { .. }) {
                                let d2 = (entities[j].pos[0] - bp0[0]).powi(2)
                                    + (entities[j].pos[1] - bp0[1]).powi(2)
                                    + (entities[j].pos[2] - bp0[2]).powi(2);
                                if d2 <= 0.64 {
                                    entity_meta.entry(entities[i].id).or_default().hooked_entity = Some(entities[j].id);
                                    break;
                                }
                            }
                        }
                    }
                    continue;
                }
                let cur_bp = entities[i].block_pos();
                // Ender Pearl floats inside upward Bubble Column (preserves high FTL vertical blast velocity!)
                if pkind == ProjectileKind::EnderPearl {
                    let cur_blk = get_block(blocks, cur_bp);
                    let below_blk = get_block(blocks, cur_bp.offset(Dir::Down));
                    let in_up_bubble = matches!(cur_blk, Block::BubbleColumn { upward: true });
                    let in_down_bubble = matches!(cur_blk, Block::BubbleColumn { upward: false });
                    let below_up_bubble = matches!(below_blk, Block::BubbleColumn { upward: true });
                    let fast_ftl = entities[i].vel[0].abs() + entities[i].vel[2].abs() > 1.5
                        || entities[i].vel[1] > 0.35;
                    if in_up_bubble && !fast_ftl {
                        let above_is_bubble = matches!(
                            get_block(blocks, cur_bp.offset(Dir::Up)),
                            Block::BubbleColumn { upward: true }
                        );
                        if above_is_bubble {
                            entities[i].vel[1] = (entities[i].vel[1] + 0.055).clamp(-0.08, 0.14);
                        } else {
                            let target_y = cur_bp.y as f64 + 0.96;
                            let diff = target_y - entities[i].pos[1];
                            entities[i].vel[1] = (entities[i].vel[1] * 0.72 + diff * 0.25).clamp(-0.08, 0.10);
                        }
                    } else if in_down_bubble {
                        entities[i].vel[1] = (entities[i].vel[1] - 0.04).max(-0.32);
                    } else if below_up_bubble && !fast_ftl && entities[i].pos[1] <= (cur_bp.y as f64) + 0.35 {
                        entities[i].vel[1] = (entities[i].vel[1] - 0.03).max(-0.08);
                    }
                } else if pkind == ProjectileKind::ShulkerBullet {
                    if entities[i].age >= 400 {
                        entities[i].alive = false;
                        continue;
                    }
                    // Wave 18 Gap #5: Homing ShulkerBullet steers at 0.15 blk/GT toward target entity (zero gravity/drag)!
                    let (tgt_id, shooter_id) = entity_meta
                        .get(&entities[i].id)
                        .map(|m| (m.shulker_bullet_target, m.fireball_source_id))
                        .unwrap_or((None, None));
                    let mut steer: Option<[f64; 3]> = None;
                    if let Some(tid) = tgt_id {
                        if let Some(te) = entities.iter().find(|e| e.id == tid && e.alive) {
                            steer = Some([
                                te.pos[0] - entities[i].pos[0],
                                (te.pos[1] + te.height() * 0.5) - entities[i].pos[1],
                                te.pos[2] - entities[i].pos[2],
                            ]);
                        }
                    }
                    if steer.is_none() {
                        let mut best_d2 = 256.0_f64;
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive { continue; }
                            if Some(entities[j].id) == shooter_id { continue; }
                            if matches!(entities[j].kind, EntityKind::Mob { mob_type, .. } if mob_type != MobKind::Shulker) {
                                let dx = entities[j].pos[0] - entities[i].pos[0];
                                let dy = (entities[j].pos[1] + entities[j].height() * 0.5) - entities[i].pos[1];
                                let dz = entities[j].pos[2] - entities[i].pos[2];
                                let d2 = dx * dx + dy * dy + dz * dz;
                                if d2 < best_d2 {
                                    best_d2 = d2;
                                    steer = Some([dx, dy, dz]);
                                }
                            }
                        }
                    }
                    if let Some([dx, dy, dz]) = steer {
                        let d = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-4);
                        entities[i].vel = [(dx / d) * 0.15, (dy / d) * 0.15, (dz / d) * 0.15];
                    }
                } else if pkind == ProjectileKind::Trident {
                    entities[i].vel[1] -= 0.05;
                } else if pkind == ProjectileKind::LlamaSpit {
                    if entities[i].age > 1 {
                        entities[i].vel[1] -= 0.06;
                    }
                } else if pkind == ProjectileKind::ExperienceBottle {
                    entities[i].vel[1] -= 0.07;
                } else if !matches!(
                    pkind,
                    ProjectileKind::WindCharge
                        | ProjectileKind::SmallFireball
                        | ProjectileKind::LargeFireball
                        | ProjectileKind::WitherSkull
                        | ProjectileKind::ShulkerBullet
                        | ProjectileKind::DragonFireball
                ) {
                    entities[i].vel[1] -= 0.03;
                }

                // Swept sub-stepped raycast along [pos -> pos + vel] so FTL Ender Pearls (20-500 blk/GT)
                // and fast Wind Charges NEVER tunnel through walls, trapdoors, or mobs!
                let p0 = entities[i].pos;
                let ivx = entities[i].vel[0];
                let ivy = entities[i].vel[1];
                let ivz = entities[i].vel[2];
                let speed = (ivx * ivx + ivy * ivy + ivz * ivz).sqrt();
                let substeps = ((speed / 0.25).ceil() as usize).clamp(1, 256);

                let mut hit_mob = false;
                let mut hit_block_pos: Option<(Pos, [f64; 3])> = None;

                'sweep: for step in 1..=substeps {
                    let frac = (step as f64) / (substeps as f64);
                    let sx = p0[0] + ivx * frac;
                    let sy = p0[1] + ivy * frac;
                    let sz = p0[2] + ivz * frac;

                    // 1. Check alive Mob AABBs along segment
                    for j in 0..orig_len {
                        if j == i || !entities[j].alive {
                            continue;
                        }
                        let epos = entities[j].pos;
                        // `ProjectileUtil.getEntityHitResult` grows the target's box by 0.3 on every side.
                        let hw = entities[j].half_width() + 0.3;
                        let h = entities[j].height();
                        if (sx - epos[0]).abs() <= hw
                            && (sz - epos[2]).abs() <= hw
                            && sy >= epos[1] - 0.3
                            && sy <= epos[1] + h + 0.3
                        {
                            if matches!(entities[j].kind, EntityKind::EndCrystal { .. }) {
                                entities[j].alive = false;
                                entities[i].alive = false;
                                explode_events.push(([epos[0], epos[1] + 0.5, epos[2]], 6.0, ExplosionOpts::default()));
                                hit_mob = true;
                                break 'sweep;
                            }
                            // Wave 17: Projectile (Snowball/Egg/Trident/WindCharge) reflecting a Ghast LargeFireball!
                            if pkind != ProjectileKind::LargeFireball
                                && matches!(
                                    entities[j].kind,
                                    EntityKind::Projectile {
                                        kind: ProjectileKind::LargeFireball,
                                        ..
                                    }
                                )
                            {
                                let fb_id = entities[j].id;
                                let src_opt = entity_meta.get(&fb_id).and_then(|m| m.fireball_source_id);
                                let mut rvel = if speed > 1e-4 {
                                    [(ivx / speed) * 0.6, (ivy / speed) * 0.6, (ivz / speed) * 0.6]
                                } else {
                                    [-entities[j].vel[0], -entities[j].vel[1], -entities[j].vel[2]]
                                };
                                if let Some(src_id) = src_opt {
                                    if let Some(gh) = entities.iter().find(|e| e.alive && e.id == src_id) {
                                        let dx = gh.pos[0] - epos[0];
                                        let dy = (gh.pos[1] + 2.0) - (epos[1] + 0.5);
                                        let dz = gh.pos[2] - epos[2];
                                        let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
                                        rvel = [(dx / d) * 0.6, (dy / d) * 0.6, (dz / d) * 0.6];
                                    }
                                }
                                entities[j].vel = rvel;
                                entity_meta.entry(fb_id).or_default().fireball_reflected = true;
                                *meta_flags |= EM_HAS_STATUS;
                                if pkind != ProjectileKind::Trident {
                                    entities[i].alive = false;
                                }
                                hit_mob = true;
                                break 'sweep;
                            }
                            let is_mob = matches!(entities[j].kind, EntityKind::Mob { .. });
                            if !is_mob {
                                continue;
                            }
                            if pkind == ProjectileKind::LargeFireball {
                                let (reflected, src_opt) = entity_meta
                                    .get(&entities[i].id)
                                    .map(|m| (m.fireball_reflected, m.fireball_source_id))
                                    .unwrap_or((false, None));
                                if !reflected && src_opt == Some(entities[j].id) {
                                    continue;
                                }
                                let target_eid = entities[j].id;
                                if let EntityKind::Mob { mob_type: mk_fb, health, hurt_cooldown, on_fire, .. } = &mut entities[j].kind {
                                    if *mk_fb == MobKind::Ghast && reflected {
                                        // Exact Mojang "Return to Sender": reflected LargeFireball deals 1000.0 instant-kill!
                                        *health -= 1000.0;
                                        *hurt_cooldown = 10;
                                        external_damaged_mobs.push(target_eid);
                                        entities[i].alive = false;
                                        hit_mob = true;
                                        break 'sweep;
                                    } else {
                                        if *hurt_cooldown == 0 {
                                            *health -= 6.0;
                                            *hurt_cooldown = 10;
                                            external_damaged_mobs.push(target_eid);
                                        }
                                        if !mk_fb.immune_to_fire() {
                                            *on_fire = (*on_fire).max(100);
                                        }
                                    }
                                }
                                entities[i].alive = false;
                                explode_events.push((
                                    [sx, sy, sz],
                                    1.0,
                                    ExplosionOpts {
                                        causes_fire: true,
                                        drop_decay: true,
                                        is_wither_blue: false,
                                        ignore_water: false,
                                    },
                                ));
                                hit_mob = true;
                                break 'sweep;
                            }
                            // Ignore self-hit for SmallFireball / ShulkerBullet fired by this mob!
                            if matches!(pkind, ProjectileKind::SmallFireball | ProjectileKind::ShulkerBullet | ProjectileKind::LlamaSpit)
                                && entity_meta
                                    .get(&entities[i].id)
                                    .and_then(|m| m.fireball_source_id)
                                    == Some(entities[j].id)
                            {
                                continue;
                            }
                            // Enderman dodges projectiles; Breeze deflects projectiles; Closed Shulker deflects arrows/tridents/snowballs/eggs!
                            if let EntityKind::Mob { mob_type: mk_hit, .. } = entities[j].kind {
                                if mk_hit == MobKind::Shulker
                                    && matches!(pkind, ProjectileKind::Trident | ProjectileKind::Snowball | ProjectileKind::Egg)
                                    && entity_meta.get(&entities[j].id).map(|m| m.shulker_peek).unwrap_or(0) == 0
                                {
                                    let rmag = (ivx * ivx + ivy * ivy + ivz * ivz).sqrt().max(0.1);
                                    entities[i].vel = [-ivx * 0.5, -ivy * 0.5 + 0.1, -ivz * 0.5];
                                    let nudge = hw + 0.3;
                                    entities[i].pos = [
                                        epos[0] - (ivx / rmag) * nudge,
                                        (sy - (ivy / rmag) * 0.2).clamp(epos[1], epos[1] + h),
                                        epos[2] - (ivz / rmag) * nudge,
                                    ];
                                    hit_mob = true;
                                    break 'sweep;
                                }
                                if mk_hit == MobKind::Enderman
                                    && !matches!(pkind, ProjectileKind::EnderPearl | ProjectileKind::SplashPotion | ProjectileKind::LingeringPotion)
                                {
                                    try_enderman_random_teleport(
                                        &mut entities[j],
                                        blocks,
                                        rules.min_world_y,
                                        &mut phys_rng,
                                        &mut vibrations,
                                    );
                                    continue;
                                }
                                if mk_hit == MobKind::Breeze && pkind != ProjectileKind::EnderPearl {
                                    let rmag = (ivx * ivx + ivy * ivy + ivz * ivz).sqrt().max(0.1);
                                    entities[i].vel = [-ivx * 0.65, -ivy * 0.65, -ivz * 0.65];
                                    let nudge = hw + 0.35;
                                    entities[i].pos = [
                                        epos[0] - (ivx / rmag) * nudge,
                                        (sy - (ivy / rmag) * 0.25).clamp(epos[1], epos[1] + h),
                                        epos[2] - (ivz / rmag) * nudge,
                                    ];
                                    hit_mob = true;
                                    break 'sweep;
                                }
                            }
                            if pkind == ProjectileKind::Trident {
                                let trid_id = entities[i].id;
                                let (impaling, loyalty) = entity_meta
                                    .get(&trid_id)
                                    .map(|m| (m.trident_impaling, m.trident_loyalty))
                                    .unwrap_or((0, 0));
                                let target_bp = entities[j].block_pos();
                                if let EntityKind::Mob { mob_type: tmk, health, hurt_cooldown, .. } = &mut entities[j].kind {
                                    if *hurt_cooldown == 0 {
                                        let impaling_applies = impaling > 0
                                            && (tmk.is_aquatic_mob()
                                                || (rules.bedrock_impaling_wet
                                                    && (get_block(blocks, target_bp).is_water()
                                                        || (matches!(env.weather, Weather::Rain | Weather::Thunder)
                                                            && can_see_sky(blocks, target_bp)))));
                                        let tdmg = 8.0 + if impaling_applies { 2.5 * (impaling as f32) } else { 0.0 };
                                        *health -= tdmg;
                                        *hurt_cooldown = 10;
                                        external_damaged_mobs.push(entities[j].id);
                                    }
                                }
                                entities[i].pos = [sx, sy, sz];
                                entities[i].vel = [0.0, -0.05, 0.0];
                                if loyalty > 0 {
                                    entity_meta.entry(trid_id).or_default().trident_returning = true;
                                    *meta_flags |= EM_HAS_STATUS;
                                }
                                // Vanilla Channeling Trident: hitting a sky-exposed mob during Thunder summons lightning!
                                if env.weather == Weather::Thunder
                                    && entity_meta.get(&entities[i].id).is_some_and(|m| m.trident_channeling)
                                {
                                    let mbp = entities[j].block_pos();
                                    if can_see_sky(blocks, mbp) {
                                        if let Some(ex) = extra.as_deref_mut() {
                                            ex.lightning_strikes.push(mbp);
                                        }
                                    }
                                }
                            } else if pkind == ProjectileKind::SmallFireball {
                                let target_eid = entities[j].id;
                                if let EntityKind::Mob { mob_type: mk_f, health, hurt_cooldown, on_fire, .. } = &mut entities[j].kind {
                                    if !mk_f.immune_to_fire() {
                                        if *hurt_cooldown == 0 {
                                            *health -= 5.0;
                                            *hurt_cooldown = 10;
                                            external_damaged_mobs.push(target_eid);
                                        }
                                        *on_fire = (*on_fire).max(100);
                                    }
                                }
                                entities[i].alive = false;
                            } else if pkind == ProjectileKind::WindCharge {
                                let target_eid = entities[j].id;
                                if let EntityKind::Mob { health, hurt_cooldown, .. } = &mut entities[j].kind {
                                    if *hurt_cooldown == 0 {
                                        *health -= 1.0;
                                        *hurt_cooldown = 10;
                                        external_damaged_mobs.push(target_eid);
                                    }
                                }
                                let wrad = entity_meta
                                    .get(&entities[i].id)
                                    .map(|m| if m.wind_burst_radius > 0.0 { m.wind_burst_radius as f64 } else { 2.5 })
                                    .unwrap_or(2.5);
                                entities[i].alive = false;
                                if rules.has_wind_charge {
                                    wind_bursts.push(([sx, sy, sz], wrad));
                                }
                                let hbp = Pos::new(sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
                                vibrations.push((hbp, VIB_EXPLOSION));
                            } else if pkind == ProjectileKind::ShulkerBullet {
                                // Wave 18 Gap #5: ShulkerBullet deals 4.0 HP + 200-GT Levitation (and triggers Shulker 1.17+ self-duplication!)
                                let target_eid = entities[j].id;
                                if let EntityKind::Mob { mob_type: mk_sb, health, hurt_cooldown, ai_timer, .. } = &mut entities[j].kind {
                                    if *hurt_cooldown == 0 {
                                        *health -= 4.0;
                                        *hurt_cooldown = 10;
                                        external_damaged_mobs.push(target_eid);
                                        if *mk_sb == MobKind::Shulker {
                                            *ai_timer = 0; // Prompt teleport + self-duplication!
                                        }
                                    }
                                    if *mk_sb != MobKind::Shulker {
                                        entity_meta.entry(target_eid).or_default().levitation_ticks = 200;
                                        *meta_flags |= EM_HAS_STATUS;
                                    }
                                }
                                entities[i].alive = false;
                            } else if pkind == ProjectileKind::LlamaSpit {
                                let target_eid = entities[j].id;
                                let worn = entity_meta.get(&target_eid).map_or((0.0, 0.0, 0), |m| (m.armor, m.armor_toughness, m.protection_points));
                                if let EntityKind::Mob { mob_type: hit, health, hurt_cooldown, .. } = &mut entities[j].kind {
                                    if *hurt_cooldown == 0 {
                                        let armor = (worn.0 + hit.natural_armor()) as f64;
                                        let dealt = mace_damage_after_armor(1.0, armor, worn.1 as f64, 0);
                                        *health -= damage_after_protection(dealt, worn.2) as f32;
                                        *hurt_cooldown = 10;
                                        external_damaged_mobs.push(target_eid);
                                    }
                                }
                                let flat = (ivx * ivx + ivz * ivz).sqrt().max(0.1);
                                entities[j].vel[0] += ivx / flat * 0.25;
                                entities[j].vel[2] += ivz / flat * 0.25;
                                entities[i].alive = false;
                            } else if pkind == ProjectileKind::DragonFireball {
                                entities[i].alive = false;
                                if rules.has_lingering_potion {
                                    let cid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(make_area_effect_cloud(
                                        cid,
                                        [sx, sy, sz],
                                        "harming".into(),
                                        3.0,
                                        600,
                                        0,
                                        true,
                                    ));
                                }
                                let hbp = Pos::new(sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
                                vibrations.push((hbp, VIB_EXPLOSION));
                            } else if pkind == ProjectileKind::LingeringPotion {
                                let pot_eff = entity_meta
                                    .get(&entities[i].id)
                                    .and_then(|m| m.potion_effect.clone())
                                    .unwrap_or_else(|| "poison".to_string());
                                entities[i].alive = false;
                                if rules.has_lingering_potion {
                                    let cid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(make_area_effect_cloud(
                                        cid,
                                        [sx, sy, sz],
                                        pot_eff,
                                        3.0,
                                        600,
                                        10,
                                        false,
                                    ));
                                }
                                let hbp = Pos::new(sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
                                vibrations.push((hbp, VIB_PROJECTILE_LAND));
                            } else if pkind == ProjectileKind::WitherSkull {
                                let is_charged = entity_meta
                                    .get(&entities[i].id)
                                    .map(|m| m.wither_skull_charged)
                                    .unwrap_or(false);
                                if let EntityKind::Mob { mob_type: mk2, health, hurt_cooldown, .. } = &mut entities[j].kind {
                                    if *mk2 != MobKind::Wither && *hurt_cooldown == 0 {
                                        *health -= 8.0;
                                        *hurt_cooldown = 10;
                                        external_damaged_mobs.push(entities[j].id);
                                        entity_meta.entry(entities[j].id).or_default().wither_ticks = 200;
                                    }
                                }
                                entities[i].alive = false;
                                explode_events.push((
                                    [sx, sy, sz],
                                    1.0,
                                    ExplosionOpts {
                                        causes_fire: false,
                                        drop_decay: true,
                                        is_wither_blue: is_charged,
                                        ignore_water: false,
                                    },
                                ));
                            } else if pkind == ProjectileKind::ExperienceBottle {
                                entities[i].alive = false;
                                let xid = *next_entity_id;
                                *next_entity_id += 1;
                                let xval = 3 + (splitmix64(&mut phys_rng) % 9) as u16;
                                newly_spawned.push(Entity {
                                    id: xid,
                                    pos: [sx, sy, sz],
                                    vel: [0.0, 0.1, 0.0],
                                    kind: EntityKind::XpOrb { value: xval },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                                let hbp = Pos::new(sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
                                vibrations.push((hbp, VIB_PROJECTILE_LAND));
                            } else if pkind == ProjectileKind::EnderPearl {
                                entities[i].alive = false;
                                pearl_teleports.push([sx, sy, sz]);
                                let hbp = Pos::new(sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
                                vibrations.push((hbp, VIB_TELEPORT));
                            } else {
                                if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Creaking, .. }) {
                                    if let Some(hp) = entity_meta.get(&entities[j].id).and_then(|m| m.creaking_heart_pos) {
                                        let cd_ok = entity_meta.get(&entities[j].id).map(|m| m.resin_cooldown == 0).unwrap_or(true);
                                        if cd_ok {
                                            entity_meta.entry(entities[j].id).or_default().resin_cooldown = 100;
                                            *meta_flags |= EM_HAS_STATUS;
                                            spawn_creaking_resin_near_heart(hp, blocks, &mut phys_rng, &mut changed, &mut dirty_orig);
                                        }
                                        entities[i].alive = false;
                                        hit_mob = true;
                                        break 'sweep;
                                    }
                                }
                                if pkind == ProjectileKind::Snowball {
                                    if let EntityKind::Mob { mob_type: MobKind::Blaze, health, hurt_cooldown, .. } = &mut entities[j].kind {
                                        if *hurt_cooldown == 0 {
                                            *health -= 3.0;
                                            *hurt_cooldown = 10;
                                            external_damaged_mobs.push(entities[j].id);
                                        }
                                    }
                                }
                                let m = (ivx * ivx + ivz * ivz).sqrt().max(0.1);
                                entities[j].vel[0] += (ivx / m) * 0.25;
                                entities[j].vel[2] += (ivz / m) * 0.25;
                                entities[i].alive = false;
                            }
                            hit_mob = true;
                            break 'sweep;
                        }
                    }

                    // 2. Check block AABB along segment (Trident also presses Wooden Buttons!)
                    let sbp = Pos::new(sx.floor() as i32, sy.floor() as i32, sz.floor() as i32);
                    let cell_air_fast = if changed.is_empty() {
                        fg_opt.map(|fg| fg.get(sbp).copied().unwrap_or(crate::mechanics::FastCell::AIR).is_air()).unwrap_or(false)
                    } else {
                        false
                    };
                    if !cell_air_fast {
                        if pkind == ProjectileKind::Trident
                            && matches!(get_block(blocks, sbp), Block::Button { wood: true, powered: false, .. })
                        {
                            note_dirty_opt(&mut dirty_orig, blocks, sbp);
                            if let Some(Block::Button { powered, .. }) = blocks.get_mut(&sbp) {
                                *powered = true;
                                changed.push(sbp);
                                vibrations.push((sbp, VIB_ACTIVATE));
                            }
                        }
                        let tblk = get_block(blocks, sbp);
                        if let Some((bmin, bmax)) = tblk.collision_aabb_in(blocks, sbp) {
                            let fx = sx - (sbp.x as f64);
                            let fy = sy - (sbp.y as f64);
                            let fz = sz - (sbp.z as f64);
                            if fx + 0.12 >= bmin[0]
                                && fx - 0.12 <= bmax[0]
                                && fy + 0.12 >= bmin[1]
                                && fy - 0.12 <= bmax[1]
                                && fz + 0.12 >= bmin[2]
                                && fz - 0.12 <= bmax[2]
                            {
                                hit_block_pos = Some((sbp, [sx, sy, sz]));
                                break 'sweep;
                            }
                        }
                    }
                    // 3. Stasis trapdoor collision right above top bubble column (bottom-half closed trapdoor!)
                    if pkind == ProjectileKind::EnderPearl {
                        let above_bp = sbp.offset(Dir::Up);
                        let ablk = get_block(blocks, above_bp);
                        let is_low_closed_td = matches!(ablk, Block::Trapdoor { open: false })
                            || matches!(
                                ablk,
                                Block::Custom { id, props, .. }
                                    if id.ends_with("_trapdoor")
                                        && props.get("open").map(String::as_str) != Some("true")
                                        && props.get("half").map(String::as_str) != Some("top")
                            );
                        if is_low_closed_td && sy >= (sbp.y as f64) + 0.88 {
                            hit_block_pos = Some((above_bp, [sx, sy, sz]));
                            break 'sweep;
                        }
                    }
                }

                if hit_mob {
                    continue;
                }

                if let Some((hit_bp, [hx, hy, hz])) = hit_block_pos {
                    note_dirty_opt(&mut dirty_orig, blocks, hit_bp);
                    let hit_pot = matches!(get_block(blocks, hit_bp), Block::Custom { id, .. } if id == "decorated_pot");
                    let hit_chorus = matches!(get_block(blocks, hit_bp), Block::Custom { id, .. } if id == "chorus_flower");
                    if hit_chorus && pkind != ProjectileKind::WindCharge {
                        blocks.remove(&hit_bp);
                        changed.push(hit_bp);
                        vibrations.push((hit_bp, VIB_BLOCK_DESTROY));
                        let cid = *next_entity_id;
                        *next_entity_id += 1;
                        newly_spawned.push(Entity {
                            id: cid,
                            pos: [hit_bp.x as f64 + 0.5, hit_bp.y as f64 + 0.3, hit_bp.z as f64 + 0.5],
                            vel: [0.0, 0.08, 0.0],
                            kind: EntityKind::Item { name: "chorus_flower".into(), count: 1 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        if pkind == ProjectileKind::EnderPearl {
                            entities[i].alive = false;
                            pearl_teleports.push([hx, hy, hz]);
                            vibrations.push((hit_bp, VIB_TELEPORT));
                        } else if pkind != ProjectileKind::Trident {
                            entities[i].alive = false;
                        }
                        continue;
                    }
                    if hit_pot && pkind != ProjectileKind::WindCharge {
                        blocks.remove(&hit_bp);
                        changed.push(hit_bp);
                        vibrations.push((hit_bp, VIB_BLOCK_DESTROY));
                        let bid = *next_entity_id;
                        *next_entity_id += 1;
                        newly_spawned.push(Entity {
                            id: bid,
                            pos: [hit_bp.x as f64 + 0.5, hit_bp.y as f64 + 0.3, hit_bp.z as f64 + 0.5],
                            vel: [0.0, 0.08, 0.0],
                            kind: EntityKind::Item { name: "brick".into(), count: 4 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        if let Some(pinv) = inventories.remove(&hit_bp) {
                            for st in pinv.slots.into_iter().flatten() {
                                if st.count > 0 {
                                    let sid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: sid,
                                        pos: [hit_bp.x as f64 + 0.5, hit_bp.y as f64 + 0.3, hit_bp.z as f64 + 0.5],
                                        vel: [0.0, 0.1, 0.0],
                                        kind: EntityKind::Item { name: st.item, count: st.count as u16 },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                }
                            }
                        }
                        if pkind == ProjectileKind::Trident {
                            entities[i].pos = [hx, hy, hz];
                            entities[i].vel = [0.0, -0.05, 0.0];
                        } else if pkind == ProjectileKind::EnderPearl {
                            entities[i].alive = false;
                            pearl_teleports.push([hx, hy, hz]);
                            vibrations.push((hit_bp, VIB_TELEPORT));
                        } else {
                            entities[i].alive = false;
                        }
                        continue;
                    }
                    let hit_bell = matches!(get_block(blocks, hit_bp), Block::Custom { id, .. } if id == "bell");
                    if let Some(Block::Target { power }) = blocks.get_mut(&hit_bp) {
                        *power = target_bullseye_power([hx, hy, hz], hit_bp);
                        changed.push(hit_bp);
                    }
                    if fast_flags.has_big_dripleaf
                        && rules.has_big_dripleaf
                        && matches!(get_block(blocks, hit_bp), Block::Custom { id, .. } if id == "big_dripleaf")
                    {
                        if let Some(ex) = extra.as_deref_mut() {
                            ex.dripleaf_proj_hit.push(hit_bp);
                        }
                    }
                    if fast_flags.has_redstone_ore && get_block(blocks, hit_bp).is_redstone_ore() {
                        if let Some(Block::Custom { props, .. }) = blocks.get_mut(&hit_bp) {
                            if props.get("lit").map(String::as_str) != Some("true") {
                                props.insert("lit".into(), "true".into());
                                changed.push(hit_bp);
                                if let Some(ex) = extra.as_deref_mut() {
                                    ex.redstone_ore_lit.push(hit_bp);
                                }
                            }
                        }
                    }
                    match pkind {
                        ProjectileKind::Trident => {
                            let trid_id = entities[i].id;
                            let hit_rod = get_block(blocks, hit_bp).is_lightning_rod();
                            if hit_rod
                                && env.weather == Weather::Thunder
                                && entity_meta.get(&trid_id).is_some_and(|m| m.trident_channeling)
                                && can_see_sky(blocks, hit_bp)
                            {
                                if let Some(ex) = extra.as_deref_mut() {
                                    ex.lightning_strikes.push(hit_bp);
                                }
                            }
                            vibrations.push((hit_bp, if hit_bell { VIB_BLOCK_CHANGE } else { VIB_PROJECTILE_LAND }));
                            entities[i].pos = [hx, hy, hz];
                            entities[i].vel = [0.0, 0.0, 0.0];
                            let loyalty = entity_meta.get(&trid_id).map(|m| m.trident_loyalty).unwrap_or(0);
                            if loyalty > 0 {
                                entity_meta.entry(trid_id).or_default().trident_returning = true;
                                *meta_flags |= EM_HAS_STATUS;
                                entities[i].kind = EntityKind::Projectile { kind: pkind, stuck: false };
                            } else {
                                entities[i].kind = EntityKind::Projectile { kind: pkind, stuck: true };
                            }
                        }
                        ProjectileKind::SmallFireball => {
                            entities[i].alive = false;
                            match get_block(blocks, hit_bp).clone() {
                                Block::Tnt => {
                                    blocks.remove(&hit_bp);
                                    let tid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: tid,
                                        pos: [hit_bp.x as f64 + 0.5, hit_bp.y as f64, hit_bp.z as f64 + 0.5],
                                        vel: primed_tnt_velocity(phys_rng, tid),
                                        kind: EntityKind::PrimedTnt { fuse: 80 },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    changed.push(hit_bp);
                                }
                                Block::Custom { id: ref cid, ref props, .. }
                                    if (matches!(cid.as_str(), "campfire" | "soul_campfire" | "candle" | "candle_cake")
                                        || cid.ends_with("_candle")
                                        || cid.ends_with("_candle_cake"))
                                        && props.get("waterlogged").map(String::as_str) != Some("true")
                                        && !waterlogged.contains(&hit_bp) =>
                                {
                                    if let Some(Block::Custom { props: cp, .. }) = blocks.get_mut(&hit_bp) {
                                        cp.insert("lit".into(), "true".into());
                                    }
                                    changed.push(hit_bp);
                                }
                                _ => {
                                    let prev_bp = Pos::new(
                                        (hx - ivx.signum() * 0.15).floor() as i32,
                                        (hy - ivy.signum() * 0.15).floor() as i32,
                                        (hz - ivz.signum() * 0.15).floor() as i32,
                                    );
                                    if get_block(blocks, prev_bp).is_air() {
                                        let below_fire = get_block(blocks, prev_bp.offset(Dir::Down));
                                        let on_soul = rules.has_respawn_anchor
                                            && (below_fire.is_soul_soil()
                                                || matches!(below_fire, Block::Solid { material: Material::SoulSand })
                                                || matches!(below_fire, Block::Custom { id, .. } if id == "soul_sand"));
                                        if let Some(ex) = extra.as_deref_mut() {
                                            ex.portal_ignitions.push(prev_bp);
                                        }
                                        note_dirty_opt(&mut dirty_orig, blocks, prev_bp);
                                        if on_soul {
                                            blocks.insert(prev_bp, Block::custom("soul_fire", BTreeMap::new()));
                                        } else {
                                            let mut fp = BTreeMap::new();
                                            fp.insert("age".into(), "0".into());
                                            blocks.insert(prev_bp, Block::custom("fire", fp));
                                            if let Some(ex) = extra.as_deref_mut() {
                                                ex.fire_ticks.push(prev_bp);
                                            }
                                        }
                                        changed.push(prev_bp);
                                    }
                                }
                            }
                            vibrations.push((hit_bp, VIB_PROJECTILE_LAND));
                        }
                        ProjectileKind::Egg => {
                            vibrations.push((hit_bp, if hit_bell { VIB_BLOCK_CHANGE } else { VIB_PROJECTILE_LAND }));
                            entities[i].alive = false;
                            if entities[i].id % 2 == 1 {
                                let cid = *next_entity_id;
                                *next_entity_id += 1;
                                let mut chick = Entity::new_mob(
                                    cid,
                                    [entities[i].pos[0], entities[i].pos[1].max(hit_bp.y as f64 + 0.05), entities[i].pos[2]],
                                    [0.0, 0.05, 0.0],
                                    MobKind::Chicken,
                                );
                                if let EntityKind::Mob { baby, .. } = &mut chick.kind {
                                    *baby = true;
                                }
                                newly_spawned.push(chick);
                            }
                        }
                        ProjectileKind::EnderPearl => {
                            entities[i].alive = false;
                            pearl_teleports.push([hx, hy, hz]);
                            // Emit VIB_TELEPORT (freq 4) FIRST so Calibrated/Standard Sculk Sensors receive freq 4!
                            vibrations.push((hit_bp, VIB_TELEPORT));
                        }
                        ProjectileKind::WindCharge => {
                            let wrad = entity_meta
                                .get(&entities[i].id)
                                .map(|m| if m.wind_burst_radius > 0.0 { m.wind_burst_radius as f64 } else { 2.5 })
                                .unwrap_or(2.5);
                            entities[i].alive = false;
                            if rules.has_wind_charge {
                                wind_bursts.push(([hx, hy, hz], wrad));
                            }
                            vibrations.push((hit_bp, VIB_EXPLOSION));
                        }
                        ProjectileKind::Snowball => {
                            vibrations.push((hit_bp, if hit_bell { VIB_BLOCK_CHANGE } else { VIB_PROJECTILE_LAND }));
                            entities[i].alive = false;
                        }
                        ProjectileKind::LargeFireball => {
                            entities[i].alive = false;
                            explode_events.push((
                                [hx, hy, hz],
                                1.0,
                                ExplosionOpts {
                                    causes_fire: true,
                                    drop_decay: true,
                                    is_wither_blue: false,
                                    ignore_water: false,
                                },
                            ));
                            vibrations.push((hit_bp, VIB_EXPLOSION));
                        }
                        ProjectileKind::WitherSkull => {
                            let is_charged = entity_meta
                                .get(&entities[i].id)
                                .map(|m| m.wither_skull_charged)
                                .unwrap_or(false);
                            entities[i].alive = false;
                            explode_events.push((
                                [hx, hy, hz],
                                1.0,
                                ExplosionOpts {
                                    causes_fire: false,
                                    drop_decay: true,
                                    is_wither_blue: is_charged,
                                    ignore_water: false,
                                },
                            ));
                        }
                        ProjectileKind::ExperienceBottle => {
                            entities[i].alive = false;
                            let xid = *next_entity_id;
                            *next_entity_id += 1;
                            let xval = 3 + (splitmix64(&mut phys_rng) % 9) as u16;
                            newly_spawned.push(Entity {
                                id: xid,
                                pos: [hx, hy + 0.1, hz],
                                vel: [0.0, 0.1, 0.0],
                                kind: EntityKind::XpOrb { value: xval },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            vibrations.push((hit_bp, VIB_PROJECTILE_LAND));
                        }
                        ProjectileKind::LingeringPotion => {
                            let pot_eff = entity_meta
                                .get(&entities[i].id)
                                .and_then(|m| m.potion_effect.clone())
                                .unwrap_or_else(|| "poison".to_string());
                            entities[i].alive = false;
                            if rules.has_lingering_potion {
                                let cid = *next_entity_id;
                                *next_entity_id += 1;
                                newly_spawned.push(make_area_effect_cloud(
                                    cid,
                                    [hx, hy, hz],
                                    pot_eff,
                                    3.0,
                                    600,
                                    10,
                                    false,
                                ));
                            }
                            vibrations.push((hit_bp, VIB_PROJECTILE_LAND));
                        }
                        ProjectileKind::DragonFireball => {
                            entities[i].alive = false;
                            if rules.has_lingering_potion {
                                let cid = *next_entity_id;
                                *next_entity_id += 1;
                                newly_spawned.push(make_area_effect_cloud(
                                    cid,
                                    [hx, hy, hz],
                                    "harming".into(),
                                    3.0,
                                    600,
                                    0,
                                    true,
                                ));
                            }
                            vibrations.push((hit_bp, VIB_EXPLOSION));
                        }
                        ProjectileKind::SplashPotion => {
                            let pot_eff = entity_meta
                                .get(&entities[i].id)
                                .and_then(|m| m.potion_effect.clone())
                                .unwrap_or_else(|| "water".to_string());
                            entities[i].alive = false;
                            if pot_eff == "water" || pot_eff == "splash_water_bottle" {
                                // Extinguish fire, soul_fire, campfire, soul_campfire in 3x3x3!
                                for dy in -1..=1 {
                                    for dz in -1..=1 {
                                        for dx in -1..=1 {
                                            let ep = hit_bp.add(dx, dy, dz);
                                            let eb = get_block(blocks, ep).clone();
                                            if let Block::Custom { id, mut props, .. } = eb {
                                                if id == "fire" || id == "soul_fire" {
                                                    note_dirty_opt(&mut dirty_orig, blocks, ep);
                                                    blocks.remove(&ep);
                                                    changed.push(ep);
                                                } else if (id == "campfire" || id == "soul_campfire")
                                                    && props.get("lit").map(String::as_str) != Some("false")
                                                {
                                                    note_dirty_opt(&mut dirty_orig, blocks, ep);
                                                    props.insert("lit".into(), "false".into());
                                                    blocks.insert(ep, Block::custom(id, props));
                                                    changed.push(ep);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            // Apply 4.0-block splash radius effect to nearby mobs!
                            for j in 0..orig_len {
                                if j == i || !entities[j].alive { continue; }
                                let dx = entities[j].pos[0] - hx;
                                let dy = entities[j].pos[1] - hy;
                                let dz = entities[j].pos[2] - hz;
                                if dx * dx + dy * dy + dz * dz > 16.0 { continue; }
                                let tid = entities[j].id;
                                let mut tp_enderman = false;
                                if let EntityKind::Mob { mob_type: mk, health: ref mut mh, max_health: mmh, on_fire: ref mut mof, hurt_cooldown: ref mut mhc, .. } = &mut entities[j].kind {
                                    if pot_eff == "water" || pot_eff == "splash_water_bottle" {
                                        *mof = 0;
                                        if matches!(*mk, MobKind::Blaze | MobKind::SnowGolem | MobKind::Enderman | MobKind::Strider) {
                                            *mh -= 1.0;
                                            *mhc = 10;
                                            external_damaged_mobs.push(tid);
                                            if *mk == MobKind::Enderman && *mh > 0.0 {
                                                tp_enderman = true;
                                            }
                                        }
                                    } else if pot_eff.contains("weakness") {
                                        entity_meta.entry(tid).or_default().weakness_ticks = 1800;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("slowness") {
                                        entity_meta.entry(tid).or_default().slowness_ticks = 1800;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("poison") {
                                        if !is_poison_immune(*mk) {
                                            entity_meta.entry(tid).or_default().poison_ticks = 900;
                                            *meta_flags |= EM_HAS_STATUS;
                                        }
                                    } else if pot_eff.contains("harming") {
                                        if mk.is_undead_mob() {
                                            *mh = (*mh + 6.0).min(*mmh);
                                        } else {
                                            // Wave 18 Gap #1: Witch has 85% magic damage resistance!
                                            let dmg = if *mk == MobKind::Witch { 6.0 * 0.15 } else { 6.0 };
                                            apply_damage_with_status(dmg, mh, tid, false, entity_meta);
                                            *mhc = 10;
                                            external_damaged_mobs.push(tid);
                                        }
                                    } else if pot_eff.contains("healing") {
                                        if mk.is_undead_mob() {
                                            apply_damage_with_status(6.0, mh, tid, false, entity_meta);
                                            *mhc = 10;
                                            external_damaged_mobs.push(tid);
                                        } else {
                                            *mh = (*mh + 6.0).min(*mmh);
                                        }
                                    } else if pot_eff.contains("regeneration") {
                                        if !mk.is_undead_mob() {
                                            let m = entity_meta.entry(tid).or_default();
                                            m.regeneration_ticks = m.regeneration_ticks.max(900);
                                            *meta_flags |= EM_HAS_STATUS;
                                        }
                                    } else if pot_eff.contains("strength") {
                                        let m = entity_meta.entry(tid).or_default();
                                        m.strength_ticks = m.strength_ticks.max(3600);
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("resistance") {
                                        let m = entity_meta.entry(tid).or_default();
                                        m.resistance_ticks = m.resistance_ticks.max(1800);
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("swiftness") {
                                        let m = entity_meta.entry(tid).or_default();
                                        m.swiftness_ticks = m.swiftness_ticks.max(3600);
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("fire_resistance") {
                                        let m = entity_meta.entry(tid).or_default();
                                        m.fire_resistance_ticks = m.fire_resistance_ticks.max(3600);
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("water_breathing") {
                                        let m = entity_meta.entry(tid).or_default();
                                        m.water_breathing_ticks = m.water_breathing_ticks.max(3600);
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("wither") {
                                        entity_meta.entry(tid).or_default().wither_ticks = 800;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("oozing") && rules.has_trial_spawner && *mk != MobKind::Slime {
                                        entity_meta.entry(tid).or_default().oozing_ticks = 3600;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("weaving") && rules.has_trial_spawner {
                                        entity_meta.entry(tid).or_default().weaving_ticks = 3600;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("wind_charged") && rules.has_trial_spawner {
                                        entity_meta.entry(tid).or_default().wind_charged_ticks = 3600;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if pot_eff.contains("infested") && rules.has_trial_spawner && *mk != MobKind::Silverfish {
                                        entity_meta.entry(tid).or_default().infested_ticks = 3600;
                                        *meta_flags |= EM_HAS_STATUS;
                                    }
                                }
                                if tp_enderman {
                                    try_enderman_random_teleport(&mut entities[j], blocks, rules.min_world_y, &mut phys_rng, &mut vibrations);
                                }
                            }
                            vibrations.push((hit_bp, VIB_PROJECTILE_LAND));
                        }
                        ProjectileKind::ShulkerBullet | ProjectileKind::LlamaSpit => {
                            entities[i].alive = false;
                            vibrations.push((hit_bp, VIB_PROJECTILE_LAND));
                        }
                        ProjectileKind::FireworkRocket | ProjectileKind::FishingBobber => {}
                    }
                } else {
                    let nx = p0[0] + ivx;
                    let ny = p0[1] + ivy;
                    let nz = p0[2] + ivz;
                    entities[i].pos = [nx, ny, nz];
                    let target_bp = Pos::new(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
                    // Vanilla ThrowableProjectile order: move -> drag -> gravity!
                    let drag = if matches!(
                        pkind,
                        ProjectileKind::WindCharge
                            | ProjectileKind::SmallFireball
                            | ProjectileKind::WitherSkull
                            | ProjectileKind::ShulkerBullet
                            | ProjectileKind::DragonFireball
                    ) {
                        1.0 // Vanilla AbstractWindCharge, SmallFireball, WitherSkull & ShulkerBullet have zero air drag!
                    } else if pkind == ProjectileKind::Trident {
                        0.99 // Vanilla ThrownTrident.getWaterInertia() = 0.99!
                    } else if get_block(blocks, target_bp).is_water() {
                        0.80
                    } else {
                        0.99
                    };
                    entities[i].vel[0] *= drag;
                    entities[i].vel[1] *= drag;
                    entities[i].vel[2] *= drag;
                    if pkind == ProjectileKind::EnderPearl {
                        let now_in_up = matches!(get_block(blocks, target_bp), Block::BubbleColumn { upward: true });
                        let below_up = matches!(get_block(blocks, target_bp.offset(Dir::Down)), Block::BubbleColumn { upward: true });
                        let fast_ftl = entities[i].vel[0].abs() + entities[i].vel[2].abs() > 1.5
                            || entities[i].vel[1] > 0.35;
                        if !now_in_up && (!below_up || fast_ftl || entities[i].pos[1] > (target_bp.y as f64) + 0.35) {
                            entities[i].vel[1] -= 0.03;
                        }
                    }
                }
            }
            EntityDispatch::Minecart {
                axis,
                variant,
                mut fuse,
            } => {
                let cart_id = entities[i].id;
                let cur_bp = entities[i].block_pos();
                // Mojang `y - 1` descending-rail snap so carts rolling off high rails seamlessly engage lower slopes!
                let mut rail_bp = cur_bp;
                let mut rail_info: Option<(RailKind, RailAxis, bool)> = match get_block(blocks, rail_bp) {
                    Block::Rail { kind, axis, powered } => Some((*kind, *axis, *powered)),
                    _ => None,
                };
                if rail_info.is_none() {
                    let below_bp = cur_bp.offset(Dir::Down);
                    if entities[i].pos[1] <= (below_bp.y as f64) + 1.15 {
                        if let Block::Rail { kind, axis, powered } = get_block(blocks, below_bp) {
                            rail_bp = below_bp;
                            rail_info = Some((*kind, *axis, *powered));
                        }
                    }
                }
                let mut inv_dirty = false;

                // Activator Rail effects (prime TNT minecart, latch HopperMinecart enabled/disabled, eject passenger!)
                let on_powered_activator = matches!(rail_info, Some((RailKind::Activator, _, true)));
                if variant == MinecartKind::Hopper {
                    if let Some((RailKind::Activator, _, powered)) = rail_info {
                        if powered {
                            entity_meta.entry(cart_id).or_default().hopper_disabled = true;
                        } else if let Some(m) = entity_meta.get_mut(&cart_id) {
                            m.hopper_disabled = false;
                        }
                    }
                }
                let hopper_enabled = !entity_meta
                    .get(&cart_id)
                    .map(|m| m.hopper_disabled)
                    .unwrap_or(false);
                if on_powered_activator && variant == MinecartKind::Tnt && fuse.is_none() {
                    fuse = Some(80);
                }
                // Powered Activator Rail ejects any riding passenger safely to a perpendicular clear block (+ 20 GT dismount cooldown)!
                if on_powered_activator {
                    if let Some(pid) = entity_meta.get_mut(&cart_id).and_then(|m| m.passenger.take()) {
                        let pm = entity_meta.entry(pid).or_default();
                        pm.vehicle = None;
                        pm.dismount_cooldown = 20;
                        *meta_flags |= EM_HAS_STATUS;
                        let raxis_cur = rail_info.map(|(_, a, _)| a).unwrap_or(axis);
                        let perp_dirs: [Dir; 4] = match raxis_cur {
                            RailAxis::EastWest | RailAxis::AscendingEast | RailAxis::AscendingWest => {
                                [Dir::North, Dir::South, Dir::East, Dir::West]
                            }
                            _ => [Dir::East, Dir::West, Dir::North, Dir::South],
                        };
                        let mut safe_spot: Option<[f64; 3]> = None;
                        for d in perp_dirs {
                            let cand = rail_bp.offset(d);
                            let c0 = get_block(blocks, cand);
                            let c1 = get_block(blocks, cand.offset(Dir::Up));
                            let floor = get_block(blocks, cand.offset(Dir::Down));
                            let hazard = matches!(c0, Block::Fluid { kind: FluidKind::Lava, .. })
                                || matches!(c0, Block::Custom { id, .. } if matches!(id.as_str(), "fire" | "soul_fire" | "cactus" | "lava_cauldron"));
                            if !c0.is_collidable() && !c1.is_collidable() && !hazard && floor.is_collidable() {
                                safe_spot = Some([cand.x as f64 + 0.5, cand.y as f64, cand.z as f64 + 0.5]);
                                break;
                            }
                        }
                        if let Some(pe) = entities.iter_mut().find(|e| e.id == pid && e.alive) {
                            if let Some(sp) = safe_spot {
                                pe.pos = sp;
                                pe.vel = [0.0, 0.0, 0.0];
                                pe.on_ground = true;
                            } else {
                                pe.pos = [rail_bp.x as f64 + 0.5, rail_bp.y as f64 + 1.0, rail_bp.z as f64 + 0.5];
                                pe.vel = [0.0, 0.1, 0.0];
                                pe.on_ground = false;
                            }
                        }
                    }
                }
                // Vanilla Minecart auto-mount: empty Regular Minecart picks up colliding living mobs (excl. IronGolem/Shulker/dismount cooldown)!
                if variant == MinecartKind::Normal
                    && !on_powered_activator
                    && entity_meta.get(&cart_id).and_then(|m| m.passenger).is_none()
                    && orig_len > 1
                {
                    let (cx, cy, cz) = (entities[i].pos[0], entities[i].pos[1], entities[i].pos[2]);
                    let mut mount_id: Option<u32> = None;
                    for j in 0..orig_len {
                        if j == i || !entities[j].alive {
                            continue;
                        }
                        if let EntityKind::Mob { mob_type, .. } = entities[j].kind {
                            if matches!(mob_type, MobKind::IronGolem | MobKind::Shulker) {
                                continue;
                            }
                            let mid = entities[j].id;
                            let blocked = entity_meta
                                .get(&mid)
                                .map(|m| m.vehicle.is_some() || m.dismount_cooldown > 0)
                                .unwrap_or(false);
                            if blocked {
                                continue;
                            }
                            let dx = (entities[j].pos[0] - cx).abs();
                            let dy = (entities[j].pos[1] - cy).abs();
                            let dz = (entities[j].pos[2] - cz).abs();
                            if dx < 0.85 && dz < 0.85 && dy < 0.85 {
                                mount_id = Some(mid);
                                break;
                            }
                        }
                    }
                    if let Some(mid) = mount_id {
                        entity_meta.entry(cart_id).or_default().passenger = Some(mid);
                        entity_meta.entry(mid).or_default().vehicle = Some(cart_id);
                        *meta_flags |= EM_HAS_PASSENGER;
                    }
                }

                // TNT Minecart fuse countdown (exact Mojang speed-scaled explosion power!)
                if let Some(f) = fuse {
                    let nf = f.saturating_sub(1);
                    if nf == 0 {
                        entities[i].alive = false;
                        let speed_sq = entities[i].vel[0] * entities[i].vel[0] + entities[i].vel[2] * entities[i].vel[2];
                        let pwr = tnt_minecart_power(speed_sq, &mut phys_rng);
                        explode_events.push(([entities[i].pos[0], entities[i].pos[1] + 0.25, entities[i].pos[2]], pwr, ExplosionOpts { causes_fire: false, drop_decay: rules.tnt_explosion_drop_decay, is_wither_blue: false, ignore_water: false }));
                        continue;
                    } else {
                        fuse = Some(nf);
                    }
                }

                // Zero-clone Hopper Minecart suction (in-place double split_at_mut, latched Activator Rail enabled flag!)
                // Exact vanilla: if a block container sits directly above, pull ONLY from container (never suck loose items through it!).
                if variant == MinecartKind::Hopper && hopper_enabled {
                    let above_bp = cur_bp.offset(Dir::Up);
                    let above2_bp = above_bp.offset(Dir::Up);
                    let (above_is_solid, above_has_container, is_above_furnace, is_above_brewing, is_above_bookshelf, is_above_jukebox, is_above_full_composter) = {
                        let above_ref = get_block(blocks, above_bp);
                        let solid = above_ref.is_collidable();
                        let furn = matches!(
                            above_ref,
                            Block::Container { kind: ContainerKind::Furnace, .. }
                        ) || matches!(
                            above_ref,
                            Block::Custom { id, .. } if matches!(id.as_str(), "furnace" | "blast_furnace" | "smoker")
                        );
                        let brew = matches!(above_ref, Block::Custom { id, .. } if id == "brewing_stand");
                        let shelf = matches!(above_ref, Block::Custom { id, .. } if id == "chiseled_bookshelf");
                        let juke = matches!(above_ref, Block::Custom { id, .. } if id == "jukebox");
                        let juke_playing = matches!(
                            above_ref,
                            Block::Custom { id, props, .. } if id == "jukebox" && crate::mechanics::jukebox_is_playing(props)
                        );
                        let comp = matches!(
                            above_ref,
                            Block::Container { kind: ContainerKind::Composter, signal: 8, .. }
                        ) || matches!(
                            above_ref,
                            Block::Custom { id, props, .. } if id == "composter" && props.get("level").map(String::as_str) == Some("8")
                        );
                        let has_cont = comp || (!juke_playing && Inventory::slot_spec_for_block(above_ref).is_some());
                        (solid, has_cont, furn, brew, shelf, juke, comp)
                    };
                    let (before, rest) = entities.split_at_mut(i);
                    let (cur_slice, after) = rest.split_at_mut(1);
                    let cur = &mut cur_slice[0];
                    if let EntityKind::Minecart {
                        inventory: Some(ref mut minv),
                        ..
                    } = cur.kind
                    {
                        if above_has_container {
                            // Bedrock Hopper Minecart pulls 1 item / 2 GT (10 items/s); Java pulls 1 item / 1 GT (20 items/s)!
                            let can_pull_now = if rules.hopper_minecart_cooldown > 0 {
                                let meta = entity_meta.entry(cart_id).or_default();
                                if meta.cart_suction_cooldown > 0 {
                                    meta.cart_suction_cooldown -= 1;
                                    false
                                } else {
                                    meta.cart_suction_cooldown = rules.hopper_minecart_cooldown;
                                    true
                                }
                            } else {
                                true
                            };
                            if can_pull_now {
                            // Pull 1 item from container directly above (zero Block::clone!)
                            if is_above_full_composter && minv.can_insert_one("bone_meal", 64) {
                                minv.insert_one("bone_meal", 64);
                                note_dirty_opt(&mut dirty_orig, blocks, above_bp);
                                match blocks.get_mut(&above_bp) {
                                    Some(Block::Container { kind: ContainerKind::Composter, signal, .. }) => *signal = 0,
                                    Some(Block::Custom { id, props, .. }) if id == "composter" => {
                                        props.insert("level".into(), "0".into());
                                    }
        _ => {}
                                }
                                changed.push(above_bp);
                                inv_dirty = true;
                            } else if !crate::mechanics::chest_closed_to_hoppers(blocks, above_bp, rules) {
                                let mut pulled_from_above = false;
                                if let Some(above_inv) = inventories.get_mut(&above_bp) {
                                    let mut bookshelf_slot: Option<usize> = None;
                                    let picked = if is_above_furnace {
                                        let mut got = None;
                                        if let Some(slot2) = above_inv.slots.get_mut(2) {
                                            if let Some(st) = slot2.as_mut() {
                                                if st.count > 0 && minv.can_insert_one(&st.item, st.max_stack) {
                                                    got = Some(crate::storage::ItemStack {
                                                        item: st.item.clone(),
                                                        count: 1,
                                                        max_stack: st.max_stack,
                                                        contents: st.contents.clone(),
                                                    });
                                                    st.count -= 1;
                                                    if st.count == 0 { *slot2 = None; }
                                                }
                                            }
                                        }
                                        if got.is_none() {
                                            if let Some(slot1) = above_inv.slots.get_mut(1) {
                                                if let Some(st) = slot1.as_mut() {
                                                    if matches!(st.item.as_str(), "bucket" | "water_bucket") && st.count > 0 && minv.can_insert_one(&st.item, st.max_stack) {
                                                        got = Some(crate::storage::ItemStack {
                                                            item: st.item.clone(),
                                                            count: 1,
                                                            max_stack: st.max_stack,
                                                            contents: None,
                                                        });
                                                        st.count -= 1;
                                                        if st.count == 0 { *slot1 = None; }
                                                    }
                                                }
                                            }
                                        }
                                        got
                                    } else if is_above_brewing {
                                        // Brewing Stand bottom extraction: bottle slots 0..3 OR spent `glass_bottle` from slot 3 (dragon_breath)!
                                        let mut got = None;
                                        for si in 0..above_inv.slots.len().min(3) {
                                            if let Some(st) = above_inv.slots[si].as_mut() {
                                                if st.count > 0 && minv.can_insert_one(&st.item, st.max_stack) {
                                                    got = Some(crate::storage::ItemStack {
                                                        item: st.item.clone(),
                                                        count: 1,
                                                        max_stack: st.max_stack,
                                                        contents: st.contents.clone(),
                                                    });
                                                    st.count -= 1;
                                                    if st.count == 0 { above_inv.slots[si] = None; }
                                                    break;
                                                }
                                            }
                                        }
                                        if got.is_none() {
                                            if let Some(slot3) = above_inv.slots.get_mut(3) {
                                                if let Some(st) = slot3.as_mut() {
                                                    if st.item == "glass_bottle" && st.count > 0 && minv.can_insert_one(&st.item, st.max_stack) {
                                                        got = Some(crate::storage::ItemStack {
                                                            item: st.item.clone(),
                                                            count: 1,
                                                            max_stack: st.max_stack,
                                                            contents: None,
                                                        });
                                                        st.count -= 1;
                                                        if st.count == 0 { *slot3 = None; }
                                                    }
                                                }
                                            }
                                        }
                                        got
                                    } else if is_above_bookshelf {
                                        let mut got = None;
                                        for si in 0..above_inv.slots.len().min(6) {
                                            if let Some(st) = above_inv.slots[si].as_mut() {
                                                if st.count > 0 && minv.can_insert_one(&st.item, st.max_stack) {
                                                    got = Some(crate::storage::ItemStack {
                                                        item: st.item.clone(),
                                                        count: 1,
                                                        max_stack: st.max_stack,
                                                        contents: st.contents.clone(),
                                                    });
                                                    st.count -= 1;
                                                    if st.count == 0 { above_inv.slots[si] = None; }
                                                    bookshelf_slot = Some(si);
                                                    break;
                                                }
                                            }
                                        }
                                        got
                                    } else {
                                        above_inv.extract_one_where(|st| minv.can_insert_one(&st.item, st.max_stack))
                                    };
                                    if let Some(st) = picked {
                                        minv.insert_one_stack(st);
                                        note_dirty_opt(&mut dirty_orig, blocks, above_bp);
                                        if let Some(ab) = blocks.get_mut(&above_bp) {
                                            sync_block_from_inventory(ab, above_inv);
                                            if is_above_bookshelf {
                                                if let Block::Custom { id, props, .. } = ab {
                                                    if id == "chiseled_bookshelf" {
                                                        for (si, sl) in above_inv.slots.iter().enumerate().take(6) {
                                                            let occ = sl.as_ref().map(|s| s.count > 0).unwrap_or(false);
                                                            props.insert(format!("slot_{}_occupied", si), if occ { "true" } else { "false" }.into());
                                                        }
                                                        if let Some(si) = bookshelf_slot {
                                                            props.insert("last_interacted_slot".into(), (si + 1).to_string());
                                                        }
                                                        changed.push(above_bp);
                                                    }
                                                }
                                            } else if is_above_jukebox || is_above_brewing {
                                                changed.push(above_bp);
                                            }
                                        }
                                        inv_changed.push(above_bp);
                                        if let Some(partner) = crate::mechanics::double_chest_partner(blocks, above_bp) {
                                            inv_changed.push(partner);
                                        }
                                        inv_dirty = true;
                                        pulled_from_above = true;
                                    }
                                }
                                // Independent Double Chest partner pull (works EVEN IF `above_bp` half is completely empty / not in `inventories`!)
                                if !pulled_from_above {
                                    if let Some(partner) = crate::mechanics::double_chest_partner(blocks, above_bp) {
                                        if let Some(pinv) = inventories.get_mut(&partner) {
                                            if let Some(st) = pinv.extract_one_where(|st| minv.can_insert_one(&st.item, st.max_stack)) {
                                                minv.insert_one_stack(st);
                                                note_dirty_opt(&mut dirty_orig, blocks, partner);
                                                if let Some(pb) = blocks.get_mut(&partner) {
                                                    sync_block_from_inventory(pb, pinv);
                                                }
                                                inv_changed.push(above_bp);
                                                inv_changed.push(partner);
                                                inv_dirty = true;
                                            }
                                        }
                                    }
                                }
                            }
                            }
                        } else {
                            // 1. Check entity container (Chest Minecart / Chest Boat) intersecting `above_bp` first; else suck 1 dropped Item stack!
                            let mut pulled_ent_cont = false;
                            let can_pull_ent = if rules.hopper_minecart_cooldown > 0 {
                                let meta = entity_meta.entry(cart_id).or_default();
                                if meta.cart_suction_cooldown > 0 {
                                    meta.cart_suction_cooldown -= 1;
                                    false
                                } else {
                                    true
                                }
                            } else {
                                true
                            };
                            if can_pull_ent {
                            for other in before.iter_mut().chain(after[..(orig_len - i - 1)].iter_mut()) {
                                if !other.alive || !crate::sim::entity_container_intersects_block(other, above_bp) {
                                    continue;
                                }
                                let oinv_opt = match &mut other.kind {
                                    EntityKind::Minecart { variant: MinecartKind::Chest | MinecartKind::Hopper, inventory: Some(inv), .. } => Some(inv),
                                    EntityKind::Boat { inventory: Some(inv), .. } => Some(inv),
                                    _ => None,
                                };
                                if let Some(oinv) = oinv_opt {
                                    if let Some(st) = oinv.extract_one_where(|st| minv.can_insert_one(&st.item, st.max_stack)) {
                                        minv.insert_one_stack(st);
                                        if rules.hopper_minecart_cooldown > 0 {
                                            entity_meta.entry(cart_id).or_default().cart_suction_cooldown = rules.hopper_minecart_cooldown;
                                        }
                                        inv_dirty = true;
                                        pulled_ent_cont = true;
                                        break;
                                    }
                                }
                            }
                            }
                            if !pulled_ent_cont {
                                // Suck up 1 dropped Item entity stack in cur_bp, above_bp, or resting on top of a solid floor at above_bp!
                                for other in before.iter_mut().chain(after[..(orig_len - i - 1)].iter_mut()) {
                                    if !other.alive {
                                        continue;
                                    }
                                    let ebp = other.block_pos();
                                    let in_suction_zone = ebp == cur_bp
                                        || ebp == above_bp
                                        || (above_is_solid
                                            && ebp == above2_bp
                                            && other.pos[1] <= (cur_bp.y as f64) + 2.35);
                                    if !in_suction_zone {
                                        continue;
                                    }
                                    let other_id = other.id;
                                    if let EntityKind::Item {
                                        name: ref iname,
                                        count: ref mut icnt,
                                    } = other.kind
                                    {
                                        let ms = default_max_stack(iname);
                                        let shulk_box = if iname == "shulker_box" || iname.ends_with("_shulker_box") {
                                            entity_meta.get(&other_id).and_then(|m| m.shulker_contents.clone())
                                        } else {
                                            None
                                        };
                                        let inserted = if let Some(sc) = shulk_box {
                                            if minv.insert_one_stack(crate::storage::ItemStack::with_contents(iname, ms, Some(sc))) {
                                                entity_meta.remove(&other_id);
                                                1
                                            } else {
                                                0
                                            }
                                        } else {
                                            minv.insert_many(iname, *icnt, ms)
                                        };
                                        if inserted > 0 {
                                            inv_dirty = true;
                                            if inserted >= *icnt {
                                                other.alive = false;
                                            } else {
                                                *icnt -= inserted;
                                            }
                                            // Exact Mojang `MinecartHopper.suckInItems`: sucks ALL loose item stacks in range in 1 GT!
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                let cart_has_passenger = entity_meta.get(&cart_id).and_then(|m| m.passenger).is_some();
                let cart_rail_drag: f64 = match &entities[i].kind {
                    EntityKind::Minecart {
                        variant: MinecartKind::Chest | MinecartKind::Hopper,
                        inventory,
                        ..
                    } => {
                        let ss = inventory
                            .as_ref()
                            .map(|inv| inv.comparator_signal(false))
                            .unwrap_or(0);
                        0.98 + (15u8.saturating_sub(ss) as f64) * 0.001
                    }
                    _ if cart_has_passenger => 0.997,
                    _ => 0.96,
                };
                let mut next_axis = axis;
                // Since 1.17 a classic cart runs at half speed in water, and slopes pull it only a fifth as hard.
                let cart_in_water = rules.version.goals_every_second_tick() && is_water_at(get_block(blocks, cur_bp), cur_bp, waterlogged);
                let max_cart_speed = if rules.minecart_speed_experiment {
                    let base_bps = env.minecart_max_speed.unwrap_or(24.0).clamp(1.0, 1000.0);
                    let m = base_bps / 20.0;
                    if get_block(blocks, cur_bp).is_water() { m * 0.5 } else { m }
                } else if cart_in_water {
                    0.2
                } else {
                    0.4
                };
                // Classic carts (vanilla `moveAlongTrack`): one step is at most 0.4 blocks and 3/4 as long with a rider,
                // while the speed they keep may be higher.
                let cart_load_mult = if cart_has_passenger { 0.75 } else { 1.0 };
                let kept_max = if rules.minecart_speed_experiment { max_cart_speed } else { CART_MAX_KEPT_SPEED };
                let mut tnt_instant_boom = false;
                let mut tnt_boom_spd2: f64 = 0.0;
                match rail_info {
                    Some((kind, raxis, powered)) => {
                        next_axis = raxis;
                        if let Some(m) = entity_meta.get_mut(&cart_id) {
                            m.fall_distance = 0.0;
                        }
                        if raxis.is_curve() {
                            // Mojang 45-degree diagonal chord cornering (prevents 1-wide corner wall clipping at high speed!)
                            let [d0, d1] = raxis.dirs();
                            let cx = rail_bp.x as f64 + 0.5;
                            let cz = rail_bp.z as f64 + 0.5;
                            let (dx0, _, dz0) = d0.delta();
                            let (dx1, _, dz1) = d1.delta();
                            let e0 = [cx + 0.5 * (dx0 as f64), cz + 0.5 * (dz0 as f64)];
                            let e1 = [cx + 0.5 * (dx1 as f64), cz + 0.5 * (dz1 as f64)];
                            let mut tx = e1[0] - e0[0];
                            let mut tz = e1[1] - e0[1];
                            let proj = entities[i].vel[0] * tx + entities[i].vel[2] * tz;
                            let (start, end, exit_dir) = if proj >= 0.0 {
                                (e0, e1, d1)
                            } else {
                                tx = -tx;
                                tz = -tz;
                                (e1, e0, d0)
                            };
                            let ux = tx * std::f64::consts::SQRT_2;
                            let uz = tz * std::f64::consts::SQRT_2;
                            // Exact Mojang curved-rail diagonal cap: vx & vz clamped independently -> 0.4 * sqrt(2) = 0.5657 blk/GT!
                            let diag_max = max_cart_speed * std::f64::consts::SQRT_2;
                            let full_spd = (entities[i].vel[0].powi(2) + entities[i].vel[2].powi(2)).sqrt();
                            // Classic carts keep their full speed and only the step is capped.
                            let (spd, kept_spd) = if rules.minecart_speed_experiment {
                                let s = full_spd.min(diag_max) * cart_rail_drag;
                                (s, s)
                            } else {
                                let s = full_spd.min(CART_MAX_KEPT_SPEED);
                                ((s * cart_load_mult).min(diag_max), s * cart_rail_drag)
                            };
                            let t = (((entities[i].pos[0] - start[0]) * (end[0] - start[0])
                                + (entities[i].pos[2] - start[1]) * (end[1] - start[1]))
                                / 0.5)
                                .clamp(0.0, 1.0);
                            entities[i].pos[0] = start[0] + t * (end[0] - start[0]);
                            entities[i].pos[2] = start[1] + t * (end[1] - start[1]);
                            entities[i].pos[1] = rail_bp.y as f64 + 0.0625;
                            entities[i].vel[1] = 0.0;
                            let rem = (1.0 - t) * std::f64::consts::FRAC_1_SQRT_2;
                            if spd <= rem + 1e-9 {
                                entities[i].vel[0] = ux * spd;
                                entities[i].vel[2] = uz * spd;
                                move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                            } else {
                                // Reach curve exit midpoint along diagonal, then continue cleanly along exit_dir!
                                entities[i].pos[0] = end[0];
                                entities[i].pos[2] = end[1];
                                let (ex, _, ez) = exit_dir.delta();
                                let leftover = spd - rem;
                                let sub = ((leftover / 0.45).ceil() as usize).clamp(1, 32);
                                let step_v = leftover / (sub as f64);
                                for _ in 0..sub {
                                    entities[i].vel[0] = (ex as f64) * step_v;
                                    entities[i].vel[2] = (ez as f64) * step_v;
                                    move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                                    if (entities[i].vel[0].abs() + entities[i].vel[2].abs()) < 1e-6 {
                                        break;
                                    }
                                }
                                if (entities[i].vel[0].abs() + entities[i].vel[2].abs()) > 1e-6 {
                                    entities[i].vel[0] = (ex as f64) * spd;
                                    entities[i].vel[2] = (ez as f64) * spd;
                                }
                            }
                            if kept_spd != spd && spd > 1e-9 {
                                entities[i].vel[0] *= kept_spd / spd;
                                entities[i].vel[2] *= kept_spd / spd;
                            }
                        } else {
                            let (ax_idx, other_idx) = match raxis {
                                RailAxis::EastWest | RailAxis::AscendingEast | RailAxis::AscendingWest => (0, 2),
                                _ => (2, 0),
                            };
                            // Preserve 2D diagonal speed when transitioning from a curve onto a straight rail!
                            let horiz_spd = (entities[i].vel[0].powi(2) + entities[i].vel[2].powi(2)).sqrt();
                            if entities[i].vel[other_idx].abs() > 1e-6 && entities[i].vel[ax_idx].abs() > 1e-6 {
                                entities[i].vel[ax_idx] =
                                    entities[i].vel[ax_idx].signum() * horiz_spd.min(kept_max);
                            }
                            entities[i].vel[other_idx] = 0.0;
                            entities[i].vel[1] = 0.0;
                            let center_other = if other_idx == 2 {
                                rail_bp.z as f64 + 0.5
                            } else {
                                rail_bp.x as f64 + 0.5
                            };
                            entities[i].pos[other_idx] = center_other;

                            // Check powered-rail stationary bumper launch BEFORE slope gravity so stopped carts on ascending powered rails launch uphill cleanly!
                            let pre_vel = entities[i].vel[ax_idx];
                            if let Some(asc_d) = raxis.ascending_dir() {
                                let (adx, _, adz) = asc_d.delta();
                                let sign = if ax_idx == 0 { adx as f64 } else { adz as f64 };
                                let moving_downhill = entities[i].vel[ax_idx] * sign <= 0.0;
                                let slope_g = if rules.minecart_speed_experiment {
                                    if moving_downhill { 0.06 } else { 0.03 }
                                } else if cart_in_water {
                                    0.0078125 * 0.2
                                } else {
                                    0.0078125
                                };
                                entities[i].vel[ax_idx] = (entities[i].vel[ax_idx] - sign * slope_g).clamp(-kept_max, kept_max);
                            } else {
                                entities[i].pos[1] = rail_bp.y as f64 + 0.0625;
                            }

                            let classic = !rules.minecart_speed_experiment;
                            let classic_start_y = entities[i].pos[1];
                            let mut classic_speed = entities[i].vel[ax_idx];
                            match kind {
                                _ if classic => {
                                    if kind == RailKind::Powered && !powered {
                                        classic_speed = if classic_speed.abs() < 0.03 { 0.0 } else { classic_speed * 0.5 };
                                    }
                                    entities[i].vel[ax_idx] =
                                        (classic_speed * cart_load_mult).clamp(-max_cart_speed, max_cart_speed);
                                }
                                RailKind::Powered if powered => {
                                    let dir = if pre_vel.abs() > 1e-4 {
                                        pre_vel.signum()
                                    } else {
                                        let neg_dir = if ax_idx == 0 { Dir::West } else { Dir::North };
                                        let pos_dir = if ax_idx == 0 { Dir::East } else { Dir::South };
                                        let neg_solid = get_block(blocks, rail_bp.offset(neg_dir)).is_collidable();
                                        let pos_solid = get_block(blocks, rail_bp.offset(pos_dir)).is_collidable();
                                        if neg_solid && !pos_solid {
                                            1.0
                                        } else if pos_solid && !neg_solid {
                                            -1.0
                                        } else if raxis.ascending_dir().is_some() {
                                            entities[i].vel[ax_idx].signum()
                                        } else {
                                            0.0
                                        }
                                    };
                                    if dir != 0.0 {
                                        let accel = (max_cart_speed * 0.14).max(0.14);
                                        let base_v = if pre_vel.abs() <= 1e-4 && raxis.ascending_dir().is_some() && dir * entities[i].vel[ax_idx] < 0.0 {
                                            0.0
                                        } else {
                                            entities[i].vel[ax_idx]
                                        };
                                        entities[i].vel[ax_idx] = (base_v + dir * accel)
                                            .clamp(-max_cart_speed, max_cart_speed);
                                    }
                                }
                                RailKind::Powered if !powered => {
                                    // Exact Mojang AbstractMinecart unpowered Powered Rail brake (* 0.5, < 0.03 -> 0)
                                    entities[i].vel[ax_idx] *= 0.5;
                                    if entities[i].vel[ax_idx].abs() < 0.03 {
                                        entities[i].vel[ax_idx] = 0.0;
                                    }
                                }
                                _ => {
                                    entities[i].vel[ax_idx] *= cart_rail_drag;
                                }
                            }

                            let vel_before = entities[i].vel[ax_idx];
                            if let Some(asc_d) = raxis.ascending_dir() {
                                // Clear the solid support block under the upper rail when climbing or descending an ascending slope!
                                let (adx, _, adz) = asc_d.delta();
                                let sign = if ax_idx == 0 { adx as f64 } else { adz as f64 };
                                let up_rail = rail_bp.offset(asc_d).offset(Dir::Up);
                                let down_cell = rail_bp.offset(asc_d.opposite());
                                let climbing = vel_before * sign > 0.0;
                                let descending = vel_before * sign < 0.0;
                                let clear_slope = (climbing && !get_block(blocks, up_rail).is_collidable())
                                    || (descending && !get_block(blocks, down_cell).is_collidable());
                                if clear_slope {
                                    entities[i].pos[ax_idx] += vel_before;
                                    entities[i].on_ground = true;
                                } else {
                                    move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                                }

                                // Recompute slope elevation AFTER horizontal movement + handle seamless top/bottom transitions!
                                let new_bp = entities[i].block_pos();
                                if new_bp == rail_bp {
                                    let local_coord = if ax_idx == 0 {
                                        (entities[i].pos[0] - rail_bp.x as f64).clamp(0.0, 1.0)
                                    } else {
                                        (entities[i].pos[2] - rail_bp.z as f64).clamp(0.0, 1.0)
                                    };
                                    let progress = if sign > 0.0 { local_coord } else { 1.0 - local_coord };
                                    entities[i].pos[1] = rail_bp.y as f64 + progress + 0.0625;
                                } else if climbing && vel_before * sign > 0.05 {
                                    if matches!(get_block(blocks, up_rail), Block::Rail { .. }) {
                                        entities[i].pos[1] = up_rail.y as f64 + 0.0625;
                                    } else if !get_block(blocks, up_rail).is_collidable() {
                                        entities[i].pos[1] = rail_bp.y as f64 + 1.0625;
                                        entities[i].vel[1] = vel_before.abs().min(max_cart_speed);
                                        entities[i].on_ground = false;
                                    }
                                } else if descending {
                                    if matches!(get_block(blocks, down_cell), Block::Rail { .. }) {
                                        entities[i].pos[1] = down_cell.y as f64 + 0.0625;
                                    } else {
                                        entities[i].pos[1] = rail_bp.y as f64 + 0.0625;
                                    }
                                }
                            } else {
                                // Sub-step high-speed flat minecarts (> 0.45 blk/GT) and re-check curves/slopes/brakes per sub-step!
                                let sub = ((vel_before.abs() / 0.45).ceil() as usize).clamp(1, 32);
                                if sub > 1 {
                                    let step_v = vel_before / (sub as f64);
                                    let mut stopped_special = false;
                                    for _ in 0..sub {
                                        entities[i].vel[ax_idx] = step_v;
                                        move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                                        if entities[i].vel[ax_idx].abs() < 1e-6 {
                                            break;
                                        }
                                        let sbp = entities[i].block_pos();
                                        if sbp != rail_bp {
                                            match get_block(blocks, sbp) {
                                                Block::Rail { axis: sa, kind: sk, powered: sp }
                                                    if sa.is_curve()
                                                        || sa.ascending_dir().is_some()
                                                        || (*sk == RailKind::Powered && !*sp) =>
                                                {
                                                    next_axis = *sa;
                                                    if *sk == RailKind::Powered && !*sp {
                                                        entities[i].vel[ax_idx] = vel_before * 0.4;
                                                        stopped_special = true;
                                                    }
                                                    break;
                                                }
        _ => {}
                                            }
                                        }
                                    }
                                    if !stopped_special && entities[i].vel[ax_idx].abs() > 1e-6 {
                                        entities[i].vel[ax_idx] = vel_before;
                                    }
                                } else {
                                    move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                                }
                            }

                            if classic {
                                let mut v = classic_speed;
                                if vel_before.abs() > 1e-9 && entities[i].vel[ax_idx].abs() < 1e-9 {
                                    v = 0.0;
                                }
                                v *= cart_rail_drag;
                                if raxis.ascending_dir().is_some() && v != 0.0 {
                                    v = v.signum() * (v.abs() + (classic_start_y - entities[i].pos[1]) * 0.05);
                                }
                                if kind == RailKind::Powered && powered {
                                    if v.abs() > 0.01 {
                                        v += v.signum() * 0.06;
                                    } else if raxis.ascending_dir().is_none() {
                                        // A standing cart is pushed away from the solid block at either end.
                                        let (neg, pos) = if ax_idx == 0 { (Dir::West, Dir::East) } else { (Dir::North, Dir::South) };
                                        if get_block(blocks, rail_bp.offset(neg)).is_conductor() {
                                            v = 0.02;
                                        } else if get_block(blocks, rail_bp.offset(pos)).is_conductor() {
                                            v = -0.02;
                                        }
                                    }
                                }
                                entities[i].vel[ax_idx] = v;
                            } else if kind == RailKind::Powered
                                && powered
                                && vel_before.abs() > 0.04
                                && entities[i].vel[ax_idx].abs() < 1e-6
                            {
                                // Bounce off a solid bumper at the end of a powered rail.
                                entities[i].vel[ax_idx] = -vel_before.signum() * 0.32;
                            }
                        }
                    }
                    None => {
                        // A Minecart riding a moving B36 piston/rail stays supported during the 2-GT transit!
                        if matches!(get_block(blocks, cur_bp), Block::MovingPiston { .. })
                            || matches!(get_block(blocks, cur_bp.offset(Dir::Down)), Block::MovingPiston { .. })
                        {
                            entities[i].vel[1] = 0.0;
                            entities[i].on_ground = true;
                        } else {
                        let was_og = entities[i].on_ground;
                        if !rules.minecart_speed_experiment {
                            for a in [0, 2] {
                                entities[i].vel[a] = entities[i].vel[a].clamp(-max_cart_speed, max_cart_speed);
                            }
                        }
                        let vx_pre = entities[i].vel[0];
                        let vz_pre = entities[i].vel[2];
                        let pre_spd2 = vx_pre * vx_pre + vz_pre * vz_pre;
                        entities[i].vel[1] -= 0.04;
                        if !was_og && entities[i].vel[1] < 0.0 {
                            let meta = entity_meta.entry(cart_id).or_default();
                            meta.fall_distance += (-entities[i].vel[1]) as f32;
                        }
                        move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                        // Vanilla airborne momentum: 0.5 ground drag ONLY when on_ground!
                        // Airborne: 0.99 horiz / 0.98 vert in 1.21.2+ Minecart Experiment, 0.95 classic!
                        if entities[i].on_ground {
                            entities[i].vel[0] *= 0.5;
                            entities[i].vel[2] *= 0.5;
                        } else if rules.minecart_speed_experiment {
                            entities[i].vel[0] *= 0.99;
                            entities[i].vel[1] *= 0.98;
                            entities[i].vel[2] *= 0.99;
                        } else {
                            entities[i].vel[0] *= 0.95;
                            entities[i].vel[1] *= 0.95;
                            entities[i].vel[2] *= 0.95;
                        }
                        if variant == MinecartKind::Tnt {
                            let fdist = entity_meta.get(&cart_id).map(|m| m.fall_distance).unwrap_or(0.0);
                            let wall_crash = pre_spd2 > 0.01
                                && ((vx_pre.abs() > 0.1 && entities[i].vel[0].abs() < 1e-5)
                                    || (vz_pre.abs() > 0.1 && entities[i].vel[2].abs() < 1e-5));
                            let in_lava = matches!(
                                get_block(blocks, entities[i].block_pos()),
                                Block::Fluid { kind: FluidKind::Lava, .. }
                            );
                            let stacked_cart_hit = pre_spd2 > 0.01
                                && (0..orig_len).any(|j| {
                                    j != i
                                        && entities[j].alive
                                        && matches!(entities[j].kind, EntityKind::Minecart { .. })
                                        && (entities[j].pos[0] - entities[i].pos[0]).abs() < 0.9
                                        && (entities[j].pos[2] - entities[i].pos[2]).abs() < 0.9
                                        && (entities[j].pos[1] - entities[i].pos[1]).abs() < 0.7
                                });
                            if (entities[i].on_ground && !was_og && fdist >= 3.0)
                                || wall_crash
                                || in_lava
                                || stacked_cart_hit
                            {
                                tnt_instant_boom = true;
                                tnt_boom_spd2 = tnt_boom_spd2.max(pre_spd2);
                            } else if entities[i].on_ground {
                                if let Some(m) = entity_meta.get_mut(&cart_id) {
                                    m.fall_distance = 0.0;
                                }
                            }
                        }
                        }
                    }
                }
                // Java-only Furnace Minecart fuel burn & thrust impulse (0.20 blk/GT sustained train push!)
                if variant == MinecartKind::Furnace && rules.has_furnace_minecart {
                    if let Some(meta) = entity_meta.get_mut(&cart_id) {
                        if meta.furnace_fuel > 0 {
                            meta.furnace_fuel -= 1;
                            let (ax_x, ax_z) = match next_axis {
                                RailAxis::NorthSouth | RailAxis::AscendingNorth | RailAxis::AscendingSouth => (0.0, 1.0),
                                _ => (1.0, 0.0),
                            };
                            let sx = if entities[i].vel[0].abs() > 1e-4 { entities[i].vel[0].signum() } else { ax_x };
                            let sz = if entities[i].vel[2].abs() > 1e-4 { entities[i].vel[2].signum() } else { ax_z };
                            entities[i].vel[0] = (entities[i].vel[0] + sx * 0.04).clamp(-0.20, 0.20);
                            entities[i].vel[2] = (entities[i].vel[2] + sz * 0.04).clamp(-0.20, 0.20);
                        }
                    }
                }
                // Elastic Minecart-to-Minecart collision pushing (enables Furnace Minecart trains & PEZ dispensers!)
                if orig_len > 1 && entities[i].alive {
                    let (ix, iy, iz) = (entities[i].pos[0], entities[i].pos[1], entities[i].pos[2]);
                    let (ivx, ivz) = (entities[i].vel[0], entities[i].vel[2]);
                    for j in (i + 1)..orig_len {
                        if !entities[j].alive || !matches!(entities[j].kind, EntityKind::Minecart { .. }) {
                            continue;
                        }
                        let dx = entities[j].pos[0] - ix;
                        let dy = (entities[j].pos[1] - iy).abs();
                        let dz = entities[j].pos[2] - iz;
                        if dy < 0.7 && dx.abs() < 0.85 && dz.abs() < 0.85 {
                            let d2 = dx * dx + dz * dz;
                            let (nx, nz) = if d2 > 1e-6 {
                                let d = d2.sqrt();
                                (dx / d, dz / d)
                            } else {
                                (1.0, 0.0)
                            };
                            let rel_vn = (ivx - entities[j].vel[0]) * nx + (ivz - entities[j].vel[2]) * nz;
                            if rel_vn > 0.0 {
                                let push = rel_vn * 0.85;
                                entities[j].vel[0] += nx * push;
                                entities[j].vel[2] += nz * push;
                                if variant != MinecartKind::Furnace {
                                    entities[i].vel[0] -= nx * (rel_vn * 0.35);
                                    entities[i].vel[2] -= nz * (rel_vn * 0.35);
                                }
                            } else if variant == MinecartKind::Furnace {
                                let spd = (ivx * ivx + ivz * ivz).sqrt();
                                if spd > 0.01 {
                                    entities[j].vel[0] += nx * spd.min(0.20);
                                    entities[j].vel[2] += nz * spd.min(0.20);
                                }
                            }
                        }
                    }
                }
                if tnt_instant_boom {
                    entities[i].alive = false;
                    let cur_s2 = entities[i].vel[0] * entities[i].vel[0]
                        + entities[i].vel[1] * entities[i].vel[1]
                        + entities[i].vel[2] * entities[i].vel[2];
                    let pwr = tnt_minecart_power(cur_s2.max(tnt_boom_spd2), &mut phys_rng);
                    explode_events.push(([entities[i].pos[0], entities[i].pos[1] + 0.25, entities[i].pos[2]], pwr, ExplosionOpts { causes_fire: false, drop_decay: rules.tnt_explosion_drop_decay, is_wither_blue: false, ignore_water: false }));
                    continue;
                }

                if let EntityKind::Minecart {
                    axis: ref mut a,
                    fuse: ref mut f,
                    ..
                } = entities[i].kind
                {
                    *a = next_axis;
                    *f = fuse;
                }
                if inv_dirty {
                    changed.push(cur_bp);
                    let new_bp = entities[i].block_pos();
                    if new_bp != cur_bp {
                        changed.push(new_bp);
                    }
                }
            }
            EntityDispatch::Mob {
                mob_type,
                mut health,
                mut max_health,
                mut sheared,
                mut baby,
                mut ai_timer,
                mut fall_distance,
                mut hurt_cooldown,
                mut on_fire,
            } => {
                if hurt_cooldown > 0 {
                    hurt_cooldown -= 1;
                }
                let mob_id = entities[i].id;
                // `NoAI`: no goals, no brain and no `travel`, so it neither walks, falls nor gets pushed.
                let no_ai = (*meta_flags & EM_HAS_NO_AI) != 0 && entity_meta.get(&mob_id).is_some_and(|m| m.no_ai);
                let mut feet_bp = entities[i].block_pos();
                let h = mob_type.height();

                let fg_cur = if changed.is_empty() { fg_opt } else { None };
                let pre_feet_c = fg_cur.and_then(|g| g.get(feet_bp).copied());
                let pre_env_clean = pre_feet_c.map(|c| (c.0 & FC_ENV_CHECK_MASK) == 0).unwrap_or(false);

                // Shulker stays anchored (zero gravity/knockback!)
                let in_water_pre = if pre_env_clean {
                    false
                } else {
                    get_block(blocks, feet_bp).is_water()
                        || matches!(get_block(blocks, feet_bp), Block::BubbleColumn { .. })
                };
                let in_lava_pre = if pre_env_clean {
                    false
                } else {
                    matches!(get_block(blocks, feet_bp), Block::Fluid { kind: FluidKind::Lava, .. })
                        || matches!(get_block(blocks, feet_bp), Block::Custom { id, .. } if id == "lava")
                };
                let (lev_pre, dg_pre, swift_pre, witch_drink_pre, strider_shiv_pre) = if (*meta_flags & EM_HAS_STATUS) != 0 {
                    entity_meta
                        .get(&mob_id)
                        .map(|m| (
                            m.levitation_ticks > 0,
                            m.dolphins_grace_ticks > 0,
                            m.swiftness_ticks > 0,
                            m.witch_drink_ticks > 0,
                            m.strider_shivering,
                        ))
                        .unwrap_or((false, false, false, false, false))
                } else {
                    (false, false, false, false, false)
                };
                let prev_x = entities[i].pos[0];
                let prev_z = entities[i].pos[2];
                // `LivingEntity.travel`: move first, then `(vy - 0.08) * 0.98`.
                let mut late_gravity = false;
                if mob_type == MobKind::Shulker {
                    entities[i].vel = [0.0, 0.0, 0.0];
                    entities[i].on_ground = true;
                } else if no_ai {
                    entities[i].vel = [0.0; 3];
                    fall_distance = 0.0;
                } else {
                    if lev_pre {
                        // Wave 18 Gap #5: Levitation I = +0.05 blk/GT upward float, zero fall damage!
                        entities[i].vel[1] = 0.05;
                        fall_distance = 0.0;
                    } else if mob_type == MobKind::Strider && in_lava_pre {
                        // Wave 18 Gap #7: Submerged Strider floats back to Lava surface!
                        entities[i].vel[1] = (entities[i].vel[1] + 0.08).clamp(-0.08, 0.14);
                    } else if mob_type == MobKind::Chicken {
                        entities[i].vel[1] = (entities[i].vel[1] - 0.025).max(-0.12);
                    } else if mob_type == MobKind::Blaze {
                        entities[i].vel[1] -= 0.08;
                        if entities[i].vel[1] < 0.0 {
                            entities[i].vel[1] *= 0.6;
                        }
                    } else if mob_type == MobKind::Bat {
                        // `Simulator::tick_bat` has already set up this move.
                    } else if matches!(
                        mob_type,
                        MobKind::Allay | MobKind::Bee | MobKind::Wither | MobKind::Vex | MobKind::Ghast | MobKind::Phantom
                    ) {
                        entities[i].vel[1] *= 0.85;
                    } else if (matches!(mob_type, MobKind::Guardian | MobKind::ElderGuardian | MobKind::Turtle) || mob_type.is_aquatic()) && in_water_pre {
                        entities[i].vel[1] *= 0.85;
                    } else {
                        let slowed = |feet: &Block| {
                            feet.is_climbable()
                                || matches!(feet, Block::Custom { id, .. } if matches!(id.as_str(), "powder_snow" | "sweet_berry_bush" | "cobweb"))
                        };
                        // Striders keep the bobbing that holds them on lava.
                        late_gravity = mob_type != MobKind::Strider
                            && (pre_env_clean || !(in_water_pre || in_lava_pre || slowed(get_block(blocks, feet_bp))));
                        // A mob placed standing on something, up to a sixteenth above it, starts out resting on it.
                        let [x, y, z] = entities[i].pos;
                        let rests = entities[i].vel[1] == 0.0
                            && (entities[i].on_ground
                                || get_block(blocks, Pos::new(x.floor() as i32, (y - 0.06).floor() as i32, z.floor() as i32)).is_collidable());
                        if late_gravity && rests {
                            entities[i].vel[1] = -0.0784;
                        } else if !late_gravity || entities[i].on_ground {
                            entities[i].vel[1] -= 0.08;
                        }
                    }
                    // Guardian / ElderGuardian flops out of water on land!
                    if matches!(mob_type, MobKind::Guardian | MobKind::ElderGuardian) && !in_water_pre && entities[i].on_ground {
                        entities[i].vel[1] = 0.4;
                        let h_dir = ((gt.wrapping_add(mob_id as u64 * 13)) & 3) as usize;
                        const FLOP: [(f64, f64); 4] = [(0.15, 0.0), (-0.15, 0.0), (0.0, 0.15), (0.0, -0.15)];
                        entities[i].vel[0] += FLOP[h_dir].0;
                        entities[i].vel[2] += FLOP[h_dir].1;
                        entities[i].on_ground = false;
                    }
                    if fast_flags.has_fluids && !pre_env_clean {
                        let flow = fluid_flow_vector(blocks, feet_bp);
                        entities[i].vel[0] += flow[0] * 1.15;
                        entities[i].vel[2] += flow[2] * 1.15;
                        if matches!(get_block(blocks, feet_bp), Block::BubbleColumn { .. }) {
                            entities[i].vel[1] = (entities[i].vel[1] + flow[1]).clamp(-0.5, 0.45);
                        }
                    }
                    if dg_pre && in_water_pre {
                        entities[i].vel[0] *= 1.45;
                        entities[i].vel[2] *= 1.45;
                    }
                    if swift_pre {
                        entities[i].vel[0] *= 1.20;
                        entities[i].vel[2] *= 1.20;
                    }
                    if witch_drink_pre || (mob_type == MobKind::Strider && strider_shiv_pre) {
                        entities[i].vel[0] *= 0.65;
                        entities[i].vel[2] *= 0.65;
                    }
                }

                // Powder Snow, Cobweb & Sweet Berry Bush movement slowdown + fall reset (skipped in 1ns when pre_env_clean!)
                let (in_powder_snow_pre, in_cobweb_pre, in_berry_pre, pre_climbable) = if pre_env_clean {
                    (false, false, false, false)
                } else {
                    let pre_feet_blk = get_block(blocks, feet_bp);
                    let ips = matches!(pre_feet_blk, Block::Custom { id, .. } if id == "powder_snow");
                    let ib = matches!(pre_feet_blk, Block::Custom { id, .. } if id == "sweet_berry_bush");
                    // Wave 18 Gap #6: Spider & CaveSpider have 100% Cobweb immunity!
                    let ic = !matches!(mob_type, MobKind::Spider | MobKind::CaveSpider)
                        && matches!(pre_feet_blk, Block::Custom { id, .. } if id == "cobweb");
                    let cl = pre_feet_blk.is_climbable();
                    (ips, ic, ib, cl)
                };
                if in_powder_snow_pre {
                    entities[i].vel[0] *= 0.9;
                    entities[i].vel[1] *= 0.75;
                    entities[i].vel[2] *= 0.9;
                    fall_distance = 0.0;
                    if on_fire > 0 {
                        // Vanilla: burning mob extinguishes AND melts Powder Snow to Air!
                        on_fire = 0;
                        note_dirty_opt(&mut dirty_orig, blocks, feet_bp);
                        blocks.remove(&feet_bp);
                        changed.push(feet_bp);
                    }
                } else if in_cobweb_pre {
                    let has_weaving = (*meta_flags & EM_HAS_STATUS) != 0
                        && entity_meta.get(&mob_id).map(|m| m.weaving_ticks > 0).unwrap_or(false);
                    if has_weaving {
                        // Exact Java 1.21 Weaving effect: 0.5x horizontal / 0.25x vertical cobweb speed!
                        entities[i].vel[0] *= 0.5;
                        entities[i].vel[1] *= 0.25;
                        entities[i].vel[2] *= 0.5;
                    } else {
                        entities[i].vel[0] *= 0.25;
                        entities[i].vel[1] *= 0.05;
                        entities[i].vel[2] *= 0.25;
                    }
                    fall_distance = 0.0;
                } else if in_berry_pre && mob_type != MobKind::Fox {
                    entities[i].vel[0] *= 0.8;
                    entities[i].vel[1] *= 0.75;
                    entities[i].vel[2] *= 0.8;
                    fall_distance = 0.0;
                }

                let was_on_ground = entities[i].on_ground;
                let falling_free = !was_on_ground
                    && !in_water_pre
                    && !in_powder_snow_pre
                    && !in_cobweb_pre
                    && !in_berry_pre
                    && entities[i].vel[1] < 0.0;
                if in_water_pre || pre_climbable {
                    fall_distance = 0.0;
                    if in_water_pre {
                        on_fire = 0;
                    }
                    if let Some(m) = entity_meta.get_mut(&mob_id) {
                        m.wind_launch_y = None;
                    }
                }

                let (has_leather_boots, has_any_leather) = if (*meta_flags & EM_HAS_STATUS) != 0 {
                    entity_meta
                        .get(&mob_id)
                        .map(|m| {
                            let lb = m.boots.as_deref() == Some("leather_boots");
                            (lb, lb || m.leather_armor_pieces > 0)
                        })
                        .unwrap_or((false, false))
                } else {
                    (false, false)
                };
                let mut mob_resting_fast = false;
                let mut mob_below_c_fast: Option<(Pos, crate::mechanics::FastCell)> = None;
                let mut bed_bounce_fall = false;
                if mob_type == MobKind::Vex {
                    entities[i].pos[0] += entities[i].vel[0];
                    entities[i].pos[1] += entities[i].vel[1];
                    entities[i].pos[2] += entities[i].vel[2];
                } else if mob_type != MobKind::Shulker {
                    // Motion this small ends here, so that the short-circuit below, which depends on what is cached,
                    // gives the same result as a full move.
                    let hovers = matches!(
                        mob_type,
                        MobKind::Allay | MobKind::Bee | MobKind::Wither | MobKind::Ghast | MobKind::Phantom
                    );
                    if entities[i].vel[0].abs() < 1e-6 && entities[i].vel[2].abs() < 1e-6 {
                        entities[i].vel[0] = 0.0;
                        entities[i].vel[2] = 0.0;
                        if hovers && entities[i].vel[1].abs() < 1e-6 {
                            entities[i].vel[1] = 0.0;
                        }
                    }
                    // O(1) L1 resting-mob / hovering-flier collision short-circuit!
                    let hovering_fast = hovers
                        && pre_env_clean
                        && entities[i].vel[0].abs() < 1e-6
                        && entities[i].vel[1].abs() < 1e-6
                        && entities[i].vel[2].abs() < 1e-6
                        && pre_feet_c.map(|c| !c.is_collidable()).unwrap_or(false);
                    let resting_fast = hovering_fast
                        || (was_on_ground
                            && entities[i].vel[0].abs() < 1e-6
                            && entities[i].vel[2].abs() < 1e-6
                            && entities[i].vel[1] <= 0.0
                            && entities[i].vel[1] >= -0.10
                            && fg_cur
                                .and_then(|g| {
                                    let by = (entities[i].pos[1] - 0.05).floor() as i32;
                                    if (entities[i].pos[1] - (by as f64 + 1.0)).abs() < 1e-4 {
                                        let bpos = Pos::new(
                                            feet_bp.x,
                                            by,
                                            feet_bp.z,
                                        );
                                        g.get(bpos).copied().map(|c| {
                                            mob_below_c_fast = Some((bpos, c));
                                            c
                                        })
                                    } else {
                                        None
                                    }
                                })
                                .map(|c| (c.is_full_cube() || c.tag() == crate::mechanics::FC_HOPPER) && !c.is_slime())
                                .unwrap_or(false));
                    mob_resting_fast = resting_fast;
                    if resting_fast {
                        entities[i].vel[1] = 0.0;
                        if !hovering_fast {
                            entities[i].on_ground = true;
                        }
                    } else {
                        let can_walk_lava = mob_type == MobKind::Strider;
                        let pre_y = entities[i].pos[1];
                        let before_move = (mob_type.is_mount() && was_on_ground).then(|| entities[i].clone());
                        let (bounced_class, honey_slide, hit_wall) =
                            move_entity_with_collisions_ex(&mut entities[i], blocks, fg_cur, has_leather_boots, can_walk_lava);
                        if let (Some(start), true) = (before_move, hit_wall) {
                            step_up(&start, &mut entities[i], mob_type.step_height(), blocks, fg_cur);
                        }
                        // Vanilla `checkFallDamage`: only the distance really moved counts, and the move that lands does not.
                        if falling_free && !entities[i].on_ground && bounced_class == 0 {
                            fall_distance += (pre_y - entities[i].pos[1]).max(0.0) as f32;
                        }
                        if bounced_class == 1 || honey_slide {
                            // Slime block bounce & Honey wall-slide both reset fall_distance immediately!
                            fall_distance = 0.0;
                        } else if bounced_class == 2 {
                            // Vanilla Bed bounce still deals 50% fall damage on impact!
                            bed_bounce_fall = true;
                        }
                        // Wave 18 Gap #6: Spider & CaveSpider wall-climbing (0.2 blk/GT upward when pressing against wall; blocked by overhang lip!)
                        if hit_wall && matches!(mob_type, MobKind::Spider | MobKind::CaveSpider) {
                            entities[i].vel[1] = 0.2;
                            entities[i].on_ground = false;
                            fall_distance = 0.0;
                        }
                    }
                }

                // Recompute feet/mid/head block coordinates AFTER movement (P6: reuse FastCell probes when resting_fast!)
                let (below_bp, mid_bp, head_bp, post_env_bits) = if mob_resting_fast {
                    let ey = entities[i].pos[1];
                    let bbp = mob_below_c_fast
                        .map(|(p, _)| p)
                        .unwrap_or_else(|| Pos::new(feet_bp.x, (ey - 0.05).floor() as i32, feet_bp.z));
                    let mbp = Pos::new(feet_bp.x, (ey + h * 0.5).floor() as i32, feet_bp.z);
                    let hbp = Pos::new(feet_bp.x, (ey + (h - 0.15).max(0.2)).floor() as i32, feet_bp.z);
                    let bits = if let (Some(g), Some(fc)) = (fg_cur, pre_feet_c) {
                        let bc = mob_below_c_fast.map(|(_, c)| c).or_else(|| g.get(bbp).copied());
                        let mc = if mbp == feet_bp { Some(fc) } else { g.get(mbp).copied() };
                        let hc = if hbp == feet_bp {
                            Some(fc)
                        } else if hbp == mbp {
                            mc
                        } else {
                            g.get(hbp).copied()
                        };
                        match (mc, hc, bc) {
                            (Some(mc), Some(hc), Some(bc)) => Some((fc, mc, hc, bc)),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    (bbp, mbp, hbp, bits)
                } else {
                    feet_bp = entities[i].block_pos();
                    let bbp = Pos::new(
                        entities[i].pos[0].floor() as i32,
                        (entities[i].pos[1] - 0.05).floor() as i32,
                        entities[i].pos[2].floor() as i32,
                    );
                    let mbp = Pos::new(
                        entities[i].pos[0].floor() as i32,
                        (entities[i].pos[1] + h * 0.5).floor() as i32,
                        entities[i].pos[2].floor() as i32,
                    );
                    let hbp = Pos::new(
                        entities[i].pos[0].floor() as i32,
                        (entities[i].pos[1] + (h - 0.15).max(0.2)).floor() as i32,
                        entities[i].pos[2].floor() as i32,
                    );
                    let bits = if let Some(g) = fg_cur {
                        match (g.get(feet_bp), g.get(mbp), g.get(hbp), g.get(bbp)) {
                            (Some(&fc), Some(&mc), Some(&hc), Some(&bc)) => Some((fc, mc, hc, bc)),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    (bbp, mbp, hbp, bits)
                };
                let post_env_clean = post_env_bits
                    .map(|(fc, mc, hc, bc)| ((fc.0 | mc.0 | hc.0 | bc.0) & FC_ENV_CHECK_MASK) == 0)
                    .unwrap_or(false);

                // Wave 15–16 Perf P5: 3ns resting/hovering passive-mob fast-continue (`ai_timer > 0`, 100% bit-exact!).
                if mob_resting_fast
                    && pre_env_clean
                    && post_env_clean
                    && ai_timer > 0
                    && health > 0.0
                    && on_fire == 0
                    && hurt_cooldown == 0
                    && entities.len() < 24
                    && !fast_flags.has_cactus
                    && (*meta_flags & EM_HAS_STATUS) == 0
                    && external_damaged_mobs.is_empty()
                    && entities[i].pos[1] >= rules.min_world_y as f64
                    && (!baby || mob_type != MobKind::Turtle)
                    && (!rules.has_shelf_and_copper_golem || mob_type != MobKind::CopperGolem)
                    && (mob_type != MobKind::Creeper || env.player_pos.is_none())
                    && matches!(
                        mob_type,
                        MobKind::Bee
                            | MobKind::Frog
                            | MobKind::Sheep
                            | MobKind::Cow
                            | MobKind::Pig
                            | MobKind::Chicken
                            | MobKind::Cat
                            | MobKind::Villager
                            | MobKind::IronGolem
                            | MobKind::CopperGolem
                            | MobKind::Fox
                            | MobKind::Wolf
                            | MobKind::Turtle
                            | MobKind::Creaking
                            | MobKind::Creeper
                            | MobKind::Spider
                            | MobKind::Slime
                            | MobKind::MagmaCube
                            | MobKind::Breeze
                            | MobKind::Pillager
                            | MobKind::Evoker
                            | MobKind::Ravager
                            | MobKind::Endermite
                            | MobKind::Silverfish
                    )
                {
                    entities[i].vel[1] = 0.0;
                    if let EntityKind::Mob {
                        ai_timer: ref mut at,
                        hurt_cooldown: ref mut hc,
                        ..
                    } = entities[i].kind
                    {
                        *at = ai_timer - 1;
                        *hc = 0;
                    }
                    continue;
                }

                // Fall damage on landing (with Wind Charge altitude protection, Honey 0.2x, Bed 0.5x + bounce, & Dripstone 2*(d-1)!)
                if (entities[i].on_ground && !was_on_ground) || bed_bounce_fall {
                    let eff_fall = if (*meta_flags & EM_HAS_STATUS) != 0 {
                        if let Some(m) = entity_meta.get_mut(&mob_id) {
                            let ly = m.wind_launch_y.take();
                            if let Some(ly_v) = ly {
                                (ly_v - entities[i].pos[1]).max(0.0) as f32
                            } else {
                                fall_distance
                            }
                        } else {
                            fall_distance
                        }
                    } else {
                        fall_distance
                    };
                    let eff_fall = if mob_type == MobKind::Goat {
                        // Wave 19 Gap #6: Vanilla Goat reduces fall damage by 10 blocks!
                        (eff_fall - 10.0).max(0.0)
                    } else if mob_type.is_mount() {
                        // Horse family: safe fall distance 6 instead of 3.
                        (eff_fall - 3.0).max(0.0)
                    } else {
                        eff_fall
                    };
                    if !mob_type.immune_to_fall_damage() && eff_fall > 1.0 {
                        let landing_blk = get_block(blocks, below_bp);
                        let on_slime = matches!(landing_blk, Block::Slime)
                            || matches!(landing_blk, Block::Custom { id, .. } if id == "slime_block");
                        let on_hay_or_honey = matches!(
                            landing_blk,
                            Block::Solid { material: Material::HayBlock } | Block::Honey
                        ) || matches!(landing_blk, Block::Custom { id, .. } if matches!(id.as_str(), "hay_block" | "honey_block"));
                        let on_bed = bed_bounce_fall
                            || matches!(landing_blk, Block::Custom { id, .. } if id.ends_with("_bed"))
                            || matches!(get_block(blocks, feet_bp), Block::Custom { id, .. } if id.ends_with("_bed"));
                        let is_up_dripstone = |b: &Block| {
                            matches!(
                                b,
                                Block::Custom { id, props, .. }
                                    if id == "pointed_dripstone"
                                        && props.get("vertical_direction").map(String::as_str).unwrap_or("up") == "up"
                            )
                        };
                        let on_stalagmite = rules.has_big_dripleaf
                            && (is_up_dripstone(landing_blk) || is_up_dripstone(get_block(blocks, feet_bp)));
                        if on_slime {
                            // Zero fall damage on Slime Block!
                        } else if on_stalagmite && eff_fall > 1.0 {
                            let dmg = ((eff_fall - 1.0) * 2.0).ceil();
                            if dmg > 0.0 {
                                health -= dmg;
                            }
                        } else if eff_fall > 3.0 {
                            let scale = if mob_type.is_mount() { 0.5 } else { 1.0 };
                            let mut dmg = ((eff_fall - 3.0) * scale).ceil();
                            if on_hay_or_honey {
                                dmg = (dmg * 0.2).floor();
                            } else if on_bed {
                                dmg = (dmg * 0.5).floor();
                            }
                            if dmg > 0.0 {
                                health -= dmg;
                            }
                        }
                    }
                    fall_distance = 0.0;
                }

                // Friction (with Slowness horizontal damping!)
                let slow_mult = if (*meta_flags & EM_HAS_STATUS) != 0
                    && entity_meta.get(&mob_id).map(|m| m.slowness_ticks > 0).unwrap_or(false)
                {
                    0.85
                } else {
                    1.0
                };
                let drag = (if !entities[i].on_ground {
                    0.91
                } else if fast_flags.has_slippery_blocks {
                    let [x, y, z] = entities[i].pos;
                    let under = Pos::new(x.floor() as i32, (y - 0.05).floor() as i32, z.floor() as i32);
                    get_block(blocks, under).slipperiness() as f64 * 0.91
                } else {
                    0.6 * 0.91
                }) * slow_mult;
                entities[i].vel[0] *= drag;
                if late_gravity && !entities[i].on_ground {
                    entities[i].vel[1] -= 0.08;
                }
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= drag;

                // Wave 17 Gap #3: Authentic `LivingEntity.onChangedBlock` — Frost Walker freezes still Water sources
                // at `y = feet_bp.y - 1` into `frosted_ice[age="0"]` on initial placement (`age <= 1`) or block-cell change!
                let fw_changed_block = entities[i].age <= 1
                    || feet_bp.x != prev_x.floor() as i32
                    || feet_bp.z != prev_z.floor() as i32;
                if entities[i].on_ground && fw_changed_block && (*meta_flags & EM_HAS_STATUS) != 0 {
                    let fw_lvl = entity_meta.get(&mob_id).map(|m| m.frost_walker_level).unwrap_or(0);
                    if fw_lvl > 0 {
                        let rad = (2 + fw_lvl as i32).min(16);
                        let fy = feet_bp.y - 1;
                        for dz in -rad..=rad {
                            for dx in -rad..=rad {
                                if dx * dx + dz * dz > rad * rad {
                                    continue;
                                }
                                let wp = Pos::new(feet_bp.x + dx, fy, feet_bp.z + dz);
                                if !matches!(
                                    get_block(blocks, wp),
                                    Block::Fluid {
                                        kind: FluidKind::Water,
                                        level: 0
                                    }
                                ) || !get_block(blocks, wp.offset(Dir::Up)).is_air()
                                {
                                    continue;
                                }
                                let blocked_by_ent = (0..orig_len).any(|k| {
                                    if !entities[k].alive {
                                        return false;
                                    }
                                    let ep = entities[k].pos;
                                    let ehw = entities[k].half_width();
                                    let eh = entities[k].height();
                                    ep[0] + ehw > wp.x as f64
                                        && ep[0] - ehw < (wp.x + 1) as f64
                                        && ep[2] + ehw > wp.z as f64
                                        && ep[2] - ehw < (wp.z + 1) as f64
                                        && ep[1] + eh > wp.y as f64
                                        && ep[1] < (wp.y + 1) as f64
                                });
                                if !blocked_by_ent {
                                    note_dirty_opt(&mut dirty_orig, blocks, wp);
                                    let mut fp = BTreeMap::new();
                                    fp.insert("age".into(), "0".into());
                                    blocks.insert(wp, Block::custom("frosted_ice", fp));
                                    changed.push(wp);
                                    if let Some(ex) = extra.as_deref_mut() {
                                        ex.frosted_ice_places.push(wp);
                                    }
                                }
                            }
                        }
                    }
                }

                // Hazards: Lava Blade, Water, Campfire, Magma, Cactus, Berry, Wither Rose, Powder Snow, Cramming, Suffocation!
                let health_before_hazards = health;
                let mut mob_type = mob_type;
                let (in_water, head_in_water, feet_climbable, head_suffocating) = if post_env_clean {
                    (false, false, false, false)
                } else {
                    let iw = get_block(blocks, feet_bp).is_water() || get_block(blocks, mid_bp).is_water();
                    let hiw = get_block(blocks, head_bp).is_water();
                    let fc = get_block(blocks, feet_bp).is_climbable();
                    let hs = get_block(blocks, head_bp).is_suffocating();
                    (iw, hiw, fc, hs)
                };
                let mut enderman_hurt_tp = false;
                let has_fire_res = (*meta_flags & EM_HAS_STATUS) != 0
                    && entity_meta.get(&mob_id).map(|m| m.fire_resistance_ticks > 0).unwrap_or(false);
                let mut touching_lava = false;
                let mut touching_fire_any = false;
                if !post_env_clean {
                    touching_lava = [feet_bp, mid_bp, head_bp]
                        .iter()
                        .any(|&p| {
                            matches!(get_block(blocks, p), Block::Fluid { kind: FluidKind::Lava, .. })
                                || matches!(get_block(blocks, p), Block::Custom { id, .. } if id == "lava_cauldron" || id == "lava")
                        });
                    if touching_lava && !mob_type.immune_to_fire() && !has_fire_res {
                        on_fire = 300;
                        if hurt_cooldown == 0 {
                            health -= 4.0;
                            hurt_cooldown = 10;
                        }
                    }
                    // Vanilla Fire (1.0 HP / 10 GT) & Soul Fire (2.0 HP / 10 GT) mob damage + ignition!
                    let touching_soul_fire = matches!(get_block(blocks, feet_bp), Block::Custom { id, .. } if id == "soul_fire")
                        || matches!(get_block(blocks, mid_bp), Block::Custom { id, .. } if id == "soul_fire");
                    let touching_fire = !touching_soul_fire
                        && (matches!(get_block(blocks, feet_bp), Block::Custom { id, .. } if id == "fire")
                            || matches!(get_block(blocks, mid_bp), Block::Custom { id, .. } if id == "fire"));
                    touching_fire_any = touching_soul_fire || touching_fire;
                    if touching_fire_any && !mob_type.immune_to_fire() && !has_fire_res {
                        on_fire = on_fire.max(160);
                        if hurt_cooldown == 0 {
                            health -= if touching_soul_fire { 2.0 } else { 1.0 };
                            hurt_cooldown = 10;
                        }
                    }
                    // Vanilla Water / Powder Snow Cauldron extinguishes burning mobs AND lowers level (3->2->1->empty)!
                    if on_fire > 0 {
                        let caul_ext = match blocks.get(&feet_bp) {
                            Some(Block::Custom { id, props, .. })
                                if matches!(id.as_str(), "water_cauldron" | "powder_snow_cauldron") =>
                            {
                                let lvl = props.get("level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1);
                                Some((false, id.clone(), lvl))
                            }
                            Some(Block::Container {
                                kind: ContainerKind::Cauldron,
                                signal,
                                ..
                            }) if *signal > 0 => Some((true, String::new(), *signal)),
                            _ => None,
                        };
                        if let Some((is_container, cid, lvl)) = caul_ext {
                            on_fire = 0;
                            note_dirty_opt(&mut dirty_orig, blocks, feet_bp);
                            if is_container {
                                blocks.insert(
                                    feet_bp,
                                    Block::Container {
                                        kind: ContainerKind::Cauldron,
                                        signal: lvl.saturating_sub(1),
                                        items: 0,
                                    },
                                );
                            } else if lvl <= 1 {
                                blocks.insert(feet_bp, Block::custom("cauldron", BTreeMap::new()));
                            } else {
                                let mut np = BTreeMap::new();
                                np.insert("level".into(), (lvl - 1).to_string());
                                blocks.insert(feet_bp, Block::custom(cid, np));
                            }
                            changed.push(feet_bp);
                            inv_changed.push(feet_bp);
                            vibrations.push((feet_bp, VIB_BLOCK_CHANGE));
                        }
                    }
                    if matches!(mob_type, MobKind::Blaze | MobKind::SnowGolem | MobKind::Enderman | MobKind::Strider) && in_water && hurt_cooldown == 0 {
                        health -= 1.0;
                        hurt_cooldown = 10;
                        if mob_type == MobKind::Enderman {
                            enderman_hurt_tp = true;
                        }
                    }
                }
                // Wave 18 Gap #7: Strider shivering state when not standing on/in Lava!
                if mob_type == MobKind::Strider {
                    let on_lava = touching_lava
                        || matches!(get_block(blocks, below_bp), Block::Fluid { kind: FluidKind::Lava, .. })
                        || matches!(get_block(blocks, below_bp), Block::Custom { id, .. } if id == "lava");
                    let shiv = !on_lava;
                    let cur_shiv = entity_meta.get(&mob_id).map(|m| m.strider_shivering).unwrap_or(false);
                    if cur_shiv != shiv {
                        entity_meta.entry(mob_id).or_default().strider_shivering = shiv;
                        if shiv {
                            *meta_flags |= EM_HAS_STATUS;
                        }
                    }
                }
                // Enderman, Blaze, SnowGolem & Strider Overworld rain/thunder damage (Enderman also teleports!)
                if matches!(mob_type, MobKind::Enderman | MobKind::Blaze | MobKind::SnowGolem | MobKind::Strider)
                    && env.dimension == Dimension::Overworld
                    && matches!(env.weather, Weather::Rain | Weather::Thunder)
                    && hurt_cooldown == 0
                {
                    let my = *max_world_y_cache
                        .get_or_insert_with(|| blocks.keys().map(|p| p.y).max().unwrap_or(0));
                    if can_see_sky_fast(blocks, head_bp, my) {
                        health -= 1.0;
                        hurt_cooldown = 10;
                        if mob_type == MobKind::Enderman {
                            enderman_hurt_tp = true;
                        }
                    }
                }
                // Wave 20 Gap #7: SnowGolem melts in Nether OR hot biomes (`temp > 1.0`: Desert/Badlands/Savanna) unless Fire Resistance!
                if mob_type == MobKind::SnowGolem
                    && !has_fire_res
                    && (env.dimension == Dimension::Nether || env.biome.temperature() > 1.0)
                    && hurt_cooldown == 0
                {
                    health -= 1.0;
                    hurt_cooldown = 10;
                }
                // Wave 20 Gap #7: SnowGolem infinite `snow[layers="1"]` trail in Overworld biomes with `temp <= 0.8`!
                if mob_type == MobKind::SnowGolem
                    && health > 0.0
                    && env.dimension == Dimension::Overworld
                    && env.biome.temperature() <= 0.8
                {
                    let px = entities[i].pos[0];
                    let py = entities[i].pos[1];
                    let pz = entities[i].pos[2];
                    let mut placed = [Pos::new(i32::MIN, i32::MIN, i32::MIN); 4];
                    let mut np = 0usize;
                    for &(ox, oz) in &[(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                        let sp = Pos::new((px + ox).floor() as i32, py.floor() as i32, (pz + oz).floor() as i32);
                        if placed[..np].contains(&sp) {
                            continue;
                        }
                        placed[np] = sp;
                        np += 1;
                        if get_block(blocks, sp).is_air()
                            && get_block(blocks, sp.offset(Dir::Down)).has_sturdy_top_in(rules)
                        {
                            note_dirty_opt(&mut dirty_orig, blocks, sp);
                            let mut props = BTreeMap::new();
                            props.insert("layers".into(), "1".into());
                            blocks.insert(sp, Block::custom("snow", props));
                            changed.push(sp);
                        }
                    }
                }
                if enderman_hurt_tp && health > 0.0 {
                    try_enderman_random_teleport(
                        &mut entities[i],
                        blocks,
                        rules.min_world_y,
                        &mut phys_rng,
                        &mut vibrations,
                    );
                }
                // Wave 18 Gap #1: Authentic Witch 32-GT potion-drinking state machine (`water_breathing` > `fire_resistance` > `healing` > `swiftness`)!
                if mob_type == MobKind::Witch && health > 0.0 && !no_ai {
                    let (mut dticks, dpotion, wb_t, fr_t, sw_t) = entity_meta
                        .get(&mob_id)
                        .map(|m| (
                            m.witch_drink_ticks,
                            m.witch_drinking_potion.clone(),
                            m.water_breathing_ticks,
                            m.fire_resistance_ticks,
                            m.swiftness_ticks,
                        ))
                        .unwrap_or((0, None, 0, 0, 0));
                    if dticks > 0 {
                        dticks -= 1;
                        if dticks == 0 {
                            if let Some(ref pot) = dpotion {
                                let m = entity_meta.entry(mob_id).or_default();
                                match pot.as_str() {
                                    "water_breathing" => {
                                        m.water_breathing_ticks = 3600;
                                    }
                                    "fire_resistance" => {
                                        m.fire_resistance_ticks = 3600;
                                        on_fire = 0;
                                    }
                                    "healing" => {
                                        health = (health + 4.0).min(max_health);
                                    }
                                    "swiftness" => {
                                        m.swiftness_ticks = 3600;
                                    }
                                    _ => {}
                                }
                                m.witch_drink_ticks = 0;
                                m.witch_drinking_potion = None;
                                *meta_flags |= EM_HAS_STATUS;
                            }
                        } else if let Some(m) = entity_meta.get_mut(&mob_id) {
                            m.witch_drink_ticks = dticks;
                        }
                    } else {
                        let want_pot: Option<&'static str> = if head_in_water && wb_t == 0 {
                            Some("water_breathing")
                        } else if (on_fire > 0 || touching_lava || touching_fire_any) && fr_t == 0 {
                            Some("fire_resistance")
                        } else if health < max_health {
                            Some("healing")
                        } else if sw_t == 0 {
                            // Drink swiftness if a target is > 11 blocks away!
                            let far_target = (0..orig_len).any(|j| {
                                j != i
                                    && entities[j].alive
                                    && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::IronGolem | MobKind::Villager, .. })
                                    && {
                                        let d2 = (entities[j].pos[0] - entities[i].pos[0]).powi(2)
                                            + (entities[j].pos[2] - entities[i].pos[2]).powi(2);
                                        d2 > 121.0 && d2 <= 256.0
                                    }
                            });
                            if far_target { Some("swiftness") } else { None }
                        } else {
                            None
                        };
                        if let Some(p_name) = want_pot {
                            let m = entity_meta.entry(mob_id).or_default();
                            m.witch_drink_ticks = 32;
                            m.witch_drinking_potion = Some(p_name.into());
                            *meta_flags |= EM_HAS_STATUS;
                        }
                    }
                    if has_fire_res && on_fire > 0 {
                        on_fire = 0;
                    }
                }
                // Wave 18 Gap #2 & #7: General Mob Air Supply, Drowning (300 GT -> 2 HP/20 GT), Water Breathing,
                // Turtle Helmet (200-GT refresh out of water), Bubble Column instant air refill, Dolphin dual air/dry, Squid land suffocation!
                if health > 0.0 {
                    // Turtle Helmet grants 200 GT Water Breathing while out of water!
                    if (*meta_flags & EM_HAS_STATUS) != 0 && !head_in_water {
                        if let Some(m) = entity_meta.get_mut(&mob_id) {
                            if m.helmet.as_deref() == Some("turtle_helmet") {
                                m.water_breathing_ticks = m.water_breathing_ticks.max(200);
                            }
                        }
                    }
                    let in_bubble_col = !post_env_clean
                        && (matches!(get_block(blocks, head_bp), Block::BubbleColumn { .. })
                            || matches!(get_block(blocks, feet_bp), Block::BubbleColumn { .. }));
                    if mob_type == MobKind::Dolphin {
                        if in_bubble_col {
                            if let Some(m) = entity_meta.get_mut(&mob_id) {
                                m.air_lost = 0;
                                m.drown_dmg_timer = 0;
                            }
                        } else if head_in_water {
                            let m = entity_meta.entry(mob_id).or_default();
                            m.dolphin_dry_ticks = 0;
                            if m.water_breathing_ticks == 0 {
                                m.air_lost = (m.air_lost + 1).min(4800);
                                *meta_flags |= EM_HAS_STATUS;
                                if m.air_lost >= 4800 {
                                    m.drown_dmg_timer += 1;
                                    if m.drown_dmg_timer >= 20 {
                                        m.drown_dmg_timer = 0;
                                        health -= 2.0;
                                        hurt_cooldown = 10;
                                    }
                                }
                            }
                        } else {
                            let m = entity_meta.entry(mob_id).or_default();
                            m.air_lost = m.air_lost.saturating_sub(4);
                            m.drown_dmg_timer = 0;
                            let in_rain = env.dimension == Dimension::Overworld
                                && matches!(env.weather, Weather::Rain | Weather::Thunder);
                            if in_water || in_rain {
                                m.dolphin_dry_ticks = 0;
                            } else {
                                m.dolphin_dry_ticks = m.dolphin_dry_ticks.saturating_add(1);
                                *meta_flags |= EM_HAS_STATUS;
                                if m.dolphin_dry_ticks >= 2400 && m.dolphin_dry_ticks % 20 == 0 {
                                    health -= 2.0;
                                    hurt_cooldown = 10;
                                }
                            }
                        }
                    } else if matches!(
                        mob_type,
                        MobKind::Squid | MobKind::GlowSquid | MobKind::Pufferfish | MobKind::Tadpole
                    ) {
                        if in_water || head_in_water {
                            if (*meta_flags & EM_HAS_STATUS) != 0 {
                                if let Some(m) = entity_meta.get_mut(&mob_id) {
                                    m.air_lost = 0;
                                    m.drown_dmg_timer = 0;
                                }
                            }
                        } else {
                            let m = entity_meta.entry(mob_id).or_default();
                            m.air_lost = (m.air_lost + 1).min(300);
                            *meta_flags |= EM_HAS_STATUS;
                            if m.air_lost >= 300 {
                                m.drown_dmg_timer += 1;
                                if m.drown_dmg_timer >= 20 {
                                    m.drown_dmg_timer = 0;
                                    health -= 2.0;
                                    hurt_cooldown = 10;
                                }
                            }
                        }
                    } else if mob_type.breathes_air() {
                        if in_bubble_col {
                            if (*meta_flags & EM_HAS_STATUS) != 0 {
                                if let Some(m) = entity_meta.get_mut(&mob_id) {
                                    m.air_lost = 0;
                                    m.drown_dmg_timer = 0;
                                }
                            }
                        } else if head_in_water {
                            let has_wb = (*meta_flags & EM_HAS_STATUS) != 0
                                && entity_meta.get(&mob_id).map(|m| m.water_breathing_ticks > 0).unwrap_or(false);
                            if !has_wb {
                                let m = entity_meta.entry(mob_id).or_default();
                                m.air_lost = (m.air_lost + 1).min(300);
                                *meta_flags |= EM_HAS_STATUS;
                                if m.air_lost >= 300 {
                                    m.drown_dmg_timer += 1;
                                    if m.drown_dmg_timer >= 20 {
                                        m.drown_dmg_timer = 0;
                                        health -= 2.0;
                                        hurt_cooldown = 10;
                                    }
                                }
                            }
                        } else if (*meta_flags & EM_HAS_STATUS) != 0 {
                            if let Some(m) = entity_meta.get_mut(&mob_id) {
                                if m.air_lost > 0 {
                                    m.air_lost = m.air_lost.saturating_sub(4);
                                    m.drown_dmg_timer = 0;
                                }
                            }
                        }
                    }
                }
                if mob_type.is_undead_sun_burn()
                    && !in_water
                    && !in_powder_snow_pre
                    && env.dimension.has_sky_light()
                    && env.weather == Weather::Clear
                    && sky_darken_for_time(env) < 4
                {
                    let my = *max_world_y_cache
                        .get_or_insert_with(|| blocks.keys().map(|p| p.y).max().unwrap_or(0));
                    if can_see_sky_fast(blocks, head_bp, my) {
                        let has_helmet = entity_meta
                            .get(&mob_id)
                            .and_then(|m| m.helmet.as_ref())
                            .is_some();
                        if has_helmet {
                            if gt % 20 == 0 {
                                if let Some(m) = entity_meta.get_mut(&mob_id) {
                                    if m.helmet_durability < u16::MAX && m.helmet_durability > 0 {
                                        m.helmet_durability = m.helmet_durability.saturating_sub(1);
                                        if m.helmet_durability == 0 {
                                            m.helmet = None;
                                        }
                                    }
                                }
                            }
                        } else {
                            on_fire = on_fire.max(160);
                        }
                    }
                }

                if !post_env_clean {
                    let feet_blk = get_block(blocks, feet_bp);
                    let below_blk = get_block(blocks, below_bp);
                    let moved_horiz = (entities[i].pos[0] - prev_x).abs() >= 0.003
                        || (entities[i].pos[2] - prev_z).abs() >= 0.003;
                    if matches!(feet_blk, Block::Custom { id, .. } if id == "sweet_berry_bush")
                        && mob_type != MobKind::Fox
                        && moved_horiz
                        && hurt_cooldown == 0
                    {
                        health -= 1.0;
                        hurt_cooldown = 10;
                    }
                    if matches!(feet_blk, Block::Custom { id, .. } if id == "wither_rose")
                        && mob_type != MobKind::WitherSkeleton
                    {
                        *meta_flags |= EM_HAS_STATUS;
                        let meta = entity_meta.entry(mob_id).or_default();
                        if meta.wither_ticks == 0 {
                            meta.wither_ticks = 40;
                        } else {
                            meta.wither_ticks = meta.wither_ticks.max(40);
                        }
                    }
                    let in_powder_snow = matches!(feet_blk, Block::Custom { id, .. } if id == "powder_snow")
                        || matches!(get_block(blocks, mid_bp), Block::Custom { id, .. } if id == "powder_snow");
                    if in_powder_snow && !has_any_leather {
                        *meta_flags |= EM_HAS_STATUS;
                        let meta = entity_meta.entry(mob_id).or_default();
                        meta.freeze_ticks = (meta.freeze_ticks + 1).min(140);
                        if meta.freeze_ticks >= 140 {
                            if mob_type == MobKind::Skeleton {
                                meta.stray_convert_ticks += 1;
                                if meta.stray_convert_ticks >= 304 {
                                    mob_type = MobKind::Stray;
                                    meta.stray_convert_ticks = 0;
                                }
                            } else if mob_type != MobKind::Stray && mob_type != MobKind::SnowGolem && gt % 40 == 0 {
                                health -= if matches!(mob_type, MobKind::Blaze | MobKind::MagmaCube) {
                                    5.0
                                } else {
                                    1.0
                                };
                            }
                        }
                    } else if (*meta_flags & EM_HAS_STATUS) != 0 {
                        if let Some(meta) = entity_meta.get_mut(&mob_id) {
                            if meta.freeze_ticks > 0 {
                                meta.freeze_ticks = meta.freeze_ticks.saturating_sub(2);
                            }
                            meta.stray_convert_ticks = 0;
                        }
                    }
                    if hurt_cooldown == 0 && !has_fire_res {
                        if matches!(feet_blk, Block::Custom { id, props, .. } if id == "soul_campfire" && props.get("lit").map(String::as_str) != Some("false"))
                            || matches!(below_blk, Block::Custom { id, props, .. } if id == "soul_campfire" && props.get("lit").map(String::as_str) != Some("false"))
                        {
                            if !mob_type.immune_to_fire() {
                                health -= 2.0;
                                hurt_cooldown = 10;
                            }
                        } else if matches!(feet_blk, Block::Custom { id, props, .. } if id == "campfire" && props.get("lit").map(String::as_str) != Some("false"))
                            || matches!(below_blk, Block::Custom { id, props, .. } if id == "campfire" && props.get("lit").map(String::as_str) != Some("false"))
                            || matches!(below_blk, Block::Solid { material: Material::MagmaBlock })
                            || matches!(below_blk, Block::Custom { id, .. } if id == "magma_block")
                        {
                            // Wave 18 Gap #4: Fire-immune mobs (ZombifiedPiglin, Blaze, Strider, MagmaCube, etc.) take 0 Magma/Campfire damage!
                            if !mob_type.immune_to_fire() {
                                health -= 1.0;
                                hurt_cooldown = 10;
                            }
                        } else if fast_flags.has_cactus {
                            let near_cactus = matches!(feet_blk, Block::Custom { id, .. } if id == "cactus")
                                || Dir::HORIZONTAL.iter().any(|&d| {
                                    matches!(get_block(blocks, feet_bp.offset(d)), Block::Custom { id, .. } if id == "cactus")
                                        && {
                                            let c = feet_bp.offset(d).center();
                                            (entities[i].pos[0] - c[0]).abs() < (mob_type.half_width() + 0.52)
                                                && (entities[i].pos[2] - c[2]).abs() < (mob_type.half_width() + 0.52)
                                        }
                                });
                            if near_cactus {
                                health -= 1.0;
                                hurt_cooldown = 10;
                            }
                        }
                    }
                } else {
                    if (*meta_flags & EM_HAS_STATUS) != 0 {
                        if let Some(meta) = entity_meta.get_mut(&mob_id) {
                            if meta.freeze_ticks > 0 {
                                meta.freeze_ticks = meta.freeze_ticks.saturating_sub(2);
                            }
                            meta.stray_convert_ticks = 0;
                        }
                    }
                    if hurt_cooldown == 0 && fast_flags.has_cactus {
                        let near_cactus = Dir::HORIZONTAL.iter().any(|&d| {
                            matches!(get_block(blocks, feet_bp.offset(d)), Block::Custom { id, .. } if id == "cactus")
                                && {
                                    let c = feet_bp.offset(d).center();
                                    (entities[i].pos[0] - c[0]).abs() < (mob_type.half_width() + 0.52)
                                        && (entities[i].pos[2] - c[2]).abs() < (mob_type.half_width() + 0.52)
                                }
                        });
                        if near_cactus {
                            health -= 1.0;
                            hurt_cooldown = 10;
                        }
                    }
                }
                if (*meta_flags & EM_HAS_STATUS) != 0 {
                    if let Some(meta) = entity_meta.get_mut(&mob_id) {
                        if meta.wither_ticks > 0 {
                            meta.wither_ticks -= 1;
                            if meta.wither_ticks % 40 == 0 {
                                health -= 1.0;
                            }
                        }
                    }
                }

                // Burning damage every 20 GT (zero damage under Fire Resistance!)
                if on_fire > 0 {
                    on_fire -= 1;
                    if on_fire % 20 == 0 && hurt_cooldown == 0 && !has_fire_res && !mob_type.immune_to_fire() {
                        health -= 1.0;
                        hurt_cooldown = 10;
                    }
                }

                // Vanilla Entity Cramming (> 24 Mobs/Minecarts/Boats in same block -> 6.0 dmg/10 GT)!
                if !feet_climbable
                    && hurt_cooldown == 0
                    && mob_cell_counts
                        .as_ref()
                        .and_then(|m| m.get(&feet_bp).copied())
                        .unwrap_or(0)
                        > 24
                {
                    health -= 6.0;
                    hurt_cooldown = 10;
                }
                // Vanilla Opaque-Block Head Suffocation
                if hurt_cooldown == 0 && head_suffocating {
                    health -= 1.0;
                    hurt_cooldown = 10;
                }

                // Allay passive regen (2 HP / 40 GT), 600-GT Note Block memory, 60-GT throw cooldown,
                // jukebox dancing (<=10 blks, the radius of the `jukebox_play` event) + 6000-GT duplication cooldown,
                // & authentic Java 1.19+ held-item non-stackable item sorter flight/pickup/toss AI!
                if mob_type == MobKind::Allay && !no_ai {
                    if gt % 40 == 0 && health < max_health {
                        health = (health + 2.0).min(max_health);
                    }
                    let allay_pos = entities[i].pos;
                    let near_playing_jukebox = blocks.iter().any(|(bp, b)| {
                        if let Block::Custom { id, props, .. } = b {
                            if id == "jukebox" && crate::mechanics::jukebox_is_playing(props) {
                                let dx = (bp.x as f64 + 0.5) - allay_pos[0];
                                let dy = (bp.y as f64 + 0.5) - allay_pos[1];
                                let dz = (bp.z as f64 + 0.5) - allay_pos[2];
                                return dx * dx + dy * dy + dz * dz <= 100.0;
                            }
                        }
                        false
                    });
                    if near_playing_jukebox {
                        let m = entity_meta.entry(mob_id).or_default();
                        m.allay_dancing = true;
                        *meta_flags |= EM_HAS_STATUS;
                    } else if let Some(m) = entity_meta.get_mut(&mob_id) {
                        m.allay_dancing = false;
                    }
                    let (held_wanted, carrying, note_pos, throw_cd) = {
                        if let Some(m) = entity_meta.get_mut(&mob_id) {
                            if m.allay_duplication_cooldown > 0 {
                                m.allay_duplication_cooldown -= 1;
                            }
                            if m.allay_note_timer > 0 {
                                m.allay_note_timer -= 1;
                                if m.allay_note_timer == 0 {
                                    m.allay_note_pos = None;
                                }
                            }
                            if m.allay_throw_cooldown > 0 {
                                m.allay_throw_cooldown -= 1;
                            }
                            (
                                m.allay_held_item.clone(),
                                m.allay_carrying.clone(),
                                m.allay_note_pos,
                                m.allay_throw_cooldown,
                            )
                        } else {
                            (None, None, None, 0)
                        }
                    };
                    if let Some(ref wanted_raw) = held_wanted {
                        let wanted = wanted_raw.strip_prefix("minecraft:").unwrap_or(wanted_raw).to_ascii_lowercase();
                        if let Some((carry_name, carry_count)) = carrying {
                            if let Some(np) = note_pos {
                                let dest = [np.x as f64 + 0.5, np.y as f64 + 1.35, np.z as f64 + 0.5];
                                let dx = dest[0] - entities[i].pos[0];
                                let dy = dest[1] - entities[i].pos[1];
                                let dz = dest[2] - entities[i].pos[2];
                                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                                if dist <= 2.2 {
                                    let tid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: tid,
                                        pos: [np.x as f64 + 0.5, np.y as f64 + 1.15, np.z as f64 + 0.5],
                                        vel: [0.0, -0.02, 0.0],
                                        kind: EntityKind::Item {
                                            name: carry_name,
                                            count: carry_count,
                                        },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    entities[i].vel = [0.0, 0.0, 0.0];
                                    if let Some(m) = entity_meta.get_mut(&mob_id) {
                                        m.allay_carrying = None;
                                        m.allay_throw_cooldown = 60;
                                    }
                                } else {
                                    let spd = 0.30_f64.min(dist);
                                    entities[i].vel = [dx / dist * spd, dy / dist * spd, dz / dist * spd];
                                }
                            }
                        } else if throw_cd == 0 {
                            let anchor = note_pos.map(|np| np.center()).unwrap_or(entities[i].pos);
                            let max_r2 = if note_pos.is_some() { 1024.0_f64 } else { 256.0_f64 };
                            let mut best_idx: Option<usize> = None;
                            let mut best_d2 = f64::MAX;
                            for j in 0..orig_len {
                                if j == i || !entities[j].alive {
                                    continue;
                                }
                                if let EntityKind::Item { ref name, .. } = entities[j].kind {
                                    let clean = name.strip_prefix("minecraft:").unwrap_or(name).to_ascii_lowercase();
                                    if clean != wanted {
                                        continue;
                                    }
                                    let ax = entities[j].pos[0] - anchor[0];
                                    let ay = entities[j].pos[1] - anchor[1];
                                    let az = entities[j].pos[2] - anchor[2];
                                    if ax * ax + ay * ay + az * az > max_r2 {
                                        continue;
                                    }
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dy = entities[j].pos[1] - entities[i].pos[1];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let d2 = dx * dx + dy * dy + dz * dz;
                                    if d2 < best_d2 {
                                        best_d2 = d2;
                                        best_idx = Some(j);
                                    }
                                }
                            }
                            if let Some(j) = best_idx {
                                let dist = best_d2.sqrt();
                                if dist <= 1.2 {
                                    if let EntityKind::Item { ref name, count } = entities[j].kind {
                                        let picked_name = name.clone();
                                        entities[j].alive = false;
                                        entity_meta.entry(mob_id).or_default().allay_carrying = Some((picked_name, count));
                                    }
                                } else {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dy = entities[j].pos[1] - entities[i].pos[1];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let spd = 0.30_f64.min(dist);
                                    entities[i].vel = [dx / dist * spd, dy / dist * spd, dz / dist * spd];
                                }
                            } else if let Some(np) = note_pos {
                                // Hover calmly near bound Note Block when idle!
                                let home = [np.x as f64 + 0.5, np.y as f64 + 1.5, np.z as f64 + 0.5];
                                let dx = home[0] - entities[i].pos[0];
                                let dy = home[1] - entities[i].pos[1];
                                let dz = home[2] - entities[i].pos[2];
                                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                                if dist > 1.5 {
                                    let spd = 0.22_f64.min(dist);
                                    entities[i].vel = [dx / dist * spd, dy / dist * spd, dz / dist * spd];
                                } else {
                                    entities[i].vel = [0.0, 0.0, 0.0];
                                }
                            }
                        }
                    }
                }
                // Wave 20 Gap #2: Parrot jukebox dancing (<=3 blks) & 20-block hostile/neutral mob mimicry!
                if mob_type == MobKind::Parrot && health > 0.0 {
                    let ppos = entities[i].pos;
                    let near_jukebox = blocks.iter().any(|(bp, b)| {
                        if let Block::Custom { id, props, .. } = b {
                            if id == "jukebox" && crate::mechanics::jukebox_is_playing(props) {
                                let dx = (bp.x as f64 + 0.5) - ppos[0];
                                let dy = (bp.y as f64 + 0.5) - ppos[1];
                                let dz = (bp.z as f64 + 0.5) - ppos[2];
                                return dx * dx + dy * dy + dz * dz <= 3.46 * 3.46;
                            }
                        }
                        false
                    });
                    let mut mimic: Option<MobKind> = None;
                    let mut best_d2 = f64::MAX;
                    for j in 0..orig_len {
                        if j == i || !entities[j].alive {
                            continue;
                        }
                        if let EntityKind::Mob { mob_type: mk, .. } = entities[j].kind {
                            if mk.is_hostile_for_conduit()
                                || matches!(mk, MobKind::Enderman | MobKind::Piglin | MobKind::ZombifiedPiglin | MobKind::Hoglin | MobKind::Zoglin)
                            {
                                let dx = (entities[j].pos[0] - ppos[0]).abs();
                                let dy = (entities[j].pos[1] - ppos[1]).abs();
                                let dz = (entities[j].pos[2] - ppos[2]).abs();
                                if dx <= 20.0 && dy <= 20.0 && dz <= 20.0 {
                                    let d2 = dx * dx + dy * dy + dz * dz;
                                    if d2 < best_d2 {
                                        best_d2 = d2;
                                        mimic = Some(mk);
                                    }
                                }
                            }
                        }
                    }
                    if near_jukebox || mimic.is_some() {
                        let m = entity_meta.entry(mob_id).or_default();
                        m.parrot_dancing = near_jukebox;
                        m.parrot_mimic_kind = mimic;
                        *meta_flags |= EM_HAS_STATUS;
                    } else if let Some(m) = entity_meta.get_mut(&mob_id) {
                        m.parrot_dancing = false;
                        m.parrot_mimic_kind = None;
                    }
                }
                // Wave 20 Gap #3: Husk 2-stage 1800-GT drowning (`Husk->Zombie` 900 GT, then `Zombie->Drowned` 900 GT)
                // & difficulty-scaled Hunger melee (`140`/`280`/`420` GT)!
                if mob_type == MobKind::Husk && health > 0.0 {
                    if gt % 20 == 0 && !no_ai {
                        let hpos = entities[i].pos;
                        let hunger_dur: u16 = if env.is_hard() { 420 } else if env.is_easy() { 140 } else { 280 };
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive { continue; }
                            let tpos = entities[j].pos;
                            let tid = entities[j].id;
                            if let EntityKind::Mob { mob_type: tmk, health: ref mut thp, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                if matches!(*tmk, MobKind::Villager | MobKind::IronGolem | MobKind::SnowGolem) && *thc == 0 {
                                    let d2 = (tpos[0] - hpos[0]).powi(2)
                                        + (tpos[1] - hpos[1]).powi(2)
                                        + (tpos[2] - hpos[2]).powi(2);
                                    if d2 <= 2.56 {
                                        let dmg = if env.is_hard() { 4.5 } else if env.is_easy() { 2.5 } else { 3.0 };
                                        *thp -= dmg;
                                        *thc = 10;
                                        let tm = entity_meta.entry(tid).or_default();
                                        tm.hunger_ticks = tm.hunger_ticks.max(hunger_dur);
                                        *meta_flags |= EM_HAS_STATUS;
                                        external_damaged_mobs.push(tid);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    if rules.has_bubble_columns {
                        let converting = entity_meta.get(&mob_id).map(|m| m.drown_converting).unwrap_or(false);
                        if converting {
                            let meta = entity_meta.entry(mob_id).or_default();
                            meta.drown_ticks += 1;
                            if meta.drown_ticks >= 301 {
                                mob_type = MobKind::Zombie;
                                meta.drown_converting = false;
                                meta.drown_ticks = 0;
                            }
                        } else if head_in_water {
                            let meta = entity_meta.entry(mob_id).or_default();
                            meta.drown_ticks += 1;
                            if meta.drown_ticks >= 602 {
                                meta.drown_converting = true;
                                meta.drown_ticks = 0;
                            }
                        } else if let Some(m) = entity_meta.get_mut(&mob_id) {
                            m.drown_ticks = 0;
                        }
                    }
                }
                // Wave 20 Gap #4: Axolotl Play Dead (200-GT Regen I), 6000-GT dry-out, & aquatic hunting + Mining Fatigue clear!
                if mob_type == MobKind::Axolotl && health > 0.0 && !no_ai {
                    let was_damaged = health < health_before_hazards || external_damaged_mobs.contains(&mob_id);
                    if in_water && was_damaged && (health <= 7.0 || (splitmix64(&mut phys_rng) % 3) == 0) {
                        let m = entity_meta.entry(mob_id).or_default();
                        m.play_dead_ticks = 200;
                        m.regeneration_ticks = m.regeneration_ticks.max(200);
                        *meta_flags |= EM_HAS_STATUS;
                    }
                    let in_rain = env.dimension == Dimension::Overworld
                        && matches!(env.weather, Weather::Rain | Weather::Thunder)
                        && can_see_sky(blocks, head_bp);
                    if !in_water && !in_rain {
                        let m = entity_meta.entry(mob_id).or_default();
                        m.axolotl_dry_ticks = m.axolotl_dry_ticks.saturating_add(1);
                        *meta_flags |= EM_HAS_STATUS;
                        if m.axolotl_dry_ticks >= 6000 && gt % 20 == 0 && hurt_cooldown == 0 {
                            health -= 2.0;
                            hurt_cooldown = 10;
                        }
                    } else if let Some(m) = entity_meta.get_mut(&mob_id) {
                        m.axolotl_dry_ticks = 0;
                    }
                    let playing_dead = entity_meta.get(&mob_id).map(|m| m.play_dead_ticks > 0).unwrap_or(false);
                    if !playing_dead {
                        let apos = entities[i].pos;
                        let mut best_j: Option<usize> = None;
                        let mut best_d2 = 256.0_f64;
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive { continue; }
                            if let EntityKind::Mob { mob_type: tmk, health: thp, .. } = entities[j].kind {
                                if thp > 0.0 && matches!(tmk, MobKind::Guardian | MobKind::ElderGuardian | MobKind::Drowned | MobKind::Squid | MobKind::GlowSquid | MobKind::Pufferfish | MobKind::Tadpole) {
                                    let d2 = (entities[j].pos[0] - apos[0]).powi(2)
                                        + (entities[j].pos[1] - apos[1]).powi(2)
                                        + (entities[j].pos[2] - apos[2]).powi(2);
                                    if d2 < best_d2 {
                                        best_d2 = d2;
                                        best_j = Some(j);
                                    }
                                }
                            }
                        }
                        if let Some(j) = best_j {
                            let dist = best_d2.sqrt();
                            if dist <= 1.8 {
                                if gt % 20 == 0 {
                                    let tid = entities[j].id;
                                    if let EntityKind::Mob { health: ref mut thp, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                        if *thc == 0 {
                                            *thp -= 2.0;
                                            *thc = 10;
                                            external_damaged_mobs.push(tid);
                                            if *thp <= 0.0 {
                                                if let Some(ex) = extra.as_deref_mut() {
                                                    ex.axolotl_assist_regen = ex.axolotl_assist_regen.saturating_add(100);
                                                    ex.axolotl_cleared_fatigue = true;
                                                }
                                            }
                                        }
                                    }
                                }
                            } else if dist > 0.05 {
                                let spd = 0.18_f64.min(dist);
                                entities[i].vel[0] = (entities[j].pos[0] - apos[0]) / dist * spd;
                                entities[i].vel[1] = (entities[j].pos[1] - apos[1]) / dist * spd;
                                entities[i].vel[2] = (entities[j].pos[2] - apos[2]) / dist * spd;
                            }
                        }
                    } else {
                        entities[i].vel[0] *= 0.2;
                        entities[i].vel[2] *= 0.2;
                    }
                }
                // Wave 20 Gap #5: Rabbit `RaidGardenGoal` carrot-crop raiding (fires Observers & Sculk!) + Killer Bunny melee!
                if mob_type == MobKind::Rabbit && health > 0.0 && !no_ai {
                    let (rvar, rcd) = entity_meta
                        .get(&mob_id)
                        .map(|m| (m.rabbit_variant, m.rabbit_more_carrot_ticks))
                        .unwrap_or((0, 0));
                    let rpos = entities[i].pos;
                    if rvar == 99 {
                        if gt % 20 == 0 {
                            let dmg = if env.is_hard() { 12.0 } else if env.is_easy() { 5.0 } else { 8.0 };
                            for j in 0..orig_len {
                                if j == i || !entities[j].alive { continue; }
                                let tpos = entities[j].pos;
                                let tid = entities[j].id;
                                if let EntityKind::Mob { mob_type: tmk, health: ref mut thp, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                    if *tmk != MobKind::Rabbit && *thc == 0 {
                                        let d2 = (tpos[0] - rpos[0]).powi(2)
                                            + (tpos[1] - rpos[1]).powi(2)
                                            + (tpos[2] - rpos[2]).powi(2);
                                        if d2 <= 2.56 {
                                            *thp -= dmg;
                                            *thc = 10;
                                            external_damaged_mobs.push(tid);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    } else if rcd == 0 {
                        let mut best_c: Option<(Pos, u8, f64)> = None;
                        for (&bp, b) in blocks.iter() {
                            if let Block::Custom { id, props, .. } = b {
                                if id == "carrots" {
                                    let age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                    if age > 0 {
                                        let dx = (bp.x as f64 + 0.5) - rpos[0];
                                        let dy = (bp.y as f64) - rpos[1];
                                        let dz = (bp.z as f64 + 0.5) - rpos[2];
                                        let d2 = dx * dx + dy * dy + dz * dz;
                                        if d2 <= 256.0 && best_c.map_or(true, |(_, _, bd)| d2 < bd) {
                                            best_c = Some((bp, age, d2));
                                        }
                                    }
                                }
                            }
                        }
                        if let Some((cpos, age, d2)) = best_c {
                            let dist = d2.sqrt();
                            if dist <= 1.25 {
                                note_dirty_opt(&mut dirty_orig, blocks, cpos);
                                if age <= 1 {
                                    blocks.remove(&cpos);
                                } else {
                                    let mut np = BTreeMap::new();
                                    np.insert("age".into(), (age - 1).to_string());
                                    blocks.insert(cpos, Block::custom("carrots", np));
                                }
                                changed.push(cpos);
                                vibrations.push((cpos, VIB_BLOCK_CHANGE));
                                let m = entity_meta.entry(mob_id).or_default();
                                m.rabbit_more_carrot_ticks = 40;
                                *meta_flags |= EM_HAS_STATUS;
                            } else {
                                let spd = 0.35_f64.min(dist);
                                entities[i].vel[0] = ((cpos.x as f64 + 0.5) - rpos[0]) / dist * spd;
                                entities[i].vel[2] = ((cpos.z as f64 + 0.5) - rpos[2]) / dist * spd;
                            }
                        }
                    }
                }
                // Exact Mojang Zombie underwater -> Drowned 2-stage conversion (602 GT submerged + 301 GT shaking = 903 GT, measured in 1.21.4)!
                if mob_type == MobKind::Zombie && rules.has_bubble_columns {
                    let converting = entity_meta.get(&mob_id).map(|m| m.drown_converting).unwrap_or(false);
                    if converting {
                        let meta = entity_meta.entry(mob_id).or_default();
                        meta.drown_ticks += 1;
                        if meta.drown_ticks >= 301 {
                            mob_type = MobKind::Drowned;
                            meta.drown_converting = false;
                            meta.drown_ticks = 0;
                        }
                    } else if head_in_water {
                        let meta = entity_meta.entry(mob_id).or_default();
                        meta.drown_ticks += 1;
                        if meta.drown_ticks >= 602 {
                            meta.drown_converting = true;
                            meta.drown_ticks = 0;
                        }
                    } else if let Some(m) = entity_meta.get_mut(&mob_id) {
                        m.drown_ticks = 0;
                    }
                }
                // Piglin/PiglinBrute/Hoglin Overworld & End zombification (301 GT -> ZombifiedPiglin/Zoglin; respects `is_immune_to_zombification`!)
                if rules.has_respawn_anchor
                    && matches!(mob_type, MobKind::Piglin | MobKind::PiglinBrute | MobKind::Hoglin)
                    && env.dimension != Dimension::Nether
                {
                    let immune = entity_meta.get(&mob_id).map(|m| m.is_immune_to_zombification).unwrap_or(false);
                    if !immune {
                        let meta = entity_meta.entry(mob_id).or_default();
                        meta.zombify_ticks += 1;
                        if meta.zombify_ticks > 300 {
                            if matches!(mob_type, MobKind::Piglin | MobKind::PiglinBrute) {
                                mob_type = MobKind::ZombifiedPiglin;
                            } else if mob_type == MobKind::Hoglin {
                                mob_type = MobKind::Zoglin;
                            }
                            meta.zombify_ticks = 0;
                        }
                    }
                }
                // Wave 17: Silverfish `SilverfishWakeUpFriendsGoal` trigger on surviving non-fatal damage + 21x11x21 cascade!
                if mob_type == MobKind::Silverfish
                    && health > 0.0
                    && (health < health_before_hazards || external_damaged_mobs.contains(&mob_id))
                {
                    entity_meta.entry(mob_id).or_default().silverfish_call_ticks = 20;
                    *meta_flags |= EM_HAS_STATUS;
                }
                if mob_type == MobKind::Silverfish && health > 0.0 && (*meta_flags & EM_HAS_STATUS) != 0 {
                    let calling = if let Some(m) = entity_meta.get_mut(&mob_id) {
                        if m.silverfish_call_ticks > 0 {
                            m.silverfish_call_ticks -= 1;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if calling {
                        let infested_hits: Vec<Pos> = blocks
                            .iter()
                            .filter_map(|(&bp, b)| {
                                if is_infested_block(b)
                                    && (bp.x - feet_bp.x).abs() <= 10
                                    && (bp.y - feet_bp.y).abs() <= 5
                                    && (bp.z - feet_bp.z).abs() <= 10
                                {
                                    Some(bp)
                                } else {
                                    None
                                }
                            })
                            .collect();
                        for bp in infested_hits {
                            note_dirty_opt(&mut dirty_orig, blocks, bp);
                            blocks.remove(&bp);
                            changed.push(bp);
                            vibrations.push((bp, VIB_BLOCK_DESTROY));
                            let sid = *next_entity_id;
                            *next_entity_id += 1;
                            newly_spawned.push(Entity::new_mob(
                                sid,
                                [bp.x as f64 + 0.5, bp.y as f64 + 0.05, bp.z as f64 + 0.5],
                                [0.0, 0.12, 0.0],
                                MobKind::Silverfish,
                            ));
                        }
                    }
                }
                // Wave 17: Armadillo passive scute shedding (`6000..=10800 GT`, accelerated at `rts >= 4096`) & unroll countdown!
                if mob_type == MobKind::Armadillo && health > 0.0 {
                    let mut threat_near = false;
                    for j in 0..orig_len {
                        if j != i && entities[j].alive {
                            if let EntityKind::Mob { mob_type: mk2, .. } = entities[j].kind {
                                if is_undead_mob(mk2)
                                    && (entities[j].pos[0] - entities[i].pos[0]).abs() <= 7.0
                                    && (entities[j].pos[2] - entities[i].pos[2]).abs() <= 7.0
                                    && (entities[j].pos[1] - entities[i].pos[1]).abs() <= 2.0
                                {
                                    threat_near = true;
                                    break;
                                }
                            }
                        }
                    }
                    let took_hit = health < health_before_hazards || external_damaged_mobs.contains(&mob_id);
                    let mut drop_scute = false;
                    {
                        let m = entity_meta.entry(mob_id).or_default();
                        if threat_near || took_hit {
                            m.armadillo_rolled = true;
                            m.armadillo_unroll_timer = 80;
                            *meta_flags |= EM_HAS_STATUS;
                        } else if m.armadillo_rolled {
                            if m.armadillo_unroll_timer > 0 {
                                m.armadillo_unroll_timer -= 1;
                            }
                            if m.armadillo_unroll_timer == 0 {
                                m.armadillo_rolled = false;
                            }
                        }
                        if m.armadillo_rolled {
                            entities[i].vel[0] = 0.0;
                            entities[i].vel[2] = 0.0;
                        } else if !baby {
                            if m.scute_shed_timer == 0 {
                                m.scute_shed_timer = (6000 + (splitmix64(&mut phys_rng) % 4801)) as u16;
                                *meta_flags |= EM_HAS_STATUS;
                            }
                            let step_shed: u16 = if env.random_tick_speed >= 4096 { 240 } else { 1 };
                            if m.scute_shed_timer <= step_shed {
                                drop_scute = true;
                                m.scute_shed_timer = (6000 + (splitmix64(&mut phys_rng) % 4801)) as u16;
                            } else {
                                m.scute_shed_timer -= step_shed;
                            }
                        }
                    }
                    if drop_scute {
                        let sid = *next_entity_id;
                        *next_entity_id += 1;
                        newly_spawned.push(Entity {
                            id: sid,
                            pos: [entities[i].pos[0], entities[i].pos[1] + 0.25, entities[i].pos[2]],
                            vel: [0.0, 0.1, 0.0],
                            kind: EntityKind::Item {
                                name: "armadillo_scute".into(),
                                count: 1,
                            },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                    }
                }
                // 1.21 Trial Chamber status timers (`infested`, `oozing`, `weaving`, `wind_charged`, `dismount_cooldown`)
                // + universal `on_mob_damaged` Infested hook (10% chance -> 1-2 Silverfish across ALL damage sources, Silverfish immune!)
                let mut mob_oozing = false;
                let mut mob_weaving = false;
                let mut mob_wind_charged = false;
                if (*meta_flags & EM_HAS_STATUS) != 0 {
                    let took_damage = health < health_before_hazards || external_damaged_mobs.contains(&mob_id);
                    if let Some(meta) = entity_meta.get_mut(&mob_id) {
                        if meta.dismount_cooldown > 0 {
                            meta.dismount_cooldown -= 1;
                        }
                        if meta.oozing_ticks > 0 {
                            mob_oozing = true;
                            meta.oozing_ticks -= 1;
                        }
                        if meta.weaving_ticks > 0 {
                            mob_weaving = true;
                            meta.weaving_ticks -= 1;
                        }
                        if meta.wind_charged_ticks > 0 {
                            mob_wind_charged = true;
                            meta.wind_charged_ticks -= 1;
                        }
                        if meta.infested_ticks > 0 {
                            meta.infested_ticks -= 1;
                            if took_damage && mob_type != MobKind::Silverfish {
                                let mut iseed = gt
                                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                                    ^ (mob_id as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
                                    ^ (health.to_bits() as u64);
                                let roll = splitmix64(&mut iseed);
                                if roll % 10 == 0 {
                                    let spawn_cnt = 1 + ((roll >> 8) % 2) as usize;
                                    for s_i in 0..spawn_cnt {
                                        let sf_id = *next_entity_id;
                                        *next_entity_id += 1;
                                        let vx = if s_i == 0 { 0.08 } else { -0.08 };
                                        newly_spawned.push(Entity::new_mob(
                                            sf_id,
                                            [entities[i].pos[0], entities[i].pos[1] + 0.1, entities[i].pos[2]],
                                            [vx, 0.15, 0.0],
                                            MobKind::Silverfish,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                // Java 26.1 Copper Golem gradual oxidation -> freezes into `oxidized_copper_golem_statue`!
                if mob_type == MobKind::CopperGolem && rules.has_shelf_and_copper_golem && health > 0.0 {
                    let waxed = entity_meta.get(&mob_id).map(|m| m.copper_waxed).unwrap_or(false);
                    if !waxed {
                        let step_ox = env.random_tick_speed.max(1);
                        let meta = entity_meta.entry(mob_id).or_default();
                        meta.copper_ox_timer = meta.copper_ox_timer.saturating_add(step_ox);
                        const STAGE_THRESHOLD: u32 = 36_000;
                        if meta.copper_ox_timer >= STAGE_THRESHOLD {
                            meta.copper_ox_timer -= STAGE_THRESHOLD;
                            if meta.copper_oxidation < 3 {
                                meta.copper_oxidation += 1;
                            } else if get_block(blocks, feet_bp).is_air() {
                                const POSES: [&str; 4] = ["standing", "sitting", "running", "star"];
                                let pose = POSES[(mob_id as usize) % 4];
                                let mut sprops = BTreeMap::new();
                                sprops.insert("copper_golem_pose".into(), pose.into());
                                sprops.insert("facing".into(), "north".into());
                                note_dirty_opt(&mut dirty_orig, blocks, feet_bp);
                                blocks.insert(feet_bp, Block::custom("oxidized_copper_golem_statue", sprops));
                                changed.push(feet_bp);
                                inv_changed.push(feet_bp);
                                vibrations.push((feet_bp, VIB_BLOCK_PLACE));
                                entities[i].alive = false;
                                continue;
                            }
                        }
                    }
                }

                // Farm AI Behaviors (Sheep grass eating, Chicken egg laying, Allay 600-GT NoteBlock memory, Bee pollination, Frog Froglight, Enderman->Endermite, Hoglin fungus fear, Breeze WindCharge!)
                if no_ai && mob_type != MobKind::Chicken {
                    // Only a chicken still lays its eggs.
                } else if mob_type == MobKind::Sheep {
                    // Vanilla `EatBlockGoal`: a 1 in 1000 chance (1 in 50 for a lamb) each time goals are checked,
                    // which is every second tick since 1.17, then 36 ticks with the head down. `ai_timer` holds those.
                    let eats_plant = matches!(get_block(blocks, feet_bp), Block::Custom { id, .. } if id == "short_grass" || id == "grass");
                    let on_grass = eats_plant || get_block(blocks, below_bp).is_grass_block();
                    if ai_timer > 0 {
                        ai_timer -= 1;
                        if ai_timer == 0 && on_grass {
                            let eaten = if eats_plant { feet_bp } else { below_bp };
                            note_dirty_opt(&mut dirty_orig, blocks, eaten);
                            if eats_plant {
                                blocks.remove(&eaten);
                            } else {
                                blocks.insert(eaten, Block::solid_mat(Material::Dirt));
                            }
                            changed.push(eaten);
                            sheared = false;
                            vibrations.push((eaten, VIB_BLOCK_DESTROY));
                        }
                    } else if on_grass
                        && (!rules.version.goals_every_second_tick() || (gt + mob_id as u64) % 2 == 0)
                        && splitmix64(&mut phys_rng) % (if baby { 50 } else { 1000 }) == 0
                    {
                        ai_timer = 36;
                    }
                } else if ai_timer > 0 {
                    ai_timer -= 1;
                } else {
                    match mob_type {
                        MobKind::Chicken if !baby => {
                            ai_timer = 60;
                            let eid = *next_entity_id;
                            *next_entity_id += 1;
                            newly_spawned.push(Entity {
                                id: eid,
                                pos: [entities[i].pos[0], entities[i].pos[1] + 0.15, entities[i].pos[2]],
                                vel: [0.0, 0.05, 0.0],
                                kind: EntityKind::Item {
                                    name: "egg".into(),
                                    count: 1,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                        }
                        MobKind::Allay => {
                            // Handled every tick above (exact held-item filter + 3D flight/pickup/toss + rising-edge Note Block binding in `emit_vibration`!).
                            ai_timer = 20;
                        }
                        // Bee pollination -> nectar crop fertilization (<=10 crops/trip) + honey_level 0..5 + angry stinging!
                        // Vanilla: Overworld bees shelter during night (12000..23541) & Rain/Thunder; Nether/End bees pollinate 24/7!
                        MobKind::Bee => {
                            let (is_angry, has_stung) = entity_meta
                                .get(&mob_id)
                                .map(|m| (m.bee_angry_ticks > 0, m.bee_has_stung))
                                .unwrap_or((false, false));
                            if is_angry && !has_stung {
                                ai_timer = 4;
                                // Wave 19 Gap #5: Angry Bee pursues nearest non-Bee living mob (or player) and stings!
                                let mut best_t: Option<(usize, f64)> = None;
                                for j in 0..orig_len {
                                    if j == i || !entities[j].alive { continue; }
                                    if matches!(entities[j].kind, EntityKind::Mob { mob_type: mk2, .. } if mk2 != MobKind::Bee) {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dy = entities[j].pos[1] - entities[i].pos[1];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dy * dy + dz * dz;
                                        if d2 <= 256.0 && best_t.map_or(true, |(_, bd)| d2 < bd) {
                                            best_t = Some((j, d2));
                                        }
                                    }
                                }
                                if let Some((j, d2)) = best_t {
                                    let d = d2.sqrt().max(0.05);
                                    if d <= 1.35 {
                                        let tid = entities[j].id;
                                        let sdmg = if env.is_hard() { 3.0 } else { 2.0 };
                                        let p_dur = if env.is_hard() { 360 } else { 200 };
                                        if let EntityKind::Mob { mob_type: tmk, health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                            if *thc == 0 {
                                                apply_damage_with_status(sdmg, th, tid, false, entity_meta);
                                                *thc = 10;
                                                external_damaged_mobs.push(tid);
                                            }
                                            if !is_poison_immune(*tmk) {
                                                let tm = entity_meta.entry(tid).or_default();
                                                tm.poison_ticks = tm.poison_ticks.max(p_dur);
                                                *meta_flags |= EM_HAS_STATUS;
                                            }
                                        }
                                        let bm = entity_meta.entry(mob_id).or_default();
                                        bm.bee_has_stung = true;
                                        bm.bee_angry_ticks = 0;
                                        bm.bee_death_timer = (200 + (splitmix64(&mut phys_rng) % 1001)) as u16;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dy = (entities[j].pos[1] + 0.5) - entities[i].pos[1];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        entities[i].vel[0] += (dx / d) * 0.22;
                                        entities[i].vel[1] += (dy / d) * 0.16;
                                        entities[i].vel[2] += (dz / d) * 0.22;
                                    }
                                }
                            } else {
                            ai_timer = 10;
                            let tod = env.time_of_day % 24000;
                            let overworld_sheltered = env.dimension == Dimension::Overworld
                                && (matches!(env.weather, Weather::Rain | Weather::Thunder)
                                    || (12000..23541).contains(&tod));
                            if overworld_sheltered {
                                // Bees remain inside their hive during Overworld night or rain!
                            } else {
                            let (has_pollen, crops_grown) = entity_meta
                                .get(&mob_id)
                                .map(|m| (m.bee_pollen, m.bee_crops_grown))
                                .unwrap_or((false, 0));
                            if !has_pollen {
                                let flower = if let Some(ref c) = caches {
                                    c.flowers.iter().copied().find(|&fp| {
                                        (fp.x - feet_bp.x).abs() <= 6
                                            && (fp.y - feet_bp.y).abs() <= 3
                                            && (fp.z - feet_bp.z).abs() <= 6
                                    })
                                } else {
                                    blocks.iter().find_map(|(&fp, fb)| {
                                        let is_flower = matches!(fb, Block::Custom { id, .. } if matches!(
                                            id.as_str(),
                                            "poppy" | "dandelion" | "blue_orchid" | "allium" | "azure_bluet"
                                                | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "sunflower"
                                                | "lilac" | "rose_bush" | "peony" | "wither_rose" | "torchflower"
                                        ) || id.ends_with("_tulip"));
                                        if is_flower
                                            && (fp.x - feet_bp.x).abs() <= 6
                                            && (fp.y - feet_bp.y).abs() <= 3
                                            && (fp.z - feet_bp.z).abs() <= 6
                                        {
                                            Some(fp)
                                        } else {
                                            None
                                        }
                                    })
                                };
                                if let Some(fp) = flower {
                                    let dx = (fp.x as f64 + 0.5) - entities[i].pos[0];
                                    let dz = (fp.z as f64 + 0.5) - entities[i].pos[2];
                                    let d = (dx * dx + dz * dz).sqrt();
                                    if d <= 1.8 {
                                        let bm = entity_meta.entry(mob_id).or_default();
                                        bm.bee_pollen = true;
                                        bm.bee_crops_grown = 0;
                                    } else {
                                        entities[i].vel[0] += (dx / d) * 0.16;
                                        entities[i].vel[2] += (dz / d) * 0.16;
                                    }
                                }
                            } else {
                                // Wave 19 Gap #5: Bee nectar crop fertilization (up to 10 crops/trip)!
                                if rules.has_bees && crops_grown < 10 {
                                    let mut check_pts = [feet_bp, feet_bp.offset(Dir::Down), feet_bp.add(0, -2, 0)];
                                    let check_len = if get_block(blocks, check_pts[1]).is_air() { 3 } else { 2 };
                                    for &cp in &check_pts[..check_len] {
                                        let max_age_opt: Option<u8> = match get_block(blocks, cp) {
                                            Block::Custom { id, props, .. } => match id.as_str() {
                                                "wheat" | "carrots" | "potatoes" | "melon_stem" | "pumpkin_stem" => Some(7),
                                                "beetroots" | "sweet_berry_bush" => Some(3),
                                                "torchflower_crop" => Some(1),
                                                "pitcher_crop" => Some(4),
                                                "cave_vines" | "cave_vines_plant" => {
                                                    if props.get("berries").map(String::as_str) != Some("true") {
                                                        Some(255) // sentinel for berries=true
                                                    } else {
                                                        None
                                                    }
                                                }
                                                _ => None,
                                            },
                                            _ => None,
                                        };
                                        if let Some(max_a) = max_age_opt {
                                            if max_a == 255 {
                                                note_dirty_opt(&mut dirty_orig, blocks, cp);
                                                if let Some(Block::Custom { props, .. }) = blocks.get_mut(&cp) {
                                                    props.insert("berries".into(), "true".into());
                                                }
                                                changed.push(cp);
                                                entity_meta.entry(mob_id).or_default().bee_crops_grown += 1;
                                                break;
                                            } else {
                                                let cur_a = match get_block(blocks, cp) {
                                                    Block::Custom { props, .. } => {
                                                        props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0)
                                                    }
                                                    _ => max_a,
                                                };
                                                if cur_a < max_a {
                                                    note_dirty_opt(&mut dirty_orig, blocks, cp);
                                                    if let Some(Block::Custom { props, .. }) = blocks.get_mut(&cp) {
                                                        props.insert("age".into(), (cur_a + 1).to_string());
                                                    }
                                                    changed.push(cp);
                                                    entity_meta.entry(mob_id).or_default().bee_crops_grown += 1;
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    let _ = &mut check_pts;
                                }
                                let hive = if let Some(ref c) = caches {
                                    c.beehives.iter().copied().find(|&hp| {
                                        (hp.x - feet_bp.x).abs() <= 8
                                            && (hp.y - feet_bp.y).abs() <= 4
                                            && (hp.z - feet_bp.z).abs() <= 8
                                    })
                                } else {
                                    blocks.iter().find_map(|(&hp, hb)| {
                                        if matches!(hb, Block::Custom { id, .. } if id == "beehive" || id == "bee_nest")
                                            && (hp.x - feet_bp.x).abs() <= 8
                                            && (hp.y - feet_bp.y).abs() <= 4
                                            && (hp.z - feet_bp.z).abs() <= 8
                                        {
                                            Some(hp)
                                        } else {
                                            None
                                        }
                                    })
                                };
                                if let Some(hp) = hive {
                                    let dx = (hp.x as f64 + 0.5) - entities[i].pos[0];
                                    let dz = (hp.z as f64 + 0.5) - entities[i].pos[2];
                                    let d = (dx * dx + dz * dz).sqrt();
                                    if d <= 2.2 {
                                        let cur = match blocks.get(&hp) {
                                            Some(Block::Custom { props, .. }) => {
                                                props.get("honey_level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0)
                                            }
                                            _ => 5,
                                        };
                                        if cur < 5 {
                                            note_dirty_opt(&mut dirty_orig, blocks, hp);
                                            if let Some(Block::Custom { props, .. }) = blocks.get_mut(&hp) {
                                                props.insert("honey_level".into(), (cur + 1).to_string());
                                                changed.push(hp);
                                            }
                                        }
                                        let bm = entity_meta.entry(mob_id).or_default();
                                        bm.bee_pollen = false;
                                        bm.bee_crops_grown = 0;
                                    } else {
                                        entities[i].vel[0] += (dx / d) * 0.16;
                                        entities[i].vel[2] += (dz / d) * 0.16;
                                    }
                                }
                            }
                            }
                            }
                        }
                        // Frog eats tiny MagmaCube -> drops variant Froglight (ochre/verdant/pearlescent), or tiny Slime -> slime_ball!
                        MobKind::Frog => {
                            ai_timer = 10;
                            let mut target_idx: Option<usize> = None;
                            let mut best_d2 = 16.0_f64;
                            for j in 0..orig_len {
                                if j == i || !entities[j].alive {
                                    continue;
                                }
                                if let EntityKind::Mob { mob_type: mk2, health: h2, .. } = entities[j].kind {
                                    let is_tiny = entity_meta.get(&entities[j].id).map(|m| m.slime_size == 1).unwrap_or(false)
                                        || h2 <= 2.0;
                                    if matches!(mk2, MobKind::MagmaCube | MobKind::Slime) && is_tiny {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dy = entities[j].pos[1] - entities[i].pos[1];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dy * dy + dz * dz;
                                        if d2 < best_d2 {
                                            best_d2 = d2;
                                            target_idx = Some(j);
                                        }
                                    }
                                }
                            }
                            if let Some(j) = target_idx {
                                if best_d2 <= 3.0625 {
                                    let is_magma = matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::MagmaCube, .. });
                                    let drop_pos = [entities[j].pos[0], entities[j].pos[1] + 0.2, entities[j].pos[2]];
                                    entities[j].alive = false;
                                    let fv = entity_meta.get(&mob_id).map(|m| m.frog_variant).unwrap_or(0);
                                    let item = if is_magma {
                                        match fv % 3 {
                                            1 => "verdant_froglight",
                                            2 => "pearlescent_froglight",
                                            _ => "ochre_froglight",
                                        }
                                    } else {
                                        "slime_ball"
                                    };
                                    let fid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: fid,
                                        pos: drop_pos,
                                        vel: [0.0, 0.1, 0.0],
                                        kind: EntityKind::Item { name: item.into(), count: 1 },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    vibrations.push((feet_bp, VIB_ACTIVATE));
                                } else {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let d = (dx * dx + dz * dz).sqrt().max(0.1);
                                    entities[i].vel[0] += (dx / d) * 0.14;
                                    entities[i].vel[2] += (dz / d) * 0.14;
                                }
                            }
                        }
                        // Enderman aggros & rushes toward nearest Endermite within 64 blocks (classic Enderman XP farm!)
                        MobKind::Enderman => {
                            ai_timer = 4;
                            let mut best: Option<[f64; 2]> = None;
                            let mut best_d2 = 4096.0_f64;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Endermite, .. }) {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let d2 = dx * dx + dz * dz;
                                    if d2 < best_d2 {
                                        best_d2 = d2;
                                        best = Some([dx, dz]);
                                    }
                                }
                            }
                            if let Some([dx, dz]) = best {
                                let d = (dx * dx + dz * dz).sqrt();
                                if d > 0.4 {
                                    entities[i].vel[0] += (dx / d) * 0.18;
                                    entities[i].vel[2] += (dz / d) * 0.18;
                                }
                            }
                        }
                        // Hoglin flees warped_fungus, respawn_anchor (charged OR uncharged), & nether_portal within 8 blocks (NOT potted_warped_fungus)!
                        MobKind::Hoglin => {
                            ai_timer = 4;
                            let mut flee: Option<[f64; 2]> = None;
                            let mut best_d2 = 64.0_f64;
                            for (&fp, fb) in blocks.iter() {
                                if matches!(fb, Block::Custom { id, .. } if matches!(id.as_str(), "warped_fungus" | "respawn_anchor" | "nether_portal")) {
                                    let dx = entities[i].pos[0] - (fp.x as f64 + 0.5);
                                    let dz = entities[i].pos[2] - (fp.z as f64 + 0.5);
                                    let d2 = dx * dx + dz * dz;
                                    if d2 < best_d2 && d2 > 1e-6 {
                                        best_d2 = d2;
                                        flee = Some([dx, dz]);
                                    }
                                }
                            }
                            if let Some([rx, rz]) = flee {
                                let d = (rx * rx + rz * rz).sqrt();
                                entities[i].vel[0] += (rx / d) * 0.17;
                                entities[i].vel[2] += (rz / d) * 0.17;
                            }
                        }
                        // Breeze shoots Wind Charges at nearby targets within 16 blocks (radius 3.0)!
                        MobKind::Breeze if rules.has_wind_charge => {
                            ai_timer = 30;
                            let mut tgt: Option<[f64; 3]> = None;
                            let mut best_d2 = 256.0_f64;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive && matches!(entities[j].kind, EntityKind::Mob { mob_type, .. } if mob_type != MobKind::Breeze) {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dy = (entities[j].pos[1] + 0.8) - (entities[i].pos[1] + 1.2);
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let d2 = dx * dx + dy * dy + dz * dz;
                                    if d2 < best_d2 {
                                        best_d2 = d2;
                                        tgt = Some([dx, dy, dz]);
                                    }
                                }
                            }
                            if let Some([dx, dy, dz]) = tgt {
                                let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
                                let wid = *next_entity_id;
                                *next_entity_id += 1;
                                entity_meta.entry(wid).or_default().wind_burst_radius = 3.0;
                                newly_spawned.push(Entity {
                                    id: wid,
                                    pos: [entities[i].pos[0] + (dx / d) * 0.6, entities[i].pos[1] + 1.2, entities[i].pos[2] + (dz / d) * 0.6],
                                    vel: [(dx / d) * 0.9, (dy / d) * 0.9, (dz / d) * 0.9],
                                    kind: EntityKind::Projectile { kind: ProjectileKind::WindCharge, stuck: false },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                            }
                        }
                        MobKind::CopperGolem if rules.has_shelf_and_copper_golem => {
                            ai_timer = 20;
                            let mut src_pos: Option<Pos> = None;
                            for (&cp, cb) in blocks.iter() {
                                let is_copper_chest = matches!(cb, Block::Container { kind: ContainerKind::CopperChest, .. })
                                    || matches!(cb, Block::Custom { id, .. } if id == "copper_chest" || id.ends_with("_copper_chest"));
                                if is_copper_chest && !crate::mechanics::is_chest_blocked(blocks, cp, rules) {
                                    if (cp.x - feet_bp.x).abs() <= 4
                                        && (cp.y - feet_bp.y).abs() <= 2
                                        && (cp.z - feet_bp.z).abs() <= 4
                                        && inventories.get(&cp).map(|inv| inv.total_items() > 0).unwrap_or(false)
                                    {
                                        src_pos = Some(cp);
                                        break;
                                    }
                                }
                            }
                            if let Some(sp) = src_pos {
                                let peek_item = inventories.get(&sp).and_then(|inv| {
                                    inv.slots.iter().flatten().find(|s| s.count > 0).map(|s| (s.item.clone(), s.max_stack))
                                });
                                if let Some((iname, ms)) = peek_item {
                                    let mut match_dst: Option<Pos> = None;
                                    let mut empty_dst: Option<Pos> = None;
                                    for (&dp, db) in blocks.iter() {
                                        if dp == sp || crate::mechanics::is_chest_blocked(blocks, dp, rules) {
                                            continue;
                                        }
                                        let is_target_cont = matches!(
                                            db,
                                            Block::Container {
                                                kind: ContainerKind::Chest | ContainerKind::Barrel | ContainerKind::Shelf,
                                                ..
                                            }
                                        ) || matches!(
                                            db,
                                            Block::Custom { id, .. } if matches!(id.as_str(), "chest" | "trapped_chest" | "barrel")
                                        );
                                        if is_target_cont
                                            && (dp.x - feet_bp.x).abs() <= 6
                                            && (dp.y - feet_bp.y).abs() <= 2
                                            && (dp.z - feet_bp.z).abs() <= 6
                                        {
                                            if let Some(dinv) = inventories.get(&dp) {
                                                let partner_has_match = crate::mechanics::double_chest_partner(blocks, dp)
                                                    .and_then(|pp| inventories.get(&pp))
                                                    .map(|pinv| pinv.count_item(&iname) > 0)
                                                    .unwrap_or(false);
                                                if dinv.can_insert_one(&iname, ms) {
                                                    if (dinv.count_item(&iname) > 0 || partner_has_match) && match_dst.is_none() {
                                                        match_dst = Some(dp);
                                                    } else if (dinv.total_items() == 0
                                                        || matches!(db, Block::Container { kind: ContainerKind::Shelf, .. }))
                                                        && empty_dst.is_none()
                                                    {
                                                        empty_dst = Some(dp);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if let Some(dp) = match_dst.or(empty_dst) {
                                        // Exact Java 1.21.9+ / 26.1 Copper Golem: carries up to 16 matching items per trip!
                                        let mut moved = 0u16;
                                        for _ in 0..16 {
                                            let can_put = inventories
                                                .get(&dp)
                                                .map(|dinv| dinv.can_insert_one(&iname, ms))
                                                .unwrap_or(false);
                                            if !can_put {
                                                break;
                                            }
                                            let extracted = inventories
                                                .get_mut(&sp)
                                                .and_then(|sinv| sinv.extract_one_where(|s| s.item == iname));
                                            let Some(st) = extracted else {
                                                break;
                                            };
                                            if let Some(dinv) = inventories.get_mut(&dp) {
                                                dinv.insert_one_stack(st);
                                                moved += 1;
                                            }
                                        }
                                        if moved > 0 {
                                            note_dirty_opt(&mut dirty_orig, blocks, sp);
                                            if let (Some(sb), Some(sinv)) = (blocks.get_mut(&sp), inventories.get(&sp)) {
                                                sync_block_from_inventory(sb, sinv);
                                            }
                                            note_dirty_opt(&mut dirty_orig, blocks, dp);
                                            if let (Some(db), Some(dinv)) = (blocks.get_mut(&dp), inventories.get(&dp)) {
                                                sync_block_from_inventory(db, dinv);
                                            }
                                            inv_changed.push(sp);
                                            inv_changed.push(dp);
                                            if let Some(pp) = crate::mechanics::double_chest_partner(blocks, dp) {
                                                inv_changed.push(pp);
                                            }
                                            vibrations.push((dp, VIB_ACTIVATE));
                                        }
                                    }
                                }
                            }
                        }
                        // Turtle Egg lure + Villager attack + ZombifiedPiglin 35x10x35 anger cascade & baby 1.5x chase!
                        MobKind::Zombie | MobKind::Drowned | MobKind::ZombifiedPiglin => {
                            ai_timer = 4;
                            let mut attacked_villager = false;
                            if mob_type == MobKind::ZombifiedPiglin {
                                let cur_anger = if (*meta_flags & EM_HAS_STATUS) != 0 {
                                    entity_meta.get(&mob_id).map(|m| m.zombified_piglin_anger).unwrap_or(0)
                                } else {
                                    0
                                };
                                let took_hit = health < health_before_hazards || external_damaged_mobs.contains(&mob_id);
                                let anger_active = if took_hit {
                                    let new_a = cur_anger.max(600);
                                    entity_meta.entry(mob_id).or_default().zombified_piglin_anger = new_a;
                                    *meta_flags |= EM_HAS_STATUS;
                                    // Wave 18 Gap #4: alertOthers() cascades anger in 35x10x35 box!
                                    for j in 0..orig_len {
                                        if j != i && entities[j].alive && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::ZombifiedPiglin, .. }) {
                                            if (entities[j].pos[0] - entities[i].pos[0]).abs() <= 17.5
                                                && (entities[j].pos[1] - entities[i].pos[1]).abs() <= 5.0
                                                && (entities[j].pos[2] - entities[i].pos[2]).abs() <= 17.5
                                            {
                                                let om = entity_meta.entry(entities[j].id).or_default();
                                                om.zombified_piglin_anger = om.zombified_piglin_anger.max(600);
                                            }
                                        }
                                    }
                                    new_a
                                } else {
                                    cur_anger
                                };
                                if anger_active > 0 {
                                    let speed = if baby { 0.21 } else { 0.14 };
                                    // Chase nearest IronGolem / player_pos when angry!
                                    let mut tgt_pos: Option<([f64; 2], Option<usize>)> = None;
                                    let mut best_d2 = 1024.0_f64;
                                    for j in 0..orig_len {
                                        if j != i && entities[j].alive && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. }) {
                                            let dx = entities[j].pos[0] - entities[i].pos[0];
                                            let dz = entities[j].pos[2] - entities[i].pos[2];
                                            let d2 = dx * dx + dz * dz;
                                            if d2 < best_d2 {
                                                best_d2 = d2;
                                                tgt_pos = Some(([dx, dz], Some(j)));
                                            }
                                        }
                                    }
                                    if tgt_pos.is_none() {
                                        if let Some(pp) = env.player_pos {
                                            let dx = pp[0] - entities[i].pos[0];
                                            let dz = pp[2] - entities[i].pos[2];
                                            if dx * dx + dz * dz <= 1024.0 {
                                                tgt_pos = Some(([dx, dz], None));
                                            }
                                        }
                                    }
                                    if let Some(([dx, dz], j_opt)) = tgt_pos {
                                        attacked_villager = true;
                                        let d = (dx * dx + dz * dz).sqrt();
                                        if let Some(j) = j_opt {
                                            if d <= 1.8 {
                                                let dmg = if env.is_hard() { 12.0 } else if env.is_easy() { 5.0 } else { 8.0 };
                                                if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                                    if *thc == 0 {
                                                        *th -= dmg;
                                                        *thc = 10;
                                                        external_damaged_mobs.push(entities[j].id);
                                                    }
                                                }
                                            } else if d > 0.25 {
                                                entities[i].vel[0] += (dx / d) * speed;
                                                entities[i].vel[2] += (dz / d) * speed;
                                            }
                                        } else if d > 0.25 {
                                            entities[i].vel[0] += (dx / d) * speed;
                                            entities[i].vel[2] += (dz / d) * speed;
                                        }
                                    }
                                }
                            }
                            if matches!(mob_type, MobKind::Zombie | MobKind::Drowned) {
                                let mut vil_tgt: Option<(usize, f64)> = None;
                                for j in 0..orig_len {
                                    if j != i
                                        && entities[j].alive
                                        && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })
                                    {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dy = entities[j].pos[1] - entities[i].pos[1];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dy * dy + dz * dz;
                                        if d2 <= 256.0
                                            && vil_tgt.map_or(true, |(_, bd)| d2 < bd)
                                            && has_blast_los(
                                                blocks,
                                                [entities[i].pos[0], entities[i].pos[1] + 1.5, entities[i].pos[2]],
                                                [entities[j].pos[0], entities[j].pos[1] + 1.5, entities[j].pos[2]],
                                            )
                                        {
                                            vil_tgt = Some((j, d2));
                                        }
                                    }
                                }
                                if let Some((j, d2)) = vil_tgt {
                                    attacked_villager = true;
                                    if d2 <= 3.6 {
                                        let dmg = if env.is_hard() { 6.0 } else if env.is_easy() { 2.5 } else { 4.0 };
                                        let mut converted = false;
                                        if let EntityKind::Mob { health: ref mut vh, hurt_cooldown: ref mut vhc, .. } = &mut entities[j].kind {
                                            if *vhc == 0 {
                                                *vh -= dmg;
                                                *vhc = 10;
                                                if *vh <= 0.0 {
                                                    let zombify = if env.is_hard() {
                                                        true
                                                    } else if env.is_easy() || env.is_peaceful() {
                                                        false
                                                    } else {
                                                        (splitmix64(&mut phys_rng) & 1) == 0
                                                    };
                                                    if zombify {
                                                        converted = true;
                                                    }
                                                }
                                            }
                                        }
                                        if converted {
                                            let baby_v = matches!(entities[j].kind, EntityKind::Mob { baby: true, .. });
                                            entities[j].kind = EntityKind::Mob {
                                                mob_type: MobKind::ZombieVillager,
                                                health: 20.0,
                                                max_health: 20.0,
                                                sheared: false,
                                                baby: baby_v,
                                                ai_timer: 10,
                                                fall_distance: 0.0,
                                                hurt_cooldown: 10,
                                                on_fire: 0,
                                            };
                                            entities[j].alive = true;
                                        }
                                    } else {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d = (dx * dx + dz * dz).sqrt().max(0.1);
                                        entities[i].vel[0] += (dx / d) * 0.14;
                                        entities[i].vel[2] += (dz / d) * 0.14;
                                    }
                                }
                            }
                            if !attacked_villager {
                            // Turtle Egg trampling when standing directly on/at a turtle_egg (4->3->2->1->break)!
                            if rules.has_bubble_columns {
                                for cand in [feet_bp, below_bp] {
                                    let egg_cnt_opt = match blocks.get(&cand) {
                                        Some(Block::Custom { id, props, .. }) if id == "turtle_egg" => {
                                            Some(props.get("eggs").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1))
                                        }
                                        _ => None,
                                    };
                                    if let Some(ec) = egg_cnt_opt {
                                        note_dirty_opt(&mut dirty_orig, blocks, cand);
                                        if ec <= 1 {
                                            blocks.remove(&cand);
                                        } else if let Some(Block::Custom { props, .. }) = blocks.get_mut(&cand) {
                                            props.insert("eggs".into(), (ec - 1).to_string());
                                        }
                                        changed.push(cand);
                                        vibrations.push((cand, VIB_BLOCK_DESTROY));
                                        break;
                                    }
                                }
                            }
                            let mut best_target: Option<[f64; 2]> = None;
                            let mut best_d2 = 576.0_f64; // 24 blocks
                            if let Some(ref c) = caches {
                                for &ep in c.turtle_eggs {
                                    if (ep.y - feet_bp.y).abs() <= 3
                                        && !get_block(blocks, ep.add(0, 1, 0)).is_collidable()
                                        && !get_block(blocks, ep.add(0, 2, 0)).is_collidable()
                                    {
                                        let dx = (ep.x as f64 + 0.5) - entities[i].pos[0];
                                        let dz = (ep.z as f64 + 0.5) - entities[i].pos[2];
                                        let d2 = dx * dx + dz * dz;
                                        if d2 < best_d2 {
                                            best_d2 = d2;
                                            best_target = Some([dx, dz]);
                                        }
                                    }
                                }
                            } else {
                                for (&ep, eb) in blocks.iter() {
                                    if matches!(eb, Block::Custom { id, .. } if id == "turtle_egg")
                                        && (ep.y - feet_bp.y).abs() <= 3
                                        && !get_block(blocks, ep.add(0, 1, 0)).is_collidable()
                                        && !get_block(blocks, ep.add(0, 2, 0)).is_collidable()
                                    {
                                        let dx = (ep.x as f64 + 0.5) - entities[i].pos[0];
                                        let dz = (ep.z as f64 + 0.5) - entities[i].pos[2];
                                        let d2 = dx * dx + dz * dz;
                                        if d2 < best_d2 {
                                            best_d2 = d2;
                                            best_target = Some([dx, dz]);
                                        }
                                    }
                                }
                            }
                            if best_target.is_none() {
                                // Also drawn to IronGolem bait within 16 blocks!
                                let mut gd2 = 256.0_f64;
                                for j in 0..orig_len {
                                    if j != i && entities[j].alive && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. }) {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dz * dz;
                                        if d2 < gd2 {
                                            gd2 = d2;
                                            best_target = Some([dx, dz]);
                                        }
                                    }
                                }
                            }
                            if let Some([dx, dz]) = best_target {
                                let d = (dx * dx + dz * dz).sqrt();
                                if d > 0.35 {
                                    entities[i].vel[0] += (dx / d) * 0.13;
                                    entities[i].vel[2] += (dz / d) * 0.13;
                                }
                            }
                            }
                        }
                        // Cat & Ocelot Fear: Creepers flee directly away from any Cat or Ocelot within 6 blocks!
                        MobKind::Creeper => {
                            ai_timer = 3;
                            let mut flee: Option<[f64; 2]> = None;
                            let mut best_d2 = 36.0_f64;
                            for j in 0..orig_len {
                                if j != i
                                    && entities[j].alive
                                    && matches!(
                                        entities[j].kind,
                                        EntityKind::Mob {
                                            mob_type: MobKind::Cat | MobKind::Ocelot,
                                            ..
                                        }
                                    )
                                {
                                    let dx = entities[i].pos[0] - entities[j].pos[0];
                                    let dz = entities[i].pos[2] - entities[j].pos[2];
                                    let d2 = dx * dx + dz * dz;
                                    if d2 < best_d2 && d2 > 1e-6 {
                                        best_d2 = d2;
                                        flee = Some([dx, dz]);
                                    }
                                }
                            }
                            if let Some([rx, rz]) = flee {
                                let d = (rx * rx + rz * rz).sqrt();
                                entities[i].vel[0] += (rx / d) * 0.16;
                                entities[i].vel[2] += (rz / d) * 0.16;
                            }
                        }
                        // Slime & MagmaCube hopping + size-scaled contact melee AI!
                        MobKind::Slime | MobKind::MagmaCube => {
                            ai_timer = 10;
                            let sz = MobKind::slime_size_of(max_health, entity_meta.get(&mob_id));
                            let mut best_tgt: Option<(usize, f64, f64, f64)> = None;
                            let mut best_d2 = 256.0_f64;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive {
                                    if matches!(
                                        entities[j].kind,
                                        EntityKind::Mob {
                                            mob_type: MobKind::IronGolem | MobKind::SnowGolem | MobKind::Villager,
                                            ..
                                        }
                                    ) {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dz * dz;
                                        if d2 < best_d2 {
                                            best_d2 = d2;
                                            best_tgt = Some((j, dx, dz, d2));
                                        }
                                    }
                                }
                            }
                            if let Some((j, dx, dz, d2)) = best_tgt {
                                let d = d2.sqrt().max(0.05);
                                let reach = 0.6 + 0.51 * (sz as f64);
                                if d <= reach {
                                    let dmg = if mob_type == MobKind::MagmaCube {
                                        (sz as f32) + 2.0
                                    } else if sz <= 1 {
                                        0.0
                                    } else {
                                        sz as f32
                                    };
                                    if dmg > 0.0 {
                                        if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                            if *thc == 0 {
                                                *th -= dmg;
                                                *thc = 10;
                                                external_damaged_mobs.push(entities[j].id);
                                            }
                                        }
                                    }
                                } else if entities[i].on_ground {
                                    let hop_vy = if mob_type == MobKind::MagmaCube {
                                        0.42 + 0.1 * (sz as f64)
                                    } else {
                                        0.42
                                    };
                                    entities[i].vel[0] += (dx / d) * 0.18;
                                    entities[i].vel[1] = hop_vy;
                                    entities[i].vel[2] += (dz / d) * 0.18;
                                    entities[i].on_ground = false;
                                }
                            }
                        }
                        // Skeleton/Stray/WitherSkeleton/Bogged flee Wolves within 6 blocks (higher priority than IronGolem bait!); Witch IronGolem bait
                        MobKind::Skeleton | MobKind::Stray | MobKind::WitherSkeleton | MobKind::Bogged | MobKind::Witch => {
                            ai_timer = 4;
                            let mut fled_wolf = false;
                            if mob_type != MobKind::Witch {
                                let mut flee: Option<[f64; 2]> = None;
                                let mut best_w2 = 36.0_f64;
                                for j in 0..orig_len {
                                    if j != i
                                        && entities[j].alive
                                        && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Wolf, .. })
                                    {
                                        let dx = entities[i].pos[0] - entities[j].pos[0];
                                        let dz = entities[i].pos[2] - entities[j].pos[2];
                                        let d2 = dx * dx + dz * dz;
                                        if d2 < best_w2 && d2 > 1e-6 {
                                            best_w2 = d2;
                                            flee = Some([dx, dz]);
                                        }
                                    }
                                }
                                if let Some([rx, rz]) = flee {
                                    let d = (rx * rx + rz * rz).sqrt();
                                    entities[i].vel[0] += (rx / d) * 0.18;
                                    entities[i].vel[2] += (rz / d) * 0.18;
                                    fled_wolf = true;
                                }
                            }
                            if !fled_wolf {
                                // Wave 17 Gap #2: Skeleton / Stray / Bogged ranged bow AI (15-block 3D LOS, enables Music Disc farms!)
                                let mut fired_bow = false;
                                if matches!(mob_type, MobKind::Skeleton | MobKind::Stray | MobKind::Bogged) {
                                    let eye_s = [entities[i].pos[0], entities[i].pos[1] + 1.25, entities[i].pos[2]];
                                    let mut best_shot: Option<([f64; 3], f64)> = None;
                                    for j in 0..orig_len {
                                        if j != i
                                            && entities[j].alive
                                            && matches!(
                                                entities[j].kind,
                                                EntityKind::Mob {
                                                    mob_type: MobKind::IronGolem | MobKind::SnowGolem,
                                                    ..
                                                }
                                            )
                                        {
                                            let tpos = [entities[j].pos[0], entities[j].pos[1] + 1.15, entities[j].pos[2]];
                                            let dx = tpos[0] - eye_s[0];
                                            let dy = tpos[1] - eye_s[1];
                                            let dz = tpos[2] - eye_s[2];
                                            let d2 = dx * dx + dy * dy + dz * dz;
                                            if d2 <= 225.0
                                                && d2 > 0.25
                                                && best_shot.map_or(true, |(_, bd)| d2 < bd)
                                                && has_blast_los(blocks, eye_s, tpos)
                                            {
                                                best_shot = Some(([dx, dy, dz], d2));
                                            }
                                        }
                                    }
                                    if best_shot.is_none() {
                                        if let Some(pp) = env.player_pos {
                                            let tpos = [pp[0], pp[1] + 1.15, pp[2]];
                                            let dx = tpos[0] - eye_s[0];
                                            let dy = tpos[1] - eye_s[1];
                                            let dz = tpos[2] - eye_s[2];
                                            let d2 = dx * dx + dy * dy + dz * dz;
                                            if d2 <= 225.0 && d2 > 0.25 && has_blast_los(blocks, eye_s, tpos) {
                                                best_shot = Some(([dx, dy, dz], d2));
                                            }
                                        }
                                    }
                                    if let Some(([dx, dy, dz], d2)) = best_shot {
                                        let d = d2.sqrt().max(0.1);
                                        let aid = *next_entity_id;
                                        *next_entity_id += 1;
                                        newly_spawned.push(Entity {
                                            id: aid,
                                            pos: [
                                                eye_s[0] + (dx / d) * 0.45,
                                                eye_s[1],
                                                eye_s[2] + (dz / d) * 0.45,
                                            ],
                                            vel: [(dx / d) * 1.1, (dy / d) * 1.1 + 0.03, (dz / d) * 1.1],
                                            kind: EntityKind::Arrow { stuck: false },
                                            age: 0,
                                            on_ground: false,
                                            alive: true,
                                        });
                                        let am = entity_meta.entry(aid).or_default();
                                        am.arrow_shooter_kind = Some(mob_type);
                                        if mob_type == MobKind::Stray {
                                            am.arrow_effect = Some("slowness".into());
                                        } else if mob_type == MobKind::Bogged {
                                            am.arrow_effect = Some("poison".into());
                                        }
                                        *meta_flags |= EM_HAS_STATUS;
                                        ai_timer = if mob_type == MobKind::Bogged {
                                            if env.is_hard() { 50 } else { 70 }
                                        } else if env.is_hard() {
                                            20
                                        } else {
                                            40
                                        };
                                        fired_bow = true;
                                    }
                                }
                                // Wave 18 Gap #1: Witch offensive 60-GT SplashPotion throwing AI (slowness/poison/weakness/harming)!
                                if mob_type == MobKind::Witch && !witch_drink_pre {
                                    let eye_w = [entities[i].pos[0], entities[i].pos[1] + 1.5, entities[i].pos[2]];
                                    let mut best_pot: Option<(usize, [f64; 3], f64)> = None;
                                    for j in 0..orig_len {
                                        if j != i
                                            && entities[j].alive
                                            && matches!(
                                                entities[j].kind,
                                                EntityKind::Mob {
                                                    mob_type: MobKind::IronGolem | MobKind::SnowGolem | MobKind::Villager,
                                                    ..
                                                }
                                            )
                                        {
                                            let tpos = [entities[j].pos[0], entities[j].pos[1] + 1.0, entities[j].pos[2]];
                                            let dx = tpos[0] - eye_w[0];
                                            let dy = tpos[1] - eye_w[1];
                                            let dz = tpos[2] - eye_w[2];
                                            let d2 = dx * dx + dy * dy + dz * dz;
                                            if d2 <= 100.0 && d2 > 0.25 && best_pot.map_or(true, |(_, _, bd)| d2 < bd) {
                                                best_pot = Some((j, [dx, dy, dz], d2));
                                            }
                                        }
                                    }
                                    if let Some((j, [dx, dy, dz], d2)) = best_pot {
                                        let dist = d2.sqrt().max(0.1);
                                        let tid = entities[j].id;
                                        let (t_hp, t_undead) = match entities[j].kind {
                                            EntityKind::Mob { mob_type: mk_t, health: th, .. } => (th, is_undead_mob(mk_t)),
                                            _ => (20.0, false),
                                        };
                                        let (t_slow, t_pois, t_weak) = entity_meta
                                            .get(&tid)
                                            .map(|m| (m.slowness_ticks > 0, m.poison_ticks > 0, m.weakness_ticks > 0))
                                            .unwrap_or((false, false, false));
                                        let pot_kind = if dist >= 8.0 && !t_slow {
                                            "slowness"
                                        } else if t_hp >= 8.0 && !t_pois && !t_undead {
                                            "poison"
                                        } else if dist <= 3.0 && !t_weak {
                                            "weakness"
                                        } else {
                                            "harming"
                                        };
                                        let pid = *next_entity_id;
                                        *next_entity_id += 1;
                                        newly_spawned.push(Entity {
                                            id: pid,
                                            pos: [eye_w[0] + (dx / dist) * 0.4, eye_w[1], eye_w[2] + (dz / dist) * 0.4],
                                            vel: [(dx / dist) * 0.75, (dy / dist) * 0.75 + 0.15, (dz / dist) * 0.75],
                                            kind: EntityKind::Projectile { kind: ProjectileKind::SplashPotion, stuck: false },
                                            age: 0,
                                            on_ground: false,
                                            alive: true,
                                        });
                                        entity_meta.entry(pid).or_default().potion_effect = Some(pot_kind.into());
                                        ai_timer = 60;
                                        fired_bow = true;
                                    }
                                }
                                if !fired_bow {
                                    let mut best_dir: Option<[f64; 2]> = None;
                                    let mut best_d2 = 256.0_f64;
                                    for j in 0..orig_len {
                                        if j != i && entities[j].alive && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. }) {
                                            let dx = entities[j].pos[0] - entities[i].pos[0];
                                            let dz = entities[j].pos[2] - entities[i].pos[2];
                                            let d2 = dx * dx + dz * dz;
                                            if d2 < best_d2 {
                                                best_d2 = d2;
                                                best_dir = Some([dx, dz]);
                                            }
                                        }
                                    }
                                    if let Some([dx, dz]) = best_dir {
                                        let d = (dx * dx + dz * dz).sqrt();
                                        if d > 0.5 {
                                            entities[i].vel[0] += (dx / d) * 0.12;
                                            entities[i].vel[2] += (dz / d) * 0.12;
                                        }
                                    }
                                }
                            }
                        }
                        // Fox Sweet Berry Bush harvester (Java 1.14+: seeks age >= 2 within 8 blocks, harvests to age 1 with 0 dmg!)
                        MobKind::Fox if rules.has_bubble_columns => {
                            ai_timer = 10;
                            let mut best_bush: Option<(Pos, u8, f64)> = None;
                            for (&bp, blk) in blocks.iter() {
                                if let Block::Custom { id, props, .. } = blk {
                                    if id == "sweet_berry_bush" {
                                        let age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                        if age >= 2
                                            && (bp.x - feet_bp.x).abs() <= 8
                                            && (bp.y - feet_bp.y).abs() <= 2
                                            && (bp.z - feet_bp.z).abs() <= 8
                                        {
                                            let dx = (bp.x as f64 + 0.5) - entities[i].pos[0];
                                            let dz = (bp.z as f64 + 0.5) - entities[i].pos[2];
                                            let d2 = dx * dx + dz * dz;
                                            if best_bush.map_or(true, |(_, _, bd)| d2 < bd) {
                                                best_bush = Some((bp, age, d2));
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some((bp, age, d2)) = best_bush {
                                if d2 <= 3.24 {
                                    note_dirty_opt(&mut dirty_orig, blocks, bp);
                                    if let Some(Block::Custom { props, .. }) = blocks.get_mut(&bp) {
                                        props.insert("age".into(), "1".into());
                                    }
                                    changed.push(bp);
                                    vibrations.push((bp, VIB_BLOCK_CHANGE));
                                    let bid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: bid,
                                        pos: [bp.x as f64 + 0.5, bp.y as f64 + 0.35, bp.z as f64 + 0.5],
                                        vel: [0.0, 0.08, 0.0],
                                        kind: EntityKind::Item {
                                            name: "sweet_berries".into(),
                                            count: if age >= 3 { 2 } else { 1 },
                                        },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                } else {
                                    let dx = (bp.x as f64 + 0.5) - entities[i].pos[0];
                                    let dz = (bp.z as f64 + 0.5) - entities[i].pos[2];
                                    let d = d2.sqrt().max(0.1);
                                    entities[i].vel[0] += (dx / d) * 0.16;
                                    entities[i].vel[2] += (dz / d) * 0.16;
                                }
                            }
                        }
                        // SnowGolem lays snow trail in cool biomes/Overworld/End AND throws Snowballs at nearest hostile mob within 10 blocks!
                        MobKind::SnowGolem => {
                            ai_timer = 20;
                            if env.dimension != Dimension::Nether && entities[i].on_ground && health > 0.0 {
                                for &(ox, oz) in &[(-0.25_f64, -0.25_f64), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                                    let sp = Pos::new(
                                        (entities[i].pos[0] + ox).floor() as i32,
                                        entities[i].pos[1].floor() as i32,
                                        (entities[i].pos[2] + oz).floor() as i32,
                                    );
                                    if get_block(blocks, sp).is_air()
                                        && get_block(blocks, sp.offset(Dir::Down)).has_sturdy_top_in(rules)
                                    {
                                        note_dirty_opt(&mut dirty_orig, blocks, sp);
                                        let mut sp_props = BTreeMap::new();
                                        sp_props.insert("layers".into(), "1".into());
                                        blocks.insert(sp, Block::custom("snow", sp_props));
                                        changed.push(sp);
                                    }
                                }
                            }
                            let mut tgt: Option<[f64; 3]> = None;
                            let mut best_d2 = 100.0_f64;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive {
                                    if let EntityKind::Mob { mob_type: mk2, .. } = entities[j].kind {
                                        if matches!(
                                            mk2,
                                            MobKind::Zombie | MobKind::Skeleton | MobKind::Stray | MobKind::Creeper
                                                | MobKind::Spider | MobKind::Blaze | MobKind::WitherSkeleton | MobKind::Slime | MobKind::Witch
                                        ) {
                                            let dx = entities[j].pos[0] - entities[i].pos[0];
                                            let dy = (entities[j].pos[1] + 0.8) - (entities[i].pos[1] + 1.4);
                                            let dz = entities[j].pos[2] - entities[i].pos[2];
                                            let d2 = dx * dx + dy * dy + dz * dz;
                                            if d2 < best_d2 {
                                                best_d2 = d2;
                                                tgt = Some([dx, dy, dz]);
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some([dx, dy, dz]) = tgt {
                                let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
                                let sid = *next_entity_id;
                                *next_entity_id += 1;
                                newly_spawned.push(Entity {
                                    id: sid,
                                    pos: [entities[i].pos[0], entities[i].pos[1] + 1.4, entities[i].pos[2]],
                                    vel: [(dx / d) * 0.8, (dy / d) * 0.8, (dz / d) * 0.8],
                                    kind: EntityKind::Projectile {
                                        kind: ProjectileKind::Snowball,
                                        stuck: false,
                                    },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                            }
                        }
                        // Iron Golem melee attack + upward fling (+0.4 vy) against nearby non-Creeper hostile mobs!
                        MobKind::IronGolem => {
                            ai_timer = 12;
                            let mut tgt: Option<usize> = None;
                            let mut best_d2 = 4.84_f64; // 2.2 blocks reach
                            for j in 0..orig_len {
                                if j == i || !entities[j].alive {
                                    continue;
                                }
                                if let EntityKind::Mob { mob_type: mk2, .. } = entities[j].kind {
                                    if matches!(
                                        mk2,
                                        MobKind::Zombie
                                            | MobKind::Drowned
                                            | MobKind::Skeleton
                                            | MobKind::Stray
                                            | MobKind::WitherSkeleton
                                            | MobKind::Spider
                                            | MobKind::Witch
                                            | MobKind::Slime
                                            | MobKind::MagmaCube
                                            | MobKind::Enderman
                                            | MobKind::Blaze
                                            | MobKind::Hoglin
                                            | MobKind::Zoglin
                                            | MobKind::Silverfish
                                            | MobKind::Endermite
                                            | MobKind::Breeze
                                            | MobKind::ZombieVillager
                                            | MobKind::Pillager
                                            | MobKind::Vindicator
                                            | MobKind::Evoker
                                            | MobKind::Ravager
                                            | MobKind::Vex
                                            | MobKind::Wither
                                    ) {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dy = entities[j].pos[1] - entities[i].pos[1];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dy * dy + dz * dz;
                                        if d2 < best_d2 {
                                            best_d2 = d2;
                                            tgt = Some(j);
                                        }
                                    }
                                }
                            }
                            if let Some(j) = tgt {
                                if let EntityKind::Mob { health: ref mut h2, hurt_cooldown: ref mut hc2, .. } = &mut entities[j].kind {
                                    if *hc2 == 0 {
                                        *h2 -= 15.0;
                                        *hc2 = 10;
                                        entities[j].vel[1] = 0.4;
                                        entities[j].on_ground = false;
                                        external_damaged_mobs.push(entities[j].id);
                                    }
                                }
                            }
                        }
                        // Villager Panic Iron Golem Summoning (3+ Villagers + visible threat within 8 + 3+ beds + 0 golems in ±16 -> 600 GT cooldown!)
                        // Also supports vanilla gossip summoning (5+ Villagers + 5+ beds without threat)!
                        MobKind::Villager => {
                            let has_threat = (0..orig_len).any(|j| {
                                if j == i || !entities[j].alive {
                                    return false;
                                }
                                // Exact vanilla Java: Witches do NOT panic Villagers (Zombie, Drowned, Zoglin, Husk, Pillager, Vindicator, Evoker, Ravager, Vex)!
                                if !matches!(
                                    entities[j].kind,
                                    EntityKind::Mob {
                                        mob_type: MobKind::Zombie
                                            | MobKind::ZombieVillager
                                            | MobKind::Drowned
                                            | MobKind::Zoglin
                                            | MobKind::Pillager
                                            | MobKind::Vindicator
                                            | MobKind::Evoker
                                            | MobKind::Ravager
                                            | MobKind::Vex,
                                        ..
                                    }
                                ) {
                                    return false;
                                }
                                let dx = entities[j].pos[0] - entities[i].pos[0];
                                let dy = entities[j].pos[1] - entities[i].pos[1];
                                let dz = entities[j].pos[2] - entities[i].pos[2];
                                if dx * dx + dy * dy + dz * dz > 64.0 {
                                    return false;
                                }
                                // Vanilla line-of-sight eye check (opaque wall between Villager & Threat blocks panic; Glass is transparent!)
                                let eye0 = [entities[i].pos[0], entities[i].pos[1] + 1.62, entities[i].pos[2]];
                                let eye1 = [entities[j].pos[0], entities[j].pos[1] + 1.62, entities[j].pos[2]];
                                for step in 1..8 {
                                    let f = (step as f64) / 8.0;
                                    let sx = (eye0[0] + (eye1[0] - eye0[0]) * f).floor() as i32;
                                    let sy = (eye0[1] + (eye1[1] - eye0[1]) * f).floor() as i32;
                                    let sz = (eye0[2] + (eye1[2] - eye0[2]) * f).floor() as i32;
                                    let b = get_block(blocks, Pos::new(sx, sy, sz));
                                    if b.is_suffocating() {
                                        return false;
                                    }
                                }
                                true
                            });
                            let villager_cnt = (0..orig_len)
                                .filter(|&j| {
                                    entities[j].alive
                                        && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })
                                        && (entities[j].pos[0] - entities[i].pos[0]).powi(2)
                                            + (entities[j].pos[1] - entities[i].pos[1]).powi(2)
                                            + (entities[j].pos[2] - entities[i].pos[2]).powi(2)
                                            <= 100.0
                                })
                                .count();
                            let has_golem = (0..orig_len).any(|j| {
                                entities[j].alive
                                    && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. })
                                    && (entities[j].pos[0] - entities[i].pos[0]).abs() <= 16.0
                                    && (entities[j].pos[1] - entities[i].pos[1]).abs() <= 16.0
                                    && (entities[j].pos[2] - entities[i].pos[2]).abs() <= 16.0
                            }) || newly_spawned.iter().any(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. }));
                            if has_golem {
                                entity_meta.entry(mob_id).or_default().last_golem_seen_gt = gt;
                            }
                            let golem_seen_recently = entity_meta
                                .get(&mob_id)
                                .map(|m| m.last_golem_seen_gt > 0 && gt.saturating_sub(m.last_golem_seen_gt) < 600)
                                .unwrap_or(false);
                            let bed_cnt = blocks
                                .iter()
                                .filter(|(&bp, blk)| {
                                    matches!(blk, Block::Custom { id, props, .. } if id.ends_with("_bed") && props.get("part").map(String::as_str) != Some("foot"))
                                        && (bp.x - feet_bp.x).abs() <= 16
                                        && (bp.y - feet_bp.y).abs() <= 8
                                        && (bp.z - feet_bp.z).abs() <= 16
                                })
                                .count();
                            // Wave 19 Gap #8: Valid breeding beds require 2 air/non-collidable blocks above the bed head!
                            let valid_breed_bed_cnt = blocks
                                .iter()
                                .filter(|(&bp, blk)| {
                                    matches!(blk, Block::Custom { id, props, .. } if id.ends_with("_bed") && props.get("part").map(String::as_str) != Some("foot"))
                                        && (bp.x - feet_bp.x).abs() <= 16
                                        && (bp.y - feet_bp.y).abs() <= 8
                                        && (bp.z - feet_bp.z).abs() <= 16
                                        && !get_block(blocks, bp.offset(Dir::Up)).is_collidable()
                                        && !get_block(blocks, bp.add(0, 2, 0)).is_collidable()
                                })
                                .count();
                            // Wave 19 Gap #8: Java `last_slept_gt <= 24000` & 600-GT golem-seen vs Bedrock (>=10 villagers, >=20 beds, >=75% worked)!
                            let slept_villager_cnt = (0..orig_len)
                                .filter(|&j| {
                                    entities[j].alive
                                        && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })
                                        && (entities[j].pos[0] - entities[i].pos[0]).powi(2)
                                            + (entities[j].pos[1] - entities[i].pos[1]).powi(2)
                                            + (entities[j].pos[2] - entities[i].pos[2]).powi(2)
                                            <= 100.0
                                        && {
                                            let ls = entity_meta.get(&entities[j].id).map(|m| m.last_slept_gt).unwrap_or(0);
                                            gt.saturating_sub(ls) <= 24_000
                                        }
                                })
                                .count();
                            let can_summon_golem = if rules.bedrock_iron_golem_rules {
                                let worked_cnt = (0..orig_len)
                                    .filter(|&j| {
                                        entities[j].alive
                                            && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })
                                            && entity_meta.get(&entities[j].id).and_then(|m| m.workstation_pos).is_some()
                                    })
                                    .count();
                                villager_cnt >= 10 && bed_cnt >= 20 && worked_cnt * 4 >= villager_cnt * 3
                            } else {
                                (has_threat && slept_villager_cnt >= 3 && bed_cnt >= 3)
                                    || (slept_villager_cnt >= 5 && bed_cnt >= 5)
                            };
                            if can_summon_golem && !has_golem && !golem_seen_recently {
                                'golem_spawn: for dy in (0..=6).chain((-6..0).rev()) {
                                    for dx in -8..=8 {
                                        for dz in -8..=8 {
                                            let cand = feet_bp.add(dx, dy, dz);
                                            let floor = get_block(blocks, cand.offset(Dir::Down));
                                            if !is_spawnable_surface(floor) {
                                                continue;
                                            }
                                            // Exact vanilla Iron Golem 1.4x2.7x1.4 bounding-box clearance check!
                                            let gx0 = cand.x as f64 + 0.5 - 0.7;
                                            let gx1 = cand.x as f64 + 0.5 + 0.7;
                                            let gy0 = cand.y as f64;
                                            let gy1 = cand.y as f64 + 2.7;
                                            let gz0 = cand.z as f64 + 0.5 - 0.7;
                                            let gz1 = cand.z as f64 + 0.5 + 0.7;
                                            let mut golem_clear = true;
                                            'gc: for oy in 0..=2 {
                                                for ox in -1..=1 {
                                                    for oz in -1..=1 {
                                                        let cp = cand.add(ox, oy, oz);
                                                        let cblk = get_block(blocks, cp);
                                                        if matches!(cblk, Block::Fluid { kind: FluidKind::Lava, .. })
                                                            || matches!(cblk, Block::Custom { id, .. } if id == "lava")
                                                        {
                                                            golem_clear = false;
                                                            break 'gc;
                                                        }
                                                        if let Some((bmin, bmax)) = cblk.collision_aabb_in(blocks, cp) {
                                                            let wx0 = cp.x as f64 + bmin[0];
                                                            let wx1 = cp.x as f64 + bmax[0];
                                                            let wy0 = cp.y as f64 + bmin[1];
                                                            let wy1 = cp.y as f64 + bmax[1];
                                                            let wz0 = cp.z as f64 + bmin[2];
                                                            let wz1 = cp.z as f64 + bmax[2];
                                                            if gx1 > wx0 + 1e-4
                                                                && gx0 < wx1 - 1e-4
                                                                && gy1 > wy0 + 1e-4
                                                                && gy0 < wy1 - 1e-4
                                                                && gz1 > wz0 + 1e-4
                                                                && gz0 < wz1 - 1e-4
                                                            {
                                                                golem_clear = false;
                                                                break 'gc;
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            if golem_clear {
                                                let gid = *next_entity_id;
                                                *next_entity_id += 1;
                                                newly_spawned.push(Entity::new_mob(
                                                    gid,
                                                    [cand.x as f64 + 0.5, cand.y as f64 + 0.02, cand.z as f64 + 0.5],
                                                    [0.0, 0.0, 0.0],
                                                    MobKind::IronGolem,
                                                ));
                                                break 'golem_spawn;
                                            }
                                        }
                                    }
                                }
                                ai_timer = 600;
                                // Sync 600-GT cooldown across nearby villagers so 3 villagers don't triple-spawn
                                for j in 0..orig_len {
                                    if j != i && entities[j].alive {
                                        if let EntityKind::Mob {
                                            mob_type: MobKind::Villager,
                                            ai_timer: ref mut t2,
                                            ..
                                        } = &mut entities[j].kind
                                        {
                                            *t2 = (*t2).max(600);
                                        }
                                    }
                                }
                            } else {
                                ai_timer = 20;
                            }
                            if !baby {
                                // Wave 16: Villager 13-Workstation POI Claiming, Unlocked Loss, & 2/day Work-Hours Restocking!
                                {
                                    let (cur_ws, cur_prof, total_tr) = entity_meta
                                        .get(&mob_id)
                                        .map(|m| (m.workstation_pos, m.villager_profession.clone(), m.total_trades))
                                        .unwrap_or((None, None, 0));
                                    let ws_still_valid = cur_ws
                                        .and_then(|wp| workstation_profession(get_block(blocks, wp)))
                                        .map(|p| cur_prof.as_deref().map(|cp| cp == p).unwrap_or(true))
                                        .unwrap_or(false);
                                    if cur_ws.is_some() && !ws_still_valid {
                                        let m = entity_meta.entry(mob_id).or_default();
                                        m.workstation_pos = None;
                                        if total_tr == 0 {
                                            m.villager_profession = None;
                                        }
                                    }
                                    let need_ws = entity_meta
                                        .get(&mob_id)
                                        .map(|m| m.workstation_pos.is_none())
                                        .unwrap_or(true);
                                    if need_ws {
                                        let want_prof = entity_meta
                                            .get(&mob_id)
                                            .and_then(|m| m.villager_profession.clone());
                                        let mut claimed: Vec<Pos> = Vec::new();
                                        for j in 0..orig_len {
                                            if j != i && entities[j].alive {
                                                if let Some(wp) = entity_meta.get(&entities[j].id).and_then(|m| m.workstation_pos) {
                                                    claimed.push(wp);
                                                }
                                            }
                                        }
                                        let mut found_ws: Option<(Pos, &'static str)> = None;
                                        for (&bp, blk) in blocks.iter() {
                                            if (bp.x - feet_bp.x).abs() <= 8
                                                && (bp.y - feet_bp.y).abs() <= 3
                                                && (bp.z - feet_bp.z).abs() <= 8
                                                && !claimed.contains(&bp)
                                            {
                                                if let Some(prof) = workstation_profession(blk) {
                                                    if want_prof.as_deref().map(|wp| wp == prof).unwrap_or(true) {
                                                        found_ws = Some((bp, prof));
                                                        break;
                                                    }
                                                }
                                            }
                                        }
                                        if let Some((wp, prof)) = found_ws {
                                            let m = entity_meta.entry(mob_id).or_default();
                                            m.workstation_pos = Some(wp);
                                            if m.villager_profession.is_none() {
                                                m.villager_profession = Some(prof.into());
                                            }
                                        }
                                    }
                                    // Overworld work-hours (2000..=9000) workstation restock (max 2/day!)
                                    if env.dimension == Dimension::Overworld {
                                        let tod = env.time_of_day % 24000;
                                        let cur_day = ((gt / 24000) + 1) as u32;
                                        if let Some(m) = entity_meta.get_mut(&mob_id) {
                                            if m.last_restock_day != cur_day {
                                                m.restocks_today = 0;
                                                m.last_restock_day = cur_day;
                                            }
                                            if (2000..=9000).contains(&tod) && m.restocks_today < 2 && m.trade_uses > 0 {
                                                if let Some(wp) = m.workstation_pos {
                                                    if (wp.x - feet_bp.x).abs() <= 2
                                                        && (wp.y - feet_bp.y).abs() <= 2
                                                        && (wp.z - feet_bp.z).abs() <= 2
                                                    {
                                                        let max_u = (m.max_trade_uses as i32).max(1);
                                                        m.trade_demand = ((m.trade_demand as i32) + (m.trade_uses as i32) * 2 - max_u)
                                                            .clamp(0, i16::MAX as i32) as i16;
                                                        m.trade_uses = 0;
                                                        m.restocks_today += 1;
                                                        vibrations.push((wp, VIB_BLOCK_CHANGE));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                let is_night = env.dimension == Dimension::Overworld && env.time_of_day >= 12000 && env.time_of_day < 23999;
                                if is_night {
                                    let mut sleep_bed: Option<Pos> = None;
                                    for (&bp, blk) in blocks.iter() {
                                        if matches!(blk, Block::Custom { id, props, .. } if id.ends_with("_bed") && props.get("part").map(String::as_str) != Some("foot") && props.get("occupied").map(String::as_str) != Some("true"))
                                            && (bp.x - feet_bp.x).abs() <= 6
                                            && (bp.y - feet_bp.y).abs() <= 2
                                            && (bp.z - feet_bp.z).abs() <= 6
                                        {
                                            sleep_bed = Some(bp);
                                            break;
                                        }
                                    }
                                    if let Some(bp) = sleep_bed {
                                        note_dirty_opt(&mut dirty_orig, blocks, bp);
                                        if let Some(Block::Custom { props, .. }) = blocks.get_mut(&bp) {
                                            props.insert("occupied".into(), "true".into());
                                            changed.push(bp);
                                        }
                                        entity_meta.entry(mob_id).or_default().last_slept_gt = gt;
                                    }
                                }
                                for j in 0..orig_len {
                                    if !entities[j].alive { continue; }
                                    let food_pts = match &entities[j].kind {
                                        EntityKind::Item { name, count } if *count > 0 => match name.as_str() {
                                            "bread" => 4u16,
                                            "carrot" | "potato" | "beetroot" => 1u16,
                                            _ => 0,
                                        },
                                        _ => 0,
                                    };
                                    if food_pts > 0 {
                                        let d2 = (entities[j].pos[0] - entities[i].pos[0]).powi(2)
                                            + (entities[j].pos[1] - entities[i].pos[1]).powi(2)
                                            + (entities[j].pos[2] - entities[i].pos[2]).powi(2);
                                        if d2 <= 9.0 {
                                            let take = match &mut entities[j].kind {
                                                EntityKind::Item { count, .. } => {
                                                    let t = (*count).min(3);
                                                    *count -= t;
                                                    if *count == 0 { entities[j].alive = false; }
                                                    t
                                                }
                                                _ => 0,
                                            };
                                            if take > 0 {
                                                let m = entity_meta.entry(mob_id).or_default();
                                                m.villager_food = m.villager_food.saturating_add(take * food_pts);
                                            }
                                        }
                                    }
                                }
                                let my_food = entity_meta.get(&mob_id).map(|m| m.villager_food).unwrap_or(0);
                                // Wave 19 Gap #8: Surplus food tossing (>= 24 food pts -> toss 3 bread to hungry villager within 8 blocks!)
                                if my_food >= 24 {
                                    let mut needy: Option<(usize, f64)> = None;
                                    for j in 0..orig_len {
                                        if j == i || !entities[j].alive { continue; }
                                        if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager, baby: false, .. }) {
                                            let jf = entity_meta.get(&entities[j].id).map(|m| m.villager_food).unwrap_or(0);
                                            if jf < 12 {
                                                let dx = entities[j].pos[0] - entities[i].pos[0];
                                                let dz = entities[j].pos[2] - entities[i].pos[2];
                                                let d2 = dx * dx + dz * dz;
                                                if d2 <= 64.0 && needy.map_or(true, |(_, bd)| d2 < bd) {
                                                    needy = Some((j, d2));
                                                }
                                            }
                                        }
                                    }
                                    if let Some((j, d2)) = needy {
                                        let d = d2.sqrt().max(0.2);
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        entity_meta.entry(mob_id).or_default().villager_food -= 12;
                                        let fid = *next_entity_id;
                                        *next_entity_id += 1;
                                        newly_spawned.push(Entity {
                                            id: fid,
                                            pos: [entities[i].pos[0] + (dx / d) * 0.4, entities[i].pos[1] + 1.2, entities[i].pos[2] + (dz / d) * 0.4],
                                            vel: [(dx / d) * 0.25, 0.12, (dz / d) * 0.25],
                                            kind: EntityKind::Item { name: "bread".into(), count: 3 },
                                            age: 0,
                                            on_ground: false,
                                            alive: true,
                                        });
                                    }
                                }
                                let my_food = entity_meta.get(&mob_id).map(|m| m.villager_food).unwrap_or(0);
                                let my_breed_cd = entity_meta.get(&mob_id).map(|m| m.breed_cooldown).unwrap_or(0);
                                let already_has_baby = newly_spawned.iter().any(|e| {
                                    matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Villager, baby: true, .. })
                                });
                                if my_food >= 12 && my_breed_cd == 0 && valid_breed_bed_cnt > villager_cnt && !already_has_baby {
                                    let mut mate_id: Option<u32> = None;
                                    for j in 0..orig_len {
                                        if j == i || !entities[j].alive { continue; }
                                        if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager, baby: false, .. }) {
                                            let d2 = (entities[j].pos[0] - entities[i].pos[0]).powi(2)
                                                + (entities[j].pos[2] - entities[i].pos[2]).powi(2);
                                            let mate_ok = entity_meta
                                                .get(&entities[j].id)
                                                .map(|m| m.villager_food >= 12 && m.breed_cooldown == 0)
                                                .unwrap_or(false);
                                            if d2 <= 36.0 && mate_ok {
                                                mate_id = Some(entities[j].id);
                                                break;
                                            }
                                        }
                                    }
                                    if let Some(mid) = mate_id {
                                        let bcd = if env.random_tick_speed >= 4096 { 60 } else { 6000 };
                                        {
                                            let m0 = entity_meta.entry(mob_id).or_default();
                                            m0.villager_food -= 12;
                                            m0.breed_cooldown = bcd;
                                        }
                                        {
                                            let m1 = entity_meta.entry(mid).or_default();
                                            m1.villager_food -= 12;
                                            m1.breed_cooldown = bcd;
                                        }
                                        *meta_flags |= EM_HAS_STATUS;
                                        let bid = *next_entity_id;
                                        *next_entity_id += 1;
                                        let mut baby_vil = Entity::new_mob(bid, entities[i].pos, [0.0, 0.05, 0.0], MobKind::Villager);
                                        if let EntityKind::Mob { baby: ref mut b, .. } = &mut baby_vil.kind {
                                            *b = true;
                                        }
                                        newly_spawned.push(baby_vil);
                                    }
                                }
                            }
                        }
                        // Piglin Soul-Block Repellent Flee (8 blocks) + Adult 120-GT Gold Ingot Bartering!
                        MobKind::Piglin => {
                            ai_timer = 4;
                            let mut soul_flee: Option<[f64; 2]> = None;
                            if rules.has_respawn_anchor {
                                let mut best_s2 = 64.0_f64;
                                for (&sp, sb) in blocks.iter() {
                                    let is_repellent = matches!(
                                        sb,
                                        Block::Custom { id, props, .. }
                                            if matches!(
                                                id.as_str(),
                                                "soul_fire" | "soul_torch" | "soul_wall_torch" | "soul_lantern"
                                            ) || (id == "soul_campfire"
                                                && props.get("lit").map(String::as_str) != Some("false"))
                                    );
                                    if is_repellent {
                                        let dx = entities[i].pos[0] - (sp.x as f64 + 0.5);
                                        let dz = entities[i].pos[2] - (sp.z as f64 + 0.5);
                                        let d2 = dx * dx + dz * dz;
                                        if d2 < best_s2 && d2 > 1e-6 {
                                            best_s2 = d2;
                                            soul_flee = Some([dx, dz]);
                                        }
                                    }
                                }
                            }
                            if let Some([rx, rz]) = soul_flee {
                                let d = (rx * rx + rz * rz).sqrt();
                                entities[i].vel[0] += (rx / d) * 0.18;
                                entities[i].vel[2] += (rz / d) * 0.18;
                            } else if !baby {
                                let cur_bt = entity_meta.get(&mob_id).map(|m| m.barter_timer).unwrap_or(0);
                                if cur_bt == 0 {
                                    let mut walk_to: Option<[f64; 2]> = None;
                                    for j in 0..orig_len {
                                        if j == i || !entities[j].alive {
                                            continue;
                                        }
                                        let is_gold = matches!(
                                            &entities[j].kind,
                                            EntityKind::Item { name, count } if name == "gold_ingot" && *count > 0
                                        );
                                        if !is_gold {
                                            continue;
                                        }
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dy = entities[j].pos[1] - entities[i].pos[1];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dy * dy + dz * dz;
                                        if d2 <= 3.0625 {
                                            if let EntityKind::Item { count, .. } = &mut entities[j].kind {
                                                *count -= 1;
                                                if *count == 0 {
                                                    entities[j].alive = false;
                                                }
                                            }
                                            let meta = entity_meta.entry(mob_id).or_default();
                                            meta.barter_timer = 120;
                                            walk_to = None;
                                            break;
                                        } else if d2 <= 64.0 && walk_to.is_none() {
                                            walk_to = Some([dx, dz]);
                                        }
                                    }
                                    if let Some([dx, dz]) = walk_to {
                                        let d = (dx * dx + dz * dz).sqrt().max(0.1);
                                        entities[i].vel[0] += (dx / d) * 0.12;
                                        entities[i].vel[2] += (dz / d) * 0.12;
                                    } else {
                                        // Wave 17 Gap #8: Piglin gold-armor neutrality & provoked aggro!
                                        let angry = entity_meta.get(&mob_id).map(|m| m.piglin_angry_ticks > 0).unwrap_or(false);
                                        if let Some(pp) = env.player_pos {
                                            let dx = pp[0] - entities[i].pos[0];
                                            let dy = pp[1] - entities[i].pos[1];
                                            let dz = pp[2] - entities[i].pos[2];
                                            let d2 = dx * dx + dy * dy + dz * dz;
                                            if d2 <= 256.0 {
                                                if !env.player_gold_armor && !angry {
                                                    entity_meta.entry(mob_id).or_default().piglin_angry_ticks = 600;
                                                    *meta_flags |= EM_HAS_STATUS;
                                                }
                                                if angry || !env.player_gold_armor {
                                                    let d = (dx * dx + dz * dz).sqrt().max(0.1);
                                                    if d > 0.6 {
                                                        entities[i].vel[0] += (dx / d) * 0.14;
                                                        entities[i].vel[2] += (dz / d) * 0.14;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        // Wave 17 Gap #8: PiglinBrute (50 HP, ignores soul blocks, gold armor & bartering; attacks nearby foes!)
                        MobKind::PiglinBrute => {
                            ai_timer = 4;
                            let mut best_foe: Option<(usize, f64)> = None;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive {
                                    if matches!(
                                        entities[j].kind,
                                        EntityKind::Mob {
                                            mob_type: MobKind::IronGolem | MobKind::Villager | MobKind::WitherSkeleton,
                                            ..
                                        }
                                    ) {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dy = entities[j].pos[1] - entities[i].pos[1];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dy * dy + dz * dz;
                                        if d2 <= 256.0 && best_foe.map_or(true, |(_, bd)| d2 < bd) {
                                            best_foe = Some((j, d2));
                                        }
                                    }
                                }
                            }
                            if let Some((j, d2)) = best_foe {
                                if d2 <= 4.0 {
                                    let dmg = if env.is_hard() { 13.0 } else { 7.0 };
                                    if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                        if *thc == 0 {
                                            *th -= dmg;
                                            *thc = 10;
                                            external_damaged_mobs.push(entities[j].id);
                                        }
                                    }
                                } else {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let d = (dx * dx + dz * dz).sqrt().max(0.1);
                                    entities[i].vel[0] += (dx / d) * 0.16;
                                    entities[i].vel[2] += (dz / d) * 0.16;
                                }
                            }
                        }
                        // Wave 17 Gap #4: Silverfish Stone Burrowing (`SilverfishMergeWithStoneGoal`)!
                        MobKind::Silverfish => {
                            ai_timer = 20;
                            let calling = entity_meta.get(&mob_id).map(|m| m.silverfish_call_ticks > 0).unwrap_or(false);
                            if hurt_cooldown == 0
                                && !calling
                                && (env.random_tick_speed >= 4096 || (splitmix64(&mut phys_rng) % 10) == 0)
                            {
                                let dirs = [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Down];
                                let start_idx = crate::detmath::pick(splitmix64(&mut phys_rng), dirs.len());
                                for off in 0..dirs.len() {
                                    let tp = feet_bp.offset(dirs[(start_idx + off) % dirs.len()]);
                                    if let Some(inf_id) = uninfested_to_infested(get_block(blocks, tp)) {
                                        note_dirty_opt(&mut dirty_orig, blocks, tp);
                                        blocks.insert(tp, Block::custom(inf_id, BTreeMap::new()));
                                        changed.push(tp);
                                        vibrations.push((tp, VIB_BLOCK_CHANGE));
                                        entities[i].alive = false;
                                        break;
                                    }
                                }
                            }
                        }
                        // Wave 17 Gap #10: Ghast 4x4 flying LargeFireball launcher (every 60 GT, 64-block range)!
                        MobKind::Ghast => {
                            ai_timer = 60;
                            let eye_g = [entities[i].pos[0], entities[i].pos[1] + 2.0, entities[i].pos[2]];
                            let mut tgt: Option<[f64; 3]> = None;
                            let mut best_d2 = 4096.0_f64;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive {
                                    if matches!(entities[j].kind, EntityKind::Mob { mob_type: mk2, .. } if mk2 != MobKind::Ghast) {
                                        let tp = [entities[j].pos[0], entities[j].pos[1] + 1.0, entities[j].pos[2]];
                                        let dx = tp[0] - eye_g[0];
                                        let dy = tp[1] - eye_g[1];
                                        let dz = tp[2] - eye_g[2];
                                        let d2 = dx * dx + dy * dy + dz * dz;
                                        if d2 < best_d2 && d2 > 4.0 && has_blast_los(blocks, eye_g, tp) {
                                            best_d2 = d2;
                                            tgt = Some([dx, dy, dz]);
                                        }
                                    }
                                }
                            }
                            if tgt.is_none() {
                                if let Some(pp) = env.player_pos {
                                    let tp = [pp[0], pp[1] + 1.0, pp[2]];
                                    let dx = tp[0] - eye_g[0];
                                    let dy = tp[1] - eye_g[1];
                                    let dz = tp[2] - eye_g[2];
                                    let d2 = dx * dx + dy * dy + dz * dz;
                                    if d2 <= 4096.0 && d2 > 4.0 && has_blast_los(blocks, eye_g, tp) {
                                        tgt = Some([dx, dy, dz]);
                                    }
                                }
                            }
                            if let Some([dx, dy, dz]) = tgt {
                                let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
                                let fid = *next_entity_id;
                                *next_entity_id += 1;
                                newly_spawned.push(Entity {
                                    id: fid,
                                    pos: [
                                        eye_g[0] + (dx / d) * 2.4,
                                        eye_g[1] + (dy / d) * 0.5,
                                        eye_g[2] + (dz / d) * 2.4,
                                    ],
                                    vel: [(dx / d) * 0.5, (dy / d) * 0.5, (dz / d) * 0.5],
                                    kind: EntityKind::Projectile {
                                        kind: ProjectileKind::LargeFireball,
                                        stuck: false,
                                    },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                                entity_meta.entry(fid).or_default().fireball_source_id = Some(mob_id);
                            }
                        }
                        // Wave 17 Gap #10: Phantom 16-block Cat-flee (distinct from Creeper's 6-block Cat-flee)!
                        MobKind::Phantom => {
                            ai_timer = 3;
                            let mut flee: Option<[f64; 2]> = None;
                            let mut best_d2 = 256.0_f64;
                            for j in 0..orig_len {
                                if j != i
                                    && entities[j].alive
                                    && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Cat, .. })
                                {
                                    let dx = entities[i].pos[0] - entities[j].pos[0];
                                    let dz = entities[i].pos[2] - entities[j].pos[2];
                                    let d2 = dx * dx + dz * dz;
                                    if d2 < best_d2 && d2 > 1e-6 {
                                        best_d2 = d2;
                                        flee = Some([dx, dz]);
                                    }
                                }
                            }
                            if let Some([rx, rz]) = flee {
                                let d = (rx * rx + rz * rz).sqrt();
                                entities[i].vel[0] += (rx / d) * 0.22;
                                entities[i].vel[2] += (rz / d) * 0.22;
                            }
                        }
                        // Vanilla 1.17+ Shulker: peek state (0 = closed +20 armor & deflects, 100 = open firing ShulkerBullet),
                        // teleport when < 50% HP / support removed / damaged, AND self-duplication when damaged with < 5 nearby Shulkers in ±8!
                        MobKind::Shulker => {
                            ai_timer = 20;
                            let has_support = Dir::ALL
                                .iter()
                                .any(|&d| get_block(blocks, feet_bp.offset(d)).has_sturdy_face());
                            let low_hp = health < max_health * 0.5;
                            let took_hit = hurt_cooldown > 0 && health > 0.0;
                            if !has_support || low_hp || took_hit {
                                let nearby_shulkers = (0..orig_len)
                                    .filter(|&j| {
                                        entities[j].alive
                                            && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Shulker, .. })
                                            && (entities[j].pos[0] - entities[i].pos[0]).abs() <= 8.0
                                            && (entities[j].pos[1] - entities[i].pos[1]).abs() <= 8.0
                                            && (entities[j].pos[2] - entities[i].pos[2]).abs() <= 8.0
                                    })
                                    .count();
                                // Search deterministic nearby teleport destination with a solid face!
                                let mut tele_pos: Option<Pos> = None;
                                'st: for dy in -2..=2 {
                                    for dx in -4..=4 {
                                        for dz in -4..=4 {
                                            if dx == 0 && dy == 0 && dz == 0 {
                                                continue;
                                            }
                                            let cand = feet_bp.add(dx, dy, dz);
                                            if !get_block(blocks, cand).is_air() {
                                                continue;
                                            }
                                            if Dir::ALL.iter().any(|&d| get_block(blocks, cand.offset(d)).has_sturdy_face()) {
                                                tele_pos = Some(cand);
                                                break 'st;
                                            }
                                        }
                                    }
                                }
                                if let Some(tp) = tele_pos {
                                    let old_pos = entities[i].pos;
                                    entities[i].pos = [tp.x as f64 + 0.5, tp.y as f64, tp.z as f64 + 0.5];
                                    // Vanilla 1.17+ Shulker duplication: chance = (5 - nearby_shulkers) / 5 when damaged!
                                    if took_hit && nearby_shulkers < 5 {
                                        let cid = *next_entity_id;
                                        *next_entity_id += 1;
                                        newly_spawned.push(Entity::new_mob(
                                            cid,
                                            old_pos,
                                            [0.0, 0.0, 0.0],
                                            MobKind::Shulker,
                                        ));
                                    }
                                }
                            } else {
                                // Wave 18 Gap #5: Open Shulker (`shulker_peek >= 50`) fires homing ShulkerBullet at target within 16 blocks!
                                let peek = entity_meta.get(&mob_id).map(|m| m.shulker_peek).unwrap_or(0);
                                let explicit_tgt = entity_meta.get(&mob_id).and_then(|m| m.shulker_bullet_target);
                                if peek >= 50 {
                                    let mut fire_tgt: Option<(u32, [f64; 3])> = None;
                                    if let Some(etid) = explicit_tgt {
                                        if let Some(te) = entities.iter().find(|e| e.id == etid && e.alive && e.id != mob_id) {
                                            let dx = te.pos[0] - entities[i].pos[0];
                                            let dy = (te.pos[1] + te.height() * 0.5) - (entities[i].pos[1] + 0.5);
                                            let dz = te.pos[2] - entities[i].pos[2];
                                            if dx * dx + dy * dy + dz * dz <= 256.0 {
                                                fire_tgt = Some((etid, [dx, dy, dz]));
                                            }
                                        }
                                    }
                                    if fire_tgt.is_none() {
                                        let mut best_d2 = 256.0_f64;
                                        for j in 0..orig_len {
                                            if j != i && entities[j].alive {
                                                if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::IronGolem | MobKind::SnowGolem | MobKind::Villager, .. }) {
                                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                                    let dy = (entities[j].pos[1] + entities[j].height() * 0.5) - (entities[i].pos[1] + 0.5);
                                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                                    let d2 = dx * dx + dy * dy + dz * dz;
                                                    if d2 < best_d2 {
                                                        best_d2 = d2;
                                                        fire_tgt = Some((entities[j].id, [dx, dy, dz]));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if let Some((tid, [dx, dy, dz])) = fire_tgt {
                                        let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
                                        let bid = *next_entity_id;
                                        *next_entity_id += 1;
                                        newly_spawned.push(Entity {
                                            id: bid,
                                            pos: [entities[i].pos[0] + (dx / d) * 0.65, entities[i].pos[1] + 0.5, entities[i].pos[2] + (dz / d) * 0.65],
                                            vel: [(dx / d) * 0.15, (dy / d) * 0.15, (dz / d) * 0.15],
                                            kind: EntityKind::Projectile { kind: ProjectileKind::ShulkerBullet, stuck: false },
                                            age: 0,
                                            on_ground: false,
                                            alive: true,
                                        });
                                        let bm = entity_meta.entry(bid).or_default();
                                        bm.fireball_source_id = Some(mob_id);
                                        bm.shulker_bullet_target = Some(tid);
                                        *meta_flags |= EM_HAS_STATUS;
                                        ai_timer = 30;
                                    }
                                }
                            }
                        }
                        MobKind::Creaking => {
                            ai_timer = 4;
                            if let Some(hp) = entity_meta.get(&mob_id).and_then(|m| m.creaking_heart_pos) {
                                let heart_awake = matches!(
                                    get_block(blocks, hp),
                                    Block::Custom { id, props, .. }
                                        if id == "creaking_heart"
                                            && props.get("creaking_heart_state").map(String::as_str) == Some("awake")
                                );
                                if !heart_awake {
                                    entities[i].alive = false;
                                }
                            }
                            if entities[i].alive {
                                if let Some(pp) = env.player_pos {
                                    let eye_p = [pp[0], pp[1] + 1.62, pp[2]];
                                    let eye_c = [entities[i].pos[0], entities[i].pos[1] + 2.3, entities[i].pos[2]];
                                    if has_blast_los(blocks, eye_p, eye_c) {
                                        entities[i].vel[0] = 0.0;
                                        entities[i].vel[2] = 0.0;
                                    }
                                }
                            }
                        }
                        MobKind::Wither => {
                            ai_timer = 10;
                            let invuln = entity_meta.get(&mob_id).map(|m| m.wither_invuln_ticks).unwrap_or(0);
                            if invuln == 0 {
                                let mut shoot_dir: Option<[f64; 3]> = None;
                                let mut best_d2 = 256.0_f64;
                                for j in 0..orig_len {
                                    if j == i || !entities[j].alive { continue; }
                                    if let EntityKind::Mob { mob_type: mk2, .. } = entities[j].kind {
                                        if mk2 != MobKind::Wither && !mk2.is_undead_sun_burn() {
                                            let dx = entities[j].pos[0] - entities[i].pos[0];
                                            let dy = (entities[j].pos[1] + 0.8) - (entities[i].pos[1] + 2.5);
                                            let dz = entities[j].pos[2] - entities[i].pos[2];
                                            let d2 = dx * dx + dy * dy + dz * dz;
                                            if d2 < best_d2 {
                                                best_d2 = d2;
                                                shoot_dir = Some([dx, dy, dz]);
                                            }
                                        }
                                    }
                                }
                                if shoot_dir.is_none() {
                                    let mut best_bd2 = 36.0_f64;
                                    for (&bp, blk) in blocks.iter() {
                                        if matches!(blk, Block::Obsidian)
                                            || matches!(blk, Block::Custom { id, .. } if id == "obsidian")
                                        {
                                            let dx = (bp.x as f64 + 0.5) - entities[i].pos[0];
                                            let dy = (bp.y as f64 + 0.5) - (entities[i].pos[1] + 1.5);
                                            let dz = (bp.z as f64 + 0.5) - entities[i].pos[2];
                                            let d2 = dx * dx + dy * dy + dz * dz;
                                            if d2 > 0.25 && d2 < best_bd2 {
                                                best_bd2 = d2;
                                                shoot_dir = Some([dx, dy, dz]);
                                            }
                                        }
                                    }
                                }
                                if let Some([dx, dy, dz]) = shoot_dir {
                                    let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
                                    let sid = *next_entity_id;
                                    *next_entity_id += 1;
                                    let is_blue = (gt / 10) % 2 == 0;
                                    newly_spawned.push(Entity {
                                        id: sid,
                                        pos: [
                                            entities[i].pos[0] + (dx / d) * 0.7,
                                            entities[i].pos[1] + 1.5,
                                            entities[i].pos[2] + (dz / d) * 0.7,
                                        ],
                                        vel: [(dx / d) * 0.65, (dy / d) * 0.65, (dz / d) * 0.65],
                                        kind: EntityKind::Projectile { kind: ProjectileKind::WitherSkull, stuck: false },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    if is_blue {
                                        entity_meta.entry(sid).or_default().wither_skull_charged = true;
                                    }
                                }
                            }
                        }
                        MobKind::Warden => {
                            ai_timer = 4;
                            let (anger, sonic_cd, sonic_charge, tgt_opt) = entity_meta
                                .get(&mob_id)
                                .map(|m| (m.warden_anger, m.warden_sonic_cd, m.warden_sonic_charge, m.warden_target))
                                .unwrap_or((0, 0, 0, None));
                            if anger >= 80 {
                                let mut best_j: Option<(usize, f64, f64)> = None;
                                for j in 0..orig_len {
                                    if j == i || !entities[j].alive { continue; }
                                    if !matches!(entities[j].kind, EntityKind::Mob { mob_type: mk2, .. } if mk2 != MobKind::Warden) {
                                        continue;
                                    }
                                    if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Creaking, .. })
                                        && entity_meta.get(&entities[j].id).and_then(|m| m.creaking_heart_pos).is_some()
                                    {
                                        continue;
                                    }
                                    let hdist = ((entities[j].pos[0] - entities[i].pos[0]).powi(2)
                                        + (entities[j].pos[2] - entities[i].pos[2]).powi(2))
                                    .sqrt();
                                    let vdist = (entities[j].pos[1] - entities[i].pos[1]).abs();
                                    if hdist <= 15.0 && vdist <= 20.0 {
                                        let pref = if tgt_opt == Some(entities[j].id) { 0.0 } else { hdist };
                                        if best_j.map_or(true, |(_, bp, _)| pref < bp) {
                                            best_j = Some((j, pref, (hdist * hdist + vdist * vdist).sqrt()));
                                        }
                                    }
                                }
                                if let Some((j, _, dist3)) = best_j {
                                    let eye_w = [entities[i].pos[0], entities[i].pos[1] + 2.4, entities[i].pos[2]];
                                    let eye_t = [entities[j].pos[0], entities[j].pos[1] + 1.0, entities[j].pos[2]];
                                    let clear_melee = dist3 <= 2.5 && has_blast_los(blocks, eye_w, eye_t);
                                    if clear_melee {
                                        let mdmg = if env.is_hard() { 45.0 } else { 30.0 };
                                        if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                            if *thc == 0 {
                                                *th -= mdmg;
                                                *thc = 10;
                                                external_damaged_mobs.push(entities[j].id);
                                            }
                                        }
                                    } else if sonic_cd == 0 && sonic_charge == 0 {
                                        entity_meta.entry(mob_id).or_default().warden_sonic_charge = 34;
                                    }
                                }
                            }
                        }
                        MobKind::Evoker => {
                            ai_timer = 10;
                            if rules.has_evoker_and_totem {
                                let (spell_cd, vex_cd, wololo_cd) = entity_meta
                                    .get(&mob_id)
                                    .map(|m| (m.evoker_spell_cd, m.evoker_vex_cd, m.evoker_wololo_cd))
                                    .unwrap_or((0, 0, 0));
                                let mut best_foe: Option<([f64; 3], f64)> = None;
                                for j in 0..orig_len {
                                    if j != i
                                        && entities[j].alive
                                        && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager | MobKind::IronGolem, .. })
                                    {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dz * dz;
                                        if d2 <= 256.0 && best_foe.map_or(true, |(_, bd)| d2 < bd) {
                                            best_foe = Some((entities[j].pos, d2));
                                        }
                                    }
                                }
                                if let Some(pp) = env.player_pos {
                                    if !env.is_peaceful() {
                                        let d2 = (pp[0] - entities[i].pos[0]).powi(2) + (pp[2] - entities[i].pos[2]).powi(2);
                                        if d2 <= 256.0 && best_foe.map_or(true, |(_, bd)| d2 < bd) {
                                            best_foe = Some((pp, d2));
                                        }
                                    }
                                }
                                if let Some((fpos, _)) = best_foe {
                                    let vex_cnt = (0..orig_len)
                                        .filter(|&j| {
                                            entities[j].alive
                                                && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Vex, .. })
                                                && (entities[j].pos[0] - entities[i].pos[0]).abs() <= 8.0
                                                && (entities[j].pos[1] - entities[i].pos[1]).abs() <= 8.0
                                                && (entities[j].pos[2] - entities[i].pos[2]).abs() <= 8.0
                                        })
                                        .count()
                                        + newly_spawned.iter().filter(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Vex, .. })).count();
                                    if vex_cd == 0 && vex_cnt < 3 {
                                        let _ = spawn_evoker_vex_batch(
                                            entities[i].pos,
                                            next_entity_id,
                                            entity_meta,
                                            meta_flags,
                                            &mut phys_rng,
                                            &mut newly_spawned,
                                        );
                                        entity_meta.entry(mob_id).or_default().evoker_vex_cd = 340;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if spell_cd == 0 {
                                        let _ = spawn_evoker_fangs_spell(
                                            entities[i].pos,
                                            fpos,
                                            mob_id,
                                            None,
                                            blocks,
                                            next_entity_id,
                                            &mut newly_spawned,
                                        );
                                        entity_meta.entry(mob_id).or_default().evoker_spell_cd = 100;
                                        *meta_flags |= EM_HAS_STATUS;
                                    }
                                } else if wololo_cd == 0 {
                                    // Wololo: convert nearest blue Sheep (`sheep_color == 11`) within 16 blocks to red (`14`)!
                                    let mut best_sheep: Option<(u32, f64)> = None;
                                    for j in 0..orig_len {
                                        if j != i && entities[j].alive && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Sheep, .. }) {
                                            if entity_meta.get(&entities[j].id).map(|m| m.sheep_color == 11).unwrap_or(false) {
                                                let d2 = (entities[j].pos[0] - entities[i].pos[0]).powi(2)
                                                    + (entities[j].pos[2] - entities[i].pos[2]).powi(2);
                                                if d2 <= 256.0 && best_sheep.map_or(true, |(_, bd)| d2 < bd) {
                                                    best_sheep = Some((entities[j].id, d2));
                                                }
                                            }
                                        }
                                    }
                                    if let Some((sid, _)) = best_sheep {
                                        entity_meta.entry(sid).or_default().sheep_color = 14;
                                        entity_meta.entry(mob_id).or_default().evoker_wololo_cd = 140;
                                        *meta_flags |= EM_HAS_STATUS;
                                    }
                                }
                            }
                        }
                        MobKind::Vex => {
                            // Wave 19 Gap #3: Vex noclip Charge AI (`0.35 blk/GT`, `9.0` Normal / `13.5` Hard / `5.5` Easy on 20-GT CD)!
                            ai_timer = 1;
                            let mut best_t: Option<(usize, f64)> = None;
                            for j in 0..orig_len {
                                if j == i || !entities[j].alive { continue; }
                                if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager | MobKind::IronGolem, .. }) {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dy = entities[j].pos[1] - entities[i].pos[1];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let d2 = dx * dx + dy * dy + dz * dz;
                                    if d2 <= 256.0 && best_t.map_or(true, |(_, bd)| d2 < bd) {
                                        best_t = Some((j, d2));
                                    }
                                }
                            }
                            if let Some((j, d2)) = best_t {
                                let d = d2.sqrt().max(0.05);
                                if d <= 1.25 {
                                    let tid = entities[j].id;
                                    let base_dmg = if env.is_hard() { 13.5 } else if env.difficulty.eq_ignore_ascii_case("easy") { 5.5 } else { 9.0 };
                                    let (str_bonus, weak_pen) = entity_meta.get(&mob_id).map(|m| {
                                        let sb = if m.strength_ticks > 0 { 3.0 * ((m.strength_amp as f32) + 1.0) } else { 0.0 };
                                        let wp = if m.weakness_ticks > 0 { 4.0 * ((m.weakness_amp as f32) + 1.0) } else { 0.0 };
                                        (sb, wp)
                                    }).unwrap_or((0.0, 0.0));
                                    let eff_dmg = (base_dmg + str_bonus - weak_pen).max(0.0);
                                    if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                        if *thc == 0 && eff_dmg > 0.0 {
                                            apply_damage_with_status(eff_dmg, th, tid, false, entity_meta);
                                            *thc = 10;
                                            external_damaged_mobs.push(tid);
                                            ai_timer = 20;
                                        }
                                    }
                                } else {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dy = (entities[j].pos[1] + 0.8) - entities[i].pos[1];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    entities[i].vel = [(dx / d) * 0.35, (dy / d) * 0.35, (dz / d) * 0.35];
                                }
                            } else if let Some(pp) = env.player_pos {
                                if !env.is_peaceful() {
                                    let dx = pp[0] - entities[i].pos[0];
                                    let dy = (pp[1] + 0.8) - entities[i].pos[1];
                                    let dz = pp[2] - entities[i].pos[2];
                                    let d = (dx * dx + dy * dy + dz * dz).sqrt();
                                    if d <= 16.0 && d > 0.5 {
                                        entities[i].vel = [(dx / d) * 0.35, (dy / d) * 0.35, (dz / d) * 0.35];
                                    }
                                }
                            }
                        }
                        MobKind::Ravager => {
                            ai_timer = 4;
                            let stunned = entity_meta.get(&mob_id).map(|m| m.ravager_stun_ticks > 0 || m.ravager_roar_ticks > 0).unwrap_or(false);
                            if !stunned {
                                for dy in 0..=2 {
                                    for dz in -1..=1 {
                                        for dx in -1..=1 {
                                            let lp = feet_bp.add(dx, dy, dz);
                                            let is_breakable = matches!(get_block(blocks, lp), Block::Leaves { .. })
                                                || matches!(get_block(blocks, lp), Block::Custom { id, .. } if id.ends_with("_leaves") || matches!(id.as_str(), "wheat" | "carrots" | "potatoes" | "beetroots"));
                                            if is_breakable {
                                                note_dirty_opt(&mut dirty_orig, blocks, lp);
                                                blocks.remove(&lp);
                                                changed.push(lp);
                                            }
                                        }
                                    }
                                }
                                // Wave 19 Gap #6: Ravager melee (`12.0` Normal / `18.0` Hard / `7.0` Easy + `1.5` KB every 20 GT)
                                let mut best_t: Option<(usize, f64)> = None;
                                for j in 0..orig_len {
                                    if j == i || !entities[j].alive { continue; }
                                    if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager | MobKind::IronGolem, .. }) {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        let d2 = dx * dx + dz * dz;
                                        if d2 <= 256.0 && best_t.map_or(true, |(_, bd)| d2 < bd) {
                                            best_t = Some((j, d2));
                                        }
                                    }
                                }
                                if let Some((j, d2)) = best_t {
                                    let d = d2.sqrt().max(0.05);
                                    let atk_cd = entity_meta.get(&mob_id).map(|m| m.ravager_attack_cd).unwrap_or(0);
                                    if d <= 2.35 && atk_cd == 0 {
                                        let tid = entities[j].id;
                                        let base_dmg = if env.is_hard() { 18.0 } else if env.difficulty.eq_ignore_ascii_case("easy") { 7.0 } else { 12.0 };
                                        let (str_bonus, weak_pen) = entity_meta.get(&mob_id).map(|m| {
                                            let sb = if m.strength_ticks > 0 { 3.0 * ((m.strength_amp as f32) + 1.0) } else { 0.0 };
                                            let wp = if m.weakness_ticks > 0 { 4.0 * ((m.weakness_amp as f32) + 1.0) } else { 0.0 };
                                            (sb, wp)
                                        }).unwrap_or((0.0, 0.0));
                                        let eff_dmg = (base_dmg + str_bonus - weak_pen).max(0.0);
                                        let mut kb_mult = 1.0_f64;
                                        if let EntityKind::Mob { mob_type: tmk, health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                            if *thc == 0 && eff_dmg > 0.0 {
                                                apply_damage_with_status(eff_dmg, th, tid, false, entity_meta);
                                                *thc = 10;
                                                external_damaged_mobs.push(tid);
                                            }
                                            kb_mult = (1.0 - tmk.knockback_resistance()).clamp(0.0, 1.0);
                                        }
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        entities[j].vel[0] += (dx / d) * 1.5 * kb_mult;
                                        entities[j].vel[1] += 0.25 * kb_mult;
                                        entities[j].vel[2] += (dz / d) * 1.5 * kb_mult;
                                        entities[j].on_ground = false;
                                        entity_meta.entry(mob_id).or_default().ravager_attack_cd = 20;
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else if d > 2.0 {
                                        let dx = entities[j].pos[0] - entities[i].pos[0];
                                        let dz = entities[j].pos[2] - entities[i].pos[2];
                                        entities[i].vel[0] += (dx / d) * 0.16;
                                        entities[i].vel[2] += (dz / d) * 0.16;
                                    }
                                }
                            }
                        }
                        MobKind::Pillager => {
                            ai_timer = 24;
                            let mut tgt: Option<[f64; 3]> = None;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive
                                    && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Villager | MobKind::IronGolem, .. })
                                {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dy = (entities[j].pos[1] + 1.0) - (entities[i].pos[1] + 1.5);
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    if dx * dx + dy * dy + dz * dz <= 256.0 {
                                        tgt = Some([dx, dy, dz]);
                                        break;
                                    }
                                }
                            }
                            if let Some([dx, dy, dz]) = tgt {
                                let d = (dx * dx + dy * dy + dz * dz).sqrt().max(0.1);
                                let aid = *next_entity_id;
                                *next_entity_id += 1;
                                newly_spawned.push(Entity {
                                    id: aid,
                                    pos: [entities[i].pos[0], entities[i].pos[1] + 1.5, entities[i].pos[2]],
                                    vel: [(dx / d) * 1.1, (dy / d) * 1.1, (dz / d) * 1.1],
                                    kind: EntityKind::Arrow { stuck: false },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                            }
                        }
                        // Wave 18 Gap #3: Blaze ranged 3-SmallFireball volley (60-GT charge, 6-GT spacing, 100-GT cooldown) + 6-HP melee + hover!
                        MobKind::Blaze => {
                            ai_timer = 0;
                            let eye_b = [entities[i].pos[0], entities[i].pos[1] + 1.4, entities[i].pos[2]];
                            let mut best_tgt: Option<(Option<usize>, [f64; 3], f64)> = None;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive
                                    && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::IronGolem | MobKind::SnowGolem | MobKind::Villager, .. })
                                {
                                    let tpos = [entities[j].pos[0], entities[j].pos[1] + 1.0, entities[j].pos[2]];
                                    let dx = tpos[0] - eye_b[0];
                                    let dy = tpos[1] - eye_b[1];
                                    let dz = tpos[2] - eye_b[2];
                                    let d2 = dx * dx + dy * dy + dz * dz;
                                    if d2 <= 2304.0 && best_tgt.map_or(true, |(_, _, bd)| d2 < bd) && has_blast_los(blocks, eye_b, tpos) {
                                        best_tgt = Some((Some(j), [dx, dy, dz], d2));
                                    }
                                }
                            }
                            if best_tgt.is_none() {
                                if let Some(pp) = env.player_pos {
                                    let tpos = [pp[0], pp[1] + 1.2, pp[2]];
                                    let dx = tpos[0] - eye_b[0];
                                    let dy = tpos[1] - eye_b[1];
                                    let dz = tpos[2] - eye_b[2];
                                    let d2 = dx * dx + dy * dy + dz * dz;
                                    if d2 <= 2304.0 && has_blast_los(blocks, eye_b, tpos) {
                                        best_tgt = Some((None, [dx, dy, dz], d2));
                                    }
                                }
                            }
                            if let Some((j_opt, [dx, dy, dz], d2)) = best_tgt {
                                if dy > 0.2 {
                                    entities[i].vel[1] = (entities[i].vel[1] + 0.06).min(0.24);
                                }
                                let dist = d2.sqrt().max(0.1);
                                if dist <= 2.0 {
                                    if let Some(j) = j_opt {
                                        if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                            if *thc == 0 {
                                                *th -= 6.0;
                                                *thc = 10;
                                                external_damaged_mobs.push(entities[j].id);
                                            }
                                        }
                                    }
                                } else {
                                    let (step_cur, charge_cur) = entity_meta
                                        .get(&mob_id)
                                        .map(|m| (m.blaze_attack_step, m.blaze_charge_ticks))
                                        .unwrap_or((0, 0));
                                    if charge_cur > 0 {
                                        if let Some(m) = entity_meta.get_mut(&mob_id) {
                                            m.blaze_charge_ticks -= 1;
                                        }
                                    } else if step_cur == 0 {
                                        let m = entity_meta.entry(mob_id).or_default();
                                        m.blaze_attack_step = 1;
                                        m.blaze_charge_ticks = 59;
                                        on_fire = on_fire.max(60);
                                        *meta_flags |= EM_HAS_STATUS;
                                    } else {
                                        // Fire 1 of 3 SmallFireballs (6-GT spacing; 100-GT cooldown after 3rd)!
                                        let fid = *next_entity_id;
                                        *next_entity_id += 1;
                                        newly_spawned.push(Entity {
                                            id: fid,
                                            pos: [eye_b[0] + (dx / dist) * 0.5, eye_b[1], eye_b[2] + (dz / dist) * 0.5],
                                            vel: [(dx / dist) * 0.85, (dy / dist) * 0.85, (dz / dist) * 0.85],
                                            kind: EntityKind::Projectile { kind: ProjectileKind::SmallFireball, stuck: false },
                                            age: 0,
                                            on_ground: false,
                                            alive: true,
                                        });
                                        entity_meta.entry(fid).or_default().fireball_source_id = Some(mob_id);
                                        let m = entity_meta.entry(mob_id).or_default();
                                        if step_cur < 3 {
                                            m.blaze_attack_step = step_cur + 1;
                                            m.blaze_charge_ticks = 5;
                                        } else {
                                            m.blaze_attack_step = 0;
                                            m.blaze_charge_ticks = 100;
                                        }
                                        *meta_flags |= EM_HAS_STATUS;
                                    }
                                }
                            } else {
                                ai_timer = 10;
                            }
                        }
                        // Wave 18 Gap #6: Spider & CaveSpider pursue target + melee bite (CaveSpider inflicts Poison 140/300 GT)!
                        MobKind::Spider | MobKind::CaveSpider => {
                            ai_timer = 3;
                            let mut best_tgt: Option<(Option<usize>, [f64; 2], f64)> = None;
                            let mut best_d2 = 256.0_f64;
                            for j in 0..orig_len {
                                if j != i && entities[j].alive
                                    && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::IronGolem | MobKind::SnowGolem | MobKind::Villager, .. })
                                {
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let d2 = dx * dx + dz * dz;
                                    if d2 < best_d2 {
                                        best_d2 = d2;
                                        best_tgt = Some((Some(j), [dx, dz], d2));
                                    }
                                }
                            }
                            if best_tgt.is_none() {
                                if let Some(pp) = env.player_pos {
                                    let dx = pp[0] - entities[i].pos[0];
                                    let dz = pp[2] - entities[i].pos[2];
                                    let d2 = dx * dx + dz * dz;
                                    if d2 < best_d2 {
                                        best_tgt = Some((None, [dx, dz], d2));
                                    }
                                }
                            }
                            if let Some((j_opt, [dx, dz], d2)) = best_tgt {
                                let d = d2.sqrt().max(0.1);
                                if let Some(j) = j_opt {
                                    if d <= 1.8 && (entities[j].pos[1] - entities[i].pos[1]).abs() <= 1.5 {
                                        let dmg = if env.is_hard() { 3.0 } else { 2.0 };
                                        let mut bit = false;
                                        if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                            if *thc == 0 {
                                                *th -= dmg;
                                                *thc = 10;
                                                external_damaged_mobs.push(entities[j].id);
                                                bit = true;
                                            }
                                        }
                                        if bit && mob_type == MobKind::CaveSpider && !env.is_easy() && !env.is_peaceful() {
                                            let p_dur = if env.is_hard() { 300 } else { 140 };
                                            entity_meta.entry(entities[j].id).or_default().poison_ticks = p_dur;
                                            *meta_flags |= EM_HAS_STATUS;
                                        }
                                    } else {
                                        entities[i].vel[0] += (dx / d) * 0.16;
                                        entities[i].vel[2] += (dz / d) * 0.16;
                                    }
                                } else if d > 0.3 {
                                    entities[i].vel[0] += (dx / d) * 0.16;
                                    entities[i].vel[2] += (dz / d) * 0.16;
                                }
                            }
                        }
                        // Wave 18 Gap #7: Dolphin grants Dolphin's Grace (100 GT within 9 blocks in water) & nudges Items!
                        MobKind::Dolphin => {
                            ai_timer = 10;
                            if in_water {
                                for j in 0..orig_len {
                                    if j == i || !entities[j].alive { continue; }
                                    let dx = entities[j].pos[0] - entities[i].pos[0];
                                    let dy = entities[j].pos[1] - entities[i].pos[1];
                                    let dz = entities[j].pos[2] - entities[i].pos[2];
                                    let d2 = dx * dx + dy * dy + dz * dz;
                                    if d2 <= 81.0 {
                                        match entities[j].kind {
                                            EntityKind::Mob { mob_type: mk2, .. } if mk2 != MobKind::Dolphin => {
                                                entity_meta.entry(entities[j].id).or_default().dolphins_grace_ticks = 100;
                                                *meta_flags |= EM_HAS_STATUS;
                                            }
                                            EntityKind::Item { .. } if d2 <= 9.0 => {
                                                let d = d2.sqrt().max(0.2);
                                                entities[j].vel[0] += (dx / d) * 0.08;
                                                entities[j].vel[1] += 0.04;
                                                entities[j].vel[2] += (dz / d) * 0.08;
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        }
                        // Wave 18 Gap #7: Strider walks across lava toward nearby `warped_fungus` block or item!
                        MobKind::Strider => {
                            ai_timer = 4;
                            let mut lure: Option<[f64; 2]> = None;
                            let mut best_d2 = 64.0_f64;
                            for (bp, blk) in blocks.iter() {
                                if matches!(blk, Block::Custom { id, .. } if id == "warped_fungus") {
                                    let dx = (bp.x as f64 + 0.5) - entities[i].pos[0];
                                    let dy = (bp.y as f64) - entities[i].pos[1];
                                    let dz = (bp.z as f64 + 0.5) - entities[i].pos[2];
                                    if dy.abs() <= 2.5 {
                                        let d2 = dx * dx + dz * dz;
                                        if d2 > 0.25 && d2 < best_d2 {
                                            best_d2 = d2;
                                            lure = Some([dx, dz]);
                                        }
                                    }
                                }
                            }
                            if let Some([dx, dz]) = lure {
                                let d = (dx * dx + dz * dz).sqrt().max(0.1);
                                let spd = if entity_meta.get(&mob_id).map(|m| m.strider_shivering).unwrap_or(false) { 0.08 } else { 0.14 };
                                entities[i].vel[0] = (dx / d) * spd;
                                entities[i].vel[2] = (dz / d) * spd;
                            }
                        }
                        // Wave 18 Gap #7: Sniffer (1.20+) digs Torchflower Seeds / Pitcher Pods from `#sniffer_diggable_block` with 20-pos history!
                        MobKind::Sniffer if rules.has_sniffer && !baby => {
                            ai_timer = 0;
                            let below_dig = matches!(
                                get_block(blocks, below_bp),
                                Block::Custom { id, .. }
                                    if matches!(
                                        id.as_str(),
                                        "dirt" | "grass_block" | "podzol" | "coarse_dirt" | "rooted_dirt" | "moss_block" | "mud" | "muddy_mangrove_roots"
                                    )
                            );
                            let (mut dig_t, mut cd_t, already_dug) = entity_meta
                                .get(&mob_id)
                                .map(|m| (m.sniffer_dig_ticks, m.sniffer_cooldown, m.sniffer_dug_history.contains(&below_bp)))
                                .unwrap_or((0, 0, false));
                            if cd_t > 0 {
                                let step_cd: u16 = if env.random_tick_speed >= 4096 { 120 } else { 1 };
                                cd_t = cd_t.saturating_sub(step_cd);
                                if let Some(m) = entity_meta.get_mut(&mob_id) {
                                    m.sniffer_cooldown = cd_t;
                                }
                            } else if dig_t > 0 {
                                let step_d: u8 = if env.random_tick_speed >= 4096 { 10 } else { 1 };
                                dig_t = dig_t.saturating_sub(step_d);
                                if dig_t == 0 {
                                    let seed_name = if (splitmix64(&mut phys_rng) & 1) == 0 {
                                        "torchflower_seeds"
                                    } else {
                                        "pitcher_pod"
                                    };
                                    let sid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: sid,
                                        pos: [entities[i].pos[0], entities[i].pos[1] + 0.3, entities[i].pos[2]],
                                        vel: [0.0, 0.14, 0.0],
                                        kind: EntityKind::Item { name: seed_name.into(), count: 1 },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    let m = entity_meta.entry(mob_id).or_default();
                                    m.sniffer_dig_ticks = 0;
                                    m.sniffer_cooldown = 9600;
                                    if m.sniffer_dug_history.len() >= 20 {
                                        m.sniffer_dug_history.remove(0);
                                    }
                                    m.sniffer_dug_history.push(below_bp);
                                    *meta_flags |= EM_HAS_STATUS;
                                    vibrations.push((feet_bp, VIB_BLOCK_CHANGE));
                                } else if let Some(m) = entity_meta.get_mut(&mob_id) {
                                    m.sniffer_dig_ticks = dig_t;
                                }
                            } else if below_dig && !already_dug && entities[i].on_ground {
                                let m = entity_meta.entry(mob_id).or_default();
                                m.sniffer_dig_ticks = 120;
                                *meta_flags |= EM_HAS_STATUS;
                            } else {
                                ai_timer = 10;
                            }
                        }
                        _ => {
                            ai_timer = 40;
                        }
                    }
                }

                if (*meta_flags & EM_HAS_STATUS) != 0 {
                    if let Some(meta) = entity_meta.get_mut(&mob_id) {
                        if meta.resin_cooldown > 0 { meta.resin_cooldown -= 1; }
                        if meta.weakness_ticks > 0 { meta.weakness_ticks -= 1; }
                        if meta.glowing_ticks > 0 { meta.glowing_ticks -= 1; }
                        if meta.warden_sonic_cd > 0 { meta.warden_sonic_cd -= 1; }
                        if meta.slowness_ticks > 0 { meta.slowness_ticks -= 1; }
                        if meta.piglin_angry_ticks > 0 { meta.piglin_angry_ticks -= 1; }
                        if meta.water_breathing_ticks > 0 { meta.water_breathing_ticks -= 1; }
                        if meta.fire_resistance_ticks > 0 { meta.fire_resistance_ticks -= 1; }
                        if meta.swiftness_ticks > 0 { meta.swiftness_ticks -= 1; }
                        if meta.levitation_ticks > 0 { meta.levitation_ticks -= 1; }
                        if meta.dolphins_grace_ticks > 0 { meta.dolphins_grace_ticks -= 1; }
                        if meta.zombified_piglin_anger > 0 { meta.zombified_piglin_anger -= 1; }
                        if meta.last_hurt_by_player_ticks > 0 { meta.last_hurt_by_player_ticks -= 1; }
                        if meta.evoker_spell_cd > 0 { meta.evoker_spell_cd -= 1; }
                        if meta.evoker_vex_cd > 0 { meta.evoker_vex_cd -= 1; }
                        if meta.evoker_wololo_cd > 0 { meta.evoker_wololo_cd -= 1; }
                        if meta.strength_ticks > 0 { meta.strength_ticks -= 1; }
                        if meta.resistance_ticks > 0 { meta.resistance_ticks -= 1; }
                        if meta.absorption_ticks > 0 {
                            meta.absorption_ticks -= 1;
                            if meta.absorption_ticks == 0 {
                                meta.absorption_hp = 0.0;
                            }
                        }
                        if meta.regeneration_ticks > 0 {
                            meta.regeneration_ticks -= 1;
                            let step = (50u16 >> (meta.regeneration_amp.min(5))).max(1);
                            if meta.regeneration_ticks % step == 0 && health > 0.0 && health < max_health && !mob_type.is_undead_mob() {
                                health = (health + 1.0).min(max_health);
                            }
                        }
                        if meta.bee_angry_ticks > 0 { meta.bee_angry_ticks -= 1; }
                        if meta.bee_has_stung && meta.bee_death_timer > 0 {
                            meta.bee_death_timer -= 1;
                            if meta.bee_death_timer == 0 {
                                health = 0.0;
                            }
                        }
                        if meta.ravager_attack_cd > 0 { meta.ravager_attack_cd -= 1; }
                        if meta.goat_ram_cd > 0 { meta.goat_ram_cd -= 1; }
                        if meta.breed_cooldown > 0 { meta.breed_cooldown -= 1; }
                        if let Some(ref mut vlt) = meta.vex_life_ticks {
                            if *vlt > 0 {
                                *vlt -= 1;
                            } else if gt % 20 == 0 && health > 0.0 {
                                // Wave 19 Gap #3: Vex 1.0 HP starvation every 20 GT once lifetime expires!
                                health -= 1.0;
                            }
                        }
                        if meta.poison_ticks > 0 {
                            meta.poison_ticks -= 1;
                            if meta.poison_ticks % 25 == 0 && health > 1.0 && !is_poison_immune(mob_type) {
                                // Wave 18 Gap #1: Witch has 85% magic damage resistance!
                                let pdmg = if mob_type == MobKind::Witch { 0.15 } else { 1.0 };
                                health = (health - pdmg).max(1.0);
                            }
                        }
                        // Wave 20: Bedrock Fatal Poison V (amplifier 4 -> 1 HP per 10 GT hurt-frame window, kills down to 0.0 HP!) & Wave 20 timer tick-downs!
                        if meta.fatal_poison_ticks > 0 {
                            meta.fatal_poison_ticks -= 1;
                            if meta.fatal_poison_ticks % 10 == 0 && health > 0.0 && !is_poison_immune(mob_type) {
                                health -= 1.0;
                            }
                        }
                        if meta.hunger_ticks > 0 { meta.hunger_ticks -= 1; }
                        if meta.play_dead_ticks > 0 { meta.play_dead_ticks -= 1; }
                        if meta.mining_fatigue_ticks > 0 { meta.mining_fatigue_ticks -= 1; }
                        if meta.shield_disabled_ticks > 0 { meta.shield_disabled_ticks -= 1; }
                        if meta.rabbit_more_carrot_ticks > 0 { meta.rabbit_more_carrot_ticks -= 1; }
                    }
                }
                // Wave 19 Gap #2: Autonomous Creeper 30-GT proximity fuse (`<=3.0` blk with LOS; cancels `>7.0` unless ignited) + Status Cloud!
                if mob_type == MobKind::Creeper && health > 0.0 {
                    let ignited = entity_meta.get(&mob_id).map(|m| m.creeper_ignited).unwrap_or(false);
                    let cur_swell = entity_meta.get(&mob_id).map(|m| m.creeper_swell).unwrap_or(0);
                    let mut should_swell = ignited;
                    let mut should_cancel = false;
                    if !ignited && !no_ai {
                        if let Some(pp) = env.player_pos {
                            if !env.is_peaceful() {
                                let dx = pp[0] - entities[i].pos[0];
                                let dy = pp[1] - entities[i].pos[1];
                                let dz = pp[2] - entities[i].pos[2];
                                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                                let los = dist <= 7.0
                                    && has_blast_los(
                                        blocks,
                                        [entities[i].pos[0], entities[i].pos[1] + 1.4, entities[i].pos[2]],
                                        [pp[0], pp[1] + 1.5, pp[2]],
                                    );
                                if dist <= 3.0 && los {
                                    should_swell = true;
                                } else if cur_swell > 0 && dist <= 7.0 && los {
                                    should_swell = true;
                                } else if cur_swell > 0 {
                                    should_cancel = true;
                                }
                            } else if cur_swell > 0 {
                                should_cancel = true;
                            }
                        } else if cur_swell > 0 {
                            should_cancel = true;
                        }
                    }
                    if should_swell || should_cancel {
                        let m = entity_meta.entry(mob_id).or_default();
                        if should_swell {
                            m.creeper_swell = m.creeper_swell.saturating_add(1);
                            entities[i].vel[0] *= 0.2;
                            entities[i].vel[2] *= 0.2;
                        } else {
                            m.creeper_swell = m.creeper_swell.saturating_sub(1);
                        }
                        *meta_flags |= EM_HAS_STATUS;
                        if m.creeper_swell >= 30 {
                            let is_ch = m.charged;
                            let status_cloud = if rules.has_lingering_potion {
                                creeper_status_cloud_effect(m)
                            } else {
                                None
                            };
                            entities[i].alive = false;
                            let cpos = [entities[i].pos[0], entities[i].pos[1] + 0.5, entities[i].pos[2]];
                            explode_events.push((
                                cpos,
                                if is_ch { 6.0 } else { 3.0 },
                                ExplosionOpts {
                                    causes_fire: false,
                                    drop_decay: rules.tnt_explosion_drop_decay,
                                    is_wither_blue: false,
                                    ignore_water: false,
                                },
                            ));
                            if let Some((eff_name, half_dur)) = status_cloud {
                                let cid = *next_entity_id;
                                *next_entity_id += 1;
                                newly_spawned.push(make_area_effect_cloud(
                                    cid,
                                    cpos,
                                    eff_name.into(),
                                    2.5,
                                    half_dur.max(600),
                                    10,
                                    false,
                                ));
                            }
                            continue;
                        }
                    }
                }
                // Wave 19 Gap #6: Ravager 40-GT shield-block stun -> 20-GT Roar (`6.0 HP` + radial KB within 4.0 blk at `roar == 10`)!
                if mob_type == MobKind::Ravager && health > 0.0 && !no_ai && (*meta_flags & EM_HAS_STATUS) != 0 {
                    let mut do_roar = false;
                    if let Some(m) = entity_meta.get_mut(&mob_id) {
                        if m.ravager_stun_ticks > 0 {
                            entities[i].vel[0] = 0.0;
                            entities[i].vel[2] = 0.0;
                            m.ravager_stun_ticks -= 1;
                            if m.ravager_stun_ticks == 0 {
                                m.ravager_roar_ticks = 20;
                            }
                        } else if m.ravager_roar_ticks > 0 {
                            entities[i].vel[0] = 0.0;
                            entities[i].vel[2] = 0.0;
                            m.ravager_roar_ticks -= 1;
                            if m.ravager_roar_ticks == 10 {
                                do_roar = true;
                            }
                        }
                    }
                    if do_roar {
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive { continue; }
                            if let EntityKind::Mob { mob_type: tmk, .. } = entities[j].kind {
                                if tmk == MobKind::Ravager { continue; }
                                let dx = entities[j].pos[0] - entities[i].pos[0];
                                let dy = entities[j].pos[1] - entities[i].pos[1];
                                let dz = entities[j].pos[2] - entities[i].pos[2];
                                let d2 = dx * dx + dy * dy + dz * dz;
                                if d2 <= 16.0 {
                                    let d = d2.sqrt().max(0.1);
                                    let tid = entities[j].id;
                                    let kb_mult = (1.0 - tmk.knockback_resistance()).clamp(0.0, 1.0);
                                    if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                        apply_damage_with_status(6.0, th, tid, false, entity_meta);
                                        *thc = 10;
                                        external_damaged_mobs.push(tid);
                                    }
                                    entities[j].vel[0] += (dx / d) * 2.0 * kb_mult;
                                    entities[j].vel[1] += 0.2 * kb_mult;
                                    entities[j].vel[2] += (dz / d) * 2.0 * kb_mult;
                                    entities[j].on_ground = false;
                                }
                            }
                        }
                        vibrations.push((feet_bp, VIB_EXPLOSION));
                    }
                }
                // Wave 19 Gap #6: Goat Ramming (`0.5 blk/GT`, `2/3 HP` + 9-blk KB, `#snaps_goat_horn` drop!)
                if mob_type == MobKind::Goat && health > 0.0 && !no_ai && (*meta_flags & EM_HAS_STATUS) != 0 {
                    if let Some(tpos) = entity_meta.get(&mob_id).and_then(|m| m.goat_ram_target) {
                        let dx = tpos[0] - entities[i].pos[0];
                        let dz = tpos[2] - entities[i].pos[2];
                        let d = (dx * dx + dz * dz).sqrt();
                        if d < 0.25 {
                            if let Some(m) = entity_meta.get_mut(&mob_id) {
                                m.goat_ram_target = None;
                            }
                        } else {
                            let ux = dx / d;
                            let uz = dz / d;
                            entities[i].vel[0] = ux * 0.5;
                            entities[i].vel[2] = uz * 0.5;
                            let mut hit_target = false;
                            // 1. Check mob collision along charge
                            for j in 0..orig_len {
                                if j == i || !entities[j].alive { continue; }
                                if let EntityKind::Mob { mob_type: tmk, .. } = entities[j].kind {
                                    let mdx = entities[j].pos[0] - entities[i].pos[0];
                                    let mdy = (entities[j].pos[1] - entities[i].pos[1]).abs();
                                    let mdz = entities[j].pos[2] - entities[i].pos[2];
                                    if mdx * mdx + mdz * mdz <= 1.25 && mdy <= 1.5 {
                                        let tid = entities[j].id;
                                        let rdmg = if env.is_hard() { 3.0 } else { 2.0 };
                                        let kb_mult = (1.0 - tmk.knockback_resistance()).clamp(0.0, 1.0);
                                        if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                            apply_damage_with_status(rdmg, th, tid, false, entity_meta);
                                            *thc = 10;
                                            external_damaged_mobs.push(tid);
                                        }
                                        entities[j].vel[0] += ux * 2.5 * kb_mult;
                                        entities[j].vel[1] += 0.35 * kb_mult;
                                        entities[j].vel[2] += uz * 2.5 * kb_mult;
                                        entities[j].on_ground = false;
                                        hit_target = true;
                                        break;
                                    }
                                }
                            }
                            // 2. Check solid `#snaps_goat_horn` block impact ahead!
                            if !hit_target {
                                let probe_bp = Pos::new(
                                    (entities[i].pos[0] + ux * 0.72).floor() as i32,
                                    (entities[i].pos[1] + 0.5).floor() as i32,
                                    (entities[i].pos[2] + uz * 0.72).floor() as i32,
                                );
                                let pblk = get_block(blocks, probe_bp);
                                if pblk.is_collidable() {
                                    hit_target = true;
                                    if rules.has_goat_horns && is_snaps_goat_horn_block(pblk) {
                                        let snapped = {
                                            let m = entity_meta.entry(mob_id).or_default();
                                            if !m.goat_left_horn_lost {
                                                m.goat_left_horn_lost = true;
                                                true
                                            } else if !m.goat_right_horn_lost {
                                                m.goat_right_horn_lost = true;
                                                true
                                            } else {
                                                false
                                            }
                                        };
                                        if snapped {
                                            let hid = *next_entity_id;
                                            *next_entity_id += 1;
                                            newly_spawned.push(Entity {
                                                id: hid,
                                                pos: [entities[i].pos[0], entities[i].pos[1] + 0.4, entities[i].pos[2]],
                                                vel: [-ux * 0.08, 0.15, -uz * 0.08],
                                                kind: EntityKind::Item { name: "goat_horn".into(), count: 1 },
                                                age: 0,
                                                on_ground: false,
                                                alive: true,
                                            });
                                            vibrations.push((probe_bp, VIB_BLOCK_CHANGE));
                                        }
                                    }
                                }
                            }
                            if hit_target {
                                entities[i].vel[0] = 0.0;
                                entities[i].vel[2] = 0.0;
                                if let Some(m) = entity_meta.get_mut(&mob_id) {
                                    m.goat_ram_target = None;
                                    m.goat_ram_cd = if m.goat_screaming { 150 } else { 600 };
                                }
                            }
                        }
                    }
                }
                // Wave 19 Gap #10: Pufferfish 3-stage proximity inflation (`0->1` at 1 GT, `1->2` at 40 GT; deflate `60/100 GT`) + sting!
                if mob_type == MobKind::Pufferfish && health > 0.0 && !no_ai && rules.has_pufferfish {
                    let mut threat_near = false;
                    if let Some(pp) = env.player_pos {
                        if (pp[0] - entities[i].pos[0]).abs() <= 3.5
                            && (pp[1] - entities[i].pos[1]).abs() <= 3.5
                            && (pp[2] - entities[i].pos[2]).abs() <= 3.5
                        {
                            threat_near = true;
                        }
                    }
                    if !threat_near {
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive { continue; }
                            if let EntityKind::Mob { mob_type: mk2, .. } = entities[j].kind {
                                if !mk2.is_aquatic()
                                    && (entities[j].pos[0] - entities[i].pos[0]).abs() <= 3.5
                                    && (entities[j].pos[1] - entities[i].pos[1]).abs() <= 3.5
                                    && (entities[j].pos[2] - entities[i].pos[2]).abs() <= 3.5
                                {
                                    threat_near = true;
                                    break;
                                }
                            }
                        }
                    }
                    let p_state = {
                        let m = entity_meta.entry(mob_id).or_default();
                        if threat_near {
                            m.puffer_deflate_ticks = 0;
                            m.puffer_inflate_ticks = m.puffer_inflate_ticks.saturating_add(1);
                            if m.puffer_state == 0 && m.puffer_inflate_ticks >= 1 {
                                m.puffer_state = 1;
                            } else if m.puffer_state == 1 && m.puffer_inflate_ticks >= 40 {
                                m.puffer_state = 2;
                            }
                            *meta_flags |= EM_HAS_STATUS;
                        } else if m.puffer_state > 0 {
                            m.puffer_inflate_ticks = 0;
                            m.puffer_deflate_ticks = m.puffer_deflate_ticks.saturating_add(1);
                            if m.puffer_state == 2 && m.puffer_deflate_ticks >= 60 {
                                m.puffer_state = 1;
                            } else if m.puffer_state == 1 && m.puffer_deflate_ticks >= 100 {
                                m.puffer_state = 0;
                                m.puffer_deflate_ticks = 0;
                            }
                        }
                        m.puffer_state
                    };
                    // Contact sting when puffed (`puff_state >= 1`): 2.0/3.0 HP + Poison I (60/120 GT)
                    if p_state >= 1 {
                        let phw = MobKind::Pufferfish.dynamic_half_width(entity_meta.get(&mob_id));
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive { continue; }
                            if let EntityKind::Mob { mob_type: mk2, .. } = entities[j].kind {
                                if mk2.is_aquatic() { continue; }
                                let reach = phw + entities[j].half_width() + 0.1;
                                if (entities[j].pos[0] - entities[i].pos[0]).abs() <= reach
                                    && (entities[j].pos[2] - entities[i].pos[2]).abs() <= reach
                                    && (entities[j].pos[1] - entities[i].pos[1]).abs() <= 0.8
                                {
                                    let tid = entities[j].id;
                                    let sdmg = if p_state >= 2 { 3.0 } else { 2.0 };
                                    let pdur = if p_state >= 2 { 120 } else { 60 };
                                    if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                        if *thc == 0 {
                                            apply_damage_with_status(sdmg, th, tid, false, entity_meta);
                                            *thc = 10;
                                            external_damaged_mobs.push(tid);
                                            if !is_poison_immune(mk2) {
                                                let tm = entity_meta.entry(tid).or_default();
                                                tm.poison_ticks = tm.poison_ticks.max(pdur);
                                                *meta_flags |= EM_HAS_STATUS;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if mob_type == MobKind::Wither && !no_ai {
                    let boom_now = if let Some(meta) = entity_meta.get_mut(&mob_id) {
                        if meta.wither_invuln_ticks > 0 {
                            meta.wither_invuln_ticks -= 1;
                            meta.wither_invuln_ticks == 0
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if boom_now {
                        explode_events.push((
                            [entities[i].pos[0], entities[i].pos[1] + 1.5, entities[i].pos[2]],
                            7.0,
                            ExplosionOpts {
                                causes_fire: false,
                                drop_decay: true,
                                is_wither_blue: false,
                                ignore_water: false,
                            },
                        ));
                    }
                }
                if mob_type == MobKind::ZombieVillager {
                    let cur_ct = entity_meta.get(&mob_id).map(|m| m.cure_ticks).unwrap_or(0);
                    if cur_ct > 0 {
                        // Vanilla `getConversionProgress`: 1 tick in 100 looks at up to 14 beds and iron bars
                        // nearby, and each has a 30% chance to save one more tick.
                        let mut extra_step = 0u16;
                        if splitmix64(&mut phys_rng) % 100 == 0 {
                            let near = blocks
                                .iter()
                                .filter(|(bp, blk)| {
                                    (-4..4).contains(&(bp.x - feet_bp.x))
                                        && (-4..4).contains(&(bp.y - feet_bp.y))
                                        && (-4..4).contains(&(bp.z - feet_bp.z))
                                        && matches!(blk, Block::Custom { id, .. } if id == "iron_bars" || id.ends_with("_bed"))
                                })
                                .take(14)
                                .count();
                            for _ in 0..near {
                                extra_step += (splitmix64(&mut phys_rng) % 10 < 3) as u16;
                            }
                        }
                        let finished = if let Some(meta) = entity_meta.get_mut(&mob_id) {
                            meta.cure_ticks = meta.cure_ticks.saturating_sub(1 + extra_step);
                            if meta.cure_ticks == 0 {
                                meta.cured_count = meta.cured_count.saturating_add(1);
                                meta.weakness_ticks = 0;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if finished {
                            mob_type = MobKind::Villager;
                            health = 20.0;
                            max_health = 20.0;
                        }
                    }
                }
                if mob_type == MobKind::Warden && !no_ai {
                    let mut fire_sonic = false;
                    let mut dig_down = false;
                    if let Some(meta) = entity_meta.get_mut(&mob_id) {
                        if meta.warden_sonic_charge > 0 {
                            meta.warden_sonic_charge -= 1;
                            if meta.warden_sonic_charge == 0 {
                                meta.warden_sonic_cd = 60;
                                *meta_flags |= EM_HAS_STATUS;
                                fire_sonic = true;
                            }
                        }
                        if gt % 20 == 0 && meta.warden_anger > 0 {
                            meta.warden_anger -= 1;
                        }
                        if meta.warden_anger == 0 {
                            meta.warden_calm_ticks = meta.warden_calm_ticks.saturating_add(1);
                            if meta.warden_calm_ticks >= 1200 {
                                dig_down = true;
                            }
                        } else {
                            meta.warden_calm_ticks = 0;
                        }
                    }
                    if dig_down {
                        entities[i].alive = false;
                    } else if fire_sonic {
                        let tgt_pref = entity_meta.get(&mob_id).and_then(|m| m.warden_target);
                        let mut best_j: Option<(usize, f64)> = None;
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive { continue; }
                            if !matches!(entities[j].kind, EntityKind::Mob { mob_type: mk2, .. } if mk2 != MobKind::Warden) {
                                continue;
                            }
                            if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Creaking, .. })
                                && entity_meta.get(&entities[j].id).and_then(|m| m.creaking_heart_pos).is_some()
                            {
                                continue;
                            }
                            let hdist = ((entities[j].pos[0] - entities[i].pos[0]).powi(2)
                                + (entities[j].pos[2] - entities[i].pos[2]).powi(2))
                            .sqrt();
                            let vdist = (entities[j].pos[1] - entities[i].pos[1]).abs();
                            if hdist <= 15.0 && vdist <= 20.0 {
                                let score = if tgt_pref == Some(entities[j].id) { 0.0 } else { hdist };
                                if best_j.map_or(true, |(_, bs)| score < bs) {
                                    best_j = Some((j, score));
                                }
                            }
                        }
                        if let Some((j, _)) = best_j {
                            let sdmg = if env.is_hard() { 15.0 } else { 10.0 };
                            let jid = entities[j].id;
                            let mut kb_mult = 1.0_f64;
                            if let EntityKind::Mob { mob_type: tmk, health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                *th -= sdmg;
                                *thc = 10;
                                external_damaged_mobs.push(jid);
                                kb_mult = (1.0 - tmk.knockback_resistance()).clamp(0.0, 1.0);
                            }
                            if kb_mult > 0.0 {
                                let dx = entities[j].pos[0] - entities[i].pos[0];
                                let dz = entities[j].pos[2] - entities[i].pos[2];
                                let hd = (dx * dx + dz * dz).sqrt().max(0.1);
                                entities[j].vel[0] += (dx / hd) * 2.5 * kb_mult;
                                entities[j].vel[1] += 0.5 * kb_mult;
                                entities[j].vel[2] += (dz / hd) * 2.5 * kb_mult;
                                entities[j].on_ground = false;
                            }
                        }
                    }
                }

                // Tick Piglin 120-GT barter admire timer every tick & drop vanilla barter loot!
                if mob_type == MobKind::Piglin && !baby && !no_ai {
                    let finish_barter = if let Some(meta) = entity_meta.get_mut(&mob_id) {
                        if meta.barter_timer > 0 {
                            meta.barter_timer -= 1;
                            meta.barter_timer == 0
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if finish_barter {
                        const BARTER_LOOT: [(&str, u16); 10] = [
                            ("ender_pearl", 3),
                            ("obsidian", 1),
                            ("crying_obsidian", 2),
                            ("quartz", 8),
                            ("gravel", 12),
                            ("soul_sand", 4),
                            ("nether_brick", 4),
                            ("string", 6),
                            ("leather", 3),
                            ("iron_nugget", 18),
                        ];
                        let idx = crate::detmath::pick(gt.wrapping_add(mob_id as u64 * 7), BARTER_LOOT.len());
                        let (item, cnt) = BARTER_LOOT[idx];
                        let bid = *next_entity_id;
                        *next_entity_id += 1;
                        newly_spawned.push(Entity {
                            id: bid,
                            pos: [entities[i].pos[0], entities[i].pos[1] + 1.0, entities[i].pos[2]],
                            vel: [0.06, 0.12, 0.0],
                            kind: EntityKind::Item {
                                name: item.into(),
                                count: cnt,
                            },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                    }
                }

                // Baby Turtle maturation (`baby_grow_ticks >= 24_000`) drops 1x `turtle_scute`!
                if mob_type == MobKind::Turtle && baby && health > 0.0 {
                    let step_grow = if env.random_tick_speed >= 4096 { 240u32 } else { 1u32 };
                    let matured = {
                        let m = entity_meta.entry(mob_id).or_default();
                        m.baby_grow_ticks = m.baby_grow_ticks.saturating_add(step_grow);
                        if m.baby_grow_ticks >= 24_000 {
                            m.baby_grow_ticks = 0;
                            true
                        } else {
                            false
                        }
                    };
                    if matured {
                        baby = false;
                        let sid = *next_entity_id;
                        *next_entity_id += 1;
                        newly_spawned.push(Entity {
                            id: sid,
                            pos: [entities[i].pos[0], entities[i].pos[1] + 0.2, entities[i].pos[2]],
                            vel: [0.0, 0.1, 0.0],
                            kind: EntityKind::Item {
                                name: "turtle_scute".into(),
                                count: 1,
                            },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                    }
                }
                // Guardian (80 GT) & ElderGuardian (60 GT) 3D-LOS laser beam attack (14-block range)!
                if matches!(mob_type, MobKind::Guardian | MobKind::ElderGuardian) && health > 0.0 && !no_ai {
                    let charge_req: u8 = if mob_type == MobKind::ElderGuardian { 60 } else { 80 };
                    let eye_g = [entities[i].pos[0], entities[i].pos[1] + h * 0.5, entities[i].pos[2]];
                    let pref_tid = entity_meta.get(&mob_id).and_then(|m| m.guardian_target);
                    let mut best_j: Option<(usize, f64)> = None;
                    for j in 0..orig_len {
                        if j == i || !entities[j].alive { continue; }
                        if !matches!(entities[j].kind, EntityKind::Mob { mob_type: mk2, .. } if !matches!(mk2, MobKind::Guardian | MobKind::ElderGuardian)) {
                            continue;
                        }
                        let dx = entities[j].pos[0] - entities[i].pos[0];
                        let dy = entities[j].pos[1] - entities[i].pos[1];
                        let dz = entities[j].pos[2] - entities[i].pos[2];
                        let d2 = dx * dx + dy * dy + dz * dz;
                        if d2 <= 196.0 {
                            let eye_t = [entities[j].pos[0], entities[j].pos[1] + entities[j].height() * 0.5, entities[j].pos[2]];
                            if has_blast_los(blocks, eye_g, eye_t) {
                                let score = if pref_tid == Some(entities[j].id) { 0.0 } else { d2 };
                                if best_j.map_or(true, |(_, bs)| score < bs) {
                                    best_j = Some((j, score));
                                }
                            }
                        }
                    }
                    if let Some((j, _)) = best_j {
                        let tid = entities[j].id;
                        let fire_now = {
                            let m = entity_meta.entry(mob_id).or_default();
                            if m.guardian_target != Some(tid) {
                                m.guardian_target = Some(tid);
                                m.guardian_beam_ticks = 1;
                                false
                            } else {
                                m.guardian_beam_ticks = m.guardian_beam_ticks.saturating_add(1);
                                if m.guardian_beam_ticks >= charge_req {
                                    m.guardian_beam_ticks = 0;
                                    true
                                } else {
                                    false
                                }
                            }
                        };
                        if fire_now {
                            let dmg = if mob_type == MobKind::ElderGuardian {
                                if env.is_hard() { 14.0 } else { 10.0 }
                            } else if env.is_hard() {
                                11.0
                            } else {
                                8.0
                            };
                            if let EntityKind::Mob { health: ref mut th, hurt_cooldown: ref mut thc, .. } = &mut entities[j].kind {
                                *th -= dmg;
                                *thc = 10;
                                external_damaged_mobs.push(tid);
                            }
                        }
                    } else if let Some(m) = entity_meta.get_mut(&mob_id) {
                        m.guardian_beam_ticks = 0;
                        m.guardian_target = None;
                    }
                }

                // Wave 19 Gap #4: Totem of Undying resurrection cancels fatal non-void damage!
                let void_y = rules.min_world_y as f64;
                if health <= 0.0 && entities[i].pos[1] >= void_y {
                    let _ = try_totem_resurrection(&mut health, mob_id, entities[i].pos[1], rules, entity_meta, meta_flags);
                }
                // Mob death -> Trial Chamber death effects (Oozing/Weaving/Wind Charged) + Slime split + loot + XP!
                if health <= 0.0 || entities[i].pos[1] < void_y {
                    entities[i].alive = false;
                    if entities[i].pos[1] >= void_y {
                        // 1.21 Oozing death effect: spawns 2 medium Slimes (size=2, HP=4), capped at 24 slimes in 5x5x5!
                        if mob_oozing && mob_type != MobKind::Slime {
                            let dx0 = entities[i].pos[0];
                            let dy0 = entities[i].pos[1];
                            let dz0 = entities[i].pos[2];
                            let nearby_slimes = (0..orig_len)
                                .filter(|&j| {
                                    entities[j].alive
                                        && matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Slime, .. })
                                        && (entities[j].pos[0] - dx0).abs() <= 2.5
                                        && (entities[j].pos[1] - dy0).abs() <= 2.5
                                        && (entities[j].pos[2] - dz0).abs() <= 2.5
                                })
                                .count()
                                + newly_spawned
                                    .iter()
                                    .filter(|e| {
                                        matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Slime, .. })
                                            && (e.pos[0] - dx0).abs() <= 2.5
                                            && (e.pos[1] - dy0).abs() <= 2.5
                                            && (e.pos[2] - dz0).abs() <= 2.5
                                    })
                                    .count();
                            let to_spawn = 24usize.saturating_sub(nearby_slimes).min(2);
                            for k in 0..to_spawn {
                                let sid = *next_entity_id;
                                *next_entity_id += 1;
                                let ox = if k == 0 { -0.25 } else { 0.25 };
                                let mut sl = Entity::new_mob(
                                    sid,
                                    [dx0 + ox, dy0 + 0.1, dz0],
                                    [ox * 0.35, 0.15, 0.0],
                                    MobKind::Slime,
                                );
                                if let EntityKind::Mob { health: ref mut sh, max_health: ref mut smh, .. } = sl.kind {
                                    *sh = 4.0;
                                    *smh = 4.0;
                                }
                                entity_meta.entry(sid).or_default().slime_size = 2;
                                newly_spawned.push(sl);
                            }
                        }
                        // 1.21 Weaving death effect: places 2-3 cobwebs in air blocks around death feet!
                        if mob_weaving {
                            let mut wseed = gt.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (mob_id as u64);
                            let want_webs = 2 + (splitmix64(&mut wseed) % 2) as usize;
                            let mut placed_webs = 0usize;
                            let offsets: [(i32, i32, i32); 9] = [
                                (0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1),
                                (1, 0, 1), (-1, 0, -1), (1, 0, -1), (-1, 0, 1),
                            ];
                            for pass in 0..2 {
                                for &(ox, oy, oz) in &offsets {
                                    if placed_webs >= want_webs {
                                        break;
                                    }
                                    let cp = feet_bp.add(ox, oy, oz);
                                    if !get_block(blocks, cp).is_air() {
                                        continue;
                                    }
                                    let floor_ok = get_block(blocks, cp.offset(Dir::Down)).is_collidable();
                                    if pass == 0 && !floor_ok {
                                        continue;
                                    }
                                    note_dirty_opt(&mut dirty_orig, blocks, cp);
                                    blocks.insert(cp, Block::custom("cobweb", BTreeMap::new()));
                                    changed.push(cp);
                                    vibrations.push((cp, VIB_BLOCK_PLACE));
                                    placed_webs += 1;
                                }
                            }
                        }
                        // 1.21 Wind Charged death effect: 3.5-block Wind Burst on death!
                        if mob_wind_charged && rules.has_wind_charge {
                            wind_bursts.push(([entities[i].pos[0], entities[i].pos[1] + 0.5, entities[i].pos[2]], 3.5));
                            vibrations.push((feet_bp, VIB_EXPLOSION));
                        }
                        // Exact vanilla Slime / MagmaCube splitting on death (2..=4 children) + size-accurate loot & XP!
                        let split_sz = MobKind::slime_size_of(max_health, entity_meta.get(&mob_id));
                        if matches!(mob_type, MobKind::Slime | MobKind::MagmaCube) && split_sz > 1 {
                            spawn_slime_split_children(
                                mob_type,
                                entities[i].pos,
                                split_sz,
                                next_entity_id,
                                entity_meta,
                                &mut phys_rng,
                                &mut newly_spawned,
                            );
                        }
                        {
                            let drop_pos = [entities[i].pos[0], entities[i].pos[1] + 0.2, entities[i].pos[2]];
                            for (loot_item, loot_cnt) in mob_type.death_loot_sized(sheared, on_fire > 0, split_sz) {
                                let lid = *next_entity_id;
                                *next_entity_id += 1;
                                newly_spawned.push(Entity {
                                    id: lid,
                                    pos: drop_pos,
                                    vel: [0.0, 0.05, 0.0],
                                    kind: EntityKind::Item {
                                        name: loot_item.into(),
                                        count: loot_cnt,
                                    },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                            }
                            // Wave 17 Gap #2: Skeleton / Stray / Bogged kills Creeper -> drops 1 of the 12 vanilla Music Discs!
                            if mob_type == MobKind::Creeper {
                                let killed_by_skel = entity_meta
                                    .get(&mob_id)
                                    .and_then(|m| m.last_attacker_kind)
                                    .map(|k| matches!(k, MobKind::Skeleton | MobKind::Stray | MobKind::Bogged))
                                    .unwrap_or(false);
                                if killed_by_skel {
                                    const SKEL_DISCS: [&str; 12] = [
                                        "music_disc_13",
                                        "music_disc_cat",
                                        "music_disc_blocks",
                                        "music_disc_chirp",
                                        "music_disc_far",
                                        "music_disc_mall",
                                        "music_disc_mellohi",
                                        "music_disc_stal",
                                        "music_disc_strad",
                                        "music_disc_ward",
                                        "music_disc_11",
                                        "music_disc_wait",
                                    ];
                                    let disc = SKEL_DISCS[crate::detmath::pick(splitmix64(&mut phys_rng).wrapping_add(mob_id as u64), SKEL_DISCS.len())];
                                    let did = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: did,
                                        pos: drop_pos,
                                        vel: [0.0, 0.06, 0.0],
                                        kind: EntityKind::Item {
                                            name: disc.into(),
                                            count: 1,
                                        },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                }
                            }
                            // Wave 18 Gap #1: Witch killed mid-drink drops its held potion!
                            if mob_type == MobKind::Witch {
                                if let Some(pot) = entity_meta
                                    .get(&mob_id)
                                    .filter(|m| m.witch_drink_ticks > 0)
                                    .and_then(|m| m.witch_drinking_potion.clone())
                                {
                                    let pid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: pid,
                                        pos: drop_pos,
                                        vel: [0.0, 0.06, 0.0],
                                        kind: EntityKind::Item {
                                            name: format!("potion_{}", pot),
                                            count: 1,
                                        },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                }
                            }
                            if mob_type.is_mount() {
                                let drops = entity_meta.get(&mob_id).map(EntityMeta::mount_drops).unwrap_or_default();
                                for (name, count) in drops {
                                    let did = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: did,
                                        pos: drop_pos,
                                        vel: [0.0, 0.06, 0.0],
                                        kind: EntityKind::Item { name, count },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                }
                            }
                            // Wave 18 Gap #9: Enderman killed while holding a block drops that block!
                            if mob_type == MobKind::Enderman {
                                if let Some(held) = entity_meta
                                    .get(&mob_id)
                                    .and_then(|m| m.enderman_held_block.clone())
                                {
                                    let hid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: hid,
                                        pos: drop_pos,
                                        vel: [0.0, 0.06, 0.0],
                                        kind: EntityKind::Item {
                                            name: held,
                                            count: 1,
                                        },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                }
                            }
                            // Wave 18 Gap #4: ZombifiedPiglin cross-version angry XP & rare gold_ingot drop
                            // (Java 1.16–1.21.4/Bedrock: angry environmental deaths drop XP + gold_ingot; Java 26.1: requires player kill!)
                            let xp = if mob_type == MobKind::ZombifiedPiglin {
                                let (was_angry, was_player) = entity_meta
                                    .get(&mob_id)
                                    .map(|m| (m.zombified_piglin_anger > 0, m.last_hurt_by_player_ticks > 0))
                                    .unwrap_or((false, false));
                                let allow_xp = was_player || (was_angry && rules.zombified_piglin_angry_xp_drop);
                                if allow_xp {
                                    let gid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: gid,
                                        pos: drop_pos,
                                        vel: [0.0, 0.06, 0.0],
                                        kind: EntityKind::Item {
                                            name: "gold_ingot".into(),
                                            count: 1,
                                        },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                    if baby { 12 } else { 5 }
                                } else {
                                    0
                                }
                            } else {
                                mob_type.xp_value_sized(split_sz)
                            };
                            if xp > 0 {
                                let mut intercepted = false;
                                if fast_flags.has_sculk_catalyst && rules.has_sculk {
                                    let rad = rules.sculk_catalyst_radius as f64;
                                    let rad2 = rad * rad;
                                    let mut best_cat: Option<(f64, Pos)> = None;
                                    for (&cp, cb) in blocks.iter() {
                                        if matches!(cb, Block::Custom { id, .. } if id == "sculk_catalyst") {
                                            let dx = (cp.x as f64 + 0.5) - drop_pos[0];
                                            let dy = (cp.y as f64 + 0.5) - drop_pos[1];
                                            let dz = (cp.z as f64 + 0.5) - drop_pos[2];
                                            let d2 = dx * dx + dy * dy + dz * dz;
                                            if d2 <= rad2 && best_cat.map(|(bd, _)| d2 < bd).unwrap_or(true) {
                                                best_cat = Some((d2, cp));
                                            }
                                        }
                                    }
                                    if let Some((_, cat_pos)) = best_cat {
                                        intercepted = true;
                                        if let Some(ex) = extra.as_deref_mut() {
                                            let dbp = Pos::new(
                                                drop_pos[0].floor() as i32,
                                                drop_pos[1].floor() as i32,
                                                drop_pos[2].floor() as i32,
                                            );
                                            ex.catalyst_kills.push((cat_pos, dbp, xp));
                                        }
                                    }
                                }
                                if !intercepted {
                                    let xid = *next_entity_id;
                                    *next_entity_id += 1;
                                    newly_spawned.push(Entity {
                                        id: xid,
                                        pos: drop_pos,
                                        vel: [0.0, 0.08, 0.0],
                                        kind: EntityKind::XpOrb { value: xp },
                                        age: 0,
                                        on_ground: false,
                                        alive: true,
                                    });
                                }
                            }
                        }
                    }
                } else {
                    entities[i].kind = EntityKind::Mob {
                        mob_type,
                        health,
                        max_health,
                        sheared,
                        baby,
                        ai_timer,
                        fall_distance,
                        hurt_cooldown,
                        on_fire,
                    };
                }
            }
            EntityDispatch::Boat => {
                let boat_id = entities[i].id;
                let has_chest = matches!(&entities[i].kind, EntityKind::Boat { inventory: Some(_), .. });
                let max_seats: usize = if has_chest { 1 } else { 2 };
                // Auto-mount colliding living mobs (2 seats for normal Boat, 1 for Chest Boat!)
                if orig_len > 1 {
                    let (p1, p2) = entity_meta
                        .get(&boat_id)
                        .map(|m| (m.passenger, m.passenger2))
                        .unwrap_or((None, None));
                    let cur_seats = (p1.is_some() as usize) + (p2.is_some() as usize);
                    if cur_seats < max_seats {
                        let (bx, by, bz) = (entities[i].pos[0], entities[i].pos[1], entities[i].pos[2]);
                        let mut seats_left = max_seats - cur_seats;
                        for j in 0..orig_len {
                            if seats_left == 0 {
                                break;
                            }
                            if j == i || !entities[j].alive {
                                continue;
                            }
                            if let EntityKind::Mob { mob_type, .. } = entities[j].kind {
                                if matches!(mob_type, MobKind::IronGolem | MobKind::Shulker) {
                                    continue;
                                }
                                let mid = entities[j].id;
                                let blocked = entity_meta
                                    .get(&mid)
                                    .map(|m| m.vehicle.is_some() || m.dismount_cooldown > 0)
                                    .unwrap_or(false);
                                if blocked {
                                    continue;
                                }
                                if (entities[j].pos[0] - bx).abs() < 1.0
                                    && (entities[j].pos[2] - bz).abs() < 1.0
                                    && (entities[j].pos[1] - by).abs() < 0.9
                                {
                                    let bm = entity_meta.entry(boat_id).or_default();
                                    if bm.passenger.is_none() {
                                        bm.passenger = Some(mid);
                                    } else if bm.passenger2.is_none() && max_seats >= 2 {
                                        bm.passenger2 = Some(mid);
                                    } else {
                                        break;
                                    }
                                    entity_meta.entry(mid).or_default().vehicle = Some(boat_id);
                                    *meta_flags |= EM_HAS_PASSENGER;
                                    seats_left -= 1;
                                }
                            }
                        }
                    }
                }

                let cur_bp = entities[i].block_pos();
                let cur_blk = get_block(blocks, cur_bp);
                let below_bp = cur_bp.offset(Dir::Down);
                let below_blk = get_block(blocks, below_bp);
                let bubble_dir = match (cur_blk, below_blk) {
                    (Block::BubbleColumn { upward }, _) => Some(*upward),
                    (_, Block::BubbleColumn { upward }) if cur_blk.is_air() || cur_blk.is_water() => Some(*upward),
                    _ => None,
                };
                if let Some(upward) = bubble_dir {
                    let bticks = {
                        let bm = entity_meta.entry(boat_id).or_default();
                        bm.boat_bubble_ticks = bm.boat_bubble_ticks.saturating_add(1);
                        bm.boat_bubble_ticks
                    };
                    if upward {
                        entities[i].vel[1] = (entities[i].vel[1] + 0.06).clamp(-0.1, 0.16);
                    } else if bticks >= 60 {
                        entities[i].vel[1] = (entities[i].vel[1] - 0.08).max(-0.35);
                    } else {
                        entities[i].vel[1] = (entities[i].vel[1] - 0.015).max(-0.08);
                    }
                    if bticks >= 60 {
                        let (ep1, ep2) = {
                            let bm = entity_meta.entry(boat_id).or_default();
                            (bm.passenger.take(), bm.passenger2.take())
                        };
                        for pid in [ep1, ep2].into_iter().flatten() {
                            let pm = entity_meta.entry(pid).or_default();
                            pm.vehicle = None;
                            pm.dismount_cooldown = 20;
                            *meta_flags |= EM_HAS_STATUS;
                            if let Some(pe) = entities.iter_mut().find(|e| e.id == pid && e.alive) {
                                pe.pos[1] += 0.5;
                                pe.vel[1] = if upward { 0.25 } else { 0.1 };
                                pe.on_ground = false;
                            }
                        }
                    }
                } else {
                    if let Some(bm) = entity_meta.get_mut(&boat_id) {
                        bm.boat_bubble_ticks = 0;
                    }
                    if cur_blk.is_water() {
                        entities[i].vel[1] = (entities[i].vel[1] + 0.04).clamp(-0.1, 0.12);
                        let flow = fluid_flow_vector(blocks, cur_bp);
                        entities[i].vel[0] += flow[0] * 1.2;
                        entities[i].vel[2] += flow[2] * 1.2;
                    } else {
                        entities[i].vel[1] -= 0.04;
                    }
                }

                // Exact Mojang Boat propulsion: 0.04 rowing thrust applied BEFORE ground/water slipperiness!
                // Blue Ice (0.989): 0.04*0.989/(1-0.989) = 3.60 blk/GT (72 m/s) | Packed Ice (0.98): 1.96 blk/GT (39.2 m/s)!
                let thrust = entity_meta
                    .get(&boat_id)
                    .map(|m| m.boat_thrust)
                    .unwrap_or([0.0, 0.0]);
                if thrust[0].abs() > 1e-6 || thrust[1].abs() > 1e-6 {
                    let tmag = ((thrust[0] as f64).powi(2) + (thrust[1] as f64).powi(2)).sqrt().max(1.0);
                    entities[i].vel[0] += (thrust[0] as f64 / tmag) * 0.04;
                    entities[i].vel[2] += (thrust[1] as f64 / tmag) * 0.04;
                }

                // Sub-step high-speed Blue-Ice boats (> 0.45 blk/GT) so they never tunnel through walls!
                let b_hspd = (entities[i].vel[0].powi(2) + entities[i].vel[2].powi(2)).sqrt();
                let b_sub = ((b_hspd / 0.45).ceil() as usize).clamp(1, 16);
                if b_sub > 1 {
                    let orig_vx = entities[i].vel[0];
                    let orig_vy = entities[i].vel[1];
                    let orig_vz = entities[i].vel[2];
                    let step_vx = orig_vx / (b_sub as f64);
                    let step_vy = orig_vy / (b_sub as f64);
                    let step_vz = orig_vz / (b_sub as f64);
                    let mut hit_x = false;
                    let mut hit_z = false;
                    for _ in 0..b_sub {
                        entities[i].vel[0] = if hit_x { 0.0 } else { step_vx };
                        entities[i].vel[1] = step_vy;
                        entities[i].vel[2] = if hit_z { 0.0 } else { step_vz };
                        move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                        if !hit_x && step_vx.abs() > 1e-6 && entities[i].vel[0].abs() < 1e-6 {
                            hit_x = true;
                        }
                        if !hit_z && step_vz.abs() > 1e-6 && entities[i].vel[2].abs() < 1e-6 {
                            hit_z = true;
                        }
                    }
                    entities[i].vel[0] = if hit_x { 0.0 } else { orig_vx };
                    if !entities[i].on_ground {
                        entities[i].vel[1] = orig_vy;
                    }
                    entities[i].vel[2] = if hit_z { 0.0 } else { orig_vz };
                } else {
                    move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                }

                // Vanilla Boat.getGroundFriction(): average slipperiness across 1.375x1.375 footprint (0.90 in water)!
                let slip = if entities[i].on_ground {
                    let bhw = entities[i].half_width();
                    let gy = (entities[i].pos[1] - 0.05).floor() as i32;
                    let gx0 = (entities[i].pos[0] - bhw).floor() as i32;
                    let gx1 = (entities[i].pos[0] + bhw).floor() as i32;
                    let gz0 = (entities[i].pos[2] - bhw).floor() as i32;
                    let gz1 = (entities[i].pos[2] + bhw).floor() as i32;
                    let mut sum = 0.0_f64;
                    let mut cnt = 0usize;
                    for gx in gx0..=gx1 {
                        for gz in gz0..=gz1 {
                            let b = get_block(blocks, Pos::new(gx, gy, gz));
                            if b.is_collidable() {
                                sum += b.slipperiness() as f64;
                                cnt += 1;
                            }
                        }
                    }
                    if cnt > 0 { sum / (cnt as f64) } else { 0.6 }
                } else if cur_blk.is_water() {
                    0.90
                } else {
                    0.95
                };
                entities[i].vel[0] *= slip;
                entities[i].vel[1] *= 0.95;
                entities[i].vel[2] *= slip;
            }
            EntityDispatch::ItemFrame => {
                // Stationary wall-mounted entity
            }
            EntityDispatch::ArmorStand => {
                let cur_bp = entities[i].block_pos();
                if matches!(get_block(blocks, cur_bp), Block::Fluid { kind: FluidKind::Lava, .. }) {
                    entities[i].alive = false;
                    continue;
                }
                entities[i].vel[1] -= 0.04;
                let flow = fluid_flow_vector(blocks, cur_bp);
                entities[i].vel[0] += flow[0] * 1.25;
                entities[i].vel[1] = (entities[i].vel[1] + flow[1]).clamp(-0.6, 0.45);
                entities[i].vel[2] += flow[2] * 1.25;
                move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                let slip = if entities[i].on_ground {
                    get_block(blocks, cur_bp.offset(Dir::Down)).slipperiness() as f64 * 0.91
                } else {
                    0.98
                };
                entities[i].vel[0] *= slip;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= slip;
            }
            EntityDispatch::XpOrb => {
                if entities[i].age >= 6000 {
                    entities[i].alive = false;
                    continue;
                }
                let cur_bp = entities[i].block_pos();
                if matches!(get_block(blocks, cur_bp), Block::Fluid { kind: FluidKind::Lava, .. }) {
                    entities[i].alive = false;
                    continue;
                }
                // Wave 20 Gap #10: XpOrb merging within 0.5 blocks (`d2 <= 0.25`)!
                let opos = entities[i].pos;
                let mut merged_val = 0u16;
                for j in (i + 1)..orig_len {
                    if !entities[j].alive { continue; }
                    if let EntityKind::XpOrb { value: ov } = entities[j].kind {
                        let d2 = (entities[j].pos[0] - opos[0]).powi(2)
                            + (entities[j].pos[1] - opos[1]).powi(2)
                            + (entities[j].pos[2] - opos[2]).powi(2);
                        if d2 <= 0.25 {
                            merged_val = merged_val.saturating_add(ov);
                            entities[j].alive = false;
                            if let Some(ex) = extra.as_deref_mut() {
                                ex.entities_changed = true;
                            }
                        }
                    }
                }
                if merged_val > 0 {
                    if let EntityKind::XpOrb { value: ref mut v } = entities[i].kind {
                        *v = v.saturating_add(merged_val);
                    }
                }
                // Wave 20 Gap #10: Player attraction within 8.0 blocks & pickup within 0.8 blocks (feeds Mending!)
                if let Some(pp) = env.player_pos {
                    let dx = pp[0] - opos[0];
                    let dy = (pp[1] + 0.5) - opos[1];
                    let dz = pp[2] - opos[2];
                    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                    if dist <= 0.8 {
                        let orb_val = match entities[i].kind {
                            EntityKind::XpOrb { value } => value as u32,
                            _ => 0,
                        };
                        entities[i].alive = false;
                        if let Some(ex) = extra.as_deref_mut() {
                            ex.xp_collected = ex.xp_collected.saturating_add(orb_val);
                            ex.entities_changed = true;
                        }
                        continue;
                    } else if dist <= 8.0 {
                        let f = 1.0 - (dist / 8.0);
                        let pull = 0.1 * f * f;
                        entities[i].vel[0] += (dx / dist) * pull;
                        entities[i].vel[1] += (dy / dist) * pull;
                        entities[i].vel[2] += (dz / dist) * pull;
                    }
                }
                entities[i].vel[1] -= 0.03;
                let flow = fluid_flow_vector(blocks, cur_bp);
                entities[i].vel[0] += flow[0] * 1.3;
                entities[i].vel[1] = (entities[i].vel[1] + flow[1]).clamp(-0.4, 0.35);
                entities[i].vel[2] += flow[2] * 1.3;
                move_entity_with_collisions(&mut entities[i], blocks, if changed.is_empty() { fg_opt } else { None });
                entities[i].vel[0] *= 0.92;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= 0.92;
            }
            EntityDispatch::EndCrystal => {
                // Stationary explosive crystal + 10-GT 32-block boss healing beam!
                entities[i].vel = [0.0, 0.0, 0.0];
                if gt % 10 == 0 {
                    let cpos = entities[i].pos;
                    let mut best_boss: Option<(usize, f64, Pos)> = None;
                    for j in 0..orig_len {
                        if j == i || !entities[j].alive { continue; }
                        if matches!(entities[j].kind, EntityKind::Mob { mob_type: MobKind::Wither, .. }) {
                            let dx = entities[j].pos[0] - cpos[0];
                            let dy = entities[j].pos[1] - cpos[1];
                            let dz = entities[j].pos[2] - cpos[2];
                            let d2 = dx * dx + dy * dy + dz * dz;
                            if d2 <= 1024.0 && best_boss.map_or(true, |(_, bd, _)| d2 < bd) {
                                best_boss = Some((j, d2, entities[j].block_pos()));
                            }
                        }
                    }
                    let new_target = if let Some((j, _, bpos)) = best_boss {
                        if let EntityKind::Mob { health: ref mut bh, max_health: bmh, .. } = &mut entities[j].kind {
                            if *bh > 0.0 && *bh < *bmh {
                                *bh = (*bh + 1.0).min(*bmh);
                            }
                        }
                        Some(bpos)
                    } else {
                        None
                    };
                    if let EntityKind::EndCrystal { ref mut beam_target, .. } = entities[i].kind {
                        *beam_target = new_target;
                    }
                }
            }
            EntityDispatch::AreaEffectCloud => {
                // Wave 19 Gap #1: Lingering Potion / Dragon Breath / Status-Creeper AreaEffectCloud!
                entities[i].vel = [0.0, 0.0, 0.0];
                let cid = entities[i].id;
                let cpos = entities[i].pos;
                let cage = entities[i].age;
                let (eff, mut rad, rpt, rou, dur, wt, reap, is_db) = match &entities[i].kind {
                    EntityKind::AreaEffectCloud {
                        effect,
                        radius,
                        radius_per_tick,
                        radius_on_use,
                        duration,
                        wait_time,
                        reapplication_delay,
                        is_dragon_breath,
                    } => (
                        effect.clone(),
                        *radius,
                        *radius_per_tick,
                        *radius_on_use,
                        *duration,
                        *wait_time,
                        *reapplication_delay,
                        *is_dragon_breath,
                    ),
                    _ => continue,
                };
                if cage >= (wt as u64) + (dur as u64) {
                    entities[i].alive = false;
                    continue;
                }
                if cage > wt as u64 {
                    rad += rpt;
                }
                if rad < 0.5 {
                    entities[i].alive = false;
                    continue;
                }
                let check_cadence: u64 = if is_db { 10 } else { 5 };
                if cage >= wt as u64 && (cage - wt as u64) % check_cadence == 0 {
                    let mut hit_any = false;
                    for j in 0..orig_len {
                        if j == i || !entities[j].alive { continue; }
                        if !matches!(entities[j].kind, EntityKind::Mob { .. }) { continue; }
                        let dx = entities[j].pos[0] - cpos[0];
                        let dy = entities[j].pos[1] - cpos[1];
                        let dz = entities[j].pos[2] - cpos[2];
                        if dx * dx + dz * dz > (rad as f64) * (rad as f64) || dy < -0.75 || dy > 1.75 {
                            continue;
                        }
                        let tid = entities[j].id;
                        let ready = entity_meta
                            .get(&cid)
                            .and_then(|m| m.cloud_victims.get(&tid).copied())
                            .map(|next_gt| gt >= next_gt)
                            .unwrap_or(true);
                        if !ready { continue; }
                        let mut applied = false;
                        if let EntityKind::Mob { mob_type: mk, health: ref mut mh, max_health: mmh, hurt_cooldown: ref mut mhc, .. } = &mut entities[j].kind {
                            if is_db {
                                let dmg = if *mk == MobKind::Witch { 6.0 * 0.15 } else { 6.0 };
                                apply_damage_with_status(dmg, mh, tid, false, entity_meta);
                                *mhc = 10;
                                external_damaged_mobs.push(tid);
                                applied = true;
                            } else if eff.contains("harming") {
                                if mk.is_undead_mob() {
                                    *mh = (*mh + 3.0).min(*mmh);
                                } else {
                                    let dmg = if *mk == MobKind::Witch { 3.0 * 0.15 } else { 3.0 };
                                    apply_damage_with_status(dmg, mh, tid, false, entity_meta);
                                    *mhc = 10;
                                    external_damaged_mobs.push(tid);
                                }
                                applied = true;
                            } else if eff.contains("healing") {
                                if mk.is_undead_mob() {
                                    apply_damage_with_status(3.0, mh, tid, false, entity_meta);
                                    *mhc = 10;
                                    external_damaged_mobs.push(tid);
                                } else {
                                    *mh = (*mh + 2.0).min(*mmh);
                                }
                                applied = true;
                            } else if eff.contains("poison") {
                                if !is_poison_immune(*mk) {
                                    entity_meta.entry(tid).or_default().poison_ticks = 225; // 1/4 of 900 GT!
                                    *meta_flags |= EM_HAS_STATUS;
                                    applied = true;
                                }
                            } else if eff.contains("slowness") {
                                entity_meta.entry(tid).or_default().slowness_ticks = 450; // 1/4 of 1800 GT!
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("weakness") {
                                entity_meta.entry(tid).or_default().weakness_ticks = 450;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("regeneration") {
                                if !mk.is_undead_mob() {
                                    entity_meta.entry(tid).or_default().regeneration_ticks = 225;
                                    *meta_flags |= EM_HAS_STATUS;
                                    applied = true;
                                }
                            } else if eff.contains("swiftness") {
                                entity_meta.entry(tid).or_default().swiftness_ticks = 900;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("strength") {
                                entity_meta.entry(tid).or_default().strength_ticks = 900;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("resistance") {
                                entity_meta.entry(tid).or_default().resistance_ticks = 450;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("fire_resistance") {
                                entity_meta.entry(tid).or_default().fire_resistance_ticks = 900;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("water_breathing") {
                                entity_meta.entry(tid).or_default().water_breathing_ticks = 900;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("wither") {
                                entity_meta.entry(tid).or_default().wither_ticks = 200;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("oozing") && rules.has_trial_spawner && *mk != MobKind::Slime {
                                entity_meta.entry(tid).or_default().oozing_ticks = 900;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("weaving") && rules.has_trial_spawner {
                                entity_meta.entry(tid).or_default().weaving_ticks = 900;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("wind_charged") && rules.has_trial_spawner {
                                entity_meta.entry(tid).or_default().wind_charged_ticks = 900;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            } else if eff.contains("infested") && rules.has_trial_spawner && *mk != MobKind::Silverfish {
                                entity_meta.entry(tid).or_default().infested_ticks = 900;
                                *meta_flags |= EM_HAS_STATUS;
                                applied = true;
                            }
                        }
                        if applied {
                            entity_meta.entry(cid).or_default().cloud_victims.insert(tid, gt + (reap as u64));
                            rad += rou;
                            hit_any = true;
                            if rad < 0.5 {
                                entities[i].alive = false;
                                break;
                            }
                        }
                    }
                    let _ = hit_any;
                }
                if entities[i].alive {
                    if let EntityKind::AreaEffectCloud { ref mut radius, .. } = entities[i].kind {
                        *radius = rad;
                    }
                }
            }
            EntityDispatch::EvokerFangs => {
                // Wave 19 Gap #3: EvokerFangs warmup -> 22-GT snap (`6.0 HP` armor-piercing magic at `life == 14`, ignores Illagers & owner)!
                entities[i].vel = [0.0, 0.0, 0.0];
                let fpos = entities[i].pos;
                let (mut wu, mut lf, owner_id) = match entities[i].kind {
                    EntityKind::EvokerFangs { warmup, life, owner_id } => (warmup, life, owner_id),
                    _ => continue,
                };
                if wu > 0 {
                    wu -= 1;
                } else {
                    if lf == 14 {
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive || entities[j].id == owner_id { continue; }
                            let tid = entities[j].id;
                            let epos = entities[j].pos;
                            if let EntityKind::Mob { mob_type: mk, health: ref mut mh, hurt_cooldown: ref mut mhc, .. } = &mut entities[j].kind {
                                if matches!(mk, MobKind::Evoker | MobKind::Vindicator | MobKind::Pillager | MobKind::Ravager | MobKind::Vex) {
                                    continue;
                                }
                                let dx = (epos[0] - fpos[0]).abs();
                                let dy = epos[1] - fpos[1];
                                let dz = (epos[2] - fpos[2]).abs();
                                if dx <= 0.8 && dz <= 0.8 && dy >= -0.4 && dy <= 1.6 {
                                    // 6.0 HP armor-piercing magic (bypasses armor, honors Resistance/Absorption/Witch 85% magic resist)
                                    let dmg = if *mk == MobKind::Witch { 6.0 * 0.15 } else { 6.0 };
                                    apply_damage_with_status(dmg, mh, tid, false, entity_meta);
                                    *mhc = 10;
                                    external_damaged_mobs.push(tid);
                                }
                            }
                        }
                    }
                    if lf <= 1 {
                        entities[i].alive = false;
                        continue;
                    }
                    lf -= 1;
                }
                if let EntityKind::EvokerFangs { ref mut warmup, ref mut life, .. } = entities[i].kind {
                    *warmup = wu;
                    *life = lf;
                }
            }
        }
    }

    // Detect grounded entities standing on `big_dripleaf[tilt="none"]` -> triggers 10-GT unstable tilt in Simulator!
    if fast_flags.has_big_dripleaf && rules.has_big_dripleaf {
        if let Some(ex) = extra.as_deref_mut() {
            for e in entities.iter() {
                if !e.alive
                    || !e.on_ground
                    || matches!(e.kind, EntityKind::ItemFrame { .. } | EntityKind::EndCrystal { .. } | EntityKind::XpOrb { .. })
                {
                    continue;
                }
                let fbp = e.block_pos();
                let bbp = Pos::new(
                    e.pos[0].floor() as i32,
                    (e.pos[1] - 0.08).floor() as i32,
                    e.pos[2].floor() as i32,
                );
                for cand in [fbp, bbp] {
                    if let Block::Custom { id, props, .. } = get_block(blocks, cand) {
                        if id == "big_dripleaf" && props.get("tilt").map(String::as_str).unwrap_or("none") == "none" {
                            if !ex.dripleaf_stepped.contains(&cand) {
                                ex.dripleaf_stepped.push(cand);
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

    // Detect alive Mob / ArmorStand standing on Redstone Ore / Deepslate Redstone Ore -> silent `lit="true"` BUD (ZERO Sculk vibration)!
    if fast_flags.has_redstone_ore {
        let mut ore_hits: Vec<Pos> = Vec::new();
        for e in entities.iter() {
            if !e.alive || !matches!(e.kind, EntityKind::Mob { .. } | EntityKind::ArmorStand) {
                continue;
            }
            let bbp = Pos::new(
                e.pos[0].floor() as i32,
                (e.pos[1] - 0.08).floor() as i32,
                e.pos[2].floor() as i32,
            );
            if get_block(blocks, bbp).is_redstone_ore() {
                if let Block::Custom { props, .. } = get_block(blocks, bbp) {
                    if props.get("lit").map(String::as_str) != Some("true") && !ore_hits.contains(&bbp) {
                        ore_hits.push(bbp);
                    }
                }
            }
        }
        for op in ore_hits {
            note_dirty_opt(&mut dirty_orig, blocks, op);
            if let Some(Block::Custom { props, .. }) = blocks.get_mut(&op) {
                props.insert("lit".into(), "true".into());
            }
            changed.push(op);
            if let Some(ex) = extra.as_deref_mut() {
                ex.redstone_ore_lit.push(op);
            }
        }
    }

    let had_newly_spawned = !newly_spawned.is_empty();
    if had_newly_spawned {
        entities.extend(newly_spawned);
    }

    // Sync riding passengers (both seat 1 and Boat seat 2) to their Minecart / Boat vehicle position!
    if (*meta_flags & EM_HAS_PASSENGER) != 0 && !entity_meta.is_empty() {
        let mut vehicle_syncs: Vec<(u32, [f64; 3], [f64; 3])> = Vec::new();
        for v in entities.iter() {
            if !v.alive {
                continue;
            }
            let Some(m) = entity_meta.get(&v.id) else {
                continue;
            };
            let y_off = match v.kind {
                EntityKind::Minecart { .. } => 0.35,
                EntityKind::Boat { .. } => 0.25,
                EntityKind::Mob { mob_type: MobKind::Horse, .. } => 1.44375,
                EntityKind::Mob { mob_type: MobKind::Donkey, .. } => 1.1125,
                EntityKind::Mob { mob_type: MobKind::Mule, .. } => 1.2125,
                EntityKind::Mob { mob_type: MobKind::Llama | MobKind::TraderLlama, .. } => 1.37,
                EntityKind::Mob { mob_type: MobKind::Camel, .. } => (v.height_with_meta(Some(m)) - 0.375).max(0.5),
                _ => 0.5,
            };
            // Camels seat the driver ahead of the hump and the second rider behind it.
            let camel = matches!(v.kind, EntityKind::Mob { mob_type: MobKind::Camel, .. });
            let (front, back) = if camel { (0.5, -0.7) } else { (0.0, -0.2) };
            if let Some(pid) = m.passenger {
                vehicle_syncs.push((pid, [v.pos[0], v.pos[1] + y_off, v.pos[2] + front], v.vel));
            }
            if let Some(pid2) = m.passenger2 {
                vehicle_syncs.push((pid2, [v.pos[0], v.pos[1] + y_off, v.pos[2] + back], v.vel));
            }
        }
        for (pid, ppos, pvel) in vehicle_syncs {
            if let Some(pe) = entities.iter_mut().find(|e| e.id == pid && e.alive) {
                pe.pos = ppos;
                pe.vel = pvel;
                pe.on_ground = false;
                if let EntityKind::Mob { fall_distance, .. } = &mut pe.kind {
                    *fall_distance = 0.0;
                }
            }
        }
    }

    // Nether & End Portal crossing + outside-only portal cooldown (O(1) bitmask skip when no portals/cooldowns!)
    if fast_flags.has_nether_portal || fast_flags.has_end_portal || (*meta_flags & EM_HAS_PORTAL_CD) != 0 {
        let mut any_cd = false;
        for e in entities.iter() {
            if !e.alive || matches!(e.kind, EntityKind::ItemFrame { .. }) {
                continue;
            }
            let bp = e.block_pos();
            let (in_nether_portal, in_end_portal) = if fast_flags.has_nether_portal || fast_flags.has_end_portal {
                match get_block(blocks, bp) {
                    Block::Custom { id, .. } if fast_flags.has_nether_portal && id == "nether_portal" => (true, false),
                    Block::Custom { id, .. } if fast_flags.has_end_portal && id == "end_portal" => (false, true),
                    _ => (false, false),
                }
            } else {
                (false, false)
            };
            if in_nether_portal || in_end_portal {
                let meta = entity_meta.entry(e.id).or_default();
                if meta.portal_cooldown == 0 {
                    meta.portal_cooldown = if matches!(e.kind, EntityKind::Mob { .. }) { 300 } else { 10 };
                    if in_nether_portal {
                        portal_triggers.push((bp, e.kind_name().to_string()));
                    } else if let Some(ex) = extra.as_deref_mut() {
                        ex.end_portal_transfers.push((bp, e.kind_name().to_string()));
                    }
                }
                any_cd = true;
            } else if let Some(meta) = entity_meta.get_mut(&e.id) {
                if meta.portal_cooldown > 0 {
                    meta.portal_cooldown -= 1;
                    if meta.portal_cooldown > 0 {
                        any_cd = true;
                    }
                }
            }
        }
        if any_cd {
            *meta_flags |= EM_HAS_PORTAL_CD;
        } else {
            *meta_flags &= !EM_HAS_PORTAL_CD;
        }
    }

    if !wind_bursts.is_empty() {
        apply_wind_bursts(
            &wind_bursts,
            blocks,
            inventories,
            entities,
            next_entity_id,
            entity_meta,
            meta_flags,
            &mut changed,
            &mut vibrations,
            dirty_orig.as_deref_mut(),
            extra.as_deref_mut(),
        );
    }

    // Execute queued TNT (4.0), End Crystal (6.0), Wither (7.0) & Blue/Black Wither Skull (1.0) explosions!
    for &(center, power, eopts) in &explode_events {
        let (rec, ch) = execute_explosion_ex(
            gt,
            center,
            power,
            eopts,
            &mut phys_rng,
            blocks,
            waterlogged,
            Some(inventories),
            entities,
            Some(entity_meta),
            next_entity_id,
            dirty_orig.as_deref_mut(),
        );
        let bp = Pos::new(center[0].floor() as i32, center[1].floor() as i32, center[2].floor() as i32);
        vibrations.push((bp, VIB_EXPLOSION));
        explosions.push(rec);
        changed.extend(ch);
    }

    // Prune metadata for dead entities & skip `entities.retain` when 0 entities died!
    let mut any_dead = false;
    for e in entities.iter() {
        if !e.alive {
            any_dead = true;
            entity_meta.remove(&e.id);
        }
    }
    if any_dead {
        entities.retain(|e| e.alive);
    }
    if let Some(ex) = extra.as_deref_mut() {
        ex.entities_changed = any_dead || had_newly_spawned || !explosions.is_empty() || !wind_bursts.is_empty();
    }

    (changed, explosions, vibrations)
}

#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_wind_bursts(
    wind_bursts: &[([f64; 3], f64)],
    blocks: &mut BTreeMap<Pos, Block>,
    inventories: &mut BTreeMap<Pos, Inventory>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    entity_meta: &mut FastMap<u32, EntityMeta>,
    meta_flags: &mut u8,
    changed: &mut Vec<Pos>,
    vibrations: &mut Vec<(Pos, u8)>,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
    mut extra: Option<&mut PhysicsStepExtra>,
) {
    for &(wpos, block_radius) in wind_bursts {
        // Exact Java 1.21+ Wind Charge burst: player 2.5 / Breeze 3.0 / Wind Charged 3.5 block radius,
        // records wind_launch_y so landing at/above launch Y takes 0 fall damage while preserving Mace fall_distance!
        let entity_reach = (block_radius * 0.96).max(2.4);
        for e in entities.iter_mut() {
            if !e.alive || matches!(e.kind, EntityKind::ItemFrame { .. }) {
                continue;
            }
            let dx = e.pos[0] - wpos[0];
            let dy = e.pos[1] - wpos[1];
            let dz = e.pos[2] - wpos[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist <= entity_reach {
                let scale = (1.0 - dist / entity_reach).max(0.2);
                let inv_d = if dist > 1e-4 { 1.0 / dist } else { 0.0 };
                e.vel[0] += dx * inv_d * scale * 0.72;
                e.vel[1] = e.vel[1].max(0.0) + scale * 1.05;
                e.vel[2] += dz * inv_d * scale * 0.72;
                e.on_ground = false;
                if let EntityKind::Mob { fall_distance, .. } = &mut e.kind {
                    *fall_distance = 0.0;
                    *meta_flags |= EM_HAS_STATUS;
                    let meta = entity_meta.entry(e.id).or_default();
                    meta.wind_launch_y = Some(e.pos[1]);
                }
            }
        }
        let cx = wpos[0].floor() as i32;
        let cy = wpos[1].floor() as i32;
        let cz = wpos[2].floor() as i32;
        let r_i = (block_radius.ceil() as i32).clamp(2, 4);
        let mut shattered_drops: Vec<(Pos, String, u16)> = Vec::new();
        for dx in -r_i..=r_i {
            for dy in -r_i..=r_i {
                for dz in -r_i..=r_i {
                    let bp = Pos::new(cx + dx, cy + dy, cz + dz);
                    let bc = bp.center();
                    let d2 = (bc[0] - wpos[0]).powi(2) + (bc[1] - wpos[1]).powi(2) + (bc[2] - wpos[2]).powi(2);
                    if d2 > block_radius * block_radius {
                        continue;
                    }
                    let mut toggled = false;
                    let mut vib_freq = VIB_ACTIVATE;
                    let mut break_kind: Option<String> = None;
                    if dirty_orig.is_some() && blocks.contains_key(&bp) {
                        note_dirty_opt(&mut dirty_orig, blocks, bp);
                    }
                    if let Some(blk) = blocks.get_mut(&bp) {
                        match blk {
                            Block::Trapdoor { open } => {
                                *open = !*open;
                                toggled = true;
                            }
                            Block::Door { iron: false, open } => {
                                *open = !*open;
                                toggled = true;
                            }
                            Block::FenceGate { open } => {
                                *open = !*open;
                                toggled = true;
                            }
                            Block::Lever { powered, .. } => {
                                *powered = !*powered;
                                toggled = true;
                            }
                            Block::Button { powered, wood, .. } => {
                                *powered = true;
                                toggled = true;
                                if let Some(ex) = extra.as_deref_mut() {
                                    ex.wind_pressed_buttons.push((bp, *wood));
                                }
                            }
                            Block::CopperBulb { lit, .. } => {
                                *lit = !*lit;
                                toggled = true;
                            }
                            Block::Custom { id, props, .. } if id == "lever" => {
                                let was_p = props.get("powered").map(|s| s == "true").unwrap_or(false);
                                props.insert("powered".into(), if was_p { "false" } else { "true" }.into());
                                toggled = true;
                            }
                            Block::Custom { id, props, .. } if id.ends_with("_button") => {
                                let is_wood = !matches!(id.as_str(), "stone_button" | "polished_blackstone_button");
                                props.insert("powered".into(), "true".into());
                                toggled = true;
                                if let Some(ex) = extra.as_deref_mut() {
                                    ex.wind_pressed_buttons.push((bp, is_wood));
                                }
                            }
                            Block::Custom { id, props, flags }
                                if (id.ends_with("_trapdoor") && id != "iron_trapdoor")
                                    || (id.ends_with("_door") && id != "iron_door")
                                    || id.ends_with("_fence_gate") =>
                            {
                                let was_open = props.get("open").map(|s| s == "true").unwrap_or(false);
                                props.insert("open".into(), if was_open { "false" } else { "true" }.into());
                                *flags = classify_mc_block_flags(id, props);
                                toggled = true;
                            }
                            Block::Custom { id, props, .. } if id.ends_with("copper_bulb") => {
                                let was_lit = props.get("lit").map(|s| s == "true").unwrap_or(false);
                                props.insert("lit".into(), if was_lit { "false" } else { "true" }.into());
                                toggled = true;
                            }
                            Block::Custom { id, props, .. }
                                if id == "candle" || id.ends_with("_candle") || id.ends_with("_candle_cake") =>
                            {
                                if props.get("lit").map(String::as_str) == Some("true") {
                                    props.insert("lit".into(), "false".into());
                                    toggled = true;
                                }
                            }
                            Block::Custom { id, props, .. } if id == "bell" => {
                                props.insert("ringing".into(), "true".into());
                                toggled = true;
                                vib_freq = VIB_BLOCK_CHANGE;
                            }
                            Block::Custom { id, .. } if id == "decorated_pot" || id == "chorus_flower" => {
                                break_kind = Some(id.clone());
                            }
                            _ => {}
                        }
                    }
                    if let Some(bk) = break_kind {
                        blocks.remove(&bp);
                        changed.push(bp);
                        vibrations.push((bp, VIB_BLOCK_DESTROY));
                        if bk == "decorated_pot" {
                            shattered_drops.push((bp, "brick".into(), 4));
                            if let Some(pinv) = inventories.remove(&bp) {
                                for st in pinv.slots.into_iter().flatten() {
                                    if st.count > 0 {
                                        shattered_drops.push((bp, st.item, st.count as u16));
                                    }
                                }
                            }
                        } else {
                            shattered_drops.push((bp, bk, 1));
                        }
                    } else if toggled {
                        changed.push(bp);
                        vibrations.push((bp, vib_freq));
                    }
                }
            }
        }
        for (dp, item, cnt) in shattered_drops {
            let sid = *next_entity_id;
            *next_entity_id += 1;
            entities.push(Entity {
                id: sid,
                pos: [dp.x as f64 + 0.5, dp.y as f64 + 0.3, dp.z as f64 + 0.5],
                vel: [0.0, 0.08, 0.0],
                kind: EntityKind::Item { name: item, count: cnt },
                age: 0,
                on_ground: false,
                alive: true,
            });
        }
    }
}

#[inline(always)]
fn fast_collision_aabb(
    blocks: &BTreeMap<Pos, Block>,
    fast_grid: Option<&DenseGrid3D<FastCell>>,
    bp: Pos,
    ent_y: f64,
    can_walk_powder_snow: bool,
    can_walk_lava: bool,
) -> Option<([f64; 3], [f64; 3], u8)> {
    if let Some(fg) = fast_grid {
        if let Some(&c) = fg.get(bp) {
            if !c.is_collidable() {
                if can_walk_powder_snow
                    && c.is_hazard()
                    && ent_y >= bp.y as f64 + 0.99
                    && matches!(get_block(blocks, bp), Block::Custom { id, .. } if id == "powder_snow")
                {
                    return Some(([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], 0));
                }
                if can_walk_lava
                    && (c.0 & crate::mechanics::FC_BIT_LAVA) != 0
                    && ent_y >= bp.y as f64 + 0.45
                {
                    return Some(([0.0, 0.0, 0.0], [1.0, 0.5, 1.0], 0));
                }
                // A ladder lets mobs in but still has a plate on its wall
                if c.is_hazard() {
                    let blk = get_block(blocks, bp);
                    if blk.is_ladder() {
                        return blk.collision_aabb().map(|(a, b)| (a, b, 0));
                    }
                }
                return None;
            }
            if c.is_full_cube() {
                return Some(([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], if c.is_slime() { 1 } else { 0 }));
            }
        }
    }
    let blk = get_block(blocks, bp);
    if can_walk_powder_snow
        && ent_y >= bp.y as f64 + 0.99
        && matches!(blk, Block::Custom { id, .. } if id == "powder_snow")
    {
        return Some(([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], 0));
    }
    if can_walk_lava
        && ent_y >= bp.y as f64 + 0.45
        && (matches!(blk, Block::Fluid { kind: FluidKind::Lava, .. })
            || matches!(blk, Block::Custom { id, .. } if id == "lava"))
    {
        return Some(([0.0, 0.0, 0.0], [1.0, 0.5, 1.0], 0));
    }
    let bounce_class = if matches!(blk, Block::Slime)
        || matches!(blk, Block::Custom { id, .. } if id == "slime_block")
    {
        1u8
    } else if matches!(blk, Block::Custom { id, .. } if id.ends_with("_bed")) {
        2u8
    } else {
        0u8
    };
    blk.collision_aabb_in(blocks, bp)
        .map(|(a, b)| (a, b, bounce_class))
}

/// Retry a walk that ran into a wall from `step` higher up, then settle back down. Kept if it gets further.
fn step_up(
    start: &Entity,
    moved: &mut Entity,
    step: f64,
    blocks: &BTreeMap<Pos, Block>,
    fast_grid: Option<&DenseGrid3D<FastCell>>,
) {
    let mut up = start.clone();
    up.vel = [0.0, step, 0.0];
    move_entity_with_collisions(&mut up, blocks, fast_grid);
    let raised = up.pos[1] - start.pos[1];
    up.vel = [start.vel[0], 0.0, start.vel[2]];
    move_entity_with_collisions(&mut up, blocks, fast_grid);
    // The floor search looks half a block deep, so come down in small steps.
    let mut left = raised;
    while left > 1e-6 && !up.on_ground {
        up.vel = [0.0, -left.min(0.25), 0.0];
        move_entity_with_collisions(&mut up, blocks, fast_grid);
        left -= 0.25;
    }
    let gain = |e: &Entity| (e.pos[0] - start.pos[0]).powi(2) + (e.pos[2] - start.pos[2]).powi(2);
    if up.on_ground && gain(&up) > gain(moved) + 1e-9 {
        up.vel = [start.vel[0], 0.0, start.vel[2]];
        *moved = up;
    }
}

#[inline]
fn move_entity_with_collisions(
    ent: &mut Entity,
    blocks: &BTreeMap<Pos, Block>,
    fast_grid: Option<&DenseGrid3D<FastCell>>,
) {
    let _ = move_entity_with_collisions_ex(ent, blocks, fast_grid, false, false);
}

/// Full-AABB axis-separated collision movement against `Block::collision_aabb()`,
/// accelerated by L1 `FastCell` grid (0 `BTreeMap` reads for Air & full cubes!).
/// Returns `(bounced_class: 0|1=slime|2=bed, honey_wall_slide, hit_horizontal_wall)`.
fn move_entity_with_collisions_ex(
    ent: &mut Entity,
    blocks: &BTreeMap<Pos, Block>,
    fast_grid: Option<&DenseGrid3D<FastCell>>,
    can_walk_powder_snow: bool,
    can_walk_lava: bool,
) -> (u8, bool, bool) {
    let hw = ent.half_width();
    let h = ent.height();
    let eps = 1e-4_f64;
    let mut bounced_class: u8 = 0;
    let mut honey_wall_slide = false;
    let mut hit_wall = false;

    // O(1) L1 open-air short-circuit: when every voxel overlapping the swept target AABB is non-collidable & non-hazard,
    // skip all 3 axis collision sweeps (accelerates hovering Bees/Allays and falling Items!).
    if !can_walk_lava {
    if let Some(fg) = fast_grid {
        let tx = ent.pos[0] + ent.vel[0];
        let ty = ent.pos[1] + ent.vel[1];
        let tz = ent.pos[2] + ent.vel[2];
        let x0 = (ent.pos[0].min(tx) - hw - eps).floor() as i32;
        let x1 = (ent.pos[0].max(tx) + hw + eps).floor() as i32;
        let y0 = (ent.pos[1].min(ty) - 0.5).floor() as i32;
        let y1 = (ent.pos[1].max(ty) + h + eps).floor() as i32;
        let z0 = (ent.pos[2].min(tz) - hw - eps).floor() as i32;
        let z1 = (ent.pos[2].max(tz) + hw + eps).floor() as i32;
        if (x1 - x0) <= 3 && (y1 - y0) <= 4 && (z1 - z0) <= 3 {
            let mut all_clear = true;
            'oa: for yy in y0..=y1 {
                for xx in x0..=x1 {
                    for zz in z0..=z1 {
                        if let Some(&c) = fg.get(Pos::new(xx, yy, zz)) {
                            if c.is_collidable() || c.is_hazard() {
                                all_clear = false;
                                break 'oa;
                            }
                        } else {
                            all_clear = false;
                            break 'oa;
                        }
                    }
                }
            }
            if all_clear {
                // Guard: do not bypass Honey-block wall-slide check when falling adjacent to a Honey hazard!
                let near_honey = ent.vel[1] < -0.05 && {
                    let cbp = ent.block_pos();
                    Dir::HORIZONTAL.iter().any(|&d| {
                        fg.get(cbp.offset(d)).map(|c| c.is_hazard()).unwrap_or(true)
                    })
                };
                if !near_honey {
                    ent.pos = [tx, ty, tz];
                    ent.on_ground = false;
                    return (0, false, false);
                }
            }
        }
    }
    }

    // 1. Y axis (test entity horizontal footprint across x_lo..=x_hi, z_lo..=z_hi)
    let ny = ent.pos[1] + ent.vel[1];
    let fx0 = ent.pos[0] - hw + eps;
    let fx1 = ent.pos[0] + hw - eps;
    let fz0 = ent.pos[2] - hw + eps;
    let fz1 = ent.pos[2] + hw - eps;
    let bx0 = fx0.floor() as i32;
    let bx1 = fx1.floor() as i32;
    let bz0 = fz0.floor() as i32;
    let bz1 = fz1.floor() as i32;

    if ent.vel[1] <= 0.0 {
        let mut best_floor_y: Option<f64> = None;
        let mut landed_class: u8 = 0;
        let y_min = (ny - 0.5).floor() as i32;
        let y_max = ent.pos[1].floor() as i32;
        // Wave 18 Gap #8: Tighten PrimedTnt floor-snap tolerance (`0.05` vs `0.55`) so landing Sand encapsulates PrimedTnt underwater!
        let floor_tol = if matches!(ent.kind, EntityKind::PrimedTnt { .. }) { 0.05 } else { 0.55 };
        for yy in y_min..=y_max {
            for bx in bx0..=bx1 {
                for bz in bz0..=bz1 {
                    let bp = Pos::new(bx, yy, bz);
                    if let Some((bmin, bmax, bclass)) =
                        fast_collision_aabb(blocks, fast_grid, bp, ent.pos[1], can_walk_powder_snow, can_walk_lava)
                    {
                        let wx0 = bx as f64 + bmin[0];
                        let wx1 = bx as f64 + bmax[0];
                        let wz0 = bz as f64 + bmin[2];
                        let wz1 = bz as f64 + bmax[2];
                        let wy1 = yy as f64 + bmax[1];
                        if fx1 > wx0 && fx0 < wx1 && fz1 > wz0 && fz0 < wz1
                            && ny <= wy1 + eps
                            && ent.pos[1] >= wy1 - floor_tol
                        {
                            if best_floor_y.map(|cur| wy1 > cur).unwrap_or(true) {
                                best_floor_y = Some(wy1);
                                landed_class = bclass;
                            }
                        }
                    }
                }
            }
        }
        if let Some(floor_y) = best_floor_y {
            ent.pos[1] = floor_y;
            if landed_class == 1
                && ent.vel[1] < -0.18
                && matches!(
                    ent.kind,
                    EntityKind::Mob { .. }
                        | EntityKind::ArmorStand
                        | EntityKind::Item { .. }
                        | EntityKind::Boat { .. }
                        | EntityKind::Minecart { .. }
                )
            {
                ent.vel[1] = (-ent.vel[1] * 0.8).min(0.85);
                ent.on_ground = false;
                bounced_class = 1;
            } else if landed_class == 2
                && ent.vel[1] < -0.18
                && matches!(
                    ent.kind,
                    EntityKind::Mob { .. } | EntityKind::ArmorStand | EntityKind::Item { .. }
                )
            {
                ent.vel[1] = (-ent.vel[1] * 0.66).min(0.66);
                ent.on_ground = false;
                bounced_class = 2;
            } else {
                ent.vel[1] = 0.0;
                ent.on_ground = true;
            }
        } else {
            ent.pos[1] = ny;
            ent.on_ground = false;
            let cur_bp = ent.block_pos();
            let cur_haz = fast_grid
                .and_then(|g| g.get(cur_bp))
                .map(|c| c.is_hazard())
                .unwrap_or(true);
            let cobweb_immune = matches!(
                ent.kind,
                EntityKind::Mob { mob_type: MobKind::Spider | MobKind::CaveSpider, .. }
            );
            if !cobweb_immune && cur_haz && matches!(get_block(blocks, cur_bp), Block::Custom { id, .. } if id == "cobweb") {
                ent.vel[0] *= 0.25;
                ent.vel[1] *= 0.05;
                ent.vel[2] *= 0.25;
            } else if ent.vel[1] < -0.05
                && Dir::HORIZONTAL.iter().any(|&d| {
                    let np = cur_bp.offset(d);
                    if let Some(fg) = fast_grid {
                        if let Some(&c) = fg.get(np) {
                            if !c.is_hazard() {
                                return false;
                            }
                        }
                    }
                    matches!(get_block(blocks, np), Block::Honey)
                        || matches!(get_block(blocks, np), Block::Custom { id, .. } if id == "honey_block")
                })
            {
                ent.vel[1] = -0.05;
                honey_wall_slide = true;
            }
        }
    } else {
        // Rising Y ceiling check
        let mut hit_ceil: Option<f64> = None;
        let cy0 = (ent.pos[1] + h).floor() as i32;
        let cy1 = (ny + h).floor() as i32;
        for yy in cy0..=cy1 {
            for bx in bx0..=bx1 {
                for bz in bz0..=bz1 {
                    let bp = Pos::new(bx, yy, bz);
                    if let Some((bmin, bmax, _)) =
                        fast_collision_aabb(blocks, fast_grid, bp, ent.pos[1], false, false)
                    {
                        let wx0 = bx as f64 + bmin[0];
                        let wx1 = bx as f64 + bmax[0];
                        let wz0 = bz as f64 + bmin[2];
                        let wz1 = bz as f64 + bmax[2];
                        let wy0 = yy as f64 + bmin[1];
                        if fx1 > wx0 && fx0 < wx1 && fz1 > wz0 && fz0 < wz1
                            && (ny + h) >= wy0 - eps
                            && (ent.pos[1] + h) <= wy0 + 0.55
                        {
                            if hit_ceil.map(|cur| wy0 < cur).unwrap_or(true) {
                                hit_ceil = Some(wy0);
                            }
                        }
                    }
                }
            }
        }
        if let Some(ceil_y) = hit_ceil {
            ent.pos[1] = (ceil_y - h).max(ent.pos[1]);
            ent.vel[1] = 0.0;
            ent.on_ground = false;
        } else {
            ent.pos[1] = ny;
            ent.on_ground = false;
        }
    }

    // 2. X axis (exact 3D AABB overlap + flush face snap!)
    let ent_y0 = ent.pos[1];
    let ent_y1 = ent.pos[1] + h;
    let y_lo = (ent_y0 - 0.5).floor() as i32;
    let y_hi = (ent_y1 - 0.02).max(ent_y0 + 0.05).floor() as i32;
    let fz0 = ent.pos[2] - hw + eps;
    let fz1 = ent.pos[2] + hw - eps;
    let bz0 = fz0.floor() as i32;
    let bz1 = fz1.floor() as i32;

    if ent.vel[0].abs() > 0.0 {
        let nx = ent.pos[0] + ent.vel[0];
        let (x_start, x_end) = if ent.vel[0] > 0.0 {
            ((ent.pos[0] + hw).floor() as i32, (nx + hw).floor() as i32)
        } else {
            ((nx - hw).floor() as i32, (ent.pos[0] - hw).floor() as i32)
        };
        let mut clamped_x: Option<f64> = None;
        for bx in x_start..=x_end {
            for yy in y_lo..=y_hi {
                for bz in bz0..=bz1 {
                    let bp = Pos::new(bx, yy, bz);
                    if let Some((bmin, bmax, _)) =
                        fast_collision_aabb(blocks, fast_grid, bp, ent.pos[1], false, false)
                    {
                        let wy0 = yy as f64 + bmin[1];
                        let wy1 = yy as f64 + bmax[1];
                        if wy1 - ent_y0 <= 0.065 && wy1 >= ent_y0 {
                            continue;
                        }
                        if !(ent_y1 > wy0 + eps && ent_y0 < wy1 - eps) {
                            continue;
                        }
                        let wz0 = bz as f64 + bmin[2];
                        let wz1 = bz as f64 + bmax[2];
                        if !(fz1 > wz0 && fz0 < wz1) {
                            continue;
                        }
                        let wx0 = bx as f64 + bmin[0];
                        let wx1 = bx as f64 + bmax[0];
                        if ent.vel[0] > 0.0 && ent.pos[0] + hw <= wx0 + 1e-6 && nx + hw > wx0 {
                            let snap = wx0 - hw;
                            clamped_x = Some(clamped_x.map_or(snap, |c| c.min(snap)));
                        } else if ent.vel[0] < 0.0 && ent.pos[0] - hw >= wx1 - 1e-6 && nx - hw < wx1 {
                            let snap = wx1 + hw;
                            clamped_x = Some(clamped_x.map_or(snap, |c| c.max(snap)));
                        }
                    }
                }
            }
        }
        if let Some(cx) = clamped_x {
            ent.pos[0] = cx;
            ent.vel[0] = 0.0;
            hit_wall = true;
        } else {
            ent.pos[0] = nx;
        }
    }

    // 3. Z axis (exact 3D AABB overlap + flush face snap -> exact 0.875 Honey/Chest item alignment!)
    let fx0 = ent.pos[0] - hw + eps;
    let fx1 = ent.pos[0] + hw - eps;
    let bx0 = fx0.floor() as i32;
    let bx1 = fx1.floor() as i32;

    if ent.vel[2].abs() > 0.0 {
        let nz = ent.pos[2] + ent.vel[2];
        let (z_start, z_end) = if ent.vel[2] > 0.0 {
            ((ent.pos[2] + hw).floor() as i32, (nz + hw).floor() as i32)
        } else {
            ((nz - hw).floor() as i32, (ent.pos[2] - hw).floor() as i32)
        };
        let mut clamped_z: Option<f64> = None;
        for bz in z_start..=z_end {
            for yy in y_lo..=y_hi {
                for bx in bx0..=bx1 {
                    let bp = Pos::new(bx, yy, bz);
                    if let Some((bmin, bmax, _)) =
                        fast_collision_aabb(blocks, fast_grid, bp, ent.pos[1], false, false)
                    {
                        let wy0 = yy as f64 + bmin[1];
                        let wy1 = yy as f64 + bmax[1];
                        if wy1 - ent_y0 <= 0.065 && wy1 >= ent_y0 {
                            continue;
                        }
                        if !(ent_y1 > wy0 + eps && ent_y0 < wy1 - eps) {
                            continue;
                        }
                        let wx0 = bx as f64 + bmin[0];
                        let wx1 = bx as f64 + bmax[0];
                        if !(fx1 > wx0 && fx0 < wx1) {
                            continue;
                        }
                        let wz0 = bz as f64 + bmin[2];
                        let wz1 = bz as f64 + bmax[2];
                        if ent.vel[2] > 0.0 && ent.pos[2] + hw <= wz0 + 1e-6 && nz + hw > wz0 {
                            let snap = wz0 - hw;
                            clamped_z = Some(clamped_z.map_or(snap, |c| c.min(snap)));
                        } else if ent.vel[2] < 0.0 && ent.pos[2] - hw >= wz1 - 1e-6 && nz - hw < wz1 {
                            let snap = wz1 + hw;
                            clamped_z = Some(clamped_z.map_or(snap, |c| c.max(snap)));
                        }
                    }
                }
            }
        }
        if let Some(cz) = clamped_z {
            ent.pos[2] = cz;
            ent.vel[2] = 0.0;
            hit_wall = true;
        } else {
            ent.pos[2] = nz;
        }
    }
    (bounced_class, honey_wall_slide, hit_wall)
}

/// Exact Minecraft 1.21+ Mace Smash Damage formula (Java Edition 1.21–26.1):
/// Base 6.0 + for `fall_distance > 1.5`: 4/blk (first 3), 2/blk (next 5), 1/blk (>8),
/// plus `0.5 * min(density_level, 5) * fall_distance` (Density V = +2.5/blk!).
pub fn mace_smash_damage(fall_distance: f64, density_level: u8) -> f64 {
    if fall_distance <= 1.5 {
        return 6.0;
    }
    let d1 = fall_distance.min(3.0);
    let d2 = (fall_distance - 3.0).clamp(0.0, 5.0);
    let d3 = (fall_distance - 8.0).max(0.0);
    let dens = density_level.min(5) as f64;
    6.0 + d1 * 4.0 + d2 * 2.0 + d3 * 1.0 + dens * 0.5 * fall_distance
}

/// Exact Minecraft 1.21+ `CombatRules.getDamageAfterAbsorb` with **Breach I–IV** armor bypass
/// (-15% / -30% / -45% / -60% armor reduction!). Note: Density & Breach are mutually exclusive.
pub fn mace_damage_after_armor(
    raw_damage: f64,
    armor: f64,
    armor_toughness: f64,
    breach_level: u8,
) -> f64 {
    let eff_armor = (armor - raw_damage / (2.0 + armor_toughness / 4.0)).clamp(armor * 0.2, 20.0);
    let base_reduction = (eff_armor / 25.0).clamp(0.0, 0.8);
    let breach = (breach_level.min(4) as f64) * 0.15;
    let final_reduction = (base_reduction - breach).clamp(0.0, 1.0);
    raw_damage * (1.0 - final_reduction)
}

/// Exact Minecraft `CombatRules.getDamageAfterMagicAbsorb` Protection enchantment reduction.
/// Each protection point (EPF) reduces post-armor damage by 4%, capped at 20 points (80% max).
/// Full Protection IV armor = 16 points (64% reduction). Breach does NOT reduce Protection.
pub fn damage_after_protection(damage: f64, protection_points: u8) -> f64 {
    let epf = protection_points.min(20) as f64;
    damage * (1.0 - epf * 0.04)
}

/// Exact Minecraft Java 1.21+ Mace full damage pipeline:
/// 1. `mace_smash_damage(fall_distance, density)` (Density & Breach are mutually exclusive).
/// 2. Critical hit `1.5x` multiplies the entire `(base + smash_bonus + density)` damage before armor
///    (verified against Minecraft Wiki `Mace` & `mc-wiki/mcw-calc`).
/// 3. Armor + toughness + Breach (`mace_damage_after_armor`).
/// 4. Protection enchantment (`damage_after_protection`, 4%/pt capped at 80%).
pub fn mace_full_damage(
    fall_distance: f64,
    density_level: u8,
    breach_level: u8,
    critical: bool,
    armor: f64,
    armor_toughness: f64,
    protection_points: u8,
) -> f64 {
    let eff_density = if breach_level > 0 { 0 } else { density_level };
    let base = mace_smash_damage(fall_distance, eff_density);
    let after_crit = if critical { base * 1.5 } else { base };
    let after_armor = mace_damage_after_armor(after_crit, armor, armor_toughness, breach_level);
    damage_after_protection(after_armor, protection_points)
}

/// Exact discrete-tick Minecraft free-fall simulation (`vy -= 0.08`, `y += vy`, `vy *= 0.98`)
/// matching `step_entities` in `physics.rs`: returns the maximum `fall_distance` accumulated
/// on the last airborne tick (`y > 0.0`) before landing from `drop_height` blocks above ground.
///
/// Because landing sets `on_ground = true` and cancels both critical hits and smash attacks,
/// an attacker dropping from integer height `H` cannot exceed this airborne `fall_distance`
/// (explaining why in-game drop heights are ~1–2 blocks above the continuous `fallDistance` curve).
pub fn max_airborne_fall_distance(drop_height: f64) -> f64 {
    if drop_height <= 0.0 {
        return 0.0;
    }
    let mut y = drop_height;
    let mut vy = 0.0f64;
    let mut fall_dist = 0.0f64;
    for _ in 0..4000 {
        vy -= 0.08;
        let next_y = y + vy;
        if next_y <= 0.0 {
            break;
        }
        fall_dist += -vy;
        y = next_y;
        vy *= 0.98;
    }
    fall_dist
}

/// Per-loadout summary returned by `optimize_mace_loadout`.
#[derive(Debug, Clone, PartialEq)]
pub struct MaceLoadoutResult {
    pub name: String,
    pub density_level: u8,
    pub breach_level: u8,
    /// Smallest integer drop height `H` in `2..=max_height` whose last airborne tick one-shots target.
    pub min_one_shot_height: Option<u32>,
    /// Exact continuous `LivingEntity.fallDistance` threshold (<= `max_height`) that one-shots target.
    pub min_one_shot_fall_distance: Option<f64>,
    pub damage_at_min_height: Option<f64>,
    pub damage_at_max_height: f64,
}

/// One height sample in the `optimize_mace_loadout` damage curve.
#[derive(Debug, Clone, PartialEq)]
pub struct MaceCurvePoint {
    pub height: u32,
    pub airborne_fall_distance: f64,
    pub none: f64,
    pub breach_1: f64,
    pub breach_2: f64,
    pub breach_3: f64,
    pub breach_4: f64,
    pub density_1: f64,
    pub density_2: f64,
    pub density_3: f64,
    pub density_4: f64,
    pub density_5: f64,
    pub best_damage: f64,
}

/// Full report from `optimize_mace_loadout`.
#[derive(Debug, Clone, PartialEq)]
pub struct MaceLoadoutReport {
    pub target_health: f64,
    pub armor: f64,
    pub toughness: f64,
    pub protection_points: u8,
    pub critical: bool,
    pub max_height: u32,
    pub best_choice: String,
    pub best_min_one_shot_height: Option<u32>,
    pub loadouts: Vec<MaceLoadoutResult>,
    pub damage_curve: Vec<MaceCurvePoint>,
}

/// Evaluate all survival Mace loadouts (none, Breach I–IV, Density I–V) against a target's
/// health, armor, toughness, and Protection points up to `max_height`.
pub fn optimize_mace_loadout(
    target_health: f64,
    armor: f64,
    toughness: f64,
    protection_points: u8,
    max_height: u32,
    critical: bool,
) -> MaceLoadoutReport {
    let max_h = max_height.clamp(2, 512);
    let prot = protection_points.min(20);
    let configs: [(&str, u8, u8); 10] = [
        ("none", 0, 0),
        ("breach_1", 0, 1),
        ("breach_2", 0, 2),
        ("breach_3", 0, 3),
        ("breach_4", 0, 4),
        ("density_1", 1, 0),
        ("density_2", 2, 0),
        ("density_3", 3, 0),
        ("density_4", 4, 0),
        ("density_5", 5, 0),
    ];

    let airborne_fds: Vec<f64> = (0..=max_h)
        .map(|h| max_airborne_fall_distance(h as f64))
        .collect();

    let mut loadouts = Vec::with_capacity(configs.len());
    for &(name, den, br) in &configs {
        let mut min_h: Option<u32> = None;
        let mut dmg_at_min: Option<f64> = None;
        for h in 2..=max_h {
            let d = mace_full_damage(airborne_fds[h as usize], den, br, critical, armor, toughness, prot);
            if d >= target_health {
                min_h = Some(h);
                dmg_at_min = Some(d);
                break;
            }
        }
        // Exact continuous fall_distance threshold via binary search on (1.5, max_h]
        let max_fd_dmg = mace_full_damage(max_h as f64, den, br, critical, armor, toughness, prot);
        let min_fd = if mace_full_damage(1.5001, den, br, critical, armor, toughness, prot) >= target_health {
            Some(1.5001)
        } else if max_fd_dmg >= target_health {
            let mut lo = 1.5001f64;
            let mut hi = max_h as f64;
            for _ in 0..40 {
                let mid = 0.5 * (lo + hi);
                if mace_full_damage(mid, den, br, critical, armor, toughness, prot) >= target_health {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            Some((hi * 1000.0).round() / 1000.0)
        } else {
            None
        };

        let dmg_max = mace_full_damage(airborne_fds[max_h as usize], den, br, critical, armor, toughness, prot);
        loadouts.push(MaceLoadoutResult {
            name: name.to_string(),
            density_level: den,
            breach_level: br,
            min_one_shot_height: min_h,
            min_one_shot_fall_distance: min_fd,
            damage_at_min_height: dmg_at_min,
            damage_at_max_height: dmg_max,
        });
    }

    // Best choice: smallest min_one_shot_height, tie-broken by smallest continuous fall_distance,
    // then highest damage_at_max_height.
    let best = loadouts
        .iter()
        .min_by(|a, b| {
            let ah = a.min_one_shot_height.unwrap_or(u32::MAX);
            let bh = b.min_one_shot_height.unwrap_or(u32::MAX);
            ah.cmp(&bh)
                .then_with(|| {
                    let af = a.min_one_shot_fall_distance.unwrap_or(f64::INFINITY);
                    let bf = b.min_one_shot_fall_distance.unwrap_or(f64::INFINITY);
                    af.partial_cmp(&bf).unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| {
                    b.damage_at_max_height
                        .partial_cmp(&a.damage_at_max_height)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        })
        .unwrap();
    let best_choice = best.name.clone();
    let best_min_one_shot_height = best.min_one_shot_height;

    let step = if max_h <= 128 { 1 } else { (max_h / 128).max(1) };
    let mut damage_curve = Vec::new();
    let mut h = 0u32;
    while h <= max_h {
        let fd = airborne_fds[h as usize];
        let dmg = |den: u8, br: u8| mace_full_damage(fd, den, br, critical, armor, toughness, prot);
        let none = dmg(0, 0);
        let b1 = dmg(0, 1);
        let b2 = dmg(0, 2);
        let b3 = dmg(0, 3);
        let b4 = dmg(0, 4);
        let d1 = dmg(1, 0);
        let d2 = dmg(2, 0);
        let d3 = dmg(3, 0);
        let d4 = dmg(4, 0);
        let d5 = dmg(5, 0);
        let best_damage = [none, b1, b2, b3, b4, d1, d2, d3, d4, d5]
            .into_iter()
            .fold(0.0f64, f64::max);
        damage_curve.push(MaceCurvePoint {
            height: h,
            airborne_fall_distance: fd,
            none,
            breach_1: b1,
            breach_2: b2,
            breach_3: b3,
            breach_4: b4,
            density_1: d1,
            density_2: d2,
            density_3: d3,
            density_4: d4,
            density_5: d5,
            best_damage,
        });
        if h == max_h {
            break;
        }
        h = (h + step).min(max_h);
    }

    MaceLoadoutReport {
        target_health,
        armor,
        toughness,
        protection_points: prot,
        critical,
        max_height: max_h,
        best_choice,
        best_min_one_shot_height,
        loadouts,
        damage_curve,
    }
}

/// Exact Minecraft 1.21+ Wind Burst I–III vertical relaunch velocity on Mace Smash hit!
pub fn wind_burst_relaunch_vy(wind_burst_level: u8) -> f64 {
    match wind_burst_level {
        1 => 1.2,
        2 => 1.75,
        3.. => 2.2,
        _ => 0.0,
    }
}

/// Exact vanilla Target Block bullseye signal formula (`1..=15`) from hit point on block face!
#[inline]
pub fn target_bullseye_power(hit: [f64; 3], bp: Pos) -> u8 {
    let lx = (hit[0] - bp.x as f64).clamp(0.0, 1.0);
    let ly = (hit[1] - bp.y as f64).clamp(0.0, 1.0);
    let lz = (hit[2] - bp.z as f64).clamp(0.0, 1.0);
    let dx = (lx - 0.5).abs();
    let dy = (ly - 0.5).abs();
    let dz = (lz - 0.5).abs();
    // Exclude the face-normal axis (the one closest to 0.5 from center, i.e. touching 0.0 or 1.0)
    let off = if dx >= dy && dx >= dz {
        dy.max(dz)
    } else if dy >= dx && dy >= dz {
        dx.max(dz)
    } else {
        dx.max(dy)
    };
    let frac = (1.0 - (off / 0.5)).clamp(0.0, 1.0);
    ((15.0 * frac).ceil() as i32).clamp(1, 15) as u8
}

/// Fast sky-sight check using precomputed `max_world_y` matching Mojang Java `LevelReader.canSeeSky`
/// (true iff unobstructed sky light 15 reaches `pos` straight down from above with directional face occlusion).
#[inline]
pub fn can_see_sky_fast(blocks: &BTreeMap<Pos, Block>, pos: Pos, max_y: i32) -> bool {
    let mut prev_down_face: u32 = 0;
    for y in (pos.y..=max_y).rev() {
        let b = get_block(blocks, Pos::new(pos.x, y, pos.z));
        if b.is_air() {
            if prev_down_face == 0xF {
                return false;
            }
            prev_down_face = 0;
            continue;
        }
        let op = crate::world_logic::block_light_opacity(b);
        let occ = crate::world_logic::block_light_occlusion_mask(b);
        let cur_up_face = (occ >> crate::world_logic::OCC_UP_SHIFT) & 0xF;
        if op > 0 || (prev_down_face | cur_up_face) == 0xF {
            return false;
        }
        prev_down_face = (occ >> crate::world_logic::OCC_DOWN_SHIFT) & 0xF;
    }
    true
}

/// True iff unobstructed sky light 15 reaches `pos` straight down from above (vanilla `LevelReader.canSeeSky`).
pub fn can_see_sky(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> bool {
    let max_y = blocks.keys().map(|p| p.y).max().unwrap_or(pos.y);
    can_see_sky_fast(blocks, pos, max_y)
}

#[inline]
pub(crate) fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Step immediate cactus auto-break + deterministic Minecraft random ticks using pre-cached positions
/// (eliminates per-tick O(B) full-world BTreeMap scans and Vec allocations!).
#[allow(clippy::too_many_arguments)]
pub fn tick_random_blocks_cached(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    rng_state: &mut u64,
    env: &WorldEnvironment,
    version: MinecraftVersion,
    cached_cacti: &[Pos],
    cached_spawners: &[(Pos, String)],
    cached_candidates: &[Pos],
) -> (Vec<Pos>, Vec<(Pos, u8)>) {
    let mut dummy_lc: Option<crate::world_logic::LightGrid> = None;
    let mut dummy_dirty = true;
    let empty_wl = BTreeSet::new();
    tick_random_blocks_dirty(
        gt,
        blocks,
        entities,
        next_entity_id,
        rng_state,
        env,
        version,
        cached_cacti,
        cached_spawners,
        cached_candidates,
        &empty_wl,
        &mut dummy_lc,
        &mut dummy_dirty,
        None,
    )
}

/// Exact vanilla Monster Spawner (`BaseSpawner`) mid-air spawn validity & per-mob light check.
/// Does NOT require a solid floor beneath `cand` for hostile/air mobs (supports mid-air Dungeon & Blaze drop farms!).
fn spawner_can_spawn_at(
    blocks: &BTreeMap<Pos, Block>,
    cand: Pos,
    mk: MobKind,
    light: &crate::world_logic::LightGrid,
    version: MinecraftVersion,
    env: &WorldEnvironment,
) -> bool {
    let rules = version.rules();
    // 1. Mob hitbox collision check (mid-air allowed; zero solid/fluid intersection!)
    let hw = mk.half_width();
    let h = mk.height();
    let cx = cand.x as f64 + 0.5;
    let cy = cand.y as f64;
    let cz = cand.z as f64 + 0.5;
    let x0 = (cx - hw + 1e-4).floor() as i32;
    let x1 = (cx + hw - 1e-4).floor() as i32;
    let y0 = cy.floor() as i32;
    let y1 = (cy + h - 1e-4).floor() as i32;
    let z0 = (cz - hw + 1e-4).floor() as i32;
    let z1 = (cz + hw - 1e-4).floor() as i32;
    for by in y0..=y1 {
        for bz in z0..=z1 {
            for bx in x0..=x1 {
                let b = get_block(blocks, Pos::new(bx, by, bz));
                if b.is_collidable() || matches!(b, Block::Fluid { .. } | Block::BubbleColumn { .. }) {
                    return false;
                }
            }
        }
    }
    // 2. Per-mob light & environment rules (exact Mojang 1.18+ / pre-1.18 / Bedrock!)
    let bl = light.block_light_at(cand);
    let sl = light.spawn_sky_light_at(cand);
    match mk {
        MobKind::Blaze | MobKind::Silverfish => bl <= 11,
        MobKind::MagmaCube | MobKind::Ghast => true,
        MobKind::Slime => cand.y < 40 && env.is_slime_chunk_at(cand, version),
        MobKind::Pig | MobKind::Cow | MobKind::Sheep | MobKind::Chicken => {
            get_block(blocks, cand.offset(Dir::Down)).is_grass_block() && light.effective_light_at(cand) >= 9
        }
        _ => bl <= rules.hostile_spawn_block_light_limit && sl <= 7,
    }
}

/// Wave 17 Gap #1: Authentic per-tick Monster Spawner (`BaseSpawner`) engine:
/// - Per-spawner `delay` countdown (freezes when player > 16 blocks away, resets to `200..=799 GT`)
/// - Same-mob-type (`mob_type == mk`) 6-mob cap inside 9×9×9 box
/// - Up to 4 mid-air collision-checked spawn attempts in 9×3×9 volume with per-mob light rules!
#[allow(clippy::too_many_arguments)]
pub fn step_monster_spawners(
    blocks: &BTreeMap<Pos, Block>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    rng_state: &mut u64,
    env: &WorldEnvironment,
    version: MinecraftVersion,
    cached_spawners: &[(Pos, String)],
    spawner_delays: &mut FastMap<Pos, u16>,
    light_cache: &mut Option<crate::world_logic::LightGrid>,
    vibrations: &mut Vec<(Pos, u8)>,
) -> bool {
    if cached_spawners.is_empty() || env.is_peaceful() {
        return false;
    }
    let water_op = version.rules().water_light_opacity;
    let mut spawned_any = false;
    for (sp_ref, mob_name) in cached_spawners {
        let sp = *sp_ref;
        if let Some(pp) = env.player_pos {
            let sc = sp.center();
            let d2 = (sc[0] - pp[0]).powi(2) + (sc[1] - pp[1]).powi(2) + (sc[2] - pp[2]).powi(2);
            if d2 > 256.0 {
                continue; // Player > 16 blocks away: delay freezes without resetting!
            }
        }
        let (init_delay, min_delay, max_delay) = match blocks.get(&sp) {
            Some(Block::Custom { props, .. }) => {
                let d0 = props.get("delay").and_then(|s| s.parse::<u16>().ok()).unwrap_or(20);
                let mn = props.get("min_delay").and_then(|s| s.parse::<u16>().ok()).unwrap_or(200);
                let mx = props.get("max_delay").and_then(|s| s.parse::<u16>().ok()).unwrap_or(799).max(mn);
                (d0, mn, mx)
            }
            _ => continue,
        };
        let delay = spawner_delays.entry(sp).or_insert(init_delay);
        if *delay > 0 {
            *delay -= 1;
            if *delay > 0 {
                continue;
            }
        }
        let span = (max_delay - min_delay) as u64 + 1;
        *delay = min_delay + ((splitmix64(rng_state) % span) as u16);

        let Some(mk) = MobKind::from_str(mob_name) else {
            continue;
        };
        // Exact Mojang 9×9×9 same-mob-type cap (`maxNearbyEntities = 6`):
        let mut same_type_nearby = entities
            .iter()
            .filter(|e| {
                e.alive
                    && matches!(e.kind, EntityKind::Mob { mob_type, .. } if mob_type == mk)
                    && (e.pos[0] - (sp.x as f64 + 0.5)).abs() <= 4.5
                    && (e.pos[1] - (sp.y as f64 + 0.5)).abs() <= 4.5
                    && (e.pos[2] - (sp.z as f64 + 0.5)).abs() <= 4.5
            })
            .count();
        if same_type_nearby >= 6 {
            continue;
        }
        let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
        let mut valid_cells: Vec<Pos> = Vec::new();
        for dy in -1..=1 {
            for dx in -4..=4 {
                for dz in -4..=4 {
                    let cand = sp.add(dx, dy, dz);
                    if cand != sp && spawner_can_spawn_at(blocks, cand, mk, lg, version, env) {
                        valid_cells.push(cand);
                    }
                }
            }
        }
        if valid_cells.is_empty() {
            continue;
        }
        // Up to `spawnCount = 4` independent attempts per wave (using random 9×3×9 draws;
        // ensures wave spawns >= 1 when valid mid-air cells exist, up to 4 and capped at 6 nearby!)
        let mut wave_spawned = 0usize;
        for attempt in 0..4usize {
            if same_type_nearby >= 6 {
                break;
            }
            let r = splitmix64(rng_state);
            let dx = ((r % 9) as i32) - 4;
            let dy = (((r >> 8) % 3) as i32) - 1;
            let dz = (((r >> 16) % 9) as i32) - 4;
            let mut chosen = sp.add(dx, dy, dz);
            if !valid_cells.contains(&chosen) {
                if attempt == 0 && wave_spawned == 0 {
                    chosen = valid_cells[crate::detmath::pick(splitmix64(rng_state), valid_cells.len())];
                } else {
                    continue;
                }
            }
            let eid = *next_entity_id;
            *next_entity_id += 1;
            entities.push(Entity::new_mob(
                eid,
                [chosen.x as f64 + 0.5, chosen.y as f64 + 0.02, chosen.z as f64 + 0.5],
                [0.0, 0.0, 0.0],
                mk,
            ));
            vibrations.push((chosen, VIB_ENTITY_PLACE));
            same_type_nearby += 1;
            wave_spawned += 1;
            spawned_any = true;
        }
    }
    spawned_any
}

#[allow(clippy::too_many_arguments)]
pub fn tick_random_blocks_dirty(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    rng_state: &mut u64,
    env: &WorldEnvironment,
    version: MinecraftVersion,
    cached_cacti: &[Pos],
    cached_spawners: &[(Pos, String)],
    cached_candidates: &[Pos],
    waterlogged: &BTreeSet<Pos>,
    light_cache: &mut Option<crate::world_logic::LightGrid>,
    light_cache_dirty: &mut bool,
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> (Vec<Pos>, Vec<(Pos, u8)>) {
    let mut changed = Vec::new();
    let mut vibrations = Vec::new();

    // 1. Immediate Cactus survival & horizontal-blocker auto-break (every GT; 0 item loss!)
    for &cp in cached_cacti {
        if !matches!(get_block(blocks, cp), Block::Custom { id, .. } if id == "cactus") {
            continue;
        }
        let below = get_block(blocks, cp.offset(Dir::Down));
        let valid_base = matches!(
            below,
            Block::Falling {
                kind: GravityKind::Sand | GravityKind::RedSand
            }
        ) || matches!(below, Block::Custom { id, .. } if matches!(id.as_str(), "cactus" | "sand" | "red_sand"));
        let blocker_dir = Dir::HORIZONTAL.iter().copied().find(|&d| {
            let nb = get_block(blocks, cp.offset(d));
            nb.is_collidable() || matches!(nb, Block::Fluid { kind: FluidKind::Lava, .. })
        });
        if !valid_base || blocker_dir.is_some() {
            let (bx, bz) = blocker_dir
                .map(|d| d.delta())
                .map(|(x, _, z)| (x as f64, z as f64))
                .unwrap_or((0.0, 0.0));
            let mut cur = cp;
            while matches!(get_block(blocks, cur), Block::Custom { id, .. } if id == "cactus") {
                note_dirty_opt(&mut dirty_orig, blocks, cur);
                blocks.remove(&cur);
                changed.push(cur);
                vibrations.push((cur, VIB_BLOCK_DESTROY));
                let eid = *next_entity_id;
                *next_entity_id += 1;
                entities.push(Entity {
                    id: eid,
                    pos: [
                        cur.x as f64 + 0.5 - bx * 0.35,
                        cur.y as f64 + 0.35,
                        cur.z as f64 + 0.5 - bz * 0.35,
                    ],
                    vel: [-bx * 0.14, 0.16, -bz * 0.14],
                    kind: EntityKind::Item {
                        name: "cactus".into(),
                        count: 1,
                    },
                    age: 0,
                    on_ground: false,
                    alive: true,
                });
                cur = cur.offset(Dir::Up);
            }
        }
    }

    // 2. Monster Spawner (`spawner`) legacy standalone fallback (Simulator calls `step_monster_spawners` every GT!)
    if gt > 0 && gt % 40 == 0 && !cached_spawners.is_empty() {
        let mut temp_delays: FastMap<Pos, u16> = fast_map();
        for (sp, _) in cached_spawners {
            temp_delays.insert(*sp, 0);
        }
        let _ = step_monster_spawners(
            blocks,
            entities,
            next_entity_id,
            rng_state,
            env,
            version,
            cached_spawners,
            &mut temp_delays,
            light_cache,
            &mut vibrations,
        );
    }

    // 3. Random-tick engine (`random_tick_speed` per 4096 blocks/GT; default 3, 4096 = every GT)
    let rts = env.random_tick_speed;
    if rts == 0 || cached_candidates.is_empty() {
        return (changed, vibrations);
    }

    if *light_cache_dirty {
        *light_cache = None;
        *light_cache_dirty = false;
    }
    let water_op = version.rules().water_light_opacity;
    let is_bedrock = matches!(version, MinecraftVersion::Bedrock1_21);

    for &pos in cached_candidates {
        let hit = if rts >= 4096 {
            true
        } else {
            (splitmix64(rng_state) % 4096) < (rts as u64)
        };
        if !hit {
            continue;
        }
        let blk = get_block(blocks, pos).clone();
        let prev_ch = changed.len();
        apply_random_tick_to_block(pos, blk, blocks, waterlogged, entities, next_entity_id, rng_state, env, water_op, is_bedrock, rts, light_cache, &mut changed, &mut vibrations, &mut dirty_orig);
        if changed.len() != prev_ch {
            *light_cache = None;
            *light_cache_dirty = true;
        }
    }

    (changed, vibrations)
}

#[allow(clippy::too_many_arguments)]
fn apply_random_tick_to_block(
    pos: Pos,
    blk: Block,
    blocks: &mut BTreeMap<Pos, Block>,
    waterlogged: &BTreeSet<Pos>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    rng_state: &mut u64,
    env: &WorldEnvironment,
    water_op: u8,
    is_bedrock: bool,
    rts: u32,
    light_cache: &mut Option<crate::world_logic::LightGrid>,
    changed: &mut Vec<Pos>,
    _vibrations: &mut Vec<(Pos, u8)>,
    dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
) {
    match blk {
        Block::Solid {
            material: Material::Ice,
        } => {
            let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
            if lg.block_light_at(pos) >= 11 {
                note_dirty_opt(dirty_orig, blocks, pos);
                if env.dimension == Dimension::Nether {
                    blocks.remove(&pos);
                } else {
                    blocks.insert(pos, Block::Fluid { kind: FluidKind::Water, level: 0 });
                }
                changed.push(pos);
            }
        }
        Block::Custom { ref id, .. } if id == "ice" => {
            let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
            if lg.block_light_at(pos) >= 11 {
                note_dirty_opt(dirty_orig, blocks, pos);
                if env.dimension == Dimension::Nether {
                    blocks.remove(&pos);
                } else {
                    blocks.insert(pos, Block::Fluid { kind: FluidKind::Water, level: 0 });
                }
                changed.push(pos);
            }
        }
        ref b if b.is_grass_block() => {
            let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
            let above = get_block(blocks, pos.offset(Dir::Up));
            if crate::world_logic::block_suffocates_grass(above) {
                note_dirty_opt(dirty_orig, blocks, pos);
                blocks.insert(pos, Block::solid_mat(Material::Dirt));
                changed.push(pos);
            } else if lg.effective_light_at(pos.offset(Dir::Up)) >= 9 {
                for _ in 0..4 {
                    let r = splitmix64(rng_state);
                    let dx = ((r % 3) as i32) - 1;
                    let dy = (((r >> 8) % 5) as i32) - 3;
                    let dz = (((r >> 16) % 3) as i32) - 1;
                    let tp = pos.add(dx, dy, dz);
                    if get_block(blocks, tp).is_dirt() {
                        let tabove = get_block(blocks, tp.offset(Dir::Up));
                        if !tabove.is_collidable()
                            && !tabove.is_water()
                            && lg.effective_light_at(tp.offset(Dir::Up)) >= 4
                        {
                            note_dirty_opt(dirty_orig, blocks, tp);
                            blocks.insert(tp, Block::solid_mat(Material::GrassBlock));
                            changed.push(tp);
                        }
                    }
                }
            }
        }
        Block::Custom { ref id, ref props, .. } if id == "chorus_flower" => {
            let age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
            let below = get_block(blocks, pos.offset(Dir::Down));
            let valid_base = matches!(below, Block::Custom { id: ref bid, .. } if matches!(bid.as_str(), "end_stone" | "chorus_plant"));
            if age < 5 && valid_base && get_block(blocks, pos.offset(Dir::Up)).is_air() {
                let up = pos.offset(Dir::Up);
                note_dirty_opt(dirty_orig, blocks, pos);
                note_dirty_opt(dirty_orig, blocks, up);
                blocks.insert(pos, Block::custom("chorus_plant", BTreeMap::new()));
                let mut fp = BTreeMap::new();
                fp.insert("age".into(), (age + 1).to_string());
                blocks.insert(up, Block::custom("chorus_flower", fp));
                changed.push(pos);
                changed.push(up);
            }
        }
        Block::Custom { ref id, ref props, .. }
            if id == "pointed_dripstone"
                && props.get("vertical_direction").map(String::as_str) == Some("down")
                && !matches!(get_block(blocks, pos.offset(Dir::Down)), Block::Custom { id: ref d, .. } if d == "pointed_dripstone") =>
        {
            let mut top = pos;
            for _ in 0..10 {
                let up = top.offset(Dir::Up);
                if matches!(get_block(blocks, up), Block::Custom { id: ref u, .. } if u == "pointed_dripstone") {
                    top = up;
                } else {
                    break;
                }
            }
            let ceiling_pos = top.offset(Dir::Up);
            let ceiling_blk = get_block(blocks, ceiling_pos).clone();
            if matches!(ceiling_blk, Block::Custom { ref id, .. } if id == "mud") {
                if rts >= 4096 || (splitmix64(rng_state) % 256) < 45 {
                    note_dirty_opt(dirty_orig, blocks, ceiling_pos);
                    blocks.insert(ceiling_pos, Block::custom("clay", BTreeMap::new()));
                    changed.push(ceiling_pos);
                }
            } else {
                let above_ceil_pos = ceiling_pos.offset(Dir::Up);
                let above_ceil = get_block(blocks, above_ceil_pos);
                let fluid_above = match above_ceil {
                    Block::Fluid { kind: FluidKind::Water, level: 0 } | Block::BubbleColumn { .. } => Some(FluidKind::Water),
                    Block::Fluid { kind: FluidKind::Lava, level: 0 } => Some(FluidKind::Lava),
                    b if is_wl_at(b, above_ceil_pos, waterlogged) => Some(FluidKind::Water),
                    _ => None,
                };
                if let Some(fk) = fluid_above {
                    let prob = if fk == FluidKind::Water { 45 } else { 15 };
                    if rts >= 4096 || (splitmix64(rng_state) % 256) < prob {
                        for dy in 1..=10 {
                            let cp = pos.add(0, -dy, 0);
                            let cb = get_block(blocks, cp).clone();
                            if cb.is_air() {
                                continue;
                            }
                            match cb {
                                Block::Container { kind: ContainerKind::Cauldron, signal, .. } => {
                                    if fk == FluidKind::Water && signal < 3 {
                                        note_dirty_opt(dirty_orig, blocks, cp);
                                        blocks.insert(cp, Block::Container { kind: ContainerKind::Cauldron, signal: signal + 1, items: 0 });
                                        changed.push(cp);
                                    } else if fk == FluidKind::Lava && signal == 0 {
                                        note_dirty_opt(dirty_orig, blocks, cp);
                                        blocks.insert(cp, Block::custom("lava_cauldron", BTreeMap::new()));
                                        changed.push(cp);
                                    }
                                }
                                Block::Custom { id: ref cid, .. } if cid == "cauldron" => {
                                    note_dirty_opt(dirty_orig, blocks, cp);
                                    if fk == FluidKind::Lava {
                                        blocks.insert(cp, Block::custom("lava_cauldron", BTreeMap::new()));
                                    } else {
                                        let mut np = BTreeMap::new();
                                        np.insert("level".into(), "1".into());
                                        blocks.insert(cp, Block::custom("water_cauldron", np));
                                    }
                                    changed.push(cp);
                                }
                                Block::Custom { id: ref cid, props: ref cprops, .. } if cid == "water_cauldron" && fk == FluidKind::Water => {
                                    let lvl = cprops.get("level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1);
                                    if lvl < 3 {
                                        note_dirty_opt(dirty_orig, blocks, cp);
                                        let mut np = cprops.clone();
                                        np.insert("level".into(), (lvl + 1).to_string());
                                        blocks.insert(cp, Block::custom("water_cauldron", np));
                                        changed.push(cp);
                                    }
                                }
                                _ => {}
                            }
                            break;
                        }
                    }
                    // Wave 17 Gap #5: Pointed Dripstone stalactite & stalagmite growth (Water + `dripstone_block` ceiling, 64/5625 per RT)!
                    let ceil_is_dripstone_blk = matches!(ceiling_blk, Block::Custom { ref id, .. } if id == "dripstone_block");
                    if fk == FluidKind::Water
                        && ceil_is_dripstone_blk
                        && (rts >= 4096 || (splitmix64(rng_state) % 5625) < 64)
                    {
                        let stal_len = (top.y - pos.y + 1) as usize;
                        let down_pos = pos.offset(Dir::Down);
                        let can_grow_stal = stal_len < 7 && get_block(blocks, down_pos).is_air();
                        let mut stalagmite_pos: Option<Pos> = None;
                        for dy in 1..=10 {
                            let cp = pos.add(0, -dy, 0);
                            let cb = get_block(blocks, cp);
                            if cb.is_air() {
                                continue;
                            }
                            if matches!(cb, Block::Custom { ref id, ref props, .. } if id == "pointed_dripstone" && props.get("vertical_direction").map(String::as_str) == Some("up")) {
                                let mut sg_len = 1usize;
                                let mut cur = cp.offset(Dir::Down);
                                while matches!(get_block(blocks, cur), Block::Custom { ref id, ref props, .. } if id == "pointed_dripstone" && props.get("vertical_direction").map(String::as_str) == Some("up")) {
                                    sg_len += 1;
                                    cur = cur.offset(Dir::Down);
                                }
                                let up_sg = cp.offset(Dir::Up);
                                if sg_len < 7 && up_sg.y < pos.y && get_block(blocks, up_sg).is_air() {
                                    stalagmite_pos = Some(up_sg);
                                }
                            } else if cb.has_sturdy_top() {
                                let up_sg = cp.offset(Dir::Up);
                                if up_sg.y < pos.y && get_block(blocks, up_sg).is_air() {
                                    stalagmite_pos = Some(up_sg);
                                }
                            }
                            break;
                        }
                        let grow_stal = match (can_grow_stal, stalagmite_pos.is_some()) {
                            (true, true) => (splitmix64(rng_state) & 1) == 0,
                            (true, false) => true,
                            (false, true) => false,
                            (false, false) => false,
                        };
                        if grow_stal && can_grow_stal {
                            note_dirty_opt(dirty_orig, blocks, down_pos);
                            let mut np = BTreeMap::new();
                            np.insert("vertical_direction".into(), "down".into());
                            np.insert("thickness".into(), "tip".into());
                            blocks.insert(down_pos, Block::custom("pointed_dripstone", np));
                            changed.push(down_pos);
                            recompute_dripstone_thickness_column(blocks, down_pos, changed, dirty_orig);
                        } else if let Some(sgp) = stalagmite_pos {
                            note_dirty_opt(dirty_orig, blocks, sgp);
                            let mut np = BTreeMap::new();
                            np.insert("vertical_direction".into(), "up".into());
                            np.insert("thickness".into(), "tip".into());
                            blocks.insert(sgp, Block::custom("pointed_dripstone", np));
                            changed.push(sgp);
                            recompute_dripstone_thickness_column(blocks, sgp, changed, dirty_orig);
                        }
                    }
                }
            }
        }
        Block::Custom { ref id, .. } if id == "budding_amethyst" => {
            if rts >= 4096 || (splitmix64(rng_state) % 5) == 0 {
                let face_idx = crate::detmath::pick(splitmix64(rng_state), Dir::ALL.len());
                let dir = Dir::ALL[face_idx];
                let gp = pos.offset(dir);
                let cur = get_block(blocks, gp).clone();
                let next_stage = match cur {
                    Block::Air => Some("small_amethyst_bud"),
                    Block::Custom { ref id, .. } if id == "small_amethyst_bud" => Some("medium_amethyst_bud"),
                    Block::Custom { ref id, .. } if id == "medium_amethyst_bud" => Some("large_amethyst_bud"),
                    Block::Custom { ref id, .. } if id == "large_amethyst_bud" => Some("amethyst_cluster"),
                    _ => None,
                };
                if let Some(stage) = next_stage {
                    note_dirty_opt(dirty_orig, blocks, gp);
                    let mut np = BTreeMap::new();
                    np.insert("facing".into(), dir.as_str().into());
                    blocks.insert(gp, Block::custom(stage, np));
                    changed.push(gp);
                }
            }
        }
        Block::Custom { ref id, mut props, .. } if id == "cactus" => {
            if get_block(blocks, pos.offset(Dir::Up)).is_air() {
                let mut height = 1;
                let mut cur = pos.offset(Dir::Down);
                while matches!(get_block(blocks, cur), Block::Custom { id, .. } if id == "cactus") {
                    height += 1;
                    cur = cur.offset(Dir::Down);
                }
                if height < 3 {
                    let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
                    if age >= 15 {
                        note_dirty_opt(dirty_orig, blocks, pos);
                        props.insert("age".into(), "0".into());
                        blocks.insert(pos, Block::custom("cactus", props));
                        let mut np = BTreeMap::new();
                        np.insert("age".into(), "0".into());
                        let up = pos.offset(Dir::Up);
                        note_dirty_opt(dirty_orig, blocks, up);
                        blocks.insert(up, Block::custom("cactus", np));
                        changed.push(up);
                    } else {
                        note_dirty_opt(dirty_orig, blocks, pos);
                        props.insert("age".into(), (age + 1).to_string());
                        blocks.insert(pos, Block::custom("cactus", props));
                    }
                }
            }
        }
        Block::Custom { ref id, mut props, .. } if id == "sugar_cane" => {
            if get_block(blocks, pos.offset(Dir::Up)).is_air() {
                let mut height = 1;
                let mut base = pos;
                while matches!(get_block(blocks, base.offset(Dir::Down)), Block::Custom { id, .. } if id == "sugar_cane") {
                    height += 1;
                    base = base.offset(Dir::Down);
                }
                let soil = base.offset(Dir::Down);
                let has_water = Dir::HORIZONTAL.iter().any(|&d| get_block(blocks, soil.offset(d)).is_water());
                if height < 3 && has_water {
                    let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
                    if age >= 15 {
                        note_dirty_opt(dirty_orig, blocks, pos);
                        props.insert("age".into(), "0".into());
                        blocks.insert(pos, Block::custom("sugar_cane", props));
                        let mut np = BTreeMap::new();
                        np.insert("age".into(), "0".into());
                        let up = pos.offset(Dir::Up);
                        note_dirty_opt(dirty_orig, blocks, up);
                        blocks.insert(up, Block::custom("sugar_cane", np));
                        changed.push(up);
                    } else {
                        note_dirty_opt(dirty_orig, blocks, pos);
                        props.insert("age".into(), (age + 1).to_string());
                        blocks.insert(pos, Block::custom("sugar_cane", props));
                    }
                }
            }
        }
        Block::Custom { ref id, mut props, .. } if id == "farmland" => {
            let hydrated = is_farmland_hydrated(blocks, pos);
            let cur_m: u8 = props.get("moisture").and_then(|s| s.parse().ok()).unwrap_or(0);
            let next_m = if hydrated { 7 } else { cur_m.saturating_sub(1) };
            if next_m != cur_m {
                note_dirty_opt(dirty_orig, blocks, pos);
                props.insert("moisture".into(), next_m.to_string());
                blocks.insert(pos, Block::custom("farmland", props));
                changed.push(pos);
            }
        }
        Block::Custom { ref id, mut props, .. }
            if matches!(id.as_str(), "wheat" | "carrots" | "potatoes" | "beetroots") =>
        {
            let max_age: u8 = if id == "beetroots" { 3 } else { 7 };
            let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
            if age < max_age {
                let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
                let cc = crop_growth_speed(blocks, pos, lg);
                if cc.can_grow && cc.growth_speed > 0.0 {
                    let denom = ((25.0 / cc.growth_speed).floor() as u64) + 1;
                    let beet_ok = id != "beetroots" || (splitmix64(rng_state) % 3 != 0);
                    if beet_ok && (splitmix64(rng_state) % denom) == 0 {
                        note_dirty_opt(dirty_orig, blocks, pos);
                        props.insert("age".into(), (age + 1).to_string());
                        blocks.insert(pos, Block::custom(id.clone(), props));
                        changed.push(pos);
                    }
                }
            }
        }
        Block::Custom { ref id, .. } if id == "nether_portal" && env.dimension == Dimension::Overworld => {
            // Exact vanilla Overworld Nether Portal Zombified Piglin spawning (2/2000 Normal per random tick!)
            if rts >= 4096 || (splitmix64(rng_state) % 1000) == 0 {
                let mut base = pos;
                while matches!(get_block(blocks, base.offset(Dir::Down)), Block::Custom { id: ref bid, .. } if bid == "nether_portal") {
                    base = base.offset(Dir::Down);
                }
                if get_block(blocks, base.offset(Dir::Down)).is_collidable() {
                    let pid = *next_entity_id;
                    *next_entity_id += 1;
                    entities.push(Entity::new_mob(
                        pid,
                        [base.x as f64 + 0.5, base.y as f64 + 0.02, base.z as f64 + 0.5],
                        [0.0, 0.0, 0.0],
                        MobKind::ZombifiedPiglin,
                    ));
                }
            }
        }
        // Wave 17 Gap #6: Authentic `ChangeOverTimeBlock` 4-block Manhattan copper oxidation (including native `Block::CopperBulb`!)
        ref b if matches!(crate::world_logic::unwaxed_copper_stage(b), Some(st) if st < 3) => {
            let self_stage = crate::world_logic::unwaxed_copper_stage(b).unwrap_or(0);
            // Scan all unwaxed copper blocks within Manhattan distance <= 4 (excluding self):
            // ANY neighbor with `other_stage < self_stage` strictly HALTS oxidation (0% even at rts >= 4096)!
            let mut lower = 0u32;
            let mut same = 0u32;
            let mut higher = 0u32;
            for (&np, nb) in blocks.iter() {
                if np == pos {
                    continue;
                }
                let md = (np.x - pos.x).abs() + (np.y - pos.y).abs() + (np.z - pos.z).abs();
                if md > 4 {
                    continue;
                }
                if let Some(ost) = crate::world_logic::unwaxed_copper_stage(nb) {
                    if ost < self_stage {
                        lower += 1;
                        break;
                    } else if ost == self_stage {
                        same += 1;
                    } else {
                        higher += 1;
                    }
                }
            }
            if lower == 0 {
                let c = (higher + 1) as f64 / (higher + same + 1) as f64;
                let m = if self_stage == 0 { 0.75 } else { 1.0 };
                let p = m * c * c;
                let base_hit = rts >= 4096 || (splitmix64(rng_state) % 1125) < 64;
                let stage_hit = if rts >= 4096 && same == 0 {
                    true
                } else {
                    (((splitmix64(rng_state) & 0xFFFF) as f64) / 65536.0) < p
                };
                if base_hit && stage_hit {
                    let next_blk: Option<Block> = match b {
                        Block::CopperBulb { lit, powered } => {
                            let mut np = BTreeMap::new();
                            np.insert("lit".into(), if *lit { "true" } else { "false" }.into());
                            np.insert("powered".into(), if *powered { "true" } else { "false" }.into());
                            Some(Block::custom("exposed_copper_bulb", np))
                        }
                        Block::Container { kind: ContainerKind::CopperChest, .. } => {
                            Some(Block::custom("exposed_copper_chest", BTreeMap::new()))
                        }
                        Block::Custom { id, props, .. } => {
                            let nid: Option<String> = if id == "copper_block" {
                                Some("exposed_copper".into())
                            } else if id == "exposed_copper" {
                                Some("weathered_copper".into())
                            } else if id == "weathered_copper" {
                                Some("oxidized_copper".into())
                            } else if let Some(rest) = id.strip_prefix("weathered_") {
                                Some(format!("oxidized_{}", rest))
                            } else if let Some(rest) = id.strip_prefix("exposed_") {
                                Some(format!("weathered_{}", rest))
                            } else {
                                Some(format!("exposed_{}", id))
                            };
                            nid.map(|s| Block::custom(s, props.clone()))
                        }
                        _ => None,
                    };
                    if let Some(nb) = next_blk {
                        note_dirty_opt(dirty_orig, blocks, pos);
                        blocks.insert(pos, nb);
                        changed.push(pos);
                    }
                }
            }
        }
        Block::Custom { ref id, .. }
            if (id.ends_with("_sapling") && id != "bamboo_sapling") || id == "azalea" || id == "flowering_azalea" =>
        {
            if rts >= 4096 || (splitmix64(rng_state) % 7) == 0 {
                let lg = light_cache
                    .get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
                if lg.effective_light_at(pos) >= 9 {
                    let _ = try_grow_sapling_dirty(blocks, pos, id, changed, rng_state, dirty_orig);
                }
            }
        }
        ref b if b.is_decaying_leaf() => {
            // Vanilla natural leaf decay for non-persistent leaves at `distance >= 7` (5% sapling drop, 2.5% Jungle)!
            let sap_drop = b.leaf_sapling_drop();
            let denom: u64 = if matches!(b, Block::Leaves { kind: LeafKind::Jungle, .. })
                || matches!(b, Block::Custom { id, .. } if id == "jungle_leaves")
            {
                40
            } else {
                20
            };
            note_dirty_opt(dirty_orig, blocks, pos);
            blocks.remove(&pos);
            changed.push(pos);
            if let Some(sap_item) = sap_drop {
                if (splitmix64(rng_state) % denom) == 0 {
                    let eid = *next_entity_id;
                    *next_entity_id += 1;
                    entities.push(Entity {
                        id: eid,
                        pos: [pos.x as f64 + 0.5, pos.y as f64 + 0.25, pos.z as f64 + 0.5],
                        vel: [0.0, 0.08, 0.0],
                        kind: EntityKind::Item {
                            name: sap_item.into(),
                            count: 1,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                }
            }
        }
        // Vanilla open-sky Rain / Snow Cauldron filling (`handlePrecipitation`: 5% rain, 10% powder snow when `env.snowy`!)
        Block::Container {
            kind: ContainerKind::Cauldron,
            signal,
            ..
        } if env.precipitation() != Precipitation::None && signal < 3 => {
            let snow = env.precipitation() == Precipitation::Snow;
            if can_see_sky(blocks, pos) {
                if snow && signal == 0 {
                    if rts >= 4096 || (splitmix64(rng_state) % 10) == 0 {
                        note_dirty_opt(dirty_orig, blocks, pos);
                        let mut np = BTreeMap::new();
                        np.insert("level".into(), "1".into());
                        blocks.insert(pos, Block::custom("powder_snow_cauldron", np));
                        changed.push(pos);
                    }
                } else if !snow && (rts >= 4096 || (splitmix64(rng_state) % 20) == 0) {
                    note_dirty_opt(dirty_orig, blocks, pos);
                    blocks.insert(
                        pos,
                        Block::Container {
                            kind: ContainerKind::Cauldron,
                            signal: signal + 1,
                            items: 0,
                        },
                    );
                    changed.push(pos);
                }
            }
        }
        Block::Custom { ref id, ref props, .. }
            if env.precipitation() != Precipitation::None
                && matches!(id.as_str(), "cauldron" | "water_cauldron" | "powder_snow_cauldron") =>
        {
            let snow = env.precipitation() == Precipitation::Snow;
            let matches_precip = if id == "cauldron" {
                true
            } else if snow {
                id == "powder_snow_cauldron"
            } else {
                id == "water_cauldron"
            };
            if matches_precip {
                let want_id = if snow { "powder_snow_cauldron" } else { "water_cauldron" };
                let cur_lvl = if id == "cauldron" {
                    0u8
                } else {
                    props.get("level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1)
                };
                if cur_lvl < 3 && can_see_sky(blocks, pos) {
                    let denom = if snow { 10 } else { 20 };
                    if rts >= 4096 || (splitmix64(rng_state) % denom) == 0 {
                        note_dirty_opt(dirty_orig, blocks, pos);
                        let mut np = props.clone();
                        np.insert("level".into(), (cur_lvl + 1).to_string());
                        blocks.insert(pos, Block::custom(want_id, np));
                        changed.push(pos);
                    }
                }
            }
        }
        // Vanilla Redstone Ore / Deepslate Redstone Ore random-tick extinguish (`lit="true"` -> `"false"`)!
        Block::Custom { ref id, ref props, .. }
            if matches!(id.as_str(), "redstone_ore" | "deepslate_redstone_ore")
                && props.get("lit").map(String::as_str) == Some("true") =>
        {
            note_dirty_opt(dirty_orig, blocks, pos);
            let mut np = props.clone();
            np.insert("lit".into(), "false".into());
            blocks.insert(pos, Block::custom(id.clone(), np));
            changed.push(pos);
        }
        // Vanilla Kelp random-tick growth (`age 0..25`, 14% per random tick into any Water cell above)!
        Block::Custom { ref id, ref props, .. } if id == "kelp" => {
            let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
            let up = pos.offset(Dir::Up);
            if age < 25
                && matches!(get_block(blocks, up), Block::Fluid { kind: FluidKind::Water, .. })
                && (rts >= 4096 || (splitmix64(rng_state) % 100) < 14)
            {
                note_dirty_opt(dirty_orig, blocks, pos);
                blocks.insert(pos, Block::custom("kelp_plant", BTreeMap::new()));
                let mut np = BTreeMap::new();
                np.insert("age".into(), (age + 1).min(25).to_string());
                note_dirty_opt(dirty_orig, blocks, up);
                blocks.insert(up, Block::custom("kelp", np));
                changed.push(pos);
                changed.push(up);
            }
        }
        // Vanilla Turtle Egg Sand + Dawn (21600..=22550) random-tick hatching (`hatch 0->1->2 -> baby Turtles`)!
        Block::Custom { ref id, ref props, .. } if id == "turtle_egg" => {
            let below = get_block(blocks, pos.offset(Dir::Down));
            let on_sand = matches!(
                below,
                Block::Falling {
                    kind: GravityKind::Sand | GravityKind::RedSand
                }
            ) || matches!(below, Block::Custom { id: ref bid, .. } if matches!(bid.as_str(), "sand" | "red_sand"));
            if on_sand {
                let tod = env.time_of_day % 24000;
                let is_dawn = (21600..=22550).contains(&tod);
                if is_dawn || rts >= 4096 || (splitmix64(rng_state) % 500) == 0 {
                    let hatch = props.get("hatch").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                    let eggs = props.get("eggs").and_then(|s| s.parse::<u8>().ok()).unwrap_or(1).clamp(1, 4);
                    note_dirty_opt(dirty_orig, blocks, pos);
                    if hatch < 2 {
                        let mut np = props.clone();
                        np.insert("hatch".into(), (hatch + 1).to_string());
                        blocks.insert(pos, Block::custom("turtle_egg", np));
                    } else {
                        blocks.remove(&pos);
                        for k in 0..eggs {
                            let tid = *next_entity_id;
                            *next_entity_id += 1;
                            let ox = ((k as f64) - (eggs as f64 - 1.0) * 0.5) * 0.15;
                            let mut turtle = Entity::new_mob(
                                tid,
                                [pos.x as f64 + 0.5 + ox, pos.y as f64 + 0.05, pos.z as f64 + 0.5],
                                [0.0, 0.05, 0.0],
                                MobKind::Turtle,
                            );
                            if let EntityKind::Mob { baby, .. } = &mut turtle.kind {
                                *baby = true;
                            }
                            entities.push(turtle);
                        }
                    }
                    changed.push(pos);
                }
            }
        }
        // Vanilla Melon / Pumpkin Stem growth (`age 0..7`) & mature fruiting (`attached_*_stem[facing]` + `farmland -> dirt`)!
        Block::Custom { ref id, mut props, .. }
            if matches!(id.as_str(), "melon_stem" | "pumpkin_stem") =>
        {
            let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
            let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
            if lg.effective_light_at(pos.offset(Dir::Up)) >= 9 {
                let cc = crop_growth_speed(blocks, pos, lg);
                if cc.growth_speed > 0.0 {
                    let denom = ((25.0 / cc.growth_speed).floor() as u64) + 1;
                    if rts >= 4096 || (splitmix64(rng_state) % denom) == 0 {
                        if age < 7 {
                            note_dirty_opt(dirty_orig, blocks, pos);
                            props.insert("age".into(), (age + 1).to_string());
                            blocks.insert(pos, Block::custom(id.clone(), props));
                            changed.push(pos);
                        } else {
                            let is_melon = id == "melon_stem";
                            let fruit_id = if is_melon { "melon" } else { "pumpkin" };
                            let attached_id = if is_melon { "attached_melon_stem" } else { "attached_pumpkin_stem" };
                            // Vanilla skips fruiting if an identical fruit already sits adjacent
                            let already_fruited = Dir::HORIZONTAL.iter().any(|&d| {
                                matches!(get_block(blocks, pos.offset(d)), Block::Custom { id: ref fid, .. } if fid == fruit_id)
                            });
                            if !already_fruited {
                                let d = Dir::HORIZONTAL[(splitmix64(rng_state) & 3) as usize];
                                let fp = pos.offset(d);
                                let fbelow_pos = fp.offset(Dir::Down);
                                let fbelow = get_block(blocks, fbelow_pos);
                                let valid_soil = fbelow.is_dirt()
                                    || fbelow.is_grass_block()
                                    || matches!(
                                        fbelow,
                                        Block::Custom { id: ref sid, .. }
                                            if matches!(
                                                sid.as_str(),
                                                "farmland" | "dirt" | "grass_block" | "coarse_dirt" | "podzol" | "rooted_dirt" | "moss_block" | "pale_moss_block" | "mud" | "muddy_mangrove_roots"
                                            )
                                    );
                                if get_block(blocks, fp).is_air() && valid_soil {
                                    let was_farmland = matches!(fbelow, Block::Custom { id: ref sid, .. } if sid == "farmland");
                                    note_dirty_opt(dirty_orig, blocks, fp);
                                    blocks.insert(fp, Block::custom(fruit_id, BTreeMap::new()));
                                    changed.push(fp);
                                    note_dirty_opt(dirty_orig, blocks, pos);
                                    let mut ap = BTreeMap::new();
                                    ap.insert("facing".into(), d.as_str().into());
                                    blocks.insert(pos, Block::custom(attached_id, ap));
                                    changed.push(pos);
                                    if was_farmland {
                                        note_dirty_opt(dirty_orig, blocks, fbelow_pos);
                                        blocks.insert(fbelow_pos, Block::solid_mat(Material::Dirt));
                                        changed.push(fbelow_pos);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        // Vanilla Snow layer melt at `block_light >= 12` (Java removes entire stack; Bedrock decrements `layers - 1`)!
        Block::Custom { ref id, ref props, .. } if id == "snow" => {
            let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
            if lg.block_light_at(pos) >= 12 {
                let layers: u8 = props.get("layers").and_then(|s| s.parse().ok()).unwrap_or(1);
                note_dirty_opt(dirty_orig, blocks, pos);
                if is_bedrock && layers > 1 {
                    let mut np = props.clone();
                    np.insert("layers".into(), (layers - 1).to_string());
                    blocks.insert(pos, Block::custom("snow", np));
                } else {
                    blocks.remove(&pos);
                }
                changed.push(pos);
            }
        }
        // Vanilla Bamboo Sapling -> Bamboo random-tick growth (1/3 when light >= 9)!
        Block::Custom { ref id, .. } if id == "bamboo_sapling" => {
            let up = pos.offset(Dir::Up);
            if get_block(blocks, up).is_air() && (rts >= 4096 || (splitmix64(rng_state) % 3) == 0) {
                let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
                if lg.effective_light_at(up) >= 9 {
                    note_dirty_opt(dirty_orig, blocks, pos);
                    note_dirty_opt(dirty_orig, blocks, up);
                    let mut bp = BTreeMap::new();
                    bp.insert("age".into(), "0".into());
                    bp.insert("leaves".into(), "none".into());
                    bp.insert("stage".into(), "0".into());
                    blocks.insert(pos, Block::custom("bamboo", bp));
                    let mut tp = BTreeMap::new();
                    tp.insert("age".into(), "0".into());
                    tp.insert("leaves".into(), "small".into());
                    tp.insert("stage".into(), "0".into());
                    blocks.insert(up, Block::custom("bamboo", tp));
                    changed.push(pos);
                    changed.push(up);
                }
            }
        }
        // Vanilla Bamboo stalk random-tick vertical growth (`stage == 0`, max height 16, light >= 9)!
        Block::Custom { ref id, ref props, .. } if id == "bamboo" => {
            let stage: u8 = props.get("stage").and_then(|s| s.parse().ok()).unwrap_or(0);
            let up = pos.offset(Dir::Up);
            if stage == 0 && get_block(blocks, up).is_air() && (rts >= 4096 || (splitmix64(rng_state) % 3) == 0) {
                let mut height = 1u8;
                let mut cur = pos.offset(Dir::Down);
                while height < 16 && matches!(get_block(blocks, cur), Block::Custom { id: ref bid, .. } if bid == "bamboo") {
                    height += 1;
                    cur = cur.offset(Dir::Down);
                }
                if height < 16 {
                    let lg = light_cache.get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
                    if lg.effective_light_at(up) >= 9 {
                        let next_age = if height >= 3 { "1" } else { "0" };
                        let next_leaves = if height >= 2 { "large" } else { "small" };
                        let next_stage = if height >= 15 { "1" } else { "0" };
                        note_dirty_opt(dirty_orig, blocks, up);
                        let mut tp = BTreeMap::new();
                        tp.insert("age".into(), next_age.into());
                        tp.insert("leaves".into(), next_leaves.into());
                        tp.insert("stage".into(), next_stage.into());
                        blocks.insert(up, Block::custom("bamboo", tp));
                        changed.push(up);
                    }
                }
            }
        }
        // Vanilla Nether Wart random-tick growth (`age 0..3`, 10% per random tick, any light level)!
        Block::Custom { ref id, ref props, .. } if id == "nether_wart" => {
            let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
            if age < 3 && (rts >= 4096 || (splitmix64(rng_state) % 10) == 0) {
                note_dirty_opt(dirty_orig, blocks, pos);
                let mut np = props.clone();
                np.insert("age".into(), (age + 1).to_string());
                blocks.insert(pos, Block::custom("nether_wart", np));
                changed.push(pos);
            }
        }
        // Wave 20 Gap #10b: Vanilla Cocoa Bean random-tick growth (`age 0..=2`, 20% per random tick on `jungle_log`)!
        Block::Custom { ref id, ref props, .. } if id == "cocoa" => {
            let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
            let facing = props.get("facing").and_then(|s| Dir::from_str(s)).unwrap_or(Dir::North);
            let attach_ok = matches!(get_block(blocks, pos.offset(facing)), Block::Custom { id: lid, .. } if lid == "jungle_log" || lid == "stripped_jungle_log");
            if attach_ok && age < 2 && (rts >= 4096 || (splitmix64(rng_state) % 5) == 0) {
                note_dirty_opt(dirty_orig, blocks, pos);
                let mut np = props.clone();
                np.insert("age".into(), (age + 1).to_string());
                blocks.insert(pos, Block::custom("cocoa", np));
                changed.push(pos);
            }
        }
        // Vanilla Cave Vines downward random-tick growth (`age 0..25`, 1/9 Glow Berries -> light 14)!
        Block::Custom { ref id, ref props, .. } if id == "cave_vines" => {
            let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
            let down = pos.offset(Dir::Down);
            if age < 25 && get_block(blocks, down).is_air() && (rts >= 4096 || (splitmix64(rng_state) % 10) == 0) {
                note_dirty_opt(dirty_orig, blocks, pos);
                let mut pp = BTreeMap::new();
                pp.insert("berries".into(), props.get("berries").cloned().unwrap_or_else(|| "false".into()));
                blocks.insert(pos, Block::custom("cave_vines_plant", pp));
                note_dirty_opt(dirty_orig, blocks, down);
                let mut np = BTreeMap::new();
                np.insert("age".into(), (age + 1).min(25).to_string());
                let has_berries = (splitmix64(rng_state) % 9) == 0;
                np.insert("berries".into(), if has_berries { "true" } else { "false" }.into());
                blocks.insert(down, Block::custom("cave_vines", np));
                changed.push(pos);
                changed.push(down);
            }
        }
        // Vanilla Twisting Vines upward random-tick growth (`age 0..25`)!
        Block::Custom { ref id, ref props, .. } if id == "twisting_vines" => {
            let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
            let up = pos.offset(Dir::Up);
            if age < 25 && get_block(blocks, up).is_air() && (rts >= 4096 || (splitmix64(rng_state) % 10) == 0) {
                note_dirty_opt(dirty_orig, blocks, pos);
                blocks.insert(pos, Block::custom("twisting_vines_plant", BTreeMap::new()));
                note_dirty_opt(dirty_orig, blocks, up);
                let mut np = BTreeMap::new();
                np.insert("age".into(), (age + 1).min(25).to_string());
                blocks.insert(up, Block::custom("twisting_vines", np));
                changed.push(pos);
                changed.push(up);
            }
        }
        // Vanilla Weeping Vines downward random-tick growth (`age 0..25`)!
        Block::Custom { ref id, ref props, .. } if id == "weeping_vines" => {
            let age: u8 = props.get("age").and_then(|s| s.parse().ok()).unwrap_or(0);
            let down = pos.offset(Dir::Down);
            if age < 25 && get_block(blocks, down).is_air() && (rts >= 4096 || (splitmix64(rng_state) % 10) == 0) {
                note_dirty_opt(dirty_orig, blocks, pos);
                blocks.insert(pos, Block::custom("weeping_vines_plant", BTreeMap::new()));
                note_dirty_opt(dirty_orig, blocks, down);
                let mut np = BTreeMap::new();
                np.insert("age".into(), (age + 1).min(25).to_string());
                blocks.insert(down, Block::custom("weeping_vines", np));
                changed.push(pos);
                changed.push(down);
            }
        }
        // Vanilla Vine downward random-tick spread (25% per random tick)!
        Block::Custom { ref id, ref props, .. } if id == "vine" => {
            let down = pos.offset(Dir::Down);
            if get_block(blocks, down).is_air() && (rts >= 4096 || (splitmix64(rng_state) % 4) == 0) {
                note_dirty_opt(dirty_orig, blocks, down);
                let mut np = props.clone();
                np.insert("up".into(), "false".into());
                blocks.insert(down, Block::custom("vine", np));
                changed.push(down);
            }
        }
        // Vanilla Sweet Berry Bush random-tick growth (`age 0..3`, 1/5 chance when light >= 9)!
        Block::Custom { ref id, ref props, .. } if id == "sweet_berry_bush" => {
            let age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
            if age < 3 && (rts >= 4096 || (splitmix64(rng_state) % 5) == 0) {
                let lg = light_cache
                    .get_or_insert_with(|| compute_light_grid_with_water_opacity(blocks, env, water_op));
                if lg.effective_light_at(pos) >= 9 {
                    note_dirty_opt(dirty_orig, blocks, pos);
                    let mut np = props.clone();
                    np.insert("age".into(), (age + 1).to_string());
                    blocks.insert(pos, Block::custom("sweet_berry_bush", np));
                    changed.push(pos);
                }
            }
        }
        _ => {}
    }
}

#[inline]
fn is_valid_tree_soil(b: &Block) -> bool {
    b.is_dirt()
        || b.is_grass_block()
        || matches!(
            b,
            Block::Custom { id, .. }
                if matches!(
                    id.as_str(),
                    "dirt" | "grass_block" | "podzol" | "coarse_dirt" | "rooted_dirt" | "moss_block" | "mud"
                )
        )
}

#[inline]
fn is_tree_replaceable(b: &Block) -> bool {
    b.is_air()
        || matches!(b, Block::Leaves { .. })
        || matches!(
            b,
            Block::Custom { id, .. }
                if id.ends_with("_leaves")
                    || id.ends_with("_sapling")
                    || matches!(
                        id.as_str(),
                        "short_grass" | "tall_grass" | "fern" | "vine" | "azalea" | "flowering_azalea"
                    )
        )
}

fn find_2x2_sapling_anchor(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    sapling_id: &str,
) -> Option<Pos> {
    for (ox, oz) in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
        let a = pos.add(ox, 0, oz);
        let all_match = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|&(dx, dz)| {
            matches!(get_block(blocks, a.add(dx, 0, dz)), Block::Custom { id, .. } if id == sapling_id)
                && is_valid_tree_soil(get_block(blocks, a.add(dx, -1, dz)))
        });
        if all_match {
            return Some(a);
        }
    }
    None
}

fn try_grow_giant_2x2_tree(
    blocks: &mut BTreeMap<Pos, Block>,
    anchor: Pos,
    sapling_id: &str,
    changed: &mut Vec<Pos>,
    rng_state: &mut u64,
    dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
) -> Option<String> {
    let (log_id, leaf_id, min_h, max_h) = match sapling_id {
        "spruce_sapling" => ("spruce_log", "spruce_leaves", 13i32, 24i32),
        "jungle_sapling" => ("jungle_log", "jungle_leaves", 10, 20),
        "dark_oak_sapling" => ("dark_oak_log", "dark_oak_leaves", 6, 9),
        _ => return None,
    };

    let mut clear_h = 1i32;
    while clear_h < max_h
        && [(0, 0), (1, 0), (0, 1), (1, 1)]
            .iter()
            .all(|&(dx, dz)| is_tree_replaceable(get_block(blocks, anchor.add(dx, clear_h, dz))))
    {
        clear_h += 1;
    }
    if clear_h < min_h {
        return None;
    }
    let span = (clear_h - min_h).max(0) as u64;
    let trunk_h = min_h + if span > 0 { (splitmix64(rng_state) % (span + 1)) as i32 } else { 0 };

    for &(dx, dz) in &[(0, 0), (1, 0), (0, 1), (1, 1)] {
        let soil_p = anchor.add(dx, -1, dz);
        if get_block(blocks, soil_p).is_grass_block() {
            note_dirty_opt(dirty_orig, blocks, soil_p);
            blocks.insert(soil_p, Block::solid_mat(Material::Dirt));
            changed.push(soil_p);
        }
    }

    for dy in 0..trunk_h {
        for &(dx, dz) in &[(0, 0), (1, 0), (0, 1), (1, 1)] {
            let lp = anchor.add(dx, dy, dz);
            note_dirty_opt(dirty_orig, blocks, lp);
            blocks.insert(lp, Block::custom(log_id, BTreeMap::new()));
            changed.push(lp);
        }
    }

    let mut leaves_placed = 0usize;
    let dist_to_trunk = |ox: i32, dy: i32, oz: i32| -> u8 {
        let dx = if ox < 0 { -ox } else if ox > 1 { ox - 1 } else { 0 };
        let dz = if oz < 0 { -oz } else if oz > 1 { oz - 1 } else { 0 };
        let dy_up = (dy - (trunk_h - 1)).max(0);
        (dx + dy_up + dz).clamp(1, 7) as u8
    };
    let leaf_kind = LeafKind::from_str(leaf_id).unwrap_or(LeafKind::Oak);
    let mut place_leaf = |ox: i32, dy: i32, oz: i32| {
        let lp = anchor.add(ox, dy, oz);
        if get_block(blocks, lp).is_air() {
            note_dirty_opt(dirty_orig, blocks, lp);
            blocks.insert(lp, Block::leaves(leaf_kind, dist_to_trunk(ox, dy, oz), false, false));
            changed.push(lp);
            leaves_placed += 1;
        }
    };

    match sapling_id {
        "dark_oak_sapling" => {
            for ox in -2..=3 {
                for oz in -2..=3 {
                    let dx = if ox < 0 { -ox } else if ox > 1 { ox - 1 } else { 0 };
                    let dz = if oz < 0 { -oz } else if oz > 1 { oz - 1 } else { 0 };
                    if !(dx == 2 && dz == 2) {
                        place_leaf(ox, trunk_h - 2, oz);
                    }
                    place_leaf(ox, trunk_h - 1, oz);
                }
            }
            for ox in -1..=2 {
                for oz in -1..=2 {
                    place_leaf(ox, trunk_h, oz);
                }
            }
        }
        "spruce_sapling" => {
            for dy in (trunk_h - 5).max(2)..=(trunk_h - 3) {
                for ox in -2..=3 {
                    for oz in -2..=3 {
                        let dx = if ox < 0 { -ox } else if ox > 1 { ox - 1 } else { 0 };
                        let dz = if oz < 0 { -oz } else if oz > 1 { oz - 1 } else { 0 };
                        if !(dx == 2 && dz == 2) {
                            place_leaf(ox, dy, oz);
                        }
                    }
                }
            }
            for dy in (trunk_h - 2)..=(trunk_h - 1) {
                for ox in -1..=2 {
                    for oz in -1..=2 {
                        place_leaf(ox, dy, oz);
                    }
                }
            }
            for ox in -1..=2 {
                for oz in -1..=2 {
                    let dx = if ox < 0 { -ox } else if ox > 1 { ox - 1 } else { 0 };
                    let dz = if oz < 0 { -oz } else if oz > 1 { oz - 1 } else { 0 };
                    if !(dx == 1 && dz == 1) {
                        place_leaf(ox, trunk_h, oz);
                    }
                }
            }
            for ox in 0..=1 {
                for oz in 0..=1 {
                    place_leaf(ox, trunk_h + 1, oz);
                }
            }
        }
        _ => {
            // Giant Jungle 2x2 canopy
            for dy in (trunk_h - 2)..=(trunk_h - 1) {
                for ox in -2..=3 {
                    for oz in -2..=3 {
                        let dx = if ox < 0 { -ox } else if ox > 1 { ox - 1 } else { 0 };
                        let dz = if oz < 0 { -oz } else if oz > 1 { oz - 1 } else { 0 };
                        if !(dx == 2 && dz == 2) {
                            place_leaf(ox, dy, oz);
                        }
                    }
                }
            }
            for ox in -1..=2 {
                for oz in -1..=2 {
                    let dx = if ox < 0 { -ox } else if ox > 1 { ox - 1 } else { 0 };
                    let dz = if oz < 0 { -oz } else if oz > 1 { oz - 1 } else { 0 };
                    if !(dx == 1 && dz == 1) {
                        place_leaf(ox, trunk_h, oz);
                    }
                }
            }
        }
    }

    Some(format!(
        "grew 2x2 giant {} tree (trunk={}x4={} logs, {} leaves)",
        sapling_id.trim_end_matches("_sapling"),
        trunk_h,
        trunk_h * 4,
        leaves_placed
    ))
}

/// Vanilla-accurate Sapling -> Tree growth (`oak_sapling`, `birch_sapling`, `spruce_sapling`,
/// `jungle_sapling`, `acacia_sapling`, `dark_oak_sapling`, `cherry_sapling`, `azalea`, `flowering_azalea`),
/// including 2x2 Giant Spruce, Giant Jungle, and Dark Oak (which strictly requires 2x2!).
pub fn try_grow_sapling(
    blocks: &mut BTreeMap<Pos, Block>,
    pos: Pos,
    sapling_id: &str,
    changed: &mut Vec<Pos>,
    rng_state: &mut u64,
) -> Option<String> {
    let mut no_dirty = None;
    try_grow_sapling_dirty(blocks, pos, sapling_id, changed, rng_state, &mut no_dirty)
}

pub fn try_grow_sapling_dirty(
    blocks: &mut BTreeMap<Pos, Block>,
    pos: Pos,
    sapling_id: &str,
    changed: &mut Vec<Pos>,
    rng_state: &mut u64,
    dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
) -> Option<String> {
    try_grow_sapling_dirty_ex(blocks, pos, sapling_id, changed, rng_state, dirty_orig, true)
}

/// Wave 20 Perf P1.3: Zero-alloc sapling growth when `record_msg == false` + single-lookup `BTreeMap::entry` leaf placement!
pub fn try_grow_sapling_dirty_ex(
    blocks: &mut BTreeMap<Pos, Block>,
    pos: Pos,
    sapling_id: &str,
    changed: &mut Vec<Pos>,
    rng_state: &mut u64,
    dirty_orig: &mut Option<&mut FastMap<Pos, Option<Block>>>,
    record_msg: bool,
) -> Option<String> {
    let below_pos = pos.offset(Dir::Down);
    let below = get_block(blocks, below_pos);
    if !is_valid_tree_soil(below) {
        return None;
    }

    let is_azalea = matches!(sapling_id, "azalea" | "flowering_azalea");
    let cur_stage = match blocks.get(&pos) {
        Some(Block::Custom { props, .. }) => props
            .get("stage")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(0),
        _ => 0,
    };
    if !is_azalea && cur_stage == 0 {
        let mut np = match blocks.get(&pos) {
            Some(Block::Custom { props, .. }) => props.clone(),
            _ => BTreeMap::new(),
        };
        np.insert("stage".into(), "1".into());
        note_dirty_opt(dirty_orig, blocks, pos);
        blocks.insert(pos, Block::custom(sapling_id, np));
        changed.push(pos);
        return Some(if record_msg { format!("{} stage 0 -> 1", sapling_id) } else { String::new() });
    }

    // Vanilla 2x2 Giant Tree check (Spruce, Jungle, Dark Oak; Dark Oak REQUIRES 2x2!)
    if matches!(sapling_id, "spruce_sapling" | "dark_oak_sapling" | "jungle_sapling") {
        if let Some(anchor) = find_2x2_sapling_anchor(blocks, pos, sapling_id) {
            return try_grow_giant_2x2_tree(blocks, anchor, sapling_id, changed, rng_state, dirty_orig);
        }
        if sapling_id == "dark_oak_sapling" {
            return None;
        }
    }

    let (log_kind, leaf_id, min_h, max_h, needs_side_clear) = match sapling_id {
        "birch_sapling" => (None, "birch_leaves", 5i32, 6i32, true),
        "spruce_sapling" => (Some("spruce_log"), "spruce_leaves", 6, 7, true),
        "jungle_sapling" => (Some("jungle_log"), "jungle_leaves", 5, 6, false),
        "acacia_sapling" => (Some("acacia_log"), "acacia_leaves", 5, 6, false),
        "dark_oak_sapling" => (Some("dark_oak_log"), "dark_oak_leaves", 5, 6, false),
        "cherry_sapling" => (Some("cherry_log"), "cherry_leaves", 5, 6, false),
        "azalea" => (Some("oak_log"), "azalea_leaves", 4, 5, false),
        "flowering_azalea" => (Some("oak_log"), "flowering_azalea_leaves", 4, 5, false),
        _ => (Some("oak_log"), "oak_leaves", 4, 6, false),
    };
    let is_birch = sapling_id == "birch_sapling";

    // Measure unobstructed vertical trunk headroom (honors Oak farm height-limiter block above sapling!)
    let mut clear_h = 1i32;
    while clear_h < max_h && is_tree_replaceable(get_block(blocks, pos.add(0, clear_h, 0))) {
        clear_h += 1;
    }
    if clear_h < min_h {
        return None;
    }
    // Birch & Spruce check side clearance at trunk levels y+2..y+clear_h-1
    if needs_side_clear {
        for dy in 2..clear_h {
            for ox in -1..=1 {
                for oz in -1..=1 {
                    if ox == 0 && oz == 0 {
                        continue;
                    }
                    if !is_tree_replaceable(get_block(blocks, pos.add(ox, dy, oz))) {
                        return None;
                    }
                }
            }
        }
    }

    let span = (clear_h - min_h).max(0) as u64;
    let trunk_h = min_h + if span > 0 { (splitmix64(rng_state) % (span + 1)) as i32 } else { 0 };

    // Convert soil under trunk (`rooted_dirt` for Azalea, `dirt` for GrassBlock!)
    if is_azalea {
        note_dirty_opt(dirty_orig, blocks, below_pos);
        blocks.insert(below_pos, Block::custom("rooted_dirt", BTreeMap::new()));
        changed.push(below_pos);
    } else if below.is_grass_block() {
        note_dirty_opt(dirty_orig, blocks, below_pos);
        blocks.insert(below_pos, Block::solid_mat(Material::Dirt));
        changed.push(below_pos);
    }

    // Place vertical log trunk (`pos.y .. pos.y + trunk_h`)
    for dy in 0..trunk_h {
        let lp = pos.add(0, dy, 0);
        let log_blk = if is_birch {
            Block::custom("birch_log", BTreeMap::new())
        } else if log_kind == Some("oak_log") {
            Block::solid_mat(Material::OakLog)
        } else {
            Block::custom(log_kind.unwrap_or("oak_log"), BTreeMap::new())
        };
        note_dirty_opt(dirty_orig, blocks, lp);
        blocks.insert(lp, log_blk);
        changed.push(lp);
    }

    // Place authentic vanilla leaf canopy ONLY into Air (single-lookup `BTreeMap::entry`!)
    let leaf_kind = LeafKind::from_str(leaf_id).unwrap_or(LeafKind::Oak);
    let mut leaves_placed = 0usize;
    let mut place_leaf = |lp: Pos, dist: u8| {
        use std::collections::btree_map::Entry;
        match blocks.entry(lp) {
            Entry::Vacant(v) => {
                if let Some(map) = dirty_orig.as_deref_mut() {
                    map.entry(lp).or_insert(None);
                }
                v.insert(Block::leaves(leaf_kind, dist.clamp(1, 7), false, false));
                changed.push(lp);
                leaves_placed += 1;
            }
            Entry::Occupied(mut o) if o.get().is_air() => {
                if let Some(map) = dirty_orig.as_deref_mut() {
                    map.entry(lp).or_insert_with(|| Some(o.get().clone()));
                }
                o.insert(Block::leaves(leaf_kind, dist.clamp(1, 7), false, false));
                changed.push(lp);
                leaves_placed += 1;
            }
            _ => {}
        }
    };

    // Classic vanilla Oak / Birch / Azalea 4-layer canopy around top of trunk
    for dy in (trunk_h - 2)..=(trunk_h - 1) {
        if dy <= 0 {
            continue;
        }
        for ox in -2i32..=2 {
            for oz in -2i32..=2 {
                if ox == 0 && oz == 0 {
                    continue;
                }
                if ox.abs() == 2 && oz.abs() == 2 && dy == trunk_h - 1 {
                    continue;
                }
                let d = (ox.abs() + oz.abs()).clamp(1, 7) as u8;
                place_leaf(pos.add(ox, dy, oz), d);
            }
        }
    }
    // Crown layer (`trunk_h`): 3x3 cross + center cap
    for ox in -1i32..=1 {
        for oz in -1i32..=1 {
            if ox.abs() == 1 && oz.abs() == 1 {
                continue;
            }
            let d = (ox.abs() + oz.abs() + 1).clamp(1, 7) as u8;
            place_leaf(pos.add(ox, trunk_h, oz), d);
        }
    }

    Some(if record_msg {
        format!(
            "grew {} tree (trunk={} logs, {} leaves)",
            sapling_id.trim_end_matches("_sapling"),
            trunk_h,
            leaves_placed
        )
    } else {
        String::new()
    })
}

/// Step immediate cactus auto-break + deterministic Minecraft random ticks (Cactus growth, Crops,
/// Farmland hydration, Sugar Cane, Grass spread, Ice melt, and Monster Spawner spawning)!
#[allow(clippy::too_many_arguments)]
pub fn tick_random_blocks(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    rng_state: &mut u64,
    env: &WorldEnvironment,
    version: MinecraftVersion,
) -> (Vec<Pos>, Vec<(Pos, u8)>) {
    let mut cacti: Vec<Pos> = blocks
        .iter()
        .filter_map(|(&p, b)| matches!(b, Block::Custom { id, .. } if id == "cactus").then_some(p))
        .collect();
    cacti.sort_by_key(|p| p.y);

    let spawners: Vec<(Pos, String)> = if gt > 0 && gt % 40 == 0 {
        blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::Custom { id, props, .. } if id == "spawner" => {
                    let mob = props.get("mob").cloned().unwrap_or_else(|| "creeper".into());
                    Some((p, mob))
                }
                _ => None,
            })
            .collect()
    } else {
        Vec::new()
    };

    let candidates: Vec<Pos> = if env.random_tick_speed > 0 {
        blocks
            .iter()
            .filter_map(|(&p, b)| {
                let is_rt = matches!(
                    b,
                    Block::Solid {
                        material: Material::Ice | Material::GrassBlock
                    } | Block::CopperBulb { .. }
                        | Block::Container {
                            kind: ContainerKind::CopperChest,
                            ..
                        }
                ) || b.is_decaying_leaf()
                    || matches!(
                        b,
                        Block::Custom { id, .. }
                            if matches!(
                                id.as_str(),
                                "cactus" | "sugar_cane" | "wheat" | "carrots" | "potatoes" | "beetroots"
                                    | "melon_stem" | "pumpkin_stem" | "snow" | "bamboo_sapling" | "bamboo"
                                    | "nether_wart" | "cocoa" | "cave_vines" | "twisting_vines" | "weeping_vines" | "vine"
                                    | "farmland" | "grass_block" | "ice" | "pointed_dripstone" | "budding_amethyst"
                                    | "nether_portal" | "azalea" | "flowering_azalea" | "chorus_flower"
                                    | "turtle_egg" | "sweet_berry_bush"
                                    | "cauldron" | "water_cauldron" | "powder_snow_cauldron"
                                    | "redstone_ore" | "deepslate_redstone_ore" | "kelp"
                                    | "lightning_rod" | "copper_chest" | "copper_golem_statue"
                            ) || id.ends_with("_sapling")
                                || (!id.starts_with("waxed_")
                                    && !id.starts_with("oxidized_")
                                    && (id.contains("copper") || id.ends_with("_lightning_rod")))
                    );
                is_rt.then_some(p)
            })
            .collect()
    } else {
        Vec::new()
    };

    tick_random_blocks_cached(
        gt,
        blocks,
        entities,
        next_entity_id,
        rng_state,
        env,
        version,
        &cacti,
        &spawners,
        &candidates,
    )
}

/// Update entity-driven sensors: PressurePlates, Tripwires, and DetectorRails (with optional vanilla 20/10-GT hold timers)!
pub fn update_entity_sensors(blocks: &mut BTreeMap<Pos, Block>, entities: &[Entity]) -> Vec<Pos> {
    let mut dummy = fast_map();
    update_entity_sensors_held(0, blocks, entities, &mut dummy, false)
}

pub fn update_entity_sensors_held(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    entities: &[Entity],
    sensor_hold_until: &mut FastMap<Pos, u64>,
    enforce_min_hold: bool,
) -> Vec<Pos> {
    let sensor_positions: Vec<Pos> = blocks
        .iter()
        .filter_map(|(&p, b)| {
            matches!(
                b,
                Block::PressurePlate { .. }
                    | Block::Tripwire { .. }
                    | Block::Rail {
                        kind: RailKind::Detector,
                        ..
                    }
            )
            .then_some(p)
        })
        .collect();
    update_entity_sensors_cached(gt, blocks, entities, sensor_hold_until, enforce_min_hold, &sensor_positions, None)
}

#[allow(clippy::too_many_arguments)]
pub fn update_entity_sensors_cached(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    entities: &[Entity],
    sensor_hold_until: &mut FastMap<Pos, u64>,
    enforce_min_hold: bool,
    sensor_positions: &[Pos],
    dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> Vec<Pos> {
    update_entity_sensors_cached_meta(
        gt,
        blocks,
        entities,
        None,
        sensor_hold_until,
        enforce_min_hold,
        sensor_positions,
        dirty_orig,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn update_entity_sensors_cached_meta(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    entities: &[Entity],
    entity_meta: Option<&FastMap<u32, EntityMeta>>,
    sensor_hold_until: &mut FastMap<Pos, u64>,
    enforce_min_hold: bool,
    sensor_positions: &[Pos],
    mut dirty_orig: Option<&mut FastMap<Pos, Option<Block>>>,
) -> Vec<Pos> {
    let mut changed = Vec::new();
    if sensor_positions.is_empty() {
        return changed;
    }

    #[inline]
    fn entity_overlaps_inset(
        e: &Entity,
        meta: Option<&EntityMeta>,
        bp: Pos,
        inset_xz: f64,
        max_h: f64,
    ) -> bool {
        // A bat ignores pressure plates and tripwire (`isIgnoringBlockTriggers`).
        let bat = matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Bat, .. });
        if bat || matches!(e.kind, EntityKind::AreaEffectCloud { .. } | EntityKind::EvokerFangs { .. }) {
            return false;
        }
        let hw = e.half_width_with_meta(meta);
        let h = e.height_with_meta(meta);
        let bx0 = bp.x as f64 + inset_xz;
        let bx1 = bp.x as f64 + 1.0 - inset_xz;
        let by0 = bp.y as f64;
        let by1 = bp.y as f64 + max_h;
        let bz0 = bp.z as f64 + inset_xz;
        let bz1 = bp.z as f64 + 1.0 - inset_xz;
        (e.pos[0] + hw) > bx0
            && (e.pos[0] - hw) < bx1
            && (e.pos[1] + h) > by0
            && e.pos[1] < by1
            && (e.pos[2] + hw) > bz0
            && (e.pos[2] - hw) < bz1
    }

    for &spos in sensor_positions {
        let kind_copy = match blocks.get(&spos) {
            Some(Block::PressurePlate { kind, power }) => Some((0u8, *kind as u8, *power, false)),
            Some(Block::Tripwire { triggered }) => Some((1u8, 0, 0, *triggered)),
            Some(Block::Rail {
                kind: RailKind::Detector,
                powered,
                ..
            }) => Some((2u8, 0, 0, *powered)),
            _ => None,
        };
        match kind_copy {
            Some((0, kcode, power, _)) => {
                let kind = match kcode {
                    0 => PlateKind::Wood,
                    1 => PlateKind::Stone,
                    2 => PlateKind::LightWeighted,
                    _ => PlateKind::HeavyWeighted,
                };
                let mut count = 0usize;
                for e in entities {
                    let em = entity_meta.and_then(|m| m.get(&e.id));
                    if !e.alive || !entity_overlaps_inset(e, em, spos, 0.125, 0.25) {
                        continue;
                    }
                    let matches_plate = match kind {
                        PlateKind::Stone => matches!(e.kind, EntityKind::Mob { .. } | EntityKind::ArmorStand),
                        _ => true,
                    };
                    if matches_plate {
                        count += 1;
                    }
                }
                let want = match kind {
                    PlateKind::Wood | PlateKind::Stone => if count > 0 { 15 } else { 0 },
                    PlateKind::LightWeighted => (count.min(15)) as u8,
                    PlateKind::HeavyWeighted => {
                        if count == 0 {
                            0
                        } else {
                            (((count + 9) / 10).min(15)) as u8
                        }
                    }
                };
                let hold_gt = match kind {
                    PlateKind::Wood | PlateKind::Stone => 20u64,
                    PlateKind::LightWeighted | PlateKind::HeavyWeighted => 10u64,
                };
                if want > 0 && enforce_min_hold {
                    sensor_hold_until.insert(spos, gt + hold_gt);
                }
                let eff_want = if want == 0 && enforce_min_hold {
                    if sensor_hold_until.get(&spos).copied().unwrap_or(0) > gt {
                        power
                    } else {
                        sensor_hold_until.remove(&spos);
                        0
                    }
                } else {
                    want
                };
                if eff_want != power {
                    note_dirty_opt(&mut dirty_orig, blocks, spos);
                    if let Some(Block::PressurePlate { power: p, .. }) = blocks.get_mut(&spos) {
                        *p = eff_want;
                    }
                    changed.push(spos);
                }
            }
            Some((1, _, _, triggered)) => {
                let hit = entities.iter().any(|e| {
                    let em = entity_meta.and_then(|m| m.get(&e.id));
                    e.alive && entity_overlaps_inset(e, em, spos, 0.0, 0.5)
                });
                if hit != triggered {
                    note_dirty_opt(&mut dirty_orig, blocks, spos);
                    if let Some(Block::Tripwire { triggered: t }) = blocks.get_mut(&spos) {
                        *t = hit;
                    }
                    changed.push(spos);
                }
            }
            Some((2, _, _, powered)) => {
                let hit = entities
                    .iter()
                    .any(|e| {
                        let em = entity_meta.and_then(|m| m.get(&e.id));
                        e.alive && matches!(e.kind, EntityKind::Minecart { .. }) && entity_overlaps_inset(e, em, spos, 0.2, 0.5)
                    });
                if hit && enforce_min_hold {
                    sensor_hold_until.insert(spos, gt + 20);
                }
                let eff_hit = if !hit && enforce_min_hold {
                    if sensor_hold_until.get(&spos).copied().unwrap_or(0) > gt {
                        true
                    } else {
                        sensor_hold_until.remove(&spos);
                        false
                    }
                } else {
                    hit
                };
                if eff_hit != powered {
                    note_dirty_opt(&mut dirty_orig, blocks, spos);
                    if let Some(Block::Rail { powered: p, .. }) = blocks.get_mut(&spos) {
                        *p = eff_hit;
                    }
                    changed.push(spos);
                }
            }
        _ => {}
        }
    }
    changed
}

#[cfg(test)]
mod mace_tests {
    use super::*;
    use crate::json::Json;
    use crate::rpc::RpcState;
    use crate::sim::Simulator;

    #[test]
    fn test_mace_wiki_reference_points_and_density_beats_breach() {
        // Full Protection IV Netherite target: 20 HP, 20 armor, 12 toughness, 16 protection points (64% DR)
        let rep = optimize_mace_loadout(20.0, 20.0, 12.0, 16, 64, true);

        let get_l = |name: &str| {
            rep.loadouts
                .iter()
                .find(|l| l.name == name)
                .unwrap_or_else(|| panic!("missing loadout {}", name))
        };
        let plain = get_l("none");
        let breach4 = get_l("breach_4");
        let density5 = get_l("density_5");

        eprintln!(
            "[mace Prot IV Netherite] plain: H={:?} (fd={:?}), breach_4: H={:?} (fd={:?}), density_5: H={:?} (fd={:?}), best={}",
            plain.min_one_shot_height,
            plain.min_one_shot_fall_distance,
            breach4.min_one_shot_height,
            breach4.min_one_shot_fall_distance,
            density5.min_one_shot_height,
            density5.min_one_shot_fall_distance,
            rep.best_choice
        );

        let h_plain = plain.min_one_shot_height.unwrap();
        let h_breach4 = breach4.min_one_shot_height.unwrap();
        let h_density5 = density5.min_one_shot_height.unwrap();

        // Wiki reference points: ~30 plain, ~19 Breach IV, ~10 Density V (within 1 block, zero fudge factor!)
        assert!(
            (h_plain as i32 - 30).abs() <= 1,
            "plain expected within 1 block of 30, got {}",
            h_plain
        );
        assert!(
            (h_breach4 as i32 - 19).abs() <= 1,
            "breach_4 expected within 1 block of 19, got {}",
            h_breach4
        );
        assert!(
            (h_density5 as i32 - 10).abs() <= 1,
            "density_5 expected within 1 block of 10, got {}",
            h_density5
        );

        // Density V MUST beat Breach IV against Protection IV Netherite!
        assert_eq!(rep.best_choice, "density_5");
        assert!(h_density5 < h_breach4 && h_breach4 < h_plain);

        // Protection cap at 80% (20 EPF)
        assert!((damage_after_protection(100.0, 16) - 36.0).abs() < 1e-9);
        assert!((damage_after_protection(100.0, 20) - 20.0).abs() < 1e-9);
        assert!((damage_after_protection(100.0, 25) - 20.0).abs() < 1e-9);

        // Damage curve consistency check: recompute from scratch and verify exact match
        assert_eq!(rep.damage_curve.len(), 65); // 0..=64
        for pt in &rep.damage_curve {
            let fd = max_airborne_fall_distance(pt.height as f64);
            assert!((pt.airborne_fall_distance - fd).abs() < 1e-12);
            assert!((pt.none - mace_full_damage(fd, 0, 0, true, 20.0, 12.0, 16)).abs() < 1e-12);
            assert!((pt.breach_4 - mace_full_damage(fd, 0, 4, true, 20.0, 12.0, 16)).abs() < 1e-12);
            assert!((pt.density_5 - mace_full_damage(fd, 5, 0, true, 20.0, 12.0, 16)).abs() < 1e-12);
        }

        // Verify Simulator::mace_smash_attack applies both 1.5x crit and Protection IV correctly!
        let mut c = Circuit::new("mace_prot_sim");
        for x in 0..=4 {
            for z in 0..=4 {
                c.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        let mut atk = Entity::new_mob(1, [2.5, 10.0, 2.5], [0.0, -0.8, 0.0], MobKind::Villager);
        if let EntityKind::Mob { fall_distance, .. } = &mut atk.kind {
            *fall_distance = 10.0;
        }
        c.entities.push(atk);
        c.entities.push(Entity::new_mob(2, [2.5, 1.0, 2.5], [0.0, 0.0, 0.0], MobKind::Villager));

        // Compare Density V vs Breach IV in live Simulator against Prot IV Netherite target
        let mut sim_den = Simulator::from_circuit(&c);
        {
            let m = sim_den.entity_meta.entry(2).or_default();
            m.armor = 20.0;
            m.armor_toughness = 12.0;
            m.protection_points = 16;
        }
        let dmg_den = sim_den.mace_smash_attack(1, 2, 5, 0, 0).unwrap();

        let mut sim_br = Simulator::from_circuit(&c);
        {
            let m = sim_br.entity_meta.entry(2).or_default();
            m.armor = 20.0;
            m.armor_toughness = 12.0;
            m.protection_points = 16;
        }
        let dmg_br = sim_br.mace_smash_attack(1, 2, 0, 4, 0).unwrap();

        assert!((dmg_den - mace_full_damage(10.0, 5, 0, true, 20.0, 12.0, 16)).abs() < 1e-9);
        assert!((dmg_br - mace_full_damage(10.0, 0, 4, true, 20.0, 12.0, 16)).abs() < 1e-9);
        assert!(
            dmg_den > dmg_br && dmg_den >= 20.0 && dmg_br < 20.0,
            "At 10-block fall vs Prot IV Netherite, Density V ({:.2}) must one-shot and beat Breach IV ({:.2})",
            dmg_den,
            dmg_br
        );

        // Verify RPC optimize_mace_loadout with defaults
        let mut rpc = RpcState::new();
        let mut req = Json::obj();
        req.insert("id", Json::Num(1.0));
        req.insert("method", Json::Str("optimize_mace_loadout".into()));
        req.insert("params", Json::obj());
        let resp = rpc.handle_line(&req.to_json_string());
        let res = resp.get("result").expect("RPC result");
        assert_eq!(res.get("best_choice").and_then(Json::as_str), Some("density_5"));
        assert_eq!(res.get("loadouts").and_then(Json::as_arr).map(|a| a.len()), Some(10));
        assert_eq!(res.get("damage_curve").and_then(Json::as_arr).map(|a| a.len()), Some(65));
    }
}
