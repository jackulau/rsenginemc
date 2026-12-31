use std::collections::BTreeMap;

use crate::compiler::{
    compile_direct_flat16_lazy, compile_direct_flat64, DirectFlat16Program, DirectFlat16State,
    DirectFlat64Program, DirectFlat64State,
};
use crate::sim::Simulator;
use crate::timeline::TimelineAction;
use crate::types::{Block, Circuit, PortKind, Pos};
use crate::versions::MinecraftVersion;

/// Automated assertion checked during a parallel trial run!
#[derive(Debug, Clone)]
pub enum TrialAssertion {
    OutputEquals {
        name: String,
        port: String,
        expected: u8,
        at_gt: u64,
    },
    OutputNever {
        name: String,
        port: String,
        forbidden: u8,
    },
    NoBurnout {
        name: String,
    },
    NoWaterFlood {
        name: String,
    },
    NoItemLoss {
        name: String,
    },
    ContainerHasItem {
        name: String,
        pos: Pos,
        item: String,
        min_count: u16,
        at_gt: u64,
    },
    ContainerTotal {
        name: String,
        pos: Pos,
        min_count: u16,
        max_count: u16,
        at_gt: u64,
    },
    BlockKindAt {
        name: String,
        pos: Pos,
        expected_kind: String,
        at_gt: u64,
    },
    QuiescentBy {
        name: String,
        max_gt: u64,
    },
    EntityCount {
        name: String,
        kind: String,
        min_count: usize,
        max_count: usize,
        at_gt: u64,
    },
    PearlTeleported {
        name: String,
        min_count: usize,
        at_gt: u64,
    },
    LoadedChunksMin {
        name: String,
        min_chunks: usize,
        at_gt: u64,
    },
}

#[derive(Debug, Clone)]
pub struct TrialCase {
    pub name: String,
    pub seed: u64,
    pub world_seed: Option<u64>,
    pub total_ticks: u64,
    pub actions: BTreeMap<u64, Vec<TimelineAction>>,
    pub assertions: Vec<TrialAssertion>,
}

#[derive(Debug, Clone)]
pub struct TrialOutcome {
    pub name: String,
    pub seed: u64,
    pub passed: bool,
    pub fail_gt: Option<u64>,
    pub failed_assertion: Option<String>,
    pub detail: String,
    pub final_outputs: BTreeMap<String, u8>,
    pub burnout_count: u32,
    pub items_lost: u32,
}

#[derive(Debug, Clone)]
pub struct TrialSuiteReport {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub threads_used: usize,
    pub elapsed_ms: f64,
    pub outcomes: Vec<TrialOutcome>,
}

fn apply_trial_action(sim: &mut Simulator, action: &TimelineAction) {
    match action {
        TimelineAction::SetInput { port, value } => {
            let _ = sim.set_input(port, *value);
        }
        TimelineAction::SetBlock { pos, block } => {
            sim.set_block_live(*pos, block.clone());
        }
        TimelineAction::TriggerUpdate { pos } => {
            sim.trigger_block_update(*pos);
        }
        TimelineAction::InsertItem {
            pos,
            item,
            count,
            max_stack,
        } => {
            sim.insert_item_live(*pos, item, *count, *max_stack);
        }
        TimelineAction::SpawnItem {
            pos,
            vel,
            item,
            count,
        } => {
            sim.spawn_item_entity(*pos, *vel, item, *count);
        }
        TimelineAction::SpawnEntity { entity } => {
            sim.spawn_entity_live(entity.clone());
        }
        TimelineAction::SetEnvironment { env } => {
            sim.set_environment(env.clone());
        }
    }
}

fn trial_is_compiled_eligible(trial: &TrialCase) -> bool {
    for acts in trial.actions.values() {
        for a in acts {
            if !matches!(a, TimelineAction::SetInput { .. }) {
                return false;
            }
        }
    }
    for asrt in &trial.assertions {
        match asrt {
            TrialAssertion::OutputEquals { .. }
            | TrialAssertion::OutputNever { .. }
            | TrialAssertion::NoBurnout { .. }
            | TrialAssertion::NoWaterFlood { .. }
            | TrialAssertion::NoItemLoss { .. }
            | TrialAssertion::QuiescentBy { .. } => {}
            _ => return false,
        }
    }
    true
}

#[derive(Clone, Copy)]
enum FastAsrt {
    None,
    OutEq { idx: u16, oi: u8, expected: u8, at_gt: u64 },
    OutNever { idx: u16, oi: u8, forbidden: u8 },
    Quiescent { idx: u16, max_gt: u64 },
}

#[inline]
fn find_port_u8(ports: &[crate::types::Port], name: &str) -> u8 {
    for (i, p) in ports.iter().enumerate() {
        if p.name == name {
            return i as u8;
        }
    }
    0xFF
}

struct DagSteadyCtx {
    base_out: [u8; 16],
    base_state: [u8; 16],
    lut: Option<[[u8; 8]; 16]>,
}

fn build_dag_steady_ctx(circuit: &Circuit, prog: &DirectFlat16Program) -> Option<DagSteadyCtx> {
    if !prog.dag_valid {
        return None;
    }
    let mut base_out = [0u8; 16];
    let mut base_state = [0u8; 16];
    prog.eval_dag_steady(&[], &mut base_out, &mut base_state);

    let n_in = prog.input_count;
    let n_out = prog.output_count;
    let can_lut = n_in > 0
        && n_in <= 4
        && n_out <= 8
        && circuit.inputs.len() == n_in
        && circuit.inputs.iter().all(|p| {
            p.kind == PortKind::Digital && matches!(circuit.get(p.pos), Block::Lever { .. })
        });
    let lut = if can_lut {
        let mut table = [[0u8; 8]; 16];
        let mut in_buf = [(0usize, 0u8); 4];
        let mut co = [0u8; 16];
        let mut cs = [0u8; 16];
        for mask in 0..(1usize << n_in) {
            for ii in 0..n_in {
                in_buf[ii] = (ii, ((mask >> ii) & 1) as u8);
            }
            prog.eval_dag_steady_from(&base_out, &base_state, &in_buf[..n_in], &mut co, &mut cs);
            for oi in 0..n_out {
                table[mask][oi] = prog.read_output_from_arrays(&co, &cs, oi);
            }
        }
        Some(table)
    } else {
        None
    };
    Some(DagSteadyCtx { base_out, base_state, lut })
}

fn run_single_trial_direct16(
    circuit: &Circuit,
    prog: &DirectFlat16Program,
    dag_ctx: Option<&DagSteadyCtx>,
    base_st: &mut Option<DirectFlat16State>,
    work: &mut Option<DirectFlat16State>,
    trial: &TrialCase,
) -> Option<TrialOutcome> {
    // Zero-alloc stack buffer for up to 8 assertions (covers 99% of trials!)
    let mut stack_asrt = [FastAsrt::None; 8];
    let mut heap_asrt: Vec<FastAsrt> = Vec::new();
    let use_heap = trial.assertions.len() > 8;
    if use_heap {
        heap_asrt.reserve(trial.assertions.len());
    }
    let mut stack_len = 0usize;
    let mut has_never = false;
    let mut min_check_gt = u64::MAX;
    for (idx, a) in trial.assertions.iter().enumerate() {
        let fa = match a {
            TrialAssertion::OutputEquals { port, expected, at_gt, .. } => {
                if *at_gt < min_check_gt {
                    min_check_gt = *at_gt;
                }
                FastAsrt::OutEq {
                    idx: idx as u16,
                    oi: find_port_u8(&circuit.outputs, port),
                    expected: *expected,
                    at_gt: *at_gt,
                }
            }
            TrialAssertion::OutputNever { port, forbidden, .. } => {
                has_never = true;
                FastAsrt::OutNever {
                    idx: idx as u16,
                    oi: find_port_u8(&circuit.outputs, port),
                    forbidden: *forbidden,
                }
            }
            TrialAssertion::QuiescentBy { max_gt, .. } => {
                if *max_gt < min_check_gt {
                    min_check_gt = *max_gt;
                }
                FastAsrt::Quiescent {
                    idx: idx as u16,
                    max_gt: *max_gt,
                }
            }
            _ => continue,
        };
        if use_heap {
            heap_asrt.push(fa);
        } else {
            stack_asrt[stack_len] = fa;
            stack_len += 1;
        }
    }
    let fast_asrt: &[FastAsrt] = if use_heap { &heap_asrt } else { &stack_asrt[..stack_len] };

    #[inline]
    fn fast_pass_detail(n: usize) -> String {
        match n {
            0 => "all 0 assertions passed".to_owned(),
            1 => "all 1 assertions passed".to_owned(),
            2 => "all 2 assertions passed".to_owned(),
            3 => "all 3 assertions passed".to_owned(),
            4 => "all 4 assertions passed".to_owned(),
            _ => format!("all {} assertions passed", n),
        }
    }

    // Wave 9 Analytic DAG Steady-State Jump (~15 ns/trial instead of ~500 ns!):
    // When `prog.dag_valid`, no `OutputNever` assertion, at most 1 action timestamp `t0`,
    // and every assertion & `total_ticks` is past full DAG settling (`t0 + max_dag_delay + 4`),
    // `eval_dag_steady_from` computes 100% bit-exact final outputs directly!
    let settle_horizon = (prog.max_dag_delay as u64) + 4;
    if let Some(dctx) = dag_ctx {
        if !has_never && trial.actions.len() <= 1 && trial.total_ticks >= settle_horizon {
            let (t0, single_set_inputs_ok) = match trial.actions.iter().next() {
                None => (0u64, true),
                Some((&ak, acts)) => (
                    ak,
                    ak + settle_horizon <= trial.total_ticks
                        && (min_check_gt == u64::MAX || ak + settle_horizon <= min_check_gt)
                        && acts.iter().all(|a| matches!(a, TimelineAction::SetInput { .. })),
                ),
            };
            if single_set_inputs_ok && (min_check_gt == u64::MAX || t0 + settle_horizon <= min_check_gt) {
                let mut in_buf = [(0usize, 0u8); 16];
                let mut in_len = 0usize;
                let mut seen_mask = 0u8;
                let mut in_bits = 0usize;
                if let Some((_, acts)) = trial.actions.iter().next() {
                    for a in acts {
                        if let TimelineAction::SetInput { port, value } = a {
                            let ii = find_port_u8(&circuit.inputs, port);
                            if ii != 0xFF && in_len < 16 {
                                let iiu = ii as usize;
                                in_buf[in_len] = (iiu, *value);
                                in_len += 1;
                                if iiu < 4 {
                                    seen_mask |= 1u8 << iiu;
                                    if *value > 0 {
                                        in_bits |= 1usize << iiu;
                                    } else {
                                        in_bits &= !(1usize << iiu);
                                    }
                                }
                            }
                        }
                    }
                }
                let n_in = prog.input_count;
                let mut out_vals = [0u8; 8];
                if let Some(ref table) = dctx.lut {
                    if seen_mask == ((1u8 << n_in) - 1) {
                        out_vals = table[in_bits];
                    } else {
                        let mut cur_out = [0u8; 16];
                        let mut cur_state = [0u8; 16];
                        prog.eval_dag_steady_from(
                            &dctx.base_out,
                            &dctx.base_state,
                            &in_buf[..in_len],
                            &mut cur_out,
                            &mut cur_state,
                        );
                        for oi in 0..prog.output_count.min(8) {
                            out_vals[oi] = prog.read_output_from_arrays(&cur_out, &cur_state, oi);
                        }
                    }
                } else {
                    let mut cur_out = [0u8; 16];
                    let mut cur_state = [0u8; 16];
                    prog.eval_dag_steady_from(
                        &dctx.base_out,
                        &dctx.base_state,
                        &in_buf[..in_len],
                        &mut cur_out,
                        &mut cur_state,
                    );
                    for oi in 0..prog.output_count.min(8) {
                        out_vals[oi] = prog.read_output_from_arrays(&cur_out, &cur_state, oi);
                    }
                }
                let mut fail: Option<(u64, String, String)> = None;
                for &fa in fast_asrt {
                    if let FastAsrt::OutEq { idx, oi, expected, at_gt } = fa {
                        let got = if oi != 0xFF && (oi as usize) < 8 {
                            out_vals[oi as usize]
                        } else {
                            0
                        };
                        if got != expected {
                            if let TrialAssertion::OutputEquals { name, port, .. } = &trial.assertions[idx as usize] {
                                fail = Some((at_gt, name.clone(), format!("port {}={} (expected {}) at GT {}", port, got, expected, at_gt)));
                            }
                            break;
                        }
                    }
                }
                let (passed, fail_gt, failed_assertion, detail) = match fail {
                    Some((fgt, aname, msg)) => (false, Some(fgt), Some(aname), msg),
                    None => (true, None, None, fast_pass_detail(trial.assertions.len())),
                };
                let mut final_outputs = BTreeMap::new();
                for (oi, out) in circuit.outputs.iter().enumerate() {
                    final_outputs.insert(out.name.clone(), if oi < 8 { out_vals[oi] } else { 0 });
                }
                return Some(TrialOutcome {
                    name: trial.name.clone(),
                    seed: trial.seed,
                    passed,
                    fail_gt,
                    failed_assertion,
                    detail,
                    final_outputs,
                    burnout_count: 0,
                    items_lost: 0,
                });
            }
        }
    }

    let base_ref = base_st.get_or_insert_with(|| DirectFlat16State::from_program(prog));
    if base_ref.burnout_detected || base_ref.overflow {
        return None;
    }
    let work = work.get_or_insert_with(|| base_ref.clone());
    work.reset_from(base_ref, prog);
    let mut gt = 0u64;

    // Single sorted cursor across `trial.actions` (eliminates O(log K) BTreeMap lookups every tick!)
    let mut act_iter = trial.actions.iter().peekable();
    if let Some(&(&0, acts0)) = act_iter.peek() {
        act_iter.next();
        for a in acts0 {
            if let TimelineAction::SetInput { port, value } = a {
                let ii = find_port_u8(&circuit.inputs, port);
                if ii != 0xFF {
                    work.set_input_idx(prog, ii as usize, *value, gt);
                }
            }
        }
    }

    let mut fail: Option<(u64, String, String)> = None;
    let total_ticks = trial.total_ticks;
    let mut t = 1u64;

    while t <= total_ticks {
        if let Some(&(&at_t, acts)) = act_iter.peek() {
            if at_t == t {
                act_iter.next();
                for a in acts {
                    if let TimelineAction::SetInput { port, value } = a {
                        let ii = find_port_u8(&circuit.inputs, port);
                        if ii != 0xFF {
                            work.set_input_idx(prog, ii as usize, *value, gt);
                        }
                    }
                }
            }
        }

        // Wheel-skip empty ticks when no action, no exact-tick assertion, and outputs won't change!
        let skip = work.next_event_skip(gt);
        if skip > 0 {
            let mut next_stop = total_ticks + 1;
            if let Some(&(&ak, _)) = act_iter.peek() {
                if ak < next_stop {
                    next_stop = ak;
                }
            }
            for &fa in fast_asrt {
                match fa {
                    FastAsrt::OutEq { at_gt, .. } if at_gt >= t && at_gt < next_stop => next_stop = at_gt,
                    FastAsrt::Quiescent { max_gt, .. } if max_gt >= t && max_gt < next_stop => next_stop = max_gt,
                    _ => {}
                }
            }
            if has_never {
                for &fa in fast_asrt {
                    if let FastAsrt::OutNever { idx, oi, forbidden } = fa {
                        let got = if oi != 0xFF { prog.read_output(work, oi as usize) } else { 0 };
                        if got == forbidden {
                            if let TrialAssertion::OutputNever { name, port, .. } = &trial.assertions[idx as usize] {
                                fail = Some((t, name.clone(), format!("port {} hit forbidden value {} at GT {}", port, forbidden, t)));
                            }
                            break;
                        }
                    }
                }
                if fail.is_some() {
                    break;
                }
            }
            let max_jump = next_stop.saturating_sub(t);
            let jump = skip.min(max_jump);
            if jump > 0 {
                gt += jump;
                t += jump;
                continue;
            }
        }

        gt += 1;
        work.step_tick(prog, gt);
        if work.overflow || work.burnout_detected {
            return None;
        }

        for &fa in fast_asrt {
            if fail.is_some() {
                break;
            }
            match fa {
                FastAsrt::OutEq { idx, oi, expected, at_gt } if at_gt == t => {
                    let got = if oi != 0xFF { prog.read_output(work, oi as usize) } else { 0 };
                    if got != expected {
                        if let TrialAssertion::OutputEquals { name, port, .. } = &trial.assertions[idx as usize] {
                            fail = Some((t, name.clone(), format!("port {}={} (expected {}) at GT {}", port, got, expected, t)));
                        }
                    }
                }
                FastAsrt::OutNever { idx, oi, forbidden } => {
                    let got = if oi != 0xFF { prog.read_output(work, oi as usize) } else { 0 };
                    if got == forbidden {
                        if let TrialAssertion::OutputNever { name, port, .. } = &trial.assertions[idx as usize] {
                            fail = Some((t, name.clone(), format!("port {} hit forbidden value {} at GT {}", port, forbidden, t)));
                        }
                    }
                }
                FastAsrt::Quiescent { idx, max_gt } if max_gt == t => {
                    if !work.is_quiescent() {
                        if let TrialAssertion::QuiescentBy { name, .. } = &trial.assertions[idx as usize] {
                            fail = Some((t, name.clone(), format!("circuit still active/oscillating at GT {}", t)));
                        }
                    }
                }
                _ => {}
            }
        }
        if fail.is_some() {
            break;
        }
        t += 1;
    }

    let (passed, fail_gt, failed_assertion, detail) = match fail {
        Some((fgt, aname, msg)) => (false, Some(fgt), Some(aname), msg),
        None => (true, None, None, fast_pass_detail(trial.assertions.len())),
    };

    let mut final_outputs = BTreeMap::new();
    for (oi, out) in circuit.outputs.iter().enumerate() {
        final_outputs.insert(out.name.clone(), prog.read_output(work, oi));
    }

    Some(TrialOutcome {
        name: trial.name.clone(),
        seed: trial.seed,
        passed,
        fail_gt,
        failed_assertion,
        detail,
        final_outputs,
        burnout_count: 0,
        items_lost: 0,
    })
}

fn run_single_trial_direct(
    circuit: &Circuit,
    prog: &DirectFlat64Program,
    base_st: &DirectFlat64State,
    work: &mut DirectFlat64State,
    trial: &TrialCase,
) -> Option<TrialOutcome> {
    work.reset_from(base_st, prog);
    let mut gt = 0u64;

    let mut stack_asrt = [FastAsrt::None; 8];
    let mut heap_asrt: Vec<FastAsrt> = Vec::new();
    let use_heap = trial.assertions.len() > 8;
    if use_heap {
        heap_asrt.reserve(trial.assertions.len());
    }
    let mut stack_len = 0usize;
    for (idx, a) in trial.assertions.iter().enumerate() {
        let fa = match a {
            TrialAssertion::OutputEquals { port, expected, at_gt, .. } => FastAsrt::OutEq {
                idx: idx as u16,
                oi: find_port_u8(&circuit.outputs, port),
                expected: *expected,
                at_gt: *at_gt,
            },
            TrialAssertion::OutputNever { port, forbidden, .. } => FastAsrt::OutNever {
                idx: idx as u16,
                oi: find_port_u8(&circuit.outputs, port),
                forbidden: *forbidden,
            },
            TrialAssertion::QuiescentBy { max_gt, .. } => FastAsrt::Quiescent {
                idx: idx as u16,
                max_gt: *max_gt,
            },
            _ => continue,
        };
        if use_heap {
            heap_asrt.push(fa);
        } else {
            stack_asrt[stack_len] = fa;
            stack_len += 1;
        }
    }
    let fast_asrt: &[FastAsrt] = if use_heap { &heap_asrt } else { &stack_asrt[..stack_len] };

    let mut act_iter = trial.actions.iter().peekable();
    if let Some(&(&0, acts0)) = act_iter.peek() {
        act_iter.next();
        for a in acts0 {
            if let TimelineAction::SetInput { port, value } = a {
                let ii = find_port_u8(&circuit.inputs, port);
                if ii != 0xFF {
                    work.set_input_idx(prog, ii as usize, *value, gt);
                }
            }
        }
    }

    let mut fail: Option<(u64, String, String)> = None;
    for t in 1..=trial.total_ticks {
        if let Some(&(&at_t, acts)) = act_iter.peek() {
            if at_t == t {
                act_iter.next();
                for a in acts {
                    if let TimelineAction::SetInput { port, value } = a {
                        let ii = find_port_u8(&circuit.inputs, port);
                        if ii != 0xFF {
                            work.set_input_idx(prog, ii as usize, *value, gt);
                        }
                    }
                }
            }
        }
        gt += 1;
        work.step_tick(prog, gt);
        if work.overflow || work.burnout_detected {
            return None; // Fall back to full voxel Simulator for exact burnout count!
        }

        for &fa in fast_asrt {
            if fail.is_some() {
                break;
            }
            match fa {
                FastAsrt::OutEq { idx, oi, expected, at_gt } if at_gt == t => {
                    let got = if oi != 0xFF { prog.read_output(work, oi as usize) } else { 0 };
                    if got != expected {
                        if let TrialAssertion::OutputEquals { name, port, .. } = &trial.assertions[idx as usize] {
                            fail = Some((t, name.clone(), format!("port {}={} (expected {}) at GT {}", port, got, expected, t)));
                        }
                    }
                }
                FastAsrt::OutNever { idx, oi, forbidden } => {
                    let got = if oi != 0xFF { prog.read_output(work, oi as usize) } else { 0 };
                    if got == forbidden {
                        if let TrialAssertion::OutputNever { name, port, .. } = &trial.assertions[idx as usize] {
                            fail = Some((t, name.clone(), format!("port {} hit forbidden value {} at GT {}", port, forbidden, t)));
                        }
                    }
                }
                FastAsrt::Quiescent { idx, max_gt } if max_gt == t => {
                    if !work.is_quiescent() {
                        if let TrialAssertion::QuiescentBy { name, .. } = &trial.assertions[idx as usize] {
                            fail = Some((t, name.clone(), format!("circuit still active/oscillating at GT {}", t)));
                        }
                    }
                }
                _ => {}
            }
        }
        if fail.is_some() {
            break;
        }
    }

    let (passed, fail_gt, failed_assertion, detail) = match fail {
        Some((fgt, aname, msg)) => (false, Some(fgt), Some(aname), msg),
        None => (true, None, None, format!("all {} assertions passed", trial.assertions.len())),
    };

    let mut final_outputs = BTreeMap::new();
    for (oi, out) in circuit.outputs.iter().enumerate() {
        final_outputs.insert(out.name.clone(), prog.read_output(work, oi));
    }

    Some(TrialOutcome {
        name: trial.name.clone(),
        seed: trial.seed,
        passed,
        fail_gt,
        failed_assertion,
        detail,
        final_outputs,
        burnout_count: 0,
        items_lost: 0,
    })
}

fn run_single_trial_with_sim(
    sim: &mut Simulator,
    base: &Simulator,
    trial: &TrialCase,
) -> TrialOutcome {
    sim.reset_from(base);
    sim.record_events = false;
    sim.bedrock_rng_state = trial.seed;
    if let Some(ws) = trial.world_seed {
        sim.world_rng_state = ws;
    }
    run_single_trial_inner(sim, trial)
}

pub fn run_single_trial(
    circuit: &Circuit,
    version: MinecraftVersion,
    trial: &TrialCase,
) -> TrialOutcome {
    let mut sim = Simulator::from_circuit_version(circuit, version)
        .with_bedrock_seed(trial.seed);
    if let Some(ws) = trial.world_seed {
        sim = sim.with_world_seed(ws);
    }
    run_single_trial_inner(&mut sim, trial)
}

fn run_single_trial_inner(sim: &mut Simulator, trial: &TrialCase) -> TrialOutcome {
    if let Some(acts0) = trial.actions.get(&0) {
        for a in acts0 {
            apply_trial_action(sim, a);
        }
    }

    let mut fail: Option<(u64, String, String)> = None;

    for t in 1..=trial.total_ticks {
        if let Some(acts) = trial.actions.get(&t) {
            for a in acts {
                apply_trial_action(sim, a);
            }
        }
        sim.step_tick();

        // Check continuous & tick-exact assertions!
        for asrt in &trial.assertions {
            if fail.is_some() {
                break;
            }
            match asrt {
                TrialAssertion::OutputEquals {
                    name,
                    port,
                    expected,
                    at_gt,
                } if *at_gt == t => {
                    let got = sim.read_output(port).unwrap_or(0);
                    if got != *expected {
                        fail = Some((
                            t,
                            name.clone(),
                            format!("port {}={} (expected {}) at GT {}", port, got, expected, t),
                        ));
                    }
                }
                TrialAssertion::OutputNever {
                    name,
                    port,
                    forbidden,
                } => {
                    let got = sim.read_output(port).unwrap_or(0);
                    if got == *forbidden {
                        fail = Some((
                            t,
                            name.clone(),
                            format!("port {} hit forbidden value {} at GT {}", port, forbidden, t),
                        ));
                    }
                }
                TrialAssertion::NoBurnout { name } => {
                    if sim.burnout_count > 0 {
                        fail = Some((
                            t,
                            name.clone(),
                            format!("torch burnout occurred (count={}) at GT {}", sim.burnout_count, t),
                        ));
                    }
                }
                TrialAssertion::NoWaterFlood { name } => {
                    if !sim.water_floods.is_empty() {
                        fail = Some((
                            t,
                            name.clone(),
                            format!("water destroyed redstone at {:?}", sim.water_floods[0].pos),
                        ));
                    }
                }
                TrialAssertion::NoItemLoss { name } => {
                    if sim.items_lost > 0 {
                        fail = Some((
                            t,
                            name.clone(),
                            format!("{} item(s) destroyed/lost by GT {}", sim.items_lost, t),
                        ));
                    }
                }
                TrialAssertion::ContainerHasItem {
                    name,
                    pos,
                    item,
                    min_count,
                    at_gt,
                } if *at_gt == t => {
                    let got = sim
                        .inventories
                        .get(pos)
                        .map(|inv| inv.count_item(item))
                        .unwrap_or(0);
                    if got < *min_count {
                        fail = Some((
                            t,
                            name.clone(),
                            format!(
                                "container {} has {}x '{}' (expected >= {}) at GT {}",
                                pos, got, item, min_count, t
                            ),
                        ));
                    }
                }
                TrialAssertion::ContainerTotal {
                    name,
                    pos,
                    min_count,
                    max_count,
                    at_gt,
                } if *at_gt == t => {
                    let got = if let Some(inv) = sim.inventories.get(pos) {
                        inv.total_items()
                    } else {
                        match sim.blocks.get(pos) {
                            Some(crate::types::Block::Container { items, .. })
                            | Some(crate::types::Block::Hopper { items, .. })
                            | Some(crate::types::Block::Dropper { items, .. })
                            | Some(crate::types::Block::Dispenser { items, .. }) => *items,
                            _ => 0,
                        }
                    };
                    if got < *min_count || got > *max_count {
                        fail = Some((
                            t,
                            name.clone(),
                            format!(
                                "container {} total={} (expected {}..={}) at GT {}",
                                pos, got, min_count, max_count, t
                            ),
                        ));
                    }
                }
                TrialAssertion::BlockKindAt {
                    name,
                    pos,
                    expected_kind,
                    at_gt,
                } if *at_gt == t => {
                    let got = sim
                        .blocks
                        .get(pos)
                        .map(|b| b.kind_name().to_string())
                        .unwrap_or_else(|| "air".into());
                    if got != *expected_kind {
                        fail = Some((
                            t,
                            name.clone(),
                            format!("block at {} is '{}' (expected '{}') at GT {}", pos, got, expected_kind, t),
                        ));
                    }
                }
                TrialAssertion::QuiescentBy { name, max_gt } if *max_gt == t => {
                    if !sim.is_quiescent() {
                        fail = Some((
                            t,
                            name.clone(),
                            format!("circuit still active/oscillating at GT {}", t),
                        ));
                    }
                }
                TrialAssertion::PearlTeleported {
                    name,
                    min_count,
                    at_gt,
                } if *at_gt == t => {
                    if sim.pearl_teleports.len() < *min_count {
                        fail = Some((
                            t,
                            name.clone(),
                            format!(
                                "pearl_teleports={} (expected >= {}) at GT {}",
                                sim.pearl_teleports.len(),
                                min_count,
                                t
                            ),
                        ));
                    }
                }
                TrialAssertion::LoadedChunksMin {
                    name,
                    min_chunks,
                    at_gt,
                } if *at_gt == t => {
                    if sim.loaded_chunks.len() < *min_chunks {
                        fail = Some((
                            t,
                            name.clone(),
                            format!(
                                "loaded_chunks={} (expected >= {}) at GT {}",
                                sim.loaded_chunks.len(),
                                min_chunks,
                                t
                            ),
                        ));
                    }
                }
                TrialAssertion::EntityCount {
                    name,
                    kind,
                    min_count,
                    max_count,
                    at_gt,
                } if *at_gt == t => {
                    let target = kind.to_ascii_lowercase();
                    let got = sim
                        .entities
                        .iter()
                        .filter(|e| {
                            if !e.alive {
                                return false;
                            }
                            if target == "any" || target == "*" {
                                return true;
                            }
                            if e.kind_name() == target {
                                return true;
                            }
                            if let crate::types::EntityKind::Mob { mob_type, .. } = e.kind {
                                if mob_type.as_str() == target {
                                    return true;
                                }
                            }
                            false
                        })
                        .count();
                    if got < *min_count || got > *max_count {
                        fail = Some((
                            t,
                            name.clone(),
                            format!(
                                "entity count '{}'={} (expected {}..={}) at GT {}",
                                kind, got, min_count, max_count, t
                            ),
                        ));
                    }
                }
                _ => {}
            }
        }
        if fail.is_some() {
            break;
        }
    }

    let (passed, fail_gt, failed_assertion, detail) = match fail {
        Some((gt, aname, msg)) => (false, Some(gt), Some(aname), msg),
        None => (true, None, None, format!("all {} assertions passed", trial.assertions.len())),
    };

    TrialOutcome {
        name: trial.name.clone(),
        seed: trial.seed,
        passed,
        fail_gt,
        failed_assertion,
        detail,
        final_outputs: sim.read_outputs(),
        burnout_count: sim.burnout_count,
        items_lost: sim.items_lost,
    }
}

/// Run an entire batch of automated trials in PARALLEL across available CPU cores (native)
/// or cleanly in-process (WASM)! Zero external dependencies!
pub fn run_trials_parallel(
    circuit: &Circuit,
    version: MinecraftVersion,
    trials: &[TrialCase],
    max_threads: usize,
) -> TrialSuiteReport {
    #[cfg(not(target_arch = "wasm32"))]
    let t0 = std::time::Instant::now();

    let total = trials.len();
    if total == 0 {
        return TrialSuiteReport {
            total: 0,
            passed: 0,
            failed: 0,
            threads_used: 1,
            elapsed_ms: 0.0,
            outcomes: Vec::new(),
        };
    }

    // Fast-path A0: Ultra-compact DirectFlat16 with lazy state allocation + 2^N DAG steady-state LUT!
    let all_direct_eligible = trials.iter().all(trial_is_compiled_eligible);
    if all_direct_eligible {
        if let Some(prog16) = compile_direct_flat16_lazy(circuit, version) {
            let dag_ctx = build_dag_steady_ctx(circuit, &prog16);
            let mut direct_outcomes: Option<Vec<TrialOutcome>> = None;
            let threads_used;

            #[cfg(not(target_arch = "wasm32"))]
            {
                let workers = if total < 2048 {
                    1
                } else {
                    let avail = std::thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(1);
                    max_threads.clamp(1, avail).min(total)
                };
                threads_used = workers;
                if workers <= 1 {
                    let mut base_st: Option<DirectFlat16State> = None;
                    let mut work: Option<DirectFlat16State> = None;
                    let mut out = Vec::with_capacity(total);
                    let mut ok = true;
                    for tc in trials {
                        if let Some(res) = run_single_trial_direct16(
                            circuit,
                            &prog16,
                            dag_ctx.as_ref(),
                            &mut base_st,
                            &mut work,
                            tc,
                        ) {
                            out.push(res);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        direct_outcomes = Some(out);
                    }
                } else {
                    let chunk_size = (total + workers - 1) / workers;
                    let prog_ref = &prog16;
                    let dctx_ref = dag_ctx.as_ref();
                    let parts: Vec<Option<Vec<TrialOutcome>>> = std::thread::scope(|s| {
                        let mut handles = Vec::with_capacity(workers);
                        for chunk in trials.chunks(chunk_size) {
                            handles.push(s.spawn(move || {
                                let mut base_st: Option<DirectFlat16State> = None;
                                let mut work: Option<DirectFlat16State> = None;
                                let mut out = Vec::with_capacity(chunk.len());
                                for tc in chunk {
                                    let res = run_single_trial_direct16(
                                        circuit,
                                        prog_ref,
                                        dctx_ref,
                                        &mut base_st,
                                        &mut work,
                                        tc,
                                    )?;
                                    out.push(res);
                                }
                                Some(out)
                            }));
                        }
                        handles.into_iter().map(|h| h.join().expect("trial worker panicked")).collect()
                    });
                    if parts.iter().all(Option::is_some) {
                        direct_outcomes = Some(parts.into_iter().flatten().flatten().collect());
                    }
                }
            }

            #[cfg(target_arch = "wasm32")]
            {
                let _ = max_threads;
                threads_used = 1;
                let mut base_st: Option<DirectFlat16State> = None;
                let mut work: Option<DirectFlat16State> = None;
                let mut out = Vec::with_capacity(total);
                let mut ok = true;
                for tc in trials {
                    if let Some(res) = run_single_trial_direct16(
                        circuit,
                        &prog16,
                        dag_ctx.as_ref(),
                        &mut base_st,
                        &mut work,
                        tc,
                    ) {
                        out.push(res);
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    direct_outcomes = Some(out);
                }
            }

            if let Some(outcomes) = direct_outcomes {
                #[cfg(not(target_arch = "wasm32"))]
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                #[cfg(target_arch = "wasm32")]
                let elapsed_ms = 0.0;
                let passed = outcomes.iter().filter(|o| o.passed).count();
                let failed = total - passed;
                return TrialSuiteReport {
                    total,
                    passed,
                    failed,
                    threads_used,
                    elapsed_ms,
                    outcomes,
                };
            }
        }
    }

    // Fast-path A: Zero-allocation DirectFlat64 compiled trial runner for pure redstone I/O trials!
    if all_direct_eligible {
        if let Some(prog) = compile_direct_flat64(circuit, version) {
            let base_st = DirectFlat64State::from_program(&prog);
            if !base_st.burnout_detected && !base_st.overflow {
                let mut direct_outcomes: Option<Vec<TrialOutcome>> = None;
                let threads_used;

                #[cfg(not(target_arch = "wasm32"))]
                {
                    let avail = std::thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(1);
                    let workers = if total < 2048 { 1 } else { max_threads.clamp(1, avail).min(total) };
                    threads_used = workers;
                    if workers <= 1 {
                        let mut work = base_st.clone();
                        let mut out = Vec::with_capacity(total);
                        let mut ok = true;
                        for tc in trials {
                            if let Some(res) = run_single_trial_direct(circuit, &prog, &base_st, &mut work, tc) {
                                out.push(res);
                            } else {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            direct_outcomes = Some(out);
                        }
                    } else {
                        let chunk_size = (total + workers - 1) / workers;
                        let prog_ref = &prog;
                        let base_ref = &base_st;
                        let parts: Vec<Option<Vec<TrialOutcome>>> = std::thread::scope(|s| {
                            let mut handles = Vec::with_capacity(workers);
                            for chunk in trials.chunks(chunk_size) {
                                handles.push(s.spawn(move || {
                                    let mut work = base_ref.clone();
                                    let mut out = Vec::with_capacity(chunk.len());
                                    for tc in chunk {
                                        let res = run_single_trial_direct(circuit, prog_ref, base_ref, &mut work, tc)?;
                                        out.push(res);
                                    }
                                    Some(out)
                                }));
                            }
                            handles.into_iter().map(|h| h.join().expect("trial worker panicked")).collect()
                        });
                        if parts.iter().all(Option::is_some) {
                            direct_outcomes = Some(parts.into_iter().flatten().flatten().collect());
                        }
                    }
                }

                #[cfg(target_arch = "wasm32")]
                {
                    let _ = max_threads;
                    threads_used = 1;
                    let mut work = base_st.clone();
                    let mut out = Vec::with_capacity(total);
                    let mut ok = true;
                    for tc in trials {
                        if let Some(res) = run_single_trial_direct(circuit, &prog, &base_st, &mut work, tc) {
                            out.push(res);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        direct_outcomes = Some(out);
                    }
                }

                if let Some(outcomes) = direct_outcomes {
                    #[cfg(not(target_arch = "wasm32"))]
                    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                    #[cfg(target_arch = "wasm32")]
                    let elapsed_ms = 0.0;
                    let passed = outcomes.iter().filter(|o| o.passed).count();
                    let failed = total - passed;
                    return TrialSuiteReport {
                        total,
                        passed,
                        failed,
                        threads_used,
                        elapsed_ms,
                        outcomes,
                    };
                }
            }
        }
    }

    // Path B: Full Voxel/Physics/Storage Simulator — build ONE baseline Simulator and reuse via `reset_from` per worker!
    let baseline_sim = Simulator::from_circuit_version(circuit, version).with_events(true);

    #[cfg(not(target_arch = "wasm32"))]
    let (outcomes, threads_used) = {
        let avail = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let workers = max_threads.clamp(1, avail).min(total);
        if workers <= 1 {
            let mut work_sim = baseline_sim.clone();
            let out: Vec<TrialOutcome> = trials
                .iter()
                .map(|tc| run_single_trial_with_sim(&mut work_sim, &baseline_sim, tc))
                .collect();
            (out, 1)
        } else {
            let chunk_size = (total + workers - 1) / workers;
            let mut results: Vec<Vec<TrialOutcome>> = Vec::with_capacity(workers);
            let base_ref = &baseline_sim;
            std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(workers);
                for chunk in trials.chunks(chunk_size) {
                    handles.push(s.spawn(move || {
                        let mut work_sim = base_ref.clone();
                        chunk
                            .iter()
                            .map(|tc| run_single_trial_with_sim(&mut work_sim, base_ref, tc))
                            .collect::<Vec<_>>()
                    }));
                }
                for h in handles {
                    results.push(h.join().expect("trial worker panicked"));
                }
            });
            (results.into_iter().flatten().collect(), workers)
        }
    };

    #[cfg(target_arch = "wasm32")]
    let (outcomes, threads_used) = {
        let _ = max_threads;
        let mut work_sim = baseline_sim.clone();
        let out: Vec<TrialOutcome> = trials
            .iter()
            .map(|tc| run_single_trial_with_sim(&mut work_sim, &baseline_sim, tc))
            .collect();
        (out, 1)
    };

    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms = 0.0;

    let passed = outcomes.iter().filter(|o| o.passed).count();
    let failed = total - passed;

    TrialSuiteReport {
        total,
        passed,
        failed,
        threads_used,
        elapsed_ms,
        outcomes,
    }
}
