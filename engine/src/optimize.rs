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
    compute_light_grid_with_water_opacity, evaluate_crop_layout, evaluate_mob_farm,
    evaluate_spawn_proof, is_farmland_hydrated, CropLayoutScore, IncrementalLightCoverEvaluator,
    IncrementalMobFarmEvaluator, MinLightsScore, MobFarmScore, SpawnProofScore, WorldEnvironment,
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
            crate::detmath::pick(self.next_u64(), max)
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
    MobFarmPatch,
    CropLayout,
    MinLights,
}

impl Objective {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "volume" | "compact" | "size" => Objective::Volume,
            "latency" | "speed" | "fast" => Objective::Latency,
            "components" | "cost" | "blocks" => Objective::Components,
            "glitch_free" | "hazards" => Objective::GlitchFree,
            "spawn_proof" | "spawnproof" | "lighting" => Objective::SpawnProof,
            "mob_farm" | "mobfarm" | "farm" | "creeper_farm" => Objective::MobFarm,
            "mob_farm_patch" | "mob_farm_leaks" | "leak_patch" => Objective::MobFarmPatch,
            "crop_layout" | "crops" | "crop" => Objective::CropLayout,
            "min_lights" | "minlights" | "fewest_lights" | "lanterns" => Objective::MinLights,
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
            Objective::SpawnProof | Objective::MinLights => {
                let env = circuit.effective_environment();
                let sp = evaluate_spawn_proof(&circuit.blocks, circuit.version, &env);
                sp.scalar_cost * 25.0 + (volume as f64) * 1.5 + (max_lat as f64) * 2.0
            }
            Objective::MobFarm | Objective::MobFarmPatch => {
                let env = circuit.effective_environment();
                let mf = evaluate_mob_farm(&circuit.blocks, circuit.version, &env);
                (mf.exterior_leak_cells as f64) * 400.0
                    + (volume as f64) * 1.0
                    - mf.estimated_spawns_per_hour * 0.25
            }
            Objective::CropLayout => {
                let env = circuit.effective_environment();
                let cl = evaluate_crop_layout(&circuit.blocks, circuit.version, &env);
                (volume as f64) * 0.5 - cl.ripe_crops_per_hour * 10.0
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
                let ucb = (w / t) + 0.35 * (crate::detmath::ln(total_t) / t).sqrt() + priors[i] * 0.15;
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
                let ucb = (w / t) + 0.35 * (crate::detmath::ln(total_t) / t).sqrt() + priors[i] * 0.15;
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

/// Rebuild instead of trim. A machine whose every part carries the signal cannot get smaller by
/// taking parts away, so read what it does (the complete truth table in `vectors`) and look for the
/// smallest gate from the library that does exactly the same. The first input stays where it was.
/// Only for whole combinational builds: digital ports, no items, no entities, no fixed editing area.
fn rebuild_from_library(
    initial: &Circuit,
    initial_eval: &EvalMetrics,
    vectors: &[TestVector],
    cfg: &OptimizeConfig,
) -> Option<(Circuit, EvalMetrics, usize)> {
    let n = initial.inputs.len();
    let digital = |c: &Circuit| c.inputs.iter().chain(c.outputs.iter()).all(|p| p.kind == PortKind::Digital);
    if n == 0
        || n > 3
        || !initial_eval.verified
        || cfg.editable_bounds.is_some()
        || cfg.tile_stride.is_some()
        || !initial.inventories.is_empty()
        || !initial.entities.is_empty()
        || !digital(initial)
    {
        return None;
    }
    let mut seen: Vec<Vec<u8>> = vectors
        .iter()
        .map(|v| initial.inputs.iter().map(|p| u8::from(v.inputs.get(&p.name).copied().unwrap_or(0) > 0)).collect())
        .collect();
    seen.sort();
    seen.dedup();
    if seen.len() != 1 << n {
        return None; // not every input was asked for, so the function is not known
    }
    let mut best: Option<(Circuit, EvalMetrics)> = None;
    let mut evals = 0usize;
    for (name, _) in crate::library::list_templates() {
        if !matches!(name, "not_gate" | "and_gate" | "or_gate" | "xor_gate" | "half_adder") {
            continue;
        }
        let Ok(gate) = crate::library::get_template(name) else { continue };
        if gate.inputs.len() != n || gate.outputs.len() != initial.outputs.len() || !digital(&gate) || gate.blocks.len() >= initial.blocks.len() {
            continue;
        }
        for order in port_orders(gate.outputs.len()) {
            // these gates treat their inputs alike, so only the outputs can be in another order
            let (from, to) = (gate.inputs[0].pos, initial.inputs[0].pos);
            let shift = |p: Pos| Pos::new(p.x + to.x - from.x, p.y + to.y - from.y, p.z + to.z - from.z);
            let mut cand = gate.clone();
            cand.name = initial.name.clone();
            cand.version = initial.version;
            cand.world_time = initial.world_time;
            cand.environment = initial.environment.clone();
            cand.blocks = gate.blocks.iter().map(|(p, b)| (shift(*p), b.clone())).collect();
            for (port, orig) in cand.inputs.iter_mut().zip(&initial.inputs) {
                port.name = orig.name.clone();
                port.pos = shift(port.pos);
            }
            for (port, &o) in cand.outputs.iter_mut().zip(&order) {
                port.name = initial.outputs[o].name.clone();
                port.pos = shift(port.pos);
            }
            let ev = evaluate_candidate_mode(&cand, vectors, cfg, true);
            evals += 1;
            if ev.verified && ev.score > best.as_ref().map_or(initial_eval.score, |b| b.1.score) {
                best = Some((cand, ev));
            }
        }
    }
    best.map(|(c, ev)| (c, ev, evals))
}

/// Every order of `n` ports (the library gates have one or two).
fn port_orders(n: usize) -> Vec<Vec<usize>> {
    match n {
        1 => vec![vec![0]],
        2 => vec![vec![0, 1], vec![1, 0]],
        _ => vec![(0..n).collect()],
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

    // A smaller machine that does the same is a better start than trimming this one.
    if let Some((rebuilt, rev, revals)) = rebuild_from_library(initial, &initial_metrics, vectors, cfg) {
        evaluations += revals;
        global_best = rebuilt;
        global_best_eval = rev;
        update_pareto(&mut pareto_front, &global_best, &global_best_eval);
        history.push(HistoryPoint {
            step: 0,
            score: global_best_eval.score,
            verified: global_best_eval.verified,
            accuracy: global_best_eval.accuracy,
            volume: global_best_eval.volume,
            worst_latency_gt: global_best_eval.worst_latency_gt,
            component_count: global_best_eval.component_count,
        });
    }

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
                            let temp = cfg.initial_temp * crate::detmath::powf(cfg.final_temp / cfg.initial_temp.max(1e-6), progress);
                            r_rng.chance(crate::detmath::exp(-5.0 / temp.max(1.0)) * 0.05)
                        } else {
                            false
                        }
                    } else if delta >= 0.0 {
                        true
                    } else {
                        let temp = cfg.initial_temp * crate::detmath::powf(cfg.final_temp / cfg.initial_temp.max(1e-6), progress);
                        r_rng.chance(crate::detmath::exp(delta / temp.max(1e-6)))
                    }
                }
                SearchStrategy::Hybrid => {
                    if cur_eval.verified && !cand_eval.verified {
                        false
                    } else if delta >= 0.0 {
                        true
                    } else {
                        let temp = cfg.initial_temp * crate::detmath::powf(cfg.final_temp / cfg.initial_temp.max(1e-6), progress);
                        r_rng.chance(crate::detmath::exp(delta / temp.max(1e-6)))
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

/// One block difference between the starting TNT cannon and the optimized cannon.
#[derive(Debug, Clone, PartialEq)]
pub struct CannonBlockChange {
    pub pos: Pos,
    pub before: String,
    pub after: String,
}

/// One logged simulation shot during TNT cannon search.
#[derive(Debug, Clone, PartialEq)]
pub struct CannonShot {
    pub evaluation: usize,
    pub impact_pos: [f64; 3],
    pub miss: f64,
    pub self_damage: usize,
    pub accepted: bool,
}

/// Options controlling TNT cannon search.
#[derive(Debug, Clone)]
pub struct CannonOptimizeOptions {
    /// Maximum number of charge TNT blocks allowed in the barrel (`None` = all detected barrel slots).
    pub max_charge_tnt: Option<usize>,
    /// Minimum number of charge TNT blocks allowed in the barrel (default `1`).
    pub min_charge_tnt: usize,
    /// Number of random restarts for stochastic search (default `3`).
    pub restarts: usize,
    /// Run exhaustive search over all distinct `(charge_mask, repeater_timing)` settings when small enough.
    pub exhaustive: bool,
    /// Maximum number of shot records returned in `shots` (default `64`).
    pub max_shots_logged: usize,
    /// Distance threshold (blocks) below which the target is considered reachable (default `3.0`).
    pub reach_tolerance: f64,
}

impl Default for CannonOptimizeOptions {
    fn default() -> Self {
        Self {
            max_charge_tnt: None,
            min_charge_tnt: 1,
            restarts: 3,
            exhaustive: false,
            max_shots_logged: 64,
            reach_tolerance: 3.0,
        }
    }
}

/// Result of Physics Search on a TNT Cannon (optimizing repeater timing & propellant charges).
#[derive(Debug, Clone)]
pub struct CannonOptimizeReport {
    pub best_circuit: Circuit,
    pub initial_dist: f64,
    pub best_dist: f64,
    pub best_impact_pos: [f64; 3],
    pub self_damage: usize,
    pub evaluations: usize,
    pub out_of_reach: bool,
    pub out_of_reach_reason: Option<String>,
    pub furthest_impact_pos: [f64; 3],
    pub furthest_range: f64,
    pub exhaustive_used: bool,
    pub changes: Vec<CannonBlockChange>,
    pub shots: Vec<CannonShot>,
}

fn describe_cannon_block(blk: &Block) -> String {
    match blk {
        Block::Air => "air".into(),
        Block::Tnt => "tnt".into(),
        Block::Dust { .. } => "dust".into(),
        Block::Fluid { kind, level } => format!("{:?}(level={})", kind, level).to_ascii_lowercase(),
        Block::Repeater { facing, delay, .. } => {
            format!("repeater({}, delay={})", facing.as_str(), delay)
        }
        other => other.kind_name(),
    }
}

fn diff_cannon_circuits(initial: &Circuit, best: &Circuit) -> Vec<CannonBlockChange> {
    let mut keys: Vec<Pos> = initial
        .blocks
        .keys()
        .chain(best.blocks.keys())
        .copied()
        .collect();
    keys.sort();
    keys.dedup();
    let mut changes = Vec::new();
    for p in keys {
        let b0 = initial.get(p);
        let b1 = best.get(p);
        if b0 != b1 {
            changes.push(CannonBlockChange {
                pos: p,
                before: describe_cannon_block(b0),
                after: describe_cannon_block(b1),
            });
        }
    }
    changes
}

#[derive(Debug, Clone)]
struct CannonChargeSlot {
    pos: Pos,
    /// Original non-TNT block to restore when this slot is turned off (usually flowing water).
    off_block: Block,
    /// Optional adjacent wire position to place/clear redstone dust when adding a charge in an unwired barrel cell.
    aux_wire_pos: Option<Pos>,
    aux_wire_orig: Block,
    initially_tnt: bool,
}

fn detect_cannon_charge_slots(initial: &Circuit, cannon_bounds: Bounds) -> Vec<CannonChargeSlot> {
    // 1. Existing propellant TNT in the lower barrel (below the elevated payload TNT)
    let max_tnt_y = initial
        .blocks
        .iter()
        .filter_map(|(&p, b)| matches!(b, Block::Tnt).then_some(p.y))
        .max()
        .unwrap_or(1);

    let mut existing_tnt: Vec<Pos> = initial
        .blocks
        .iter()
        .filter_map(|(&p, b)| {
            if matches!(b, Block::Tnt) && p.y <= 1 && p.y < max_tnt_y {
                Some(p)
            } else {
                None
            }
        })
        .collect();
    if existing_tnt.is_empty() {
        existing_tnt = initial
            .blocks
            .iter()
            .filter_map(|(&p, b)| (matches!(b, Block::Tnt) && p.y <= 1).then_some(p))
            .collect();
    }
    existing_tnt.sort();

    let mut slots: Vec<CannonChargeSlot> = existing_tnt
        .iter()
        .map(|&p| CannonChargeSlot {
            pos: p,
            off_block: Block::Fluid {
                kind: FluidKind::Water,
                level: 1,
            },
            aux_wire_pos: None,
            aux_wire_orig: Block::Air,
            initially_tnt: true,
        })
        .collect();

    // 2. Also detect empty flowing-water barrel cells at the same Y adjacent to existing charge TNT
    //    (never touching water source level=0, which shields the cannon from self-damage!)
    if let Some(&first_tnt) = existing_tnt.first() {
        let charge_y = first_tnt.y;
        let mut extra_water: Vec<Pos> = initial
            .blocks
            .iter()
            .filter_map(|(&p, b)| {
                if p.y == charge_y
                    && cannon_bounds.contains(p)
                    && matches!(
                        b,
                        Block::Fluid {
                            kind: FluidKind::Water,
                            level
                        } if *level > 0
                    )
                {
                    let aligned_and_near = existing_tnt.iter().any(|&t| {
                        (t.z == p.z && (t.x - p.x).abs() <= 2)
                            || (t.x == p.x && (t.z - p.z).abs() <= 2)
                    });
                    aligned_and_near.then_some(p)
                } else {
                    None
                }
            })
            .collect();
        extra_water.sort();

        for wp in extra_water {
            // Check if an adjacent wall-top cell can extend existing redstone dust to ignite this slot
            let mut aux_wire: Option<(Pos, Block)> = None;
            for d in Dir::HORIZONTAL {
                let wall_top = wp.offset(d).offset(Dir::Up);
                let wall_sup = wp.offset(d);
                if initial.get(wall_top).is_air()
                    && initial.get(wall_sup).has_sturdy_top()
                    && !is_protected_pos(initial, wall_top)
                {
                    let next_to_dust = Dir::HORIZONTAL
                        .iter()
                        .any(|&d2| matches!(initial.get(wall_top.offset(d2)), Block::Dust { .. }));
                    if next_to_dust {
                        aux_wire = Some((wall_top, initial.get(wall_top).clone()));
                        break;
                    }
                }
            }
            let off_block = initial.get(wp).clone();
            let (aux_wire_pos, aux_wire_orig) = match aux_wire {
                Some((p, b)) => (Some(p), b),
                None => (None, Block::Air),
            };
            slots.push(CannonChargeSlot {
                pos: wp,
                off_block,
                aux_wire_pos,
                aux_wire_orig,
                initially_tnt: false,
            });
        }
    }

    slots.sort_by_key(|s| s.pos);
    slots
}

fn is_serial_repeater_chain(initial: &Circuit, repeaters: &[Pos]) -> bool {
    if repeaters.len() <= 1 {
        return true;
    }
    let mut in_deg = vec![0usize; repeaters.len()];
    let mut out_deg = vec![0usize; repeaters.len()];
    for (i, &p) in repeaters.iter().enumerate() {
        let Block::Repeater { facing, .. } = initial.get(p) else {
            return false;
        };
        let dst = p.offset(*facing);
        if let Some(j) = repeaters.iter().position(|&q| q == dst) {
            out_deg[i] += 1;
            in_deg[j] += 1;
        }
    }
    let starts = in_deg.iter().filter(|&&d| d == 0).count();
    let ends = out_deg.iter().filter(|&&d| d == 0).count();
    starts == 1 && ends == 1 && in_deg.iter().all(|&d| d <= 1) && out_deg.iter().all(|&d| d <= 1)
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
    optimize_tnt_cannon_with_options(
        initial,
        fire_port,
        target,
        total_ticks,
        steps,
        seed,
        &CannonOptimizeOptions::default(),
    )
}

/// Advanced TNT cannon optimizer supporting adding/removing charge TNT within a caller-given limit,
/// random restarts, canonical/raw exhaustive mode for small setting spaces, hard self-damage rejection,
/// out-of-reach reporting, exact block diffs, and capped shot history.
pub fn optimize_tnt_cannon_with_options(
    initial: &Circuit,
    fire_port: &str,
    target: [f64; 3],
    total_ticks: u64,
    steps: usize,
    seed: u64,
    opts: &CannonOptimizeOptions,
) -> CannonOptimizeReport {
    let cannon_bounds = initial
        .bounds()
        .unwrap_or(Bounds::new(Pos::new(0, 0, 0), Pos::new(10, 5, 5)));
    let cannon_origin = [
        0.5 * (cannon_bounds.min.x + cannon_bounds.max.x) as f64,
        cannon_bounds.min.y as f64,
        0.5 * (cannon_bounds.min.z + cannon_bounds.max.z) as f64,
    ];

    let mut repeaters: Vec<Pos> = initial
        .blocks
        .iter()
        .filter_map(|(&p, b)| matches!(b, Block::Repeater { .. }).then_some(p))
        .collect();
    repeaters.sort();

    let charge_slots = detect_cannon_charge_slots(initial, cannon_bounds);
    let max_tnt = opts
        .max_charge_tnt
        .unwrap_or(charge_slots.len())
        .min(charge_slots.len());
    let min_tnt = opts.min_charge_tnt.min(max_tnt);

    let init_delays: Vec<u8> = repeaters
        .iter()
        .map(|&p| match initial.get(p) {
            Block::Repeater { delay, .. } => (*delay).clamp(1, 4),
            _ => 1,
        })
        .collect();
    let init_charges: Vec<bool> = charge_slots.iter().map(|s| s.initially_tnt).collect();

    let materialize = |delays: &[u8], charges: &[bool]| -> Circuit {
        let mut c = initial.clone();
        for (i, &rp) in repeaters.iter().enumerate() {
            if let Block::Repeater {
                facing,
                powered,
                locked,
                ..
            } = c.get(rp).clone()
            {
                c.set(
                    rp,
                    Block::Repeater {
                        facing,
                        delay: delays[i].clamp(1, 4),
                        powered,
                        locked,
                    },
                );
            }
        }
        for (i, slot) in charge_slots.iter().enumerate() {
            if charges[i] {
                c.set(slot.pos, Block::Tnt);
                if let Some(wp) = slot.aux_wire_pos {
                    c.set(wp, Block::dust());
                }
            } else {
                c.set(slot.pos, slot.off_block.clone());
                if let Some(wp) = slot.aux_wire_pos {
                    if slot.aux_wire_orig.is_air() {
                        c.blocks.remove(&wp);
                    } else {
                        c.set(wp, slot.aux_wire_orig.clone());
                    }
                }
            }
        }
        c
    };

    let eval_cannon = |c: &Circuit| -> (f64, [f64; 3], usize, [f64; 3], f64) {
        let mut sim = Simulator::from_circuit(c);
        let _ = sim.set_input(fire_port, 1);
        sim.step_ticks(4);
        let _ = sim.set_input(fire_port, 0);
        sim.step_ticks(total_ticks);

        let mut self_dmg = 0usize;
        let mut best_d = 999.0f64;
        let mut best_p = [0.0, 0.0, 0.0];
        let mut far_p = [0.0, 0.0, 0.0];
        let mut far_r = 0.0f64;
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
            let hr = ((ex.pos[0] - cannon_origin[0]).powi(2)
                + (ex.pos[2] - cannon_origin[2]).powi(2))
            .sqrt();
            if hr > far_r {
                far_r = hr;
                far_p = ex.pos;
            }
        }
        (best_d, best_p, self_dmg, far_p, far_r)
    };

    // Hard self-damage preference: strictly fewer self-damage blocks ALWAYS wins; ties broken by distance.
    let is_strictly_better = |d_new: f64, dmg_new: usize, d_old: f64, dmg_old: usize| -> bool {
        if dmg_new != dmg_old {
            dmg_new < dmg_old
        } else {
            d_new + 1e-9 < d_old
        }
    };

    let (init_d, init_p, init_dmg, init_far_p, init_far_r) = eval_cannon(initial);
    let mut best_delays = init_delays.clone();
    let mut best_charges = init_charges.clone();
    let mut best_d = init_d;
    let mut best_p = init_p;
    let mut best_dmg = init_dmg;
    let mut furthest_p = if init_dmg == 0 { init_far_p } else { [0.0; 3] };
    let mut furthest_r = if init_dmg == 0 { init_far_r } else { 0.0 };
    let mut evals = 1usize;

    let max_logged = opts.max_shots_logged.max(1);
    let mut shots: Vec<CannonShot> = Vec::with_capacity(max_logged.min(64));
    shots.push(CannonShot {
        evaluation: 1,
        impact_pos: init_p,
        miss: init_d,
        self_damage: init_dmg,
        accepted: true,
    });

    let push_shot = |shots: &mut Vec<CannonShot>, shot: CannonShot| {
        if shots.len() < max_logged {
            shots.push(shot);
        } else if shot.accepted && max_logged >= 2 {
            // Keep shot 0 and all accepted improvements when possible by evicting the oldest unaccepted shot
            if let Some(evict_idx) = shots.iter().enumerate().skip(1).find_map(|(i, s)| (!s.accepted).then_some(i)) {
                shots.remove(evict_idx);
                shots.push(shot);
            } else {
                // All slots are accepted shots; replace the second-oldest to preserve initial & latest best
                shots.remove(1);
                shots.push(shot);
            }
        }
    };

    let mut update_furthest = |dmg: usize, fp: [f64; 3], fr: f64| {
        if dmg == 0 && fr > furthest_r {
            furthest_r = fr;
            furthest_p = fp;
        }
    };

    let serial_chain = is_serial_repeater_chain(initial, &repeaters);
    let n_slots = charge_slots.len();
    let n_rep = repeaters.len();
    let canonical_delay_states = if n_rep == 0 { 1 } else { 3 * n_rep + 1 };
    let raw_delay_states = 4usize.checked_pow(n_rep as u32).unwrap_or(usize::MAX);
    let charge_states = 1usize.checked_shl(n_slots as u32).unwrap_or(usize::MAX);
    let exh_space = if serial_chain {
        canonical_delay_states.saturating_mul(charge_states)
    } else {
        raw_delay_states.saturating_mul(charge_states)
    };

    let mut exhaustive_used = false;
    if opts.exhaustive && exh_space <= 2048 {
        exhaustive_used = true;
        // Build delay assignments to enumerate
        let delay_configs: Vec<Vec<u8>> = if n_rep == 0 {
            vec![vec![]]
        } else if serial_chain {
            let mut v = Vec::with_capacity(canonical_delay_states);
            for total_rt in n_rep..=(4 * n_rep) {
                let mut rem = total_rt - n_rep;
                let mut ds = vec![1u8; n_rep];
                for d in &mut ds {
                    let add = rem.min(3);
                    *d = (1 + add) as u8;
                    rem -= add;
                }
                v.push(ds);
            }
            v
        } else {
            let mut v = Vec::with_capacity(raw_delay_states);
            for code in 0..raw_delay_states {
                let mut k = code;
                let mut ds = vec![1u8; n_rep];
                for d in &mut ds {
                    *d = (k % 4 + 1) as u8;
                    k /= 4;
                }
                v.push(ds);
            }
            v
        };

        for mask in 0..charge_states {
            let mut charges = vec![false; n_slots];
            let mut cnt = 0usize;
            for i in 0..n_slots {
                if ((mask >> i) & 1) != 0 {
                    charges[i] = true;
                    cnt += 1;
                }
            }
            if cnt < min_tnt || cnt > max_tnt {
                continue;
            }
            for ds in &delay_configs {
                let cand = materialize(ds, &charges);
                let (d, p, dmg, fp, fr) = eval_cannon(&cand);
                evals += 1;
                update_furthest(dmg, fp, fr);
                let acc = is_strictly_better(d, dmg, best_d, best_dmg);
                if acc {
                    best_delays = ds.clone();
                    best_charges = charges.clone();
                    best_d = d;
                    best_p = p;
                    best_dmg = dmg;
                }
                push_shot(
                    &mut shots,
                    CannonShot {
                        evaluation: evals,
                        impact_pos: p,
                        miss: d,
                        self_damage: dmg,
                        accepted: acc,
                    },
                );
            }
        }
    } else if steps > 0 {
        let mut rng = Rng::new(seed);
        let mut seen: FastSet<(Vec<u8>, Vec<bool>)> = fast_set();
        let canonical_key = |ds: &[u8], ch: &[bool]| -> (Vec<u8>, Vec<bool>) {
            if serial_chain && !ds.is_empty() {
                let sum: u8 = ds.iter().copied().sum();
                (vec![sum], ch.to_vec())
            } else {
                (ds.to_vec(), ch.to_vec())
            }
        };
        let encode_serial_sum = |total_rt: usize| -> Vec<u8> {
            let clamped = total_rt.clamp(n_rep, 4 * n_rep);
            let mut rem = clamped - n_rep;
            let mut ds = vec![1u8; n_rep];
            for d in &mut ds {
                let add = rem.min(3);
                *d = (1 + add) as u8;
                rem -= add;
            }
            ds
        };
        seen.insert(canonical_key(&init_delays, &init_charges));

        let num_restarts = if steps < 30 {
            1
        } else {
            opts.restarts.clamp(1, (steps / 12).max(1))
        };
        let mut remaining_steps = steps;

        for restart in 0..num_restarts {
            if remaining_steps == 0 {
                break;
            }
            let r_budget = if restart + 1 == num_restarts {
                remaining_steps
            } else {
                (steps / num_restarts).max(1).min(remaining_steps)
            };

            let (mut cur_delays, mut cur_charges, mut cur_d, mut cur_dmg) = if restart == 0 {
                (init_delays.clone(), init_charges.clone(), init_d, init_dmg)
            } else {
                // Random valid starting state for this restart
                let ds: Vec<u8> = if serial_chain && n_rep > 0 {
                    let s = n_rep + rng.gen_range(3 * n_rep + 1);
                    encode_serial_sum(s)
                } else {
                    (0..n_rep).map(|_| (rng.gen_range(4) + 1) as u8).collect()
                };
                let mut ch = vec![false; n_slots];
                if n_slots > 0 && max_tnt > 0 {
                    let target_cnt = min_tnt + rng.gen_range(max_tnt - min_tnt + 1);
                    let mut idxs: Vec<usize> = (0..n_slots).collect();
                    for k in 0..target_cnt {
                        let pick = k + rng.gen_range(n_slots - k);
                        idxs.swap(k, pick);
                        ch[idxs[k]] = true;
                    }
                }
                seen.insert(canonical_key(&ds, &ch));
                let cand = materialize(&ds, &ch);
                let (d, p, dmg, fp, fr) = eval_cannon(&cand);
                evals += 1;
                remaining_steps = remaining_steps.saturating_sub(1);
                update_furthest(dmg, fp, fr);
                let acc = is_strictly_better(d, dmg, best_d, best_dmg);
                if acc {
                    best_delays = ds.clone();
                    best_charges = ch.clone();
                    best_d = d;
                    best_p = p;
                    best_dmg = dmg;
                }
                push_shot(
                    &mut shots,
                    CannonShot {
                        evaluation: evals,
                        impact_pos: p,
                        miss: d,
                        self_damage: dmg,
                        accepted: acc,
                    },
                );
                (ds, ch, d, dmg)
            };

            let steps_this = r_budget.min(remaining_steps);
            for _ in 0..steps_this {
                if remaining_steps == 0 {
                    break;
                }
                // Try up to 8 candidate proposals to avoid re-evaluating an identical configuration
                let mut chosen: Option<(Vec<u8>, Vec<bool>)> = None;
                for _try in 0..8 {
                    let mut nd = cur_delays.clone();
                    let mut nc = cur_charges.clone();

                    let do_charge = n_slots > 0 && (n_rep == 0 || rng.chance(0.45));
                    if do_charge {
                        let active_cnt = nc.iter().filter(|&&b| b).count();
                        let can_add = active_cnt < max_tnt;
                        let can_rem = active_cnt > min_tnt;
                        let can_swap = active_cnt > 0 && active_cnt < n_slots;
                        if can_swap && rng.chance(0.35) {
                            let on_slots: Vec<usize> = nc
                                .iter()
                                .enumerate()
                                .filter_map(|(i, &b)| b.then_some(i))
                                .collect();
                            let off_slots: Vec<usize> = nc
                                .iter()
                                .enumerate()
                                .filter_map(|(i, &b)| (!b).then_some(i))
                                .collect();
                            nc[on_slots[rng.gen_range(on_slots.len())]] = false;
                            nc[off_slots[rng.gen_range(off_slots.len())]] = true;
                        } else if can_add && (!can_rem || rng.chance(0.5)) {
                            let off_slots: Vec<usize> = nc
                                .iter()
                                .enumerate()
                                .filter_map(|(i, &b)| (!b).then_some(i))
                                .collect();
                            if !off_slots.is_empty() {
                                nc[off_slots[rng.gen_range(off_slots.len())]] = true;
                            }
                        } else if can_rem {
                            let on_slots: Vec<usize> = nc
                                .iter()
                                .enumerate()
                                .filter_map(|(i, &b)| b.then_some(i))
                                .collect();
                            if !on_slots.is_empty() {
                                nc[on_slots[rng.gen_range(on_slots.len())]] = false;
                            }
                        } else if can_swap {
                            let on_slots: Vec<usize> = nc
                                .iter()
                                .enumerate()
                                .filter_map(|(i, &b)| b.then_some(i))
                                .collect();
                            let off_slots: Vec<usize> = nc
                                .iter()
                                .enumerate()
                                .filter_map(|(i, &b)| (!b).then_some(i))
                                .collect();
                            nc[on_slots[rng.gen_range(on_slots.len())]] = false;
                            nc[off_slots[rng.gen_range(off_slots.len())]] = true;
                        }
                    } else if n_rep > 0 {
                        if serial_chain {
                            let cur_sum: usize = nd.iter().map(|&d| d as usize).sum();
                            let next_sum = if rng.chance(0.75) {
                                let delta = rng.gen_i32(-3, 3);
                                let step_d = if delta == 0 {
                                    if rng.chance(0.5) { 1 } else { -1 }
                                } else {
                                    delta
                                };
                                ((cur_sum as i32) + step_d).clamp(n_rep as i32, (4 * n_rep) as i32)
                                    as usize
                            } else {
                                n_rep + rng.gen_range(3 * n_rep + 1)
                            };
                            nd = encode_serial_sum(next_sum);
                        } else {
                            let count = if rng.chance(0.55) { 1 } else { 2.min(n_rep) };
                            for _ in 0..count {
                                let ri = rng.gen_range(n_rep);
                                nd[ri] = (rng.gen_range(4) + 1) as u8;
                            }
                        }
                    }

                    let key = canonical_key(&nd, &nc);
                    if seen.insert(key) {
                        chosen = Some((nd, nc));
                        break;
                    }
                }
                let Some((nd, nc)) = chosen else {
                    break;
                };

                let cand = materialize(&nd, &nc);
                let (d, p, dmg, fp, fr) = eval_cannon(&cand);
                evals += 1;
                remaining_steps -= 1;
                update_furthest(dmg, fp, fr);

                let local_acc = is_strictly_better(d, dmg, cur_d, cur_dmg);
                if local_acc {
                    cur_delays = nd.clone();
                    cur_charges = nc.clone();
                    cur_d = d;
                    cur_dmg = dmg;
                }
                let global_acc = is_strictly_better(d, dmg, best_d, best_dmg);
                if global_acc {
                    best_delays = nd;
                    best_charges = nc;
                    best_d = d;
                    best_p = p;
                    best_dmg = dmg;
                }
                push_shot(
                    &mut shots,
                    CannonShot {
                        evaluation: evals,
                        impact_pos: p,
                        miss: d,
                        self_damage: dmg,
                        accepted: global_acc,
                    },
                );
            }
        }
    }

    let best_circuit = materialize(&best_delays, &best_charges);
    let changes = diff_cannon_circuits(initial, &best_circuit);
    let out_of_reach = best_dmg > 0 || best_d > opts.reach_tolerance;
    let out_of_reach_reason = if best_dmg > 0 {
        Some(format!(
            "no zero-self-damage shot found (best self_damage={}, miss={:.2})",
            best_dmg, best_d
        ))
    } else if out_of_reach {
        Some(format!(
            "target miss {:.2} blocks exceeds {:.2}-block reach tolerance (closest safe impact [{:.2}, {:.2}, {:.2}], furthest safe impact [{:.2}, {:.2}, {:.2}] at range {:.2})",
            best_d,
            opts.reach_tolerance,
            best_p[0],
            best_p[1],
            best_p[2],
            furthest_p[0],
            furthest_p[1],
            furthest_p[2],
            furthest_r
        ))
    } else {
        None
    };

    CannonOptimizeReport {
        best_circuit,
        initial_dist: init_d,
        best_dist: best_d,
        best_impact_pos: best_p,
        self_damage: best_dmg,
        evaluations: evals,
        out_of_reach,
        out_of_reach_reason,
        furthest_impact_pos: furthest_p,
        furthest_range: furthest_r,
        exhaustive_used,
        changes,
        shots,
    }
}

/// Options controlling world-logic optimization constraints.
#[derive(Debug, Clone, Default)]
pub struct WorldLogicOptimizeOptions {
    /// For `min_lights`: if `false` (default), never remove or replace existing blocks.
    /// If `true`, existing non-protected blocks may be replaced with lanterns.
    pub allow_replace_blocks: bool,
}

/// One improvement checkpoint recorded during world-logic optimization.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldLogicHistoryPoint {
    pub evaluation: usize,
    pub score: f64,
    pub metric: f64,
    pub note: String,
}

/// Result of formal Minecraft World-Logic Optimization (`spawn_proof`, `mob_farm`,
/// `mob_farm_patch`, `crop_layout`, or `min_lights`).
#[derive(Debug, Clone)]
pub struct WorldLogicOptimizeReport {
    pub objective: String,
    pub initial_spawn_proof: SpawnProofScore,
    pub best_spawn_proof: SpawnProofScore,
    pub initial_mob_farm: MobFarmScore,
    pub best_mob_farm: MobFarmScore,
    pub initial_crop_layout: Option<CropLayoutScore>,
    pub best_crop_layout: Option<CropLayoutScore>,
    pub initial_min_lights: Option<MinLightsScore>,
    pub best_min_lights: Option<MinLightsScore>,
    pub best_circuit: Circuit,
    pub evaluations: usize,
    pub blocks_changed: usize,
    pub history: Vec<WorldLogicHistoryPoint>,
}

/// Formal Optimizer for Minecraft Lighting, Spawn-Proofing, Mob Farms, Crop Layouts, and Fewest Lanterns.
pub fn optimize_world_logic(
    initial: &Circuit,
    version: MinecraftVersion,
    env: &WorldEnvironment,
    objective: Objective,
    steps: usize,
    seed: u64,
) -> WorldLogicOptimizeReport {
    optimize_world_logic_with_options(
        initial,
        version,
        env,
        objective,
        steps,
        seed,
        &WorldLogicOptimizeOptions::default(),
    )
}

/// Formal World-Logic Optimizer with explicit options (e.g. `allow_replace_blocks` for `min_lights`).
pub fn optimize_world_logic_with_options(
    initial: &Circuit,
    version: MinecraftVersion,
    env: &WorldEnvironment,
    objective: Objective,
    steps: usize,
    seed: u64,
    opts: &WorldLogicOptimizeOptions,
) -> WorldLogicOptimizeReport {
    match objective {
        Objective::CropLayout => optimize_crop_layout(initial, version, env, steps, seed),
        Objective::MinLights => optimize_min_lights(initial, version, env, steps, seed, opts),
        Objective::MobFarm => optimize_mob_farm_search(initial, version, env, steps, seed),
        Objective::MobFarmPatch => {
            optimize_world_logic_patch(initial, version, env, true, steps, seed)
        }
        _ => optimize_world_logic_patch(initial, version, env, false, steps, seed),
    }
}

fn count_circuit_diffs(a: &Circuit, b: &Circuit) -> usize {
    let mut diffs = 0usize;
    for (p, ba) in &a.blocks {
        if ba.is_air() {
            continue;
        }
        if b.blocks.get(p) != Some(ba) {
            diffs += 1;
        }
    }
    for (p, bb) in &b.blocks {
        if bb.is_air() {
            continue;
        }
        if !a.blocks.get(p).map(|x| !x.is_air()).unwrap_or(false) {
            diffs += 1;
        }
    }
    diffs
}

fn optimize_world_logic_patch(
    initial: &Circuit,
    version: MinecraftVersion,
    env: &WorldEnvironment,
    is_mob_farm_patch: bool,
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
    let scalar = |sp: &SpawnProofScore, mf: &MobFarmScore| -> f64 {
        if is_mob_farm_patch {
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
    let mut history = vec![WorldLogicHistoryPoint {
        evaluation: 1,
        score: best_val,
        metric: if is_mob_farm_patch {
            best_mf.creeper_spawns_per_hour
        } else {
            best_sp.spawnable_dark_cells as f64
        },
        note: "initial".into(),
    }];

    let mut slab_props = BTreeMap::new();
    slab_props.insert("type".into(), "bottom".into());
    let bottom_slab = Block::custom("stone_brick_slab", slab_props);
    let torch_blk = Block::custom("lantern", BTreeMap::new());
    let carpet_blk = Block::custom("gray_carpet", BTreeMap::new());

    let report_init = crate::world_logic::analyze_world_logic(&best, version, env);
    let mut target_cells: Vec<Pos> = if is_mob_farm_patch {
        report_init
            .spawn_cells
            .iter()
            .filter(|c| c.is_leak)
            .map(|c| c.pos)
            .collect()
    } else {
        report_init.spawn_cells.iter().map(|c| c.pos).collect()
    };

    let phase1_budget = steps.min(target_cells.len().saturating_mul(2).max(24));
    for _ in 0..phase1_budget {
        if !is_mob_farm_patch && best_sp.is_spawn_proof {
            break;
        }
        if is_mob_farm_patch && best_mf.exterior_leak_cells == 0 {
            break;
        }
        if target_cells.is_empty() {
            let rep = crate::world_logic::analyze_world_logic(&best, version, env);
            target_cells = if is_mob_farm_patch {
                rep.spawn_cells
                    .iter()
                    .filter(|c| c.is_leak)
                    .map(|c| c.pos)
                    .collect()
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
        let candidates: &[&Block] = if is_mob_farm_patch {
            &[&bottom_slab]
        } else {
            &[&torch_blk, &bottom_slab, &carpet_blk]
        };
        let mut chosen: Option<(Block, Option<SpawnProofScore>, Option<MobFarmScore>, f64)> = None;
        for &cblk in candidates {
            best.blocks.insert(pos, cblk.clone());
            let (sp_opt, mf_opt, v) = if is_mob_farm_patch {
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
            if let Some(sp) = sp_opt {
                best_sp = sp;
            }
            if let Some(mf) = mf_opt {
                best_mf = mf;
            }
            best_val = v;
            history.push(WorldLogicHistoryPoint {
                evaluation: evals,
                score: best_val,
                metric: if is_mob_farm_patch {
                    best_mf.exterior_leak_cells as f64
                } else {
                    best_sp.spawnable_dark_cells as f64
                },
                note: "patch".into(),
            });
        }
    }

    let mut kept = Vec::new();
    for pos in added_proof {
        let Some(old) = best.blocks.remove(&pos) else {
            continue;
        };
        evals += 1;
        if is_mob_farm_patch {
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

    if is_mob_farm_patch {
        best_sp = evaluate_spawn_proof(&best.blocks, version, env);
    } else {
        best_mf = evaluate_mob_farm(&best.blocks, version, env);
    }

    let blocks_changed = kept.len();
    WorldLogicOptimizeReport {
        objective: if is_mob_farm_patch {
            "mob_farm_patch".into()
        } else {
            "spawn_proof".into()
        },
        initial_spawn_proof: init_sp,
        best_spawn_proof: best_sp,
        initial_mob_farm: init_mf,
        best_mob_farm: best_mf,
        initial_crop_layout: None,
        best_crop_layout: None,
        initial_min_lights: None,
        best_min_lights: None,
        best_circuit: best,
        evaluations: evals,
        blocks_changed,
        history,
    }
}

fn is_farmland_blk(blk: &Block) -> bool {
    matches!(blk, Block::Custom { id, .. } if id.strip_prefix("minecraft:").unwrap_or(id) == "farmland")
}

fn crop_type_code(blk: &Block) -> Option<u8> {
    if let Block::Custom { id, .. } = blk {
        let clean = id.strip_prefix("minecraft:").unwrap_or(id);
        match clean {
            "wheat" => Some(0),
            "carrots" => Some(1),
            _ => None,
        }
    } else {
        None
    }
}

fn is_any_crop_blk(blk: &Block) -> bool {
    if let Block::Custom { id, .. } = blk {
        let clean = id.strip_prefix("minecraft:").unwrap_or(id);
        matches!(
            clean,
            "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "melon_stem"
                | "pumpkin_stem"
                | "torchflower_crop"
                | "pitcher_crop"
        )
    } else {
        false
    }
}

fn is_water_blk(blk: &Block) -> bool {
    if blk.is_water() {
        return true;
    }
    if let Block::Custom { id, props, .. } = blk {
        let clean = id.strip_prefix("minecraft:").unwrap_or(id);
        clean == "water"
            || clean == "bubble_column"
            || props.get("waterlogged").map(String::as_str) == Some("true")
    } else {
        false
    }
}

/// Fast, exact flat-grid crop-layout optimizer (`crop_layout` objective).
///
/// Chooses per-cell state (`0 = wheat`, `1 = carrots`, `2 = empty farmland`, `3 = water`)
/// to maximize analytical ripe crops per hour using exact Mojang `CropBlock.getGrowthSpeed`.
fn optimize_crop_layout(
    initial: &Circuit,
    version: MinecraftVersion,
    env: &WorldEnvironment,
    steps: usize,
    seed: u64,
) -> WorldLogicOptimizeReport {
    let init_sp = evaluate_spawn_proof(&initial.blocks, version, env);
    let init_mf = evaluate_mob_farm(&initial.blocks, version, env);
    let init_crop = evaluate_crop_layout(&initial.blocks, version, env);

    // Group farmland positions by Y layer to find editable crop plot cells.
    let mut y_bounds: BTreeMap<i32, (i32, i32, i32, i32)> = BTreeMap::new();
    for (&p, blk) in &initial.blocks {
        if is_farmland_blk(blk) {
            y_bounds
                .entry(p.y)
                .and_modify(|b| {
                    b.0 = b.0.min(p.x);
                    b.1 = b.1.max(p.x);
                    b.2 = b.2.min(p.z);
                    b.3 = b.3.max(p.z);
                })
                .or_insert((p.x, p.x, p.z, p.z));
        }
    }

    let mut plot_positions: Vec<Pos> = Vec::new();
    let mut init_states: Vec<u8> = Vec::new();
    for (&y, &(min_x, max_x, min_z, max_z)) in &y_bounds {
        for z in min_z..=max_z {
            for x in min_x..=max_x {
                let p = Pos::new(x, y, z);
                let above = p.offset(Dir::Up);
                if is_protected_pos(initial, p) || is_protected_pos(initial, above) {
                    continue;
                }
                let blk = initial.get(p);
                let ablk = initial.get(above);
                if !(ablk.is_air() || is_any_crop_blk(ablk)) {
                    continue;
                }
                if is_farmland_blk(blk) {
                    let st = crop_type_code(ablk).unwrap_or(2);
                    plot_positions.push(p);
                    init_states.push(st);
                } else if is_water_blk(blk) {
                    plot_positions.push(p);
                    init_states.push(3);
                }
            }
        }
    }

    let mut best_circuit = initial.clone();
    best_circuit.version = version;
    best_circuit.set_environment(env.clone());

    if plot_positions.is_empty() {
        return WorldLogicOptimizeReport {
            objective: "crop_layout".into(),
            initial_spawn_proof: init_sp.clone(),
            best_spawn_proof: init_sp,
            initial_mob_farm: init_mf.clone(),
            best_mob_farm: init_mf,
            initial_crop_layout: Some(init_crop.clone()),
            best_crop_layout: Some(init_crop),
            initial_min_lights: None,
            best_min_lights: None,
            best_circuit,
            evaluations: 1,
            blocks_changed: 0,
            history: vec![WorldLogicHistoryPoint {
                evaluation: 1,
                score: 0.0,
                metric: 0.0,
                note: "no editable farmland plot".into(),
            }],
        };
    }

    // Build fast flat-grid lookup over editable plot cells
    let light = compute_light_grid_with_water_opacity(
        &initial.blocks,
        env,
        version.rules().water_light_opacity,
    );
    let rticks_per_hour = 72_000.0 * (env.random_tick_speed as f64) / 4096.0;
    let factor = rticks_per_hour / 7.0;

    let n = plot_positions.len();
    let mut pos_to_idx: BTreeMap<Pos, usize> = BTreeMap::new();
    for (i, &p) in plot_positions.iter().enumerate() {
        pos_to_idx.insert(p, i);
    }

    // Group row/col indices for stripe moves (matching wheat.rs)
    let mut by_row: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
    let mut by_col: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
    for (i, &p) in plot_positions.iter().enumerate() {
        by_row.entry((p.y, p.z)).or_default().push(i);
        by_col.entry((p.y, p.x)).or_default().push(i);
    }
    let rows: Vec<Vec<usize>> = by_row.into_values().collect();
    let cols: Vec<Vec<usize>> = by_col.into_values().collect();

    // Precompute per-cell light eligibility, external water hydration, and 8-neighbor lookup
    let mut light_ok = vec![false; n];
    let mut ext_hydrated = vec![false; n];
    // For each cell i and 8 neighbors (dx,dz in -1..=1 excluding 0,0):
    // either Some(neighbor_idx) if in plot, or None with external (is_farmland, hydrated, crop_code)
    #[derive(Clone, Copy)]
    struct ExtNb {
        is_farmland: bool,
        hydrated: bool,
        crop_code: i8, // -1 none, 0 wheat, 1 carrots, 2 other
    }
    let mut nb_idx = vec![[-1i32; 8]; n];
    let mut nb_ext = vec![
        [ExtNb {
            is_farmland: false,
            hydrated: false,
            crop_code: -1,
        }; 8];
        n
    ];
    let mut water_reach: Vec<Vec<usize>> = vec![Vec::new(); n];

    const OFF8: [(i32, i32); 8] = [
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, -1),
        (1, -1),
        (1, 1),
        (-1, 1),
    ];

    for (i, &p) in plot_positions.iter().enumerate() {
        light_ok[i] = light.effective_light_at(p.offset(Dir::Up)) >= 9;

        // Check if water OUTSIDE editable plot hydrates p (dy in 0..=1, dx/dz in -4..=4)
        'ext_w: for dy in 0..=1 {
            for dx in -4..=4 {
                for dz in -4..=4 {
                    let wp = p.add(dx, dy, dz);
                    if dy == 0 && pos_to_idx.contains_key(&wp) {
                        continue;
                    }
                    if let Some(b) = initial.blocks.get(&wp) {
                        if is_water_blk(b) {
                            ext_hydrated[i] = true;
                            break 'ext_w;
                        }
                    }
                }
            }
        }

        // Precompute which plot cells are hydrated if cell i becomes water
        for (j, &q) in plot_positions.iter().enumerate() {
            if (p.y == q.y || p.y == q.y + 1)
                && (p.x - q.x).abs() <= 4
                && (p.z - q.z).abs() <= 4
            {
                water_reach[i].push(j);
            }
        }

        // 8 horizontal neighbors at same y
        for (k, &(dx, dz)) in OFF8.iter().enumerate() {
            let np = p.add(dx, 0, dz);
            if let Some(&j) = pos_to_idx.get(&np) {
                nb_idx[i][k] = j as i32;
            } else {
                let nblk = initial.get(np);
                let is_fm = is_farmland_blk(nblk);
                let hyd = is_fm && is_farmland_hydrated(&initial.blocks, np);
                let cc = match initial.get(np.offset(Dir::Up)) {
                    b if crop_type_code(b).is_some() => crop_type_code(b).unwrap() as i8,
                    b if is_any_crop_blk(b) => 2,
                    _ => -1,
                };
                nb_ext[i][k] = ExtNb {
                    is_farmland: is_fm,
                    hydrated: hyd,
                    crop_code: cc,
                };
            }
        }
    }

    // Wave 20 Perf P2.2: Exact 81-entry LUT over `eighth_f = round(f * 8)` (all exact Minecraft crop growth points `f = q * 0.25` and `f/2 = q * 0.125`, 0 float division/floor in SA inner loop!)
    let mut chance_lut = [0.0f64; 81];
    for e8 in 1..81usize {
        let fv = (e8 as f64) * 0.125;
        chance_lut[e8] = factor / ((25.0f64 / fv).floor() + 1.0f64);
    }

    let mut hyd_buf = vec![false; n];
    let eval_flat = |state: &[u8], hyd: &mut [bool]| -> f64 {
        hyd.copy_from_slice(&ext_hydrated);
        for (i, &st) in state.iter().enumerate() {
            if st == 3 {
                for &j in &water_reach[i] {
                    hyd[j] = true;
                }
            }
        }
        let mut total = 0.0;
        for i in 0..n {
            let st = state[i];
            if st >= 2 || !light_ok[i] {
                continue;
            }
            // Quarter-units (`f * 4`): base `1.0 + (3.0 | 1.0)` = `16 | 8`, each neighbor `+3 | +1` (max `16 + 24 = 40`).
            let mut fq: usize = if hyd[i] { 16 } else { 8 };
            let mut same_ew = false;
            let mut same_ns = false;
            let mut same_diag = false;

            for k in 0..8 {
                let j = nb_idx[i][k];
                let (is_fm, n_hyd, same) = if j >= 0 {
                    let ju = j as usize;
                    let nst = state[ju];
                    (nst != 3, hyd[ju], nst == st)
                } else {
                    let e = nb_ext[i][k];
                    (e.is_farmland, e.hydrated, e.crop_code == st as i8)
                };
                if is_fm {
                    fq += if n_hyd { 3 } else { 1 };
                }
                if same {
                    if k < 2 {
                        same_ew = true;
                    } else if k < 4 {
                        same_ns = true;
                    } else {
                        same_diag = true;
                    }
                }
            }
            let e8 = if (same_ew && same_ns) || same_diag { fq } else { fq << 1 };
            total += chance_lut[e8];
        }
        total
    };

    let init_flat = eval_flat(&init_states, &mut hyd_buf);
    let mut global_best = init_states.clone();
    let mut global_best_val = init_flat;
    let mut evals = 1usize;
    let mut history = vec![WorldLogicHistoryPoint {
        evaluation: 1,
        score: init_crop.ripe_crops_per_hour,
        metric: init_crop.ripe_crops_per_hour,
        note: "initial".into(),
    }];

    let mut rng = Rng::new(seed);
    let total_sa = steps.max(1);
    let num_restarts = (total_sa / 300).clamp(1, 8);
    let steps_per_restart = (total_sa / num_restarts).max(1);

    for restart in 0..num_restarts {
        let mut cur: Vec<u8> = match restart % 3 {
            0 => init_states.clone(),
            1 => (0..n).map(|_| rng.gen_range(4) as u8).collect(),
            _ => global_best.clone(),
        };
        let mut cur_val = eval_flat(&cur, &mut hyd_buf);
        evals += 1;
        if cur_val > global_best_val + 1e-9 {
            global_best_val = cur_val;
            global_best = cur.clone();
            history.push(WorldLogicHistoryPoint {
                evaluation: evals,
                score: global_best_val,
                metric: global_best_val,
                note: "restart_init".into(),
            });
        }

        let mut cand = vec![0u8; n];
        let mut water_cells: Vec<usize> = Vec::with_capacity(n);
        for step in 1..=steps_per_restart {
            if evals >= steps + 1 {
                break;
            }
            cand.copy_from_slice(&cur);
            let roll = rng.gen_f64();
            if roll < 0.25 && (!rows.is_empty() || !cols.is_empty()) {
                // Stripe move (row or column paint, matching wheat.rs)
                let use_row = !rows.is_empty() && (cols.is_empty() || rng.chance(0.5));
                let stripe = if use_row {
                    &rows[rng.gen_range(rows.len())]
                } else {
                    &cols[rng.gen_range(cols.len())]
                };
                let v = rng.gen_range(3) as u8;
                for &idx in stripe {
                    if cand[idx] != 3 {
                        cand[idx] = v;
                    }
                }
            } else if roll < 0.35 && (!rows.is_empty() || !cols.is_empty()) {
                // Alternating full-field stripe seed (preserving existing water)
                let use_row = !rows.is_empty() && (cols.is_empty() || rng.chance(0.5));
                let offset = rng.gen_range(2) as u8;
                let stripes = if use_row { &rows } else { &cols };
                for (si, stripe) in stripes.iter().enumerate() {
                    let v = ((si as u8) + offset) & 1;
                    for &idx in stripe {
                        if cand[idx] != 3 {
                            cand[idx] = v;
                        }
                    }
                }
            } else if roll < 0.48 {
                // Water relocation or toggle
                water_cells.clear();
                for (i, &s) in cand.iter().enumerate() {
                    if s == 3 {
                        water_cells.push(i);
                    }
                }
                if !water_cells.is_empty() && rng.chance(0.7) {
                    let wi = water_cells[rng.gen_range(water_cells.len())];
                    let target = rng.gen_range(n);
                    if target != wi {
                        cand[wi] = rng.gen_range(2) as u8;
                        cand[target] = 3;
                    }
                } else {
                    let idx = rng.gen_range(n);
                    cand[idx] = if cand[idx] == 3 {
                        rng.gen_range(2) as u8
                    } else {
                        3
                    };
                }
            } else {
                let k = 1 + rng.gen_range(3);
                for _ in 0..k {
                    let idx = rng.gen_range(n);
                    cand[idx] = rng.gen_range(4) as u8;
                }
            }

            let val = eval_flat(&cand, &mut hyd_buf);
            evals += 1;
            let frac = step as f64 / steps_per_restart as f64;
            let temp = 6.0 * (1.0 - frac).powi(2) + 0.001;
            if val >= cur_val || rng.gen_f64() < crate::detmath::exp((val - cur_val) / temp) {
                std::mem::swap(&mut cur, &mut cand);
                cur_val = val;
                if val > global_best_val + 1e-9 {
                    global_best_val = val;
                    global_best.copy_from_slice(&cur);
                    history.push(WorldLogicHistoryPoint {
                        evaluation: evals,
                        score: global_best_val,
                        metric: global_best_val,
                        note: "improve".into(),
                    });
                }
            }
        }
    }

    // Final deterministic 1-opt greedy coordinate-descent polish
    for _pass in 0..4 {
        let mut improved = false;
        for i in 0..n {
            let orig = global_best[i];
            let mut best_st = orig;
            let mut best_v = global_best_val;
            for st in 0u8..4u8 {
                if st == orig {
                    continue;
                }
                global_best[i] = st;
                let v = eval_flat(&global_best, &mut hyd_buf);
                evals += 1;
                if v > best_v + 1e-9 {
                    best_v = v;
                    best_st = st;
                }
            }
            global_best[i] = best_st;
            if best_st != orig {
                global_best_val = best_v;
                improved = true;
                history.push(WorldLogicHistoryPoint {
                    evaluation: evals,
                    score: global_best_val,
                    metric: global_best_val,
                    note: "polish".into(),
                });
            }
        }
        if !improved {
            break;
        }
    }

    // Materialize best layout onto best_circuit
    let mut fm_props = BTreeMap::new();
    fm_props.insert("moisture".into(), "0".into());
    let farmland_blk = Block::custom("farmland", fm_props);
    let mut age0 = BTreeMap::new();
    age0.insert("age".into(), "0".into());
    let wheat_blk = Block::custom("wheat", age0.clone());
    let carrots_blk = Block::custom("carrots", age0);
    let water_blk = Block::Fluid {
        kind: FluidKind::Water,
        level: 0,
    };

    let mut cand_circuit = initial.clone();
    cand_circuit.version = version;
    cand_circuit.set_environment(env.clone());
    for (i, &p) in plot_positions.iter().enumerate() {
        let above = p.offset(Dir::Up);
        match global_best[i] {
            0 => {
                cand_circuit.set(p, farmland_blk.clone());
                cand_circuit.set(above, wheat_blk.clone());
            }
            1 => {
                cand_circuit.set(p, farmland_blk.clone());
                cand_circuit.set(above, carrots_blk.clone());
            }
            2 => {
                cand_circuit.set(p, farmland_blk.clone());
                cand_circuit.blocks.remove(&above);
            }
            _ => {
                cand_circuit.set(p, water_blk.clone());
                cand_circuit.blocks.remove(&above);
            }
        }
    }

    // Fresh exact recomputation on final circuit
    let fresh_crop = evaluate_crop_layout(&cand_circuit.blocks, version, env);
    let (final_circuit, best_crop) = if fresh_crop.ripe_crops_per_hour >= init_crop.ripe_crops_per_hour - 1e-9 {
        (cand_circuit, fresh_crop)
    } else {
        (best_circuit, init_crop.clone())
    };
    let best_sp = evaluate_spawn_proof(&final_circuit.blocks, version, env);
    let best_mf = evaluate_mob_farm(&final_circuit.blocks, version, env);
    let blocks_changed = count_circuit_diffs(initial, &final_circuit);

    WorldLogicOptimizeReport {
        objective: "crop_layout".into(),
        initial_spawn_proof: init_sp,
        best_spawn_proof: best_sp,
        initial_mob_farm: init_mf,
        best_mob_farm: best_mf,
        initial_crop_layout: Some(init_crop),
        best_crop_layout: Some(best_crop),
        initial_min_lights: None,
        best_min_lights: None,
        best_circuit: final_circuit,
        evaluations: evals,
        blocks_changed,
        history,
    }
}

/// The way out of the chamber: the two cells above an open drop, a water channel or a hopper in the chamber floor.
/// A wall there scores just as well on paper, but no mob would ever reach the collection.
fn is_mob_farm_exit(circuit: &Circuit, pos: Pos, chamber_min_y: i32) -> bool {
    if pos.y < chamber_min_y || pos.y > chamber_min_y + 1 {
        return false;
    }
    if !circuit.get(Pos::new(pos.x, chamber_min_y, pos.z)).is_air() {
        return false;
    }
    let floor = circuit.get(Pos::new(pos.x, chamber_min_y - 1, pos.z));
    floor.is_air()
        || matches!(floor, Block::Fluid { .. } | Block::BubbleColumn { .. } | Block::Hopper { .. })
        || matches!(floor, Block::Custom { id, .. }
            if matches!(id.strip_prefix("minecraft:").unwrap_or(id), "water" | "bubble_column" | "hopper"))
}

/// How a block lets a creeper (1.7 blocks tall) through, as bits.
const WALK_FEET: u8 = 1; // the feet fit in this cell
const WALK_HEAD: u8 = 2; // the head fits in this cell
const WALK_FLOOR: u8 = 4; // it can stand on this block
const WALK_ROOF: u8 = 8; // anything at all, so the cells below are under a roof

fn walk_bits(blk: &Block) -> u8 {
    let roof = if blk.is_air() { 0 } else { WALK_ROOF };
    match blk.collision_y_range() {
        None => roof | WALK_FEET | WALK_HEAD,
        Some((lo, hi)) => {
            let feet = if hi <= 0.07 { WALK_FEET | WALK_HEAD } else { 0 };
            // a creeper on a carpet reaches 0.7625 into the cell above
            let head = if lo >= 0.77 { WALK_HEAD } else { 0 };
            let floor = if hi >= 0.99 { WALK_FLOOR } else { 0 };
            roof | feet | head | floor
        }
    }
}

/// Counts the roofed cells of the chamber where a creeper can stand but from where it can never walk to a way out.
/// The scorer only knows where creepers appear: on top of a pillar under a ceiling of trapdoors one appears too,
/// but it cannot duck under the trapdoors beside it, so it stays there and never drops anything.
struct MobFarmWalk {
    bx: usize,
    by: usize,
    bz: usize,
    /// Bits of the cells the search may not edit; `None` where the grid decides.
    fixed: Vec<Option<u8>>,
    /// Can a creeper stand on the block under the lowest layer?
    ground: Vec<bool>,
    exits: Vec<usize>,
    kinds: Vec<u8>,
    bits: Vec<u8>,
    seen: Vec<bool>,
    todo: Vec<usize>,
}

impl MobFarmWalk {
    fn stranded(&mut self, grid: &[u8]) -> usize {
        let layer = self.bx * self.bz;
        for (i, b) in self.bits.iter_mut().enumerate() {
            *b = self.fixed[i].unwrap_or_else(|| self.kinds[grid[i] as usize]);
        }
        let (bits, ground, by) = (&self.bits, &self.ground, self.by);
        let fits = |i: usize| {
            bits[i] & WALK_FEET != 0 && (i + layer >= by * layer || bits[i + layer] & WALK_HEAD != 0)
        };
        let stands = |i: usize| if i < layer { ground[i] } else { bits[i - layer] & WALK_FLOOR != 0 };
        self.seen.fill(false);
        self.todo.clear();
        for &e in &self.exits {
            if fits(e) {
                self.seen[e] = true;
                self.todo.push(e);
            }
        }
        // Backwards from the way out: who can step into this cell, and who falls into it?
        while let Some(i) = self.todo.pop() {
            let (x, z) = (i % self.bx, i / self.bx % self.bz);
            let beside = [
                (x > 0).then(|| i - 1),
                (x + 1 < self.bx).then(|| i + 1),
                (z > 0).then(|| i - self.bx),
                (z + 1 < self.bz).then(|| i + self.bx),
            ];
            for n in beside.into_iter().flatten() {
                if !self.seen[n] && fits(n) && stands(n) {
                    self.seen[n] = true;
                    self.todo.push(n);
                }
            }
            let up = i + layer;
            if up < self.by * layer && !self.seen[up] && fits(up) {
                self.seen[up] = true;
                self.todo.push(up);
            }
        }
        (0..self.by * layer)
            .filter(|&i| {
                !self.seen[i]
                    && fits(i)
                    && stands(i)
                    && (2..).map(|k| i + k * layer).take_while(|&j| j < bits.len()).any(|j| bits[j] & WALK_ROOF != 0)
            })
            .count()
    }
}

fn is_mob_farm_plumbing(circuit: &Circuit, pos: Pos, blk: &Block) -> bool {
    if is_protected_pos(circuit, pos) || circuit.inventories.contains_key(&pos) {
        return true;
    }
    match blk {
        Block::Dispenser { .. }
        | Block::Dropper { .. }
        | Block::Lever { .. }
        | Block::Button { .. }
        | Block::PressurePlate { .. }
        | Block::Tripwire { .. }
        | Block::Observer { .. }
        | Block::Repeater { .. }
        | Block::Comparator { .. }
        | Block::Dust { .. }
        | Block::Torch { .. }
        | Block::Piston { .. }
        | Block::PistonHead { .. }
        | Block::MovingPiston { .. }
        | Block::RedstoneBlock
        | Block::Fluid { .. }
        | Block::BubbleColumn { .. }
        | Block::Hopper { .. }
        | Block::Container { .. }
        | Block::Rail { .. }
        | Block::SculkSensor { .. }
        | Block::DaylightDetector { .. } => true,
        Block::Solid {
            material: Material::MagmaBlock,
        } => true,
        Block::Custom { id, props, .. } => {
            let clean = id.strip_prefix("minecraft:").unwrap_or(id);
            props.get("waterlogged").map(String::as_str) == Some("true")
                || matches!(
                    clean,
                    "water"
                        | "lava"
                        | "bubble_column"
                        | "hopper"
                        | "dispenser"
                        | "dropper"
                        | "lever"
                        | "rail"
                        | "powered_rail"
                        | "detector_rail"
                        | "activator_rail"
                        | "magma_block"
                        | "barrel"
                        | "chest"
                        | "trapped_chest"
                )
        }
        _ => false,
    }
}

/// True mob-farm structural search (`mob_farm` objective) using `IncrementalMobFarmEvaluator`.
///
/// Preserves all plumbing (dispensers, levers, fluids, hoppers, rails, containers, magma, ports),
/// forbids introducing exterior leaks or spider-allowed cells, searches structural roof/wall/trapdoor/carpet
/// improvements via deterministic single-threaded simulated annealing, and prunes redundant blocks.
fn optimize_mob_farm_search(
    initial: &Circuit,
    version: MinecraftVersion,
    env: &WorldEnvironment,
    steps: usize,
    seed: u64,
) -> WorldLogicOptimizeReport {
    let init_sp = evaluate_spawn_proof(&initial.blocks, version, env);
    let init_mf = evaluate_mob_farm(&initial.blocks, version, env);

    let mut best_circuit = initial.clone();
    best_circuit.version = version;
    best_circuit.set_environment(env.clone());

    let Some(bounds) = initial.bounds() else {
        return WorldLogicOptimizeReport {
            objective: "mob_farm".into(),
            initial_spawn_proof: init_sp.clone(),
            best_spawn_proof: init_sp,
            initial_mob_farm: init_mf.clone(),
            best_mob_farm: init_mf,
            initial_crop_layout: None,
            best_crop_layout: None,
            initial_min_lights: None,
            best_min_lights: None,
            best_circuit,
            evaluations: 1,
            blocks_changed: 0,
            history: vec![],
        };
    };

    // Determine editable chamber region above foundation/collection plumbing
    let init_rep = crate::world_logic::analyze_world_logic(initial, version, env);
    let chamber_min_y = init_rep
        .spawn_cells
        .iter()
        .filter(|c| !c.is_leak)
        .map(|c| c.pos.y)
        .min()
        .unwrap_or_else(|| (bounds.min.y + 1).min(bounds.max.y));

    let mut ex_min = i32::MAX;
    let mut ex_max = i32::MIN;
    let mut ez_min = i32::MAX;
    let mut ez_max = i32::MIN;
    for (&p, blk) in &initial.blocks {
        if blk.is_air() || p.y < chamber_min_y || is_mob_farm_plumbing(initial, p, blk) {
            continue;
        }
        ex_min = ex_min.min(p.x);
        ex_max = ex_max.max(p.x);
        ez_min = ez_min.min(p.z);
        ez_max = ez_max.max(p.z);
    }
    if ex_min > ex_max {
        ex_min = bounds.min.x;
        ex_max = bounds.max.x;
        ez_min = bounds.min.z;
        ez_max = bounds.max.z;
    }
    let ey_min = chamber_min_y;
    let ey_max = bounds.max.y;

    // Build block palette: 0 = Air, 1.. = distinct editable block kinds
    let mut palette: Vec<Block> = vec![Block::Air];
    let mut add_palette = |b: Block| -> usize {
        if let Some(i) = palette.iter().position(|x| x == &b) {
            i
        } else {
            palette.push(b);
            palette.len() - 1
        }
    };

    let mut td_props = BTreeMap::new();
    td_props.insert("half".into(), "top".into());
    td_props.insert("open".into(), "false".into());
    td_props.insert("facing".into(), "north".into());
    let trapdoor_id = add_palette(Block::custom("spruce_trapdoor", td_props)) as u8;
    let carpet_id = add_palette(Block::custom("gray_carpet", BTreeMap::new())) as u8;
    let mut slab_props = BTreeMap::new();
    slab_props.insert("type".into(), "bottom".into());
    let bottom_slab_id = add_palette(Block::custom("stone_brick_slab", slab_props)) as u8;
    let default_solid_id = add_palette(Block::custom("stone_bricks", BTreeMap::new())) as u8;

    // Collect existing non-plumbing block types in editable box
    for (&p, blk) in &initial.blocks {
        if !blk.is_air()
            && p.x >= ex_min
            && p.x <= ex_max
            && p.y >= ey_min
            && p.y <= ey_max
            && p.z >= ez_min
            && p.z <= ez_max
            && !is_mob_farm_plumbing(initial, p, blk)
        {
            add_palette(blk.clone());
        }
    }

    // Build editable box grid (indexed by (y-ey_min, z-ez_min, x-ex_min))
    let bx = (ex_max - ex_min + 1) as usize;
    let by = (ey_max - ey_min + 1) as usize;
    let bz = (ez_max - ez_min + 1) as usize;
    let box_len = bx * by * bz;
    let bidx = |x: i32, y: i32, z: i32| -> usize {
        ((y - ey_min) as usize * bz + (z - ez_min) as usize) * bx + (x - ex_min) as usize
    };

    let mut editable_mask = vec![false; box_len];
    let mut editable_cells: Vec<(usize, Pos)> = Vec::new();
    let mut cur_grid = vec![0u8; box_len];
    for y in ey_min..=ey_max {
        for z in ez_min..=ez_max {
            for x in ex_min..=ex_max {
                let p = Pos::new(x, y, z);
                let blk = initial.get(p);
                let idx = bidx(x, y, z);
                if is_mob_farm_plumbing(initial, p, blk) {
                    continue;
                }
                let enclosed = x > ex_min && x < ex_max && z > ez_min && z < ez_max;
                if enclosed && is_mob_farm_exit(initial, p, chamber_min_y) {
                    continue;
                }
                editable_mask[idx] = true;
                editable_cells.push((idx, p));
                let pid = if blk.is_air() {
                    0u8
                } else {
                    palette.iter().position(|b| b == blk).unwrap_or(0) as u8
                };
                cur_grid[idx] = pid;
            }
        }
    }

    if editable_cells.is_empty() {
        return WorldLogicOptimizeReport {
            objective: "mob_farm".into(),
            initial_spawn_proof: init_sp.clone(),
            best_spawn_proof: init_sp,
            initial_mob_farm: init_mf.clone(),
            best_mob_farm: init_mf,
            initial_crop_layout: None,
            best_crop_layout: None,
            initial_min_lights: None,
            best_min_lights: None,
            best_circuit,
            evaluations: 1,
            blocks_changed: 0,
            history: vec![],
        };
    }

    let mut evaluator = IncrementalMobFarmEvaluator::new(&initial.blocks, version, env);
    let mut evals = 1usize;

    let mut walk = MobFarmWalk {
        bx,
        by,
        bz,
        fixed: vec![None; box_len],
        ground: vec![false; bx * bz],
        exits: vec![],
        kinds: palette.iter().map(walk_bits).collect(),
        bits: vec![0; box_len],
        seen: vec![false; box_len],
        todo: vec![],
    };
    for y in ey_min..=ey_max {
        for z in ez_min..=ez_max {
            for x in ex_min..=ex_max {
                let (p, idx) = (Pos::new(x, y, z), bidx(x, y, z));
                if !editable_mask[idx] {
                    walk.fixed[idx] = Some(walk_bits(initial.get(p)));
                }
                if y == ey_min {
                    walk.ground[idx] = walk_bits(initial.get(Pos::new(x, y - 1, z))) & WALK_FLOOR != 0;
                    if is_mob_farm_exit(initial, p, ey_min) {
                        walk.exits.push(idx);
                    }
                }
            }
        }
    }
    // A chamber without a way out in its floor (a killing floor, say) has no such rule.
    let max_allowed_stranded = if walk.exits.is_empty() { usize::MAX } else { walk.stranded(&cur_grid) };

    let max_allowed_leaks = init_mf.exterior_leak_cells;
    let max_allowed_spiders = init_mf.spider_allowed_cells;
    // Cells where something taller than a creeper fits as well. Under a low ceiling it cannot walk out
    // and stands in the creepers' way.
    let others = |mf: &MobFarmScore| mf.interior_spawn_cells.saturating_sub(mf.creeper_only_cells);
    let max_allowed_others = others(&init_mf);

    let score_of = |mf: &MobFarmScore| -> f64 {
        mf.creeper_farm_score + mf.estimated_spawns_per_hour * 0.05 - (mf.block_count as f64) * 0.15
    };
    let is_feasible = |mf: &MobFarmScore| -> bool {
        mf.exterior_leak_cells <= max_allowed_leaks
            && mf.spider_allowed_cells <= max_allowed_spiders
            && others(mf) <= max_allowed_others
    };

    let mut cur_mf = evaluator.evaluate();
    let mut cur_score = score_of(&cur_mf);
    let mut best_grid = cur_grid.clone();
    let mut best_mf = cur_mf.clone();
    let mut best_score = cur_score;

    let mut history = vec![WorldLogicHistoryPoint {
        evaluation: 1,
        score: best_score,
        metric: best_mf.creeper_spawns_per_hour,
        note: format!(
            "initial ({:.1}/h, {} blk)",
            best_mf.creeper_spawns_per_hour, best_mf.block_count
        ),
    }];

    // Helper to apply a batch of edits (idx, pos, new_pid) to cur_grid + evaluator, recording undo
    let mut undo_buf: Vec<(usize, Pos, u8)> = Vec::with_capacity(128);
    let mut rng = Rng::new(seed);
    let non_air_kinds = palette.len() - 1;
    let restart_interval = (steps / 4).clamp(400, 2000);

    for step in 1..=steps {
        undo_buf.clear();
        let roll = rng.gen_f64();

        if roll < 0.08 && by >= 2 {
            // Structural move A: shift layer y+1 down into y (discovers roof lowering!)
            let y = rng.gen_i32(ey_min, ey_max - 1);
            for z in ez_min..=ez_max {
                for x in ex_min..=ex_max {
                    let dst = bidx(x, y, z);
                    if !editable_mask[dst] {
                        continue;
                    }
                    let src = bidx(x, y + 1, z);
                    let npid = if editable_mask[src] { cur_grid[src] } else { 0 };
                    if cur_grid[dst] != npid {
                        let p = Pos::new(x, y, z);
                        undo_buf.push((dst, p, cur_grid[dst]));
                        cur_grid[dst] = npid;
                        evaluator.set_block(p, &palette[npid as usize]);
                    }
                }
            }
        } else if roll < 0.18 && by >= 2 {
            // Structural move B: lower a full ceiling onto layer y (either keeping/placing solid
            // opaque roof blocks OR converting to bottom slabs) and clear layer y+1 above.
            let y = rng.gen_i32(ey_min + 1, ey_max);
            let use_solid_roof = rng.chance(0.5);
            let roof_pid = if use_solid_roof {
                default_solid_id
            } else {
                bottom_slab_id
            };
            for z in ez_min..=ez_max {
                for x in ex_min..=ex_max {
                    let idx = bidx(x, y, z);
                    if editable_mask[idx] && cur_grid[idx] != 0 && cur_grid[idx] != roof_pid {
                        let b = &palette[cur_grid[idx] as usize];
                        let is_roof_candidate = crate::world_logic::block_light_opacity(b) >= 15
                            || (use_solid_roof && cur_grid[idx] == bottom_slab_id);
                        if is_roof_candidate {
                            let p = Pos::new(x, y, z);
                            undo_buf.push((idx, p, cur_grid[idx]));
                            cur_grid[idx] = roof_pid;
                            evaluator.set_block(p, &palette[roof_pid as usize]);
                        }
                    }
                    if y + 1 <= ey_max {
                        let up_idx = bidx(x, y + 1, z);
                        if editable_mask[up_idx] && cur_grid[up_idx] != 0 {
                            let up_p = Pos::new(x, y + 1, z);
                            undo_buf.push((up_idx, up_p, cur_grid[up_idx]));
                            cur_grid[up_idx] = 0;
                            evaluator.set_block(up_p, &Block::Air);
                        }
                    }
                }
            }
        } else if roll < 0.36 && by >= 3 {
            // Structural move C: column-targeted creeper-cell move at any feasible height y0 in ey_min..=ey_max-2
            let x = rng.gen_i32(ex_min, ex_max);
            let z = rng.gen_i32(ez_min, ez_max);
            let y0 = if by >= 4 && rng.chance(0.40) {
                rng.gen_i32(ey_min, ey_max - 2)
            } else {
                ey_min
            };
            let i0 = bidx(x, y0, z);
            let i1 = bidx(x, y0 + 1, z);
            let i2 = bidx(x, y0 + 2, z);
            let mode = rng.gen_range(3);
            let cap_pid = if rng.chance(0.5) {
                default_solid_id
            } else {
                bottom_slab_id
            };
            if y0 > ey_min && mode < 2 {
                let ib = bidx(x, y0 - 1, z);
                if editable_mask[ib] && cur_grid[ib] != default_solid_id {
                    let pb = Pos::new(x, y0 - 1, z);
                    undo_buf.push((ib, pb, cur_grid[ib]));
                    cur_grid[ib] = default_solid_id;
                    evaluator.set_block(pb, &palette[default_solid_id as usize]);
                }
                // Seal adjacent cells at the elevated trapdoor layer (y0+1) if they are slabs/air
                // so directional daylight cannot leak sideways through neighboring roof slabs!
                for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = x + dx;
                    let nz = z + dz;
                    if nx >= ex_min && nx <= ex_max && nz >= ez_min && nz <= ez_max {
                        let ni = bidx(nx, y0 + 1, nz);
                        if editable_mask[ni] && cur_grid[ni] != trapdoor_id && cur_grid[ni] != default_solid_id {
                            let cur_b = &palette[cur_grid[ni] as usize];
                            if crate::world_logic::block_light_opacity(cur_b) < 15 {
                                let np = Pos::new(nx, y0 + 1, nz);
                                undo_buf.push((ni, np, cur_grid[ni]));
                                cur_grid[ni] = default_solid_id;
                                evaluator.set_block(np, &palette[default_solid_id as usize]);
                            }
                        }
                    }
                }
            }
            let desired: [(usize, i32, u8); 3] = match mode {
                0 => [
                    (i0, y0, 0),
                    (i1, y0 + 1, trapdoor_id),
                    (i2, y0 + 2, cap_pid),
                ],
                1 => [
                    (i0, y0, carpet_id),
                    (i1, y0 + 1, trapdoor_id),
                    (i2, y0 + 2, cap_pid),
                ],
                _ => [
                    (i0, y0, default_solid_id),
                    (i1, y0 + 1, default_solid_id),
                    (i2, y0 + 2, cap_pid),
                ],
            };
            for (ci, cy, npid) in desired {
                if editable_mask[ci] && cur_grid[ci] != npid {
                    let p = Pos::new(x, cy, z);
                    undo_buf.push((ci, p, cur_grid[ci]));
                    cur_grid[ci] = npid;
                    evaluator.set_block(p, &palette[npid as usize]);
                }
            }
            if y0 + 3 <= ey_max {
                let i3 = bidx(x, y0 + 3, z);
                if editable_mask[i3] && cur_grid[i3] != 0 {
                    let p3 = Pos::new(x, y0 + 3, z);
                    undo_buf.push((i3, p3, cur_grid[i3]));
                    cur_grid[i3] = 0;
                    evaluator.set_block(p3, &Block::Air);
                }
            }
        } else if roll < 0.50 {
            // Structural move D: swap two cells on the same horizontal layer (relocates carpets/walls atomically!)
            let y = rng.gen_i32(ey_min, ey_max);
            let x1 = rng.gen_i32(ex_min, ex_max);
            let z1 = rng.gen_i32(ez_min, ez_max);
            let x2 = rng.gen_i32(ex_min, ex_max);
            let z2 = rng.gen_i32(ez_min, ez_max);
            let i1 = bidx(x1, y, z1);
            let i2 = bidx(x2, y, z2);
            if i1 != i2 && editable_mask[i1] && editable_mask[i2] && cur_grid[i1] != cur_grid[i2] {
                let p1 = Pos::new(x1, y, z1);
                let p2 = Pos::new(x2, y, z2);
                let b1 = cur_grid[i1];
                let b2 = cur_grid[i2];
                undo_buf.push((i1, p1, b1));
                undo_buf.push((i2, p2, b2));
                cur_grid[i1] = b2;
                cur_grid[i2] = b1;
                evaluator.set_block(p1, &palette[b2 as usize]);
                evaluator.set_block(p2, &palette[b1 as usize]);
            }
        } else {
            // Standard 1..=3 cell mutation (air or palette block)
            let k = 1 + rng.gen_range(3);
            for _ in 0..k {
                let (idx, p) = editable_cells[rng.gen_range(editable_cells.len())];
                let npid = if rng.chance(0.38) {
                    0u8
                } else {
                    (1 + rng.gen_range(non_air_kinds)) as u8
                };
                if cur_grid[idx] != npid {
                    undo_buf.push((idx, p, cur_grid[idx]));
                    cur_grid[idx] = npid;
                    evaluator.set_block(p, &palette[npid as usize]);
                }
            }
        }

        if undo_buf.is_empty() {
            continue;
        }

        evals += 1;
        let scored = (walk.stranded(&cur_grid) <= max_allowed_stranded).then(|| {
            let mf = evaluator.evaluate();
            let sc = score_of(&mf);
            (mf, sc)
        });
        let cycle_len = restart_interval.max(1) as f64;
        let cycle_frac = ((step - 1) % restart_interval.max(1)) as f64 / cycle_len;
        let temp = 24.0 * (1.0 - cycle_frac).powi(2) + 0.05;

        let accepted =
            scored.filter(|(_, sc)| *sc >= cur_score || rng.gen_f64() < crate::detmath::exp((sc - cur_score) / temp));
        if let Some((mf, sc)) = accepted {
            cur_mf = mf;
            cur_score = sc;
            let better_best = is_feasible(&cur_mf)
                && (cur_mf.creeper_spawns_per_hour > best_mf.creeper_spawns_per_hour + 1e-6
                    || (cur_mf.creeper_spawns_per_hour >= best_mf.creeper_spawns_per_hour - 1e-6
                        && cur_score > best_score + 1e-6));
            if better_best {
                best_mf = cur_mf.clone();
                best_score = cur_score;
                best_grid.copy_from_slice(&cur_grid);
                history.push(WorldLogicHistoryPoint {
                    evaluation: evals,
                    score: best_score,
                    metric: best_mf.creeper_spawns_per_hour,
                    note: format!(
                        "search ({:.1}/h, {} blk, {} cells, span {:.1})",
                        best_mf.creeper_spawns_per_hour,
                        best_mf.block_count,
                        best_mf.creeper_only_cells,
                        best_mf.avg_heightmap_span
                    ),
                });
            }
        } else {
            // Undo in reverse order
            for &(idx, p, old_pid) in undo_buf.iter().rev() {
                cur_grid[idx] = old_pid;
                evaluator.set_block(p, &palette[old_pid as usize]);
            }
        }

        // Periodic restart back to global best
        if step % restart_interval == 0 {
            for &(idx, p) in &editable_cells {
                if cur_grid[idx] != best_grid[idx] {
                    cur_grid[idx] = best_grid[idx];
                    evaluator.set_block(p, &palette[best_grid[idx] as usize]);
                }
            }
            cur_score = best_score;
        }
    }

    // Load global best into evaluator for deterministic polish + top-down pruning
    for &(idx, p) in &editable_cells {
        if cur_grid[idx] != best_grid[idx] {
            cur_grid[idx] = best_grid[idx];
            evaluator.set_block(p, &palette[best_grid[idx] as usize]);
        }
    }
    best_mf = evaluator.evaluate();
    best_score = score_of(&best_mf);

    // Deterministic greedy column + single-cell polish (discovers clean elevated spawn columns & optimal spider blockers)
    for _polish in 0..2 {
        let mut improved = false;
        // 1. Column polish: try clean creeper-spawn column templates at each (x, z) and y0
        if by >= 3 {
            for z in ez_min..=ez_max {
                for x in ex_min..=ex_max {
                    for y0 in ey_min..=(ey_max - 2) {
                        for mode in 0..2 {
                            for cap_pid in [bottom_slab_id, default_solid_id] {
                                undo_buf.clear();
                                if y0 > ey_min {
                                    let ib = bidx(x, y0 - 1, z);
                                    if editable_mask[ib] && best_grid[ib] != default_solid_id {
                                        let pb = Pos::new(x, y0 - 1, z);
                                        undo_buf.push((ib, pb, best_grid[ib]));
                                        best_grid[ib] = default_solid_id;
                                        evaluator.set_block(pb, &palette[default_solid_id as usize]);
                                    }
                                    for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                                        let nx = x + dx;
                                        let nz = z + dz;
                                        if nx >= ex_min && nx <= ex_max && nz >= ez_min && nz <= ez_max {
                                            let ni = bidx(nx, y0 + 1, nz);
                                            if editable_mask[ni]
                                                && best_grid[ni] != trapdoor_id
                                                && best_grid[ni] != default_solid_id
                                            {
                                                let cur_b = &palette[best_grid[ni] as usize];
                                                if crate::world_logic::block_light_opacity(cur_b) < 15 {
                                                    let np = Pos::new(nx, y0 + 1, nz);
                                                    undo_buf.push((ni, np, best_grid[ni]));
                                                    best_grid[ni] = default_solid_id;
                                                    evaluator.set_block(np, &palette[default_solid_id as usize]);
                                                }
                                            }
                                        }
                                    }
                                }
                                let desired = if mode == 0 {
                                    [
                                        (bidx(x, y0, z), y0, 0u8),
                                        (bidx(x, y0 + 1, z), y0 + 1, trapdoor_id),
                                        (bidx(x, y0 + 2, z), y0 + 2, cap_pid),
                                    ]
                                } else {
                                    [
                                        (bidx(x, y0, z), y0, carpet_id),
                                        (bidx(x, y0 + 1, z), y0 + 1, trapdoor_id),
                                        (bidx(x, y0 + 2, z), y0 + 2, cap_pid),
                                    ]
                                };
                                for (ci, cy, npid) in desired {
                                    if editable_mask[ci] && best_grid[ci] != npid {
                                        let p = Pos::new(x, cy, z);
                                        undo_buf.push((ci, p, best_grid[ci]));
                                        best_grid[ci] = npid;
                                        evaluator.set_block(p, &palette[npid as usize]);
                                    }
                                }
                                if y0 + 3 <= ey_max {
                                    let i3 = bidx(x, y0 + 3, z);
                                    if editable_mask[i3] && best_grid[i3] != 0 {
                                        let p3 = Pos::new(x, y0 + 3, z);
                                        undo_buf.push((i3, p3, best_grid[i3]));
                                        best_grid[i3] = 0;
                                        evaluator.set_block(p3, &Block::Air);
                                    }
                                }
                                if undo_buf.is_empty() {
                                    continue;
                                }
                                let mf = evaluator.evaluate();
                                evals += 1;
                                let sc = score_of(&mf);
                                let better = is_feasible(&mf)
                                    && walk.stranded(&best_grid) <= max_allowed_stranded
                                    && (mf.creeper_spawns_per_hour
                                        > best_mf.creeper_spawns_per_hour + 1e-6
                                        || (mf.creeper_spawns_per_hour
                                            >= best_mf.creeper_spawns_per_hour - 1e-6
                                            && sc > best_score + 1e-6));
                                if better {
                                    best_mf = mf;
                                    best_score = sc;
                                    improved = true;
                                } else {
                                    for &(idx, p, old_pid) in undo_buf.iter().rev() {
                                        best_grid[idx] = old_pid;
                                        evaluator.set_block(p, &palette[old_pid as usize]);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        // 2. Single-cell polish over palette
        for &(idx, p) in &editable_cells {
            let orig = best_grid[idx];
            let mut best_pid = orig;
            let mut local_mf = best_mf.clone();
            let mut local_sc = best_score;
            for pid in 0..(palette.len() as u8) {
                if pid == orig {
                    continue;
                }
                evaluator.set_block(p, &palette[pid as usize]);
                let mf = evaluator.evaluate();
                evals += 1;
                let sc = score_of(&mf);
                best_grid[idx] = pid;
                let walks = walk.stranded(&best_grid) <= max_allowed_stranded;
                best_grid[idx] = orig;
                let better = is_feasible(&mf)
                    && walks
                    && (mf.creeper_spawns_per_hour > local_mf.creeper_spawns_per_hour + 1e-6
                        || (mf.creeper_spawns_per_hour >= local_mf.creeper_spawns_per_hour - 1e-6
                            && sc > local_sc + 1e-6));
                if better {
                    best_pid = pid;
                    local_mf = mf;
                    local_sc = sc;
                }
            }
            if best_pid != orig {
                best_grid[idx] = best_pid;
                evaluator.set_block(p, &palette[best_pid as usize]);
                best_mf = local_mf;
                best_score = local_sc;
                improved = true;
            } else {
                evaluator.set_block(p, &palette[orig as usize]);
            }
        }
        if improved {
            history.push(WorldLogicHistoryPoint {
                evaluation: evals,
                score: best_score,
                metric: best_mf.creeper_spawns_per_hour,
                note: format!(
                    "polish ({:.1}/h, {} blk, {} cells, span {:.1})",
                    best_mf.creeper_spawns_per_hour,
                    best_mf.block_count,
                    best_mf.creeper_only_cells,
                    best_mf.avg_heightmap_span
                ),
            });
        } else {
            break;
        }
    }

    // Deterministic top-down pruning: remove every block that does not reduce spawn rate or break constraints
    let mut prune_order = editable_cells.clone();
    prune_order.sort_by(|a, b| {
        b.1.y
            .cmp(&a.1.y)
            .then_with(|| a.1.x.cmp(&b.1.x))
            .then_with(|| a.1.z.cmp(&b.1.z))
    });
    for _pass in 0..4 {
        let mut removed_any = false;
        for &(idx, p) in &prune_order {
            let old_pid = best_grid[idx];
            if old_pid == 0 {
                continue;
            }
            evaluator.set_block(p, &Block::Air);
            let mf = evaluator.evaluate();
            evals += 1;
            best_grid[idx] = 0;
            let walks = walk.stranded(&best_grid) <= max_allowed_stranded;
            best_grid[idx] = old_pid;
            if walks
                && mf.exterior_leak_cells <= best_mf.exterior_leak_cells
                && mf.spider_allowed_cells <= best_mf.spider_allowed_cells
                && others(&mf) <= max_allowed_others
                && mf.creeper_spawns_per_hour >= best_mf.creeper_spawns_per_hour - 1e-6
                && mf.estimated_spawns_per_hour >= best_mf.estimated_spawns_per_hour - 1e-6
            {
                best_grid[idx] = 0;
                best_mf = mf;
                best_score = score_of(&best_mf);
                removed_any = true;
            } else {
                evaluator.set_block(p, &palette[old_pid as usize]);
            }
        }
        if removed_any {
            history.push(WorldLogicHistoryPoint {
                evaluation: evals,
                score: best_score,
                metric: best_mf.creeper_spawns_per_hour,
                note: format!(
                    "prune ({:.1}/h, {} blk)",
                    best_mf.creeper_spawns_per_hour, best_mf.block_count
                ),
            });
        } else {
            break;
        }
    }

    // Materialize best circuit from best_grid
    for &(idx, p) in &editable_cells {
        let pid = best_grid[idx];
        if pid == 0 {
            best_circuit.blocks.remove(&p);
        } else {
            best_circuit.set(p, palette[pid as usize].clone());
        }
    }

    // Fresh exact recomputation from scratch
    let fresh_mf = evaluate_mob_farm(&best_circuit.blocks, version, env);
    let fresh_sp = evaluate_spawn_proof(&best_circuit.blocks, version, env);
    let blocks_changed = count_circuit_diffs(initial, &best_circuit);

    WorldLogicOptimizeReport {
        objective: "mob_farm".into(),
        initial_spawn_proof: init_sp,
        best_spawn_proof: fresh_sp,
        initial_mob_farm: init_mf,
        best_mob_farm: fresh_mf,
        initial_crop_layout: None,
        best_crop_layout: None,
        initial_min_lights: None,
        best_min_lights: None,
        best_circuit,
        evaluations: evals,
        blocks_changed,
        history,
    }
}

/// Fewest-lanterns spawn-proofing optimizer (`min_lights` objective).
///
/// Uses `IncrementalLightCoverEvaluator` (exact local-BFS light superposition) with greedy set cover
/// followed by WalkSAT / dynamic-cell-weighting k-reduction local search.
/// Never removes or replaces existing blocks unless `opts.allow_replace_blocks == true`.
fn optimize_min_lights(
    initial: &Circuit,
    version: MinecraftVersion,
    env: &WorldEnvironment,
    steps: usize,
    seed: u64,
    opts: &WorldLogicOptimizeOptions,
) -> WorldLogicOptimizeReport {
    let init_sp = evaluate_spawn_proof(&initial.blocks, version, env);
    let init_mf = evaluate_mob_farm(&initial.blocks, version, env);
    let init_ml = MinLightsScore {
        spawnable_dark_cells: init_sp.spawnable_dark_cells,
        lanterns_placed: 0,
        total_light_sources: init_sp.light_sources_used,
        is_spawn_proof: init_sp.is_spawn_proof,
    };

    let mut best_circuit = initial.clone();
    best_circuit.version = version;
    best_circuit.set_environment(env.clone());

    if init_sp.is_spawn_proof {
        return WorldLogicOptimizeReport {
            objective: "min_lights".into(),
            initial_spawn_proof: init_sp.clone(),
            best_spawn_proof: init_sp,
            initial_mob_farm: init_mf.clone(),
            best_mob_farm: init_mf,
            initial_crop_layout: None,
            best_crop_layout: None,
            initial_min_lights: Some(init_ml.clone()),
            best_min_lights: Some(init_ml),
            best_circuit,
            evaluations: 1,
            blocks_changed: 0,
            history: vec![WorldLogicHistoryPoint {
                evaluation: 1,
                score: 0.0,
                metric: 0.0,
                note: "already spawn-proof".into(),
            }],
        };
    }

    let Some(bounds) = initial.bounds() else {
        return WorldLogicOptimizeReport {
            objective: "min_lights".into(),
            initial_spawn_proof: init_sp.clone(),
            best_spawn_proof: init_sp,
            initial_mob_farm: init_mf.clone(),
            best_mob_farm: init_mf,
            initial_crop_layout: None,
            best_crop_layout: None,
            initial_min_lights: Some(init_ml.clone()),
            best_min_lights: Some(init_ml),
            best_circuit,
            evaluations: 1,
            blocks_changed: 0,
            history: vec![],
        };
    };

    // Collect valid candidate lantern spots
    let mut spots: Vec<(Pos, bool)> = Vec::new(); // (pos, is_hanging)
    for y in bounds.min.y..=(bounds.max.y + 1) {
        for z in bounds.min.z..=bounds.max.z {
            for x in bounds.min.x..=bounds.max.x {
                let p = Pos::new(x, y, z);
                if is_protected_pos(initial, p) {
                    continue;
                }
                let cur = initial.get(p);
                let is_air = cur.is_air();
                if !is_air && !opts.allow_replace_blocks {
                    continue;
                }
                if !is_air && is_mob_farm_plumbing(initial, p, cur) {
                    continue;
                }
                let below = initial.get(p.offset(Dir::Down));
                let above = initial.get(p.offset(Dir::Up));
                let standing_ok = !below.is_air() && !below.is_water() && !matches!(below, Block::Fluid { .. });
                let hanging_ok = !above.is_air() && above.is_collidable();
                if standing_ok {
                    spots.push((p, false));
                } else if hanging_ok {
                    spots.push((p, true));
                }
            }
        }
    }

    let mut cover_eval = IncrementalLightCoverEvaluator::new(&initial.blocks, version, env);
    let num_dark = cover_eval.dark_cell_count();
    let num_spots = spots.len();

    if num_dark == 0 || num_spots == 0 {
        return WorldLogicOptimizeReport {
            objective: "min_lights".into(),
            initial_spawn_proof: init_sp.clone(),
            best_spawn_proof: init_sp,
            initial_mob_farm: init_mf.clone(),
            best_mob_farm: init_mf,
            initial_crop_layout: None,
            best_crop_layout: None,
            initial_min_lights: Some(init_ml.clone()),
            best_min_lights: Some(init_ml),
            best_circuit,
            evaluations: 1,
            blocks_changed: 0,
            history: vec![],
        };
    }

    // Precompute exact coverage list for each spot using IncrementalLightCoverEvaluator
    let mut spot_cov: Vec<Vec<u32>> = Vec::with_capacity(num_spots);
    let mut dark_to_spots: Vec<Vec<usize>> = vec![Vec::new(); num_dark];
    let mut xz_to_spots: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();

    for (si, &(p, _)) in spots.iter().enumerate() {
        let cov = cover_eval.covered_by_lantern(p);
        for &d in &cov {
            dark_to_spots[d as usize].push(si);
        }
        xz_to_spots.entry((p.x, p.z)).or_default().push(si);
        spot_cov.push(cov);
    }

    let mut evals = 1usize;
    let mut history = vec![WorldLogicHistoryPoint {
        evaluation: 1,
        score: -(init_sp.spawnable_dark_cells as f64) * 1000.0,
        metric: init_sp.spawnable_dark_cells as f64,
        note: format!("initial ({} dark cells)", init_sp.spawnable_dark_cells),
    }];

    // Phase 1: Deterministic Greedy Set Cover
    let mut covered = vec![false; num_dark];
    let mut remaining = num_dark;
    let mut greedy: Vec<usize> = Vec::new();
    let mut gains: Vec<usize> = spot_cov.iter().map(|c| c.len()).collect();

    while remaining > 0 {
        let mut best_si = None;
        let mut best_gain = 0usize;
        for si in 0..num_spots {
            if gains[si] > best_gain {
                best_gain = gains[si];
                best_si = Some(si);
            }
        }
        let Some(chosen) = best_si else {
            break;
        };
        greedy.push(chosen);
        evals += 1;
        for &d in &spot_cov[chosen] {
            let di = d as usize;
            if !covered[di] {
                covered[di] = true;
                remaining -= 1;
                for &other_si in &dark_to_spots[di] {
                    gains[other_si] = gains[other_si].saturating_sub(1);
                }
            }
        }
    }

    // Prune any redundant lanterns from greedy solution
    let prune_set = |sol: &mut Vec<usize>| {
        let mut counts = vec![0u16; num_dark];
        for &si in sol.iter() {
            for &d in &spot_cov[si] {
                counts[d as usize] += 1;
            }
        }
        let mut i = 0;
        while i < sol.len() {
            let si = sol[i];
            let redundant = spot_cov[si].iter().all(|&d| counts[d as usize] > 1);
            if redundant {
                for &d in &spot_cov[si] {
                    counts[d as usize] -= 1;
                }
                sol.swap_remove(i);
            } else {
                i += 1;
            }
        }
    };

    if remaining == 0 {
        prune_set(&mut greedy);
    }

    let mut best_sol = greedy.clone();
    let best_uncovered = remaining;
    history.push(WorldLogicHistoryPoint {
        evaluation: evals,
        score: -((best_uncovered as f64) * 1000.0 + best_sol.len() as f64),
        metric: best_sol.len() as f64,
        note: format!(
            "greedy ({} lanterns, {} dark)",
            best_sol.len(),
            best_uncovered
        ),
    });

    // Phase 2: K-Reduction Guided Local Search (WalkSAT + Dynamic Cell Weighting + Spatial Jitter)
    let mut rng = Rng::new(seed);
    if best_uncovered == 0 && best_sol.len() > 1 && steps > 0 {
        let mut cover_count = vec![0u16; num_dark];
        let mut weights = vec![1u32; num_dark];
        let mut uncovered_cells: Vec<usize> = Vec::with_capacity(num_dark);
        let mut uncov_pos = vec![-1i32; num_dark];
        let mut attempt_for_k = 0usize;

        while evals < steps + 1 && best_sol.len() > 1 {
            let k = best_sol.len() - 1;
            // Initialize k lanterns: first attempt drops least-unique lantern from best_sol;
            // subsequent restarts alternate random drop from best_sol and randomized greedy cover up to k.
            let mut cur: Vec<usize> = match attempt_for_k % 4 {
                0 => {
                    // Drop the lantern with fewest uniquely-covered cells from best_sol
                    cover_count.fill(0);
                    for &si in &best_sol {
                        for &d in &spot_cov[si] {
                            cover_count[d as usize] += 1;
                        }
                    }
                    let mut drop_idx = 0usize;
                    let mut min_uniq = usize::MAX;
                    for (i, &si) in best_sol.iter().enumerate() {
                        let u = spot_cov[si]
                            .iter()
                            .filter(|&&d| cover_count[d as usize] == 1)
                            .count();
                        if u < min_uniq {
                            min_uniq = u;
                            drop_idx = i;
                        }
                    }
                    let mut v = best_sol.clone();
                    v.remove(drop_idx);
                    v
                }
                1 => {
                    // Randomized greedy cover of size k (diverse new global basin!)
                    let mut v = Vec::with_capacity(k);
                    let mut cov_tmp = vec![false; num_dark];
                    for _ in 0..k {
                        let mut chosen = rng.gen_range(num_spots);
                        let mut best_g = 0usize;
                        let sample_n = 32.min(num_spots);
                        for _ in 0..sample_n {
                            let cand = rng.gen_range(num_spots);
                            let g = spot_cov[cand]
                                .iter()
                                .filter(|&&d| !cov_tmp[d as usize])
                                .count();
                            if g > best_g {
                                best_g = g;
                                chosen = cand;
                            }
                        }
                        for &d in &spot_cov[chosen] {
                            cov_tmp[d as usize] = true;
                        }
                        v.push(chosen);
                    }
                    v
                }
                2 => {
                    // Drop random lantern from best_sol + perturb 2 others
                    let mut v = best_sol.clone();
                    v.remove(rng.gen_range(v.len()));
                    let pert = 1 + rng.gen_range(2.min(k));
                    for _ in 0..pert {
                        let j = rng.gen_range(k);
                        v[j] = rng.gen_range(num_spots);
                    }
                    v
                }
                _ => {
                    // Fresh random k spots (matches base.rs exploration)
                    (0..k).map(|_| rng.gen_range(num_spots)).collect()
                }
            };
            attempt_for_k += 1;

            // Build incremental state for `cur`
            cover_count.fill(0);
            weights.fill(1);
            uncovered_cells.clear();
            uncov_pos.fill(-1);
            for &si in &cur {
                for &d in &spot_cov[si] {
                    cover_count[d as usize] += 1;
                }
            }
            let mut cur_wcost: u64 = 0;
            for d in 0..num_dark {
                if cover_count[d] == 0 {
                    uncov_pos[d] = uncovered_cells.len() as i32;
                    uncovered_cells.push(d);
                    cur_wcost += weights[d] as u64;
                }
            }
            evals += 1;

            let max_stall = 380usize;
            let mut stall = 0usize;
            let mut best_uncov_in_run = uncovered_cells.len();

            while !uncovered_cells.is_empty() && stall < max_stall && evals < steps + 1 {
                let mut best_move: Option<(usize, usize, i64, i64)> = None; // (slot_idx, new_spot, delta_w, delta_raw)

                // Wave 20 Perf P2.3: Read-only disjoint fast path when lanterns are > 28 Manhattan blocks apart (0 writes, 0 restore loop!)
                let test_move = |slot_i: usize, new_si: usize, cc: &mut [u16]| -> (i64, i64) {
                    let old_si = cur[slot_i];
                    if old_si == new_si {
                        return (0, 0);
                    }
                    let mut dw: i64 = 0;
                    let mut dr: i64 = 0;
                    let p_old = spots[old_si].0;
                    let p_new = spots[new_si].0;
                    if (p_old.x - p_new.x).abs() + (p_old.y - p_new.y).abs() + (p_old.z - p_new.z).abs() > 28 {
                        for &d in &spot_cov[old_si] {
                            let di = d as usize;
                            if cc[di] == 1 {
                                dw += weights[di] as i64;
                                dr += 1;
                            }
                        }
                        for &d in &spot_cov[new_si] {
                            let di = d as usize;
                            if cc[di] == 0 {
                                dw -= weights[di] as i64;
                                dr -= 1;
                            }
                        }
                        return (dw, dr);
                    }
                    for &d in &spot_cov[old_si] {
                        let di = d as usize;
                        cc[di] -= 1;
                        if cc[di] == 0 {
                            dw += weights[di] as i64;
                            dr += 1;
                        }
                    }
                    for &d in &spot_cov[new_si] {
                        let di = d as usize;
                        if cc[di] == 0 {
                            dw -= weights[di] as i64;
                            dr -= 1;
                        }
                        cc[di] += 1;
                    }
                    // Restore cc
                    for &d in &spot_cov[new_si] {
                        cc[d as usize] -= 1;
                    }
                    for &d in &spot_cov[old_si] {
                        cc[d as usize] += 1;
                    }
                    (dw, dr)
                };

                let roll = rng.gen_f64();
                if roll < 0.65 {
                    // Move A: Uncovered-cell guided WalkSAT relocation
                    let mut target_d = uncovered_cells[rng.gen_range(uncovered_cells.len())];
                    for _ in 0..2 {
                        let cand_d = uncovered_cells[rng.gen_range(uncovered_cells.len())];
                        if weights[cand_d] > weights[target_d] {
                            target_d = cand_d;
                        }
                    }
                    let cand_spots = &dark_to_spots[target_d];
                    if !cand_spots.is_empty() {
                        let samples = 4usize.min(cand_spots.len() * k);
                        for _ in 0..samples {
                            if evals >= steps + 1 {
                                break;
                            }
                            let slot_i = rng.gen_range(k);
                            let new_si = cand_spots[rng.gen_range(cand_spots.len())];
                            let (dw, dr) = test_move(slot_i, new_si, &mut cover_count);
                            evals += 1;
                            if best_move
                                .map(|b| dw < b.2 || (dw == b.2 && dr < b.3))
                                .unwrap_or(true)
                            {
                                best_move = Some((slot_i, new_si, dw, dr));
                            }
                        }
                    }
                } else {
                    // Move B: Spatial neighborhood jitter (like base.rs)
                    let slot_i = rng.gen_range(k);
                    let q = spots[cur[slot_i]].0;
                    for _ in 0..2 {
                        if evals >= steps + 1 {
                            break;
                        }
                        let d = rng.gen_i32(1, 5);
                        let nx = q.x + rng.gen_i32(-d, d);
                        let nz = q.z + rng.gen_i32(-d, d);
                        if let Some(col_spots) = xz_to_spots.get(&(nx, nz)) {
                            let new_si = col_spots[rng.gen_range(col_spots.len())];
                            let (dw, dr) = test_move(slot_i, new_si, &mut cover_count);
                            evals += 1;
                            if best_move
                                .map(|b| dw < b.2 || (dw == b.2 && dr < b.3))
                                .unwrap_or(true)
                            {
                                best_move = Some((slot_i, new_si, dw, dr));
                            }
                        }
                    }
                }

                let mut moved = false;
                if let Some((slot_i, new_si, dw, _dr)) = best_move {
                    if dw <= 0 || rng.chance(0.06) {
                        let old_si = cur[slot_i];
                        if old_si != new_si {
                            cur[slot_i] = new_si;
                            for &d in &spot_cov[old_si] {
                                let di = d as usize;
                                cover_count[di] -= 1;
                                if cover_count[di] == 0 {
                                    uncov_pos[di] = uncovered_cells.len() as i32;
                                    uncovered_cells.push(di);
                                    cur_wcost += weights[di] as u64;
                                }
                            }
                            for &d in &spot_cov[new_si] {
                                let di = d as usize;
                                if cover_count[di] == 0 {
                                    let up = uncov_pos[di] as usize;
                                    let last = uncovered_cells.pop().unwrap();
                                    if up < uncovered_cells.len() {
                                        uncovered_cells[up] = last;
                                        uncov_pos[last] = up as i32;
                                    }
                                    uncov_pos[di] = -1;
                                    cur_wcost = cur_wcost.saturating_sub(weights[di] as u64);
                                }
                                cover_count[di] += 1;
                            }
                            moved = true;
                        }
                    }
                }

                if uncovered_cells.len() < best_uncov_in_run {
                    best_uncov_in_run = uncovered_cells.len();
                    stall = 0;
                } else {
                    stall += 1;
                    // PAWS dynamic weighting on plateau
                    if (!moved || stall % 25 == 0) && !uncovered_cells.is_empty() {
                        for &d in &uncovered_cells {
                            weights[d] = weights[d].saturating_add(1);
                            cur_wcost += 1;
                        }
                    }
                }
            }

            if uncovered_cells.is_empty() {
                prune_set(&mut cur);
                if cur.len() < best_sol.len() {
                    best_sol = cur;
                    attempt_for_k = 0;
                    history.push(WorldLogicHistoryPoint {
                        evaluation: evals,
                        score: -(best_sol.len() as f64),
                        metric: best_sol.len() as f64,
                        note: format!("reduced to {} lanterns", best_sol.len()),
                    });
                }
            }
        }
    }

    // Apply chosen lanterns to best_circuit (never touching existing blocks if !allow_replace_blocks)
    for &si in &best_sol {
        let (p, hanging) = spots[si];
        let mut props = BTreeMap::new();
        if hanging {
            props.insert("hanging".into(), "true".into());
        }
        best_circuit.set(p, Block::custom("lantern", props));
    }

    // Fresh exact recomputation from scratch
    let fresh_sp = evaluate_spawn_proof(&best_circuit.blocks, version, env);
    let fresh_mf = evaluate_mob_farm(&best_circuit.blocks, version, env);
    let best_ml = MinLightsScore {
        spawnable_dark_cells: fresh_sp.spawnable_dark_cells,
        lanterns_placed: best_sol.len(),
        total_light_sources: fresh_sp.light_sources_used,
        is_spawn_proof: fresh_sp.is_spawn_proof,
    };
    let blocks_changed = count_circuit_diffs(initial, &best_circuit);

    WorldLogicOptimizeReport {
        objective: "min_lights".into(),
        initial_spawn_proof: init_sp,
        best_spawn_proof: fresh_sp,
        initial_mob_farm: init_mf,
        best_mob_farm: fresh_mf,
        initial_crop_layout: None,
        best_crop_layout: None,
        initial_min_lights: Some(init_ml),
        best_min_lights: Some(best_ml),
        best_circuit,
        evaluations: evals,
        blocks_changed,
        history,
    }
}

#[cfg(test)]
mod world_logic_opt_tests {
    use super::*;
    use crate::library::get_template;

    fn build_9x9_wheat_plot() -> (Circuit, WorldEnvironment) {
        let mut c = Circuit::new("wheat_9x9").with_version(MinecraftVersion::Java1_21_4);
        let mut fm_props = BTreeMap::new();
        fm_props.insert("moisture".into(), "0".into());
        let mut age0 = BTreeMap::new();
        age0.insert("age".into(), "0".into());
        for z in 0..9 {
            for x in 0..9 {
                c.set(Pos::new(x, -1, z), Block::solid_mat(Material::Dirt));
                if x == 4 && z == 4 {
                    c.set(
                        Pos::new(x, 0, z),
                        Block::Fluid {
                            kind: FluidKind::Water,
                            level: 0,
                        },
                    );
                } else {
                    c.set(Pos::new(x, 0, z), Block::custom("farmland", fm_props.clone()));
                    c.set(Pos::new(x, 1, z), Block::custom("wheat", age0.clone()));
                }
            }
        }
        let mut env = c.effective_environment();
        env.time_of_day = 6000;
        c.set_environment(env.clone());
        (c, env)
    }

    fn build_41x41_base() -> (Circuit, WorldEnvironment) {
        let w = 41i32;
        let mut c = Circuit::new("base_41x41").with_version(MinecraftVersion::Java1_21_4);
        for x in 0..w {
            for z in 0..w {
                c.set(Pos::new(x, 0, z), Block::solid_mat(Material::GrassBlock));
            }
        }
        for &(hx, hz, bw, bd) in &[(6, 7, 9, 7), (25, 22, 8, 10), (27, 5, 6, 6)] {
            for y in 1..=4 {
                for x in hx..hx + bw {
                    for z in hz..hz + bd {
                        let edge = x == hx || x == hx + bw - 1 || z == hz || z == hz + bd - 1;
                        if y == 4 || edge {
                            let door = y <= 2 && z == hz + bd - 1 && x == hx + bw / 2;
                            if !door {
                                let name = if y == 4 {
                                    "spruce_planks"
                                } else if (x == hx || x == hx + bw - 1)
                                    && (z == hz || z == hz + bd - 1)
                                {
                                    "oak_log"
                                } else {
                                    "oak_planks"
                                };
                                c.set(Pos::new(x, y, z), Block::custom(name, BTreeMap::new()));
                            }
                        }
                    }
                }
            }
        }
        let mut env = c.effective_environment();
        env.time_of_day = 18000;
        env.player_pos = None;
        c.set_environment(env.clone());
        (c, env)
    }

    #[test]
    fn test_crop_layout_optimizer_9x9_and_determinism() {
        let (plot, env) = build_9x9_wheat_plot();
        let ver = MinecraftVersion::Java1_21_4;
        let rep = optimize_world_logic(&plot, ver, &env, Objective::CropLayout, 1500, 42);
        let init = rep.initial_crop_layout.as_ref().unwrap();
        let best = rep.best_crop_layout.as_ref().unwrap();
        eprintln!(
            "[crop_layout] {:.2}/h -> {:.2}/h (evals={}, changed={}, wheat={}, carrots={}, water={})",
            init.ripe_crops_per_hour,
            best.ripe_crops_per_hour,
            rep.evaluations,
            rep.blocks_changed,
            best.wheat_count,
            best.carrot_count,
            best.water_count
        );
        assert!((init.ripe_crops_per_hour - 93.75).abs() < 0.05);
        assert!(
            best.ripe_crops_per_hour >= 179.2,
            "expected >= 179.2/h, got {:.3}",
            best.ripe_crops_per_hour
        );

        // Fresh recompute from scratch must match exactly
        let fresh = evaluate_crop_layout(&rep.best_circuit.blocks, ver, &env);
        assert!((fresh.ripe_crops_per_hour - best.ripe_crops_per_hour).abs() < 1e-9);
        assert_eq!(fresh.planted_crops, best.planted_crops);
        assert_eq!(fresh.water_count, best.water_count);

        // Determinism
        let rep2 = optimize_world_logic(&plot, ver, &env, Objective::CropLayout, 1500, 42);
        assert_eq!(rep.evaluations, rep2.evaluations);
        assert_eq!(rep.best_circuit.blocks, rep2.best_circuit.blocks);
        assert!(!rep.history.is_empty());
    }

    #[test]
    fn test_mob_farm_incremental_parity_and_search() {
        let farm = get_template("creeper_trapdoor_farm").unwrap();
        let env = farm.effective_environment();
        let ver = MinecraftVersion::Java1_21_4;

        // 1. Incremental vs full recompute parity across random mutations
        let mut inc = IncrementalMobFarmEvaluator::new(&farm.blocks, ver, &env);
        let mut blocks_ref = farm.blocks.clone();
        let full0 = evaluate_mob_farm(&blocks_ref, ver, &env);
        let inc0 = inc.evaluate();
        assert_eq!(full0, inc0, "initial incremental mob farm mismatch");

        let mut rng = Rng::new(12345);
        let mut td_props = BTreeMap::new();
        td_props.insert("half".into(), "top".into());
        td_props.insert("open".into(), "false".into());
        let mut slab_props = BTreeMap::new();
        slab_props.insert("type".into(), "bottom".into());
        let choices = [
            Block::Air,
            Block::custom("stone_bricks", BTreeMap::new()),
            Block::custom("spruce_trapdoor", td_props),
            Block::custom("gray_carpet", BTreeMap::new()),
            Block::custom("stone_brick_slab", slab_props),
        ];
        for _ in 0..40 {
            let p = Pos::new(rng.gen_i32(1, 8), rng.gen_i32(4, 7), rng.gen_i32(0, 6));
            if is_mob_farm_plumbing(&farm, p, farm.get(p)) {
                continue;
            }
            let b = choices[rng.gen_range(choices.len())].clone();
            inc.set_block(p, &b);
            if b.is_air() {
                blocks_ref.remove(&p);
            } else {
                blocks_ref.insert(p, b);
            }
            let full_m = evaluate_mob_farm(&blocks_ref, ver, &env);
            let inc_m = inc.evaluate();
            assert_eq!(full_m.interior_spawn_cells, inc_m.interior_spawn_cells);
            assert_eq!(full_m.creeper_only_cells, inc_m.creeper_only_cells);
            assert_eq!(full_m.spider_allowed_cells, inc_m.spider_allowed_cells);
            assert_eq!(full_m.exterior_leak_cells, inc_m.exterior_leak_cells);
            assert_eq!(full_m.block_count, inc_m.block_count);
            assert_eq!(full_m.volume, inc_m.volume);
            assert!((full_m.creeper_spawns_per_hour - inc_m.creeper_spawns_per_hour).abs() < 1e-9);
            assert!((full_m.creeper_farm_score - inc_m.creeper_farm_score).abs() < 1e-9);
        }

        // 2. Real mob_farm search
        let rep = optimize_world_logic(&farm, ver, &env, Objective::MobFarm, 8000, 42);
        eprintln!(
            "[mob_farm] {:.1}/h ({} blk, span {:.2}) -> {:.1}/h ({} blk, span {:.2}, cells={}, leaks={}, spiders={}, evals={})",
            rep.initial_mob_farm.creeper_spawns_per_hour,
            rep.initial_mob_farm.block_count,
            rep.initial_mob_farm.avg_heightmap_span,
            rep.best_mob_farm.creeper_spawns_per_hour,
            rep.best_mob_farm.block_count,
            rep.best_mob_farm.avg_heightmap_span,
            rep.best_mob_farm.creeper_only_cells,
            rep.best_mob_farm.exterior_leak_cells,
            rep.best_mob_farm.spider_allowed_cells,
            rep.evaluations
        );
        assert!(
            rep.best_mob_farm.creeper_spawns_per_hour >= 1850.0,
            "expected >= 1850/h, got {:.1}",
            rep.best_mob_farm.creeper_spawns_per_hour
        );
        assert!(
            rep.best_mob_farm.block_count <= 310,
            "expected pruned blocks <= 310, got {}",
            rep.best_mob_farm.block_count
        );
        assert_eq!(rep.best_mob_farm.exterior_leak_cells, 0);
        assert_eq!(rep.best_mob_farm.spider_allowed_cells, 0);

        // Still a creeper farm: nothing taller fits anywhere
        assert_eq!(rep.best_mob_farm.interior_spawn_cells, rep.best_mob_farm.creeper_only_cells);

        // Plumbing preservation check
        for (&p, b) in &farm.blocks {
            if is_mob_farm_plumbing(&farm, p, b) {
                assert_eq!(
                    rep.best_circuit.blocks.get(&p),
                    Some(b),
                    "plumbing block at {:?} was modified!",
                    p
                );
            }
        }

        // The way out stays open: nothing is built in front of the water channel (x = 7, z = 1..=5),
        // and every creeper can walk there from where it spawns.
        let built = &rep.best_circuit;
        for z in 1..=5 {
            assert!(built.get(Pos::new(7, 4, z)).is_air(), "wall in front of the channel at z = {z}");
            assert_eq!(built.get(Pos::new(7, 5, z)), farm.get(Pos::new(7, 5, z)));
        }
        let walkable = |x: i32, z: i32| {
            let feet = built.get(Pos::new(x, 4, z));
            let head = built.get(Pos::new(x, 5, z));
            let low = |b: &Block| b.is_air() || matches!(b, Block::Custom { id, .. } if id.ends_with("carpet"));
            low(feet) && (head.is_air() || matches!(head, Block::Custom { id, .. } if id.ends_with("trapdoor")))
        };
        let mut seen: Vec<(i32, i32)> = (1..=5).map(|z| (7, z)).collect();
        let mut i = 0;
        while i < seen.len() {
            let (x, z) = seen[i];
            i += 1;
            for (nx, nz) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
                if (2..=7).contains(&nx) && (1..=5).contains(&nz) && !seen.contains(&(nx, nz)) && walkable(nx, nz) {
                    seen.push((nx, nz));
                }
            }
        }
        for c in crate::world_logic::analyze_world_logic(built, ver, &env).spawn_cells.iter().filter(|c| !c.is_leak) {
            // on top of a pillar it needs room for its head beside the pillar, before it steps down
            let clear = |y: i32, x: i32, z: i32| walk_bits(built.get(Pos::new(x, y, z)));
            let steps_down = |(a, b): (i32, i32)| {
                let (x, z) = (c.pos.x + a, c.pos.z + b);
                seen.contains(&(x, z)) && clear(5, x, z) & WALK_FEET != 0 && clear(6, x, z) & WALK_HEAD != 0
            };
            let out = c.pos.y == 4 && seen.contains(&(c.pos.x, c.pos.z))
                || c.pos.y == 5 && [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().any(steps_down);
            assert!(out, "a creeper that spawns at {:?} cannot reach the channel", c.pos);
        }

        // Fresh recompute matches returned metrics
        let fresh = evaluate_mob_farm(&rep.best_circuit.blocks, ver, &env);
        assert_eq!(fresh, rep.best_mob_farm);

        // Determinism
        let rep2 = optimize_world_logic(&farm, ver, &env, Objective::MobFarm, 8000, 42);
        assert_eq!(rep.evaluations, rep2.evaluations);
        assert_eq!(rep.best_circuit.blocks, rep2.best_circuit.blocks);

        // Legacy mob_farm_patch still reachable
        let patch_rep = optimize_world_logic(&farm, ver, &env, Objective::MobFarmPatch, 100, 42);
        assert_eq!(patch_rep.objective, "mob_farm_patch");
        assert_eq!(patch_rep.evaluations, 1);
    }

    #[test]
    fn test_min_lights_incremental_parity_and_41x41_base() {
        let (base, env) = build_41x41_base();
        let ver = MinecraftVersion::Java1_21_4;

        // 1. IncrementalLightCoverEvaluator parity vs full evaluate_spawn_proof
        let mut inc = IncrementalLightCoverEvaluator::new(&base.blocks, ver, &env);
        let lantern = Block::custom("lantern", BTreeMap::new());
        let test_sets: Vec<Vec<Pos>> = vec![
            vec![],
            vec![Pos::new(10, 1, 10), Pos::new(30, 5, 25)],
            vec![
                Pos::new(6, 1, 6),
                Pos::new(20, 1, 20),
                Pos::new(34, 1, 34),
                Pos::new(10, 5, 10),
                Pos::new(28, 5, 26),
            ],
        ];
        for lset in &test_sets {
            let inc_dark = inc.evaluate_lanterns(lset);
            let mut b = base.blocks.clone();
            for &p in lset {
                b.insert(p, lantern.clone());
            }
            let full_dark = evaluate_spawn_proof(&b, ver, &env).spawnable_dark_cells;
            assert_eq!(
                inc_dark, full_dark,
                "incremental vs full light cover mismatch for {:?}",
                lset
            );
        }

        // 2. Run min_lights on 41x41 base
        let rep = optimize_world_logic(&base, ver, &env, Objective::MinLights, 15000, 42);
        let ml = rep.best_min_lights.as_ref().unwrap();
        eprintln!(
            "[min_lights] dark {} -> {}, lanterns={}, evals={}, history_len={}",
            rep.initial_spawn_proof.spawnable_dark_cells,
            ml.spawnable_dark_cells,
            ml.lanterns_placed,
            rep.evaluations,
            rep.history.len()
        );
        assert!(ml.is_spawn_proof, "must be 100% spawn-proof");
        assert_eq!(ml.spawnable_dark_cells, 0);
        assert!(
            ml.lanterns_placed <= 9,
            "expected <= 9 lanterns on 41x41 base, got {}",
            ml.lanterns_placed
        );

        // Fresh recompute matches
        let fresh = evaluate_spawn_proof(&rep.best_circuit.blocks, ver, &env);
        assert_eq!(fresh, rep.best_spawn_proof);
        assert_eq!(fresh.spawnable_dark_cells, 0);

        // Never removes or replaces any existing block when allow_replace_blocks=false
        for (&p, b) in &base.blocks {
            assert_eq!(
                rep.best_circuit.blocks.get(&p),
                Some(b),
                "min_lights modified existing block at {:?}",
                p
            );
        }

        // Determinism
        let rep2 = optimize_world_logic(&base, ver, &env, Objective::MinLights, 15000, 42);
        assert_eq!(rep.evaluations, rep2.evaluations);
        assert_eq!(rep.best_circuit.blocks, rep2.best_circuit.blocks);
    }

    #[test]
    fn test_world_logic_rpc_and_allow_replace_blocks_option() {
        use crate::json::{circuit_to_json, Json};
        use crate::rpc::RpcState;

        let (plot, env) = build_9x9_wheat_plot();
        let mut rpc = RpcState::new();
        let mut params = Json::obj();
        params.insert("circuit", circuit_to_json(&plot));
        params.insert("objective", Json::Str("crop_layout".into()));
        params.insert("steps", Json::Num(800.0));
        params.insert("seed", Json::Num(7.0));
        params.insert("environment", crate::world_logic::env_to_json(&env));
        let mut req = Json::obj();
        req.insert("id", Json::Num(1.0));
        req.insert("method", Json::Str("optimize_world_logic".into()));
        req.insert("params", params);
        let resp = rpc.handle_line(&req.to_json_string());
        let res = resp.get("result").expect("RPC result");
        assert_eq!(res.get("objective").and_then(Json::as_str), Some("crop_layout"));
        let rate = res
            .get("best_crop_layout")
            .and_then(|v| v.get("ripe_crops_per_hour"))
            .and_then(Json::as_f64)
            .unwrap();
        assert!(rate >= 179.0, "RPC crop_layout expected >= 179/h, got {}", rate);
        assert!(res.get("history").and_then(Json::as_arr).map(|a| !a.is_empty()).unwrap_or(false));

        // Verify allow_replace_blocks=false vs true on a small dark box
        let mut box_c = Circuit::new("dark_box").with_version(MinecraftVersion::Java1_21_4);
        for x in 0..7 {
            for z in 0..7 {
                box_c.set(Pos::new(x, 0, z), Block::solid_mat(Material::Stone));
            }
        }
        let mut night = box_c.effective_environment();
        night.time_of_day = 18000;
        let rep_keep = optimize_world_logic_with_options(
            &box_c,
            MinecraftVersion::Java1_21_4,
            &night,
            Objective::MinLights,
            500,
            42,
            &WorldLogicOptimizeOptions {
                allow_replace_blocks: false,
            },
        );
        assert!(rep_keep.best_spawn_proof.is_spawn_proof);
        for (&p, b) in &box_c.blocks {
            assert_eq!(rep_keep.best_circuit.blocks.get(&p), Some(b));
        }
        let rep_allow = optimize_world_logic_with_options(
            &box_c,
            MinecraftVersion::Java1_21_4,
            &night,
            Objective::MinLights,
            500,
            42,
            &WorldLogicOptimizeOptions {
                allow_replace_blocks: true,
            },
        );
        assert!(rep_allow.best_spawn_proof.is_spawn_proof);
    }
}

#[cfg(test)]
mod cannon_opt_tests {
    use super::*;
    use crate::json::{circuit_to_json, vec3_to_json, Json};
    use crate::library::get_template;
    use crate::rpc::RpcState;

    fn reshot_cannon(c: &Circuit, target: [f64; 3], total_ticks: u64) -> (f64, [f64; 3], usize) {
        let cannon_bounds = c.bounds().unwrap();
        let mut sim = Simulator::from_circuit(c).with_events(true);
        let _ = sim.set_input("FIRE", 1);
        sim.step_ticks(4);
        let _ = sim.set_input("FIRE", 0);
        sim.step_ticks(total_ticks);
        let mut self_dmg = 0usize;
        let mut best_d = 999.0f64;
        let mut best_p = [0.0; 3];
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
    }

    #[test]
    fn test_cannon_38_5_stochastic_exhaustive_diff_and_determinism() {
        let cannon = get_template("tnt_cannon").unwrap();
        let target = [38.5, 2.0, 1.5];

        // 1. Stochastic search in 25 shots (a real 1.21.4 server gives 21.0..21.2 for the first shot and 0.6..0.7 for the best)
        let rep = optimize_tnt_cannon_with_options(
            &cannon,
            "FIRE",
            target,
            140,
            25,
            42,
            &CannonOptimizeOptions {
                max_charge_tnt: Some(3),
                min_charge_tnt: 1,
                restarts: 1,
                exhaustive: false,
                max_shots_logged: 16,
                reach_tolerance: 3.0,
            },
        );
        eprintln!(
            "[cannon 38.5 stochastic] {:.2} -> {:.3} in {} evals, impact={:?}, self_dmg={}, changes={:?}, shots={}",
            rep.initial_dist,
            rep.best_dist,
            rep.evaluations,
            rep.best_impact_pos,
            rep.self_damage,
            rep.changes,
            rep.shots.len()
        );
        assert!((rep.initial_dist - 21.14).abs() < 0.1);
        assert!(
            rep.best_dist <= 0.86,
            "expected <= 0.86 miss in 25 shots, got {:.3}",
            rep.best_dist
        );
        assert_eq!(rep.self_damage, 0);
        assert!(!rep.out_of_reach);
        assert!(!rep.changes.is_empty());
        assert!(rep.shots.len() <= 16 && !rep.shots.is_empty());

        // Fresh recompute from scratch matches returned metrics
        let (fd, fp, fdmg) = reshot_cannon(&rep.best_circuit, target, 140);
        assert!((fd - rep.best_dist).abs() < 1e-9);
        assert_eq!(fdmg, rep.self_damage);
        for i in 0..3 {
            assert!((fp[i] - rep.best_impact_pos[i]).abs() < 1e-9);
        }

        // Determinism
        let rep2 = optimize_tnt_cannon_with_options(
            &cannon,
            "FIRE",
            target,
            140,
            25,
            42,
            &CannonOptimizeOptions {
                max_charge_tnt: Some(3),
                min_charge_tnt: 1,
                restarts: 1,
                exhaustive: false,
                max_shots_logged: 16,
                reach_tolerance: 3.0,
            },
        );
        assert_eq!(rep.evaluations, rep2.evaluations);
        assert_eq!(rep.changes, rep2.changes);
        assert!((rep.best_dist - rep2.best_dist).abs() < 1e-12);

        // 2. Exhaustive mode on 3 charge slots -> exact global best 0.72
        let exh = optimize_tnt_cannon_with_options(
            &cannon,
            "FIRE",
            target,
            140,
            0,
            42,
            &CannonOptimizeOptions {
                max_charge_tnt: Some(3),
                min_charge_tnt: 1,
                restarts: 1,
                exhaustive: true,
                max_shots_logged: 32,
                reach_tolerance: 3.0,
            },
        );
        eprintln!(
            "[cannon 38.5 exhaustive] {:.2} -> {:.3} in {} evals, impact={:?}, changes={:?}",
            exh.initial_dist, exh.best_dist, exh.evaluations, exh.best_impact_pos, exh.changes
        );
        assert!(exh.exhaustive_used);
        assert_eq!(exh.self_damage, 0);
        assert!(
            exh.best_dist <= 0.75,
            "exhaustive best expected <= 0.75 (~0.72), got {:.4}",
            exh.best_dist
        );
        assert!(exh.shots.len() <= 32);
    }

    #[test]
    fn test_cannon_60_5_out_of_reach_and_add_charge_tnt_limit() {
        let cannon = get_template("tnt_cannon").unwrap();

        // 1. Target (60.5, 2.0, 1.5) is provably OUT OF REACH even exhaustively (closest miss 15.74)
        let exh_60 = optimize_tnt_cannon_with_options(
            &cannon,
            "FIRE",
            [60.5, 2.0, 1.5],
            140,
            0,
            42,
            &CannonOptimizeOptions {
                max_charge_tnt: Some(4),
                min_charge_tnt: 1,
                restarts: 1,
                exhaustive: true,
                max_shots_logged: 24,
                reach_tolerance: 3.0,
            },
        );
        eprintln!(
            "[cannon 60.5 exhaustive] best_dist={:.3}, out_of_reach={}, furthest={:?} (range={:.2}), evals={}",
            exh_60.best_dist,
            exh_60.out_of_reach,
            exh_60.furthest_impact_pos,
            exh_60.furthest_range,
            exh_60.evaluations
        );
        assert!(exh_60.exhaustive_used);
        assert!(exh_60.out_of_reach);
        assert!(exh_60.out_of_reach_reason.is_some());
        assert_eq!(exh_60.self_damage, 0);
        assert!((exh_60.best_dist - 15.735).abs() < 0.05);
        assert!(
            exh_60.furthest_impact_pos[0] > 65.0,
            "with 4 charge TNT allowed, furthest impact should reach >65 blocks, got {:?}",
            exh_60.furthest_impact_pos
        );

        // 2. Adding a 4th charge TNT reaches (69.5, 31.5, 1.5), whereas max_charge_tnt=3 cannot!
        let far_target = [69.5, 31.5, 1.5];
        let cap3 = optimize_tnt_cannon_with_options(
            &cannon,
            "FIRE",
            far_target,
            140,
            0,
            42,
            &CannonOptimizeOptions {
                max_charge_tnt: Some(3),
                min_charge_tnt: 1,
                restarts: 1,
                exhaustive: true,
                max_shots_logged: 20,
                reach_tolerance: 3.0,
            },
        );
        let cap4 = optimize_tnt_cannon_with_options(
            &cannon,
            "FIRE",
            far_target,
            140,
            60,
            42,
            &CannonOptimizeOptions {
                max_charge_tnt: Some(4),
                min_charge_tnt: 1,
                restarts: 3,
                exhaustive: false,
                max_shots_logged: 20,
                reach_tolerance: 3.0,
            },
        );
        eprintln!(
            "[cannon 69.5,31.5] cap3 miss={:.2} (out_of_reach={}) vs cap4 miss={:.3} (out_of_reach={}, changes={:?})",
            cap3.best_dist, cap3.out_of_reach, cap4.best_dist, cap4.out_of_reach, cap4.changes
        );
        assert!(cap3.out_of_reach && cap3.best_dist > 15.0);
        assert!(!cap4.out_of_reach && cap4.best_dist < 1.0);
        assert_eq!(cap4.self_damage, 0);
        // Verify charge TNT count obeys caller-given limit (cap3 has <= 3 barrel TNT)
        let cap3_tnt = cap3
            .best_circuit
            .blocks
            .iter()
            .filter(|(&p, b)| p.y <= 1 && matches!(b, Block::Tnt))
            .count();
        assert!(cap3_tnt <= 3);
        let cap4_tnt = cap4
            .best_circuit
            .blocks
            .iter()
            .filter(|(&p, b)| p.y <= 1 && matches!(b, Block::Tnt))
            .count();
        assert_eq!(cap4_tnt, 4);

        // 3. RPC optimize_tnt_cannon returns new fields (changes, shots, out_of_reach, furthest_impact_pos)
        let mut rpc = RpcState::new();
        let mut params = Json::obj();
        params.insert("circuit", circuit_to_json(&cannon));
        params.insert("target", vec3_to_json([38.5, 2.0, 1.5]));
        params.insert("exhaustive", Json::Bool(true));
        params.insert("max_charge_tnt", Json::Num(3.0));
        params.insert("max_shots_logged", Json::Num(12.0));
        let mut req = Json::obj();
        req.insert("id", Json::Num(1.0));
        req.insert("method", Json::Str("optimize_tnt_cannon".into()));
        req.insert("params", params);
        let resp = rpc.handle_line(&req.to_json_string());
        let res = resp.get("result").expect("RPC result");
        assert_eq!(res.get("exhaustive_used").and_then(Json::as_bool), Some(true));
        assert_eq!(res.get("out_of_reach").and_then(Json::as_bool), Some(false));
        assert!(res.get("best_dist").and_then(Json::as_f64).unwrap() <= 0.75);
        assert!(res.get("shots").and_then(Json::as_arr).unwrap().len() <= 12);
        assert!(!res.get("changes").and_then(Json::as_arr).unwrap().is_empty());
    }
}
