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
        return [0.0, if *upward { 0.06 } else { -0.03 }, 0.0];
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

/// Step all 3D entities for 1 game tick (FallingBlock, PrimedTnt, Item, Arrow, Minecart).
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

    for i in 0..entities.len() {
        if !entities[i].alive {
            continue;
        }
        entities[i].age += 1;

        match entities[i].kind.clone() {
            EntityKind::FallingBlock { kind } => {
                // Check water hardening for falling concrete powder!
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

                // Exact vanilla FallingBlock physics: vy -= 0.04, move, vel *= 0.98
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
                            // Breaks into an item entity (vanilla torch-under-sand breaking!)
                            let id = *next_entity_id;
                            *next_entity_id += 1;
                            entities.push(Entity {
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
            EntityKind::Item { name, count } => {
                let cur_bp = entities[i].block_pos();
                // Lava destroys items!
                if matches!(get_block(blocks, cur_bp), Block::Fluid { kind: FluidKind::Lava, .. }) {
                    *items_lost = items_lost.saturating_add(count as u32);
                    entities[i].alive = false;
                    continue;
                }
                // Unlocked Hopper directly underneath sucks up matching items!
                let below_bp = cur_bp.offset(Dir::Down);
                if matches!(blocks.get(&below_bp), Some(Block::Hopper { locked: false, .. })) {
                    if let Some(inv) = inventories.get_mut(&below_bp) {
                        let ms = default_max_stack(&name);
                        let inserted = inv.insert_many(&name, count, ms);
                        if inserted > 0 {
                            if let Some(blk) = blocks.get_mut(&below_bp) {
                                sync_block_from_inventory(blk, inv);
                            }
                            if inserted >= count {
                                entities[i].alive = false;
                            } else {
                                entities[i].kind = EntityKind::Item {
                                    name: name.clone(),
                                    count: count - inserted,
                                };
                            }
                            changed.push(below_bp);
                            if !entities[i].alive {
                                continue;
                            }
                        }
                    } else if let Some(Block::Hopper { items, locked: false, .. }) = blocks.get_mut(&below_bp) {
                        if *items < 320 {
                            *items = items.saturating_add(count);
                            entities[i].alive = false;
                            changed.push(below_bp);
                            continue;
                        }
                    }
                }

                entities[i].vel[1] -= 0.04;
                let flow = fluid_flow_vector(blocks, cur_bp);
                entities[i].vel[0] += flow[0] * 1.4;
                entities[i].vel[1] += flow[1];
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
                let target_bp = Pos::new(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
                if get_block(blocks, target_bp).is_collidable() {
                    entities[i].vel = [0.0, 0.0, 0.0];
                    entities[i].kind = EntityKind::Arrow { stuck: true };
                    // If arrow hits a Target block, emit full signal 15!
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
            EntityKind::Minecart { axis } => {
                let cur_bp = entities[i].block_pos();
                match get_block(blocks, cur_bp).clone() {
                    Block::Rail { kind, axis: raxis, powered } => {
                        entities[i].kind = EntityKind::Minecart { axis: raxis };
                        let (ax_idx, other_idx) = match raxis {
                            RailAxis::EastWest => (0, 2),
                            RailAxis::NorthSouth => (2, 0),
                        };
                        entities[i].vel[other_idx] = 0.0;
                        entities[i].vel[1] = 0.0;
                        entities[i].pos[1] = cur_bp.y as f64 + 0.0625;
                        match kind {
                            RailKind::Powered if powered => {
                                let dir = if entities[i].vel[ax_idx].abs() > 1e-4 {
                                    entities[i].vel[ax_idx].signum()
                                } else {
                                    1.0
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
                        move_entity_with_collisions(&mut entities[i], blocks);
                    }
                    _ => {
                        // Off rail: gravity & friction
                        let _ = axis;
                        entities[i].vel[1] -= 0.04;
                        move_entity_with_collisions(&mut entities[i], blocks);
                        entities[i].vel[0] *= 0.5;
                        entities[i].vel[2] *= 0.5;
                    }
                }
            }
        }
    }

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
    // Y axis
    let ny = ent.pos[1] + ent.vel[1];
    let check_y = Pos::new(
        ent.pos[0].floor() as i32,
        ny.floor() as i32,
        ent.pos[2].floor() as i32,
    );
    if ent.vel[1] <= 0.0 && get_block(blocks, check_y).is_collidable() {
        ent.pos[1] = (check_y.y + 1) as f64;
        ent.vel[1] = 0.0;
        ent.on_ground = true;
    } else if ent.vel[1] > 0.0 && get_block(blocks, Pos::new(check_y.x, (ny + 0.9).floor() as i32, check_y.z)).is_collidable() {
        ent.vel[1] = 0.0;
        ent.on_ground = false;
    } else {
        ent.pos[1] = ny;
        ent.on_ground = false;
    }

    // X axis (with vanilla entity half-width 0.35 so TNT stops centered in barrel instead of x=5.999!)
    let hw = match ent.kind {
        EntityKind::PrimedTnt { .. } | EntityKind::FallingBlock { .. } => 0.35,
        _ => 0.15,
    };
    let nx = ent.pos[0] + ent.vel[0];
    let edge_x = if ent.vel[0] >= 0.0 { nx + hw } else { nx - hw };
    let check_x = Pos::new(
        edge_x.floor() as i32,
        ent.pos[1].floor() as i32,
        ent.pos[2].floor() as i32,
    );
    if get_block(blocks, check_x).is_collidable() {
        ent.vel[0] = 0.0;
    } else {
        ent.pos[0] = nx;
    }

    // Z axis
    let nz = ent.pos[2] + ent.vel[2];
    let edge_z = if ent.vel[2] >= 0.0 { nz + hw } else { nz - hw };
    let check_z = Pos::new(
        ent.pos[0].floor() as i32,
        ent.pos[1].floor() as i32,
        edge_z.floor() as i32,
    );
    if get_block(blocks, check_z).is_collidable() {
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
                        PlateKind::Stone => !matches!(e.kind, EntityKind::Item { .. }),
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
