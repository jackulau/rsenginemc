use std::collections::{BTreeMap, HashSet};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::drc::run_drc;
use crate::mechanics::get_block;
use crate::sim::Simulator;
use crate::types::*;
use crate::verify::*;
use crate::versions::MinecraftVersion;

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
}

impl Objective {
    pub fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "volume" | "compact" | "size" => Objective::Volume,
            "latency" | "speed" | "fast" => Objective::Latency,
            "components" | "cost" | "blocks" => Objective::Components,
            "glitch_free" | "hazards" => Objective::GlitchFree,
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

fn circuit_hash(c: &Circuit) -> u64 {
    let mut h = DefaultHasher::new();
    for (p, b) in &c.blocks {
        p.hash(&mut h);
        b.hash(&mut h);
    }
    h.finish()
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
    let versions: Vec<MinecraftVersion> = if cfg.target_versions.is_empty() {
        vec![circuit.version]
    } else {
        cfg.target_versions.clone()
    };

    let mut all_verified = true;
    let mut sum_acc = 0.0;
    let mut sum_mae = 0.0;
    let mut max_drc_errs = 0usize;
    let mut max_lat = 0u64;
    let mut avg_lat = 0.0;
    let mut unset_sum = 0usize;
    let mut burn_sum = 0u32;

    for &ver in &versions {
        let r = verify_truth_table_version_ex(
            circuit,
            ver,
            vectors,
            cfg.settle_ticks,
            0,
            cfg.enforce_drc,
            0,
            require_verified,
        );
        all_verified &= r.verified;
        sum_acc += r.accuracy;
        sum_mae += r.analog_mae;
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
    let mean_avg_lat = avg_lat / n_v;
    let drc_errors = max_drc_errs;
    let volume = circuit.volume();
    let block_count = circuit.block_count();
    let component_count = circuit.component_count();
    let resource_cost = circuit.resource_cost();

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
    if all_verified && cfg.objective == Objective::GlitchFree {
        let hz = verify_hazards(circuit, cfg.settle_ticks, false);
        hazard_count = hz.hazard_count;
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
        let sensitivity_bonus = compute_sensitivity_shaping(circuit, vectors, cfg.settle_ticks);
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

/// Rewards circuits whose outputs are non-constant and correlate with expected outputs!
fn compute_sensitivity_shaping(circuit: &Circuit, vectors: &[TestVector], settle_ticks: u64) -> f64 {
    if vectors.len() < 2 || circuit.outputs.is_empty() {
        return 0.0;
    }
    let sample_n = vectors.len().min(8);
    let mut distinct_per_out: BTreeMap<String, HashSet<u8>> = BTreeMap::new();
    let mut bit_matches = 0usize;
    let mut bit_total = 0usize;

    for v in vectors.iter().take(sample_n) {
        let mut sim = Simulator::from_circuit(circuit);
        sim.run_until_settled(settle_ticks.min(16));
        for (k, &val) in &v.inputs {
            let _ = sim.set_input(k, val);
        }
        sim.run_until_settled(settle_ticks.min(16));
        let outs = sim.read_outputs();
        for (oname, &exp) in &v.expected {
            let act = outs.get(oname).copied().unwrap_or(0);
            distinct_per_out.entry(oname.clone()).or_default().insert(act);
            if act == exp {
                bit_matches += 1;
            }
            bit_total += 1;
        }
    }

    let responsive_outs = distinct_per_out
        .values()
        .filter(|set| set.len() > 1)
        .count();
    let resp_score = (responsive_outs as f64 / circuit.outputs.len() as f64) * 1400.0;
    let match_score = if bit_total > 0 {
        let rate = bit_matches as f64 / bit_total as f64;
        // Also reward strong anti-correlation when output is live (1 inverter away from exact match!)
        let corr = if responsive_outs > 0 {
            rate.max(1.0 - rate)
        } else {
            rate
        };
        corr * 600.0
    } else {
        0.0
    };
    resp_score + match_score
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
    let mut next = circuit.clone();

    // Choose mutation family (weighted differently when optimizing an already-verified design vs synthesizing!)
    let roll = rng.gen_range(100);

    if verified_mode {
        // Focus on compaction, simplification, delay reduction, block swapping, and local re-routing!
        if roll < 30 {
            mutate_remove_random(&mut next, rng);
        } else if roll < 50 {
            mutate_tweak_existing(&mut next, cfg, rng);
        } else if roll < 68 {
            mutate_swap_block_kind(&mut next, cfg, rng);
        } else if roll < 82 {
            mutate_shrink_edge_block(&mut next, bounds, rng);
        } else if roll < 92 {
            mutate_place_supported(&mut next, bounds, cfg, rng);
        } else {
            mutate_insert_motif(&mut next, bounds, rng);
        }
    } else {
        // Synthesis & repair mode: rich structural exploration with auto-support & motifs!
        if roll < 28 {
            mutate_place_supported(&mut next, bounds, cfg, rng);
        } else if roll < 44 {
            mutate_route_wire_segment(&mut next, bounds, rng);
        } else if roll < 58 {
            mutate_insert_motif(&mut next, bounds, rng);
        } else if roll < 74 {
            mutate_tweak_existing(&mut next, cfg, rng);
        } else if roll < 88 {
            mutate_remove_random(&mut next, rng);
        } else {
            mutate_swap_block_kind(&mut next, cfg, rng);
        }
    }

    // Repair pass: ensure no floating components if enforce_drc
    if cfg.enforce_drc {
        repair_minor_support(&mut next, bounds);
    }

    next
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
    let mut pruned_count = 0usize;
    let mut evals_used = 0usize;

    // Pass 0: Fast Delta-Debugging / Coarse-Batch Pruner for large builds (> 64 non-port blocks)!
    {
        let mut granularity = 2usize;
        loop {
            let mut candidates: Vec<Pos> = best
                .blocks
                .keys()
                .copied()
                .filter(|&p| !is_protected_pos(&best, p))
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
                let ev = evaluate_candidate_mode(&best, vectors, cfg, true);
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
    loop {
        let mut removed_any = false;
        let b = best.bounds();
        let mut candidates: Vec<Pos> = best
            .blocks
            .keys()
            .copied()
            .filter(|&p| !is_protected_pos(&best, p))
            .collect();

        if let Some(bb) = b {
            candidates.sort_by_key(|&p| {
                let on_edge = p.x == bb.min.x
                    || p.x == bb.max.x
                    || p.y == bb.min.y
                    || p.y == bb.max.y
                    || p.z == bb.min.z
                    || p.z == bb.max.z;
                let is_solid = matches!(best.get(p), Block::Solid { .. });
                (!on_edge, is_solid, p)
            });
        }

        for pos in candidates {
            let Some(old) = best.blocks.remove(&pos) else {
                continue;
            };
            let ev = evaluate_candidate_mode(&best, vectors, cfg, true);
            evals_used += 1;
            if ev.verified && ev.score >= best_eval.score {
                best_eval = ev;
                pruned_count += 1;
                removed_any = true;
            } else {
                best.blocks.insert(pos, old);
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
            Block::Repeater { .. } if !is_protected_pos(&best, p) => Some(p),
            _ => None,
        })
        .collect();

    if repeaters.len() >= 2 {
        for sync_d in 1..=4u8 {
            let saved: Vec<(Pos, Block)> = repeaters
                .iter()
                .filter_map(|&pos| best.blocks.get(&pos).cloned().map(|b| (pos, b)))
                .collect();
            for &pos in &repeaters {
                if let Some(Block::Repeater { delay, .. }) = best.blocks.get_mut(&pos) {
                    *delay = sync_d;
                }
            }
            let ev = evaluate_candidate_mode(&best, vectors, cfg, true);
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
            let ev_dust = evaluate_candidate_mode(&best, vectors, cfg, true);
            evals_used += 1;
            if ev_dust.verified && ev_dust.score > best_eval.score {
                best_eval = ev_dust;
                continue;
            }
            best.blocks.insert(pos, orig.clone());

            let mut cur_best_block = orig;
            for d in 1..=4u8 {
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
                let ev = evaluate_candidate_mode(&best, vectors, cfg, true);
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
    let mut rng = Rng::new(cfg.seed);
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
    }

    let total_restarts = cfg.restarts.max(1);
    let steps_per_restart = (cfg.steps / total_restarts).max(1);
    let mut global_step = 0usize;

    for restart in 0..total_restarts {
        let start_from_best = global_best_eval.verified || restart % 2 == 0;
        let mut current = if start_from_best {
            global_best.clone()
        } else {
            initial.clone()
        };
        let mut cur_eval = if start_from_best {
            global_best_eval.clone()
        } else {
            initial_metrics.clone()
        };
        let mut visited: HashSet<u64> = HashSet::new();
        visited.insert(circuit_hash(&current));
        let mut stale_steps = 0usize;

        for local_step in 0..steps_per_restart {
            global_step += 1;
            let progress = local_step as f64 / steps_per_restart as f64;
            let temp = cfg.initial_temp * (cfg.final_temp / cfg.initial_temp.max(1e-6)).powf(progress);

            let mut cand = mutate_circuit(&current, bounds, cfg, &mut rng, cur_eval.verified);
            if stale_steps > 40 && rng.chance(0.35) {
                cand = mutate_circuit(&cand, bounds, cfg, &mut rng, cur_eval.verified);
            }

            let h = circuit_hash(&cand);
            if !visited.insert(h) {
                stale_steps += 1;
                continue;
            }

            let strict_verified = cur_eval.verified
                && matches!(cfg.strategy, SearchStrategy::HillClimb | SearchStrategy::Hybrid);
            let cand_eval = evaluate_candidate_mode(&cand, vectors, cfg, strict_verified);
            evaluations += 1;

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
                        progress < 0.3 && rng.chance((-5.0 / temp.max(1.0)).exp() * 0.05)
                    } else if delta >= 0.0 {
                        true
                    } else {
                        rng.chance((delta / temp.max(1e-6)).exp())
                    }
                }
                SearchStrategy::Hybrid => {
                    if cur_eval.verified && !cand_eval.verified {
                        false
                    } else if delta >= 0.0 {
                        true
                    } else {
                        rng.chance((delta / temp.max(1e-6)).exp())
                    }
                }
            };

            if accept {
                current = cand;
                cur_eval = cand_eval;
                accepted_moves += 1;
                if delta > 1e-6 {
                    stale_steps = 0;
                } else {
                    stale_steps += 1;
                }
                let beats_global = (cur_eval.verified && !global_best_eval.verified)
                    || (cur_eval.verified == global_best_eval.verified
                        && cur_eval.score > global_best_eval.score);
                if beats_global {
                    global_best = current.clone();
                    global_best_eval = cur_eval.clone();
                    update_pareto(&mut pareto_front, &global_best, &global_best_eval);
                    history.push(HistoryPoint {
                        step: global_step,
                        score: global_best_eval.score,
                        verified: global_best_eval.verified,
                        accuracy: global_best_eval.accuracy,
                        volume: global_best_eval.volume,
                        worst_latency_gt: global_best_eval.worst_latency_gt,
                        component_count: global_best_eval.component_count,
                    });
                } else if cur_eval.verified {
                    update_pareto(&mut pareto_front, &current, &cur_eval);
                }
            } else {
                stale_steps += 1;
            }
        }
    }

    // Final deterministic greedy pruning & delay/repeater minimization pass!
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
        let mut sim = Simulator::from_circuit(c).with_events(true);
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
