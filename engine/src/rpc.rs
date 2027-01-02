use std::collections::{BTreeMap, HashMap};

use crate::compiler::{compile_circuit, verify_and_benchmark_jit, CompiledSim};
use crate::decompile::{decompile_circuit, DecompileReport};
use crate::drc::{run_drc_for_version, DrcReport};
use crate::enchanting::{enchanting_offers, rolls_match_game};
use crate::item_work::{is_enchantment, WorkItem};
use crate::json::*;
use crate::library::{get_template, list_templates};
use crate::optimize::*;
use crate::sim::{llama_strength, NotePlay, SimEvent, Simulator, SubTickEvent};
use crate::timeline::{CausalTrace, Timeline, TimelineAction};
use crate::trials::{run_trials_parallel, TrialAssertion, TrialCase, TrialSuiteReport};
use crate::types::*;
use crate::verify::*;
use crate::versions::MinecraftVersion;

/// Stateful RPC engine shared verbatim between the native stdio CLI (`main.rs`)
/// and the zero-dependency browser WebAssembly build (`wasm_api.rs`).
#[derive(Default)]
pub struct RpcState {
    pub sessions: HashMap<u64, Simulator>,
    pub timelines: HashMap<u64, Timeline>,
    pub jit_sessions: HashMap<u64, CompiledSim>,
    pub next_id: u64,
}

impl RpcState {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            timelines: HashMap::new(),
            jit_sessions: HashMap::new(),
            next_id: 1,
        }
    }

    fn alloc_id(&mut self) -> u64 {
        if self.next_id == 0 {
            self.next_id = 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn timeline_param(&mut self, params: &Json) -> Result<&mut Timeline, String> {
        let id = params
            .get("timeline_id")
            .or_else(|| params.get("id"))
            .and_then(Json::as_u64)
            .ok_or("missing timeline_id")?;
        self.timelines.get_mut(&id).ok_or_else(|| "unknown timeline_id".into())
    }

    pub fn handle_line(&mut self, line: &str) -> Json {
        let req = match Json::parse(line) {
            Ok(v) => v,
            Err(e) => return err_resp(None, format!("json parse error: {}", e)),
        };
        let id = req.get("id").cloned();
        let method = match req.get("method").and_then(Json::as_str) {
            Some(m) => m,
            None => return err_resp(id, "missing 'method'"),
        };
        let empty_params = Json::Null;
        let params = req.get("params").unwrap_or(&empty_params);

        let res = match method {
            // === Stateful Co-Simulation Sessions (MuJoCo / RL) ===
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
                let sid = self.alloc_id();
                let outs = sim.read_outputs();
                self.sessions.insert(sid, sim);
                let mut o = Json::obj();
                o.insert("session_id", Json::Num(sid as f64));
                o.insert("outputs", map_u8_to_json(&outs));
                Ok(o)
            })(),
            "sim_step" => (|| -> Result<Json, String> {
                let sid = params.get("session_id").and_then(Json::as_u64).ok_or("missing session_id")?;
                let sim = self.sessions.get_mut(&sid).ok_or("unknown session_id")?;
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
            "sim_bench_active" => (|| -> Result<Json, String> {
                let sid = params.get("session_id").and_then(Json::as_u64).ok_or("missing session_id")?;
                let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(2_000);
                let sim = self.sessions.get_mut(&sid).ok_or("unknown session_id")?;
                let checksum = sim.bench_active_toggle(ticks);
                let mut o = Json::obj();
                o.insert("gt", Json::Num(sim.gt as f64));
                o.insert("ticks", Json::Num(ticks as f64));
                o.insert("checksum", Json::Num((checksum & 0x001F_FFFF_FFFF_FFFF) as f64));
                o.insert("outputs", map_u8_to_json(&sim.read_outputs()));
                Ok(o)
            })(),
            "sim_close" => (|| -> Result<Json, String> {
                let sid = params.get("session_id").and_then(Json::as_u64).ok_or("missing session_id")?;
                self.sessions.remove(&sid);
                let mut o = Json::obj();
                o.insert("closed", Json::Bool(true));
                Ok(o)
            })(),

            // === Deterministic Time-Travel & Sub-Tick Causal Backtrace ===
            "timeline_open" => (|| -> Result<Json, String> {
                let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
                let ver = params
                    .get("version")
                    .and_then(Json::as_str)
                    .and_then(MinecraftVersion::from_str)
                    .unwrap_or(c.version);
                let kf_interval = params.get("keyframe_interval").and_then(Json::as_u64).unwrap_or(16);
                let seed = params
                    .get("bedrock_seed")
                    .or_else(|| params.get("seed"))
                    .and_then(Json::as_u64)
                    .unwrap_or(0);
                let world_seed = params.get("world_seed").and_then(Json::as_u64);
                let mut tl = Timeline::new(c, ver, kf_interval);
                if seed != 0 {
                    tl = tl.with_bedrock_seed(seed);
                }
                if let Some(ws) = world_seed {
                    if ws != 0 {
                        tl = tl.with_world_seed(ws);
                    }
                }
                if let Some(arr) = params.get("actions").and_then(Json::as_arr) {
                    for item in arr {
                        let gt = item.get("gt").or_else(|| item.get("tick")).and_then(Json::as_u64).unwrap_or(0);
                        let act = parse_timeline_action(item)?;
                        tl.input_log.entry(gt).or_default().push(act);
                    }
                    tl.apply_loaded_actions();
                }
                let tid = self.alloc_id();
                let st = timeline_state_to_json(&tl);
                self.timelines.insert(tid, tl);
                let mut o = Json::obj();
                o.insert("timeline_id", Json::Num(tid as f64));
                o.insert("state", st);
                Ok(o)
            })(),
            "timeline_step" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(1);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                tl.step(ticks);
                Ok(timeline_state_to_json(tl))
            })(),
            "timeline_step_delta" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(1);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (changed_blocks, removed_positions) = tl.step_delta(ticks);
                Ok(timeline_delta_to_json(tl, &changed_blocks, &removed_positions))
            })(),
            "timeline_step_subtick" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let out = tl.step_subtick();
                let mut st = timeline_state_to_json(tl);
                let mut step_o = Json::obj();
                step_o.insert("gt", Json::Num(out.gt as f64));
                step_o.insert("phase", Json::Num(out.phase as f64));
                step_o.insert("phase_name", Json::Str(out.phase_name.into()));
                step_o.insert("label", Json::Str(out.label));
                step_o.insert(
                    "pos",
                    match out.pos {
                        Some(p) => pos_to_json(p),
                        None => Json::Null,
                    },
                );
                step_o.insert("finished_gt", Json::Bool(out.finished_gt));
                step_o.insert("remaining_in_phase", Json::Num(out.remaining_in_phase as f64));
                step_o.insert("stage_after", Json::Str(out.stage_after.as_str().into()));
                step_o.insert(
                    "new_events",
                    Json::Arr(out.new_events.iter().map(subtick_to_json).collect()),
                );
                st.insert("subtick_step", step_o);
                Ok(st)
            })(),
            "timeline_seek" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let gt = params.get("gt").and_then(Json::as_u64).ok_or("missing gt")?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                tl.seek(gt);
                Ok(timeline_state_to_json(tl))
            })(),
            "timeline_edit_at" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let gt = params.get("gt").and_then(Json::as_u64).unwrap_or_else(|| {
                    self.timelines.get(&tid).map(|t| t.current_gt).unwrap_or(0)
                });
                let act_j = params.get("action").unwrap_or(params);
                let act = parse_timeline_action(act_j)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let branch_id = tl.edit_at(gt, act);
                let mut o = Json::obj();
                o.insert("branch_id", Json::Num(branch_id as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_switch_branch" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let bid = params.get("branch_id").and_then(Json::as_u64).ok_or("missing branch_id")? as usize;
                let gt = params.get("gt").and_then(Json::as_u64);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                tl.switch_branch(bid, gt)?;
                Ok(timeline_state_to_json(tl))
            })(),
            "timeline_state" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let tl = self.timelines.get(&tid).ok_or("unknown timeline_id")?;
                Ok(timeline_state_to_json(tl))
            })(),
            "timeline_subticks" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let tl = self.timelines.get(&tid).ok_or("unknown timeline_id")?;
                let gt = params.get("gt").and_then(Json::as_u64).unwrap_or(tl.current_gt);
                let evs = tl.subticks_at(gt);
                let mut o = Json::obj();
                o.insert("gt", Json::Num(gt as f64));
                o.insert("events", Json::Arr(evs.iter().map(subtick_to_json).collect()));
                Ok(o)
            })(),
            "timeline_causal_trace" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let tl = self.timelines.get(&tid).ok_or("unknown timeline_id")?;
                let gt = params.get("gt").and_then(Json::as_u64).unwrap_or(tl.current_gt);
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let window = params.get("window_gt").and_then(Json::as_u64).unwrap_or(24);
                let depth = params.get("max_depth").and_then(Json::as_u64).unwrap_or(16) as usize;
                let trace = tl.causal_backtrace(gt, pos, window, depth);
                Ok(causal_trace_to_json(&trace))
            })(),
            "timeline_close" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                self.timelines.remove(&tid);
                let mut o = Json::obj();
                o.insert("closed", Json::Bool(true));
                Ok(o)
            })(),
            "timeline_strike_lightning" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                tl.sim.strike_lightning(pos);
                Ok(timeline_state_to_json(tl))
            })(),
            "timeline_give_allay_item" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let item = params.get("item").and_then(Json::as_str);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let ok = tl.sim.give_allay_item(eid, item);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(ok));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_detonate_creeper" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let ok = tl.sim.detonate_creeper(eid);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(ok));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_interact_redstone_ore" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let ok = tl.sim.interact_redstone_ore(pos);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(ok));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_interact_bed" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let exploded = tl.sim.interact_bed(pos)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("exploded", Json::Bool(exploded));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_interact_respawn_anchor" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let exploded = tl.sim.interact_respawn_anchor(pos)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("exploded", Json::Bool(exploded));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_interact_dragon_egg" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let dst = tl.sim.interact_dragon_egg(pos);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(dst.is_some()));
                if let Some(dp) = dst {
                    o.insert(
                        "teleported_to",
                        Json::Arr(vec![
                            Json::Num(dp.x as f64),
                            Json::Num(dp.y as f64),
                            Json::Num(dp.z as f64),
                        ]),
                    );
                } else {
                    o.insert("teleported_to", Json::Null);
                }
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_set_boat_input" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let thrust_arr = params
                    .get("thrust")
                    .and_then(Json::as_arr)
                    .ok_or("missing 'thrust' [tx, tz]")?;
                let tx = thrust_arr.first().and_then(Json::as_f64).unwrap_or(0.0) as f32;
                let tz = thrust_arr.get(1).and_then(Json::as_f64).unwrap_or(0.0) as f32;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                tl.sim.set_boat_input(eid, [tx, tz])?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_interact_vault" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let player = params.get("player").and_then(Json::as_str).unwrap_or("p1");
                let key_item = params.get("key_item").and_then(Json::as_str).unwrap_or("trial_key");
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let loot = tl.sim.interact_vault(pos, player, key_item)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("loot", Json::Arr(loot.into_iter().map(Json::Str).collect()));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_cure_villager" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let fast_ticks = params.get("fast_ticks").and_then(Json::as_u64).map(|v| v.min(60000) as u16);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let cure_ticks = tl.sim.cure_villager(eid, fast_ticks)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("cure_ticks", Json::Num(cure_ticks as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_apply_ominous_bottle" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let amp = params.get("amplifier").and_then(Json::as_u64).unwrap_or(0).min(4) as u8;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let applied = tl.sim.apply_ominous_bottle(amp);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("effect", Json::Str(applied.into()));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_ring_bell" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let glowing_raiders = tl.sim.ring_bell(pos);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("glowing_raiders", Json::Num(glowing_raiders as f64));
                o.insert(
                    "reveal_in_gt",
                    if glowing_raiders > 0 { Json::Num(crate::sim::BELL_REVEAL_GT as f64) } else { Json::Null },
                );
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_reel_fishing_bobber" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let reel = tl
                    .sim
                    .reel_fishing_bobber(eid)
                    .ok_or_else(|| format!("No fishing bobber with id {}", eid))?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("hooked_entity", opt_num(reel.hooked_entity));
                o.insert("biting", Json::Bool(reel.biting));
                o.insert("in_open_water", Json::Bool(reel.in_open_water));
                o.insert("caught_category", opt_str(reel.caught_category));
                o.insert("caught_item", opt_str(reel.caught_item));
                o.insert("xp_awarded", Json::Num(reel.xp_awarded as f64));
                o.insert("durability_cost", Json::Num(reel.durability_cost as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_damage_mob" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let amount = params.get("amount").and_then(Json::as_f64).unwrap_or(5.0) as f32;
                let is_axe = params.get("is_axe").and_then(Json::as_bool).unwrap_or(false);
                let attacker = params.get("attacker_id").and_then(Json::as_u64).map(|v| v as u32);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (dealt, died, thorns_recoil, shield_blocked, shield_disabled_ticks) =
                    tl.sim.damage_mob_from(eid, amount, is_axe, attacker);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("damage_dealt", Json::Num(dealt as f64));
                o.insert("died", Json::Bool(died));
                o.insert("thorns_recoil", Json::Num(thorns_recoil as f64));
                o.insert("shield_blocked", Json::Bool(shield_blocked));
                o.insert("shield_disabled_ticks", Json::Num(shield_disabled_ticks as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_ignite_block" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let is_fc = params
                    .get("item")
                    .and_then(Json::as_str)
                    .map(|s| s == "fire_charge")
                    .unwrap_or(false);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (result_kind, blocks_changed) = tl.sim.ignite_block(pos, is_fc)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("result_kind", Json::Str(result_kind.into()));
                o.insert("blocks_changed", Json::Num(blocks_changed as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_repair_iron_golem" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (health, crackiness) = tl.sim.repair_iron_golem(eid)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("health", Json::Num(health as f64));
                o.insert("crackiness", Json::Str(crackiness.into()));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_equip_mob" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let item = params.get("item").and_then(Json::as_str).ok_or("missing 'item'")?;
                let fw_lvl = params.get("frost_walker_level").and_then(Json::as_u64).map(|v| v.min(2) as u8);
                let shield_raised = params.get("shield_raised").and_then(Json::as_bool);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (helmet, helmet_durability, armor, boots, leather_armor_pieces, gold_armor_pieces, frost_walker_level) =
                    tl.sim.equip_mob_w20(eid, item, fw_lvl, shield_raised)?;
                let (offhand_item, shield_raised_ticks) = tl
                    .sim
                    .entity_meta
                    .get(&eid)
                    .map(|m| (m.offhand_item.clone(), m.shield_raised_ticks))
                    .unwrap_or((None, 0));
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert(
                    "helmet",
                    match helmet {
                        Some(h) => Json::Str(h),
                        None => Json::Null,
                    },
                );
                o.insert("helmet_durability", Json::Num(helmet_durability as f64));
                o.insert("armor", Json::Num(armor as f64));
                o.insert(
                    "boots",
                    match boots {
                        Some(b) => Json::Str(b),
                        None => Json::Null,
                    },
                );
                o.insert("leather_armor_pieces", Json::Num(leather_armor_pieces as f64));
                o.insert("gold_armor_pieces", Json::Num(gold_armor_pieces as f64));
                o.insert("frost_walker_level", Json::Num(frost_walker_level as f64));
                o.insert(
                    "offhand_item",
                    match offhand_item {
                        Some(s) => Json::Str(s),
                        None => Json::Null,
                    },
                );
                o.insert("shield_raised_ticks", Json::Num(shield_raised_ticks as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_set_spawner_mob" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let mob = params.get("mob").and_then(Json::as_str).ok_or("missing 'mob'")?;
                let delay = params.get("delay").and_then(Json::as_u64).map(|v| v.min(u16::MAX as u64) as u16);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (canonical, dly) = tl.sim.set_spawner_mob(pos, mob, delay)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("pos", pos_to_json(pos));
                o.insert("mob", Json::Str(canonical));
                o.insert("delay", Json::Num(dly as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_scrape_copper" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (action, old_block, new_block, stage, waxed) = tl.sim.scrape_copper(pos)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("action", Json::Str(action.into()));
                o.insert("old_block", Json::Str(old_block));
                o.insert("new_block", Json::Str(new_block));
                o.insert("stage", Json::Num(stage as f64));
                o.insert("waxed", Json::Bool(waxed));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_brush_armadillo" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let brush_dur = params.get("brush_durability").and_then(Json::as_u64).unwrap_or(64).min(u16::MAX as u64) as u16;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (dropped, cost, rem, item_eid, rolled) = tl.sim.brush_armadillo(eid, brush_dur)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("dropped_scute", Json::Bool(dropped));
                o.insert("durability_cost", Json::Num(cost as f64));
                o.insert("remaining_durability", Json::Num(rem as f64));
                o.insert(
                    "item_entity_id",
                    match item_eid {
                        Some(id) => Json::Num(id as f64),
                        None => Json::Null,
                    },
                );
                o.insert("armadillo_rolled", Json::Bool(rolled));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_reflect_fireball" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let dir = params.get("dir").and_then(Json::as_arr).and_then(|a| {
                    if a.len() >= 3 {
                        Some([
                            a[0].as_f64().unwrap_or(0.0),
                            a[1].as_f64().unwrap_or(0.0),
                            a[2].as_f64().unwrap_or(0.0),
                        ])
                    } else {
                        None
                    }
                });
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (vel, reflected) = tl.sim.reflect_fireball(eid, dir)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("reflected", Json::Bool(reflected));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("vel", vec3_to_json(vel));
                o.insert("fireball_reflected", Json::Bool(true));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_interact_piglin_trigger" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let action = params.get("action").and_then(Json::as_str).unwrap_or("open_container");
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let angered = tl.sim.trigger_piglin_provocation(pos, action)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("action", Json::Str(action.into()));
                o.insert("angered_count", Json::Num(angered.len() as f64));
                o.insert("angered_ids", Json::Arr(angered.into_iter().map(|id| Json::Num(id as f64)).collect()));
                o.insert("bypassed_gold_armor", Json::Bool(true));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_provoke_zombified_piglins" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).map(|v| v as u32);
                let pos = match params.get("pos") {
                    Some(v) if !matches!(v, Json::Null) => Some(pos_from_json(v)?),
                    _ => None,
                };
                let anger_ticks = params.get("anger_ticks").and_then(Json::as_u64).unwrap_or(600).min(u16::MAX as u64) as u16;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let angered = tl.sim.provoke_zombified_piglins(eid, pos, anger_ticks)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("angered_count", Json::Num(angered.len() as f64));
                o.insert(
                    "angered_ids",
                    Json::Arr(angered.into_iter().map(|id| Json::Num(id as f64)).collect()),
                );
                o.insert("anger_ticks", Json::Num(anger_ticks as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_eat_cake" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (bites, signal, popped_candle, eaten_all) = tl.sim.eat_cake(pos)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("bites", Json::Num(bites as f64));
                o.insert("comparator_signal", Json::Num(signal as f64));
                o.insert(
                    "popped_candle",
                    match popped_candle {
                        Some(c) => Json::Str(c),
                        None => Json::Null,
                    },
                );
                o.insert("eaten_all", Json::Bool(eaten_all));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_set_shulker_peek" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let peek = params.get("peek").and_then(Json::as_u64).unwrap_or(100).min(100) as u8;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (new_peek, armor_bonus) = tl.sim.set_shulker_peek(eid, peek)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("peek", Json::Num(new_peek as f64));
                o.insert("armor_bonus", Json::Num(armor_bonus as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_enderman_block" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let action = params.get("action").and_then(Json::as_str).unwrap_or("pickup");
                let pos = match params.get("pos") {
                    Some(v) if !matches!(v, Json::Null) => Some(pos_from_json(v)?),
                    _ => None,
                };
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (held_block, changed_world) = tl.sim.enderman_block(eid, action, pos)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("action", Json::Str(action.into()));
                o.insert(
                    "held_block",
                    match held_block {
                        Some(b) => Json::Str(b),
                        None => Json::Null,
                    },
                );
                o.insert("changed_world", Json::Bool(changed_world));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_compost_item" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let item = params.get("item").and_then(Json::as_str).ok_or("missing 'item'")?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (chance_pct, level, increased) = tl.sim.compost_item(pos, item)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("item", Json::Str(item.into()));
                o.insert("chance_pct", Json::Num(chance_pct as f64));
                o.insert("level", Json::Num(level as f64));
                o.insert("increased", Json::Bool(increased));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_launch_lingering" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let action = params.get("action").and_then(Json::as_str).unwrap_or("throw");
                let kind = params.get("kind").and_then(Json::as_str).unwrap_or("lingering_potion");
                let pos = vec3_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let vel = params
                    .get("vel")
                    .map(vec3_from_json)
                    .transpose()?
                    .unwrap_or([0.0, -0.3, 0.0]);
                let potion = params.get("potion").and_then(Json::as_str).unwrap_or("poison");
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (eid, harvested, rad_after) = tl.sim.launch_lingering(action, kind, pos, vel, potion)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("action", Json::Str(action.into()));
                o.insert("entity_id", match eid { Some(id) => Json::Num(id as f64), None => Json::Null });
                o.insert("harvested_item", match harvested { Some(s) => Json::Str(s), None => Json::Null });
                o.insert("cloud_radius_after", match rad_after { Some(r) => Json::Num(r), None => Json::Null });
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_interact_cauldron" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let action = params.get("action").and_then(Json::as_str).ok_or("missing 'action'")?;
                let potion = params.get("potion").and_then(Json::as_str);
                let arrow_count = params.get("arrow_count").and_then(Json::as_u64).unwrap_or(16).clamp(1, 64) as u8;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (allowed, ckind, level, pot_out, evap, ret_item, ret_cnt, ss) =
                    tl.sim.interact_cauldron(pos, action, potion, arrow_count)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("allowed_in_version", Json::Bool(allowed));
                o.insert("cauldron_kind", Json::Str(ckind));
                o.insert("level", Json::Num(level as f64));
                o.insert("potion", match pot_out { Some(p) => Json::Str(p), None => Json::Null });
                o.insert("evaporated", Json::Bool(evap));
                o.insert("returned_item", match ret_item { Some(s) => Json::Str(s), None => Json::Null });
                o.insert("returned_count", Json::Num(ret_cnt as f64));
                o.insert("comparator_signal", Json::Num(ss as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_harvest_beehive" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tool = params.get("tool").and_then(Json::as_str).unwrap_or("shears");
                let source = params.get("source").and_then(Json::as_str).unwrap_or("player");
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (pacified, cpos, lvl_after, h_item, h_cnt, angered) = tl.sim.harvest_beehive(pos, tool, source)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("pacified", Json::Bool(pacified));
                o.insert("campfire_pos", match cpos { Some(p) => pos_to_json(p), None => Json::Null });
                o.insert("honey_level_after", Json::Num(lvl_after as f64));
                o.insert("harvested_item", Json::Str(h_item));
                o.insert("harvested_count", Json::Num(h_cnt as f64));
                o.insert("angered_bees", Json::Num(angered as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_interact_bookshelf" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let slot = params.get("slot").and_then(Json::as_u64).map(|v| v.min(5) as u8);
                let book = params.get("book").and_then(Json::as_str);
                let l_act = params.get("lectern_action").and_then(Json::as_str);
                let page = params.get("page").and_then(Json::as_u64).map(|v| v.min(65535) as u16);
                let total_pages = params.get("total_pages").and_then(Json::as_u64).map(|v| v.min(65535) as u16);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (bkind, act, sl, last_sl, pg, tp, item, ss, pulsed) =
                    tl.sim.interact_bookshelf(pos, slot, book, l_act, page, total_pages)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("block_kind", Json::Str(bkind));
                o.insert("action", Json::Str(act));
                o.insert("slot", match sl { Some(v) => Json::Num(v as f64), None => Json::Null });
                o.insert("last_interacted_slot", match last_sl { Some(v) => Json::Num(v as f64), None => Json::Null });
                o.insert("page", match pg { Some(v) => Json::Num(v as f64), None => Json::Null });
                o.insert("total_pages", match tp { Some(v) => Json::Num(v as f64), None => Json::Null });
                o.insert("item", match item { Some(s) => Json::Str(s), None => Json::Null });
                o.insert("comparator_signal", Json::Num(ss as f64));
                o.insert("pulsed_2gt", Json::Bool(pulsed));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_trigger_mob_combat" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let action = params.get("action").and_then(Json::as_str).ok_or("missing 'action'")?;
                let target_pos = match params.get("target_pos") {
                    Some(v) if !matches!(v, Json::Null) => Some(vec3_from_json(v)?),
                    _ => None,
                };
                let spell = params.get("spell").and_then(Json::as_str);
                let det_stun = params.get("deterministic_stun").and_then(Json::as_bool).unwrap_or(true);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (spawned_ids, stun_ticks, roar_ticks, offhand) =
                    tl.sim.trigger_mob_combat(eid, action, target_pos, spell, det_stun)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("action", Json::Str(action.into()));
                o.insert("spawned_ids", Json::Arr(spawned_ids.into_iter().map(|id| Json::Num(id as f64)).collect()));
                o.insert("stun_ticks", Json::Num(stun_ticks as f64));
                o.insert("roar_ticks", Json::Num(roar_ticks as f64));
                o.insert("offhand_item", match offhand { Some(s) => Json::Str(s), None => Json::Null });
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_campfire_add_item" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let item = params.get("item").and_then(Json::as_str).ok_or("missing 'item'")?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (slot, cooking_slots, smoke_height) = tl.sim.campfire_add_item(pos, item)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("slot", Json::Num(slot as f64));
                o.insert("cooking_slots", Json::Num(cooking_slots as f64));
                o.insert("smoke_height", Json::Num(smoke_height as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_extinguish_campfire" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (was_lit, cooking_slots, smoke_height) = tl.sim.extinguish_campfire(pos)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("was_lit", Json::Bool(was_lit));
                o.insert("cooking_slots", Json::Num(cooking_slots as f64));
                o.insert("smoke_height", Json::Num(smoke_height as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_insert_ender_eye" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (portal_activated, portal_blocks_created, comparator_signal) = tl.sim.insert_ender_eye(pos)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("portal_activated", Json::Bool(portal_activated));
                o.insert("portal_blocks_created", Json::Num(portal_blocks_created as f64));
                o.insert("comparator_signal", Json::Num(comparator_signal as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_break_tripwire" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let with_shears = params.get("with_shears").and_then(Json::as_bool).unwrap_or(false);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (disarmed, hooks_pulsed) = tl.sim.break_tripwire(pos, with_shears)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("disarmed", Json::Bool(disarmed));
                o.insert("hooks_pulsed", Json::Num(hooks_pulsed as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_villager_trade" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let base_price = params.get("base_price").and_then(Json::as_u64).unwrap_or(32).min(64) as u8;
                let price_multiplier = params.get("price_multiplier").and_then(Json::as_f64).unwrap_or(0.05) as f32;
                let execute = params.get("execute").and_then(Json::as_bool).unwrap_or(false);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let res = tl.sim.villager_trade(eid, base_price, price_multiplier, execute)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert(
                    "profession",
                    match res.profession {
                        Some(p) => Json::Str(p),
                        None => Json::Null,
                    },
                );
                o.insert(
                    "workstation_pos",
                    match res.workstation_pos {
                        Some(wp) => pos_to_json(wp),
                        None => Json::Null,
                    },
                );
                o.insert("effective_price", Json::Num(res.effective_price as f64));
                o.insert("cured_count", Json::Num(res.cured_count as f64));
                o.insert("major_positive", Json::Num(res.major_positive as f64));
                o.insert("trade_uses", Json::Num(res.trade_uses as f64));
                o.insert("max_trade_uses", Json::Num(res.max_trade_uses as f64));
                o.insert("restocks_today", Json::Num(res.restocks_today as f64));
                o.insert("locked_out", Json::Bool(res.locked_out));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_set_mob_immunity" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let immune = params
                    .get("immune_to_zombification")
                    .and_then(Json::as_bool)
                    .unwrap_or(true);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let val = tl.sim.set_mob_zombification_immunity(eid, immune)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("is_immune_to_zombification", Json::Bool(val));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_throw_potion" => (|| -> Result<Json, String> {
                let tid = params.get("timeline_id").and_then(Json::as_u64).ok_or("missing timeline_id")?;
                let pa = params.get("pos").and_then(Json::as_arr).ok_or("missing 'pos'")?;
                if pa.len() < 3 {
                    return Err("'pos' needs [x,y,z]".into());
                }
                let pos = [
                    pa[0].as_f64().unwrap_or(0.0),
                    pa[1].as_f64().unwrap_or(0.0),
                    pa[2].as_f64().unwrap_or(0.0),
                ];
                let vel = if let Some(va) = params.get("vel").and_then(Json::as_arr) {
                    [
                        va.first().and_then(Json::as_f64).unwrap_or(0.0),
                        va.get(1).and_then(Json::as_f64).unwrap_or(0.0),
                        va.get(2).and_then(Json::as_f64).unwrap_or(0.0),
                    ]
                } else {
                    [0.0, 0.0, 0.0]
                };
                let potion = params.get("potion").and_then(Json::as_str).unwrap_or("water");
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let entity_id = tl.sim.spawn_splash_potion(pos, vel, potion);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(entity_id as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_feed_mob" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let item = params.get("item").and_then(Json::as_str).ok_or("missing 'item'")?;
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (action, spawned_id, tamed, fatal_poison_ticks, alive) = tl.sim.feed_mob(eid, item)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("item", Json::Str(item.into()));
                o.insert("action", Json::Str(action.into()));
                o.insert("duplicated", Json::Bool(spawned_id.is_some()));
                o.insert(
                    "spawned_entity_id",
                    match spawned_id {
                        Some(id) => Json::Num(id as f64),
                        None => Json::Null,
                    },
                );
                o.insert("tamed", Json::Bool(tamed));
                o.insert("fatal_poison_ticks", Json::Num(fatal_poison_ticks as f64));
                o.insert("alive", Json::Bool(alive));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_bucket_mob" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let action = params.get("action").and_then(Json::as_str).unwrap_or("scoop");
                let eid = params.get("entity_id").and_then(Json::as_u64).map(|v| v as u32);
                let pos = match params.get("pos") {
                    Some(v) if !matches!(v, Json::Null) => Some(vec3_from_json(v)?),
                    _ => None,
                };
                let mob_type = params.get("mob_type").and_then(Json::as_str);
                let variant: Option<u8> = params.get("variant").and_then(|v| match v {
                    Json::Num(n) => Some((*n as i64).clamp(0, 255) as u8),
                    Json::Str(s) => match s.to_ascii_lowercase().as_str() {
                        "lucy" | "pink" => Some(0),
                        "wild" | "brown" => Some(1),
                        "gold" | "yellow" => Some(2),
                        "cyan" | "white" => Some(3),
                        "blue" => Some(4),
                        other => other.parse::<u8>().ok(),
                    },
                    _ => None,
                });
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let (out_eid, out_mob, bucket_item, out_variant) =
                    tl.sim.bucket_mob(action, eid, pos, mob_type, variant)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("action", Json::Str(action.into()));
                o.insert("entity_id", Json::Num(out_eid as f64));
                o.insert("mob_type", Json::Str(out_mob));
                o.insert("bucket_item", Json::Str(bucket_item));
                o.insert("variant", Json::Num(out_variant as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_launch_trident" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = vec3_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let vel = params
                    .get("vel")
                    .map(vec3_from_json)
                    .transpose()?
                    .unwrap_or([1.0, 0.0, 0.0]);
                let impaling = params.get("impaling").and_then(Json::as_u64).unwrap_or(0).min(5) as u8;
                let loyalty = params.get("loyalty").and_then(Json::as_u64).unwrap_or(0).min(3) as u8;
                let channeling = params.get("channeling").and_then(Json::as_bool).unwrap_or(false);
                let owner_pos = match params.get("owner_pos") {
                    Some(v) if !matches!(v, Json::Null) => Some(vec3_from_json(v)?),
                    _ => None,
                };
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let eid = tl.sim.launch_trident(pos, vel, impaling, loyalty, channeling, owner_pos);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("impaling", Json::Num(impaling as f64));
                o.insert("loyalty", Json::Num(loyalty as f64));
                o.insert("channeling", Json::Bool(channeling));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_shoot_crossbow" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let pos = vec3_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let vel = params
                    .get("vel")
                    .map(vec3_from_json)
                    .transpose()?
                    .unwrap_or([1.5, 0.0, 0.0]);
                let piercing = params.get("piercing").and_then(Json::as_u64).unwrap_or(0).min(4) as u8;
                let spectral = params.get("spectral").and_then(Json::as_bool).unwrap_or(false);
                let arrow_effect = params.get("arrow_effect").and_then(Json::as_str);
                let on_fire = params.get("on_fire").and_then(Json::as_bool).unwrap_or(false);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                let eid = tl.sim.shoot_crossbow(pos, vel, piercing, spectral, arrow_effect, on_fire);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("piercing", Json::Num(piercing as f64));
                o.insert("spectral", Json::Bool(spectral));
                o.insert("spectral_supported", Json::Bool(tl.sim.rules.has_spectral_arrows));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_set_environment" => (|| -> Result<Json, String> {
                let tid = params
                    .get("timeline_id")
                    .or_else(|| params.get("id"))
                    .and_then(Json::as_u64)
                    .ok_or("missing timeline_id")?;
                let biome = params.get("biome").and_then(Json::as_str);
                let moon_phase = params.get("moon_phase").and_then(Json::as_u64).map(|v| (v % 8) as u8);
                let weather = params.get("weather").and_then(Json::as_str);
                let time_of_day = params.get("time_of_day").and_then(Json::as_u64);
                let difficulty = params.get("difficulty").and_then(Json::as_str);
                let witch_hut = params.get("witch_hut").and_then(Json::as_bool);
                let pillager_outpost = params.get("pillager_outpost").and_then(Json::as_bool);
                let player_pos = match params.get("player_pos") {
                    Some(v) if !matches!(v, Json::Null) => Some(vec3_from_json(v)?),
                    _ => None,
                };
                let player_mending_damage = params
                    .get("player_mending_damage")
                    .and_then(Json::as_u64)
                    .map(|v| v.min(u16::MAX as u64) as u16);
                let tl = self.timelines.get_mut(&tid).ok_or("unknown timeline_id")?;
                if let Some(raid) = params.get("raid_active").and_then(Json::as_bool) {
                    tl.sim.environment.raid_active = raid;
                }
                if let Some(on) = params.get("trader_spawning").and_then(Json::as_bool) {
                    tl.sim.environment.trader_spawning = on;
                }
                tl.sim.set_environment_fields(
                    biome,
                    moon_phase,
                    weather,
                    time_of_day,
                    difficulty,
                    witch_hut,
                    pillager_outpost,
                    player_pos,
                    player_mending_damage,
                )?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("biome", Json::Str(tl.sim.environment.biome.as_str().into()));
                o.insert("moon_phase", Json::Num(tl.sim.environment.moon_phase as f64));
                o.insert("weather", Json::Str(tl.sim.environment.weather.as_str().into()));
                o.insert("time_of_day", Json::Num(tl.sim.environment.time_of_day as f64));
                o.insert("difficulty", Json::Str(tl.sim.environment.difficulty.as_ref().into()));
                o.insert("witch_hut", Json::Bool(tl.sim.environment.witch_hut));
                o.insert("pillager_outpost", Json::Bool(tl.sim.environment.pillager_outpost));
                o.insert("raid_active", Json::Bool(tl.sim.environment.raid_active));
                o.insert("trader_spawning", Json::Bool(tl.sim.environment.trader_spawning));
                o.insert("player_mending_damage", Json::Num(tl.sim.player_mending_damage as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_mount_action" => (|| -> Result<Json, String> {
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let action = params.get("action").and_then(Json::as_str).ok_or("missing 'action'")?;
                let tl = self.timeline_param(params)?;
                let r = tl.sim.mount_action(
                    eid,
                    action,
                    params.get("power").and_then(Json::as_f64).unwrap_or(1.0),
                    params.get("armor").and_then(Json::as_str),
                    params.get("yaw_deg").and_then(Json::as_f64),
                    params.get("passenger_id").and_then(Json::as_u64).map(|v| v as u32),
                )?;
                let m = tl.sim.entity_meta.get(&eid).cloned().unwrap_or_default();
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(r.refused.is_none()));
                if let Some(why) = r.refused {
                    o.insert("reason", Json::Str(why.into()));
                }
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("action", Json::Str(action.into()));
                o.insert("mob_type", Json::Str(r.mob_type.as_str().into()));
                o.insert("jumped_vy", Json::Num(r.jumped_vy));
                o.insert("dash_cooldown", Json::Num(m.camel_dash_cooldown as f64));
                o.insert("tamed", Json::Bool(m.tamed || r.mob_type == MobKind::Camel));
                o.insert("saddled", Json::Bool(m.saddled));
                o.insert("has_chest", Json::Bool(m.has_chest));
                o.insert("chest_slots", Json::Num(m.mob_inventory.as_ref().map_or(0, |i| i.slots.len()) as f64));
                o.insert("camel_sitting", Json::Bool(m.camel_sitting));
                o.insert("horse_armor", opt_str(m.horse_armor.as_deref()));
                o.insert("temper", Json::Num(m.temper as f64));
                if r.mob_type.is_llama() {
                    o.insert("llama_strength", Json::Num(llama_strength(Some(&m)) as f64));
                    o.insert("llama_carpet", opt_str(m.llama_carpet.as_deref()));
                }
                o.insert("passenger", opt_num(m.passenger));
                o.insert("passenger2", opt_num(m.passenger2));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_pet_action" => (|| -> Result<Json, String> {
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let action = params.get("action").and_then(Json::as_str).ok_or("missing 'action'")?;
                let tl = self.timeline_param(params)?;
                let refused = tl.sim.pet_action(eid, action)?;
                let m = tl.sim.entity_meta.get(&eid).cloned().unwrap_or_default();
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(refused.is_none()));
                if let Some(why) = refused {
                    o.insert("reason", Json::Str(why.into()));
                }
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("pet_sitting", Json::Bool(m.pet_sitting));
                o.insert("owner_offline", Json::Bool(m.owner_offline));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_spawn_trader" => (|| -> Result<Json, String> {
                let pos = match params.get("pos") {
                    Some(v) if !matches!(v, Json::Null) => Some(vec3_from_json(v)?),
                    _ => None,
                };
                let tl = self.timeline_param(params)?;
                let around = pos.or(tl.sim.environment.player_pos).ok_or("give 'pos' or set player_pos first")?;
                let came = tl.sim.spawn_wandering_trader(around);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(came.is_ok()));
                if let Err(why) = came {
                    o.insert("reason", Json::Str(why.into()));
                }
                let ids = came.unwrap_or_default();
                o.insert("trader_id", ids.first().map_or(Json::Null, |&id| Json::Num(id as f64)));
                o.insert("llama_ids", Json::Arr(ids.iter().skip(1).map(|&id| Json::Num(id as f64)).collect()));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_leash_mob" => (|| -> Result<Json, String> {
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let holder = params.get("holder_id").and_then(Json::as_u64).map(|v| v as u32);
                let fence = match params.get("fence_pos") {
                    None | Some(Json::Null) => None,
                    Some(p) => Some(pos_from_json(p)?),
                };
                let tl = self.timeline_param(params)?;
                let refused = tl.sim.leash_mob(eid, holder, fence)?;
                let m = tl.sim.entity_meta.get(&eid).cloned().unwrap_or_default();
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(refused.is_none()));
                if let Some(why) = refused {
                    o.insert("reason", Json::Str(why.into()));
                }
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("leash_holder", opt_num(m.leash_holder));
                o.insert("leash_knot", m.leash_knot.map_or(Json::Null, pos_to_json));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "enchanting_offers" => (|| -> Result<Json, String> {
                let item = params.get("item").and_then(Json::as_str).ok_or("missing 'item'")?;
                let seed = params.get("xp_seed").and_then(Json::as_f64).unwrap_or(0.0);
                if seed.fract() != 0.0 || seed < i32::MIN as f64 || seed > i32::MAX as f64 {
                    return Err("'xp_seed' must be a 32-bit whole number".into());
                }
                let asked = params.get("version").and_then(Json::as_str).map(|v| {
                    MinecraftVersion::from_str(v).ok_or_else(|| format!("unknown version '{}'", v))
                });
                let mut version = asked.transpose()?;
                if version.is_none() && params.get("timeline_id").is_some() {
                    version = Some(self.timeline_param(params)?.sim.version);
                }
                // Shelves: counted around a table in a circuit or open timeline, or given as a number.
                let mut shelves = params.get("bookshelves").and_then(Json::as_u64).unwrap_or(15).min(u32::MAX as u64) as u32;
                if let Some(p) = params.get("pos").filter(|p| !matches!(p, Json::Null)) {
                    let pos = pos_from_json(p)?;
                    let circuit;
                    let (blocks, found) = if let Some(c) = params.get("circuit") {
                        circuit = circuit_from_json(c)?;
                        (&circuit.blocks, circuit.version)
                    } else {
                        let tl = self.timeline_param(params)?;
                        (&tl.sim.blocks, tl.sim.version)
                    };
                    let v = *version.get_or_insert(found);
                    shelves = crate::world_logic::analyze_enchanting_tables(blocks, v)
                        .iter()
                        .find(|t| t.pos == pos)
                        .ok_or_else(|| format!("No enchanting table at {}", pos))?
                        .effective_bookshelves as u32;
                }
                let version = version.unwrap_or_default();
                let offers = enchanting_offers(item, seed as i32, shelves, version)?;
                let pair = |(id, level): (&str, u8)| (id.to_string(), level);
                let list = offers.iter().map(|f| {
                    let enchants: Vec<_> = f.enchants.iter().copied().map(pair).collect();
                    let clue: Vec<_> = f.clue.into_iter().map(pair).collect();
                    let mut o = Json::obj();
                    o.insert("slot", Json::Num(f.slot as f64));
                    o.insert("level", Json::Num(f.level as f64));
                    o.insert("lapis", Json::Num(f.lapis as f64));
                    o.insert("levels_spent", Json::Num(f.levels_spent as f64));
                    o.insert("clue", match enchants_to_json(&clue) {
                        Json::Arr(mut a) if !a.is_empty() => a.remove(0),
                        _ => Json::Null,
                    });
                    o.insert("enchants", enchants_to_json(&enchants));
                    o
                });
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("offers", Json::Arr(list.collect()));
                o.insert("item", Json::Str(item.strip_prefix("minecraft:").unwrap_or(item).to_ascii_lowercase()));
                o.insert("xp_seed", Json::Num(seed));
                o.insert("bookshelves", Json::Num(shelves.min(15) as f64));
                o.insert("version", Json::Str(version.as_str().into()));
                o.insert("matches_game", Json::Bool(rolls_match_game(version)));
                Ok(o)
            })(),
            "timeline_trader_offers" => (|| -> Result<Json, String> {
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let tl = self.timeline_param(params)?;
                let offers = Json::Arr(tl.sim.trader_offers(eid)?.iter().map(trade_offer_to_json).collect());
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("offers", offers);
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_trader_trade" => (|| -> Result<Json, String> {
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let offer = params.get("offer").and_then(Json::as_u64).ok_or("missing 'offer'")? as usize;
                let times = params.get("times").and_then(Json::as_u64).unwrap_or(1).clamp(1, 64) as u8;
                let tl = self.timeline_param(params)?;
                let sale = tl.sim.trade_with_trader(eid, offer, times)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(sale.times > 0));
                if sale.times == 0 {
                    o.insert("reason", Json::Str("this offer is sold out".into()));
                }
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("times", Json::Num(sale.times as f64));
                o.insert("paid", Json::Num(sale.offer.buy_count as f64 * sale.times as f64));
                o.insert("received", Json::Num(sale.offer.sell_count as f64 * sale.times as f64));
                o.insert("xp_dropped", Json::Num(sale.xp_dropped as f64));
                o.insert("offer", trade_offer_to_json(&sale.offer));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_cast_fishing_rod" => (|| -> Result<Json, String> {
                let pos = vec3_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let vel = params.get("vel").map(vec3_from_json).transpose()?.unwrap_or([0.0; 3]);
                let lure = params.get("lure").and_then(Json::as_u64).unwrap_or(0).min(3) as u8;
                let luck = params.get("luck_of_the_sea").and_then(Json::as_u64).unwrap_or(0).min(3) as u8;
                let tl = self.timeline_param(params)?;
                let eid = tl.sim.cast_fishing_rod(pos, vel, lure, luck);
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert("lure", Json::Num(lure as f64));
                o.insert("luck_of_the_sea", Json::Num(luck as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_use_anvil" => (|| -> Result<Json, String> {
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let left = work_item_from_json(params.get("left").ok_or("missing 'left'")?)?;
                let right = opt_work_item(params.get("right"))?;
                let rename = params.get("rename").and_then(Json::as_str);
                let creative = params.get("creative").and_then(Json::as_bool).unwrap_or(false);
                let tl = self.timeline_param(params)?;
                let used = tl.sim.use_anvil(pos, &left, right.as_ref(), rename, creative)?;
                let item = used.work.result.as_ref();
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("too_expensive", Json::Bool(used.work.too_expensive));
                o.insert("xp_level_cost", Json::Num(used.work.cost as f64));
                o.insert("result_item", opt_str(item.map(|w| w.item.as_str())));
                o.insert("result_name", opt_str(item.and_then(|w| w.name.as_deref())));
                o.insert("result_durability", opt_num(item.and_then(|w| w.durability())));
                o.insert("result_enchants", enchants_to_json(item.map_or(&[][..], |w| &w.enchants)));
                o.insert("new_repair_cost", Json::Num(item.map_or(left.repair_cost, |w| w.repair_cost) as f64));
                o.insert("materials_used", Json::Num(used.work.materials_used as f64));
                o.insert("anvil_chipped", Json::Bool(used.chipped));
                o.insert("anvil_block_after", Json::Str(used.block_after));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_use_grindstone" => (|| -> Result<Json, String> {
                let pos = pos_from_json(params.get("pos").ok_or("missing 'pos'")?)?;
                let left = work_item_from_json(params.get("left").ok_or("missing 'left'")?)?;
                let right = opt_work_item(params.get("right"))?;
                let tl = self.timeline_param(params)?;
                let used = tl.sim.use_grindstone(pos, &left, right.as_ref())?;
                let item = used.work.result.as_ref();
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("result_item", opt_str(item.map(|w| w.item.as_str())));
                o.insert("result_durability", opt_num(item.and_then(|w| w.durability())));
                o.insert("preserved_curses", enchants_to_json(&used.work.preserved_curses));
                o.insert("stripped_enchants", enchants_to_json(&used.work.stripped));
                o.insert("new_repair_cost", Json::Num(item.map_or(left.repair_cost, |w| w.repair_cost) as f64));
                o.insert("xp_dropped", Json::Num(used.xp_dropped as f64));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),
            "timeline_name_mob" => (|| -> Result<Json, String> {
                let eid = params.get("entity_id").and_then(Json::as_u64).ok_or("missing entity_id")? as u32;
                let name = params.get("name").and_then(Json::as_str).ok_or("missing 'name'")?;
                let tl = self.timeline_param(params)?;
                let egg = tl.sim.name_mob(eid, name)?;
                let mut o = Json::obj();
                o.insert("ok", Json::Bool(true));
                o.insert("entity_id", Json::Num(eid as f64));
                o.insert(
                    "custom_name",
                    opt_str(tl.sim.entity_meta.get(&eid).and_then(|m| m.custom_name.as_deref())),
                );
                o.insert("easter_egg", opt_str(egg));
                o.insert("persistent", Json::Bool(true));
                o.insert("state", timeline_state_to_json(tl));
                Ok(o)
            })(),

            // === Compiled Redstone JIT Engine ===
            "jit_compile" => (|| -> Result<Json, String> {
                let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
                let ver = params
                    .get("version")
                    .and_then(Json::as_str)
                    .and_then(MinecraftVersion::from_str)
                    .unwrap_or(c.version);
                let outcome = compile_circuit(&c, ver);
                let mut o = Json::obj();
                o.insert("reason", Json::Str(outcome.reason));
                if let Some(prog) = outcome.compiled {
                    let node_count = prog.nodes.len();
                    let edge_count = prog.edge_count;
                    let collapsed_dust = prog.collapsed_dust_count;
                    let jsim = CompiledSim::from_compiled(prog);
                    let outs = jsim.read_outputs();
                    let jid = self.alloc_id();
                    self.jit_sessions.insert(jid, jsim);
                    o.insert("compiled", Json::Bool(true));
                    o.insert("jit_id", Json::Num(jid as f64));
                    o.insert("node_count", Json::Num(node_count as f64));
                    o.insert("edge_count", Json::Num(edge_count as f64));
                    o.insert("collapsed_dust", Json::Num(collapsed_dust as f64));
                    o.insert("outputs", map_u8_to_json(&outs));
                } else {
                    o.insert("compiled", Json::Bool(false));
                }
                Ok(o)
            })(),
            "jit_set_input" => (|| -> Result<Json, String> {
                let jid = params.get("jit_id").and_then(Json::as_u64).ok_or("missing jit_id")?;
                let port = params.get("port").and_then(Json::as_str).ok_or("missing port")?;
                let val = params.get("value").and_then(Json::as_u64).unwrap_or(0) as u8;
                let jsim = self.jit_sessions.get_mut(&jid).ok_or("unknown jit_id")?;
                jsim.set_input(port, val)?;
                let mut o = Json::obj();
                o.insert("gt", Json::Num(jsim.gt as f64));
                o.insert("outputs", map_u8_to_json(&jsim.read_outputs()));
                Ok(o)
            })(),
            "jit_step" => (|| -> Result<Json, String> {
                let jid = params.get("jit_id").and_then(Json::as_u64).ok_or("missing jit_id")?;
                let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(1);
                let jsim = self.jit_sessions.get_mut(&jid).ok_or("unknown jit_id")?;
                if let Some(in_map) = params.get("inputs").and_then(Json::as_obj) {
                    for (k, v) in in_map {
                        if let Some(val) = v.as_u64() {
                            let _ = jsim.set_input(k, val as u8);
                        }
                    }
                }
                jsim.step_ticks(ticks);
                let mut o = Json::obj();
                o.insert("gt", Json::Num(jsim.gt as f64));
                o.insert("outputs", map_u8_to_json(&jsim.read_outputs()));
                Ok(o)
            })(),
            "jit_bench_active" => (|| -> Result<Json, String> {
                let jid = params.get("jit_id").and_then(Json::as_u64).ok_or("missing jit_id")?;
                let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(200_000);
                let jsim = self.jit_sessions.get_mut(&jid).ok_or("unknown jit_id")?;
                let checksum = jsim.bench_active_toggle(ticks);
                let mut o = Json::obj();
                o.insert("gt", Json::Num(jsim.gt as f64));
                o.insert("ticks", Json::Num(ticks as f64));
                o.insert("checksum", Json::Num((checksum & 0x001F_FFFF_FFFF_FFFF) as f64));
                o.insert("outputs", map_u8_to_json(&jsim.read_outputs()));
                Ok(o)
            })(),
            "voxel_bench_active" => (|| -> Result<Json, String> {
                let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
                let ver = params
                    .get("version")
                    .and_then(Json::as_str)
                    .and_then(MinecraftVersion::from_str)
                    .unwrap_or(c.version);
                let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(2_000);
                let mut vsim = Simulator::from_circuit_version(&c, ver);
                let checksum = vsim.bench_active_toggle(ticks);
                let mut o = Json::obj();
                o.insert("gt", Json::Num(vsim.gt as f64));
                o.insert("ticks", Json::Num(ticks as f64));
                o.insert("checksum", Json::Num((checksum & 0x001F_FFFF_FFFF_FFFF) as f64));
                o.insert("outputs", map_u8_to_json(&vsim.read_outputs()));
                Ok(o)
            })(),
            "jit_close" => (|| -> Result<Json, String> {
                let jid = params.get("jit_id").and_then(Json::as_u64).ok_or("missing jit_id")?;
                self.jit_sessions.remove(&jid);
                let mut o = Json::obj();
                o.insert("closed", Json::Bool(true));
                Ok(o)
            })(),
            "jit_benchmark" => (|| -> Result<Json, String> {
                let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
                let ver = params
                    .get("version")
                    .and_then(Json::as_str)
                    .and_then(MinecraftVersion::from_str)
                    .unwrap_or(c.version);
                let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(50_000);
                let rep = verify_and_benchmark_jit(&c, ver, ticks);
                let mut o = Json::obj();
                o.insert("compiled", Json::Bool(rep.compiled));
                o.insert("reason", Json::Str(rep.reason));
                o.insert("node_count", Json::Num(rep.node_count as f64));
                o.insert("edge_count", Json::Num(rep.edge_count as f64));
                o.insert("collapsed_dust", Json::Num(rep.collapsed_dust as f64));
                o.insert("ticks_benchmarked", Json::Num(rep.ticks_benchmarked as f64));
                o.insert("voxel_tps", Json::Num(rep.voxel_tps));
                o.insert("jit_tps", Json::Num(rep.jit_tps));
                o.insert("speedup_x", Json::Num(rep.speedup_x));
                o.insert("bit_exact", Json::Bool(rep.bit_exact));
                o.insert("checks_passed", Json::Num(rep.checks_passed as f64));
                o.insert("checks_total", Json::Num(rep.checks_total as f64));
                Ok(o)
            })(),

            // === Parallel Multi-Core Automated Trials ===
            "run_trials" => (|| -> Result<Json, String> {
                let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
                let ver = params
                    .get("version")
                    .and_then(Json::as_str)
                    .and_then(MinecraftVersion::from_str)
                    .unwrap_or(c.version);
                let max_threads = params.get("max_threads").and_then(Json::as_u64).unwrap_or(16) as usize;
                let default_ws = params.get("world_seed").and_then(Json::as_u64).filter(|&w| w != 0);
                let mut trials = parse_trial_cases(params.get("trials").ok_or("missing 'trials'")?)?;
                if let Some(ws) = default_ws {
                    for tc in &mut trials {
                        if tc.world_seed.is_none() {
                            tc.world_seed = Some(ws);
                        }
                    }
                }
                let rep = run_trials_parallel(&c, ver, &trials, max_threads);
                Ok(trial_report_to_json(&rep))
            })(),

            _ => dispatch_stateless(method, params),
        };

        match res {
            Ok(r) => ok_resp(id, r),
            Err(e) => err_resp(id, e),
        }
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

fn dispatch_stateless(method: &str, params: &Json) -> Result<Json, String> {
    match method {
        "ping" => {
            let mut o = Json::obj();
            o.insert("engine", Json::Str("rsforge".into()));
            o.insert("version", Json::Str("0.3.0".into()));
            o.insert(
                "features",
                Json::Arr(vec![
                    Json::Str("time_travel".into()),
                    Json::Str("subtick_stepping".into()),
                    Json::Str("delta_timeline".into()),
                    Json::Str("movable_block_entities".into()),
                    Json::Str("causal_backtrace".into()),
                    Json::Str("compiled_jit".into()),
                    Json::Str("direct_flat16_dag".into()),
                    Json::Str("parallel_trials".into()),
                    Json::Str("storage_tech".into()),
                    Json::Str("farm_entities".into()),
                    Json::Str("world_logic".into()),
                    Json::Str("auto_crafter".into()),
                    Json::Str("build_to_code".into()),
                    Json::Str("bench".into()),
                    Json::Str("wasm".into()),
                ]),
            );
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
                    o.insert("display_name", Json::Str(v.display_name().into()));
                    o.insert("has_copper_bulb", Json::Bool(r.has_copper_bulb));
                    o.insert("has_crafter", Json::Bool(r.has_crafter));
                    o.insert("has_wind_charge", Json::Bool(r.has_wind_charge));
                    o.insert("has_shelf_and_copper_golem", Json::Bool(r.has_shelf_and_copper_golem));
                    o.insert("water_light_opacity", Json::Num(r.water_light_opacity as f64));
                    o.insert("hostile_spawn_block_light_limit", Json::Num(r.hostile_spawn_block_light_limit as f64));
                    o.insert("ender_pearl_loads_chunks", Json::Bool(r.ender_pearl_loads_chunks));
                    o.insert("nether_portal_loads_chunks", Json::Bool(r.nether_portal_loads_chunks));
                    o.insert("minecart_speed_experiment", Json::Bool(r.minecart_speed_experiment));
                    o.insert("has_chest_boat", Json::Bool(r.has_chest_boat));
                    o
                })
                .collect();
            Ok(Json::Arr(arr))
        }
        "analyze_world_logic" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(c.version);
            let env = match params.get("environment") {
                Some(ej) if matches!(ej, Json::Obj(_)) => crate::world_logic::env_from_json(ej),
                _ => c.effective_environment(),
            };
            let rep = crate::world_logic::analyze_world_logic(&c, ver, &env);
            Ok(crate::world_logic::report_to_json_value(&rep))
        }
        "optimize_world_logic" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(c.version);
            let env = match params.get("environment") {
                Some(ej) if matches!(ej, Json::Obj(_)) => crate::world_logic::env_from_json(ej),
                _ => c.effective_environment(),
            };
            let objective = params
                .get("objective")
                .and_then(Json::as_str)
                .map(Objective::from_str)
                .unwrap_or(Objective::SpawnProof);
            let default_steps = match objective {
                Objective::CropLayout => 1500,
                Objective::MinLights => 15000,
                Objective::MobFarm => 8000,
                _ => 200,
            };
            let steps = params
                .get("steps")
                .and_then(Json::as_u64)
                .unwrap_or(default_steps) as usize;
            let seed = params.get("seed").and_then(Json::as_u64).unwrap_or(42);
            let opts = WorldLogicOptimizeOptions {
                allow_replace_blocks: params
                    .get("allow_replace_blocks")
                    .and_then(Json::as_bool)
                    .unwrap_or(false),
            };
            let rep = optimize_world_logic_with_options(&c, ver, &env, objective, steps, seed, &opts);
            let mut o = Json::obj();
            o.insert("objective", Json::Str(rep.objective));
            o.insert("evaluations", Json::Num(rep.evaluations as f64));
            o.insert("blocks_changed", Json::Num(rep.blocks_changed as f64));
            o.insert(
                "initial_spawn_proof",
                crate::world_logic::spawn_proof_score_to_json(&rep.initial_spawn_proof),
            );
            o.insert(
                "best_spawn_proof",
                crate::world_logic::spawn_proof_score_to_json(&rep.best_spawn_proof),
            );
            o.insert(
                "initial_mob_farm",
                crate::world_logic::mob_farm_score_to_json(&rep.initial_mob_farm),
            );
            o.insert(
                "best_mob_farm",
                crate::world_logic::mob_farm_score_to_json(&rep.best_mob_farm),
            );
            if let Some(ref ic) = rep.initial_crop_layout {
                o.insert(
                    "initial_crop_layout",
                    crate::world_logic::crop_layout_score_to_json(ic),
                );
            }
            if let Some(ref bc) = rep.best_crop_layout {
                o.insert(
                    "best_crop_layout",
                    crate::world_logic::crop_layout_score_to_json(bc),
                );
            }
            if let Some(ref im) = rep.initial_min_lights {
                o.insert(
                    "initial_min_lights",
                    crate::world_logic::min_lights_score_to_json(im),
                );
            }
            if let Some(ref bm) = rep.best_min_lights {
                o.insert(
                    "best_min_lights",
                    crate::world_logic::min_lights_score_to_json(bm),
                );
            }
            o.insert(
                "history",
                Json::Arr(
                    rep.history
                        .into_iter()
                        .map(|h| {
                            let mut ho = Json::obj();
                            ho.insert("evaluation", Json::Num(h.evaluation as f64));
                            ho.insert("score", Json::Num(h.score));
                            ho.insert("metric", Json::Num(h.metric));
                            ho.insert("note", Json::Str(h.note));
                            ho
                        })
                        .collect(),
                ),
            );
            o.insert("best_circuit", circuit_to_json(&rep.best_circuit));
            Ok(o)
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
            sim.silent_inputs = params.get("silent_inputs").and_then(Json::as_bool).unwrap_or(false);
            if let Some(bseed) = params.get("bedrock_seed").and_then(Json::as_u64) {
                if bseed != 0 {
                    sim = sim.with_bedrock_seed(bseed);
                }
            }
            if let Some(wseed) = params.get("world_seed").and_then(Json::as_u64) {
                if wseed != 0 {
                    sim = sim.with_world_seed(wseed);
                }
            }
            if let Some(wt) = params.get("world_time").and_then(Json::as_u64) {
                sim.set_world_time(wt);
            }
            if let Some(ej) = params.get("environment") {
                if matches!(ej, Json::Obj(_)) {
                    sim.set_environment(crate::world_logic::env_from_json(ej));
                }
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
            final_circuit.waterlogged = sim.waterlogged.clone();
            final_circuit.inventories = sim.inventories.clone();
            final_circuit.entities = sim.entities.clone();
            final_circuit.entity_meta = sim.entity_meta.iter().map(|(&k, v)| (k, v.clone())).collect();

            let mut o = Json::obj();
            o.insert("gt", Json::Num(sim.gt as f64));
            o.insert("version", Json::Str(ver.as_str().into()));
            o.insert("quiescent", Json::Bool(sim.is_quiescent()));
            o.insert("burnout_count", Json::Num(sim.burnout_count as f64));
            o.insert("items_lost", Json::Num(sim.items_lost as f64));
            o.insert("water_flood_count", Json::Num(sim.water_floods.len() as f64));
            o.insert(
                "pearl_teleports",
                Json::Arr(sim.pearl_teleports.iter().copied().map(vec3_to_json).collect()),
            );
            o.insert(
                "end_portal_transfers",
                Json::Arr(
                    sim.end_portal_transfers
                        .iter()
                        .map(|(p, k)| {
                            let mut eo = Json::obj();
                            eo.insert("pos", pos_to_json(*p));
                            eo.insert("entity_kind", Json::Str(k.clone()));
                            eo
                        })
                        .collect(),
                ),
            );
            o.insert("dragon_respawns", Json::Num(sim.dragon_respawns as f64));
            o.insert("loaded_chunks_count", Json::Num(sim.loaded_chunks.len() as f64));
            o.insert("outputs", map_u8_to_json(&sim.read_outputs()));
            o.insert("trace", Json::Arr(trace));
            o.insert(
                "entities",
                Json::Arr(
                    sim.entities
                        .iter()
                        .map(|e| entity_to_json_with_meta(e, sim.entity_meta.get(&e.id)))
                        .collect(),
                ),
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
        "decompile_circuit" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(c.version);
            let rep = decompile_circuit(&c, ver);
            Ok(decompile_report_to_json(&rep))
        }
        "verify_truth_table" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(c.version);
            let settle_ticks = params.get("settle_ticks").and_then(Json::as_u64).unwrap_or_else(|| default_settle_ticks(&c));
            let require_drc = params.get("require_drc").and_then(Json::as_bool).unwrap_or(true);
            let vectors = parse_or_build_vectors(&c, params)?;
            let rep = verify_truth_table_version(&c, ver, &vectors, settle_ticks, 8, require_drc, 0);
            Ok(tt_report_to_json(&rep))
        }
        "verify_cross_version" => {
            let c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            let settle_ticks = params.get("settle_ticks").and_then(Json::as_u64).unwrap_or_else(|| default_settle_ticks(&c));
            let require_drc = params.get("require_drc").and_then(Json::as_bool).unwrap_or(true);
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
            let settle_ticks = params.get("settle_ticks").and_then(Json::as_u64).unwrap_or_else(|| default_settle_ticks(&c));
            let vectors = parse_or_build_vectors(&c, params)?;
            let (ok, passed, total) = verify_bedrock_determinism(&c, &vectors, trials, settle_ticks);
            let mut o = Json::obj();
            o.insert("deterministic", Json::Bool(ok));
            o.insert("passed_trials", Json::Num(passed as f64));
            o.insert("total_trials", Json::Num(total as f64));
            Ok(o)
        }
        "bench" => {
            let quick = params.get("quick").and_then(Json::as_bool).unwrap_or(false);
            let filter = params.get("filter").and_then(Json::as_str);
            Ok(run_native_bench_json(quick, filter))
        }
        "bench_timeline_delta" => {
            let tpl_name = params
                .get("template")
                .and_then(Json::as_str)
                .unwrap_or("flying_machine_2way");
            let ver = params
                .get("version")
                .and_then(Json::as_str)
                .and_then(MinecraftVersion::from_str)
                .unwrap_or(MinecraftVersion::Java1_21_4);
            let ticks = params.get("ticks").and_then(Json::as_u64).unwrap_or(2_000).max(1);
            let kf_interval = params
                .get("keyframe_interval")
                .and_then(Json::as_u64)
                .unwrap_or(16);
            let include_json = params
                .get("include_json")
                .and_then(Json::as_bool)
                .unwrap_or(false);
            let c = get_template(tpl_name)?;
            let mut tl = Timeline::new(c.clone(), ver, kf_interval);
            let launch_port = if c.inputs.iter().any(|p| p.name == "LAUNCH") {
                Some("LAUNCH".to_string())
            } else {
                c.inputs.first().map(|p| p.name.clone())
            };
            if let Some(port) = launch_port {
                tl.edit_at(0, TimelineAction::SetInput { port, value: 1 });
            }
            let mut total_changed = 0usize;
            let mut total_removed = 0usize;
            let mut json_bytes = 0usize;
            let mut checksum = 0u64;
            #[cfg(not(target_arch = "wasm32"))]
            let t0 = std::time::Instant::now();
            for _ in 0..ticks {
                let (ch, rm) = tl.step_delta(1);
                total_changed += ch.len();
                total_removed += rm.len();
                checksum = checksum
                    .wrapping_mul(31)
                    .wrapping_add((ch.len() as u64) ^ ((rm.len() as u64) << 16));
                if include_json {
                    let s = timeline_delta_to_json(&tl, &ch, &rm).to_json_string();
                    json_bytes += s.len();
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            let dt = t0.elapsed().as_secs_f64().max(1e-9);
            #[cfg(target_arch = "wasm32")]
            let dt = 1e-6;
            let elapsed_ms = dt * 1000.0;
            let tps = (ticks as f64) / dt;
            let ms_per_frame = elapsed_ms / (ticks as f64);
            let mut o = Json::obj();
            o.insert("template", Json::Str(tpl_name.into()));
            o.insert("version", Json::Str(ver.as_str().into()));
            o.insert("ticks", Json::Num(ticks as f64));
            o.insert("elapsed_ms", Json::Num(elapsed_ms));
            o.insert("tps", Json::Num(tps));
            o.insert("ms_per_frame", Json::Num(ms_per_frame));
            o.insert("total_changed", Json::Num(total_changed as f64));
            o.insert("total_removed", Json::Num(total_removed as f64));
            o.insert("avg_changed_per_tick", Json::Num((total_changed as f64) / (ticks as f64)));
            o.insert("keyframes", Json::Num(tl.keyframes.len() as f64));
            o.insert("checksum", Json::Num((checksum & 0x001F_FFFF_FFFF_FFFF) as f64));
            if include_json {
                o.insert("json_bytes", Json::Num(json_bytes as f64));
            }
            Ok(o)
        }
        "verify_physics" => {
            let mut c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            if let Some(v) = params.get("version").and_then(Json::as_str).and_then(MinecraftVersion::from_str) {
                c.version = v;
            }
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
            let fire_port = params.get("fire_port").and_then(Json::as_str).unwrap_or("FIRE");
            let target = vec3_from_json(params.get("target").ok_or("missing 'target'")?)?;
            let total_ticks = params.get("total_ticks").and_then(Json::as_u64).unwrap_or(140);
            let steps = params.get("steps").and_then(Json::as_u64).unwrap_or(40) as usize;
            let seed = params.get("seed").and_then(Json::as_u64).unwrap_or(42);
            let opts = CannonOptimizeOptions {
                max_charge_tnt: params
                    .get("max_charge_tnt")
                    .and_then(Json::as_u64)
                    .map(|v| v as usize),
                min_charge_tnt: params
                    .get("min_charge_tnt")
                    .and_then(Json::as_u64)
                    .unwrap_or(1) as usize,
                restarts: params
                    .get("restarts")
                    .and_then(Json::as_u64)
                    .unwrap_or(3) as usize,
                exhaustive: params
                    .get("exhaustive")
                    .and_then(Json::as_bool)
                    .unwrap_or(false),
                max_shots_logged: params
                    .get("max_shots_logged")
                    .and_then(Json::as_u64)
                    .unwrap_or(64) as usize,
                reach_tolerance: params
                    .get("reach_tolerance")
                    .and_then(Json::as_f64)
                    .unwrap_or(3.0)
                    .max(0.01),
            };
            #[cfg(not(target_arch = "wasm32"))]
            let t0 = std::time::Instant::now();
            let rep = optimize_tnt_cannon_with_options(
                &c,
                fire_port,
                target,
                total_ticks,
                steps,
                seed,
                &opts,
            );
            #[cfg(not(target_arch = "wasm32"))]
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            #[cfg(target_arch = "wasm32")]
            let elapsed_ms = 0.0;
            let mut o = Json::obj();
            o.insert("elapsed_ms", Json::Num(elapsed_ms));
            o.insert("initial_dist", Json::Num(rep.initial_dist));
            o.insert("best_dist", Json::Num(rep.best_dist));
            o.insert("best_impact_pos", vec3_to_json(rep.best_impact_pos));
            o.insert("self_damage", Json::Num(rep.self_damage as f64));
            o.insert("evaluations", Json::Num(rep.evaluations as f64));
            o.insert("out_of_reach", Json::Bool(rep.out_of_reach));
            o.insert(
                "out_of_reach_reason",
                match rep.out_of_reach_reason {
                    Some(r) => Json::Str(r),
                    None => Json::Null,
                },
            );
            o.insert("furthest_impact_pos", vec3_to_json(rep.furthest_impact_pos));
            o.insert("furthest_range", Json::Num(rep.furthest_range));
            o.insert("exhaustive_used", Json::Bool(rep.exhaustive_used));
            o.insert(
                "changes",
                Json::Arr(
                    rep.changes
                        .into_iter()
                        .map(|ch| {
                            let mut co = Json::obj();
                            co.insert("pos", pos_to_json(ch.pos));
                            co.insert("before", Json::Str(ch.before));
                            co.insert("after", Json::Str(ch.after));
                            co
                        })
                        .collect(),
                ),
            );
            o.insert(
                "shots",
                Json::Arr(
                    rep.shots
                        .into_iter()
                        .map(|sh| {
                            let mut so = Json::obj();
                            so.insert("evaluation", Json::Num(sh.evaluation as f64));
                            so.insert("impact_pos", vec3_to_json(sh.impact_pos));
                            so.insert("miss", Json::Num(sh.miss));
                            so.insert("self_damage", Json::Num(sh.self_damage as f64));
                            so.insert("accepted", Json::Bool(sh.accepted));
                            so
                        })
                        .collect(),
                ),
            );
            o.insert("best_circuit", circuit_to_json(&rep.best_circuit));
            Ok(o)
        }
        "optimize_mace_loadout" => {
            let target_health = params
                .get("target_health")
                .and_then(Json::as_f64)
                .unwrap_or(20.0)
                .max(0.1);
            let armor = params
                .get("armor")
                .or_else(|| params.get("armour"))
                .and_then(Json::as_f64)
                .unwrap_or(20.0)
                .clamp(0.0, 30.0);
            let toughness = params
                .get("toughness")
                .or_else(|| params.get("armor_toughness"))
                .and_then(Json::as_f64)
                .unwrap_or(12.0)
                .clamp(0.0, 20.0);
            let protection = params
                .get("protection")
                .or_else(|| params.get("protection_points"))
                .and_then(Json::as_u64)
                .unwrap_or(16)
                .min(20) as u8;
            let max_height = params
                .get("max_height")
                .and_then(Json::as_u64)
                .unwrap_or(64)
                .clamp(2, 512) as u32;
            let critical = params
                .get("critical")
                .and_then(Json::as_bool)
                .unwrap_or(true);
            let rep = crate::physics::optimize_mace_loadout(
                target_health,
                armor,
                toughness,
                protection,
                max_height,
                critical,
            );
            let mut o = Json::obj();
            o.insert("target_health", Json::Num(rep.target_health));
            o.insert("armor", Json::Num(rep.armor));
            o.insert("toughness", Json::Num(rep.toughness));
            o.insert("protection_points", Json::Num(rep.protection_points as f64));
            o.insert("critical", Json::Bool(rep.critical));
            o.insert("max_height", Json::Num(rep.max_height as f64));
            o.insert("best_choice", Json::Str(rep.best_choice));
            o.insert(
                "best_min_one_shot_height",
                match rep.best_min_one_shot_height {
                    Some(h) => Json::Num(h as f64),
                    None => Json::Null,
                },
            );
            o.insert(
                "loadouts",
                Json::Arr(
                    rep.loadouts
                        .into_iter()
                        .map(|l| {
                            let mut lo = Json::obj();
                            lo.insert("name", Json::Str(l.name));
                            lo.insert("density_level", Json::Num(l.density_level as f64));
                            lo.insert("breach_level", Json::Num(l.breach_level as f64));
                            lo.insert(
                                "min_one_shot_height",
                                match l.min_one_shot_height {
                                    Some(h) => Json::Num(h as f64),
                                    None => Json::Null,
                                },
                            );
                            lo.insert(
                                "min_one_shot_fall_distance",
                                match l.min_one_shot_fall_distance {
                                    Some(fd) => Json::Num(fd),
                                    None => Json::Null,
                                },
                            );
                            lo.insert(
                                "damage_at_min_height",
                                match l.damage_at_min_height {
                                    Some(d) => Json::Num(d),
                                    None => Json::Null,
                                },
                            );
                            lo.insert("damage_at_max_height", Json::Num(l.damage_at_max_height));
                            lo
                        })
                        .collect(),
                ),
            );
            o.insert(
                "damage_curve",
                Json::Arr(
                    rep.damage_curve
                        .into_iter()
                        .map(|pt| {
                            let mut po = Json::obj();
                            po.insert("height", Json::Num(pt.height as f64));
                            po.insert("airborne_fall_distance", Json::Num(pt.airborne_fall_distance));
                            po.insert("none", Json::Num(pt.none));
                            po.insert("breach_1", Json::Num(pt.breach_1));
                            po.insert("breach_2", Json::Num(pt.breach_2));
                            po.insert("breach_3", Json::Num(pt.breach_3));
                            po.insert("breach_4", Json::Num(pt.breach_4));
                            po.insert("density_1", Json::Num(pt.density_1));
                            po.insert("density_2", Json::Num(pt.density_2));
                            po.insert("density_3", Json::Num(pt.density_3));
                            po.insert("density_4", Json::Num(pt.density_4));
                            po.insert("density_5", Json::Num(pt.density_5));
                            po.insert("best_damage", Json::Num(pt.best_damage));
                            po
                        })
                        .collect(),
                ),
            );
            Ok(o)
        }
        "verify_symbolic_sat" => {
            let mut c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            if let Some(v) = params.get("version").and_then(Json::as_str).and_then(MinecraftVersion::from_str) {
                c.version = v;
            }
            let spec = params.get("spec").and_then(Json::as_str).ok_or("missing 'spec'")?;
            let settle_ticks = params.get("settle_ticks").and_then(Json::as_u64).unwrap_or_else(|| default_settle_ticks(&c));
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
            let mut c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            if let Some(v) = params.get("version").and_then(Json::as_str).and_then(MinecraftVersion::from_str) {
                c.version = v;
            }
            let fsm_j = params.get("fsm").ok_or("missing 'fsm'")?;
            let fsm = parse_fsm_spec(fsm_j)?;
            let max_states = params.get("max_states").and_then(Json::as_u64).unwrap_or(256) as usize;
            let rep = verify_fsm(&c, &fsm, max_states);
            let mut o = Json::obj();
            o.insert("verified", Json::Bool(rep.verified));
            o.insert("explored_states", Json::Num(rep.explored_states as f64));
            o.insert("checked_transitions", Json::Num(rep.checked_transitions as f64));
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
            let mut c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            if let Some(v) = params.get("version").and_then(Json::as_str).and_then(MinecraftVersion::from_str) {
                c.version = v;
            }
            let schedule = parse_schedule(params.get("schedule"))?;
            let total_ticks = params.get("total_ticks").and_then(Json::as_u64).unwrap_or(60);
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
                Json::Arr(rep.trace.iter().map(|(t, m)| trace_point_to_json(*t, m)).collect()),
            );
            Ok(o)
        }
        "verify_hazards" => {
            let mut c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            if let Some(v) = params.get("version").and_then(Json::as_str).and_then(MinecraftVersion::from_str) {
                c.version = v;
            }
            let settle_ticks = params.get("settle_ticks").and_then(Json::as_u64).unwrap_or_else(|| default_settle_ticks(&c));
            let all_pairs = params.get("all_pairs").and_then(Json::as_bool).unwrap_or(false);
            let rep = verify_hazards(&c, settle_ticks, all_pairs);
            let mut o = Json::obj();
            o.insert("glitch_free", Json::Bool(rep.glitch_free));
            o.insert("transitions_tested", Json::Num(rep.transitions_tested as f64));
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
            let mut c = circuit_from_json(params.get("circuit").ok_or("missing 'circuit'")?)?;
            if let Some(v) = params.get("version").and_then(Json::as_str).and_then(MinecraftVersion::from_str) {
                c.version = v;
            }
            let stride = match params.get("stride").and_then(Json::as_arr) {
                Some(a) if a.len() == 3 => (
                    a[0].as_i64().unwrap_or(0) as i32,
                    a[1].as_i64().unwrap_or(0) as i32,
                    a[2].as_i64().unwrap_or(1) as i32,
                ),
                _ => (0, 0, 1),
            };
            let settle_ticks = params.get("settle_ticks").and_then(Json::as_u64).unwrap_or(20);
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
            } else {
                // a long machine needs longer than the default to finish; a run stops as soon as nothing moves
                cfg.settle_ticks = cfg.settle_ticks.max(default_settle_ticks(&c));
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

            #[cfg(not(target_arch = "wasm32"))]
            let t0 = std::time::Instant::now();
            let rep = optimize_circuit(&c, &vectors, &cfg);
            #[cfg(not(target_arch = "wasm32"))]
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            #[cfg(target_arch = "wasm32")]
            let elapsed_ms = 0.0;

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

fn timeline_delta_to_json(
    tl: &Timeline,
    changed_blocks: &[(Pos, Block)],
    removed_positions: &[Pos],
) -> Json {
    let mut o = Json::obj();
    o.insert("gt", Json::Num(tl.current_gt as f64));
    o.insert("max_gt", Json::Num(tl.max_gt as f64));
    o.insert("active_branch", Json::Num(tl.active_branch as f64));
    o.insert("keyframe_count", Json::Num(tl.keyframes.len() as f64));
    o.insert("version", Json::Str(tl.version.as_str().into()));
    o.insert("quiescent", Json::Bool(tl.sim.is_quiescent()));
    o.insert("burnout_count", Json::Num(tl.sim.burnout_count as f64));
    o.insert("items_lost", Json::Num(tl.sim.items_lost as f64));
    o.insert("pending_ticks", Json::Num(tl.sim.pending_tick_count() as f64));
    o.insert("subtick_stage", Json::Str(tl.sim.subtick_stage.as_str().into()));
    o.insert("subtick_pending_tiles", Json::Num(tl.sim.pending_subtick_tiles.len() as f64));
    o.insert("subtick_pending_events", Json::Num(tl.sim.block_events.len() as f64));
    o.insert("movable_block_entities", Json::Bool(tl.sim.rules.movable_tile_entities));
    o.insert("bedrock_seed", Json::Num(tl.bedrock_seed as f64));
    o.insert("world_seed", Json::Num(tl.world_seed.unwrap_or(0) as f64));
    o.insert("dragon_respawns", Json::Num(tl.sim.dragon_respawns as f64));
    o.insert("player_mending_damage", Json::Num(tl.sim.player_mending_damage as f64));
    o.insert("player_xp_collected", Json::Num(tl.sim.player_xp_collected as f64));
    o.insert("player_regeneration_ticks", Json::Num(tl.sim.player_regeneration_ticks as f64));
    o.insert("player_mining_fatigue_ticks", Json::Num(tl.sim.player_mining_fatigue_ticks as f64));
    o.insert("biome", Json::Str(tl.sim.environment.biome.as_str().into()));
    o.insert("moon_phase", Json::Num(tl.sim.environment.moon_phase as f64));
    o.insert("witch_hut", Json::Bool(tl.sim.environment.witch_hut));
    o.insert("pillager_outpost", Json::Bool(tl.sim.environment.pillager_outpost));
    insert_interaction_state(&mut o, &tl.sim);
    o.insert(
        "end_portal_transfers",
        Json::Arr(
            tl.sim
                .end_portal_transfers
                .iter()
                .map(|(p, k)| {
                    let mut eo = Json::obj();
                    eo.insert("pos", pos_to_json(*p));
                    eo.insert("entity_kind", Json::Str(k.clone()));
                    eo
                })
                .collect(),
        ),
    );
    o.insert("outputs", map_u8_to_json(&tl.sim.read_outputs()));
    o.insert("delta", Json::Bool(true));

    let mut ch = Vec::with_capacity(changed_blocks.len());
    for (pos, blk) in changed_blocks {
        let mut b = block_to_json(blk);
        b.insert("pos", pos_to_json(*pos));
        if !tl.sim.waterlogged.is_empty() && tl.sim.waterlogged.contains(pos) && !blk.is_waterlogged() {
            b.insert("waterlogged", Json::Bool(true));
        }
        ch.push(b);
    }
    o.insert("changed_blocks", Json::Arr(ch));
    o.insert(
        "removed_positions",
        Json::Arr(removed_positions.iter().map(|&p| pos_to_json(p)).collect()),
    );
    o.insert(
        "entities",
        Json::Arr(
            tl.sim
                .entities
                .iter()
                .map(|e| entity_to_json_with_meta(e, tl.sim.entity_meta.get(&e.id)))
                .collect(),
        ),
    );
    let invs: Vec<Json> = tl
        .sim
        .inventories
        .iter()
        .map(|(&pos, inv)| {
            let mut io = inventory_to_json(inv);
            io.insert("pos", pos_to_json(pos));
            io
        })
        .collect();
    o.insert("inventories", Json::Arr(invs));
    o.insert(
        "branches",
        Json::Arr(
            tl.branches
                .iter()
                .map(|b| {
                    let mut bo = Json::obj();
                    bo.insert("id", Json::Num(b.id as f64));
                    bo.insert("name", Json::Str(b.name.clone()));
                    bo.insert("forked_from", Json::Num(b.forked_from_branch as f64));
                    bo.insert("forked_at_gt", Json::Num(b.forked_at_gt as f64));
                    bo.insert("max_gt", Json::Num(b.max_gt as f64));
                    bo
                })
                .collect(),
        ),
    );
    o.insert(
        "edit_ticks",
        Json::Arr(tl.input_log.keys().map(|&k| Json::Num(k as f64)).collect()),
    );
    o
}

/// Shared structured benchmark suite used identically by `rsforge bench`, JSON-RPC `bench`,
/// Python SDK `rsforge.bench`, and MCP `rs.bench.run`!
pub fn run_native_bench_json(quick: bool, filter: Option<&str>) -> Json {
    let matches_filter = |name: &str| -> bool {
        match filter {
            None | Some("") => true,
            Some(pat) => name.to_ascii_lowercase().contains(&pat.to_ascii_lowercase()),
        }
    };
    let mut metrics = Vec::<Json>::new();

    #[cfg(not(target_arch = "wasm32"))]
    let now = || std::time::Instant::now();

    let push_metric = |metrics: &mut Vec<Json>,
                       name: &str,
                       category: &str,
                       value: f64,
                       unit: &str,
                       elapsed_ms: f64,
                       detail: String| {
        let mut m = Json::obj();
        m.insert("name", Json::Str(name.into()));
        m.insert("category", Json::Str(category.into()));
        m.insert("value", Json::Num(value));
        m.insert("unit", Json::Str(unit.into()));
        m.insert("elapsed_ms", Json::Num(elapsed_ms));
        m.insert("detail", Json::Str(detail));
        metrics.push(m);
    };

    // 1. Exhaustive XOR truth-table verification
    if matches_filter("xor_verify") {
        let xor = get_template("xor_gate").unwrap();
        let vecs = build_vectors_from_spec(&xor, "Y = A ^ B", None).unwrap();
        let n_runs = if quick { 500 } else { 5_000 };
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        for _ in 0..n_runs {
            let rep = verify_truth_table(&xor, &vecs, 20, 0, false);
            assert!(rep.verified);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        let rate = n_runs as f64 / dt;
        push_metric(
            &mut metrics,
            "xor_verify",
            "verify",
            rate,
            "verifications/sec",
            dt * 1000.0,
            format!("{} runs (4 vectors each)", n_runs),
        );
    }

    // 2. Analog 16x16=256 verification (equal-delay DAG)
    if matches_filter("analog_verify") {
        let sub = get_template("analog_subtractor").unwrap();
        let avecs = build_vectors_from_spec(&sub, "Y = sub(A, B)", None).unwrap();
        let n_a = if quick { 200 } else { 2_000 };
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        for _ in 0..n_a {
            let rep = verify_truth_table(&sub, &avecs, 16, 0, false);
            assert!(rep.verified);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        let vec_rate = (n_a * avecs.len()) as f64 / dt;
        push_metric(
            &mut metrics,
            "analog_verify",
            "verify",
            vec_rate,
            "vectors/sec",
            dt * 1000.0,
            format!("{} runs x 256 vectors ({:.4}ms/run)", n_a, (dt * 1000.0) / n_a as f64),
        );
    }

    // 3. Hill-climb xor_bulky (Balanced, 500 steps, 2 restarts)
    if matches_filter("hill_climb_xor_bulky") {
        let bulky = get_template("xor_bulky").unwrap();
        let vecs = build_vectors_from_spec(&bulky, "Y = A ^ B", None).unwrap();
        let steps = if quick { 200 } else { 500 };
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        let opt = optimize_circuit(
            &bulky,
            &vecs,
            &OptimizeConfig {
                steps,
                restarts: 2,
                ..Default::default()
            },
        );
        #[cfg(not(target_arch = "wasm32"))]
        let dt_ms = t0.elapsed().as_secs_f64() * 1000.0;
        #[cfg(target_arch = "wasm32")]
        let dt_ms = 0.0;
        push_metric(
            &mut metrics,
            "hill_climb_xor_bulky",
            "optimize",
            dt_ms,
            "ms",
            dt_ms,
            format!(
                "{} evals | vol {}->{} | lat {}->{} GT | blocks {}->{}",
                opt.evaluations,
                opt.initial_metrics.volume,
                opt.best_metrics.volume,
                opt.initial_metrics.worst_latency_gt,
                opt.best_metrics.worst_latency_gt,
                opt.initial_metrics.block_count,
                opt.best_metrics.block_count
            ),
        );
    }

    // 4. Hill-climb GlitchFree compaction (xor_bulky, Objective::GlitchFree)
    if matches_filter("hill_climb_glitch_free") {
        let bulky = get_template("xor_bulky").unwrap();
        let vecs = build_vectors_from_spec(&bulky, "Y = A ^ B", None).unwrap();
        let steps = if quick { 150 } else { 300 };
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        let opt = optimize_circuit(
            &bulky,
            &vecs,
            &OptimizeConfig {
                objective: Objective::GlitchFree,
                steps,
                restarts: 2,
                ..Default::default()
            },
        );
        #[cfg(not(target_arch = "wasm32"))]
        let dt_ms = t0.elapsed().as_secs_f64() * 1000.0;
        #[cfg(target_arch = "wasm32")]
        let dt_ms = 0.0;
        push_metric(
            &mut metrics,
            "hill_climb_glitch_free",
            "optimize",
            dt_ms,
            "ms",
            dt_ms,
            format!(
                "{} evals | hazards {}->{} | vol {}->{}",
                opt.evaluations,
                opt.initial_metrics.hazard_count,
                opt.best_metrics.hazard_count,
                opt.initial_metrics.volume,
                opt.best_metrics.volume
            ),
        );
    }

    // 5. Compiled Redstone JIT active-switching benchmark (cpu_pipeline_32)
    if matches_filter("jit_cpu_pipeline_32") {
        let pipe = get_template("cpu_pipeline_32").unwrap();
        let ticks = if quick { 200_000 } else { 2_000_000 };
        let jrep = verify_and_benchmark_jit(&pipe, MinecraftVersion::Java1_21, ticks);
        push_metric(
            &mut metrics,
            "jit_cpu_pipeline_32",
            "jit",
            jrep.jit_tps,
            "TPS",
            if jrep.jit_tps > 0.0 { (ticks as f64 / jrep.jit_tps) * 1000.0 } else { 0.0 },
            format!(
                "Voxel={:.0} TPS | Speedup={:.1}x | vs Vanilla 20 TPS={:.0}x | BitExact={} | {} nodes, {} dust collapsed",
                jrep.voxel_tps,
                jrep.speedup_x,
                jrep.jit_tps / 20.0,
                jrep.bit_exact,
                jrep.node_count,
                jrep.collapsed_dust
            ),
        );
    }

    // 6. Parallel Trials (128x xor_gate x 40 GT)
    if matches_filter("parallel_trials_128") {
        let xor = get_template("xor_gate").unwrap();
        let mut trials = Vec::with_capacity(128);
        for i in 0..128u64 {
            let a = (i & 1) as u8;
            let b = ((i >> 1) & 1) as u8;
            let mut actions = BTreeMap::new();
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
                world_seed: None,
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
        push_metric(
            &mut metrics,
            "parallel_trials_128",
            "trials",
            tr.elapsed_ms,
            "ms",
            tr.elapsed_ms,
            format!("{}/{} passed ({} threads)", tr.passed, tr.total, tr.threads_used),
        );
    }

    // 7. Storage Tech Voxel Sim (impulsesv_item_sorter)
    if matches_filter("storage_voxel_sim") {
        let sorter = get_template("impulsesv_item_sorter").unwrap();
        let ticks = if quick { 5_000 } else { 20_000 };
        let mut s_sim = Simulator::from_circuit(&sorter);
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        s_sim.step_ticks(ticks);
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        push_metric(
            &mut metrics,
            "storage_voxel_sim",
            "physics",
            ticks as f64 / dt,
            "TPS",
            dt * 1000.0,
            format!("impulsesv_item_sorter ({} GT)", ticks),
        );
    }

    // 8. Farm & Mob Physics Voxel Sim (beehive_froglight_smelter)
    if matches_filter("farm_mob_physics_sim") {
        let bee = get_template("beehive_froglight_smelter").unwrap();
        let ticks = if quick { 2_500 } else { 10_000 };
        let mut b_sim = Simulator::from_circuit(&bee);
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        b_sim.step_ticks(ticks);
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        push_metric(
            &mut metrics,
            "farm_mob_physics_sim",
            "physics",
            ticks as f64 / dt,
            "TPS",
            dt * 1000.0,
            format!("beehive_froglight_smelter ({} GT)", ticks),
        );
    }

    // 9. World-Logic 3D Light + Spawn BFS (creeper_trapdoor_farm)
    if matches_filter("world_logic_creeper_379") {
        let creeper = get_template("creeper_trapdoor_farm").unwrap();
        let env = creeper.effective_environment();
        let n_w = if quick { 100 } else { 500 };
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        for _ in 0..n_w {
            let rep = crate::world_logic::analyze_world_logic(&creeper, MinecraftVersion::Java1_21_4, &env);
            assert!(rep.creeper_only_cells > 0);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        let ms_per_run = (dt * 1000.0) / n_w as f64;
        push_metric(
            &mut metrics,
            "world_logic_creeper_379",
            "world",
            ms_per_run,
            "ms/run",
            dt * 1000.0,
            format!("{} runs ({:.0} scans/sec)", n_w, n_w as f64 / dt),
        );
    }

    // 10. Slimestone 2-Way Auto-Bounce Flying Machine (full round-trip cycles)
    if matches_filter("slimestone_2way_flying") {
        let fm = get_template("flying_machine_2way").unwrap();
        let cycles = if quick { 20 } else { 100 };
        let ticks_per = 160u64;
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        for _ in 0..cycles {
            let mut s = Simulator::from_circuit_version(&fm, MinecraftVersion::Java1_21_4);
            let _ = s.set_input("LAUNCH", 1);
            s.step_ticks(ticks_per);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        let total_gt = cycles * ticks_per;
        push_metric(
            &mut metrics,
            "slimestone_2way_flying",
            "slimestone",
            total_gt as f64 / dt,
            "TPS",
            dt * 1000.0,
            format!("{} full East+West auto-bounce round-trips ({} GT)", cycles, total_gt),
        );
    }

    // 11. Carpet Mod Movable Block Entity Flying Machine (Chest + Smelting Furnace + QC Dispenser)
    if matches_filter("carpet_mbe_flying") {
        let mbe = get_template("slimestone_mbe_flying_machine").unwrap();
        let cycles = if quick { 20 } else { 100 };
        let ticks_per = 100u64;
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        for _ in 0..cycles {
            let mut s = Simulator::from_circuit_version(&mbe, MinecraftVersion::Java1_21_4);
            s.step_ticks(10);
            let _ = s.set_input("LAUNCH", 1);
            s.step_ticks(ticks_per - 10);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        let total_gt = cycles * ticks_per;
        push_metric(
            &mut metrics,
            "carpet_mbe_flying",
            "slimestone",
            total_gt as f64 / dt,
            "TPS",
            dt * 1000.0,
            format!("{} flights carrying Chest+Furnace+QC Dispenser ({} GT)", cycles, total_gt),
        );
    }

    // 12. Complex QC Dustless Tree Farm (UTF: QC Bonemeal + Sapling->Tree + 4-High QC Piston Wall + Leaf Crusher)
    if matches_filter("qc_tree_farm_utf") {
        let tf = get_template("qc_tree_farm_utf").unwrap();
        let cycles = if quick { 20 } else { 100 };
        let ticks_per = 60u64;
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        for _ in 0..cycles {
            let mut s = Simulator::from_circuit_version(&tf, MinecraftVersion::Java1_21_4);
            let _ = s.set_input("BONEMEAL", 1);
            s.step_ticks(8);
            let _ = s.set_input("BONEMEAL", 0);
            s.step_ticks(8);
            let _ = s.set_input("BONEMEAL", 1);
            s.step_ticks(8);
            let _ = s.set_input("BONEMEAL", 0);
            s.step_ticks(ticks_per - 24);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        let total_gt = cycles * ticks_per;
        push_metric(
            &mut metrics,
            "qc_tree_farm_utf",
            "slimestone",
            total_gt as f64 / dt,
            "TPS",
            dt * 1000.0,
            format!("{} full tree grow+QC harvest+leaf crush cycles ({} GT)", cycles, total_gt),
        );
    }

    // 13. 0-Tick Rail Update-Order Generator (Left-vs-Right sub-tick propagation waves)
    if matches_filter("zero_tick_update_order") {
        let zt = get_template("zero_tick_update_order").unwrap();
        let cycles = if quick { 40 } else { 200 };
        let ticks_per = 24u64;
        #[cfg(not(target_arch = "wasm32"))]
        let t0 = now();
        for _ in 0..cycles {
            let mut s = Simulator::from_circuit_version(&zt, MinecraftVersion::Java1_21_4);
            let _ = s.set_input("LEFT_A", 1);
            s.step_ticks(ticks_per);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let dt = t0.elapsed().as_secs_f64().max(1e-9);
        #[cfg(target_arch = "wasm32")]
        let dt = 1e-6;
        let total_gt = cycles * ticks_per;
        push_metric(
            &mut metrics,
            "zero_tick_update_order",
            "slimestone",
            total_gt as f64 / dt,
            "TPS",
            dt * 1000.0,
            format!("{} sub-tick rail-wave 0-tick cycles ({} GT)", cycles, total_gt),
        );
    }

    let mut root = Json::obj();
    root.insert("engine", Json::Str("rsforge".into()));
    root.insert("version", Json::Str("0.3.0".into()));
    root.insert("quick", Json::Bool(quick));
    if let Some(f) = filter {
        root.insert("filter", Json::Str(f.into()));
    }
    root.insert("metrics", Json::Arr(metrics));
    root
}

fn opt_num(v: Option<u32>) -> Json {
    v.map_or(Json::Null, |n| Json::Num(n as f64))
}

fn opt_str(v: Option<&str>) -> Json {
    v.map_or(Json::Null, |s| Json::Str(s.into()))
}

fn enchants_to_json(list: &[(String, u8)]) -> Json {
    Json::Arr(
        list.iter()
            .map(|(id, level)| {
                let mut o = Json::obj();
                o.insert("id", Json::Str(id.clone()));
                o.insert("level", Json::Num(*level as f64));
                o
            })
            .collect(),
    )
}

/// `{item, count?, durability? (remaining), max_durability?, enchants?, repair_cost?, name?}`
fn work_item_from_json(j: &Json) -> Result<WorkItem, String> {
    let uint = |key: &str| j.get(key).and_then(Json::as_u64).map(|v| v.min(u32::MAX as u64) as u32);
    let mut w = WorkItem::new(j.get("item").and_then(Json::as_str).ok_or("anvil/grindstone input needs 'item'")?);
    w.count = uint("count").unwrap_or(1).clamp(1, 64);
    if let Some(max) = uint("max_durability") {
        w.max_durability = max;
    }
    if let Some(left) = uint("durability") {
        w.damage = w.max_durability.saturating_sub(left);
    }
    w.repair_cost = uint("repair_cost").unwrap_or(0);
    w.name = j.get("name").and_then(Json::as_str).filter(|n| !n.is_empty()).map(str::to_string);
    if let Some(Json::Arr(list)) = j.get("enchants") {
        for e in list {
            let id = e.get("id").and_then(Json::as_str).ok_or("enchantment needs 'id'")?;
            let id = id.strip_prefix("minecraft:").unwrap_or(id).to_ascii_lowercase();
            if !is_enchantment(&id) {
                return Err(format!("Unknown enchantment '{}'", id));
            }
            w.enchants.push((id, e.get("level").and_then(Json::as_u64).unwrap_or(1).clamp(1, 255) as u8));
        }
    }
    Ok(w)
}

fn opt_work_item(j: Option<&Json>) -> Result<Option<WorkItem>, String> {
    match j {
        None | Some(Json::Null) => Ok(None),
        Some(j) => work_item_from_json(j).map(Some),
    }
}

fn note_play_to_json(play: &NotePlay) -> Json {
    let mut o = Json::obj();
    o.insert("gt", Json::Num(play.gt as f64));
    o.insert("pos", pos_to_json(play.pos));
    o.insert("instrument", Json::Str(play.instrument.into()));
    o.insert("note", Json::Num(play.note as f64));
    o.insert("is_mob_head", Json::Bool(play.is_mob_head));
    o
}

/// Raid flag, ringing bells and the last note, shared by full states and deltas.
fn insert_interaction_state(o: &mut Json, sim: &Simulator) {
    o.insert("raid_active", Json::Bool(sim.environment.raid_active));
    o.insert("trader_spawning", Json::Bool(sim.environment.trader_spawning));
    let effects = sim
        .active_effects
        .iter()
        .map(|e| {
            let mut eo = Json::obj();
            eo.insert("kind", Json::Str(e.kind.clone()));
            eo.insert("amplifier", Json::Num(e.amplifier as f64));
            eo.insert("ticks_left", Json::Num(e.ticks_left as f64));
            eo
        })
        .collect();
    o.insert("active_effects", Json::Arr(effects));
    let villages = sim.bedrock_village_reports();
    if !villages.is_empty() {
        o.insert("villages", Json::Arr(villages.iter().map(|v| v.to_json()).collect()));
    }
    o.insert("last_note_played", sim.last_note_played.as_ref().map_or(Json::Null, note_play_to_json));
    let bells = sim
        .bell_states
        .iter()
        .map(|b| {
            let mut bo = Json::obj();
            bo.insert("pos", pos_to_json(b.pos));
            bo.insert("shake_ticks", Json::Num(b.ticks as f64));
            bo.insert("resonating", Json::Bool(b.resonating));
            bo.insert("resonation_ticks", Json::Num(b.resonation_ticks as f64));
            bo
        })
        .collect();
    o.insert("active_bells", Json::Arr(bells));
}

fn timeline_state_to_json(tl: &Timeline) -> Json {
    let mut o = Json::obj();
    o.insert("gt", Json::Num(tl.current_gt as f64));
    o.insert("max_gt", Json::Num(tl.max_gt as f64));
    o.insert("active_branch", Json::Num(tl.active_branch as f64));
    o.insert("keyframe_count", Json::Num(tl.keyframes.len() as f64));
    o.insert("version", Json::Str(tl.version.as_str().into()));
    o.insert("quiescent", Json::Bool(tl.sim.is_quiescent()));
    o.insert("burnout_count", Json::Num(tl.sim.burnout_count as f64));
    o.insert("items_lost", Json::Num(tl.sim.items_lost as f64));
    o.insert("pending_ticks", Json::Num(tl.sim.pending_tick_count() as f64));
    o.insert("subtick_stage", Json::Str(tl.sim.subtick_stage.as_str().into()));
    o.insert("subtick_pending_tiles", Json::Num(tl.sim.pending_subtick_tiles.len() as f64));
    o.insert("subtick_pending_events", Json::Num(tl.sim.block_events.len() as f64));
    o.insert("movable_block_entities", Json::Bool(tl.sim.rules.movable_tile_entities));
    o.insert("bedrock_seed", Json::Num(tl.bedrock_seed as f64));
    o.insert("world_seed", Json::Num(tl.world_seed.unwrap_or(0) as f64));
    o.insert("dragon_respawns", Json::Num(tl.sim.dragon_respawns as f64));
    o.insert("player_mending_damage", Json::Num(tl.sim.player_mending_damage as f64));
    o.insert("player_xp_collected", Json::Num(tl.sim.player_xp_collected as f64));
    o.insert("player_regeneration_ticks", Json::Num(tl.sim.player_regeneration_ticks as f64));
    o.insert("player_mining_fatigue_ticks", Json::Num(tl.sim.player_mining_fatigue_ticks as f64));
    o.insert("biome", Json::Str(tl.sim.environment.biome.as_str().into()));
    o.insert("moon_phase", Json::Num(tl.sim.environment.moon_phase as f64));
    o.insert("witch_hut", Json::Bool(tl.sim.environment.witch_hut));
    o.insert("pillager_outpost", Json::Bool(tl.sim.environment.pillager_outpost));
    insert_interaction_state(&mut o, &tl.sim);
    o.insert(
        "end_portal_transfers",
        Json::Arr(
            tl.sim
                .end_portal_transfers
                .iter()
                .map(|(p, k)| {
                    let mut eo = Json::obj();
                    eo.insert("pos", pos_to_json(*p));
                    eo.insert("entity_kind", Json::Str(k.clone()));
                    eo
                })
                .collect(),
        ),
    );
    o.insert("outputs", map_u8_to_json(&tl.sim.read_outputs()));

    let mut blocks = Vec::with_capacity(tl.sim.blocks.len());
    for (&pos, blk) in &tl.sim.blocks {
        let mut b = block_to_json(blk);
        b.insert("pos", pos_to_json(pos));
        if !tl.sim.waterlogged.is_empty() && tl.sim.waterlogged.contains(&pos) && !blk.is_waterlogged() {
            b.insert("waterlogged", Json::Bool(true));
        }
        blocks.push(b);
    }
    o.insert("blocks", Json::Arr(blocks));
    o.insert(
        "entities",
        Json::Arr(
            tl.sim
                .entities
                .iter()
                .map(|e| entity_to_json_with_meta(e, tl.sim.entity_meta.get(&e.id)))
                .collect(),
        ),
    );
    let invs: Vec<Json> = tl
        .sim
        .inventories
        .iter()
        .map(|(&pos, inv)| {
            let mut io = inventory_to_json(inv);
            io.insert("pos", pos_to_json(pos));
            io
        })
        .collect();
    o.insert("inventories", Json::Arr(invs));
    o.insert(
        "branches",
        Json::Arr(
            tl.branches
                .iter()
                .map(|b| {
                    let mut bo = Json::obj();
                    bo.insert("id", Json::Num(b.id as f64));
                    bo.insert("name", Json::Str(b.name.clone()));
                    bo.insert("forked_from", Json::Num(b.forked_from_branch as f64));
                    bo.insert("forked_at_gt", Json::Num(b.forked_at_gt as f64));
                    bo.insert("max_gt", Json::Num(b.max_gt as f64));
                    bo
                })
                .collect(),
        ),
    );
    o.insert(
        "edit_ticks",
        Json::Arr(tl.input_log.keys().map(|&k| Json::Num(k as f64)).collect()),
    );
    o
}

fn subtick_to_json(ev: &SubTickEvent) -> Json {
    let mut o = Json::obj();
    o.insert("gt", Json::Num(ev.gt as f64));
    o.insert("subtick", Json::Num(ev.subtick as f64));
    o.insert("phase", Json::Num(ev.phase as f64));
    o.insert("pos", pos_to_json(ev.pos));
    o.insert("kind", Json::Str(ev.kind.clone()));
    o.insert("detail", Json::Str(ev.detail.clone()));
    o.insert("causes", Json::Arr(ev.causes.iter().map(|&p| pos_to_json(p)).collect()));
    o
}

fn causal_trace_to_json(tr: &CausalTrace) -> Json {
    let mut o = Json::obj();
    o.insert("target_gt", Json::Num(tr.target_gt as f64));
    o.insert("target_pos", pos_to_json(tr.target_pos));
    o.insert("events", Json::Arr(tr.events.iter().map(subtick_to_json).collect()));
    o.insert(
        "edges",
        Json::Arr(
            tr.edges
                .iter()
                .map(|e| {
                    let mut eo = Json::obj();
                    eo.insert("from_gt", Json::Num(e.from_gt as f64));
                    eo.insert("from_pos", pos_to_json(e.from_pos));
                    eo.insert("to_gt", Json::Num(e.to_gt as f64));
                    eo.insert("to_pos", pos_to_json(e.to_pos));
                    eo.insert("kind", Json::Str(e.kind.clone()));
                    eo.insert("detail", Json::Str(e.detail.clone()));
                    eo
                })
                .collect(),
        ),
    );
    o.insert(
        "root_causes",
        Json::Arr(
            tr.root_causes
                .iter()
                .map(|(gt, pos, desc)| {
                    let mut ro = Json::obj();
                    ro.insert("gt", Json::Num(*gt as f64));
                    ro.insert("pos", pos_to_json(*pos));
                    ro.insert("detail", Json::Str(desc.clone()));
                    ro
                })
                .collect(),
        ),
    );
    o
}

fn parse_timeline_action(j: &Json) -> Result<TimelineAction, String> {
    let kind = j.get("type").and_then(Json::as_str).unwrap_or("set_input");
    match kind {
        "set_input" | "input" => Ok(TimelineAction::SetInput {
            port: j.get("port").and_then(Json::as_str).ok_or("action missing 'port'")?.into(),
            value: j.get("value").and_then(Json::as_u64).unwrap_or(0) as u8,
        }),
        "set_block" | "block" => {
            let pos = pos_from_json(j.get("pos").ok_or("set_block missing 'pos'")?)?;
            let blk = block_from_json(j.get("block").ok_or("set_block missing 'block'")?)?;
            Ok(TimelineAction::SetBlock { pos, block: blk })
        }
        "trigger_update" | "update" => {
            let pos = pos_from_json(j.get("pos").ok_or("trigger_update missing 'pos'")?)?;
            Ok(TimelineAction::TriggerUpdate { pos })
        }
        "insert_item" => {
            let pos = pos_from_json(j.get("pos").ok_or("insert_item missing 'pos'")?)?;
            let item = j.get("item").and_then(Json::as_str).unwrap_or("diamond").into();
            let count = j.get("count").and_then(Json::as_u64).unwrap_or(1) as u16;
            let max_stack = j.get("max_stack").and_then(Json::as_u64).unwrap_or(0) as u8;
            Ok(TimelineAction::InsertItem {
                pos,
                item,
                count,
                max_stack,
            })
        }
        "spawn_item" => {
            let pos = vec3_from_json(j.get("pos").ok_or("spawn_item missing 'pos'")?)?;
            let vel = j.get("vel").map(vec3_from_json).transpose()?.unwrap_or([0.0, 0.0, 0.0]);
            let item = j.get("item").and_then(Json::as_str).unwrap_or("diamond").into();
            let count = j.get("count").and_then(Json::as_u64).unwrap_or(1) as u16;
            Ok(TimelineAction::SpawnItem { pos, vel, item, count })
        }
        "spawn_entity" => {
            let ent_j = j.get("entity").unwrap_or(j);
            let mut normalized = ent_j.clone();
            if normalized.get("type").and_then(Json::as_str) == Some("spawn_entity") {
                if let Some(et) = j.get("entity_type").or_else(|| j.get("kind")).and_then(Json::as_str) {
                    normalized.insert("type", Json::Str(et.into()));
                }
            }
            let entity = entity_from_json(&normalized, 0)?;
            Ok(TimelineAction::SpawnEntity { entity })
        }
        "set_environment" => {
            let env_j = j.get("environment").unwrap_or(j);
            Ok(TimelineAction::SetEnvironment {
                env: crate::world_logic::env_from_json(env_j),
            })
        }
        other => Err(format!("unknown timeline action '{}'", other)),
    }
}

fn parse_trial_cases(j: &Json) -> Result<Vec<TrialCase>, String> {
    let arr = j.as_arr().ok_or("'trials' must be an array")?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let name = item
            .get("name")
            .and_then(Json::as_str)
            .map(String::from)
            .unwrap_or_else(|| format!("trial_{}", idx + 1));
        let seed = item.get("seed").and_then(Json::as_u64).unwrap_or(0);
        let world_seed = item
            .get("world_seed")
            .and_then(Json::as_u64)
            .filter(|&w| w != 0);
        let total_ticks = item.get("total_ticks").and_then(Json::as_u64).unwrap_or(40);
        let mut actions: BTreeMap<u64, Vec<TimelineAction>> = BTreeMap::new();
        if let Some(acts) = item.get("actions").and_then(Json::as_arr) {
            for a in acts {
                let gt = a.get("gt").or_else(|| a.get("tick")).and_then(Json::as_u64).unwrap_or(0);
                actions.entry(gt).or_default().push(parse_timeline_action(a)?);
            }
        }
        let mut assertions = Vec::new();
        if let Some(as_arr) = item.get("assertions").and_then(Json::as_arr) {
            for a in as_arr {
                let kind = a.get("type").and_then(Json::as_str).ok_or("assertion missing 'type'")?;
                let aname = a.get("name").and_then(Json::as_str).unwrap_or(kind).to_string();
                match kind {
                    "output_equals" => assertions.push(TrialAssertion::OutputEquals {
                        name: aname,
                        port: a.get("port").and_then(Json::as_str).ok_or("missing port")?.into(),
                        expected: a.get("expected").and_then(Json::as_u64).unwrap_or(0) as u8,
                        at_gt: a.get("at_gt").or_else(|| a.get("tick")).and_then(Json::as_u64).unwrap_or(total_ticks),
                    }),
                    "output_never" => assertions.push(TrialAssertion::OutputNever {
                        name: aname,
                        port: a.get("port").and_then(Json::as_str).ok_or("missing port")?.into(),
                        forbidden: a.get("forbidden").and_then(Json::as_u64).unwrap_or(1) as u8,
                    }),
                    "no_burnout" => assertions.push(TrialAssertion::NoBurnout { name: aname }),
                    "no_water_flood" => assertions.push(TrialAssertion::NoWaterFlood { name: aname }),
                    "no_item_loss" => assertions.push(TrialAssertion::NoItemLoss { name: aname }),
                    "container_has_item" => assertions.push(TrialAssertion::ContainerHasItem {
                        name: aname,
                        pos: pos_from_json(a.get("pos").ok_or("missing pos")?)?,
                        item: a.get("item").and_then(Json::as_str).unwrap_or("diamond").into(),
                        min_count: a.get("min_count").and_then(Json::as_u64).unwrap_or(1) as u16,
                        at_gt: a.get("at_gt").or_else(|| a.get("tick")).and_then(Json::as_u64).unwrap_or(total_ticks),
                    }),
                    "container_total" => assertions.push(TrialAssertion::ContainerTotal {
                        name: aname,
                        pos: pos_from_json(a.get("pos").ok_or("missing pos")?)?,
                        min_count: a.get("min_count").and_then(Json::as_u64).unwrap_or(0) as u16,
                        max_count: a.get("max_count").and_then(Json::as_u64).unwrap_or(u16::MAX as u64) as u16,
                        at_gt: a.get("at_gt").or_else(|| a.get("tick")).and_then(Json::as_u64).unwrap_or(total_ticks),
                    }),
                    "block_kind_at" => assertions.push(TrialAssertion::BlockKindAt {
                        name: aname,
                        pos: pos_from_json(a.get("pos").ok_or("missing pos")?)?,
                        expected_kind: a.get("expected_kind").and_then(Json::as_str).ok_or("missing expected_kind")?.into(),
                        at_gt: a.get("at_gt").or_else(|| a.get("tick")).and_then(Json::as_u64).unwrap_or(total_ticks),
                    }),
                    "quiescent_by" => assertions.push(TrialAssertion::QuiescentBy {
                        name: aname,
                        max_gt: a.get("max_gt").and_then(Json::as_u64).unwrap_or(total_ticks),
                    }),
                    "entity_count" => assertions.push(TrialAssertion::EntityCount {
                        name: aname,
                        kind: a.get("kind").and_then(Json::as_str).unwrap_or("any").into(),
                        min_count: a.get("min_count").and_then(Json::as_u64).unwrap_or(0) as usize,
                        max_count: a.get("max_count").and_then(Json::as_u64).unwrap_or(usize::MAX as u64) as usize,
                        at_gt: a.get("at_gt").or_else(|| a.get("tick")).and_then(Json::as_u64).unwrap_or(total_ticks),
                    }),
                    "pearl_teleported" => assertions.push(TrialAssertion::PearlTeleported {
                        name: aname,
                        min_count: a.get("min_count").and_then(Json::as_u64).unwrap_or(1) as usize,
                        at_gt: a.get("at_gt").or_else(|| a.get("tick")).and_then(Json::as_u64).unwrap_or(total_ticks),
                    }),
                    "loaded_chunks_min" => assertions.push(TrialAssertion::LoadedChunksMin {
                        name: aname,
                        min_chunks: a.get("min_chunks").and_then(Json::as_u64).unwrap_or(1) as usize,
                        at_gt: a.get("at_gt").or_else(|| a.get("tick")).and_then(Json::as_u64).unwrap_or(total_ticks),
                    }),
                    other => return Err(format!("unknown trial assertion '{}'", other)),
                }
            }
        }
        out.push(TrialCase {
            name,
            seed,
            world_seed,
            total_ticks,
            actions,
            assertions,
        });
    }
    Ok(out)
}

fn trial_report_to_json(rep: &TrialSuiteReport) -> Json {
    let mut o = Json::obj();
    o.insert("total", Json::Num(rep.total as f64));
    o.insert("passed", Json::Num(rep.passed as f64));
    o.insert("failed", Json::Num(rep.failed as f64));
    o.insert("threads_used", Json::Num(rep.threads_used as f64));
    o.insert("elapsed_ms", Json::Num(rep.elapsed_ms));
    o.insert(
        "outcomes",
        Json::Arr(
            rep.outcomes
                .iter()
                .map(|tr| {
                    let mut to = Json::obj();
                    to.insert("name", Json::Str(tr.name.clone()));
                    to.insert("seed", Json::Num(tr.seed as f64));
                    to.insert("passed", Json::Bool(tr.passed));
                    to.insert(
                        "fail_gt",
                        match tr.fail_gt {
                            Some(g) => Json::Num(g as f64),
                            None => Json::Null,
                        },
                    );
                    to.insert(
                        "failed_assertion",
                        match &tr.failed_assertion {
                            Some(s) => Json::Str(s.clone()),
                            None => Json::Null,
                        },
                    );
                    to.insert("detail", Json::Str(tr.detail.clone()));
                    to.insert("final_outputs", map_u8_to_json(&tr.final_outputs));
                    to.insert("burnout_count", Json::Num(tr.burnout_count as f64));
                    to.insert("items_lost", Json::Num(tr.items_lost as f64));
                    to
                })
                .collect(),
        ),
    );
    o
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
    let initial_state = j.get("initial_state").and_then(Json::as_str).unwrap_or("S0").to_string();
    let settle_ticks = j.get("settle_ticks").and_then(Json::as_u64).unwrap_or(20);
    let initial_inputs = json_to_u8_map(j.get("initial_inputs"));
    let initial_expected_outputs = json_to_u8_map(j.get("initial_expected_outputs"));

    let mut transitions = Vec::new();
    if let Some(arr) = j.get("transitions").and_then(Json::as_arr) {
        for tr in arr {
            let from_state = tr.get("from").and_then(Json::as_str).ok_or("transition missing 'from'")?.to_string();
            let to_state = tr.get("to").and_then(Json::as_str).ok_or("transition missing 'to'")?.to_string();
            let event_name = tr.get("event").and_then(Json::as_str).unwrap_or("step").to_string();
            let expected_outputs = json_to_u8_map(tr.get("expected"));
            let act_j = tr.get("action").ok_or("transition missing 'action'")?;
            let action = match act_j.get("type").and_then(Json::as_str).unwrap_or("set") {
                "pulse" => InputAction::Pulse {
                    port: act_j.get("port").and_then(Json::as_str).ok_or("pulse missing 'port'")?.to_string(),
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
        let name = p.get("name").and_then(Json::as_str).unwrap_or(kind).to_string();
        match kind {
            "always" => out.push(TemporalProp::Always {
                name,
                port: p.get("port").and_then(Json::as_str).ok_or("always missing port")?.into(),
                op: CmpOp::from_str(p.get("op").and_then(Json::as_str).unwrap_or("==")).ok_or("bad op")?,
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
                op: CmpOp::from_str(p.get("op").and_then(Json::as_str).unwrap_or("==")).ok_or("bad op")?,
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
                expected_kind: p.get("expected_kind").and_then(Json::as_str).ok_or("missing expected_kind")?.into(),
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
        if !sim.waterlogged.is_empty() && sim.waterlogged.contains(&pos) && !blk.is_waterlogged() {
            b.insert("waterlogged", Json::Bool(true));
        }
        blocks.push(b);
    }
    o.insert("blocks", Json::Arr(blocks));
    if !sim.entities.is_empty() {
        o.insert(
            "entities",
            Json::Arr(
                sim.entities
                    .iter()
                    .map(|e| entity_to_json_with_meta(e, sim.entity_meta.get(&e.id)))
                    .collect(),
            ),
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
                expected_kind: a.get("expected_kind").and_then(Json::as_str).ok_or("missing expected_kind")?.into(),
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
        SimEvent::PistonRetract { gt, pos, pulled, spit } => {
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
        SimEvent::Explosion { gt, pos, blocks_destroyed, entities_pushed } => {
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
        SimEvent::CrafterCraft { gt, pos, item, count } => {
            o.insert("type", Json::Str("crafter_craft".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
            o.insert("item", Json::Str(item.clone()));
            o.insert("count", Json::Num(*count as f64));
        }
        SimEvent::NoteBlockPlay(play) => {
            o = note_play_to_json(play);
            o.insert("type", Json::Str("note_block_play".into()));
        }
        SimEvent::BellResonate { gt, pos, raiders_revealed } => {
            o.insert("type", Json::Str("bell_resonate".into()));
            o.insert("gt", Json::Num(*gt as f64));
            o.insert("pos", pos_to_json(*pos));
            o.insert("raiders_revealed", Json::Num(*raiders_revealed as f64));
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
                        Json::Arr(c.trace.iter().map(|(t, m)| trace_point_to_json(*t, m)).collect()),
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

fn decompile_report_to_json(rep: &DecompileReport) -> Json {
    let mut o = Json::obj();
    o.insert("name", Json::Str(rep.name.clone()));
    o.insert("kind", Json::Str(rep.kind.clone()));
    o.insert("kind_label", Json::Str(rep.kind_label.clone()));
    o.insert("headline", Json::Str(rep.headline.clone()));
    o.insert("version", Json::Str(rep.version.clone()));
    o.insert("block_count", Json::Num(rep.block_count as f64));
    o.insert("redstone_count", Json::Num(rep.redstone_count as f64));
    o.insert("latency_gt", Json::Num(rep.latency_gt as f64));
    o.insert(
        "period_gt",
        match rep.period_gt {
            Some(p) => Json::Num(p as f64),
            None => Json::Null,
        },
    );
    o.insert(
        "inputs",
        Json::Arr(
            rep.inputs
                .iter()
                .map(|(nm, pos, kind)| {
                    let mut po = Json::obj();
                    po.insert("name", Json::Str(nm.clone()));
                    po.insert("pos", pos_to_json(*pos));
                    po.insert("kind", Json::Str(kind.clone()));
                    po
                })
                .collect(),
        ),
    );
    o.insert(
        "outputs",
        Json::Arr(
            rep.outputs
                .iter()
                .map(|(nm, pos, kind)| {
                    let mut po = Json::obj();
                    po.insert("name", Json::Str(nm.clone()));
                    po.insert("pos", pos_to_json(*pos));
                    po.insert("kind", Json::Str(kind.clone()));
                    po
                })
                .collect(),
        ),
    );
    o.insert(
        "equations",
        Json::Arr(
            rep.equations
                .iter()
                .map(|e| {
                    let mut eo = Json::obj();
                    eo.insert("output", Json::Str(e.output.clone()));
                    eo.insert("plain", Json::Str(e.plain_expr.clone()));
                    eo.insert("python", Json::Str(e.python_expr.clone()));
                    eo.insert("javascript", Json::Str(e.js_expr.clone()));
                    eo.insert("verilog", Json::Str(e.verilog_expr.clone()));
                    eo.insert("latency_gt", Json::Num(e.latency_gt as f64));
                    eo.insert("analog", Json::Bool(e.analog));
                    eo
                })
                .collect(),
        ),
    );
    o.insert(
        "notes",
        Json::Arr(rep.notes.iter().map(|n| Json::Str(n.clone())).collect()),
    );
    o.insert(
        "signal_steps",
        Json::Arr(
            rep.signal_steps
                .iter()
                .map(|s| {
                    let mut so = Json::obj();
                    so.insert("label", Json::Str(s.label.clone()));
                    so.insert("kind", Json::Str(s.kind.clone()));
                    so.insert("pos", pos_to_json(s.pos));
                    so.insert("delay_gt", Json::Num(s.delay_gt as f64));
                    so.insert("detail", Json::Str(s.detail.clone()));
                    so
                })
                .collect(),
        ),
    );
    let mut code = Json::obj();
    code.insert("pseudocode", Json::Str(rep.pseudocode.clone()));
    code.insert("python", Json::Str(rep.python.clone()));
    code.insert("javascript", Json::Str(rep.javascript.clone()));
    code.insert("verilog", Json::Str(rep.verilog.clone()));
    code.insert("dsl", Json::Str(rep.dsl.clone()));
    o.insert("code", code);
    o
}

/// Auto-size default settle budget so deep repeater/diode pipelines (e.g., 32-stage CPU pipeline)
/// always settle cleanly when callers omit an explicit `settle_ticks`.
fn default_settle_ticks(c: &Circuit) -> u64 {
    let diode_budget: u64 = c
        .blocks
        .values()
        .map(|b| match b {
            Block::Repeater { delay, .. } => (*delay as u64).clamp(1, 4) * 2,
            Block::Comparator { .. } | Block::Torch { .. } | Block::Observer { .. } => 2,
            _ => 0,
        })
        .sum();
    (diode_budget + 12).clamp(24, 160)
}
