use std::collections::{BTreeMap, VecDeque};

use crate::fast_hash::{fast_map_with_capacity, fast_set_with_capacity, FastMap, FastSet};
use crate::storage::{double_chest_comparator_signal, Inventory};
use crate::types::*;
use crate::versions::{MinecraftVersion, VersionRules};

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
    /// Reverse index: `emitter_pos -> (start, len)` into `emitter_comp_ids` (zero per-key heap allocs!).
    pub emitter_comp_ranges: FastMap<Pos, (u32, u32)>,
    pub emitter_comp_ids: Vec<u32>,
    pub pointing_masks: FastMap<Pos, u8>,
    pub prev_powers: Vec<u8>,
    pub powers: Vec<u8>,
    pub buckets: [Vec<u32>; 16],
    touched_comp_stamp: Vec<u32>,
    touched_comp_list: Vec<u32>,
    touched_stamp_cur: u32,
}

#[inline]
fn is_potential_dust_direct_source_dir(b: &Block, dir_from_dust: Dir) -> bool {
    match b {
        Block::RedstoneBlock
        | Block::Torch { .. }
        | Block::Lever { .. }
        | Block::Button { .. }
        | Block::PressurePlate { .. }
        | Block::Tripwire { .. }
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
        Block::Custom { id, .. } => matches!(
            id.as_str(),
            "lightning_rod" | "trapped_chest" | "tripwire_hook" | "lectern" | "jukebox"
        ),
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
        Block::Custom { id, .. } => matches!(
            id.as_str(),
            "lightning_rod" | "trapped_chest" | "tripwire_hook" | "lectern"
        ),
        _ => false,
    }
}

impl DustGraph {
    #[inline]
    pub fn reset_powers(&mut self) {
        self.prev_powers.fill(0);
    }

    pub fn rebuild(&mut self, blocks: &BTreeMap<Pos, Block>, rules: VersionRules) {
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
        self.prev_powers.clear();
        for (&p, b) in blocks {
            if let Block::Dust { power, .. } = b {
                self.positions.push(p);
                self.prev_powers.push(*power);
            }
        }
        let n = self.positions.len();
        self.powers.resize(n, 0);
        if n == 0 {
            self.adj_offsets.push(0);
            return;
        }
        let mut pos_to_idx: FastMap<Pos, u32> = fast_map_with_capacity(n);
        for (i, &p) in self.positions.iter().enumerate() {
            pos_to_idx.insert(p, i as u32);
        }
        let mut fwd: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut undir: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut buf = [Pos::new(0, 0, 0); 12];
        for (dst_idx, &dst) in self.positions.iter().enumerate() {
            let cnt = dust_signal_sources_buf_v(blocks, dst, rules, &mut buf);
            for &src in &buf[..cnt] {
                if let Some(&src_idx) = pos_to_idx.get(&src) {
                    fwd[src_idx as usize].push(dst_idx as u32);
                    undir[src_idx as usize].push(dst_idx as u32);
                    undir[dst_idx].push(src_idx);
                }
            }
            self.pointing_masks.insert(dst, dust_pointing_mask_v(blocks, dst, rules));
            // Pre-index exact direction-filtered external emitter positions feeding dust cell `dst_idx`!
            let mut has_ext = false;
            for d in Dir::ALL {
                let npos = dst.offset(d);
                let nblk = get_block(blocks, npos);
                if is_potential_dust_direct_source_dir(nblk, d) {
                    self.ext_sources.push((dst_idx as u32, npos, d, true));
                    has_ext = true;
                }
                if nblk.is_conductor_in(rules) {
                    for d2 in Dir::ALL {
                        let cpos = npos.offset(d2);
                        let cblk = get_block(blocks, cpos);
                        let toward = d2.opposite();
                        if is_potential_strong_emitter_toward(cblk, toward) {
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
        self.adj_offsets.reserve(n + 1);
        let mut offset = 0u32;
        for edges in &fwd {
            self.adj_offsets.push(offset);
            self.adj_targets.extend_from_slice(edges);
            offset += edges.len() as u32;
        }
        self.adj_offsets.push(offset);

        // Partition dust into weakly-connected components so single-emitter toggles only recompute 1 component!
        let mut node_comp = vec![u32::MAX; n];
        let mut stack: Vec<u32> = Vec::with_capacity(16);
        let mut comp_count = 0u32;
        self.comp_dust_offsets.push(0);
        for start in 0..n {
            if node_comp[start] != u32::MAX {
                continue;
            }
            let cid = comp_count;
            comp_count += 1;
            node_comp[start] = cid;
            stack.push(start as u32);
            while let Some(u) = stack.pop() {
                self.comp_dust_nodes.push(u);
                for &v in &undir[u as usize] {
                    if node_comp[v as usize] == u32::MAX {
                        node_comp[v as usize] = cid;
                        stack.push(v);
                    }
                }
            }
            self.comp_dust_offsets.push(self.comp_dust_nodes.len() as u32);
        }
        self.num_comps = comp_count as usize;
        if self.touched_comp_stamp.len() < self.num_comps {
            self.touched_comp_stamp.resize(self.num_comps, 0);
        }

        // Group `ext_sources` by component AND build compact `emitter_pos -> [comp_id]` CSR index!
        let mut comp_ext_buckets: Vec<Vec<(u32, Pos, Dir, bool)>> = vec![Vec::new(); self.num_comps];
        let mut em_map: FastMap<Pos, Vec<u32>> = fast_map_with_capacity(self.ext_sources.len());
        for &(d_idx, src_pos, dir_arg, is_direct) in &self.ext_sources {
            let cid = node_comp[d_idx as usize];
            comp_ext_buckets[cid as usize].push((d_idx, src_pos, dir_arg, is_direct));
            let list = em_map.entry(src_pos).or_default();
            if !list.contains(&cid) {
                list.push(cid);
            }
        }
        self.comp_ext_offsets.reserve(self.num_comps + 1);
        let mut eoff = 0u32;
        for bucket in comp_ext_buckets {
            self.comp_ext_offsets.push(eoff);
            eoff += bucket.len() as u32;
            self.comp_ext_sources.extend(bucket);
        }
        self.comp_ext_offsets.push(eoff);

        for (epos, cids) in em_map {
            let start = self.emitter_comp_ids.len() as u32;
            let len = cids.len() as u32;
            self.emitter_comp_ids.extend(cids);
            self.emitter_comp_ranges.insert(epos, (start, len));
        }
    }

    #[inline]
    pub fn recompute(&mut self, blocks: &mut BTreeMap<Pos, Block>, rules: VersionRules, out_changed: &mut Vec<Pos>) {
        self.recompute_dirty(blocks, rules, &[], true, out_changed);
    }

    /// Incremental connected-component dust solver:
    /// - When `force_all == false`, only recomputes dust components whose external emitters appear in `newly_changed`.
    /// - Returns in O(1) with zero bucket/array work when no emitter in `newly_changed` feeds any dust component!
    pub fn recompute_dirty(
        &mut self,
        blocks: &mut BTreeMap<Pos, Block>,
        _rules: VersionRules,
        newly_changed: &[Pos],
        force_all: bool,
        out_changed: &mut Vec<Pos>,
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
                if let Some(&(start, len)) = self.emitter_comp_ranges.get(&cpos) {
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

        for b in &mut self.buckets {
            b.clear();
        }

        #[inline(always)]
        fn eval_ext_source(blocks: &BTreeMap<Pos, Block>, src_pos: Pos, dir_arg: Dir, is_direct: bool) -> u8 {
            if is_direct {
                match get_block(blocks, src_pos) {
                    Block::RedstoneBlock => 15,
                    Block::Torch { lit: true, .. } => 15,
                    Block::Lever { powered: true, .. } => 15,
                    Block::Button { powered: true, .. } => 15,
                    Block::PressurePlate { power, .. } => *power,
                    Block::Tripwire { triggered: true } => 15,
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
                    Block::Custom { id, props, .. }
                        if id == "lightning_rod"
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
                    Block::Custom { id, props, .. }
                        if id == "lectern"
                            && props.get("powered").map(String::as_str) == Some("true") =>
                    {
                        15
                    }
                    Block::Custom { id, props, .. }
                        if id == "jukebox"
                            && props.get("has_record").map(String::as_str) == Some("true") =>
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

        if force_all {
            self.powers.fill(0);
            for &(idx_u32, src_pos, dir_arg, is_direct) in &self.ext_sources {
                let i = idx_u32 as usize;
                if self.powers[i] == 15 {
                    continue;
                }
                let p = eval_ext_source(blocks, src_pos, dir_arg, is_direct);
                if p > self.powers[i] {
                    self.powers[i] = p;
                }
            }
            for &idx_u32 in &self.ext_dust_indices {
                let ext = self.powers[idx_u32 as usize];
                if ext > 0 {
                    self.buckets[ext as usize].push(idx_u32);
                }
            }
        } else {
            for &cid in &self.touched_comp_list {
                let cu = cid as usize;
                let ds = self.comp_dust_offsets[cu] as usize;
                let de = self.comp_dust_offsets[cu + 1] as usize;
                for &d_u32 in &self.comp_dust_nodes[ds..de] {
                    self.powers[d_u32 as usize] = 0;
                }
                let es = self.comp_ext_offsets[cu] as usize;
                let ee = self.comp_ext_offsets[cu + 1] as usize;
                for &(idx_u32, src_pos, dir_arg, is_direct) in &self.comp_ext_sources[es..ee] {
                    let i = idx_u32 as usize;
                    if self.powers[i] == 15 {
                        continue;
                    }
                    let p = eval_ext_source(blocks, src_pos, dir_arg, is_direct);
                    if p > self.powers[i] {
                        self.powers[i] = p;
                    }
                }
                for &d_u32 in &self.comp_dust_nodes[ds..de] {
                    let ext = self.powers[d_u32 as usize];
                    if ext > 0 {
                        self.buckets[ext as usize].push(d_u32);
                    }
                }
            }
        }

        for level in (2..=15).rev() {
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
                    }
                }
            }
        }

        // Emit changed dust in propagation order (high power -> low power along BFS buckets, then unpowered)!
        for level in (1..=15).rev() {
            for &idx_u32 in &self.buckets[level] {
                let i = idx_u32 as usize;
                let target_p = self.powers[i];
                if target_p == level as u8 && target_p != self.prev_powers[i] {
                    let p = self.positions[i];
                    self.prev_powers[i] = target_p;
                    if let Some(Block::Dust { power, .. }) = blocks.get_mut(&p) {
                        *power = target_p;
                        out_changed.push(p);
                    }
                }
            }
        }
        if force_all {
            for i in 0..n {
                let target_p = self.powers[i];
                if target_p != self.prev_powers[i] {
                    let p = self.positions[i];
                    self.prev_powers[i] = target_p;
                    if let Some(Block::Dust { power, .. }) = blocks.get_mut(&p) {
                        *power = target_p;
                        out_changed.push(p);
                    }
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
                    if target_p != self.prev_powers[i] {
                        let p = self.positions[i];
                        self.prev_powers[i] = target_p;
                        if let Some(Block::Dust { power, .. }) = blocks.get_mut(&p) {
                            *power = target_p;
                            out_changed.push(p);
                        }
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
        Block::Custom { id, .. }
            if matches!(id.as_str(), "lightning_rod" | "trapped_chest" | "tripwire_hook" | "jukebox") =>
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
            if id == "lightning_rod"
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
    dust_masks: &FastMap<Pos, u8>,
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
                    .copied()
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
    dust_masks: &FastMap<Pos, u8>,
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
                        .copied()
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
    dust_masks: &FastMap<Pos, u8>,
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
        b if b.is_conductor_in(rules) => weak_power_of_block_cached(blocks, support_pos, rules, dust_masks) > 0,
        _ => false,
    }
}

pub fn diode_rear_signal_cached(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    facing: Dir,
    rules: VersionRules,
    dust_masks: &FastMap<Pos, u8>,
) -> u8 {
    let rear_pos = pos.offset(facing.opposite());
    match get_block(blocks, rear_pos) {
        Block::Dust { power, .. } => *power,
        Block::Target { power } => (*power).max(weak_power_of_block_cached(blocks, rear_pos, rules, dust_masks)),
        b if b.is_conductor_in(rules) => weak_power_of_block_cached(blocks, rear_pos, rules, dust_masks),
        _ => diode_rear_signal_v(blocks, pos, facing, rules),
    }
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
            Block::Tripwire { triggered: true } => 15,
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
            Block::Custom { id, props, .. } if id == "lightning_rod" && props.get("powered").map(String::as_str) == Some("true") => 15,
            Block::Custom { id, props, .. } if id == "trapped_chest" => {
                props.get("viewers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
            }
            Block::Custom { id, props, .. } if id == "tripwire_hook" && props.get("powered").map(String::as_str) == Some("true") => 15,
            Block::Custom { id, props, .. } if id == "lectern" && props.get("powered").map(String::as_str) == Some("true") => 15,
            Block::Custom { id, props, .. } if id == "jukebox" && props.get("has_record").map(String::as_str) == Some("true") => 15,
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
        Block::Tripwire { triggered: true } => 15,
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
        Block::Custom { id, props, .. } if id == "lightning_rod" && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Custom { id, props, .. } if id == "trapped_chest" => {
            props.get("viewers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
        }
        Block::Custom { id, props, .. } if id == "tripwire_hook" && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Custom { id, props, .. } if id == "lectern" && props.get("powered").map(String::as_str) == Some("true") => 15,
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
    pointing_masks: &FastMap<Pos, u8>,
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
        Block::Tripwire { triggered: true } => 15,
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
        Block::Custom { id, props, .. } if id == "lightning_rod" && props.get("powered").map(String::as_str) == Some("true") => 15,
        Block::Custom { id, props, .. } if id == "trapped_chest" => {
            props.get("viewers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0).min(15)
        }
        Block::Custom { id, props, .. } if id == "tripwire_hook" && props.get("powered").map(String::as_str) == Some("true") => 15,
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
            if id == "jukebox" && props.get("has_record").map(String::as_str) == Some("true") =>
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
    let ents = entities?;
    for e in ents {
        if !e.alive {
            continue;
        }
        let hw = e.half_width();
        let on_rail = (e.pos[0] + hw) > (pos.x as f64 + 0.2)
            && (e.pos[0] - hw) < (pos.x as f64 + 0.8)
            && (e.pos[2] + hw) > (pos.z as f64 + 0.2)
            && (e.pos[2] - hw) < (pos.z as f64 + 0.8)
            && e.pos[1] >= (pos.y as f64 - 0.1)
            && e.pos[1] <= (pos.y as f64 + 0.5);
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
pub fn double_chest_partner(blocks: &BTreeMap<Pos, Block>, pos: Pos) -> Option<Pos> {
    let cur = get_block(blocks, pos);
    let is_regular = matches!(
        cur,
        Block::Container {
            kind: ContainerKind::Chest,
            ..
        }
    );
    let is_copper = matches!(
        cur,
        Block::Container {
            kind: ContainerKind::CopperChest,
            ..
        }
    );
    let is_trapped = matches!(cur, Block::Custom { id, .. } if id == "trapped_chest");
    if !is_regular && !is_copper && !is_trapped {
        return None;
    }
    for d in Dir::HORIZONTAL {
        let np = pos.offset(d);
        let nb = get_block(blocks, np);
        if is_regular
            && matches!(
                nb,
                Block::Container {
                    kind: ContainerKind::Chest,
                    ..
                }
            )
        {
            return Some(np);
        }
        if is_copper
            && matches!(
                nb,
                Block::Container {
                    kind: ContainerKind::CopperChest,
                    ..
                }
            )
        {
            return Some(np);
        }
        if is_trapped && matches!(nb, Block::Custom { id, .. } if id == "trapped_chest") {
            return Some(np);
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
    ) || matches!(blk, Block::Custom { id, .. } if id == "trapped_chest");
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
    if let (Some(invs), Some(partner)) = (inventories, double_chest_partner(blocks, pos)) {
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
    // ItemFrame directly in `rear_pos` (1 block behind Comparator, facing back toward Comparator or wall!)
    let direct_frame = entities.and_then(|ents| {
        ents.iter().find_map(|e| match &e.kind {
            EntityKind::ItemFrame {
                facing: ff,
                has_item,
                rotation,
                ..
            } if e.alive && e.block_pos() == rear_pos && (*ff == facing || *ff == rear_dir) => {
                Some(if *has_item { 1 + (*rotation % 8) } else { 0 })
            }
            _ => None,
        })
    });
    if let Some(fs) = direct_frame {
        return fs;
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
            let frame_sig = entities.and_then(|ents| {
                ents.iter().find_map(|e| match &e.kind {
                    EntityKind::ItemFrame {
                        facing: ff,
                        has_item,
                        rotation,
                        ..
                    } if e.alive && e.block_pos() == behind_pos && *ff == rear_dir => {
                        Some(if *has_item { 1 + (*rotation % 8) } else { 0 })
                    }
                    _ => None,
                })
            });
            let blk_sig = detector_rail_analog_signal(blocks, entities, behind_pos)
                .or_else(|| block_analog_with_double_chest(blocks, inventories, behind_pos, rules));
            if let Some(best) = match (frame_sig, blk_sig) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (Some(a), None) | (None, Some(a)) => Some(a),
                (None, None) => None,
            } {
                return best;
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

/// Fast cached-rail + FastSet variant avoiding O(world) `blocks.iter()` and SipHash allocations!
pub fn recompute_all_rails_ordered_cached_v(
    blocks: &mut BTreeMap<Pos, Block>,
    rules: VersionRules,
    trigger_sources: &[Pos],
    rail_positions: &[(Pos, RailKind, RailAxis)],
    pointing_masks: Option<&FastMap<Pos, u8>>,
) -> Vec<Pos> {
    if rail_positions.is_empty() {
        return Vec::new();
    }

    let n_rails = rail_positions.len();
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
                *powered = want;
                changed_meta.insert(p, (kind, axis));
                changed_keys.push(p);
            }
        }
    }
    if changed_keys.len() <= 1 {
        return changed_keys;
    }

    // Order changed rails in exact BFS propagation wave starting from `trigger_sources`!
    let mut ordered = Vec::with_capacity(changed_keys.len());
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

    drain_bfs(&mut queue, &mut visited, &mut ordered, &changed_meta);
    // 3. Drain any disconnected changed rails remaining
    for &p in &changed_keys {
        if visited.insert(p) {
            queue.push_back(p);
            drain_bfs(&mut queue, &mut visited, &mut ordered, &changed_meta);
        }
    }
    ordered
}

#[derive(Debug, Clone)]
pub struct PistonStructure {
    pub to_move: Vec<Pos>,
    pub to_destroy: Vec<Pos>,
}

/// Version-aware Piston Structure Resolver (12-block limit, Slime/Honey separation, Bedrock movable tile entities!).
/// Uses zero-allocation stack `[Pos; 12]` buffers instead of SipHash `HashSet`/`VecDeque`!
pub fn resolve_piston_structure_v(
    blocks: &BTreeMap<Pos, Block>,
    piston_pos: Pos,
    move_dir: Dir,
    start_pos: Pos,
    rules: VersionRules,
) -> Option<PistonStructure> {
    let first_blk = get_block(blocks, start_pos);
    if first_blk.is_air() {
        return Some(PistonStructure {
            to_move: Vec::new(),
            to_destroy: Vec::new(),
        });
    }
    if first_blk.breaks_when_pushed_in(rules) {
        return Some(PistonStructure {
            to_move: Vec::new(),
            to_destroy: vec![start_pos],
        });
    }
    if !first_blk.is_piston_movable_in(rules) {
        return None;
    }

    let mut to_move_arr = [Pos::new(0, 0, 0); 12];
    let mut to_move_len = 0usize;
    let mut to_destroy: Vec<Pos> = Vec::new();

    if !add_branch_line_stack_v(
        blocks,
        piston_pos,
        start_pos,
        move_dir,
        rules,
        &mut to_move_arr,
        &mut to_move_len,
        &mut to_destroy,
    ) {
        return None;
    }

    // Notice `to_move_arr[0..to_move_len]` IS ALREADY our FIFO BFS queue!
    let mut q_head = 0usize;
    while q_head < to_move_len {
        let cur = to_move_arr[q_head];
        q_head += 1;
        let cur_blk = get_block(blocks, cur);
        if !cur_blk.is_sticky_block() {
            continue;
        }
        for d in Dir::ALL {
            let adj = cur.offset(d);
            if adj == piston_pos || to_move_arr[..to_move_len].contains(&adj) {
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
                    &mut to_move_arr,
                    &mut to_move_len,
                    &mut to_destroy,
                ) {
                    return None;
                }
            }
        }
    }

    Some(PistonStructure {
        to_move: to_move_arr[..to_move_len].to_vec(),
        to_destroy,
    })
}

#[allow(clippy::too_many_arguments)]
fn add_branch_line_stack_v(
    blocks: &BTreeMap<Pos, Block>,
    piston_pos: Pos,
    origin: Pos,
    move_dir: Dir,
    rules: VersionRules,
    to_move: &mut [Pos; 12],
    to_move_len: &mut usize,
    to_destroy: &mut Vec<Pos>,
) -> bool {
    let origin_blk = get_block(blocks, origin);
    if origin_blk.is_air() || to_move[..*to_move_len].contains(&origin) || origin == piston_pos {
        return true;
    }
    if origin_blk.breaks_when_pushed_in(rules) {
        if !to_destroy.contains(&origin) {
            to_destroy.push(origin);
        }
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
        if to_move[..*to_move_len].contains(&prev) {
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
        if !to_move[..*to_move_len].contains(&p) {
            if *to_move_len >= 12 {
                return false;
            }
            to_move[*to_move_len] = p;
            *to_move_len += 1;
        }
    }

    let mut fwd = origin.offset(move_dir);
    loop {
        if fwd == piston_pos {
            return false;
        }
        if to_move[..*to_move_len].contains(&fwd) {
            return true;
        }
        let blk = get_block(blocks, fwd);
        if blk.is_air() {
            return true;
        }
        if blk.breaks_when_pushed_in(rules) {
            if !to_destroy.contains(&fwd) {
                to_destroy.push(fwd);
            }
            return true;
        }
        if !blk.is_piston_movable_in(rules) {
            return false;
        }
        if *to_move_len >= 12 {
            return false;
        }
        to_move[*to_move_len] = fwd;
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
        // Exact vanilla: Packed Ice plays `chime`, while Blue Ice plays `harp`!
        Block::Solid {
            material: Material::PackedIce,
        } => "chime",
        Block::Solid {
            material: Material::Wool(_),
        } => "guitar",
        Block::Glass => "hat",
        Block::Falling {
            kind: GravityKind::Sand | GravityKind::RedSand | GravityKind::Gravel,
        } => "snare",
        Block::Solid {
            material: Material::OakPlanks | Material::OakLog,
        } => "bass",
        Block::Solid {
            material:
                Material::Stone
                | Material::SmoothStone
                | Material::Cobblestone
                | Material::Deepslate
                | Material::Bricks,
        }
        | Block::Obsidian => "basedrum",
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
            _ if id.ends_with("_wool") => "guitar",
            _ if id.ends_with("_planks") || id.ends_with("_log") || id.ends_with("_wood") => "bass",
            _ if id.ends_with("_stained_glass") || id == "glass" => "hat",
            _ => "harp",
        },
        _ => "harp",
    }
}

pub fn read_port_value(blocks: &BTreeMap<Pos, Block>, port: &Port) -> u8 {
    read_port_value_v(blocks, port, MinecraftVersion::Java1_21.rules())
}
