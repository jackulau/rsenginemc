use std::io::{self, BufRead, Write};

use rsforge::library::{get_template, list_templates};
use rsforge::rpc::{run_native_bench_json, RpcState};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 {
        match args[1].as_str() {
            "serve" | "rpc" => run_rpc_loop(),
            "templates" => {
                for (name, desc) in list_templates() {
                    println!("{:<28} - {}", name, desc);
                }
            }
            "bench" => run_benchmark(&args[2..]),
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
    eprintln!("  rsforge serve                                   Run newline-delimited JSON-RPC server on stdin/stdout");
    eprintln!("  rsforge templates                               List built-in verified redstone & storage-tech templates");
    eprintln!("  rsforge show <template>                         Render ASCII layers of a template");
    eprintln!("  rsforge bench [--json] [--quick] [--filter X]   Run verification, hill-climbing, physics & Compiled JIT benchmarks");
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

fn run_benchmark(flags: &[String]) {
    let mut as_json = false;
    let mut quick = false;
    let mut filter: Option<String> = None;
    let mut i = 0usize;
    while i < flags.len() {
        match flags[i].as_str() {
            "--json" => as_json = true,
            "--quick" => quick = true,
            "--filter" if i + 1 < flags.len() => {
                i += 1;
                filter = Some(flags[i].clone());
            }
            s if s.starts_with("--filter=") => {
                filter = Some(s["--filter=".len()..].to_string());
            }
            _ => {}
        }
        i += 1;
    }

    let report = run_native_bench_json(quick, filter.as_deref());
    if as_json {
        println!("{}", report.to_json_string());
        return;
    }
    if let Some(arr) = report.get("metrics").and_then(|v| v.as_arr()) {
        println!("RSEngineMC Native Benchmark Suite (quick={}):", quick);
        println!("{:-<96}", "");
        for m in arr {
            let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let value = m.get("value").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let unit = m.get("unit").and_then(|v| v.as_str()).unwrap_or("");
            let detail = m.get("detail").and_then(|v| v.as_str()).unwrap_or("");
            let val_fmt = if value >= 1_000_000.0 {
                format!("{:.2}M", value / 1_000_000.0)
            } else if value >= 10_000.0 {
                format!("{:.0}", value)
            } else {
                format!("{:.3}", value)
            };
            println!("{:<25} {:>12} {:<18} | {}", name, val_fmt, unit, detail);
        }
    }
}
