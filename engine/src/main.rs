use std::collections::{BTreeMap, HashMap};
use std::io::{self, BufRead, Write};
use std::time::Instant;

use rsforge::drc::{run_drc_for_version, DrcReport};
use rsforge::json::*;
use rsforge::library::{get_template, list_templates};
use rsforge::optimize::*;
use rsforge::sim::{SimEvent, Simulator};
use rsforge::types::*;
use rsforge::verify::*;
use rsforge::versions::MinecraftVersion;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 {
        match args[1].as_str() {
            "serve" | "rpc" => run_rpc_loop(),
            "templates" => {
                for (name, desc) in list_templates() {
                    println!("{:<22} - {}", name, desc);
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
                // Single JSON request from stdin -> JSON response on stdout
                let mut buf = String::new();
                io::stdin().read_line(&mut buf).ok();
                let resp = handle_request_line(&buf);
                println!("{}", resp.to_json_string());
            }
            _ => print_usage(),
        }
    } else {
        // Default: newline-delimited JSON-RPC server on stdio!
        run_rpc_loop();
    }
}

fn print_usage() {
    eprintln!("rsforge — Minecraft Java 1.21 Redstone Simulation, Verification & Hill-Climbing Engine");
    eprintln!("Usage:");
    eprintln!("  rsforge serve            Run newline-delimited JSON-RPC server on stdin/stdout");
    eprintln!("  rsforge templates        List built-in verified redstone templates");
    eprintln!("  rsforge show <template>  Render ASCII layers of a template");
    eprintln!("  rsforge bench            Run throughput & optimization benchmarks");
}

fn run_rpc_loop() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut sessions: HashMap<u64, Simulator> = HashMap::new();
    let mut next_sid: u64 = 1;
    for line in stdin.lock().lines() {
        let Ok(l) = line else { break };
        if l.trim().is_empty() {
            continue;
        }
        let resp = handle_request_line_stateful(&l, &mut sessions, &mut next_sid);
        let _ = writeln!(out, "{}", resp.to_json_string());
        let _ = out.flush();
    }
}

fn handle_request_line(line: &str) -> Json {
    let mut sessions = HashMap::new();
    let mut next_sid = 1;
    handle_request_line_stateful(line, &mut sessions, &mut next_sid)
}

fn handle_request_line_stateful(
    line: &str,
    sessions: &mut HashMap<u64, Simulator>,
    next_sid: &mut u64,
) -> Json {
    let req = match Json::parse(line) {
        Ok(v) => v,
        Err(e) => return err_resp(None, format!("json parse error: {}", e)),
    };
    let id = req.get("id").cloned();
    let method = match req.get("method").and_then(Json::as_str) {
        Some(m) => m,
        None => return err_resp(id, "missing 'method'"),
    };
    let params = req.get("params").cloned().unwrap_or_else(Json::obj);

    // Stateful real-time co-simulation sessions (used by MuJoCo / RL loops!)
    let res = match method {
        "sim_open" => (|| -> Result<Json, String> {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(c.version);
            let mut sim = Simulator::from_circuit_version(&c, ver);
            let settle = params.get("settle_ticks").and_then(Json::as_u64).unwrap_or(0);
            if settle > 0 {
                sim.run_until_settled(settle);
            }
            let sid = *next_sid;
            *next_sid += 1;
            let outs = sim.read_outputs();
            sessions.insert(sid, sim);
            let mut o = Json::obj();
            o.insert("session_id", Json::Num(sid as f64));
            o.insert("outputs", map_u8_to_json(&outs));
            Ok(o)
        })(),
        "sim_step" => (|| -> Result<Json, String> {
            let sid = params.get("session_id").and_then(Json::as_u64).ok_or("missing session_id")?;
            let sim = sessions.get_mut(&sid).ok_or("unknown session_id")?;
            if let Some(in_map) = params.get("inputs").and_then(Json::as_obj) {
                for (k, v) in in_map {
                    if let Some(val) = v.as_u64() {
                        let _ = sim.set_input(k, val as u8);
                    }
                }
            }
            let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(1);
            sim.step_ticks(ticks);
            let mut o = Json::obj();
            o.insert("gt", Json::Num(sim.gt as f64));
            o.insert("outputs", map_u8_to_json(&sim.read_outputs()));
            Ok(o)
        })(),
        "sim_close" => (|| -> Result<Json, String> {
            let sid = params.get("session_id").and_then(Json::as_u64).ok_or("missing session_id")?;
            sessions.remove(&sid);
            let mut o = Json::obj();
            o.insert("closed", Json::Bool(true));
            Ok(o)
        })(),
        _ => dispatch(method, &params),
    };

    match res {
        Ok(r) => ok_resp(id, r),
        Err(e) => err_resp(id, e),
    }
}

fn ok_resp(id: Option<Json>, result: Json) -> Json {
    let mut o = Json::obj();
    if let Some(i) = id {
        o.insert("id", i);
    }
    o.insert("ok", Json::Bool(true));
    o.insert("result", result);
    o
}

fn err_resp(id: Option<Json>, msg: impl Into<String>) -> Json {
    let mut o = Json::obj();
    if let Some(i) = id {
        o.insert("id", i);
    }
    o.insert("ok", Json::Bool(false));
    o.insert("error", Json::Str(msg.into()));
    o
}

fn dispatch(method: &str, params: &Json) -> Result<Json, String> {
    match method {
        "ping" => {
            let mut o = Json::obj();
            o.insert("engine", Json::Str("rsforge".into()));
            o.insert("version", Json::Str("0.2.0".into()));
            o.insert(
                "minecraft_editions",
                Json::Arr(
                    MinecraftVersion::ALL
                        .iter()
                        .map(|v| Json::Str(v.as_str().into()))
                        .collect(),
                ),
            );
            Ok(o)
        }
        "list_versions" => {
            let arr: Vec<Json> = MinecraftVersion::ALL
                .iter()
                .map(|v| {
                    let r = v.rules();
                    let mut o = Json::obj();
                    o.insert("version", Json::Str(v.as_str().into()));
                    o.insert("quasi_connectivity", Json::Bool(r.quasi_connectivity));
                    o.insert("sticky_piston_spit", Json::Bool(r.sticky_piston_spit));
                    o.insert("movable_tile_entities", Json::Bool(r.movable_tile_entities));
                    o.insert("glass_blocks_downward_dust", Json::Bool(r.transparent_blocks_downward_dust));
                    o.insert("dust_redirects_into_pistons", Json::Bool(r.dust_redirects_into_pistons));
                    o.insert("comparator_side_redstone_block", Json::Bool(r.comparator_side_redstone_block));
                    o.insert("comparator_through_solid_override_15", Json::Bool(r.comparator_through_solid_override_15));
                    o.insert("trapdoor_breaks_when_pushed", Json::Bool(r.trapdoor_breaks_when_pushed));
                    o.insert("movable_noteblock", Json::Bool(r.movable_noteblock));
                    o.insert("glass_supports_dust", Json::Bool(r.glass_supports_dust));
                    o.insert("dust_climb_transparent_bends", Json::Bool(r.dust_climb_transparent_bends));
                    o.insert("honey_is_conductor", Json::Bool(r.honey_is_conductor));
                    o.insert("copper_bulb_cuts_wire", Json::Bool(r.copper_bulb_cuts_wire));
                    o.insert("soft_inversion_piston_torch", Json::Bool(r.soft_inversion_piston_torch));
                    o.insert("experimental_wire_order", Json::Bool(r.experimental_wire_order));
                    o.insert("bedrock_random_order", Json::Bool(r.bedrock_random_order));
                    o.insert("has_copper_bulb", Json::Bool(r.has_copper_bulb));
                    o
                })
                .collect();
            Ok(Json::Arr(arr))
        }
        "list_templates" => {
            let arr: Vec<Json> = list_templates()
                .into_iter()
                .map(|(n, d)| {
                    let mut o = Json::obj();
                    o.insert("name", Json::Str(n.into()));
                    o.insert("description", Json::Str(d.into()));
                    o
                })
                .collect();
            Ok(Json::Arr(arr))
        }
        "get_template" => {
            let name = params
                .get("name")
                .and_then(Json::as_str)
                .ok_or("missing 'name'")?;
            let c = get_template(name)?;
            Ok(circuit_to_json(&c))
        }
        "render_ascii" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let mut o = Json::obj();
            o.insert("ascii", Json::Str(c.render_ascii()));
            o.insert("volume", Json::Num(c.volume() as f64));
            o.insert("block_count", Json::Num(c.block_count() as f64));
            o.insert("component_count", Json::Num(c.component_count() as f64));
            o.insert("resource_cost", Json::Num(c.resource_cost() as f64));
            Ok(o)
        }
        "drc" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(c.version);
            Ok(drc_to_json(&run_drc_for_version(&c, ver)))
        }
        "simulate" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(c.version);
            let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(20);
            let record_frames = params
                .get("record_frames")
                .and_then(Json::as_bool)
                .unwrap_or(false);
            let schedule = parse_schedule(params.get("schedule"))?;

            let mut sim = Simulator::from_circuit_version(&c, ver).with_events(true);
            if let Some(wt) = params.get("world_time").and_then(Json::as_u64) {
                sim.set_world_time(wt);
            }
            if let Some(init_map) = params.get("inputs").and_then(Json::as_obj) {
                for (k, v) in init_map {
                    if let Some(val) = v.as_u64() {
                        let _ = sim.set_input(k, val as u8);
                    }
                }
            }

            let mut sched_by_gt: BTreeMap<u64, Vec<(String, u8)>> = BTreeMap::new();
            for (gt, name, val) in schedule {
                sched_by_gt.entry(gt).or_default().push((name, val));
            }

            if let Some(evs) = sched_by_gt.get(&0) {
                for (name, val) in evs {
                    let _ = sim.set_input(name, *val);
                }
            }

            let mut trace = Vec::new();
            let mut frames = Vec::new();

            trace.push(trace_point_to_json(0, &sim.read_outputs()));
            if record_frames {
                frames.push(frame_to_json(0, &sim));
            }

            for t in 1..=ticks {
                if let Some(evs) = sched_by_gt.get(&t) {
                    for (name, val) in evs {
                        let _ = sim.set_input(name, *val);
                    }
                }
                sim.step_tick();
                trace.push(trace_point_to_json(t, &sim.read_outputs()));
                if record_frames {
                    frames.push(frame_to_json(t, &sim));
                }
            }

            let mut final_circuit = c.clone();
            final_circuit.version = ver;
            final_circuit.blocks = sim.blocks.clone();
            final_circuit.entities = sim.entities.clone();

            let mut o = Json::obj();
            o.insert("gt", Json::Num(sim.gt as f64));
            o.insert("version", Json::Str(ver.as_str().into()));
            o.insert("quiescent", Json::Bool(sim.is_quiescent()));
            o.insert("burnout_count", Json::Num(sim.burnout_count as f64));
            o.insert("water_flood_count", Json::Num(sim.water_floods.len() as f64));
            o.insert("outputs", map_u8_to_json(&sim.read_outputs()));
            o.insert("trace", Json::Arr(trace));
            o.insert(
                "entities",
                Json::Arr(sim.entities.iter().map(entity_to_json).collect()),
            );
            o.insert(
                "explosions",
                Json::Arr(
                    sim.explosions
                        .iter()
                        .map(|ex| {
                            let mut eo = Json::obj();
                            eo.insert("gt", Json::Num(ex.gt as f64));
                            eo.insert("pos", vec3_to_json(ex.pos));
                            eo.insert("blocks_destroyed", Json::Num(ex.blocks_destroyed as f64));
                            eo.insert("entities_pushed", Json::Num(ex.entities_pushed as f64));
                            eo
                        })
                        .collect(),
                ),
            );
            o.insert(
                "events",
                Json::Arr(sim.events.iter().map(sim_event_to_json).collect()),
            );
            o.insert("final_circuit", circuit_to_json(&final_circuit));
            if record_frames {
                o.insert("frames", Json::Arr(frames));
            }
            Ok(o)
        }
        "verify_truth_table" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(c.version);
            let settle_ticks = params
                .get("settle_ticks")
                .and_then(Json::as_u64)
                .unwrap_or(24);
            let require_drc = params
                .get("require_drc")
                .and_then(Json::as_bool)
                .unwrap_or(true);
            let vectors = parse_or_build_vectors(&c, params)?;
            let rep = verify_truth_table_version(&c, ver, &vectors, settle_ticks, 8, require_drc, 0);
            Ok(tt_report_to_json(&rep))
        }
        "verify_cross_version" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let settle_ticks = params
                .get("settle_ticks")
                .and_then(Json::as_u64)
                .unwrap_or(24);
            let require_drc = params
                .get("require_drc")
                .and_then(Json::as_bool)
                .unwrap_or(true);
            let versions: Vec<MinecraftVersion> = match params.get("versions").and_then(Json::as_arr) {
                Some(arr) if !arr.is_empty() => arr
                    .iter()
                    .filter_map(|v| v.as_str().and_then(MinecraftVersion::from_str))
                    .collect(),
                _ => MinecraftVersion::ALL.to_vec(),
            };
            let vectors = parse_or_build_vectors(&c, params)?;
            let rep = verify_cross_version(&c, &vectors, &versions, settle_ticks, require_drc);
            let mut o = Json::obj();
            o.insert("all_verified", Json::Bool(rep.all_verified));
            o.insert(
                "entries",
                Json::Arr(
                    rep.entries
                        .into_iter()
                        .map(|e| {
                            let mut eo = Json::obj();
                            eo.insert("version", Json::Str(e.version.as_str().into()));
                            eo.insert("verified", Json::Bool(e.verified));
                            eo.insert("drc_valid", Json::Bool(e.drc_valid));
                            eo.insert("drc_errors", Json::Num(e.drc_errors as f64));
                            eo.insert("accuracy", Json::Num(e.accuracy));
                            eo.insert("worst_latency_gt", Json::Num(e.worst_latency_gt as f64));
                            eo.insert("reason", Json::Str(e.reason));
                            eo
                        })
                        .collect(),
                ),
            );
            Ok(o)
        }
        "verify_bedrock_determinism" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let trials = params.get("trials").and_then(Json::as_u64).unwrap_or(16) as usize;
            let settle_ticks = params.get("settle_ticks").and_then(Json::as_u64).unwrap_or(24);
            let vectors = parse_or_build_vectors(&c, params)?;
            let (ok, passed, total) = verify_bedrock_determinism(&c, &vectors, trials, settle_ticks);
            let mut o = Json::obj();
            o.insert("deterministic", Json::Bool(ok));
            o.insert("passed_trials", Json::Num(passed as f64));
            o.insert("total_trials", Json::Num(total as f64));
            Ok(o)
        }
        "verify_physics" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let schedule = parse_schedule(params.get("schedule"))?;
            let total_ticks = params.get("total_ticks").and_then(Json::as_u64).unwrap_or(120);
            let assertions = parse_physics_assertions(params.get("assertions"))?;
            let rep = verify_physics(&c, &schedule, total_ticks, &assertions);
            let mut o = Json::obj();
            o.insert("verified", Json::Bool(rep.verified));
            o.insert("total_ticks", Json::Num(rep.total_ticks as f64));
            o.insert("water_floods", Json::Num(rep.water_floods as f64));
            o.insert("final_outputs", map_u8_to_json(&rep.final_outputs));
            o.insert(
                "explosions",
                Json::Arr(
                    rep.explosions
                        .iter()
                        .map(|ex| {
                            let mut eo = Json::obj();
                            eo.insert("gt", Json::Num(ex.gt as f64));
                            eo.insert("pos", vec3_to_json(ex.pos));
                            eo.insert("blocks_destroyed", Json::Num(ex.blocks_destroyed as f64));
                            eo.insert("entities_pushed", Json::Num(ex.entities_pushed as f64));
                            eo
                        })
                        .collect(),
                ),
            );
            o.insert(
                "results",
                Json::Arr(
                    rep.results
                        .into_iter()
                        .map(|r| {
                            let mut ro = Json::obj();
                            ro.insert("name", Json::Str(r.name));
                            ro.insert("passed", Json::Bool(r.passed));
                            ro.insert("detail", Json::Str(r.detail));
                            ro
                        })
                        .collect(),
                ),
            );
            Ok(o)
        }
        "optimize_tnt_cannon" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let fire_port = params
                .get("fire_port")
                .and_then(Json::as_str)
                .unwrap_or("FIRE");
            let target = vec3_from_json(params.get("target").ok_or("missing 'target'")?)?;
            let total_ticks = params.get("total_ticks").and_then(Json::as_u64).unwrap_or(140);
            let steps = params.get("steps").and_then(Json::as_u64).unwrap_or(40) as usize;
            let seed = params.get("seed").and_then(Json::as_u64).unwrap_or(42);
            let t0 = Instant::now();
            let rep = optimize_tnt_cannon(&c, fire_port, target, total_ticks, steps, seed);
            let mut o = Json::obj();
            o.insert("elapsed_ms", Json::Num(t0.elapsed().as_secs_f64() * 1000.0));
            o.insert("initial_dist", Json::Num(rep.initial_dist));
            o.insert("best_dist", Json::Num(rep.best_dist));
            o.insert("best_impact_pos", vec3_to_json(rep.best_impact_pos));
            o.insert("self_damage", Json::Num(rep.self_damage as f64));
            o.insert("evaluations", Json::Num(rep.evaluations as f64));
            o.insert("best_circuit", circuit_to_json(&rep.best_circuit));
            Ok(o)
        }
        "verify_symbolic_sat" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let spec = params
                .get("spec")
                .and_then(Json::as_str)
                .ok_or("missing 'spec'")?;
            let settle_ticks = params
                .get("settle_ticks")
                .and_then(Json::as_u64)
                .unwrap_or(24);
            let rep = verify_symbolic_sat(&c, spec, settle_ticks);
            let mut o = Json::obj();
            o.insert("status", Json::Str(rep.status));
            o.insert("verified", Json::Bool(rep.verified));
            o.insert("cnf_vars", Json::Num(rep.cnf_vars as f64));
            o.insert("cnf_clauses", Json::Num(rep.cnf_clauses as f64));
            o.insert("gate_count", Json::Num(rep.gate_count as f64));
            o.insert(
                "cycle_positions",
                Json::Arr(rep.cycle_positions.into_iter().map(pos_to_json).collect()),
            );
            o.insert(
                "counterexample",
                match rep.counterexample {
                    Some(m) => map_u8_to_json(&m),
                    None => Json::Null,
                },
            );
            o.insert(
                "sim_confirmed",
                match rep.sim_confirmed {
                    Some(b) => Json::Bool(b),
                    None => Json::Null,
                },
            );
            o.insert("notes", Json::Str(rep.notes));
            Ok(o)
        }
        "verify_fsm" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let fsm_j = params.get("fsm").ok_or("missing 'fsm'")?;
            let fsm = parse_fsm_spec(fsm_j)?;
            let max_states = params
                .get("max_states")
                .and_then(Json::as_u64)
                .unwrap_or(256) as usize;
            let rep = verify_fsm(&c, &fsm, max_states);
            let mut o = Json::obj();
            o.insert("verified", Json::Bool(rep.verified));
            o.insert("explored_states", Json::Num(rep.explored_states as f64));
            o.insert(
                "checked_transitions",
                Json::Num(rep.checked_transitions as f64),
            );
            o.insert("burnout_count", Json::Num(rep.burnout_count as f64));
            o.insert(
                "counterexample_path",
                Json::Arr(rep.counterexample_path.into_iter().map(Json::Str).collect()),
            );
            o.insert(
                "failure_reason",
                match rep.failure_reason {
                    Some(s) => Json::Str(s),
                    None => Json::Null,
                },
            );
            Ok(o)
        }
        "verify_temporal" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let schedule = parse_schedule(params.get("schedule"))?;
            let total_ticks = params
                .get("total_ticks")
                .and_then(Json::as_u64)
                .unwrap_or(60);
            let props = parse_temporal_props(params.get("properties"))?;
            let rep = verify_temporal(&c, &schedule, total_ticks, &props);
            let mut o = Json::obj();
            o.insert("verified", Json::Bool(rep.verified));
            o.insert("total_ticks", Json::Num(rep.total_ticks as f64));
            o.insert(
                "results",
                Json::Arr(
                    rep.results
                        .into_iter()
                        .map(|r| {
                            let mut ro = Json::obj();
                            ro.insert("name", Json::Str(r.name));
                            ro.insert("passed", Json::Bool(r.passed));
                            ro.insert("detail", Json::Str(r.detail));
                            ro
                        })
                        .collect(),
                ),
            );
            o.insert(
                "trace",
                Json::Arr(
                    rep.trace
                        .iter()
                        .map(|(t, m)| trace_point_to_json(*t, m))
                        .collect(),
                ),
            );
            Ok(o)
        }
        "verify_hazards" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let settle_ticks = params
                .get("settle_ticks")
                .and_then(Json::as_u64)
                .unwrap_or(24);
            let all_pairs = params
                .get("all_pairs")
                .and_then(Json::as_bool)
                .unwrap_or(false);
            let rep = verify_hazards(&c, settle_ticks, all_pairs);
            let mut o = Json::obj();
            o.insert("glitch_free", Json::Bool(rep.glitch_free));
            o.insert(
                "transitions_tested",
                Json::Num(rep.transitions_tested as f64),
            );
            o.insert("hazard_count", Json::Num(rep.hazard_count as f64));
            o.insert(
                "hazards",
                Json::Arr(
                    rep.hazards
                        .into_iter()
                        .take(16)
                        .map(|h| {
                            let mut ho = Json::obj();
                            ho.insert("from", map_u8_to_json(&h.from_inputs));
                            ho.insert("to", map_u8_to_json(&h.to_inputs));
                            ho.insert("output", Json::Str(h.output_port));
                            ho.insert("kind", Json::Str(h.hazard_kind));
                            ho.insert("transitions", Json::Num(h.transitions as f64));
                            ho.insert(
                                "waveform",
                                Json::Arr(h.waveform.into_iter().map(|v| Json::Num(v as f64)).collect()),
                            );
                            ho
                        })
                        .collect(),
                ),
            );
            Ok(o)
        }
        "verify_tileable" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let stride = match params.get("stride").and_then(Json::as_arr) {
                Some(a) if a.len() == 3 => (
                    a[0].as_i64().unwrap_or(0) as i32,
                    a[1].as_i64().unwrap_or(0) as i32,
                    a[2].as_i64().unwrap_or(1) as i32,
                ),
                _ => (0, 0, 1),
            };
            let settle_ticks = params
                .get("settle_ticks")
                .and_then(Json::as_u64)
                .unwrap_or(20);
            let rep = verify_tileable(&c, stride, settle_ticks);
            let mut o = Json::obj();
            o.insert("tileable", Json::Bool(rep.tileable));
            o.insert(
                "stride",
                Json::Arr(vec![
                    Json::Num(rep.stride.0 as f64),
                    Json::Num(rep.stride.1 as f64),
                    Json::Num(rep.stride.2 as f64),
                ]),
            );
            o.insert(
                "geometric_collisions",
                Json::Arr(rep.geometric_collisions.into_iter().map(pos_to_json).collect()),
            );
            o.insert("crosstalk_detected", Json::Bool(rep.crosstalk_detected));
            o.insert("cases_tested", Json::Num(rep.cases_tested as f64));
            o.insert(
                "crosstalk_witness",
                match rep.crosstalk_witness {
                    Some(s) => Json::Str(s),
                    None => Json::Null,
                },
            );
            o.insert(
                "leaked_positions",
                Json::Arr(rep.leaked_positions.into_iter().map(pos_to_json).collect()),
            );
            Ok(o)
        }
        "hill_climb" | "optimize" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let vectors = parse_or_build_vectors(&c, params)?;
            let mut cfg = OptimizeConfig::default();
            if let Some(s) = params.get("strategy").and_then(Json::as_str) {
                cfg.strategy = SearchStrategy::from_str(s);
            }
            if let Some(obj) = params.get("objective").and_then(Json::as_str) {
                cfg.objective = Objective::from_str(obj);
            }
            if let Some(steps) = params.get("steps").and_then(Json::as_u64) {
                cfg.steps = steps as usize;
            }
            if let Some(r) = params.get("restarts").and_then(Json::as_u64) {
                cfg.restarts = r as usize;
            }
            if let Some(seed) = params.get("seed").and_then(Json::as_u64) {
                cfg.seed = seed;
            }
            if let Some(st) = params.get("settle_ticks").and_then(Json::as_u64) {
                cfg.settle_ticks = st;
            }
            if let Some(drc) = params.get("enforce_drc").and_then(Json::as_bool) {
                cfg.enforce_drc = drc;
            }
            if let Some(aa) = params.get("allow_analog").and_then(Json::as_bool) {
                cfg.allow_analog = aa;
            }
            if let Some(eb) = params.get("editable_bounds") {
                if let (Some(mn), Some(mx)) = (eb.get("min"), eb.get("max")) {
                    cfg.editable_bounds = Some(Bounds::new(pos_from_json(mn)?, pos_from_json(mx)?));
                }
            }
            if let Some(ts) = params.get("tile_stride").and_then(Json::as_arr) {
                if ts.len() == 3 {
                    cfg.tile_stride = Some((
                        ts[0].as_i64().unwrap_or(0) as i32,
                        ts[1].as_i64().unwrap_or(0) as i32,
                        ts[2].as_i64().unwrap_or(1) as i32,
                    ));
                }
            }
            if let Some(vs) = params.get("versions").and_then(Json::as_arr) {
                cfg.target_versions = vs
                    .iter()
                    .filter_map(|v| v.as_str().and_then(MinecraftVersion::from_str))
                    .collect();
            } else if let Some(v) = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
            {
                cfg.target_versions = vec![v];
            }

            let t0 = Instant::now();
            let rep = optimize_circuit(&c, &vectors, &cfg);
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let mut o = Json::obj();
            o.insert("elapsed_ms", Json::Num(elapsed_ms));
            o.insert("evaluations", Json::Num(rep.evaluations as f64));
            o.insert("accepted_moves", Json::Num(rep.accepted_moves as f64));
            o.insert("pruned_blocks", Json::Num(rep.pruned_blocks as f64));
            o.insert("initial_metrics", eval_metrics_to_json(&rep.initial_metrics));
            o.insert("best_metrics", eval_metrics_to_json(&rep.best_metrics));
            o.insert("best_circuit", circuit_to_json(&rep.best_circuit));
            o.insert(
                "history",
                Json::Arr(
                    rep.history
                        .into_iter()
                        .map(|h| {
                            let mut ho = Json::obj();
                            ho.insert("step", Json::Num(h.step as f64));
                            ho.insert("score", Json::Num(h.score));
                            ho.insert("verified", Json::Bool(h.verified));
                            ho.insert("accuracy", Json::Num(h.accuracy));
                            ho.insert("volume", Json::Num(h.volume as f64));
                            ho.insert("worst_latency_gt", Json::Num(h.worst_latency_gt as f64));
                            ho.insert("component_count", Json::Num(h.component_count as f64));
                            ho
                        })
                        .collect(),
                ),
            );
            o.insert(
                "pareto_front",
                Json::Arr(
                    rep.pareto_front
                        .into_iter()
                        .map(|p| {
                            let mut po = Json::obj();
                            po.insert("volume", Json::Num(p.volume as f64));
                            po.insert("worst_latency_gt", Json::Num(p.worst_latency_gt as f64));
                            po.insert("component_count", Json::Num(p.component_count as f64));
                            po.insert("resource_cost", Json::Num(p.resource_cost as f64));
                            po
                        })
                        .collect(),
                ),
            );
            Ok(o)
        }
        other => Err(format!("unknown method '{}'", other)),
    }
}

fn parse_or_build_vectors(circuit: &Circuit, params: &Json) -> Result<Vec<TestVector>, String> {
    if let Some(arr) = params.get("vectors").and_then(Json::as_arr) {
        let mut vecs = Vec::with_capacity(arr.len());
        for item in arr {
            let mut inputs = BTreeMap::new();
            let mut expected = BTreeMap::new();
            if let Some(im) = item.get("inputs").and_then(Json::as_obj) {
                for (k, v) in im {
                    inputs.insert(k.clone(), v.as_u64().unwrap_or(0) as u8);
                }
            }
            if let Some(em) = item.get("expected").and_then(Json::as_obj) {
                for (k, v) in em {
                    expected.insert(k.clone(), v.as_u64().unwrap_or(0) as u8);
                }
            }
            vecs.push(TestVector { inputs, expected });
        }
        return Ok(vecs);
    }
    let spec = params
        .get("spec")
        .and_then(Json::as_str)
        .ok_or("provide either 'spec' or 'vectors'")?;
    let analog_vals: Option<Vec<u8>> = params
        .get("analog_values")
        .and_then(Json::as_arr)
        .map(|a| a.iter().filter_map(|v| v.as_u64().map(|x| x as u8)).collect());
    build_vectors_from_spec(circuit, spec, analog_vals.as_deref())
}

fn parse_schedule(j: Option<&Json>) -> Result<Vec<(u64, String, u8)>, String> {
    let mut out = Vec::new();
    let Some(arr) = j.and_then(Json::as_arr) else {
        return Ok(out);
    };
    for item in arr {
        let tick = item
            .get("tick")
            .or_else(|| item.get("gt"))
            .and_then(Json::as_u64)
            .unwrap_or(0);
        let port = item
            .get("port")
            .and_then(Json::as_str)
            .ok_or("schedule item missing 'port'")?;
        let val = item.get("value").and_then(Json::as_u64).unwrap_or(0) as u8;
        out.push((tick, port.to_string(), val));
    }
    Ok(out)
}

fn parse_fsm_spec(j: &Json) -> Result<FsmSpec, String> {
    let initial_state = j
        .get("initial_state")
        .and_then(Json::as_str)
        .unwrap_or("S0")
        .to_string();
    let settle_ticks = j.get("settle_ticks").and_then(Json::as_u64).unwrap_or(20);
    let initial_inputs = json_to_u8_map(j.get("initial_inputs"));
    let initial_expected_outputs = json_to_u8_map(j.get("initial_expected_outputs"));

    let mut transitions = Vec::new();
    if let Some(arr) = j.get("transitions").and_then(Json::as_arr) {
        for tr in arr {
            let from_state = tr
                .get("from")
                .and_then(Json::as_str)
                .ok_or("transition missing 'from'")?
                .to_string();
            let to_state = tr
                .get("to")
                .and_then(Json::as_str)
                .ok_or("transition missing 'to'")?
                .to_string();
            let event_name = tr
                .get("event")
                .and_then(Json::as_str)
                .unwrap_or("step")
                .to_string();
            let expected_outputs = json_to_u8_map(tr.get("expected"));
            let act_j = tr.get("action").ok_or("transition missing 'action'")?;
            let action = match act_j.get("type").and_then(Json::as_str).unwrap_or("set") {
                "pulse" => InputAction::Pulse {
                    port: act_j
                        .get("port")
                        .and_then(Json::as_str)
                        .ok_or("pulse missing 'port'")?
                        .to_string(),
                    high_val: act_j.get("high").and_then(Json::as_u64).unwrap_or(1) as u8,
                    low_val: act_j.get("low").and_then(Json::as_u64).unwrap_or(0) as u8,
                    duration_gt: act_j.get("duration_gt").and_then(Json::as_u64).unwrap_or(2),
                },
                "wait" => InputAction::Wait(act_j.get("ticks").and_then(Json::as_u64).unwrap_or(4)),
                _ => InputAction::Set(json_to_u8_map(act_j.get("inputs"))),
            };
            transitions.push(FsmTransitionSpec {
                from_state,
                event_name,
                action,
                to_state,
                expected_outputs,
            });
        }
    }
    Ok(FsmSpec {
        initial_state,
        initial_inputs,
        initial_expected_outputs,
        settle_ticks,
        transitions,
    })
}

fn parse_temporal_props(j: Option<&Json>) -> Result<Vec<TemporalProp>, String> {
    let mut out = Vec::new();
    let Some(arr) = j.and_then(Json::as_arr) else {
        return Ok(out);
    };
    for p in arr {
        let kind = p.get("type").and_then(Json::as_str).ok_or("prop missing 'type'")?;
        let name = p
            .get("name")
            .and_then(Json::as_str)
            .unwrap_or(kind)
            .to_string();
        match kind {
            "always" => out.push(TemporalProp::Always {
                name,
                port: p.get("port").and_then(Json::as_str).ok_or("always missing port")?.into(),
                op: CmpOp::from_str(p.get("op").and_then(Json::as_str).unwrap_or("=="))
                    .ok_or("bad op")?,
                value: p.get("value").and_then(Json::as_u64).unwrap_or(0) as u8,
                start_gt: p.get("start_gt").and_then(Json::as_u64).unwrap_or(0),
            }),
            "never_both" => out.push(TemporalProp::NeverBoth {
                name,
                port_a: p.get("port_a").and_then(Json::as_str).ok_or("missing port_a")?.into(),
                port_b: p.get("port_b").and_then(Json::as_str).ok_or("missing port_b")?.into(),
            }),
            "eventually" => out.push(TemporalProp::Eventually {
                name,
                port: p.get("port").and_then(Json::as_str).ok_or("missing port")?.into(),
                op: CmpOp::from_str(p.get("op").and_then(Json::as_str).unwrap_or("=="))
                    .ok_or("bad op")?,
                value: p.get("value").and_then(Json::as_u64).unwrap_or(1) as u8,
                within_gt: p.get("within_gt").and_then(Json::as_u64).unwrap_or(20),
            }),
            "stable_after" => out.push(TemporalProp::StableAfter {
                name,
                port: p.get("port").and_then(Json::as_str).ok_or("missing port")?.into(),
                value: p.get("value").and_then(Json::as_u64).unwrap_or(1) as u8,
                after_gt: p.get("after_gt").and_then(Json::as_u64).unwrap_or(10),
            }),
            "no_burnout" => out.push(TemporalProp::NoBurnout { name }),
            "clock_period" => out.push(TemporalProp::ClockPeriod {
                name,
                port: p.get("port").and_then(Json::as_str).ok_or("missing port")?.into(),
                min_period_gt: p.get("min_period_gt").and_then(Json::as_u64).unwrap_or(4),
                max_period_gt: p.get("max_period_gt").and_then(Json::as_u64).unwrap_or(40),
                min_cycles: p.get("min_cycles").and_then(Json::as_u64).unwrap_or(2) as usize,
            }),
            "block_kind_at" => out.push(TemporalProp::BlockKindAt {
                name,
                tick: p.get("tick").and_then(Json::as_u64).unwrap_or(0),
                pos: pos_from_json(p.get("pos").ok_or("missing pos")?)?,
                expected_kind: p
                    .get("expected_kind")
                    .and_then(Json::as_str)
                    .ok_or("missing expected_kind")?
                    .into(),
            }),
            other => return Err(format!("unknown temporal prop '{}'", other)),
        }
    }
    Ok(out)
}

fn json_to_u8_map(j: Option<&Json>) -> BTreeMap<String, u8> {
    let mut m = BTreeMap::new();
    if let Some(o) = j.and_then(Json::as_obj) {
        for (k, v) in o {
            m.insert(k.clone(), v.as_u64().unwrap_or(0) as u8);
        }
    }
    m
}

fn map_u8_to_json(m: &BTreeMap<String, u8>) -> Json {
    let mut o = Json::obj();
    for (k, &v) in m {
        o.insert(k.clone(), Json::Num(v as f64));
    }
    o
}

fn trace_point_to_json(gt: u64, outs: &BTreeMap<String, u8>) -> Json {
    let mut o = Json::obj();
    o.insert("gt", Json::Num(gt as f64));
    o.insert("outputs", map_u8_to_json(outs));
    o
}

fn frame_to_json(gt: u64, sim: &Simulator) -> Json {
    let mut o = Json::obj();
    o.insert("gt", Json::Num(gt as f64));
    o.insert("outputs", map_u8_to_json(&sim.read_outputs()));
    let mut blocks = Vec::with_capacity(sim.blocks.len());
    for (&pos, blk) in &sim.blocks {
        let mut b = block_to_json(blk);
        b.insert("pos", pos_to_json(pos));
        blocks.push(b);
    }
    o.insert("blocks", Json::Arr(blocks));
    if !sim.entities.is_empty() {
        o.insert(
            "entities",
            Json::Arr(sim.entities.iter().map(entity_to_json).collect()),
        );
    }
    o
}

fn parse_physics_assertions(j: Option<&Json>) -> Result<Vec<PhysicsAssertion>, String> {
    let mut out = Vec::new();
    let Some(arr) = j.and_then(Json::as_arr) else {
        return Ok(out);
    };
    for a in arr {
        let kind = a.get("type").and_then(Json::as_str).ok_or("assertion missing 'type'")?;
        let name = a.get("name").and_then(Json::as_str).unwrap_or(kind).to_string();
        match kind {
            "explosion_near" => out.push(PhysicsAssertion::ExplosionNear {
                name,
                target: vec3_from_json(a.get("target").ok_or("missing target")?)?,
                max_dist: a.get("max_dist").and_then(Json::as_f64).unwrap_or(3.0),
            }),
            "no_block_destroyed_in" => {
                let mn = pos_from_json(a.get("min").ok_or("missing min")?)?;
                let mx = pos_from_json(a.get("max").ok_or("missing max")?)?;
                out.push(PhysicsAssertion::NoBlockDestroyedIn {
                    name,
                    bounds: Bounds::new(mn, mx),
                });
            }
            "no_water_flood" => out.push(PhysicsAssertion::NoWaterFlood { name }),
            "block_kind_at" => out.push(PhysicsAssertion::BlockKindAt {
                name,
                tick: a.get("tick").and_then(Json::as_u64).unwrap_or(0),
                pos: pos_from_json(a.get("pos").ok_or("missing pos")?)?,
                expected_kind: a
                    .get("expected_kind")
                    .and_then(Json::as_str)
                    .ok_or("missing expected_kind")?
                    .into(),
            }),
            "output_reaches" => out.push(PhysicsAssertion::OutputReaches {
                name,
                port: a.get("port").and_then(Json::as_str).ok_or("missing port")?.into(),
                min_value: a.get("min_value").and_then(Json::as_u64).unwrap_or(1) as u8,
                within_gt: a.get("within_gt").and_then(Json::as_u64).unwrap_or(40),
            }),
            "output_never_exceeds" => out.push(PhysicsAssertion::OutputNeverExceeds {
                name,
                port: a.get("port").and_then(Json::as_str).ok_or("missing port")?.into(),
                max_value: a.get("max_value").and_then(Json::as_u64).unwrap_or(0) as u8,
            }),
            "container_min_items" => out.push(PhysicsAssertion::ContainerMinItems {
                name,
                pos: pos_from_json(a.get("pos").ok_or("missing pos")?)?,
                min_items: a.get("min_items").and_then(Json::as_u64).unwrap_or(1) as u16,
            }),
            other => return Err(format!("unknown physics assertion '{}'", other)),
        }
    }
    Ok(out)
}

fn sim_event_to_json(ev: &SimEvent) -> Json {
    let mut o = Json::obj();
    match ev {
        SimEvent::TorchBurnout { gt, pos } => {
            o.insert("type", Json::Str("torch_burnout".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
        }
        SimEvent::PistonExtend { gt, pos, moved } => {
            o.insert("type", Json::Str("piston_extend".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
            o.insert("moved", Json::Num(*moved as f64));
        }
        SimEvent::PistonRetract {
            gt,
            pos,
            pulled,
            spit,
        } => {
            o.insert("type", Json::Str("piston_retract".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
            o.insert("pulled", Json::Num(*pulled as f64));
            o.insert("spit", Json::Bool(*spit));
        }
        SimEvent::PistonBlocked { gt, pos } => {
            o.insert("type", Json::Str("piston_blocked".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
        }
        SimEvent::ObserverPulse { gt, pos } => {
            o.insert("type", Json::Str("observer_pulse".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
        }
        SimEvent::CopperBulbToggle { gt, pos, lit } => {
            o.insert("type", Json::Str("copper_bulb_toggle".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
            o.insert("lit", Json::Bool(*lit));
        }
        SimEvent::DropperTransfer { gt, from, to } => {
            o.insert("type", Json::Str("dropper_transfer".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("from", pos_to_json(*from));
            o.insert("to", pos_to_json(*to));
        }
        SimEvent::HopperTransfer { gt, from, to } => {
            o.insert("type", Json::Str("hopper_transfer".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("from", pos_to_json(*from));
            o.insert("to", pos_to_json(*to));
        }
        SimEvent::TntIgnited { gt, pos } => {
            o.insert("type", Json::Str("tnt_ignited".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
        }
        SimEvent::Explosion {
            gt,
            pos,
            blocks_destroyed,
            entities_pushed,
        } => {
            o.insert("type", Json::Str("explosion".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", vec3_to_json(*pos));
            o.insert("blocks_destroyed", Json::Num(*blocks_destroyed as f64));
            o.insert("entities_pushed", Json::Num(*entities_pushed as f64));
        }
        SimEvent::WaterFlood { gt, pos, destroyed } => {
            o.insert("type", Json::Str("water_flood".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
            o.insert("destroyed", Json::Str(destroyed.clone()));
        }
        SimEvent::SculkTriggered { gt, pos, freq } => {
            o.insert("type", Json::Str("sculk_triggered".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
            o.insert("freq", Json::Num(*freq as f64));
        }
    }
    o
}

fn drc_to_json(d: &DrcReport) -> Json {
    let mut o = Json::obj();
    o.insert("valid", Json::Bool(d.valid));
    o.insert("version", Json::Str(d.version.as_str().into()));
    o.insert("error_count", Json::Num(d.error_count as f64));
    o.insert("warning_count", Json::Num(d.warning_count as f64));
    o.insert(
        "issues",
        Json::Arr(
            d.issues
                .iter()
                .map(|i| {
                    let mut io = Json::obj();
                    io.insert("severity", Json::Str(i.severity.as_str().into()));
                    io.insert("code", Json::Str(i.code.into()));
                    io.insert("pos", pos_to_json(i.pos));
                    io.insert("message", Json::Str(i.message.clone()));
                    io
                })
                .collect(),
        ),
    );
    o
}

fn tt_report_to_json(r: &TruthTableReport) -> Json {
    let mut o = Json::obj();
    o.insert("verified", Json::Bool(r.verified));
    o.insert("passed", Json::Num(r.passed as f64));
    o.insert("total", Json::Num(r.total as f64));
    o.insert("accuracy", Json::Num(r.accuracy));
    o.insert("analog_mae", Json::Num(r.analog_mae));
    o.insert("worst_latency_gt", Json::Num(r.worst_latency_gt as f64));
    o.insert("avg_latency_gt", Json::Num(r.avg_latency_gt));
    o.insert("unsettled_count", Json::Num(r.unsettled_count as f64));
    o.insert("burnout_count", Json::Num(r.burnout_count as f64));
    o.insert("drc", drc_to_json(&r.drc));
    o.insert(
        "counterexamples",
        Json::Arr(
            r.counterexamples
                .iter()
                .map(|c| {
                    let mut co = Json::obj();
                    co.insert("inputs", map_u8_to_json(&c.inputs));
                    co.insert("expected", map_u8_to_json(&c.expected));
                    co.insert("actual", map_u8_to_json(&c.actual));
                    co.insert("settled", Json::Bool(c.settled));
                    co.insert("burned_out", Json::Bool(c.burned_out));
                    co.insert(
                        "trace",
                        Json::Arr(
                            c.trace
                                .iter()
                                .map(|(t, m)| trace_point_to_json(*t, m))
                                .collect(),
                        ),
                    );
                    co
                })
                .collect(),
        ),
    );
    o
}

fn eval_metrics_to_json(m: &EvalMetrics) -> Json {
    let mut o = Json::obj();
    o.insert("score", Json::Num(m.score));
    o.insert("verified", Json::Bool(m.verified));
    o.insert("accuracy", Json::Num(m.accuracy));
    o.insert("analog_mae", Json::Num(m.analog_mae));
    o.insert("drc_errors", Json::Num(m.drc_errors as f64));
    o.insert("volume", Json::Num(m.volume as f64));
    o.insert("block_count", Json::Num(m.block_count as f64));
    o.insert("component_count", Json::Num(m.component_count as f64));
    o.insert("resource_cost", Json::Num(m.resource_cost as f64));
    o.insert("worst_latency_gt", Json::Num(m.worst_latency_gt as f64));
    o.insert("hazard_count", Json::Num(m.hazard_count as f64));
    if let Some(t) = m.tileable {
        o.insert("tileable", Json::Bool(t));
    }
    o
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
}
