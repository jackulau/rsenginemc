use std::io::{self, BufRead, Write};
use std::time::Instant;

use rsforge::compiler::verify_and_benchmark_jit;
use rsforge::library::{get_template, list_templates};
use rsforge::optimize::*;
use rsforge::rpc::RpcState;
use rsforge::sim::Simulator;
use rsforge::timeline::TimelineAction;
use rsforge::trials::{run_trials_parallel, TrialAssertion, TrialCase};
use rsforge::verify::*;
use rsforge::versions::MinecraftVersion;
use rsforge::world_logic::analyze_world_logic;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 {
        match args[1].as_str() {
            "serve" | "rpc" => run_rpc_loop(),
            "templates" => {
                for (name, desc) in list_templates() {
                    println!("{:<24} - {}", name, desc);
                }
            }
            "bench" => run_benchmark(),
            "show" if args.len() >= 3 => match get_template(&args[2]) {
                Ok(c) => print!("{}", c.render_ascii()),
                Err(e) => {
                    eprintln!("Error: {}", e);
                    std::process::exit(1);
                }
            },
            "eval" => {
                let mut buf = String::new();
                io::stdin().read_line(&mut buf).ok();
                let mut state = RpcState::new();
                let resp = state.handle_line(&buf);
                println!("{}", resp.to_json_string());
            }
            _ => print_usage(),
        }
    } else {
        run_rpc_loop();
    }
}

fn print_usage() {
    eprintln!("rsforge (RSEngineMC) — Multi-Version Minecraft Redstone Simulation, Verification, JIT & Hill-Climbing Engine");
    eprintln!("Usage:");
    eprintln!("  rsforge serve            Run newline-delimited JSON-RPC server on stdin/stdout");
    eprintln!("  rsforge templates        List built-in verified redstone & storage-tech templates");
    eprintln!("  rsforge show <template>  Render ASCII layers of a template");
    eprintln!("  rsforge bench            Run verification, hill-climbing & Compiled JIT benchmarks");
}

fn run_rpc_loop() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut state = RpcState::new();
    for line in stdin.lock().lines() {
        let Ok(l) = line else { break };
        if l.trim().is_empty() {
            continue;
        }
        let resp = state.handle_line(&l);
        let _ = writeln!(out, "{}", resp.to_json_string());
        let _ = out.flush();
    }
}

fn run_benchmark() {
    let xor = get_template("xor_gate").unwrap();
    let vecs = build_vectors_from_spec(&xor, "Y = A ^ B", None).unwrap();
    let t0 = Instant::now();
    let n_runs = 2000;
    for _ in 0..n_runs {
        let rep = verify_truth_table(&xor, &vecs, 20, 0, false);
        assert!(rep.verified);
    }
    let dt = t0.elapsed().as_secs_f64();
    println!(
        "Exhaustive XOR verification: {} runs in {:.3}s ({:.0} full verifications/sec)",
        n_runs,
        dt,
        n_runs as f64 / dt
    );

    let bulky = get_template("xor_bulky").unwrap();
    let t1 = Instant::now();
    let opt = optimize_circuit(
        &bulky,
        &vecs,
        &OptimizeConfig {
            steps: 500,
            restarts: 2,
            ..Default::default()
        },
    );
    println!(
        "Hill-climb xor_bulky ({:.1}ms, {} evals): vol {} -> {}, latency {} -> {} GT, blocks {} -> {}",
        t1.elapsed().as_secs_f64() * 1000.0,
        opt.evaluations,
        opt.initial_metrics.volume,
        opt.best_metrics.volume,
        opt.initial_metrics.worst_latency_gt,
        opt.best_metrics.worst_latency_gt,
        opt.initial_metrics.block_count,
        opt.best_metrics.block_count
    );

    let pipe = get_template("cpu_pipeline_32").unwrap();
    let jrep = verify_and_benchmark_jit(&pipe, MinecraftVersion::Java1_21, 500_000);
    println!(
        "Compiled Redstone JIT (cpu_pipeline_32, {} nodes, {} dust collapsed): Voxel={:.0} TPS | JIT={:.0} TPS | Speedup={:.1}x | BitExact={}",
        jrep.node_count,
        jrep.collapsed_dust,
        jrep.voxel_tps,
        jrep.jit_tps,
        jrep.speedup_x,
        jrep.bit_exact
    );

    // Extended native engine benchmarks (zero IPC overhead)
    let sub = get_template("analog_subtractor").unwrap();
    let avecs = build_vectors_from_spec(&sub, "Y = sub(A, B)", None).unwrap();
    let ta = Instant::now();
    let n_a = 200;
    for _ in 0..n_a {
        let rep = verify_truth_table(&sub, &avecs, 16, 0, false);
        assert!(rep.verified);
    }
    let dt_a = ta.elapsed().as_secs_f64();
    println!(
        "Analog 16x16=256 verification: {} runs in {:.3}s ({:.2}ms/run, {:.0} vectors/sec)",
        n_a,
        dt_a,
        (dt_a * 1000.0) / n_a as f64,
        (n_a * avecs.len()) as f64 / dt_a
    );

    let mut trials = Vec::with_capacity(128);
    for i in 0..128u64 {
        let a = (i & 1) as u8;
        let b = ((i >> 1) & 1) as u8;
        let mut actions = std::collections::BTreeMap::new();
        actions.insert(
            2,
            vec![
                TimelineAction::SetInput { port: "A".into(), value: a },
                TimelineAction::SetInput { port: "B".into(), value: b },
            ],
        );
        trials.push(TrialCase {
            name: format!("t{}", i),
            seed: i + 1,
            total_ticks: 40,
            actions,
            assertions: vec![
                TrialAssertion::NoBurnout { name: "nb".into() },
                TrialAssertion::OutputEquals { name: "y".into(), port: "Y".into(), expected: a ^ b, at_gt: 24 },
            ],
        });
    }
    let tr = run_trials_parallel(&xor, MinecraftVersion::Java1_21_4, &trials, 8);
    assert_eq!(tr.passed, 128);
    println!(
        "Parallel Trials (128x xor_gate x 40GT): {:.3}ms ({}/{} passed, {} threads)",
        tr.elapsed_ms, tr.passed, tr.total, tr.threads_used
    );

    let sorter = get_template("impulsesv_item_sorter").unwrap();
    let mut s_sim = Simulator::from_circuit(&sorter);
    let ts = Instant::now();
    s_sim.step_ticks(20_000);
    let dt_s = ts.elapsed().as_secs_f64();
    println!(
        "Storage Voxel Sim (impulsesv_item_sorter, 20k GT): {:.0} TPS ({:.2}ms)",
        20_000.0 / dt_s,
        dt_s * 1000.0
    );

    let bee = get_template("beehive_froglight_smelter").unwrap();
    let mut b_sim = Simulator::from_circuit(&bee);
    let tb = Instant::now();
    b_sim.step_ticks(10_000);
    let dt_b = tb.elapsed().as_secs_f64();
    println!(
        "Farm/Mob Physics Sim (beehive_froglight_smelter, 10k GT): {:.0} TPS ({:.2}ms)",
        10_000.0 / dt_b,
        dt_b * 1000.0
    );

    let creeper = get_template("creeper_trapdoor_farm").unwrap();
    let env = creeper.effective_environment();
    let tw = Instant::now();
    let n_w = 500;
    for _ in 0..n_w {
        let rep = analyze_world_logic(&creeper, MinecraftVersion::Java1_21_4, &env);
        assert!(rep.creeper_only_cells > 0);
    }
    let dt_w = tw.elapsed().as_secs_f64();
    println!(
        "World-Logic Light+Spawn BFS (creeper_379): {} runs in {:.3}s ({:.3}ms/run)",
        n_w,
        dt_w,
        (dt_w * 1000.0) / n_w as f64
    );
}
