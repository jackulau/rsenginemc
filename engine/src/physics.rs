use std::collections::{BTreeMap, HashSet};

use crate::mechanics::get_block;
use crate::storage::{default_max_stack, sync_block_from_inventory, Inventory};
use crate::types::*;
use crate::versions::VersionRules;

/// Vibration frequencies matching vanilla Minecraft 1.20/1.21 Sculk Sensor table.
pub const VIB_STEP: u8 = 1;
pub const VIB_PROJECTILE_LAND: u8 = 2;
pub const VIB_NOTE_BLOCK: u8 = 6;
pub const VIB_ACTIVATE: u8 = 10; // lever, button, door, trapdoor, fence gate
pub const VIB_PISTON: u8 = 11;
pub const VIB_BLOCK_PLACE: u8 = 12;
pub const VIB_BLOCK_DESTROY: u8 = 13;
pub const VIB_EXPLOSION: u8 = 15;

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

/// Compute vanilla Daylight Detector output (0..15) from Minecraft `world_time` (0..24000).
pub fn daylight_signal(world_time: u64, inverted: bool) -> u8 {
    let t = (world_time % 24000) as f64;
    // Day runs ~0..12000 (peak at 6000 = noon), night ~12000..24000 (minimum at 18000 = midnight)
    let angle = (t / 24000.0) * std::f64::consts::TAU;
    let sun = angle.sin(); // 0 at 0, +1 at 6000, 0 at 12000, -1 at 18000
    let normal = if sun <= 0.0 {
        0u8
    } else {
        (sun * 15.0).round().clamp(0.0, 15.0) as u8
    };
    if inverted {
        15u8.saturating_sub(normal)
    } else {
        normal
    }
}

/// 3D raycast check: returns true if ANY Wool block lies strictly between `a` and `b`!
pub fn is_wool_occluded(blocks: &BTreeMap<Pos, Block>, a: [f64; 3], b: [f64; 3]) -> bool {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist < 0.25 {
        return false;
    }
    let steps = (dist / 0.2).ceil() as usize;
    let start_pos = Pos::new(a[0].floor() as i32, a[1].floor() as i32, a[2].floor() as i32);
    let end_pos = Pos::new(b[0].floor() as i32, b[1].floor() as i32, b[2].floor() as i32);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let p = Pos::new(
            (a[0] + dx * t).floor() as i32,
            (a[1] + dy * t).floor() as i32,
            (a[2] + dz * t).floor() as i32,
        );
        if p == start_pos || p == end_pos {
            continue;
        }
        if get_block(blocks, p).is_wool() {
            return true;
        }
    }
    false
}

/// Check if line of sight between `a` and `b` is unobstructed by solid collidable blocks (Water does NOT block entity explosion impulse!).
pub fn has_blast_los(blocks: &BTreeMap<Pos, Block>, a: [f64; 3], b: [f64; 3]) -> bool {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist < 0.2 {
        return true;
    }
    let steps = (dist / 0.25).ceil() as usize;
    let end_p = Pos::new(b[0].floor() as i32, b[1].floor() as i32, b[2].floor() as i32);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let p = Pos::new(
            (a[0] + dx * t).floor() as i32,
            (a[1] + dy * t).floor() as i32,
            (a[2] + dz * t).floor() as i32,
        );
        if p == end_p {
            continue;
        }
        let blk = get_block(blocks, p);
        // Slabs (half-height blocks) and open blocks do not occlude blast exposure in vanilla TNT cannons!
        if blk.is_collidable() && !matches!(blk, Block::TopSlab) {
            return false;
        }
    }
    true
}

/// Convert unsupported `Block::Falling` blocks into `FallingBlock` entities, and harden `ConcretePowder` touching Water!
/// Returns positions that changed + spawned entities.
pub fn scan_gravity_and_concrete(
    blocks: &mut BTreeMap<Pos, Block>,
    next_entity_id: &mut u32,
) -> (Vec<Pos>, Vec<Entity>) {
    let falling_positions: Vec<(Pos, GravityKind)> = blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Falling { kind } => Some((p, *kind)),
            _ => None,
        })
        .collect();

    let mut changed = Vec::new();
    let mut spawned = Vec::new();

    for (pos, kind) in falling_positions {
        // 1. Concrete powder touching adjacent water hardens immediately into Concrete!
        if let GravityKind::ConcretePowder(col) = kind {
            let touches_water = Dir::ALL
                .iter()
                .any(|&d| get_block(blocks, pos.offset(d)).is_water());
            if touches_water {
                blocks.insert(
                    pos,
                    Block::Solid {
                        material: Material::Concrete(col),
                    },
                );
                changed.push(pos);
                continue;
            }
        }

        // 2. If block directly underneath is not collidable, spawn FallingBlock entity!
        let below = get_block(blocks, pos.offset(Dir::Down));
        if !below.is_collidable() {
            blocks.remove(&pos);
            let id = *next_entity_id;
            *next_entity_id += 1;
            spawned.push(Entity {
                id,
                pos: [pos.x as f64 + 0.5, pos.y as f64 + 0.01, pos.z as f64 + 0.5],
                vel: [0.0, 0.0, 0.0],
                kind: EntityKind::FallingBlock { kind },
                age: 0,
                on_ground: false,
                alive: true,
            });
            changed.push(pos);
        }
    }

    (changed, spawned)
}

/// Update Bubble Columns above SoulSand / MagmaBlock inside water stacks (1.13+).
pub fn update_bubble_columns(blocks: &mut BTreeMap<Pos, Block>, rules: VersionRules) -> Vec<Pos> {
    if !rules.has_bubble_columns {
        return Vec::new();
    }
    let mut changed = Vec::new();
    let mut active_bubble_cols: HashSet<Pos> = HashSet::new();

    // Find all SoulSand / MagmaBlock bases
    let bases: Vec<(Pos, bool)> = blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Solid {
                material: Material::SoulSand,
            } => Some((p, true)),
            Block::Solid {
                material: Material::MagmaBlock,
            } => Some((p, false)),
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
                    blocks.insert(cur, Block::BubbleColumn { upward });
                    active_bubble_cols.insert(cur);
                    changed.push(cur);
                    cur = cur.offset(Dir::Up);
                }
                Block::BubbleColumn { upward: u2 } => {
                    active_bubble_cols.insert(cur);
                    if *u2 != upward {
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

/// Step Water (every 5 GT) and Lava (every 30 GT) flow, cobblestone/stone/obsidian generation,
/// and redstone wash-away!
pub fn tick_fluids(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    bounds_limit: Bounds,
) -> (Vec<Pos>, Vec<WaterFloodRecord>) {
    let mut changed = Vec::new();
    let mut floods = Vec::new();

    // Always resolve Water + Lava interactions immediately!
    let lava_positions: Vec<(Pos, u8)> = blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Fluid {
                kind: FluidKind::Lava,
                level,
            } => Some((p, *level)),
            _ => None,
        })
        .collect();

    for (lpos, llevel) in lava_positions {
        let water_above = get_block(blocks, lpos.offset(Dir::Up)).is_water();
        let water_side = Dir::HORIZONTAL
            .iter()
            .any(|&d| get_block(blocks, lpos.offset(d)).is_water());
        if water_above && llevel > 0 {
            blocks.insert(
                lpos,
                Block::Solid {
                    material: Material::Stone,
                },
            );
            changed.push(lpos);
        } else if water_above || water_side {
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
        }
    }

    // Spread Water every 5 GT, Lava every 30 GT
    for (fkind, interval, max_lvl) in [
        (FluidKind::Water, 5u64, 7u8),
        (FluidKind::Lava, 30u64, 3u8),
    ] {
        if gt % interval != 0 {
            continue;
        }
        let sources: Vec<(Pos, u8)> = blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::Fluid { kind, level } if *kind == fkind => Some((p, *level)),
                Block::BubbleColumn { .. } if fkind == FluidKind::Water => Some((p, 0)),
                _ => None,
            })
            .collect();

        let mut placements: Vec<(Pos, u8)> = Vec::new();

        for (pos, lvl) in sources {
            // Check downward flow first
            let below_pos = pos.offset(Dir::Down);
            if bounds_limit.contains(below_pos) {
                let below = get_block(blocks, below_pos);
                if below.is_air() || below.is_water_breakable() {
                    placements.push((below_pos, 8));
                    continue; // vanilla: falling water primarily pours down unless already supported
                }
            }
            // Horizontal flow
            let next_lvl = if lvl == 8 { 1 } else { lvl + 1 };
            if next_lvl <= max_lvl {
                for d in Dir::HORIZONTAL {
                    let npos = pos.offset(d);
                    if !bounds_limit.contains(npos) {
                        continue;
                    }
                    let nblk = get_block(blocks, npos);
                    if nblk.is_air() || nblk.is_water_breakable() {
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

        // Apply best (lowest) fluid level at each target pos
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
            if old.is_water_breakable() {
                floods.push(WaterFloodRecord {
                    gt,
                    pos: p,
                    destroyed_kind: old.kind_name(),
                });
            }
            blocks.insert(
                p,
                Block::Fluid {
                    kind: fkind,
                    level: l,
                },
            );
            changed.push(p);
        }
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
        let nh = match get_block(blocks, npos) {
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
    let mut to_destroy: HashSet<Pos> = HashSet::new();
    let mut chain_tnt: HashSet<Pos> = HashSet::new();

    // Deterministic spherical shell rays (9x9x9 surface grid = 386 rays — fast & symmetric!)
    let n = 8i32;
    for ix in 0..=n {
        for iy in 0..=n {
            for iz in 0..=n {
                if ix != 0 && ix != n && iy != 0 && iy != n && iz != 0 && iz != n {
                    continue;
                }
                let mut dx = (ix as f64 / n as f64) * 2.0 - 1.0;
                let mut dy = (iy as f64 / n as f64) * 2.0 - 1.0;
                let mut dz = (iz as f64 / n as f64) * 2.0 - 1.0;
                let len = (dx * dx + dy * dy + dz * dz).sqrt();
                if len < 1e-6 {
                    continue;
                }
                dx /= len;
                dy /= len;
                dz /= len;

                let mut ray_power = power * 1.0; // deterministic vanilla mean (0.7..1.3 -> 1.0)
                let mut rx = center[0];
                let mut ry = center[1];
                let mut rz = center[2];

                while ray_power > 0.0 {
                    let bpos = Pos::new(rx.floor() as i32, ry.floor() as i32, rz.floor() as i32);
                    let blk = get_block(blocks, bpos);
                    if !blk.is_air() {
                        if blk.is_water() || matches!(blk, Block::Fluid { .. }) {
                            // Vanilla Java fluid blast absorption: instantly stops block destruction!
                            ray_power -= 30.0;
                        } else {
                            let res = blk.blast_resistance();
                            ray_power -= (res + 0.3) * 0.3;
                            if ray_power > 0.0 {
                                if matches!(blk, Block::Tnt) {
                                    chain_tnt.insert(bpos);
                                } else {
                                    to_destroy.insert(bpos);
                                }
                            }
                        }
                    }
                    rx += dx * 0.3;
                    ry += dy * 0.3;
                    rz += dz * 0.3;
                    ray_power -= 0.225;
                }
            }
        }
    }

    let mut changed = Vec::new();
    let mut destroyed_positions = Vec::new();
    for p in to_destroy {
        blocks.remove(&p);
        destroyed_positions.push(p);
        changed.push(p);
    }
    for p in chain_tnt {
        blocks.remove(&p);
        let id = *next_entity_id;
        *next_entity_id += 1;
        entities.push(Entity {
            id,
            pos: [p.x as f64 + 0.5, p.y as f64 + 0.05, p.z as f64 + 0.5],
            vel: [0.0, 0.2, 0.0],
            kind: EntityKind::PrimedTnt { fuse: 15 },
            age: 0,
            on_ground: false,
            alive: true,
        });
        changed.push(p);
    }

    // Apply impulse knockback to all alive entities within 2 * power radius!
    let radius = (power as f64) * 2.0;
    let mut entities_pushed = 0usize;
    for ent in entities.iter_mut() {
        if !ent.alive {
            continue;
        }
        let ex = ent.pos[0] - center[0];
        let ey = (ent.pos[1] + 0.49) - center[1];
        let ez = ent.pos[2] - center[2];
        let dist = (ex * ex + ey * ey + ez * ez).sqrt();
        if dist >= radius || dist < 1e-6 {
            continue;
        }
        let exposure = if has_blast_los(blocks, center, [ent.pos[0], ent.pos[1] + 0.49, ent.pos[2]]) {
            1.0
        } else {
            0.0
        };
        if exposure <= 0.0 {
            continue;
        }
        let impact = (1.0 - dist / radius) * exposure;
        ent.vel[0] += (ex / dist) * impact;
        ent.vel[1] += (ey / dist) * impact;
        ent.vel[2] += (ez / dist) * impact;
        ent.on_ground = false;
        entities_pushed += 1;
    }

    let rec = ExplosionRecord {
        gt,
        pos: center,
        blocks_destroyed: destroyed_positions.len(),
        destroyed_positions,
        entities_pushed,
    };
    (rec, changed)
}

/// Step all 3D entities for 1 game tick (FallingBlock, PrimedTnt, Item, Arrow, Projectiles, Minecarts, Mobs, Boats, ArmorStands, XP Orbs).
/// Also runs deterministic grass-block regrowth for wool farms.
/// Returns `(changed_blocks, explosions, vibrations)`.
pub fn tick_entities(
    gt: u64,
    blocks: &mut BTreeMap<Pos, Block>,
    inventories: &mut BTreeMap<Pos, Inventory>,
    entities: &mut Vec<Entity>,
    next_entity_id: &mut u32,
    items_lost: &mut u32,
) -> (Vec<Pos>, Vec<ExplosionRecord>, Vec<(Pos, u8)>) {
    let mut changed = Vec::new();
    let mut explosions = Vec::new();
    let mut vibrations = Vec::new();
    let mut explode_centers: Vec<[f64; 3]> = Vec::new();
    let mut newly_spawned: Vec<Entity> = Vec::new();

    // Deterministic grass regrowth on dirt adjacent to grass_block (every 25 GT, authentic auto wool farm cycle!)
    if gt > 0 && gt % 25 == 0 {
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
            blocks.insert(gp, Block::solid_mat(Material::GrassBlock));
            changed.push(gp);
        }
    }

    // Precompute mob occupancy counts per block for vanilla entity cramming (>= 24 mobs in same block)
    let mut mob_cell_counts: BTreeMap<Pos, usize> = BTreeMap::new();
    for e in entities.iter() {
        if e.alive && matches!(e.kind, EntityKind::Mob { .. }) {
            *mob_cell_counts.entry(e.block_pos()).or_insert(0) += 1;
        }
    }

    let orig_len = entities.len();
    for i in 0..orig_len {
        if !entities[i].alive {
            continue;
        }
        entities[i].age += 1;

        match entities[i].kind.clone() {
            EntityKind::FallingBlock { kind } => {
                let cur_bp = entities[i].block_pos();
                if let GravityKind::ConcretePowder(col) = kind {
                    if get_block(blocks, cur_bp).is_water() {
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
                let flow = fluid_flow_vector(blocks, cur_bp);
                entities[i].vel[0] += flow[0];
                entities[i].vel[1] += flow[1];
                entities[i].vel[2] += flow[2];

                move_entity_with_collisions(&mut entities[i], blocks);

                entities[i].vel[0] *= 0.98;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= 0.98;

                if entities[i].on_ground || entities[i].pos[1] < -64.0 {
                    let land_pos = Pos::new(
                        entities[i].pos[0].floor() as i32,
                        entities[i].pos[1].floor() as i32,
                        entities[i].pos[2].floor() as i32,
                    );
                    entities[i].alive = false;
                    if entities[i].pos[1] >= -64.0 {
                        let existing = get_block(blocks, land_pos).clone();
                        if matches!(existing, Block::Torch { .. } | Block::Rail { .. } | Block::PressurePlate { .. }) {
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
                        } else {
                            let placed = if let GravityKind::ConcretePowder(col) = kind {
                                if Dir::ALL.iter().any(|&d| get_block(blocks, land_pos.offset(d)).is_water()) {
                                    Block::Solid { material: Material::Concrete(col) }
                                } else {
                                    Block::Falling { kind }
                                }
                            } else {
                                Block::Falling { kind }
                            };
                            blocks.insert(land_pos, placed);
                            changed.push(land_pos);
                            vibrations.push((land_pos, VIB_BLOCK_PLACE));
                        }
                    }
                }
            }
            EntityKind::PrimedTnt { fuse } => {
                let cur_bp = entities[i].block_pos();
                entities[i].vel[1] -= 0.04;
                let flow = fluid_flow_vector(blocks, cur_bp);
                entities[i].vel[0] += flow[0];
                entities[i].vel[1] += flow[1];
                entities[i].vel[2] += flow[2];

                move_entity_with_collisions(&mut entities[i], blocks);

                entities[i].vel[0] *= 0.98;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= 0.98;
                if entities[i].on_ground {
                    entities[i].vel[0] *= 0.7;
                    entities[i].vel[2] *= 0.7;
                }

                let next_fuse = fuse.saturating_sub(1);
                if next_fuse == 0 {
                    entities[i].alive = false;
                    let c = [entities[i].pos[0], entities[i].pos[1] + 0.0625, entities[i].pos[2]];
                    explode_centers.push(c);
                } else {
                    entities[i].kind = EntityKind::PrimedTnt { fuse: next_fuse };
                }
            }
            EntityKind::Item { name, mut count } => {
                // 5-minute (6000 GT) vanilla item despawn
                if entities[i].age >= 6000 {
                    *items_lost = items_lost.saturating_add(count as u32);
                    entities[i].alive = false;
                    continue;
                }
                let cur_bp = entities[i].block_pos();
                // Lava or Cactus destroys items!
                let in_lava = matches!(get_block(blocks, cur_bp), Block::Fluid { kind: FluidKind::Lava, .. });
                let hit_cactus = matches!(get_block(blocks, cur_bp), Block::Custom { id, .. } if id == "cactus")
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
                    });
                if in_lava || hit_cactus {
                    *items_lost = items_lost.saturating_add(count as u32);
                    entities[i].alive = false;
                    continue;
                }

                // Vanilla Item Stack Merging (merge into nearby same-item stack within 0.75 blocks!)
                let max_s = default_max_stack(&name) as u16;
                if count < max_s {
                    for j in (i + 1)..orig_len {
                        if !entities[j].alive {
                            continue;
                        }
                        if let EntityKind::Item { name: ref n2, count: c2 } = entities[j].kind {
                            if *n2 == name && c2 < max_s {
                                let dx = entities[i].pos[0] - entities[j].pos[0];
                                let dy = entities[i].pos[1] - entities[j].pos[1];
                                let dz = entities[i].pos[2] - entities[j].pos[2];
                                if dx * dx + dy * dy + dz * dz <= 0.5625 {
                                    let room = max_s.saturating_sub(count);
                                    let take = room.min(c2);
                                    if take > 0 {
                                        count += take;
                                        if take >= c2 {
                                            entities[j].alive = false;
                                        } else {
                                            entities[j].kind = EntityKind::Item {
                                                name: n2.clone(),
                                                count: c2 - take,
                                            };
                                        }
                                        entities[i].kind = EntityKind::Item {
                                            name: name.clone(),
                                            count,
                                        };
                                        if count >= max_s {
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // Unlocked Hopper directly underneath (OR underneath a low/non-full block like SoulSand/Honey/Farmland/Mud/Slab!) sucks up items!
                let below_bp = cur_bp.offset(Dir::Down);
                let below2_bp = below_bp.offset(Dir::Down);
                let hopper_target = if matches!(blocks.get(&below_bp), Some(Block::Hopper { locked: false, .. })) {
                    Some(below_bp)
                } else if get_block(blocks, below_bp).hopper_can_pull_through()
                    && matches!(blocks.get(&below2_bp), Some(Block::Hopper { locked: false, .. }))
                {
                    Some(below2_bp)
                } else {
                    None
                };

                if let Some(hbp) = hopper_target {
                    if let Some(inv) = inventories.get_mut(&hbp) {
                        let ms = default_max_stack(&name);
                        let inserted = inv.insert_many(&name, count, ms);
                        if inserted > 0 {
                            if let Some(blk) = blocks.get_mut(&hbp) {
                                sync_block_from_inventory(blk, inv);
                            }
                            if inserted >= count {
                                entities[i].alive = false;
                            } else {
                                count -= inserted;
                                entities[i].kind = EntityKind::Item {
                                    name: name.clone(),
                                    count,
                                };
                            }
                            changed.push(hbp);
                            if !entities[i].alive {
                                continue;
                            }
                        }
                    } else {
                        // Create a typed inventory lazily if the hopper starts empty and receives a named farm item,
                        // OR keep untyped count if the circuit uses untyped hoppers.
                        let any_typed = !inventories.is_empty();
                        if any_typed {
                            let mut inv = Inventory::new(5);
                            let ms = default_max_stack(&name);
                            let inserted = inv.insert_many(&name, count, ms);
                            if inserted > 0 {
                                if let Some(blk) = blocks.get_mut(&hbp) {
                                    sync_block_from_inventory(blk, &inv);
                                }
                                inventories.insert(hbp, inv);
                                if inserted >= count {
                                    entities[i].alive = false;
                                } else {
                                    count -= inserted;
                                    entities[i].kind = EntityKind::Item {
                                        name: name.clone(),
                                        count,
                                    };
                                }
                                changed.push(hbp);
                                if !entities[i].alive {
                                    continue;
                                }
                            }
                        } else if let Some(Block::Hopper { items, locked: false, .. }) = blocks.get_mut(&hbp) {
                            if *items < 320 {
                                *items = items.saturating_add(count);
                                entities[i].alive = false;
                                changed.push(hbp);
                                continue;
                            }
                        }
                    }
                }

                entities[i].vel[1] -= 0.04;
                let flow = fluid_flow_vector(blocks, cur_bp);
                entities[i].vel[0] += flow[0] * 1.4;
                entities[i].vel[1] = (entities[i].vel[1] + flow[1]).clamp(-0.6, 0.45);
                entities[i].vel[2] += flow[2] * 1.4;

                move_entity_with_collisions(&mut entities[i], blocks);

                let slip = if entities[i].on_ground {
                    get_block(blocks, cur_bp.offset(Dir::Down)).slipperiness() as f64 * 0.91
                } else {
                    0.98
                };
                entities[i].vel[0] *= slip;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= slip;
            }
            EntityKind::Arrow { stuck } => {
                if stuck {
                    continue;
                }
                entities[i].vel[1] -= 0.05;
                let nx = entities[i].pos[0] + entities[i].vel[0];
                let ny = entities[i].pos[1] + entities[i].vel[1];
                let nz = entities[i].pos[2] + entities[i].vel[2];
                // Hit check against alive Mobs
                let mut hit_mob = false;
                for j in 0..orig_len {
                    if j == i || !entities[j].alive {
                        continue;
                    }
                    let epos = entities[j].pos;
                    let hw = entities[j].half_width() + 0.15;
                    let h = entities[j].height();
                    if (nx - epos[0]).abs() <= hw
                        && (nz - epos[2]).abs() <= hw
                        && ny >= epos[1]
                        && ny <= epos[1] + h
                    {
                        if let EntityKind::Mob { health, hurt_cooldown, .. } = &mut entities[j].kind {
                            if *hurt_cooldown == 0 {
                                *health -= 4.0;
                                *hurt_cooldown = 10;
                            }
                            entities[i].alive = false;
                            hit_mob = true;
                            break;
                        }
                    }
                }
                if hit_mob {
                    continue;
                }
                let target_bp = Pos::new(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
                if get_block(blocks, target_bp).is_collidable() {
                    entities[i].vel = [0.0, 0.0, 0.0];
                    entities[i].kind = EntityKind::Arrow { stuck: true };
                    if let Some(Block::Target { power }) = blocks.get_mut(&target_bp) {
                        *power = 15;
                        changed.push(target_bp);
                    }
                    vibrations.push((target_bp, VIB_PROJECTILE_LAND));
                } else {
                    entities[i].pos = [nx, ny, nz];
                    entities[i].vel[0] *= 0.99;
                    entities[i].vel[1] *= 0.99;
                    entities[i].vel[2] *= 0.99;
                }
            }
            EntityKind::Projectile { kind: pkind, stuck } => {
                if stuck {
                    continue;
                }
                let cur_bp = entities[i].block_pos();
                // Ender Pearl floats inside upward Bubble Column (Ender Pearl Stasis Chamber!)
                if pkind == ProjectileKind::EnderPearl {
                    if matches!(get_block(blocks, cur_bp), Block::BubbleColumn { upward: true }) {
                        entities[i].vel[1] = (entities[i].vel[1] + 0.055).clamp(-0.08, 0.14);
                    } else {
                        entities[i].vel[1] -= 0.03;
                    }
                } else if pkind == ProjectileKind::Trident {
                    entities[i].vel[1] -= 0.05;
                } else {
                    entities[i].vel[1] -= 0.03;
                }

                let nx = entities[i].pos[0] + entities[i].vel[0];
                let ny = entities[i].pos[1] + entities[i].vel[1];
                let nz = entities[i].pos[2] + entities[i].vel[2];

                // Hit check against alive Mobs
                let mut hit_mob = false;
                let ivx = entities[i].vel[0];
                let ivz = entities[i].vel[2];
                for j in 0..orig_len {
                    if j == i || !entities[j].alive {
                        continue;
                    }
                    let epos = entities[j].pos;
                    let hw = entities[j].half_width() + 0.2;
                    let h = entities[j].height();
                    if (nx - epos[0]).abs() <= hw
                        && (nz - epos[2]).abs() <= hw
                        && ny >= epos[1]
                        && ny <= epos[1] + h
                    {
                        let is_mob = matches!(entities[j].kind, EntityKind::Mob { .. });
                        if !is_mob {
                            continue;
                        }
                        if pkind == ProjectileKind::Trident {
                            if let EntityKind::Mob { health, hurt_cooldown, .. } = &mut entities[j].kind {
                                if *hurt_cooldown == 0 {
                                    *health -= 8.0;
                                    *hurt_cooldown = 10;
                                }
                            }
                            entities[i].vel = [0.0, -0.05, 0.0];
                        } else {
                            let m = (ivx * ivx + ivz * ivz).sqrt().max(0.1);
                            entities[j].vel[0] += (ivx / m) * 0.25;
                            entities[j].vel[2] += (ivz / m) * 0.25;
                            entities[i].alive = false;
                        }
                        hit_mob = true;
                        break;
                    }
                }
                if hit_mob && !entities[i].alive {
                    continue;
                }

                let target_bp = Pos::new(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
                if get_block(blocks, target_bp).is_collidable() {
                    if let Some(Block::Target { power }) = blocks.get_mut(&target_bp) {
                        *power = 15;
                        changed.push(target_bp);
                    }
                    vibrations.push((target_bp, VIB_PROJECTILE_LAND));
                    match pkind {
                        ProjectileKind::Trident => {
                            entities[i].vel = [0.0, 0.0, 0.0];
                            entities[i].kind = EntityKind::Projectile { kind: pkind, stuck: true };
                        }
                        ProjectileKind::Egg => {
                            entities[i].alive = false;
                            // Deterministic chicken hatching for automated egg farms!
                            if entities[i].id % 2 == 1 {
                                let cid = *next_entity_id;
                                *next_entity_id += 1;
                                let mut chick = Entity::new_mob(
                                    cid,
                                    [entities[i].pos[0], entities[i].pos[1].max(target_bp.y as f64 + 0.05), entities[i].pos[2]],
                                    [0.0, 0.05, 0.0],
                                    MobKind::Chicken,
                                );
                                if let EntityKind::Mob { baby, .. } = &mut chick.kind {
                                    *baby = true;
                                }
                                newly_spawned.push(chick);
                            }
                        }
                        ProjectileKind::Snowball | ProjectileKind::EnderPearl => {
                            entities[i].alive = false;
                        }
                    }
                } else {
                    entities[i].pos = [nx, ny, nz];
                    entities[i].vel[0] *= 0.99;
                    entities[i].vel[1] *= 0.99;
                    entities[i].vel[2] *= 0.99;
                }
            }
            EntityKind::Minecart {
                axis,
                variant,
                mut inventory,
                mut fuse,
            } => {
                let cur_bp = entities[i].block_pos();
                let rail_blk = get_block(blocks, cur_bp).clone();
                let mut inv_dirty = false;

                // Activator Rail effects (prime TNT minecart, disable Hopper Minecart suction!)
                let on_powered_activator = matches!(
                    rail_blk,
                    Block::Rail {
                        kind: RailKind::Activator,
                        powered: true,
                        ..
                    }
                );
                if on_powered_activator && variant == MinecartKind::Tnt && fuse.is_none() {
                    fuse = Some(80);
                }

                // TNT Minecart fuse countdown
                if let Some(f) = fuse {
                    let nf = f.saturating_sub(1);
                    if nf == 0 {
                        entities[i].alive = false;
                        explode_centers.push([entities[i].pos[0], entities[i].pos[1] + 0.25, entities[i].pos[2]]);
                        continue;
                    } else {
                        fuse = Some(nf);
                    }
                }

                // Hopper Minecart: 20 items/sec suction of items at `cur_bp`, `cur_bp.Up`, OR resting on top of a full solid block at `cur_bp.Up` (`cur_bp.y + 2`)!
                // Plus pulls 1 item/tick from a container directly above `cur_bp`!
                if variant == MinecartKind::Hopper && !on_powered_activator {
                    if let Some(ref mut minv) = inventory {
                        let above_bp = cur_bp.offset(Dir::Up);
                        let above2_bp = above_bp.offset(Dir::Up);
                        let above_is_solid = get_block(blocks, above_bp).is_collidable();
                        // 1. Suck up dropped Item entities in cur_bp, above_bp, or resting on top of a solid floor at above_bp!
                        for j in 0..orig_len {
                            if j == i || !entities[j].alive {
                                continue;
                            }
                            let ebp = entities[j].block_pos();
                            let in_suction_zone = ebp == cur_bp
                                || ebp == above_bp
                                || (above_is_solid
                                    && ebp == above2_bp
                                    && entities[j].pos[1] <= (cur_bp.y as f64) + 2.35);
                            if !in_suction_zone {
                                continue;
                            }
                            if let EntityKind::Item { name: ref iname, count: icnt } = entities[j].kind {
                                let ms = default_max_stack(iname);
                                let inserted = minv.insert_many(iname, icnt, ms);
                                if inserted > 0 {
                                    inv_dirty = true;
                                    if inserted >= icnt {
                                        entities[j].alive = false;
                                    } else {
                                        entities[j].kind = EntityKind::Item {
                                            name: iname.clone(),
                                            count: icnt - inserted,
                                        };
                                    }
                                }
                            }
                        }
                        // 2. Pull 1 item from container directly above
                        if let Some(above_inv) = inventories.get_mut(&above_bp) {
                            let picked = above_inv.extract_one_where(|st| minv.can_insert_one(&st.item, st.max_stack));
                            if let Some(st) = picked {
                                minv.insert_one(&st.item, st.max_stack);
                                if let Some(ab) = blocks.get_mut(&above_bp) {
                                    sync_block_from_inventory(ab, above_inv);
                                }
                                changed.push(above_bp);
                                inv_dirty = true;
                            }
                        }
                    }
                }

                let mut next_axis = axis;
                match rail_blk {
                    Block::Rail { kind, axis: raxis, powered } => {
                        next_axis = raxis;
                        let (ax_idx, other_idx) = match raxis {
                            RailAxis::EastWest => (0, 2),
                            RailAxis::NorthSouth => (2, 0),
                        };
                        entities[i].vel[other_idx] = 0.0;
                        entities[i].vel[1] = 0.0;
                        entities[i].pos[1] = cur_bp.y as f64 + 0.0625;
                        // Keep centered cleanly along perpendicular rail axis
                        let center_other = if other_idx == 2 {
                            cur_bp.z as f64 + 0.5
                        } else {
                            cur_bp.x as f64 + 0.5
                        };
                        entities[i].pos[other_idx] = center_other;

                        match kind {
                            RailKind::Powered if powered => {
                                let dir = if entities[i].vel[ax_idx].abs() > 1e-4 {
                                    entities[i].vel[ax_idx].signum()
                                } else {
                                    // Vanilla bumper-launch: push away from adjacent solid block!
                                    let neg_dir = if ax_idx == 0 { Dir::West } else { Dir::North };
                                    let pos_dir = if ax_idx == 0 { Dir::East } else { Dir::South };
                                    let neg_solid = get_block(blocks, cur_bp.offset(neg_dir)).is_collidable();
                                    let pos_solid = get_block(blocks, cur_bp.offset(pos_dir)).is_collidable();
                                    if neg_solid && !pos_solid {
                                        1.0
                                    } else if pos_solid && !neg_solid {
                                        -1.0
                                    } else {
                                        1.0
                                    }
                                };
                                entities[i].vel[ax_idx] = (entities[i].vel[ax_idx] + dir * 0.06).clamp(-0.4, 0.4);
                            }
                            RailKind::Powered if !powered => {
                                entities[i].vel[ax_idx] *= 0.4;
                                if entities[i].vel[ax_idx].abs() < 0.01 {
                                    entities[i].vel[ax_idx] = 0.0;
                                }
                            }
                            _ => {
                                entities[i].vel[ax_idx] *= 0.995;
                            }
                        }

                        let vel_before = entities[i].vel[ax_idx];
                        move_entity_with_collisions(&mut entities[i], blocks);
                        // Bounce off solid end-bumper on a powered rail (classic shuttle minecart loop!)
                        if kind == RailKind::Powered
                            && powered
                            && vel_before.abs() > 0.04
                            && entities[i].vel[ax_idx].abs() < 1e-6
                        {
                            entities[i].vel[ax_idx] = -vel_before.signum() * 0.32;
                        }
                    }
                    _ => {
                        entities[i].vel[1] -= 0.04;
                        move_entity_with_collisions(&mut entities[i], blocks);
                        entities[i].vel[0] *= 0.5;
                        entities[i].vel[2] *= 0.5;
                    }
                }

                entities[i].kind = EntityKind::Minecart {
                    axis: next_axis,
                    variant,
                    inventory,
                    fuse,
                };
                if inv_dirty {
                    changed.push(cur_bp);
                    let new_bp = entities[i].block_pos();
                    if new_bp != cur_bp {
                        changed.push(new_bp);
                    }
                }
            }
            EntityKind::Mob {
                mob_type,
                mut health,
                max_health,
                mut sheared,
                baby,
                mut ai_timer,
                mut fall_distance,
                mut hurt_cooldown,
                mut on_fire,
            } => {
                if hurt_cooldown > 0 {
                    hurt_cooldown -= 1;
                }
                let feet_bp = entities[i].block_pos();
                let below_bp = feet_bp.offset(Dir::Down);
                let h = mob_type.height();
                let mid_bp = Pos::new(
                    entities[i].pos[0].floor() as i32,
                    (entities[i].pos[1] + h * 0.5).floor() as i32,
                    entities[i].pos[2].floor() as i32,
                );
                let head_bp = Pos::new(
                    entities[i].pos[0].floor() as i32,
                    (entities[i].pos[1] + (h - 0.15).max(0.2)).floor() as i32,
                    entities[i].pos[2].floor() as i32,
                );

                // Gravity & Fluid Push
                let in_water = get_block(blocks, feet_bp).is_water()
                    || matches!(get_block(blocks, feet_bp), Block::BubbleColumn { .. });
                if mob_type == MobKind::Chicken {
                    entities[i].vel[1] = (entities[i].vel[1] - 0.025).max(-0.12);
                } else {
                    entities[i].vel[1] -= 0.08;
                }
                let flow = fluid_flow_vector(blocks, feet_bp);
                entities[i].vel[0] += flow[0] * 1.15;
                entities[i].vel[2] += flow[2] * 1.15;
                if matches!(get_block(blocks, feet_bp), Block::BubbleColumn { .. }) {
                    entities[i].vel[1] = (entities[i].vel[1] + flow[1]).clamp(-0.5, 0.45);
                }

                let was_on_ground = entities[i].on_ground;
                if !was_on_ground && !in_water && entities[i].vel[1] < 0.0 {
                    fall_distance += (-entities[i].vel[1]) as f32;
                }
                if in_water {
                    fall_distance = 0.0;
                    on_fire = 0;
                }

                move_entity_with_collisions(&mut entities[i], blocks);

                // Fall damage on landing
                if entities[i].on_ground && !was_on_ground {
                    if !mob_type.immune_to_fall_damage() && fall_distance > 3.0 {
                        let dmg = (fall_distance - 3.0).floor();
                        if dmg > 0.0 {
                            health -= dmg;
                        }
                    }
                    fall_distance = 0.0;
                }

                // Friction
                let drag = if entities[i].on_ground { 0.65 } else { 0.91 };
                entities[i].vel[0] *= drag;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= drag;

                // Hazards: Lava Blade (checks feet, mid & head — Iron Golem stands with head in sign-suspended lava!)
                let touching_lava = [feet_bp, mid_bp, head_bp]
                    .iter()
                    .any(|&p| matches!(get_block(blocks, p), Block::Fluid { kind: FluidKind::Lava, .. }));
                if touching_lava {
                    on_fire = 300;
                    if hurt_cooldown == 0 {
                        health -= 4.0;
                        hurt_cooldown = 10;
                    }
                }

                // Campfire / Soul Campfire / Magma Block / Cactus hazards
                let feet_blk = get_block(blocks, feet_bp);
                let below_blk = get_block(blocks, below_bp);
                if hurt_cooldown == 0 {
                    if matches!(feet_blk, Block::Custom { id, .. } if id == "soul_campfire")
                        || matches!(below_blk, Block::Custom { id, .. } if id == "soul_campfire")
                    {
                        health -= 2.0;
                        hurt_cooldown = 10;
                    } else if matches!(feet_blk, Block::Custom { id, .. } if id == "campfire")
                        || matches!(below_blk, Block::Custom { id, .. } if id == "campfire")
                        || matches!(below_blk, Block::Solid { material: Material::MagmaBlock })
                    {
                        health -= 1.0;
                        hurt_cooldown = 10;
                    } else {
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

                // Burning damage every 20 GT
                if on_fire > 0 {
                    on_fire -= 1;
                    if on_fire % 20 == 0 && hurt_cooldown == 0 {
                        health -= 1.0;
                        hurt_cooldown = 10;
                    }
                }

                // Vanilla Entity Cramming (>= 24 mobs in same block)
                if *mob_cell_counts.get(&feet_bp).unwrap_or(&0) >= 24 && hurt_cooldown == 0 {
                    health -= 6.0;
                    hurt_cooldown = 10;
                }

                // Farm AI Behaviors (Sheep grass eating + Chicken egg laying!)
                if ai_timer > 0 {
                    ai_timer -= 1;
                } else {
                    match mob_type {
                        MobKind::Sheep => {
                            ai_timer = 35;
                            if get_block(blocks, below_bp).is_grass_block() {
                                blocks.insert(below_bp, Block::solid_mat(Material::Dirt));
                                changed.push(below_bp);
                                sheared = false;
                                vibrations.push((below_bp, VIB_BLOCK_DESTROY));
                            }
                        }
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
                        _ => {
                            ai_timer = 40;
                        }
                    }
                }

                // Mob death -> drop authentic loot at FEET height (y + 0.2, safe below Iron Golem lava blades!) + XP orb!
                if health <= 0.0 || entities[i].pos[1] < -64.0 {
                    entities[i].alive = false;
                    if entities[i].pos[1] >= -64.0 {
                        let drop_pos = [entities[i].pos[0], entities[i].pos[1] + 0.2, entities[i].pos[2]];
                        for (loot_item, loot_cnt) in mob_type.death_loot(sheared, on_fire > 0) {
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
                        let xp = mob_type.xp_value();
                        if xp > 0 {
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
            EntityKind::Boat { .. } => {
                let cur_bp = entities[i].block_pos();
                if get_block(blocks, cur_bp).is_water() {
                    entities[i].vel[1] = (entities[i].vel[1] + 0.04).clamp(-0.1, 0.12);
                    let flow = fluid_flow_vector(blocks, cur_bp);
                    entities[i].vel[0] += flow[0] * 1.2;
                    entities[i].vel[2] += flow[2] * 1.2;
                } else {
                    entities[i].vel[1] -= 0.04;
                }
                move_entity_with_collisions(&mut entities[i], blocks);
                let slip = if entities[i].on_ground {
                    get_block(blocks, cur_bp.offset(Dir::Down)).slipperiness() as f64
                } else {
                    0.95
                };
                entities[i].vel[0] *= slip;
                entities[i].vel[1] *= 0.95;
                entities[i].vel[2] *= slip;
            }
            EntityKind::ArmorStand => {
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
                move_entity_with_collisions(&mut entities[i], blocks);
                let slip = if entities[i].on_ground {
                    get_block(blocks, cur_bp.offset(Dir::Down)).slipperiness() as f64 * 0.91
                } else {
                    0.98
                };
                entities[i].vel[0] *= slip;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= slip;
            }
            EntityKind::XpOrb { .. } => {
                if entities[i].age >= 6000 {
                    entities[i].alive = false;
                    continue;
                }
                let cur_bp = entities[i].block_pos();
                if matches!(get_block(blocks, cur_bp), Block::Fluid { kind: FluidKind::Lava, .. }) {
                    entities[i].alive = false;
                    continue;
                }
                entities[i].vel[1] -= 0.03;
                let flow = fluid_flow_vector(blocks, cur_bp);
                entities[i].vel[0] += flow[0] * 1.3;
                entities[i].vel[1] = (entities[i].vel[1] + flow[1]).clamp(-0.4, 0.35);
                entities[i].vel[2] += flow[2] * 1.3;
                move_entity_with_collisions(&mut entities[i], blocks);
                entities[i].vel[0] *= 0.92;
                entities[i].vel[1] *= 0.98;
                entities[i].vel[2] *= 0.92;
            }
        }
    }

    entities.extend(newly_spawned);

    // Execute queued TNT explosions (in deterministic order)
    for center in explode_centers {
        let (rec, ch) = execute_explosion(gt, center, 4.0, blocks, entities, next_entity_id);
        let bp = Pos::new(center[0].floor() as i32, center[1].floor() as i32, center[2].floor() as i32);
        vibrations.push((bp, VIB_EXPLOSION));
        explosions.push(rec);
        changed.extend(ch);
    }

    // Remove dead entities
    entities.retain(|e| e.alive);

    (changed, explosions, vibrations)
}

/// Axis-separated collision movement against solid blocks.
fn move_entity_with_collisions(ent: &mut Entity, blocks: &BTreeMap<Pos, Block>) {
    let hw = ent.half_width();
    let h = ent.height();
    // Y axis
    let ny = ent.pos[1] + ent.vel[1];
    let check_y = Pos::new(
        ent.pos[0].floor() as i32,
        ny.floor() as i32,
        ent.pos[2].floor() as i32,
    );
    let below_blk = get_block(blocks, check_y);
    if ent.vel[1] <= 0.0 && below_blk.is_collidable() {
        ent.pos[1] = (check_y.y + 1) as f64;
        // Vanilla Slime Block bounce for falling Mobs, ArmorStands, Items, Minecarts & Boats!
        if matches!(below_blk, Block::Slime)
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
        } else {
            ent.vel[1] = 0.0;
            ent.on_ground = true;
        }
    } else if ent.vel[1] > 0.0
        && get_block(blocks, Pos::new(check_y.x, (ny + h).floor() as i32, check_y.z)).is_collidable()
    {
        ent.vel[1] = 0.0;
        ent.on_ground = false;
    } else {
        ent.pos[1] = ny;
        ent.on_ground = false;
        // Vanilla Honey Block slow wall-slide & Cobweb drag!
        let cur_bp = ent.block_pos();
        if matches!(get_block(blocks, cur_bp), Block::Custom { id, .. } if id == "cobweb") {
            ent.vel[0] *= 0.25;
            ent.vel[1] *= 0.05;
            ent.vel[2] *= 0.25;
        } else if ent.vel[1] < -0.05
            && Dir::HORIZONTAL
                .iter()
                .any(|&d| matches!(get_block(blocks, cur_bp.offset(d)), Block::Honey))
        {
            ent.vel[1] = -0.05;
        }
    }

    // X axis
    let nx = ent.pos[0] + ent.vel[0];
    let edge_x = if ent.vel[0] >= 0.0 { nx + hw } else { nx - hw };
    let y_lo = ent.pos[1].floor() as i32;
    let y_hi = (ent.pos[1] + (h - 0.1).max(0.05)).floor() as i32;
    let z_i = ent.pos[2].floor() as i32;
    let x_blocked = (y_lo..=y_hi).any(|yy| get_block(blocks, Pos::new(edge_x.floor() as i32, yy, z_i)).is_collidable());
    if x_blocked {
        ent.vel[0] = 0.0;
    } else {
        ent.pos[0] = nx;
    }

    // Z axis
    let nz = ent.pos[2] + ent.vel[2];
    let edge_z = if ent.vel[2] >= 0.0 { nz + hw } else { nz - hw };
    let x_i = ent.pos[0].floor() as i32;
    let z_blocked = (y_lo..=y_hi).any(|yy| get_block(blocks, Pos::new(x_i, yy, edge_z.floor() as i32)).is_collidable());
    if z_blocked {
        ent.vel[2] = 0.0;
    } else {
        ent.pos[2] = nz;
    }
}

/// Update entity-driven sensors: PressurePlates, Tripwires, and DetectorRails!
pub fn update_entity_sensors(blocks: &mut BTreeMap<Pos, Block>, entities: &[Entity]) -> Vec<Pos> {
    let mut changed = Vec::new();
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

    for spos in sensor_positions {
        match blocks.get(&spos).cloned() {
            Some(Block::PressurePlate { kind, power }) => {
                let mut count = 0usize;
                for e in entities {
                    if !e.alive {
                        continue;
                    }
                    let bp = e.block_pos();
                    if bp != spos {
                        continue;
                    }
                    let matches_plate = match kind {
                        PlateKind::Stone => !matches!(e.kind, EntityKind::Item { .. } | EntityKind::XpOrb { .. }),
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
                if want != power {
                    if let Some(Block::PressurePlate { power: p, .. }) = blocks.get_mut(&spos) {
                        *p = want;
                    }
                    changed.push(spos);
                }
            }
            Some(Block::Tripwire { triggered }) => {
                let hit = entities.iter().any(|e| e.alive && e.block_pos() == spos);
                if hit != triggered {
                    if let Some(Block::Tripwire { triggered: t }) = blocks.get_mut(&spos) {
                        *t = hit;
                    }
                    changed.push(spos);
                }
            }
            Some(Block::Rail {
                kind: RailKind::Detector,
                powered,
                ..
            }) => {
                let hit = entities
                    .iter()
                    .any(|e| e.alive && matches!(e.kind, EntityKind::Minecart { .. }) && e.block_pos() == spos);
                if hit != powered {
                    if let Some(Block::Rail { powered: p, .. }) = blocks.get_mut(&spos) {
                        *p = hit;
                    }
                    changed.push(spos);
                }
            }
            _ => {}
        }
    }
    changed
}
