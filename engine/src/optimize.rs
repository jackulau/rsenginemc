use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

use crate::drc::{has_drc_error_local, run_drc};
use crate::fast_hash::{fast_set, FastHasher, FastSet};
use crate::mechanics::get_block;
use crate::sim::Simulator;
use crate::types::*;
use crate::verify::*;
use crate::versions::MinecraftVersion;
use crate::world_logic::{
    evaluate_mob_farm, evaluate_spawn_proof, MobFarmScore, SpawnProofScore, WorldEnvironment,
};

/// Fast deterministic SplitMix64 / XorShift64 PRNG (zero dependencies, reproducible seeds!).
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut z = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.state = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    pub fn gen_range(&mut self, max: usize) -> usize {
        if max <= 1 {
            0
        } else {
            (self.next_u64() as usize) % max
        }
    }

    #[inline]
    pub fn gen_i32(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            lo
        } else {
            let span = (hi - lo + 1) as usize;
            lo + (self.gen_range(span) as i32)
        }
    }

    #[inline]
    pub fn gen_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }

    #[inline]
    pub fn chance(&mut self, p: f64) -> bool {
        self.gen_f64() < p
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Objective {
    Balanced,
    Volume,
    Latency,
    Components,
    GlitchFree,
    SpawnProof,
    MobFarm,
}

impl Objective {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "volume" | "compact" | "size" => Objective::Volume,
            "latency" | "speed" | "fast" => Objective::Latency,
            "components" | "cost" | "blocks" => Objective::Components,
            "glitch_free" | "hazards" => Objective::GlitchFree,
            "spawn_proof" | "spawnproof" | "lighting" => Objective::SpawnProof,
            "mob_farm" | "mobfarm" | "farm" => Objective::MobFarm,
            _ => Objective::Balanced,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchStrategy {
    HillClimb,
    SimulatedAnnealing,
    Hybrid, // Annealing + Restarts + Greedy Steepest Descent + Deterministic Pruning!
}

impl SearchStrategy {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "hill_climb" | "hillclimb" | "greedy" => SearchStrategy::HillClimb,
            "anneal" | "sa" | "simulated_annealing" => SearchStrategy::SimulatedAnnealing,
            _ => SearchStrategy::Hybrid,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OptimizeConfig {
    pub strategy: SearchStrategy,
    pub objective: Objective,
    pub steps: usize,
    pub restarts: usize,
    pub seed: u64,
    pub settle_ticks: u64,
    pub editable_bounds: Option<Bounds>,
    pub allow_analog: bool,
    pub allow_pistons: bool,
    pub enforce_drc: bool,
    pub tile_stride: Option<(i32, i32, i32)>,
    pub target_versions: Vec<MinecraftVersion>,
    pub run_final_prune: bool,
    pub initial_temp: f64,
    pub final_temp: f64,
}

impl Default for OptimizeConfig {
    fn default() -> Self {
        Self {
            strategy: SearchStrategy::Hybrid,
            objective: Objective::Balanced,
            steps: 1500,
            restarts: 2,
            seed: 42,
            settle_ticks: 24,
            editable_bounds: None,
            allow_analog: true,
            allow_pistons: false,
            enforce_drc: true,
            tile_stride: None,
            target_versions: Vec::new(),
            run_final_prune: true,
            initial_temp: 600.0,
            final_temp: 2.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EvalMetrics {
    pub score: f64,
    pub verified: bool,
    pub accuracy: f64,
    pub analog_mae: f64,
    pub drc_errors: usize,
    pub volume: u64,
    pub block_count: usize,
    pub component_count: usize,
    pub resource_cost: u32,
    pub worst_latency_gt: u64,
    pub hazard_count: usize,
    pub tileable: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct HistoryPoint {
    pub step: usize,
    pub score: f64,
    pub verified: bool,
    pub accuracy: f64,
    pub volume: u64,
    pub worst_latency_gt: u64,
    pub component_count: usize,
}

#[derive(Debug, Clone)]
pub struct ParetoPoint {
    pub volume: u64,
    pub worst_latency_gt: u64,
    pub component_count: usize,
    pub resource_cost: u32,
    pub circuit: Circuit,
}

#[derive(Debug, Clone)]
pub struct OptimizeReport {
    pub initial_metrics: EvalMetrics,
    pub best_metrics: EvalMetrics,
    pub best_circuit: Circuit,
    pub evaluations: usize,
    pub accepted_moves: usize,
    pub pruned_blocks: usize,
    pub history: Vec<HistoryPoint>,
    pub pareto_front: Vec<ParetoPoint>,
}

/// O(1) per-block order-independent Zobrist hash contribution for incremental hill-climbing!
#[inline]
fn block_zobrist(pos: Pos, blk: &Block) -> u64 {
    if blk.is_air() {
        return 0;
    }
    let mut h = FastHasher::new();
    pos.hash(&mut h);
    blk.hash(&mut h);
    let mut z = h.finish().wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn circuit_hash(c: &Circuit) -> u64 {
    let mut z = 0u64;
    for (&p, b) in &c.blocks {
        z ^= block_zobrist(p, b);
    }
    z
}

/// Evaluate a candidate circuit on a smooth lexicographic + shaping fitness function.
/// - Unverified circuits score in `[0, 9999)` with smooth gradients (accuracy + analog closeness +
///   output sensitivity + wire-to-output proximity - DRC error penalty).
/// - Fully formally verified circuits jump into `[10000, ...)` where optimization cleanly minimizes
///   volume, latency, component count, resource cost, and glitches!
pub fn evaluate_candidate(
    circuit: &Circuit,
    vectors: &[TestVector],
    cfg: &OptimizeConfig,
) -> EvalMetrics {
    evaluate_candidate_mode(circuit, vectors, cfg, false)
}

fn evaluate_candidate_mode(
    circuit: &Circuit,
    vectors: &[TestVector],
    cfg: &OptimizeConfig,
    require_verified: bool,
) -> EvalMetrics {
    evaluate_candidate_ordered(circuit, vectors, cfg, require_verified, None)
}

/// Compute `(volume, block_count, component_count, resource_cost)` in ONE single pass over `circuit.blocks`!
#[inline]
fn fast_circuit_metrics(circuit: &Circuit) -> (u64, usize, usize, u32) {
    if circuit.blocks.is_empty() {
        return (0, 0, 0, 0);
    }
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut min_z = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    let mut max_z = i32::MIN;
    let mut block_count = 0usize;
    let mut component_count = 0usize;
    let mut resource_cost = 0u32;
    for (&p, b) in &circuit.blocks {
        if b.is_air() {
            continue;
        }
        block_count += 1;
        if !matches!(b, Block::Air | Block::Solid { .. } | Block::Custom { .. }) {
            component_count += 1;
        }
        resource_cost += b.resource_cost();
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        min_z = min_z.min(p.z);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
        max_z = max_z.max(p.z);
    }
    if block_count == 0 {
        return (0, 0, 0, 0);
    }
    let vol = ((max_x - min_x + 1) as u64)
        * ((max_y - min_y + 1) as u64)
        * ((max_z - min_z + 1) as u64);
    (vol, block_count, component_count, resource_cost)
}

fn evaluate_candidate_ordered(
    circuit: &Circuit,
    vectors: &[TestVector],
    cfg: &OptimizeConfig,
    require_verified: bool,
    killer_order: Option<&mut Vec<usize>>,
) -> EvalMetrics {
    evaluate_candidate_fast(circuit, vectors, None, cfg, require_verified, false, killer_order)
}

#[allow(clippy::too_many_arguments)]
fn evaluate_candidate_fast(
    circuit: &Circuit,
    vectors: &[TestVector],
    flat_vecs: Option<&FlatVectors>,
    cfg: &OptimizeConfig,
    require_verified: bool,
    drc_known_valid: bool,
    mut killer_order: Option<&mut Vec<usize>>,
) -> EvalMetrics {
    let single_ver = [circuit.version];
    let versions: &[MinecraftVersion] = if cfg.target_versions.is_empty() {
        &single_ver
    } else {
        &cfg.target_versions
    };

    let mut all_verified = true;
    let mut sum_acc = 0.0;
    let mut sum_mae = 0.0;
    let mut sum_sens = 0.0;
    let mut max_drc_errs = 0usize;
    let mut max_lat = 0u64;
    let mut avg_lat = 0.0;
    let mut unset_sum = 0usize;
    let mut burn_sum = 0u32;
    let mut combined_hz: Option<usize> = None;
    let want_hz = cfg.objective == Objective::GlitchFree;

    for (vi, &ver) in versions.iter().enumerate() {
        let ord = if vi == 0 { killer_order.as_deref_mut() } else { None };
        let ask_hz = want_hz && ver == circuit.version && combined_hz.is_none();
        let (r, hz_opt) = verify_truth_table_and_hazards_flat(
            circuit,
            ver,
            vectors,
            flat_vecs,
            cfg.settle_ticks,
            0,
            cfg.enforce_drc,
            drc_known_valid,
            0,
            require_verified,
            ord,
            ask_hz,
        );
        if ask_hz && hz_opt.is_some() {
            combined_hz = hz_opt;
        }
        all_verified &= r.verified;
        sum_acc += r.accuracy;
        sum_mae += r.analog_mae;
        sum_sens += r.sensitivity_score;
        max_drc_errs = max_drc_errs.max(r.drc.error_count);
        max_lat = max_lat.max(r.worst_latency_gt);
        avg_lat += r.avg_latency_gt;
        unset_sum += r.unsettled_count;
        burn_sum += r.burnout_count;
        if require_verified && !all_verified {
            break;
        }
    }

    let n_v = versions.len().max(1) as f64;
    let mean_acc = sum_acc / n_v;
    let mean_mae = sum_mae / n_v;
    let mean_sens = sum_sens / n_v;
    let mean_avg_lat = avg_lat / n_v;
    let drc_errors = max_drc_errs;

    // Fast exit for rejected candidates in `require_verified` mode (skip circuit metric scan!)
    if require_verified && !all_verified {
        return EvalMetrics {
            score: -5000.0,
            verified: false,
            accuracy: mean_acc,
            analog_mae: mean_mae,
            drc_errors,
            volume: 0,
            block_count: 0,
            component_count: 0,
            resource_cost: 0,
            worst_latency_gt: max_lat,
            hazard_count: 0,
            tileable: if cfg.tile_stride.is_some() { Some(false) } else { None },
        };
    }

    let (volume, block_count, component_count, resource_cost) = fast_circuit_metrics(circuit);

    let mut tileable = None;
    let mut tile_ok = true;
    if let Some(stride) = cfg.tile_stride {
        if all_verified {
            let tr = verify_tileable(circuit, stride, cfg.settle_ticks);
            tile_ok = tr.tileable;
            tileable = Some(tr.tileable);
        } else {
            tile_ok = false;
            tileable = Some(false);
        }
    }

    let mut hazard_count = 0usize;
    if all_verified && want_hz {
        hazard_count = match combined_hz {
            Some(hz) => hz,
            None => verify_hazards_count_only(circuit, circuit.version, cfg.settle_ticks, false),
        };
    }

    let fully_verified = all_verified && tile_ok;

    let score = if fully_verified {
        let metric_penalty = match cfg.objective {
            Objective::Volume => {
                (volume as f64) * 5.0
                    + (component_count as f64) * 1.5
                    + (max_lat as f64) * 0.5
                    + (block_count as f64) * 0.25
            }
            Objective::Latency => {
                (max_lat as f64) * 25.0
                    + mean_avg_lat * 4.0
                    + (volume as f64) * 0.6
                    + (component_count as f64) * 0.5
            }
            Objective::Components => {
                (component_count as f64) * 12.0
                    + (resource_cost as f64) * 2.0
                    + (volume as f64) * 0.5
                    + (block_count as f64) * 0.4
            }
            Objective::GlitchFree => {
                (hazard_count as f64) * 200.0
                    + (volume as f64) * 2.0
                    + (max_lat as f64) * 2.0
                    + (component_count as f64) * 1.0
            }
            Objective::SpawnProof => {
                let env = circuit.effective_environment();
                let sp = evaluate_spawn_proof(&circuit.blocks, circuit.version, &env);
                sp.scalar_cost * 25.0 + (volume as f64) * 1.5 + (max_lat as f64) * 2.0
            }
            Objective::MobFarm => {
                let env = circuit.effective_environment();
                let mf = evaluate_mob_farm(&circuit.blocks, circuit.version, &env);
                (mf.exterior_leak_cells as f64) * 400.0
                    + (volume as f64) * 1.0
                    - mf.estimated_spawns_per_hour * 0.25
            }
            Objective::Balanced => {
                (volume as f64) * 2.5
                    + (max_lat as f64) * 4.0
                    + (component_count as f64) * 2.5
                    + (resource_cost as f64) * 0.4
                    + (block_count as f64) * 0.2
            }
        };
        100_000.0 - metric_penalty
    } else if require_verified {
        -5000.0
    } else {
        let acc_pts = mean_acc * 5000.0;
        let max_domain = if circuit.outputs.iter().any(|p| p.kind == PortKind::Analog) {
            15.0
        } else {
            1.0
        };
        let analog_closeness = (1.0 - (mean_mae / max_domain).min(1.0)) * 1200.0;
        let sensitivity_bonus = mean_sens;
        let proximity_bonus = compute_proximity_shaping(circuit);

        let drc_pen = if cfg.enforce_drc {
            (drc_errors as f64) * 180.0
        } else {
            (drc_errors as f64) * 15.0
        };
        let unset_pen = (unset_sum as f64) * 250.0;
        let burnout_pen = (burn_sum as f64) * 400.0;
        let tile_pen = if cfg.tile_stride.is_some() && !tile_ok {
            150.0
        } else {
            0.0
        };
        let bloat_pen = (component_count as f64) * 1.2 + (block_count as f64) * 0.2;

        (acc_pts + analog_closeness + sensitivity_bonus + proximity_bonus
            - drc_pen
            - unset_pen
            - burnout_pen
            - tile_pen
            - bloat_pen)
            .clamp(-5000.0, 9990.0)
    };

    EvalMetrics {
        score,
        verified: fully_verified,
        accuracy: mean_acc,
        analog_mae: mean_mae,
        drc_errors,
        volume,
        block_count,
        component_count,
        resource_cost,
        worst_latency_gt: max_lat,
        hazard_count,
        tileable,
    }
}

/// Small tie-breaking gradient rewarding active components that bridge inputs toward outputs.
fn compute_proximity_shaping(circuit: &Circuit) -> f64 {
    if circuit.inputs.is_empty() || circuit.outputs.is_empty() {
        return 0.0;
    }
    let active: Vec<Pos> = circuit
        .blocks
        .iter()
        .filter_map(|(&p, b)| {
            if !circuit.is_port_pos(p)
                && matches!(
                    b,
                    Block::Dust { .. }
                        | Block::Torch { .. }
                        | Block::Repeater { .. }
                        | Block::Comparator { .. }
                        | Block::Target { .. }
                )
            {
                Some(p)
            } else {
                None
            }
        })
        .collect();
    if active.is_empty() {
        return 0.0;
    }
    let mut sum_inv = 0.0;
    for out in &circuit.outputs {
        let min_d = active
            .iter()
            .map(|&p| p.manhattan(out.pos))
            .min()
            .unwrap_or(20);
        sum_inv += 1.0 / (1.0 + min_d as f64);
    }
    (sum_inv / circuit.outputs.len() as f64) * 80.0
}

/// Determine editable bounding box (explicit or inferred around existing blocks + ports).
fn resolve_editable_bounds(circuit: &Circuit, explicit: Option<Bounds>) -> Bounds {
    if let Some(b) = explicit {
        return b;
    }
    if let Some(b) = circuit.bounds() {
        return b;
    }
    let mut min = Pos::new(0, 0, 0);
    let mut max = Pos::new(4, 2, 4);
    for p in circuit.inputs.iter().chain(circuit.outputs.iter()) {
        min.x = min.x.min(p.pos.x);
        min.y = min.y.min(p.pos.y - 1);
        min.z = min.z.min(p.pos.z);
        max.x = max.x.max(p.pos.x);
        max.y = max.y.max(p.pos.y + 1);
        max.z = max.z.max(p.pos.z);
    }
    Bounds::new(min, max)
}

/// Precompute protected positions (all ports + direct support blocks) ONCE per optimization run!
fn build_protected_set(circuit: &Circuit) -> FastSet<Pos> {
    let mut set = fast_set();
    for p in circuit.inputs.iter().chain(circuit.outputs.iter()) {
        set.insert(p.pos);
        set.insert(p.pos.offset(Dir::Down));
        if let Block::Lever { attached, .. } | Block::Button { attached, .. } = circuit.get(p.pos) {
            set.insert(p.pos.offset(*attached));
        }
    }
    set
}

#[inline(always)]
fn undo_set(circuit: &mut Circuit, undo: &mut Vec<(Pos, Option<Block>)>, pos: Pos, blk: Block) {
    let prev = if blk.is_air() {
        circuit.blocks.remove(&pos)
    } else {
        circuit.blocks.insert(pos, blk)
    };
    undo.push((pos, prev));
}

#[inline(always)]
fn undo_rollback(circuit: &mut Circuit, undo: &mut Vec<(Pos, Option<Block>)>) {
    while let Some((pos, prev)) = undo.pop() {
        match prev {
            Some(b) => {
                circuit.blocks.insert(pos, b);
            }
            None => {
                circuit.blocks.remove(&pos);
            }
        }
    }
}

/// Fast local support repair checking ONLY the positions touched in `undo` and their 6 neighbors (O(1)!).
fn repair_minor_support_local(
    circuit: &mut Circuit,
    protected: &FastSet<Pos>,
    bounds: Bounds,
    undo: &mut Vec<(Pos, Option<Block>)>,
) {
    let orig_len = undo.len();
    let mut stack_buf = [Pos::new(0, 0, 0); 64];
    let mut heap_buf: Vec<Pos> = Vec::new();
    let check_slice: &[Pos] = if orig_len <= 9 {
        let mut n = 0usize;
        for idx in 0..orig_len {
            let p = undo[idx].0;
            if !stack_buf[..n].contains(&p) {
                stack_buf[n] = p;
                n += 1;
            }
            for d in Dir::ALL {
                let np = p.offset(d);
                if !stack_buf[..n].contains(&np) {
                    stack_buf[n] = np;
                    n += 1;
                }
            }
        }
        &stack_buf[..n]
    } else {
        heap_buf.reserve(orig_len * 7);
        for idx in 0..orig_len {
            let p = undo[idx].0;
            heap_buf.push(p);
            for d in Dir::ALL {
                heap_buf.push(p.offset(d));
            }
        }
        heap_buf.sort_unstable();
        heap_buf.dedup();
        &heap_buf[..]
    };
    for &pos in check_slice {
        let needs_fix = match circuit.get(pos) {
            Block::Dust { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Rail { .. }
            | Block::PressurePlate { .. } => !circuit.get(pos.offset(Dir::Down)).has_sturdy_top(),
            Block::Torch { attached, .. } => {
                let sup = pos.offset(*attached);
                if *attached == Dir::Down {
                    !circuit.get(sup).has_sturdy_top()
                } else {
                    !circuit.get(sup).has_sturdy_face()
                }
            }
            _ => false,
        };
        if needs_fix {
            if protected.contains(&pos) {
                let below = pos.offset(Dir::Down);
                if bounds.contains(below) {
                    undo_set(circuit, undo, below, Block::solid());
                }
            } else {
                undo_set(circuit, undo, pos, Block::Air);
            }
        }
    }
}

/// In-place undo-logged adaptive mutation eliminating `Circuit::clone()` on rejected hill-climb steps!
const PC_PROTECTED: u8 = 1 << 0;
const PC_TWEAKABLE: u8 = 1 << 1;
const PC_DUST: u8 = 1 << 2;
const PC_ROUTE_NODE: u8 = 1 << 3;
const PC_REPEATER: u8 = 1 << 4;

fn rebuild_pos_cache(
    circuit: &Circuit,
    protected: &FastSet<Pos>,
    cache: &mut Vec<(Pos, u8)>,
) -> Option<Bounds> {
    cache.clear();
    let mut bmin = Pos::new(i32::MAX, i32::MAX, i32::MAX);
    let mut bmax = Pos::new(i32::MIN, i32::MIN, i32::MIN);
    for (&p, b) in &circuit.blocks {
        bmin.x = bmin.x.min(p.x);
        bmin.y = bmin.y.min(p.y);
        bmin.z = bmin.z.min(p.z);
        bmax.x = bmax.x.max(p.x);
        bmax.y = bmax.y.max(p.y);
        bmax.z = bmax.z.max(p.z);
        let mut tag = 0u8;
        if protected.contains(&p) {
            tag |= PC_PROTECTED;
        }
        match b {
            Block::Repeater { .. } => tag |= PC_TWEAKABLE | PC_ROUTE_NODE | PC_REPEATER,
            Block::Dust { .. } => tag |= PC_TWEAKABLE | PC_DUST | PC_ROUTE_NODE,
            Block::Torch { .. } => tag |= PC_TWEAKABLE | PC_ROUTE_NODE,
            Block::Comparator { .. }
            | Block::Solid { .. }
            | Block::Glass
            | Block::TopSlab
            | Block::Target { .. } => tag |= PC_TWEAKABLE,
            _ => {}
        }
        cache.push((p, tag));
    }
    if cache.is_empty() {
        None
    } else {
        Some(Bounds::new(bmin, bmax))
    }
}

fn mutate_circuit_inplace(
    circuit: &mut Circuit,
    protected: &FastSet<Pos>,
    bounds: Bounds,
    cfg: &OptimizeConfig,
    rng: &mut Rng,
    verified_mode: bool,
    op_tries: &mut [u32; 9],
    op_wins: &mut [u32; 9],
    undo: &mut Vec<(Pos, Option<Block>)>,
    scratch: &mut Vec<Pos>,
    pos_cache: Option<(&[(Pos, u8)], Option<Bounds>)>,
) -> usize {
    let op = if verified_mode {
        let total_t: f64 = op_tries.iter().map(|&t| t as f64).sum::<f64>().max(9.0);
        let priors = [1.4, 1.3, 1.1, 1.3, 1.5, 1.5, 1.2, 0.7, 0.5];
        if rng.chance(0.30) {
            let mut best_op = 0usize;
            let mut best_val = -1.0f64;
            for i in 0..9 {
                let t = op_tries[i].max(1) as f64;
                let w = op_wins[i] as f64;
                let ucb = (w / t) + 0.35 * (total_t.ln() / t).sqrt() + priors[i] * 0.15;
                if ucb > best_val {
                    best_val = ucb;
                    best_op = i;
                }
            }
            best_op
        } else {
            let roll = rng.gen_range(100);
            if roll < 22 { 0 }
            else if roll < 36 { 1 }
            else if roll < 48 { 2 }
            else if roll < 62 { 3 }
            else if roll < 75 { 4 }
            else if roll < 86 { 5 }
            else if roll < 94 { 6 }
            else if roll < 98 { 7 }
            else { 8 }
        }
    } else {
        let roll = rng.gen_range(100);
        if roll < 28 { 7 }
        else if roll < 44 { 4 }
        else if roll < 58 { 8 }
        else if roll < 74 { 1 }
        else if roll < 88 { 0 }
        else { 2 }
    };
    op_tries[op] = op_tries[op].saturating_add(1);

    scratch.clear();
    match op {
        0 => {
            // remove_random
            if let Some((pc, _)) = pos_cache {
                for &(p, tag) in pc {
                    if (tag & PC_PROTECTED) == 0 {
                        scratch.push(p);
                    }
                }
            } else {
                for &p in circuit.blocks.keys() {
                    if !protected.contains(&p) {
                        scratch.push(p);
                    }
                }
            }
            if !scratch.is_empty() {
                let target = scratch[rng.gen_range(scratch.len())];
                undo_set(circuit, undo, target, Block::Air);
            }
        }
        1 => {
            // tweak_existing
            if let Some((pc, _)) = pos_cache {
                for &(p, tag) in pc {
                    if (tag & (PC_PROTECTED | PC_TWEAKABLE)) == PC_TWEAKABLE {
                        scratch.push(p);
                    }
                }
            } else {
                for (&p, b) in &circuit.blocks {
                    if protected.contains(&p) {
                        continue;
                    }
                    if matches!(
                        b,
                        Block::Repeater { .. }
                            | Block::Comparator { .. }
                            | Block::Torch { .. }
                            | Block::Dust { .. }
                            | Block::Solid { .. }
                            | Block::Glass
                            | Block::TopSlab
                            | Block::Target { .. }
                    ) {
                        scratch.push(p);
                    }
                }
            }
            if !scratch.is_empty() {
                let pos = scratch[rng.gen_range(scratch.len())];
                let new_blk = match circuit.get(pos).clone() {
                    Block::Repeater { facing, delay, powered, locked } => {
                        if rng.chance(0.55) {
                            Block::Repeater {
                                facing: if rng.chance(0.5) { facing.rotate_cw() } else { facing.rotate_ccw() },
                                delay,
                                powered,
                                locked,
                            }
                        } else {
                            Block::Repeater { facing, delay: ((delay as usize % 4) + 1) as u8, powered, locked }
                        }
                    }
                    Block::Comparator { facing, mode, output } => {
                        if rng.chance(0.5) {
                            Block::Comparator { facing: facing.rotate_cw(), mode, output }
                        } else {
                            Block::Comparator {
                                facing,
                                mode: match mode {
                                    ComparatorMode::Compare => ComparatorMode::Subtract,
                                    ComparatorMode::Subtract => ComparatorMode::Compare,
                                },
                                output,
                            }
                        }
                    }
                    Block::Torch { attached, lit } => {
                        let dirs = [Dir::Down, Dir::North, Dir::East, Dir::South, Dir::West];
                        let next_att = dirs[rng.gen_range(dirs.len())];
                        if next_att != attached {
                            let sup = pos.offset(next_att);
                            let ok = if next_att == Dir::Down {
                                circuit.get(sup).has_sturdy_top()
                            } else {
                                circuit.get(sup).has_sturdy_face()
                            };
                            if ok { Block::Torch { attached: next_att, lit } } else { Block::Torch { attached, lit } }
                        } else {
                            Block::Torch { attached, lit }
                        }
                    }
                    Block::Dust { power, dot } => Block::Dust { power, dot: !dot },
                    Block::Solid { .. } => match rng.gen_range(3) {
                        0 => Block::Target { power: 0 },
                        1 => Block::Glass,
                        _ => Block::TopSlab,
                    },
                    Block::Target { .. } | Block::Glass | Block::TopSlab => Block::solid(),
                    other => other,
                };
                undo_set(circuit, undo, pos, new_blk);
            }
        }
        2 => {
            // swap_block_kind
            if let Some((pc, _)) = pos_cache {
                for &(p, tag) in pc {
                    if (tag & PC_PROTECTED) == 0 {
                        scratch.push(p);
                    }
                }
            } else {
                for &p in circuit.blocks.keys() {
                    if !protected.contains(&p) {
                        scratch.push(p);
                    }
                }
            }
            if !scratch.is_empty() {
                let pos = scratch[rng.gen_range(scratch.len())];
                let hdir = Dir::HORIZONTAL[rng.gen_range(4)];
                let below_ok = circuit.get(pos.offset(Dir::Down)).has_sturdy_top();
                let replacement = if below_ok {
                    match rng.gen_range(if cfg.allow_analog { 6 } else { 5 }) {
                        0 => Block::dust(),
                        1 => Block::solid(),
                        2 => Block::Repeater { facing: hdir, delay: 1, powered: false, locked: false },
                        3 => Block::Torch { attached: Dir::Down, lit: true },
                        4 => Block::Target { power: 0 },
                        _ => Block::Comparator { facing: hdir, mode: ComparatorMode::Subtract, output: 0 },
                    }
                } else {
                    match rng.gen_range(3) {
                        0 => Block::solid(),
                        1 => Block::Glass,
                        _ => Block::Air,
                    }
                };
                undo_set(circuit, undo, pos, replacement);
            }
        }
        3 => {
            // shrink_edge_block
            let cur_b_opt = match pos_cache {
                Some((_, b)) => b,
                None => circuit.bounds(),
            };
            if let Some(cur_b) = cur_b_opt {
                if let Some((pc, _)) = pos_cache {
                    for &(p, tag) in pc {
                        if (tag & PC_PROTECTED) == 0
                            && (p.x == cur_b.min.x
                                || p.x == cur_b.max.x
                                || p.y == cur_b.min.y
                                || p.y == cur_b.max.y
                                || p.z == cur_b.min.z
                                || p.z == cur_b.max.z)
                        {
                            scratch.push(p);
                        }
                    }
                } else {
                    for &p in circuit.blocks.keys() {
                        if !protected.contains(&p)
                            && (p.x == cur_b.min.x
                                || p.x == cur_b.max.x
                                || p.y == cur_b.min.y
                                || p.y == cur_b.max.y
                                || p.z == cur_b.min.z
                                || p.z == cur_b.max.z)
                        {
                            scratch.push(p);
                        }
                    }
                }
                if !scratch.is_empty() {
                    let p = scratch[rng.gen_range(scratch.len())];
                    if rng.chance(0.65) {
                        undo_set(circuit, undo, p, Block::Air);
                    } else {
                        let mut axes = [(0i32, 0i32, 0i32); 3];
                        let mut n_ax = 0usize;
                        if p.x == cur_b.min.x && cur_b.min.x < cur_b.max.x { axes[n_ax] = (1, 0, 0); n_ax += 1; }
                        else if p.x == cur_b.max.x && cur_b.min.x < cur_b.max.x { axes[n_ax] = (-1, 0, 0); n_ax += 1; }
                        if p.z == cur_b.min.z && cur_b.min.z < cur_b.max.z { axes[n_ax] = (0, 0, 1); n_ax += 1; }
                        else if p.z == cur_b.max.z && cur_b.min.z < cur_b.max.z { axes[n_ax] = (0, 0, -1); n_ax += 1; }
                        if p.y == cur_b.max.y && cur_b.max.y > cur_b.min.y + 1 { axes[n_ax] = (0, -1, 0); n_ax += 1; }
                        if n_ax > 0 {
                            let (dx, dy, dz) = axes[rng.gen_range(n_ax)];
                            let dst = p.add(dx, dy, dz);
                            if dst != p && bounds.contains(dst) && !protected.contains(&dst) && circuit.get(dst).is_air() {
                                let blk = circuit.get(p).clone();
                                if blk.support_dir() == Some(Dir::Down) {
                                    let below = dst.offset(Dir::Down);
                                    if circuit.get(below).is_air() && bounds.contains(below) && !protected.contains(&below) {
                                        undo_set(circuit, undo, below, Block::solid());
                                    }
                                }
                                undo_set(circuit, undo, p, Block::Air);
                                undo_set(circuit, undo, dst, blk);
                            }
                        }
                    }
                }
            }
        }
        4 if verified_mode => {
            // shortcut_wire_bend
            if let Some((pc, _)) = pos_cache {
                for &(p, tag) in pc {
                    if (tag & (PC_PROTECTED | PC_DUST)) == PC_DUST {
                        scratch.push(p);
                    }
                }
            } else {
                for (&p, b) in &circuit.blocks {
                    if matches!(b, Block::Dust { .. }) && !protected.contains(&p) {
                        scratch.push(p);
                    }
                }
            }
            if !scratch.is_empty() {
                let start = rng.gen_range(scratch.len());
                let pairs = [
                    (Dir::North, Dir::East),
                    (Dir::North, Dir::West),
                    (Dir::South, Dir::East),
                    (Dir::South, Dir::West),
                ];
                'bend: for off in 0..scratch.len().min(16) {
                    let corner = scratch[(start + off) % scratch.len()];
                    for (d1, d2) in pairs {
                        let p1 = corner.offset(d1);
                        let p2 = corner.offset(d2);
                        if matches!(circuit.get(p1), Block::Dust { .. }) && matches!(circuit.get(p2), Block::Dust { .. }) {
                            let diag = p1.offset(d2);
                            if bounds.contains(diag) && circuit.get(diag).is_air() && !protected.contains(&diag) {
                                let diag_below = diag.offset(Dir::Down);
                                if !circuit.get(diag_below).has_sturdy_top() && !protected.contains(&diag_below) {
                                    undo_set(circuit, undo, diag_below, Block::solid());
                                }
                                if circuit.get(diag_below).has_sturdy_top() {
                                    undo_set(circuit, undo, diag, Block::dust());
                                    undo_set(circuit, undo, corner, Block::Air);
                                    let c_below = corner.offset(Dir::Down);
                                    if matches!(circuit.get(c_below), Block::Solid { .. }) && !protected.contains(&c_below) {
                                        undo_set(circuit, undo, c_below, Block::Air);
                                    }
                                    break 'bend;
                                }
                            }
                        }
                    }
                }
            }
        }
        4 => {
            // route_wire_segment
            for p in circuit.inputs.iter().chain(circuit.outputs.iter()) {
                scratch.push(p.pos);
            }
            if let Some((pc, _)) = pos_cache {
                for &(p, tag) in pc {
                    if (tag & PC_ROUTE_NODE) != 0 {
                        scratch.push(p);
                    }
                }
            } else {
                for (&p, b) in &circuit.blocks {
                    if matches!(b, Block::Dust { .. } | Block::Torch { .. } | Block::Repeater { .. }) {
                        scratch.push(p);
                    }
                }
            }
            if scratch.len() >= 2 {
                let a = scratch[rng.gen_range(scratch.len())];
                let b = scratch[rng.gen_range(scratch.len())];
                if a != b {
                    let mut cur = a;
                    let steps = (a.manhattan(b) as usize).clamp(1, 5);
                    for _ in 0..steps {
                        let dx = b.x - cur.x;
                        let dz = b.z - cur.z;
                        cur = if dx.abs() >= dz.abs() && dx != 0 {
                            Pos::new(cur.x + dx.signum(), cur.y, cur.z)
                        } else if dz != 0 {
                            Pos::new(cur.x, cur.y, cur.z + dz.signum())
                        } else {
                            break;
                        };
                        if !bounds.contains(cur) || protected.contains(&cur) {
                            continue;
                        }
                        let below = cur.offset(Dir::Down);
                        if !circuit.get(below).has_sturdy_top() {
                            if bounds.contains(below) && !protected.contains(&below) {
                                undo_set(circuit, undo, below, Block::solid());
                            } else {
                                continue;
                            }
                        }
                        if circuit.get(cur).is_air() {
                            undo_set(circuit, undo, cur, Block::dust());
                        }
                    }
                }
            }
        }
        5 => {
            // compact_boundary_slice
            let bb_opt = match pos_cache {
                Some((_, b)) => b,
                None => circuit.bounds(),
            };
            if let Some(bb) = bb_opt {
                let faces = [
                    (0, bb.min.x, (1, 0, 0)),
                    (0, bb.max.x, (-1, 0, 0)),
                    (2, bb.min.z, (0, 0, 1)),
                    (2, bb.max.z, (0, 0, -1)),
                ];
                let (axis, coord, (dx, dy, dz)) = faces[rng.gen_range(faces.len())];
                let mut ok = true;
                if let Some((pc, _)) = pos_cache {
                    for &(p, tag) in pc {
                        let on_face = if axis == 0 { p.x == coord } else { p.z == coord };
                        if on_face {
                            if (tag & PC_PROTECTED) != 0 {
                                ok = false;
                                break;
                            }
                            scratch.push(p);
                        }
                    }
                } else {
                    for &p in circuit.blocks.keys() {
                        let on_face = if axis == 0 { p.x == coord } else { p.z == coord };
                        if on_face {
                            if protected.contains(&p) {
                                ok = false;
                                break;
                            }
                            scratch.push(p);
                        }
                    }
                }
                if ok && !scratch.is_empty() {
                    for &p in scratch.iter() {
                        let dst = p.add(dx, dy, dz);
                        if protected.contains(&dst) {
                            ok = false;
                            break;
                        }
                        let blk = circuit.get(p);
                        let existing = circuit.get(dst);
                        if !existing.is_air() && !matches!((blk, existing), (Block::Solid { .. }, Block::Solid { .. })) {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        let moved: Vec<(Pos, Block)> = scratch.iter().map(|&p| (p, circuit.get(p).clone())).collect();
                        for (p, _) in &moved {
                            undo_set(circuit, undo, *p, Block::Air);
                        }
                        for (p, blk) in moved {
                            let dst = p.add(dx, dy, dz);
                            if circuit.get(dst).is_air() {
                                undo_set(circuit, undo, dst, blk);
                            }
                        }
                    }
                }
            }
        }
        6 => {
            // tighten_repeater
            if let Some((pc, _)) = pos_cache {
                for &(p, tag) in pc {
                    if (tag & (PC_PROTECTED | PC_REPEATER)) == PC_REPEATER {
                        scratch.push(p);
                    }
                }
            } else {
                for (&p, b) in &circuit.blocks {
                    if matches!(b, Block::Repeater { .. }) && !protected.contains(&p) {
                        scratch.push(p);
                    }
                }
            }
            if !scratch.is_empty() {
                let pos = scratch[rng.gen_range(scratch.len())];
                if let Block::Repeater { facing, delay, powered, locked } = *circuit.get(pos) {
                    if delay > 1 && rng.chance(0.65) {
                        undo_set(circuit, undo, pos, Block::Repeater { facing, delay: delay - 1, powered, locked });
                    } else {
                        undo_set(circuit, undo, pos, Block::dust());
                    }
                }
            }
        }
        7 => {
            // place_supported
            let mut pick = None;
            for _ in 0..16 {
                let p = Pos::new(
                    rng.gen_i32(bounds.min.x, bounds.max.x),
                    rng.gen_i32(bounds.min.y, bounds.max.y),
                    rng.gen_i32(bounds.min.z, bounds.max.z),
                );
                if !protected.contains(&p) {
                    pick = Some(p);
                    break;
                }
            }
            if let Some(pos) = pick {
                let hdir = Dir::HORIZONTAL[rng.gen_range(4)];
                let choice = rng.gen_range(100);
                let blk = if choice < 34 {
                    Block::Dust { power: 0, dot: false }
                } else if choice < 52 {
                    Block::solid()
                } else if choice < 66 {
                    let attach = if rng.chance(0.5) { Dir::Down } else { hdir };
                    Block::Torch { attached: attach, lit: true }
                } else if choice < 80 {
                    Block::Repeater { facing: hdir, delay: (rng.gen_range(2) + 1) as u8, powered: false, locked: false }
                } else if choice < 90 && cfg.allow_analog {
                    Block::Comparator {
                        facing: hdir,
                        mode: if rng.chance(0.5) { ComparatorMode::Compare } else { ComparatorMode::Subtract },
                        output: 0,
                    }
                } else if choice < 95 {
                    Block::Target { power: 0 }
                } else if rng.chance(0.5) {
                    Block::Glass
                } else {
                    Block::TopSlab
                };
                let mut ok = true;
                match &blk {
                    Block::Dust { .. } | Block::Repeater { .. } | Block::Comparator { .. } => {
                        let below = pos.offset(Dir::Down);
                        if !get_block(&circuit.blocks, below).has_sturdy_top() {
                            if bounds.contains(below) && !protected.contains(&below) {
                                undo_set(circuit, undo, below, Block::solid());
                            } else {
                                ok = false;
                            }
                        }
                    }
                    Block::Torch { attached, .. } => {
                        let sup = pos.offset(*attached);
                        let sup_ok = if *attached == Dir::Down {
                            get_block(&circuit.blocks, sup).has_sturdy_top()
                        } else {
                            get_block(&circuit.blocks, sup).has_sturdy_face()
                        };
                        if !sup_ok {
                            if bounds.contains(sup) && !protected.contains(&sup) {
                                undo_set(circuit, undo, sup, Block::solid());
                            } else {
                                ok = false;
                            }
                        }
                    }
                    _ => {}
                }
                if ok {
                    undo_set(circuit, undo, pos, blk);
                }
            }
        }
        _ => {
            // insert_motif
            let mut pick = None;
            for _ in 0..16 {
                let p = Pos::new(
                    rng.gen_i32(bounds.min.x, bounds.max.x),
                    rng.gen_i32(bounds.min.y, bounds.max.y),
                    rng.gen_i32(bounds.min.z, bounds.max.z),
                );
                if !protected.contains(&p) {
                    pick = Some(p);
                    break;
                }
            }
            if let Some(pos) = pick {
                let dir = Dir::HORIZONTAL[rng.gen_range(4)];
                let tpos = pos.offset(dir);
                let back = pos.offset(dir.opposite());
                if bounds.contains(tpos) && !protected.contains(&tpos) {
                    undo_set(circuit, undo, pos, Block::solid());
                    undo_set(circuit, undo, tpos, Block::Torch { attached: dir.opposite(), lit: true });
                    if rng.chance(0.55)
                        && bounds.contains(back)
                        && !protected.contains(&back)
                        && circuit.get(back).is_air()
                    {
                        let below = back.offset(Dir::Down);
                        if circuit.get(below).has_sturdy_top() || (bounds.contains(below) && !protected.contains(&below)) {
                            if !circuit.get(below).has_sturdy_top() {
                                undo_set(circuit, undo, below, Block::solid());
                            }
                            undo_set(circuit, undo, back, Block::dust());
                        }
                    }
                } else {
                    let up = pos.offset(Dir::Up);
                    if bounds.contains(up) && !protected.contains(&up) {
                        undo_set(circuit, undo, pos, Block::solid());
                        undo_set(circuit, undo, up, Block::Torch { attached: Dir::Down, lit: true });
                    }
                }
            }
        }
    }

    if cfg.enforce_drc && !undo.is_empty() {
        repair_minor_support_local(circuit, protected, bounds, undo);
    }
    op
}

/// Protect ports AND the structural support directly beneath any port!
fn is_protected_pos(circuit: &Circuit, pos: Pos) -> bool {
    if circuit.is_port_pos(pos) {
        return true;
    }
    for p in circuit.inputs.iter().chain(circuit.outputs.iter()) {
        if pos == p.pos.offset(Dir::Down) {
            return true;
        }
        // Protect wall-attached input lever/button support block
        if let Block::Lever { attached, .. } | Block::Button { attached, .. } = circuit.get(p.pos) {
            if pos == p.pos.offset(*attached) {
                return true;
            }
        }
    }
    false
}

/// Apply one smart Minecraft-aware structural mutation to `circuit`!
pub fn mutate_circuit(
    circuit: &Circuit,
    bounds: Bounds,
    cfg: &OptimizeConfig,
    rng: &mut Rng,
    verified_mode: bool,
) -> Circuit {
    let mut op_tries = [1u32; 9];
    let mut op_wins = [0u32; 9];
    let (next, _) = mutate_circuit_adaptive(circuit, bounds, cfg, rng, verified_mode, &mut op_tries, &mut op_wins);
    next
}

/// Adaptive UCB1-weighted structural mutation engine with L-bend wire shortcuts,
/// atomic boundary-face inward shift compaction, and targeted repeater tightening!
fn mutate_circuit_adaptive(
    circuit: &Circuit,
    bounds: Bounds,
    cfg: &OptimizeConfig,
    rng: &mut Rng,
    verified_mode: bool,
    op_tries: &mut [u32; 9],
    op_wins: &mut [u32; 9],
) -> (Circuit, usize) {
    let mut next = circuit.clone();

    let op = if verified_mode {
        // 9 operators in verified compaction mode (UCB1 / adaptive exploration with strong compaction priors)
        let total_t: f64 = op_tries.iter().map(|&t| t as f64).sum::<f64>().max(9.0);
        let priors = [1.4, 1.3, 1.1, 1.3, 1.5, 1.5, 1.2, 0.7, 0.5];
        if rng.chance(0.30) {
            // Pick highest UCB1 operator
            let mut best_op = 0usize;
            let mut best_val = -1.0f64;
            for i in 0..9 {
                let t = op_tries[i].max(1) as f64;
                let w = op_wins[i] as f64;
                let ucb = (w / t) + 0.35 * (total_t.ln() / t).sqrt() + priors[i] * 0.15;
                if ucb > best_val {
                    best_val = ucb;
                    best_op = i;
                }
            }
            best_op
        } else {
            let roll = rng.gen_range(100);
            if roll < 22 { 0 }       // remove_random
            else if roll < 36 { 1 }  // tweak_existing
            else if roll < 48 { 2 }  // swap_block_kind
            else if roll < 62 { 3 }  // shrink_edge_block
            else if roll < 75 { 4 }  // shortcut_wire_bend (NEW!)
            else if roll < 86 { 5 }  // compact_boundary_slice (NEW!)
            else if roll < 94 { 6 }  // tighten_repeater (NEW!)
            else if roll < 98 { 7 }  // place_supported
            else { 8 }               // insert_motif
        }
    } else {
        let roll = rng.gen_range(100);
        if roll < 28 { 7 }
        else if roll < 44 { 4 }
        else if roll < 58 { 8 }
        else if roll < 74 { 1 }
        else if roll < 88 { 0 }
        else { 2 }
    };
    op_tries[op] = op_tries[op].saturating_add(1);

    match op {
        0 => mutate_remove_random(&mut next, rng),
        1 => mutate_tweak_existing(&mut next, cfg, rng),
        2 => mutate_swap_block_kind(&mut next, cfg, rng),
        3 => mutate_shrink_edge_block(&mut next, bounds, rng),
        4 => {
            if verified_mode {
                mutate_shortcut_wire_bend(&mut next, bounds, rng);
            } else {
                mutate_route_wire_segment(&mut next, bounds, rng);
            }
        }
        5 => mutate_compact_boundary_slice(&mut next, rng),
        6 => mutate_tighten_repeater(&mut next, rng),
        7 => mutate_place_supported(&mut next, bounds, cfg, rng),
        _ => mutate_insert_motif(&mut next, bounds, rng),
    }

    if cfg.enforce_drc {
        repair_minor_support(&mut next, bounds);
    }

    (next, op)
}

/// Structure-preserving L-bend & U-detour wire shortcutting (eliminates outer detour dust + floor!).
fn mutate_shortcut_wire_bend(circuit: &mut Circuit, bounds: Bounds, rng: &mut Rng) {
    let dust_pos: Vec<Pos> = circuit
        .blocks
        .iter()
        .filter_map(|(&p, b)| {
            (matches!(b, Block::Dust { .. }) && !is_protected_pos(circuit, p)).then_some(p)
        })
        .collect();
    if dust_pos.is_empty() {
        return;
    }
    let start = rng.gen_range(dust_pos.len());
    for off in 0..dust_pos.len().min(16) {
        let corner = dust_pos[(start + off) % dust_pos.len()];
        let pairs = [
            (Dir::North, Dir::East),
            (Dir::North, Dir::West),
            (Dir::South, Dir::East),
            (Dir::South, Dir::West),
        ];
        for (d1, d2) in pairs {
            let p1 = corner.offset(d1);
            let p2 = corner.offset(d2);
            if matches!(circuit.get(p1), Block::Dust { .. }) && matches!(circuit.get(p2), Block::Dust { .. }) {
                let diag = p1.offset(d2);
                if bounds.contains(diag) && circuit.get(diag).is_air() && !is_protected_pos(circuit, diag) {
                    let diag_below = diag.offset(Dir::Down);
                    if !circuit.get(diag_below).has_sturdy_top() && !is_protected_pos(circuit, diag_below) {
                        circuit.set(diag_below, Block::solid());
                    }
                    if circuit.get(diag_below).has_sturdy_top() {
                        circuit.set(diag, Block::dust());
                        circuit.set(corner, Block::Air);
                        let c_below = corner.offset(Dir::Down);
                        if matches!(circuit.get(c_below), Block::Solid { .. }) && !is_protected_pos(circuit, c_below) {
                            circuit.set(c_below, Block::Air);
                        }
                        return;
                    }
                }
            }
        }
    }
}

/// Atomic boundary-face inward shift compaction: shifts all movable blocks on a non-port outer face
/// (`min_x`, `max_x`, `min_z`, `max_z`) 1 block inward to genuinely shrink bounding-box volume!
fn mutate_compact_boundary_slice(circuit: &mut Circuit, rng: &mut Rng) {
    let Some(bb) = circuit.bounds() else {
        return;
    };
    let faces = [
        (0, bb.min.x, (1, 0, 0)),
        (0, bb.max.x, (-1, 0, 0)),
        (2, bb.min.z, (0, 0, 1)),
        (2, bb.max.z, (0, 0, -1)),
    ];
    let pick = rng.gen_range(faces.len());
    let (axis, coord, (dx, dy, dz)) = faces[pick];
    let slice: Vec<(Pos, Block)> = circuit
        .blocks
        .iter()
        .filter_map(|(&p, b)| {
            let on_face = if axis == 0 { p.x == coord } else { p.z == coord };
            on_face.then(|| (p, b.clone()))
        })
        .collect();
    if slice.is_empty() || slice.iter().any(|(p, _)| is_protected_pos(circuit, *p)) {
        return;
    }
    // Check if every shifted destination is either Air or a non-port Solid support that can be merged
    for (p, blk) in &slice {
        let dst = p.add(dx, dy, dz);
        if is_protected_pos(circuit, dst) {
            return;
        }
        let existing = circuit.get(dst);
        if !existing.is_air() && !matches!((blk, existing), (Block::Solid { .. }, Block::Solid { .. })) {
            return;
        }
    }
    for (p, _) in &slice {
        circuit.blocks.remove(p);
    }
    for (p, blk) in slice {
        let dst = p.add(dx, dy, dz);
        if circuit.get(dst).is_air() {
            circuit.set(dst, blk);
        }
    }
}

/// Targeted repeater latency reduction (shrink delay or collapse redundant Repeater -> Dust).
fn mutate_tighten_repeater(circuit: &mut Circuit, rng: &mut Rng) {
    let reps: Vec<(Pos, Dir, u8, bool, bool)> = circuit
        .blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Repeater { facing, delay, powered, locked } if !is_protected_pos(circuit, p) => {
                Some((p, *facing, *delay, *powered, *locked))
            }
            _ => None,
        })
        .collect();
    if reps.is_empty() {
        return;
    }
    let (pos, facing, delay, powered, locked) = reps[rng.gen_range(reps.len())];
    if delay > 1 && rng.chance(0.65) {
        circuit.set(pos, Block::Repeater { facing, delay: delay - 1, powered, locked });
    } else {
        circuit.set(pos, Block::dust());
    }
}

fn random_editable_pos(circuit: &Circuit, bounds: Bounds, rng: &mut Rng) -> Option<Pos> {
    for _ in 0..16 {
        let p = Pos::new(
            rng.gen_i32(bounds.min.x, bounds.max.x),
            rng.gen_i32(bounds.min.y, bounds.max.y),
            rng.gen_i32(bounds.min.z, bounds.max.z),
        );
        if !is_protected_pos(circuit, p) {
            return Some(p);
        }
    }
    None
}

fn mutate_place_supported(
    circuit: &mut Circuit,
    bounds: Bounds,
    cfg: &OptimizeConfig,
    rng: &mut Rng,
) {
    let Some(pos) = random_editable_pos(circuit, bounds, rng) else {
        return;
    };
    let hdir = Dir::HORIZONTAL[rng.gen_range(4)];

    let choice = rng.gen_range(100);
    let blk = if choice < 34 {
        Block::Dust { power: 0, dot: false }
    } else if choice < 52 {
        Block::solid()
    } else if choice < 66 {
        let attach = if rng.chance(0.5) { Dir::Down } else { hdir };
        Block::Torch {
            attached: attach,
            lit: true,
        }
    } else if choice < 80 {
        Block::Repeater {
            facing: hdir,
            delay: (rng.gen_range(2) + 1) as u8, // favor fast 1..2 RT
            powered: false,
            locked: false,
        }
    } else if choice < 90 && cfg.allow_analog {
        Block::Comparator {
            facing: hdir,
            mode: if rng.chance(0.5) {
                ComparatorMode::Compare
            } else {
                ComparatorMode::Subtract
            },
            output: 0,
        }
    } else if choice < 95 {
        Block::Target { power: 0 }
    } else {
        if rng.chance(0.5) {
            Block::Glass
        } else {
            Block::TopSlab
        }
    };

    // Ensure support block exists automatically!
    match &blk {
        Block::Dust { .. } | Block::Repeater { .. } | Block::Comparator { .. } => {
            let below = pos.offset(Dir::Down);
            if !get_block(&circuit.blocks, below).has_sturdy_top() {
                if bounds.contains(below) && !is_protected_pos(circuit, below) {
                    circuit.set(below, Block::solid());
                } else {
                    return;
                }
            }
        }
        Block::Torch { attached, .. } => {
            let sup = pos.offset(*attached);
            let ok = if *attached == Dir::Down {
                get_block(&circuit.blocks, sup).has_sturdy_top()
            } else {
                get_block(&circuit.blocks, sup).has_sturdy_face()
            };
            if !ok {
                if bounds.contains(sup) && !is_protected_pos(circuit, sup) {
                    circuit.set(sup, Block::solid());
                } else {
                    return;
                }
            }
        }
        _ => {}
    }

    circuit.set(pos, blk);
}

fn mutate_remove_random(circuit: &mut Circuit, rng: &mut Rng) {
    let removable: Vec<Pos> = circuit
        .blocks
        .keys()
        .copied()
        .filter(|&p| !is_protected_pos(circuit, p))
        .collect();
    if removable.is_empty() {
        return;
    }
    let target = removable[rng.gen_range(removable.len())];
    circuit.set(target, Block::Air);
}

fn mutate_tweak_existing(circuit: &mut Circuit, _cfg: &OptimizeConfig, rng: &mut Rng) {
    let candidates: Vec<Pos> = circuit
        .blocks
        .iter()
        .filter_map(|(&p, b)| {
            if is_protected_pos(circuit, p) {
                return None;
            }
            match b {
                Block::Repeater { .. }
                | Block::Comparator { .. }
                | Block::Torch { .. }
                | Block::Dust { .. }
                | Block::Solid { .. }
                | Block::Glass
                | Block::TopSlab
                | Block::Target { .. } => Some(p),
                _ => None,
            }
        })
        .collect();

    if candidates.is_empty() {
        return;
    }
    let pos = candidates[rng.gen_range(candidates.len())];
    let cur = circuit.get(pos).clone();
    let new_blk = match cur {
        Block::Repeater {
            facing,
            delay,
            powered,
            locked,
        } => {
            if rng.chance(0.55) {
                Block::Repeater {
                    facing: if rng.chance(0.5) {
                        facing.rotate_cw()
                    } else {
                        facing.rotate_ccw()
                    },
                    delay,
                    powered,
                    locked,
                }
            } else {
                let nd = ((delay as usize % 4) + 1) as u8;
                Block::Repeater {
                    facing,
                    delay: nd,
                    powered,
                    locked,
                }
            }
        }
        Block::Comparator {
            facing,
            mode,
            output,
        } => {
            if rng.chance(0.5) {
                Block::Comparator {
                    facing: facing.rotate_cw(),
                    mode,
                    output,
                }
            } else {
                Block::Comparator {
                    facing,
                    mode: match mode {
                        ComparatorMode::Compare => ComparatorMode::Subtract,
                        ComparatorMode::Subtract => ComparatorMode::Compare,
                    },
                    output,
                }
            }
        }
        Block::Torch { attached, lit } => {
            let dirs = [Dir::Down, Dir::North, Dir::East, Dir::South, Dir::West];
            let next_att = dirs[rng.gen_range(dirs.len())];
            if next_att != attached {
                let sup = pos.offset(next_att);
                let ok = if next_att == Dir::Down {
                    circuit.get(sup).has_sturdy_top()
                } else {
                    circuit.get(sup).has_sturdy_face()
                };
                if ok {
                    Block::Torch {
                        attached: next_att,
                        lit,
                    }
                } else {
                    Block::Torch { attached, lit }
                }
            } else {
                Block::Torch { attached, lit }
            }
        }
        Block::Dust { power, dot } => Block::Dust { power, dot: !dot },
        Block::Solid { .. } => match rng.gen_range(3) {
            0 => Block::Target { power: 0 },
            1 => Block::Glass,
            _ => Block::TopSlab,
        },
        Block::Target { .. } | Block::Glass | Block::TopSlab => Block::solid(),
        other => other,
    };
    circuit.set(pos, new_blk);
}

fn mutate_swap_block_kind(circuit: &mut Circuit, cfg: &OptimizeConfig, rng: &mut Rng) {
    let existing: Vec<Pos> = circuit
        .blocks
        .keys()
        .copied()
        .filter(|&p| !is_protected_pos(circuit, p))
        .collect();
    if existing.is_empty() {
        return;
    }
    let pos = existing[rng.gen_range(existing.len())];
    let hdir = Dir::HORIZONTAL[rng.gen_range(4)];
    let below_ok = circuit.get(pos.offset(Dir::Down)).has_sturdy_top();
    let replacement = if below_ok {
        match rng.gen_range(if cfg.allow_analog { 6 } else { 5 }) {
            0 => Block::dust(),
            1 => Block::solid(),
            2 => Block::Repeater {
                facing: hdir,
                delay: 1,
                powered: false,
                locked: false,
            },
            3 => Block::Torch {
                attached: Dir::Down,
                lit: true,
            },
            4 => Block::Target { power: 0 },
            _ => Block::Comparator {
                facing: hdir,
                mode: ComparatorMode::Subtract,
                output: 0,
            },
        }
    } else {
        match rng.gen_range(3) {
            0 => Block::solid(),
            1 => Block::Glass,
            _ => Block::Air,
        }
    };
    circuit.set(pos, replacement);
}

/// Remove or pull inward a block sitting on the outer boundary of the bounding box (shrinks volume!).
fn mutate_shrink_edge_block(circuit: &mut Circuit, bounds: Bounds, rng: &mut Rng) {
    let Some(cur_b) = circuit.bounds() else {
        return;
    };
    let edge_blocks: Vec<Pos> = circuit
        .blocks
        .keys()
        .copied()
        .filter(|&p| {
            !is_protected_pos(circuit, p)
                && (p.x == cur_b.min.x
                    || p.x == cur_b.max.x
                    || p.y == cur_b.min.y
                    || p.y == cur_b.max.y
                    || p.z == cur_b.min.z
                    || p.z == cur_b.max.z)
        })
        .collect();
    if edge_blocks.is_empty() {
        return;
    }
    let p = edge_blocks[rng.gen_range(edge_blocks.len())];
    if rng.chance(0.65) {
        // Delete outer block
        circuit.set(p, Block::Air);
    } else {
        // Move 1 step inward along a single boundary axis (preserving orthogonal wire alignment + Y compaction!)
        let mut axes: Vec<(i32, i32, i32)> = Vec::with_capacity(3);
        if p.x == cur_b.min.x && cur_b.min.x < cur_b.max.x {
            axes.push((1, 0, 0));
        } else if p.x == cur_b.max.x && cur_b.min.x < cur_b.max.x {
            axes.push((-1, 0, 0));
        }
        if p.z == cur_b.min.z && cur_b.min.z < cur_b.max.z {
            axes.push((0, 0, 1));
        } else if p.z == cur_b.max.z && cur_b.min.z < cur_b.max.z {
            axes.push((0, 0, -1));
        }
        if p.y == cur_b.max.y && cur_b.max.y > cur_b.min.y + 1 {
            axes.push((0, -1, 0));
        }
        if axes.is_empty() {
            return;
        }
        let (dx, dy, dz) = axes[rng.gen_range(axes.len())];
        let dst = p.add(dx, dy, dz);
        if dst != p && bounds.contains(dst) && !is_protected_pos(circuit, dst) && circuit.get(dst).is_air() {
            let blk = circuit.get(p).clone();
            if blk.support_dir() == Some(Dir::Down) {
                let below = dst.offset(Dir::Down);
                if circuit.get(below).is_air() && bounds.contains(below) && !is_protected_pos(circuit, below) {
                    circuit.set(below, Block::solid());
                }
            }
            circuit.set(p, Block::Air);
            circuit.set(dst, blk);
        }
    }
}

/// Atomic motif insertion: inverter `[Dust + Solid + WallTorch]`, `[Solid + WallTorch]`, or `[Solid + TopTorch]`.
fn mutate_insert_motif(circuit: &mut Circuit, bounds: Bounds, rng: &mut Rng) {
    let Some(pos) = random_editable_pos(circuit, bounds, rng) else {
        return;
    };
    let dir = Dir::HORIZONTAL[rng.gen_range(4)];
    let tpos = pos.offset(dir);
    let back = pos.offset(dir.opposite());
    if bounds.contains(tpos) && !is_protected_pos(circuit, tpos) {
        // Wall-torch inverter motif: Solid at `pos`, WallTorch at `pos + dir` attached back to `pos`,
        // and optionally supported Dust at `pos - dir` feeding straight into the Solid block!
        circuit.set(pos, Block::solid());
        circuit.set(
            tpos,
            Block::Torch {
                attached: dir.opposite(),
                lit: true,
            },
        );
        if rng.chance(0.55)
            && bounds.contains(back)
            && !is_protected_pos(circuit, back)
            && circuit.get(back).is_air()
        {
            let below = back.offset(Dir::Down);
            if circuit.get(below).has_sturdy_top() || (bounds.contains(below) && !is_protected_pos(circuit, below)) {
                if !circuit.get(below).has_sturdy_top() {
                    circuit.set(below, Block::solid());
                }
                circuit.set(back, Block::dust());
            }
        }
    } else {
        let up = pos.offset(Dir::Up);
        if bounds.contains(up) && !is_protected_pos(circuit, up) {
            circuit.set(pos, Block::solid());
            circuit.set(
                up,
                Block::Torch {
                    attached: Dir::Down,
                    lit: true,
                },
            );
        }
    }
}

/// Atomic wire-routing mutation: lays a short supported dust segment between two random anchors/ports!
fn mutate_route_wire_segment(circuit: &mut Circuit, bounds: Bounds, rng: &mut Rng) {
    let mut anchors: Vec<Pos> = circuit
        .inputs
        .iter()
        .chain(circuit.outputs.iter())
        .map(|p| p.pos)
        .collect();
    for (&p, b) in &circuit.blocks {
        if matches!(b, Block::Dust { .. } | Block::Torch { .. } | Block::Repeater { .. }) {
            anchors.push(p);
        }
    }
    if anchors.len() < 2 {
        return;
    }
    let a = anchors[rng.gen_range(anchors.len())];
    let b = anchors[rng.gen_range(anchors.len())];
    if a == b {
        return;
    }

    let mut cur = a;
    let steps = (a.manhattan(b) as usize).clamp(1, 5);
    for _ in 0..steps {
        let dx = b.x - cur.x;
        let dz = b.z - cur.z;
        let step_pos = if dx.abs() >= dz.abs() && dx != 0 {
            Pos::new(cur.x + dx.signum(), cur.y, cur.z)
        } else if dz != 0 {
            Pos::new(cur.x, cur.y, cur.z + dz.signum())
        } else {
            break;
        };
        cur = step_pos;
        if !bounds.contains(cur) || is_protected_pos(circuit, cur) {
            continue;
        }
        let below = cur.offset(Dir::Down);
        if !circuit.get(below).has_sturdy_top() {
            if bounds.contains(below) && !is_protected_pos(circuit, below) {
                circuit.set(below, Block::solid());
            } else {
                continue;
            }
        }
        if circuit.get(cur).is_air() {
            circuit.set(cur, Block::dust());
        }
    }
}

/// Automatically cleans up floating components caused by a support removal so DRC stays clean!
fn repair_minor_support(circuit: &mut Circuit, bounds: Bounds) {
    let bad_positions: Vec<Pos> = {
        let drc = run_drc(circuit);
        drc.issues
            .into_iter()
            .filter(|i| matches!(i.code, "UNSUPPORTED_TOP" | "UNSUPPORTED_TORCH"))
            .map(|i| i.pos)
            .collect()
    };
    for pos in bad_positions {
        if is_protected_pos(circuit, pos) {
            // Re-add missing support below a protected port
            let below = pos.offset(Dir::Down);
            if bounds.contains(below) {
                circuit.set(below, Block::solid());
            }
        } else {
            // Remove floating component
            circuit.set(pos, Block::Air);
        }
    }
}

/// Deterministic Greedy Pruning & Delay-Minimization Pass!
/// Removes every redundant non-port block (dust, solid, floor, extra diodes) AND minimizes
/// repeater delays while strictly preserving 100% formal verification & DRC!
pub fn prune_and_simplify(
    circuit: &Circuit,
    vectors: &[TestVector],
    cfg: &OptimizeConfig,
) -> (Circuit, usize) {
    let init_eval = evaluate_candidate_mode(circuit, vectors, cfg, true);
    let (best, _ev, count, _evals) = prune_and_simplify_with_eval(circuit, init_eval, vectors, cfg);
    (best, count)
}

fn prune_and_simplify_with_eval(
    circuit: &Circuit,
    initial_eval: EvalMetrics,
    vectors: &[TestVector],
    cfg: &OptimizeConfig,
) -> (Circuit, EvalMetrics, usize, usize) {
    let mut best = circuit.clone();
    let mut best_eval = initial_eval;
    if !best_eval.verified {
        return (best, best_eval, 0, 0);
    }
    let protected_set = build_protected_set(&best);
    let flat_vecs = FlatVectors::from_circuit_vectors(&best, vectors);
    let fv_ref = flat_vecs.as_ref();
    let mut killer_order: Vec<usize> = (0..vectors.len()).collect();
    let mut pruned_count = 0usize;
    let mut evals_used = 0usize;

    // Pre-pass: Batch-remove isolated dead Solid blocks (no non-solid orthogonal neighbor and no
    // lower-diagonal Dust that could be cut) in 1 self-verifying eval instead of 30-60 individual evals!
    {
        let dead_solids: Vec<Pos> = best
            .blocks
            .iter()
            .filter_map(|(&p, b)| {
                if !matches!(b, Block::Solid { .. }) || protected_set.contains(&p) {
                    return None;
                }
                for d in Dir::ALL {
                    if let Some(nb) = best.blocks.get(&p.offset(d)) {
                        if !matches!(nb, Block::Air | Block::Solid { .. }) {
                            return None;
                        }
                    }
                }
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if matches!(best.blocks.get(&p.add(dx, -1, dz)), Some(Block::Dust { .. })) {
                        return None;
                    }
                }
                Some(p)
            })
            .collect();
        if !dead_solids.is_empty() {
            let mut saved: Vec<(Pos, Block)> = Vec::with_capacity(dead_solids.len());
            for pos in dead_solids {
                if let Some(old) = best.blocks.remove(&pos) {
                    saved.push((pos, old));
                }
            }
            let ev = evaluate_candidate_fast(&best, vectors, fv_ref, cfg, true, false, Some(&mut killer_order));
            evals_used += 1;
            if ev.verified && ev.score >= best_eval.score {
                best_eval = ev;
                pruned_count += saved.len();
            } else {
                for (pos, old) in saved {
                    best.blocks.insert(pos, old);
                }
            }
        }
    }

    // Pass 0: Fast Delta-Debugging / Coarse-Batch Pruner for large builds (> 64 non-port blocks)!
    {
        let mut granularity = 2usize;
        loop {
            let mut candidates: Vec<Pos> = best
                .blocks
                .keys()
                .copied()
                .filter(|p| !protected_set.contains(p))
                .collect();
            if candidates.len() <= 64 {
                break;
            }
            candidates.sort();
            let chunk_size = (candidates.len() + granularity - 1) / granularity;
            if chunk_size <= 8 {
                break;
            }
            let mut removed_batch = false;
            for chunk in candidates.chunks(chunk_size) {
                let mut saved: Vec<(Pos, Block)> = Vec::with_capacity(chunk.len());
                for &pos in chunk {
                    if let Some(old) = best.blocks.remove(&pos) {
                        saved.push((pos, old));
                    }
                }
                let ev = evaluate_candidate_fast(&best, vectors, fv_ref, cfg, true, false, Some(&mut killer_order));
                evals_used += 1;
                if ev.verified && ev.score >= best_eval.score {
                    best_eval = ev;
                    pruned_count += saved.len();
                    removed_batch = true;
                } else {
                    for (pos, old) in saved {
                        best.blocks.insert(pos, old);
                    }
                }
            }
            if !removed_batch {
                if granularity >= 64 {
                    break;
                }
                granularity = (granularity * 2).min(64);
            } else {
                granularity = (granularity / 2).max(2);
            }
        }
    }

    // Pass 1: Iteratively remove redundant blocks in-place (zero per-trial Circuit clones!)
    // Cache positions whose removal failed and only invalidate nearby blocks (Manhattan <= 4) when a block is removed!
    let mut failed_prune: FastSet<Pos> = fast_set();
    let mut candidates: Vec<(Pos, bool)> = Vec::with_capacity(best.blocks.len());
    loop {
        let mut removed_any = false;
        let b = best.bounds();
        candidates.clear();
        for (&p, blk) in &best.blocks {
            if !protected_set.contains(&p) && !failed_prune.contains(&p) {
                candidates.push((p, matches!(blk, Block::Solid { .. })));
            }
        }

        if let Some(bb) = b {
            candidates.sort_unstable_by_key(|&(p, is_solid)| {
                let on_edge = p.x == bb.min.x
                    || p.x == bb.max.x
                    || p.y == bb.min.y
                    || p.y == bb.max.y
                    || p.z == bb.min.z
                    || p.z == bb.max.z;
                (!on_edge, is_solid, p)
            });
        }

        let single_ver_arr = [best.version];
        let check_vers: &[MinecraftVersion] = if cfg.target_versions.is_empty() {
            &single_ver_arr
        } else {
            &cfg.target_versions
        };
        for ci in 0..candidates.len() {
            let pos = candidates[ci].0;
            // Fast O(1) DRC pre-filter: skip removing blocks directly supporting a top- or wall-mounted component!
            if cfg.enforce_drc {
                let above = best.get(pos.offset(Dir::Up));
                if matches!(
                    above,
                    Block::Dust { .. }
                        | Block::Repeater { .. }
                        | Block::Comparator { .. }
                        | Block::Torch { attached: Dir::Down, .. }
                        | Block::Lever { attached: Dir::Down, .. }
                        | Block::Button { attached: Dir::Down, .. }
                        | Block::Rail { .. }
                        | Block::PressurePlate { .. }
                ) || Dir::HORIZONTAL.iter().any(|&d| match best.get(pos.offset(d)) {
                    Block::Torch { attached, .. }
                    | Block::Lever { attached, .. }
                    | Block::Button { attached, .. } => *attached == d.opposite(),
                    _ => false,
                }) {
                    failed_prune.insert(pos);
                    continue;
                }
            }
            let Some(old) = best.blocks.remove(&pos) else {
                continue;
            };
            let local_drc_bad = cfg.enforce_drc
                && best_eval.drc_errors == 0
                && check_vers.iter().any(|&v| has_drc_error_local(&best, v, &[pos]));
            if local_drc_bad {
                best.blocks.insert(pos, old);
                failed_prune.insert(pos);
                continue;
            }
            let drc_ok_hint = cfg.enforce_drc && best_eval.drc_errors == 0;
            let ev = evaluate_candidate_fast(&best, vectors, fv_ref, cfg, true, drc_ok_hint, Some(&mut killer_order));
            evals_used += 1;
            if ev.verified && ev.score >= best_eval.score {
                best_eval = ev;
                pruned_count += 1;
                removed_any = true;
                failed_prune.retain(|fp| {
                    (fp.x - pos.x).abs() + (fp.y - pos.y).abs() + (fp.z - pos.z).abs() > 4
                });
            } else {
                best.blocks.insert(pos, old);
                failed_prune.insert(pos);
            }
        }
        if !removed_any {
            break;
        }
    }

    // Pass 2: Tune repeater delays (1..=4 + synchronized) AND test Repeater -> Dust simplification in-place!
    let repeaters: Vec<Pos> = best
        .blocks
        .iter()
        .filter_map(|(&p, b)| match b {
            Block::Repeater { .. } if !protected_set.contains(&p) => Some(p),
            _ => None,
        })
        .collect();
    let acyclic_non_glitch = cfg.objective != Objective::GlitchFree
        && !repeaters.is_empty()
        && crate::compiler::with_compiled_flat16_lazy_with_drc(&best, best.version, false, |r| {
            matches!(r, crate::compiler::Flat16DrcCompileRef::Ok(p) if p.dag_valid)
        });
    if repeaters.len() >= 2 {
        let max_cur_delay = if acyclic_non_glitch {
            repeaters
                .iter()
                .filter_map(|p| match best.blocks.get(p) {
                    Some(Block::Repeater { delay, .. }) => Some(*delay),
                    _ => None,
                })
                .max()
                .unwrap_or(4)
        } else {
            4
        };
        for sync_d in 1..=max_cur_delay {
            let saved: Vec<(Pos, Block)> = repeaters
                .iter()
                .filter_map(|&pos| best.blocks.get(&pos).cloned().map(|b| (pos, b)))
                .collect();
            let mut any_changed = false;
            for &pos in &repeaters {
                if let Some(Block::Repeater { delay, .. }) = best.blocks.get_mut(&pos) {
                    if *delay != sync_d {
                        *delay = sync_d;
                        any_changed = true;
                    }
                }
            }
            if !any_changed {
                continue;
            }
            let ev = evaluate_candidate_fast(&best, vectors, fv_ref, cfg, true, best_eval.drc_errors == 0, Some(&mut killer_order));
            evals_used += 1;
            if ev.verified && ev.score > best_eval.score {
                best_eval = ev;
            } else {
                for (pos, old) in saved {
                    best.blocks.insert(pos, old);
                }
            }
        }
    }

    for pos in repeaters {
        let Some(orig) = best.blocks.get(&pos).cloned() else {
            continue;
        };
        if let Block::Repeater {
            facing,
            delay,
            powered,
            locked,
        } = orig
        {
            // First test replacing redundant Repeater with Dust (drops 2 GT latency & cost!)
            best.blocks.insert(pos, Block::dust());
            let ev_dust = evaluate_candidate_fast(&best, vectors, fv_ref, cfg, true, best_eval.drc_errors == 0, Some(&mut killer_order));
            evals_used += 1;
            if ev_dust.verified && ev_dust.score > best_eval.score {
                best_eval = ev_dust;
                continue;
            }
            best.blocks.insert(pos, orig.clone());

            let max_d = if acyclic_non_glitch { delay.saturating_sub(1) } else { 4 };
            let mut cur_best_block = orig;
            for d in 1..=max_d {
                if d == delay {
                    continue;
                }
                let cand_blk = Block::Repeater {
                    facing,
                    delay: d,
                    powered,
                    locked,
                };
                best.blocks.insert(pos, cand_blk.clone());
                let ev = evaluate_candidate_fast(&best, vectors, fv_ref, cfg, true, best_eval.drc_errors == 0, Some(&mut killer_order));
                evals_used += 1;
                if ev.verified && ev.score > best_eval.score {
                    best_eval = ev;
                    cur_best_block = cand_blk;
                } else {
                    best.blocks.insert(pos, cur_best_block.clone());
                }
            }
        }
    }

    (best, best_eval, pruned_count, evals_used)
}

fn update_pareto(front: &mut Vec<ParetoPoint>, circuit: &Circuit, ev: &EvalMetrics) {
    if !ev.verified {
        return;
    }
    // Check domination BEFORE cloning `circuit`!
    for p in front.iter() {
        if p.volume <= ev.volume
            && p.worst_latency_gt <= ev.worst_latency_gt
            && p.component_count <= ev.component_count
            && p.resource_cost <= ev.resource_cost
        {
            return;
        }
    }
    front.retain(|p| {
        !(ev.volume <= p.volume
            && ev.worst_latency_gt <= p.worst_latency_gt
            && ev.component_count <= p.component_count
            && ev.resource_cost <= p.resource_cost)
    });
    if front.len() < 16 {
        front.push(ParetoPoint {
            volume: ev.volume,
            worst_latency_gt: ev.worst_latency_gt,
            component_count: ev.component_count,
            resource_cost: ev.resource_cost,
            circuit: circuit.clone(),
        });
    }
}

/// Main Hill-Climbing / Simulated Annealing / Hybrid Formal Optimization Engine!
pub fn optimize_circuit(
    initial: &Circuit,
    vectors: &[TestVector],
    cfg: &OptimizeConfig,
) -> OptimizeReport {
    let rng = Rng::new(cfg.seed);
    let bounds = resolve_editable_bounds(initial, cfg.editable_bounds);

    let initial_metrics = evaluate_candidate(initial, vectors, cfg);
    let mut global_best = initial.clone();
    let mut global_best_eval = initial_metrics.clone();
    let mut evaluations = 1usize;
    let mut accepted_moves = 0usize;
    let mut history = vec![HistoryPoint {
        step: 0,
        score: initial_metrics.score,
        verified: initial_metrics.verified,
        accuracy: initial_metrics.accuracy,
        volume: initial_metrics.volume,
        worst_latency_gt: initial_metrics.worst_latency_gt,
        component_count: initial_metrics.component_count,
    }];
    let mut pareto_front = Vec::new();
    update_pareto(&mut pareto_front, &global_best, &global_best_eval);

    // If starting from a verified circuit, run an immediate baseline prune to see instant wins!
    let mut pruned_blocks = 0usize;
    let mut best_already_pruned = false;
    if cfg.run_final_prune && global_best_eval.verified {
        let (pruned, pev, pcnt, pevals) =
            prune_and_simplify_with_eval(&global_best, global_best_eval.clone(), vectors, cfg);
        evaluations += pevals;
        if pev.verified && (pev.score > global_best_eval.score || (pcnt > 0 && pev.score >= global_best_eval.score)) {
            pruned_blocks += pcnt;
            global_best = pruned;
            global_best_eval = pev;
            update_pareto(&mut pareto_front, &global_best, &global_best_eval);
            history.push(HistoryPoint {
                step: 1,
                score: global_best_eval.score,
                verified: global_best_eval.verified,
                accuracy: global_best_eval.accuracy,
                volume: global_best_eval.volume,
                worst_latency_gt: global_best_eval.worst_latency_gt,
                component_count: global_best_eval.component_count,
            });
        }
        best_already_pruned = true;
    }

    let total_restarts = cfg.restarts.max(1);
    let steps_per_restart = (cfg.steps / total_restarts).max(1);
    let global_step = steps_per_restart * total_restarts;

    let protected_set = build_protected_set(initial);
    let flat_vecs = FlatVectors::from_circuit_vectors(initial, vectors);
    let fv_ref = flat_vecs.as_ref();

    let run_one_restart = |restart: usize, start_circuit: Circuit, start_eval: EvalMetrics| {
        let mut r_rng = Rng::new(cfg.seed ^ ((restart as u64).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        let mut current = start_circuit.clone();
        let mut cur_eval = start_eval.clone();
        let mut r_best = start_circuit;
        let mut r_best_eval = start_eval;
        let mut cur_hash = circuit_hash(&current);
        let mut visited: FastSet<u64> = fast_set();
        visited.insert(cur_hash);
        let mut stale_steps = 0usize;
        let mut r_evals = 0usize;
        let mut r_accepted = 0usize;
        let mut r_history: Vec<HistoryPoint> = Vec::new();
        let mut r_pareto: Vec<ParetoPoint> = Vec::new();
        let mut op_tries = [1u32; 9];
        let mut op_wins = [0u32; 9];
        let mut killer_order: Vec<usize> = (0..vectors.len()).collect();
        let mut undo: Vec<(Pos, Option<Block>)> = Vec::with_capacity(32);
        let mut scratch: Vec<Pos> = Vec::with_capacity(current.blocks.len().max(32));
        let mut touched_buf: Vec<Pos> = Vec::with_capacity(32);
        let mut pos_cache: Vec<(Pos, u8)> = Vec::with_capacity(current.blocks.len().max(32));
        let mut pos_bounds = rebuild_pos_cache(&current, &protected_set, &mut pos_cache);
        let single_ver_arr = [current.version];
        let check_vers: &[MinecraftVersion] = if cfg.target_versions.is_empty() {
            &single_ver_arr
        } else {
            &cfg.target_versions
        };

        for local_step in 0..steps_per_restart {
            let step_num = restart * steps_per_restart + local_step + 1;
            let progress = local_step as f64 / steps_per_restart as f64;

            undo.clear();
            let op = mutate_circuit_inplace(
                &mut current,
                &protected_set,
                bounds,
                cfg,
                &mut r_rng,
                cur_eval.verified,
                &mut op_tries,
                &mut op_wins,
                &mut undo,
                &mut scratch,
                Some((&pos_cache, pos_bounds)),
            );
            if stale_steps > 40 && r_rng.chance(0.35) {
                let _ = mutate_circuit_inplace(
                    &mut current,
                    &protected_set,
                    bounds,
                    cfg,
                    &mut r_rng,
                    cur_eval.verified,
                    &mut op_tries,
                    &mut op_wins,
                    &mut undo,
                    &mut scratch,
                    None,
                );
            }

            if undo.is_empty() {
                stale_steps += 1;
                continue;
            }

            // O(1) incremental Zobrist hash delta across ONLY the unique positions touched in `undo`!
            touched_buf.clear();
            let mut next_hash = cur_hash;
            for (idx, (p, orig_opt)) in undo.iter().enumerate() {
                if undo[..idx].iter().any(|(prev_p, _)| prev_p == p) {
                    continue;
                }
                touched_buf.push(*p);
                if let Some(ob) = orig_opt {
                    next_hash ^= block_zobrist(*p, ob);
                }
                if let Some(nb) = current.blocks.get(p) {
                    next_hash ^= block_zobrist(*p, nb);
                }
            }
            if !visited.insert(next_hash) {
                undo_rollback(&mut current, &mut undo);
                stale_steps += 1;
                continue;
            }

            let strict_verified = cur_eval.verified
                && matches!(cfg.strategy, SearchStrategy::HillClimb | SearchStrategy::Hybrid);
            let mut drc_known_valid = false;
            if cfg.enforce_drc && cur_eval.drc_errors == 0 {
                // Wave 19 Perf P2.3: Pure repeater delay-only mutations on an already DRC-valid circuit cannot break DRC!
                let pure_repeater_delay_edit = !undo.is_empty()
                    && undo.iter().all(|(p, orig)| {
                        matches!(
                            (orig.as_ref(), current.blocks.get(p)),
                            (
                                Some(Block::Repeater { facing: f0, .. }),
                                Some(Block::Repeater { facing: f1, delay: d1, .. })
                            ) if f0 == f1 && (1..=4).contains(d1)
                        )
                    });
                if pure_repeater_delay_edit {
                    drc_known_valid = true;
                } else {
                    let local_bad = check_vers
                        .iter()
                        .any(|&v| has_drc_error_local(&current, v, &touched_buf));
                    if local_bad && strict_verified {
                        undo_rollback(&mut current, &mut undo);
                        r_evals += 1;
                        stale_steps += 1;
                        continue;
                    }
                    drc_known_valid = !local_bad;
                }
            }
            let cand_eval = evaluate_candidate_fast(
                &current,
                vectors,
                fv_ref,
                cfg,
                strict_verified,
                drc_known_valid,
                if strict_verified { Some(&mut killer_order) } else { None },
            );
            r_evals += 1;

            let delta = cand_eval.score - cur_eval.score;
            let accept = match cfg.strategy {
                SearchStrategy::HillClimb => {
                    if cur_eval.verified && !cand_eval.verified {
                        false
                    } else {
                        delta >= 0.0
                    }
                }
                SearchStrategy::SimulatedAnnealing => {
                    if cur_eval.verified && !cand_eval.verified {
                        if progress < 0.3 {
                            let temp = cfg.initial_temp * (cfg.final_temp / cfg.initial_temp.max(1e-6)).powf(progress);
                            r_rng.chance((-5.0 / temp.max(1.0)).exp() * 0.05)
                        } else {
                            false
                        }
                    } else if delta >= 0.0 {
                        true
                    } else {
                        let temp = cfg.initial_temp * (cfg.final_temp / cfg.initial_temp.max(1e-6)).powf(progress);
                        r_rng.chance((delta / temp.max(1e-6)).exp())
                    }
                }
                SearchStrategy::Hybrid => {
                    if cur_eval.verified && !cand_eval.verified {
                        false
                    } else if delta >= 0.0 {
                        true
                    } else {
                        let temp = cfg.initial_temp * (cfg.final_temp / cfg.initial_temp.max(1e-6)).powf(progress);
                        r_rng.chance((delta / temp.max(1e-6)).exp())
                    }
                }
            };

            if accept {
                undo.clear();
                cur_hash = next_hash;
                cur_eval = cand_eval;
                r_accepted += 1;
                pos_bounds = rebuild_pos_cache(&current, &protected_set, &mut pos_cache);
                if delta > 1e-6 {
                    stale_steps = 0;
                    op_wins[op] = op_wins[op].saturating_add(1);
                } else {
                    stale_steps += 1;
                }
                let beats = (cur_eval.verified && !r_best_eval.verified)
                    || (cur_eval.verified == r_best_eval.verified && cur_eval.score > r_best_eval.score);
                if beats {
                    r_best = current.clone();
                    r_best_eval = cur_eval.clone();
                    update_pareto(&mut r_pareto, &r_best, &r_best_eval);
                    r_history.push(HistoryPoint {
                        step: step_num,
                        score: r_best_eval.score,
                        verified: r_best_eval.verified,
                        accuracy: r_best_eval.accuracy,
                        volume: r_best_eval.volume,
                        worst_latency_gt: r_best_eval.worst_latency_gt,
                        component_count: r_best_eval.component_count,
                    });
                } else if cur_eval.verified {
                    update_pareto(&mut r_pareto, &current, &cur_eval);
                }
            } else {
                undo_rollback(&mut current, &mut undo);
                stale_steps += 1;
            }
        }
        (r_best, r_best_eval, r_evals, r_accepted, r_history, r_pareto)
    };

    #[cfg(not(target_arch = "wasm32"))]
    let restart_outcomes: Vec<_> = if total_restarts > 1 {
        let base_best = global_best.clone();
        let base_best_eval = global_best_eval.clone();
        let base_init = if !base_best_eval.verified { Some(initial.clone()) } else { None };
        let base_init_eval = if !base_best_eval.verified { Some(initial_metrics.clone()) } else { None };
        std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(total_restarts - 1);
            for restart in 1..total_restarts {
                let start_from_best = base_best_eval.verified || restart % 2 == 0;
                let sc = if start_from_best { base_best.clone() } else { base_init.as_ref().unwrap().clone() };
                let se = if start_from_best { base_best_eval.clone() } else { base_init_eval.as_ref().unwrap().clone() };
                let runner = &run_one_restart;
                handles.push(s.spawn(move || runner(restart, sc, se)));
            }
            let first = run_one_restart(0, base_best, base_best_eval);
            let mut out = Vec::with_capacity(total_restarts);
            out.push(first);
            for h in handles {
                out.push(h.join().unwrap());
            }
            out
        })
    } else {
        (0..total_restarts)
            .map(|restart| {
                let start_from_best = global_best_eval.verified || restart % 2 == 0;
                let sc = if start_from_best { global_best.clone() } else { initial.clone() };
                let se = if start_from_best { global_best_eval.clone() } else { initial_metrics.clone() };
                run_one_restart(restart, sc, se)
            })
            .collect()
    };

    #[cfg(target_arch = "wasm32")]
    let restart_outcomes: Vec<_> = (0..total_restarts)
        .map(|restart| {
            let start_from_best = global_best_eval.verified || restart % 2 == 0;
            let sc = if start_from_best { global_best.clone() } else { initial.clone() };
            let se = if start_from_best { global_best_eval.clone() } else { initial_metrics.clone() };
            run_one_restart(restart, sc, se)
        })
        .collect();

    for (rb, rbev, revals, racc, rhist, rpar) in restart_outcomes {
        evaluations += revals;
        accepted_moves += racc;
        let beats_global = (rbev.verified && !global_best_eval.verified)
            || (rbev.verified == global_best_eval.verified && rbev.score > global_best_eval.score);
        if beats_global {
            global_best = rb;
            global_best_eval = rbev;
            best_already_pruned = false;
        }
        history.extend(rhist);
        for p in rpar {
            let fake_ev = EvalMetrics {
                score: 0.0,
                verified: true,
                accuracy: 1.0,
                analog_mae: 0.0,
                drc_errors: 0,
                volume: p.volume,
                block_count: p.circuit.block_count(),
                component_count: p.component_count,
                resource_cost: p.resource_cost,
                worst_latency_gt: p.worst_latency_gt,
                hazard_count: 0,
                tileable: None,
            };
            update_pareto(&mut pareto_front, &p.circuit, &fake_ev);
        }
    }
    let _ = rng;

    // Final deterministic greedy pruning & delay/repeater minimization pass!
    if cfg.run_final_prune && global_best_eval.verified && !best_already_pruned {
        let (pruned, pev, pcnt, pevals) =
            prune_and_simplify_with_eval(&global_best, global_best_eval.clone(), vectors, cfg);
        evaluations += pevals;
        if pev.verified && (pev.score > global_best_eval.score || (pcnt > 0 && pev.score >= global_best_eval.score)) {
            pruned_blocks += pcnt;
            global_best = pruned;
            global_best_eval = pev;
            update_pareto(&mut pareto_front, &global_best, &global_best_eval);
            history.push(HistoryPoint {
                step: global_step + 1,
                score: global_best_eval.score,
                verified: global_best_eval.verified,
                accuracy: global_best_eval.accuracy,
                volume: global_best_eval.volume,
                worst_latency_gt: global_best_eval.worst_latency_gt,
                component_count: global_best_eval.component_count,
            });
        }
    }

    OptimizeReport {
        initial_metrics,
        best_metrics: global_best_eval,
        best_circuit: global_best,
        evaluations,
        accepted_moves,
        pruned_blocks,
        history,
        pareto_front,
    }
}

/// Result of Physics Hill-Climbing on a TNT Cannon (optimizing repeater timing & propellant charge!).
#[derive(Debug, Clone)]
pub struct CannonOptimizeReport {
    pub best_circuit: Circuit,
    pub initial_dist: f64,
    pub best_dist: f64,
    pub best_impact_pos: [f64; 3],
    pub self_damage: usize,
    pub evaluations: usize,
}

/// Hill-climb a Minecraft TNT Cannon's repeater delays (1..4 RT) & propellant TNT slots
/// to land the launched payload explosion as close as possible to `target` with ZERO self-damage!
pub fn optimize_tnt_cannon(
    initial: &Circuit,
    fire_port: &str,
    target: [f64; 3],
    total_ticks: u64,
    steps: usize,
    seed: u64,
) -> CannonOptimizeReport {
    let mut rng = Rng::new(seed);
    let cannon_bounds = initial
        .bounds()
        .unwrap_or(Bounds::new(Pos::new(0, 0, 0), Pos::new(10, 5, 5)));

    let repeaters: Vec<Pos> = initial
        .blocks
        .iter()
        .filter_map(|(&p, b)| matches!(b, Block::Repeater { .. }).then_some(p))
        .collect();
    let propellant_slots: Vec<Pos> = initial
        .blocks
        .iter()
        .filter_map(|(&p, b)| {
            // Propellant TNT sits in the water channel (below y=2, not the elevated payload!)
            if matches!(b, Block::Tnt) && p.y <= 1 {
                Some(p)
            } else {
                None
            }
        })
        .collect();

    let eval_cannon = |c: &Circuit| -> (f64, [f64; 3], usize) {
        let mut sim = Simulator::from_circuit(c);
        let _ = sim.set_input(fire_port, 1);
        sim.step_ticks(4);
        let _ = sim.set_input(fire_port, 0);
        sim.step_ticks(total_ticks);

        let mut self_dmg = 0usize;
        let mut best_d = 999.0f64;
        let mut best_p = [0.0, 0.0, 0.0];
        for ex in &sim.explosions {
            for &dp in &ex.destroyed_positions {
                if cannon_bounds.contains(dp) {
                    self_dmg += 1;
                }
            }
            let d = ((ex.pos[0] - target[0]).powi(2)
                + (ex.pos[1] - target[1]).powi(2)
                + (ex.pos[2] - target[2]).powi(2))
            .sqrt();
            if d < best_d {
                best_d = d;
                best_p = ex.pos;
            }
        }
        (best_d, best_p, self_dmg)
    };

    let (init_d, init_p, init_dmg) = eval_cannon(initial);
    let mut best = initial.clone();
    let mut best_d = init_d;
    let mut best_p = init_p;
    let mut best_dmg = init_dmg;
    let mut evals = 1usize;

    let cost_of = |d: f64, dmg: usize| -> f64 { d + (dmg as f64) * 100.0 };

    for _ in 0..steps {
        let mut cand = best.clone();
        if !repeaters.is_empty() && (propellant_slots.is_empty() || rng.chance(0.65)) {
            // Mutate 1..=2 repeater delays along the payload fuse chain
            let count = if rng.chance(0.5) { 1 } else { 2 };
            for _ in 0..count {
                let rp = repeaters[rng.gen_range(repeaters.len())];
                if let Block::Repeater {
                    facing,
                    powered,
                    locked,
                    ..
                } = cand.get(rp).clone()
                {
                    let nd = (rng.gen_range(4) + 1) as u8;
                    cand.set(
                        rp,
                        Block::Repeater {
                            facing,
                            delay: nd,
                            powered,
                            locked,
                        },
                    );
                }
            }
        } else if !propellant_slots.is_empty() {
            // Toggle a propellant TNT charge slot between TNT and Water!
            let sp = propellant_slots[rng.gen_range(propellant_slots.len())];
            if matches!(cand.get(sp), Block::Tnt) {
                cand.set(
                    sp,
                    Block::Fluid {
                        kind: FluidKind::Water,
                        level: 1,
                    },
                );
            } else {
                cand.set(sp, Block::Tnt);
            }
        }

        let (d, p, dmg) = eval_cannon(&cand);
        evals += 1;
        if cost_of(d, dmg) < cost_of(best_d, best_dmg) {
            best = cand;
            best_d = d;
            best_p = p;
            best_dmg = dmg;
        }
    }

    CannonOptimizeReport {
        best_circuit: best,
        initial_dist: init_d,
        best_dist: best_d,
        best_impact_pos: best_p,
        self_damage: best_dmg,
        evaluations: evals,
    }
}

/// Result of formal Minecraft World-Logic Hill-Climbing (`spawn_proof` or `mob_farm`!).
#[derive(Debug, Clone)]
pub struct WorldLogicOptimizeReport {
    pub objective: String,
    pub initial_spawn_proof: SpawnProofScore,
    pub best_spawn_proof: SpawnProofScore,
    pub initial_mob_farm: MobFarmScore,
    pub best_mob_farm: MobFarmScore,
    pub best_circuit: Circuit,
    pub evaluations: usize,
    pub blocks_changed: usize,
}

/// Formal Hill-Climber for Minecraft Lighting, Spawn-Proofing & Mob Farm Optimization!
/// - `Objective::SpawnProof`: greedily & stochastically eliminates 100% of dark spawnable surfaces
///   (using minimal Torches / Bottom Slabs / Carpets while preserving all existing redstone & ports),
///   then prunes every redundant added light/proof block!
/// - `Objective::MobFarm`: eliminates exterior roof spawn leaks (bottom slabs), installs Creeper-only
///   ceiling trapdoors & spider-blocking carpets where requested, and strips dead roof heightmap layers
///   to maximize analytical `estimated_spawns_per_hour`!
pub fn optimize_world_logic(
    initial: &Circuit,
    version: MinecraftVersion,
    env: &WorldEnvironment,
    objective: Objective,
    steps: usize,
    seed: u64,
) -> WorldLogicOptimizeReport {
    let mut rng = Rng::new(seed);
    let init_sp = evaluate_spawn_proof(&initial.blocks, version, env);
    let init_mf = evaluate_mob_farm(&initial.blocks, version, env);

    let mut best = initial.clone();
    best.version = version;
    best.set_environment(env.clone());
    let mut best_sp = init_sp.clone();
    let mut best_mf = init_mf.clone();
    let mut evals = 1usize;

    let mut added_proof: Vec<Pos> = Vec::new();
    let is_mob_farm = objective == Objective::MobFarm;

    let scalar = |sp: &SpawnProofScore, mf: &MobFarmScore| -> f64 {
        if is_mob_farm {
            mf.estimated_spawns_per_hour * 4.0
                + (mf.creeper_only_cells as f64) * 18.0
                - (mf.exterior_leak_cells as f64) * 500.0
                - (mf.spider_allowed_cells as f64) * 25.0
                - mf.avg_heightmap_span * 12.0
        } else {
            -sp.scalar_cost
        }
    };
    let mut best_val = scalar(&best_sp, &best_mf);

    let mut slab_props = BTreeMap::new();
    slab_props.insert("type".into(), "bottom".into());
    let bottom_slab = Block::custom("stone_brick_slab", slab_props);
    let torch_blk = Block::custom("lantern", BTreeMap::new());
    let carpet_blk = Block::custom("gray_carpet", BTreeMap::new());

    // Guided greedy + hill-climbing iterations directly over world_logic dark cells / leaks!
    let report_init = crate::world_logic::analyze_world_logic(&best, version, env);
    let mut target_cells: Vec<Pos> = if is_mob_farm {
        report_init
            .spawn_cells
            .iter()
            .filter(|c| c.is_leak)
            .map(|c| c.pos)
            .collect()
    } else {
        report_init.spawn_cells.iter().map(|c| c.pos).collect()
    };

    // Phase 1: Guided patch placement (prefers high-radius Torches for spawn-proofing, Bottom Slabs for roof leaks!)
    let phase1_budget = steps.min(target_cells.len().saturating_mul(2).max(24));
    for _ in 0..phase1_budget {
        if !is_mob_farm && best_sp.is_spawn_proof {
            break;
        }
        if is_mob_farm && best_mf.exterior_leak_cells == 0 {
            break;
        }
        if target_cells.is_empty() {
            let rep = crate::world_logic::analyze_world_logic(&best, version, env);
            target_cells = if is_mob_farm {
                rep.spawn_cells.iter().filter(|c| c.is_leak).map(|c| c.pos).collect()
            } else {
                rep.spawn_cells.iter().map(|c| c.pos).collect()
            };
            if target_cells.is_empty() {
                break;
            }
        }
        let idx = rng.gen_range(target_cells.len());
        let pos = target_cells.swap_remove(idx);
        if !best.get(pos).is_air() || is_protected_pos(&best, pos) {
            continue;
        }
        let candidates: &[&Block] = if is_mob_farm {
            &[&bottom_slab]
        } else {
            &[&torch_blk, &bottom_slab, &carpet_blk]
        };
        let mut chosen: Option<(Block, Option<SpawnProofScore>, Option<MobFarmScore>, f64)> = None;
        for &cblk in candidates {
            best.blocks.insert(pos, cblk.clone());
            let (sp_opt, mf_opt, v) = if is_mob_farm {
                let mf = evaluate_mob_farm(&best.blocks, version, env);
                let val = scalar(&best_sp, &mf);
                (None, Some(mf), val)
            } else {
                let sp = evaluate_spawn_proof(&best.blocks, version, env);
                let val = scalar(&sp, &best_mf);
                (Some(sp), None, val)
            };
            evals += 1;
            if v > best_val + 1e-6 && chosen.as_ref().map(|c| v > c.3).unwrap_or(true) {
                chosen = Some((cblk.clone(), sp_opt, mf_opt, v));
            }
            best.blocks.remove(&pos);
        }
        if let Some((blk, sp_opt, mf_opt, v)) = chosen {
            best.blocks.insert(pos, blk);
            added_proof.push(pos);
            if let Some(sp) = sp_opt { best_sp = sp; }
            if let Some(mf) = mf_opt { best_mf = mf; }
            best_val = v;
        }
    }

    // Phase 2: Minimal-block pruning of added light/proof blocks (single-BFS per candidate!)
    let mut kept = Vec::new();
    for pos in added_proof {
        let Some(old) = best.blocks.remove(&pos) else {
            continue;
        };
        evals += 1;
        if is_mob_farm {
            let mf = evaluate_mob_farm(&best.blocks, version, env);
            let v = scalar(&best_sp, &mf);
            if mf.exterior_leak_cells <= best_mf.exterior_leak_cells && v >= best_val {
                best_mf = mf;
                best_val = v;
            } else {
                best.blocks.insert(pos, old);
                kept.push(pos);
            }
        } else {
            let sp = evaluate_spawn_proof(&best.blocks, version, env);
            let v = scalar(&sp, &best_mf);
            if sp.spawnable_dark_cells <= best_sp.spawnable_dark_cells && v >= best_val {
                best_sp = sp;
                best_val = v;
            } else {
                best.blocks.insert(pos, old);
                kept.push(pos);
            }
        }
    }

    // Compute the complementary report once on the final best circuit
    if is_mob_farm {
        best_sp = evaluate_spawn_proof(&best.blocks, version, env);
    } else {
        best_mf = evaluate_mob_farm(&best.blocks, version, env);
    }

    let blocks_changed = kept.len();
    WorldLogicOptimizeReport {
        objective: if is_mob_farm { "mob_farm".into() } else { "spawn_proof".into() },
        initial_spawn_proof: init_sp,
        best_spawn_proof: best_sp,
        initial_mob_farm: init_mf,
        best_mob_farm: best_mf,
        best_circuit: best,
        evaluations: evals,
        blocks_changed,
    }
}
