use std::collections::BTreeMap;

use crate::sim::Simulator;
use crate::timeline::TimelineAction;
use crate::types::{Circuit, Pos};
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

pub fn run_single_trial(
    circuit: &Circuit,
    version: MinecraftVersion,
    trial: &TrialCase,
) -> TrialOutcome {
    let mut sim = Simulator::from_circuit_version(circuit, version)
        .with_events(true)
        .with_bedrock_seed(trial.seed);

    if let Some(acts0) = trial.actions.get(&0) {
        for a in acts0 {
            apply_trial_action(&mut sim, a);
        }
    }

    let mut fail: Option<(u64, String, String)> = None;

    for t in 1..=trial.total_ticks {
        if let Some(acts) = trial.actions.get(&t) {
            for a in acts {
                apply_trial_action(&mut sim, a);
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

    #[cfg(not(target_arch = "wasm32"))]
    let (outcomes, threads_used) = {
        let avail = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let workers = max_threads.clamp(1, avail).min(total);
        if workers <= 1 {
            let out: Vec<TrialOutcome> = trials
                .iter()
                .map(|tc| run_single_trial(circuit, version, tc))
                .collect();
            (out, 1)
        } else {
            let chunk_size = (total + workers - 1) / workers;
            let mut results: Vec<Vec<TrialOutcome>> = Vec::with_capacity(workers);
            std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(workers);
                for chunk in trials.chunks(chunk_size) {
                    handles.push(s.spawn(move || {
                        chunk
                            .iter()
                            .map(|tc| run_single_trial(circuit, version, tc))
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
        let out: Vec<TrialOutcome> = trials
            .iter()
            .map(|tc| run_single_trial(circuit, version, tc))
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
