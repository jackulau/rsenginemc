use std::collections::{BTreeMap, HashSet, VecDeque};

use crate::sim::{Simulator, SubTickEvent, SubTickStage, SubTickStepOutcome};
use crate::types::{Block, Circuit, Entity, Pos};
use crate::versions::MinecraftVersion;
use crate::world_logic::WorldEnvironment;

/// Deterministic timeline mutation recorded at a specific game tick (`gt`).
#[derive(Debug, Clone, PartialEq)]
pub enum TimelineAction {
    SetInput { port: String, value: u8 },
    SetBlock { pos: Pos, block: Block },
    TriggerUpdate { pos: Pos },
    InsertItem { pos: Pos, item: String, count: u16, max_stack: u8 },
    SpawnItem { pos: [f64; 3], vel: [f64; 3], item: String, count: u16 },
    SpawnEntity { entity: Entity },
    SetEnvironment { env: WorldEnvironment },
}

/// Saved branch created whenever a user rewinds to an earlier tick and edits the past!
#[derive(Debug, Clone)]
pub struct TimelineBranch {
    pub id: usize,
    pub name: String,
    pub forked_from_branch: usize,
    pub forked_at_gt: u64,
    pub max_gt: u64,
    pub input_log: BTreeMap<u64, Vec<TimelineAction>>,
}

/// Directed causal edge in the 3D "Why Did This Fire?" backtrace graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CausalEdge {
    pub from_gt: u64,
    pub from_pos: Pos,
    pub to_gt: u64,
    pub to_pos: Pos,
    pub kind: String,
    pub detail: String,
}

/// Result of tracing backward from `(target_gt, target_pos)`.
#[derive(Debug, Clone)]
pub struct CausalTrace {
    pub target_gt: u64,
    pub target_pos: Pos,
    pub events: Vec<SubTickEvent>,
    pub edges: Vec<CausalEdge>,
    pub root_causes: Vec<(u64, Pos, String)>,
}

/// Sparse-keyframe deterministic Time-Travel Debugging & Branching Engine.
///
/// Keyframes are stored every `keyframe_interval` ticks (default 16 GT). Any `seek(gt)`
/// clones the nearest keyframe `<= gt` and deterministically replays `input_log` forward,
/// achieving instant O(1)-amortized scrubbing backward or forward across arbitrarily long
/// timelines with tiny memory usage — plus git-style branching when editing the past!
#[derive(Debug, Clone)]
pub struct Timeline {
    pub initial_circuit: Circuit,
    pub version: MinecraftVersion,
    pub bedrock_seed: u64,
    pub world_seed: Option<u64>,
    pub keyframe_interval: u64,
    pub keyframes: BTreeMap<u64, std::sync::Arc<Simulator>>,
    last_idle_kf: Option<std::sync::Arc<Simulator>>,
    pub input_log: BTreeMap<u64, Vec<TimelineAction>>,
    pub branches: Vec<TimelineBranch>,
    pub active_branch: usize,
    pub current_gt: u64,
    pub max_gt: u64,
    pub sim: Simulator,
}

impl Timeline {
    pub fn new(circuit: Circuit, version: MinecraftVersion, keyframe_interval: u64) -> Self {
        let interval = keyframe_interval.max(1);
        let sim = Simulator::from_circuit_version(&circuit, version).with_events(true);
        let mut keyframes = BTreeMap::new();
        keyframes.insert(0, std::sync::Arc::new(sim.clone()));
        let main_branch = TimelineBranch {
            id: 0,
            name: "main".into(),
            forked_from_branch: 0,
            forked_at_gt: 0,
            max_gt: 0,
            input_log: BTreeMap::new(),
        };
        Self {
            initial_circuit: circuit,
            version,
            bedrock_seed: 0,
            world_seed: None,
            keyframe_interval: interval,
            keyframes,
            last_idle_kf: None,
            input_log: BTreeMap::new(),
            branches: vec![main_branch],
            active_branch: 0,
            current_gt: 0,
            max_gt: 0,
            sim,
        }
    }

    pub fn with_bedrock_seed(mut self, seed: u64) -> Self {
        self.bedrock_seed = seed;
        self.rebuild_sim_from_seeds();
        self
    }

    pub fn with_world_seed(mut self, seed: u64) -> Self {
        self.world_seed = Some(seed);
        self.rebuild_sim_from_seeds();
        self
    }

    fn rebuild_sim_from_seeds(&mut self) {
        let mut sim = Simulator::from_circuit_version(&self.initial_circuit, self.version)
            .with_events(true)
            .with_bedrock_seed(self.bedrock_seed);
        if let Some(ws) = self.world_seed {
            sim = sim.with_world_seed(ws);
        }
        self.sim = sim;
        self.keyframes.clear();
        self.keyframes.insert(0, std::sync::Arc::new(self.sim.clone()));
        self.last_idle_kf = None;
    }

    fn apply_action(sim: &mut Simulator, action: &TimelineAction) {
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

    /// Apply any GT-0 actions already recorded in `self.input_log[0]` onto `self.sim` and sync branch 0
    /// WITHOUT duplicating them into `self.input_log` (used by `timeline_open`).
    pub fn apply_loaded_actions(&mut self) {
        if let Some(acts0) = self.input_log.get(&0).cloned() {
            for a in &acts0 {
                Self::apply_action(&mut self.sim, a);
            }
        }
        self.sync_active_branch_meta();
    }

    fn sync_active_branch_meta(&mut self) {
        if let Some(br) = self.branches.get_mut(self.active_branch) {
            br.max_gt = self.max_gt;
            br.input_log = self.input_log.clone();
        }
    }

    #[inline]
    fn sync_active_branch_max_gt(&mut self) {
        if let Some(br) = self.branches.get_mut(self.active_branch) {
            br.max_gt = self.max_gt;
        }
    }

    fn store_keyframe_arc(&mut self, gt: u64, kf: std::sync::Arc<Simulator>) {
        if self.keyframes.contains_key(&gt) {
            return;
        }
        self.keyframes.insert(gt, kf);
        // Cap cached keyframes at <= 128 by thinning older intermediate keyframes (always keep 0 and most recent 32)
        if self.keyframes.len() > 128 {
            let keys: Vec<u64> = self.keyframes.keys().copied().collect();
            let protect_after = keys.len().saturating_sub(32);
            let mut removed = 0usize;
            for (idx, &k) in keys.iter().enumerate() {
                if k == 0 || idx >= protect_after {
                    continue;
                }
                if idx % 2 == 1 {
                    self.keyframes.remove(&k);
                    removed += 1;
                    if self.keyframes.len() <= 96 || removed >= 32 {
                        break;
                    }
                }
            }
        }
    }

    fn store_keyframe(&mut self, gt: u64, mut kf: Simulator) {
        if self.keyframes.contains_key(&gt) {
            return;
        }
        kf.record_trace = false;
        kf.trace.clear();
        // Prevent O(T^2) memory growth by stripping historical event logs and transient dirty tracking from cached keyframes!
        kf.events.clear();
        kf.track_dirty = false;
        kf.dirty_orig.clear();
        self.store_keyframe_arc(gt, std::sync::Arc::new(kf));
    }

    /// Advance `n` game ticks from `current_gt`, replaying any scheduled actions at each tick
    /// and caching sparse keyframes every `keyframe_interval` ticks.
    pub fn step(&mut self, n: u64) {
        self.last_idle_kf = None;
        let has_log = !self.input_log.is_empty();
        for _ in 0..n {
            self.sim.step_tick();
            self.current_gt = self.sim.gt;
            if has_log {
                if let Some(acts) = self.input_log.get(&self.current_gt).cloned() {
                    for a in &acts {
                        Self::apply_action(&mut self.sim, a);
                    }
                }
            }
            if self.current_gt > self.max_gt {
                self.max_gt = self.current_gt;
            }
            if self.current_gt % self.keyframe_interval == 0
                && !self.keyframes.contains_key(&self.current_gt)
            {
                let gt = self.current_gt;
                let sim_snap = self.sim.clone_snapshot();
                self.store_keyframe(gt, sim_snap);
            }
        }
        // Keep active sim event log bounded during very long interactive playback sessions
        if self.sim.events.len() > 4096 {
            let excess = self.sim.events.len() - 2048;
            self.sim.events.drain(0..excess);
        }
        self.sync_active_branch_max_gt();
    }

    /// Advance ONE micro sub-tick (Phase 1 single TileTick -> Phase 2 single Piston BlockEvent -> Phase 3 BlockEntity -> Phase 4 Physics)
    /// so Studio / MCP users can inspect mid-tick 0-tick pistons, rail update waves, and B36 MovingPistons live in 3D!
    pub fn step_subtick(&mut self) -> SubTickStepOutcome {
        self.last_idle_kf = None;
        let out = self.sim.step_subtick();
        self.current_gt = self.sim.gt;
        if out.finished_gt {
            if let Some(acts) = self.input_log.get(&self.current_gt).cloned() {
                for a in &acts {
                    Self::apply_action(&mut self.sim, a);
                }
            }
            if self.current_gt > self.max_gt {
                self.max_gt = self.current_gt;
            }
            if self.current_gt % self.keyframe_interval == 0
                && !self.keyframes.contains_key(&self.current_gt)
            {
                let gt = self.current_gt;
                let sim_snap = self.sim.clone_snapshot();
                self.store_keyframe(gt, sim_snap);
            }
            self.sync_active_branch_max_gt();
        } else if self.current_gt > self.max_gt {
            self.max_gt = self.current_gt;
            self.sync_active_branch_max_gt();
        }
        out
    }

    /// Advance `n` game ticks and return ONLY the modified blocks `(changed_blocks, removed_positions)`
    /// so Studio WebGL playback avoids full-scene JSON serialization on every frame!
    pub fn step_delta(&mut self, n: u64) -> (Vec<(Pos, Block)>, Vec<Pos>) {
        if n == 0 {
            return (Vec::new(), Vec::new());
        }
        let has_future_act = !self.input_log.is_empty()
            && self
                .input_log
                .range((self.current_gt + 1)..=(self.current_gt + n))
                .next()
                .is_some();
        if !has_future_act && self.sim.subtick_stage == crate::sim::SubTickStage::Idle && self.sim.is_completely_idle() {
            // O(1) exact quiescent advance + Wave 16 P6 Arc keyframe aliasing (zero redundant Simulator clones!)
            self.sim.gt += n;
            self.current_gt = self.sim.gt;
            if self.current_gt > self.max_gt {
                self.max_gt = self.current_gt;
            }
            if self.current_gt % self.keyframe_interval == 0
                && !self.keyframes.contains_key(&self.current_gt)
            {
                let gt = self.current_gt;
                let arc = if let Some(ref existing) = self.last_idle_kf {
                    std::sync::Arc::clone(existing)
                } else {
                    let mut snap = self.sim.clone_snapshot();
                    snap.record_trace = false;
                    snap.trace.clear();
                    snap.events.clear();
                    snap.track_dirty = false;
                    snap.dirty_orig.clear();
                    let a = std::sync::Arc::new(snap);
                    self.last_idle_kf = Some(std::sync::Arc::clone(&a));
                    a
                };
                self.store_keyframe_arc(gt, arc);
            }
            self.sync_active_branch_max_gt();
            return (Vec::new(), Vec::new());
        }
        self.last_idle_kf = None;
        let prev_wl = if self.sim.waterlogged.is_empty() {
            None
        } else {
            Some(self.sim.waterlogged.clone())
        };
        if !self.sim.dirty_orig.is_empty() {
            self.sim.clear_timeline_dirty_bits();
            self.sim.dirty_orig.clear();
        }
        self.sim.track_dirty = true;
        self.step(n);
        self.sim.track_dirty = false;
        self.sim.clear_timeline_dirty_bits();
        let mut changed = Vec::with_capacity(self.sim.dirty_orig.len());
        let mut removed = Vec::new();
        let need_wl = prev_wl.is_some() || !self.sim.waterlogged.is_empty();
        let mut emitted_changed = if need_wl {
            Some(crate::fast_hash::fast_set())
        } else {
            None
        };
        if !self.sim.dirty_orig.is_empty() {
            for (pos, orig) in self.sim.dirty_orig.drain() {
                match (orig, self.sim.blocks.get(&pos)) {
                    (Some(old_b), Some(new_b)) => {
                        if &old_b != new_b {
                            if let Some(ec) = emitted_changed.as_mut() {
                                ec.insert(pos);
                            }
                            changed.push((pos, new_b.clone()));
                        }
                    }
                    (None, Some(new_b)) => {
                        if let Some(ec) = emitted_changed.as_mut() {
                            ec.insert(pos);
                        }
                        changed.push((pos, new_b.clone()));
                    }
                    (Some(_), None) => {
                        removed.push(pos);
                    }
                    (None, None) => {}
                }
            }
        }
        if need_wl {
            let empty_wl = std::collections::BTreeSet::new();
            let before = prev_wl.as_ref().unwrap_or(&empty_wl);
            let ec = emitted_changed.as_ref().unwrap();
            for &pos in before.symmetric_difference(&self.sim.waterlogged) {
                if !ec.contains(&pos) {
                    if let Some(blk) = self.sim.blocks.get(&pos) {
                        changed.push((pos, blk.clone()));
                    }
                }
            }
        }
        changed.sort_unstable_by_key(|(p, _)| *p);
        removed.sort_unstable();
        (changed, removed)
    }

    /// Deterministically jump backward or forward to `target_gt` with zero drift!
    pub fn seek(&mut self, target_gt: u64) {
        let is_mid_subtick = self.sim.subtick_stage != crate::sim::SubTickStage::Idle;
        if target_gt == self.current_gt && !is_mid_subtick {
            return;
        }
        // Find nearest cached keyframe `<= target_gt`
        let (&kf_gt, kf_sim) = self
            .keyframes
            .range(..=target_gt)
            .next_back()
            .expect("keyframe 0 always exists");

        // If moving forward from a clean GT boundary and current_gt is closer than the best keyframe, just step forward!
        if !is_mid_subtick && target_gt > self.current_gt && self.current_gt >= kf_gt {
            let delta = target_gt - self.current_gt;
            self.step(delta);
            return;
        }

        let mut sim = (**kf_sim).clone();
        sim.gt = kf_gt;
        sim.restore_derived_caches();
        self.last_idle_kf = None;
        if kf_gt == 0 {
            if let Some(acts0) = self.input_log.get(&0) {
                for a in acts0 {
                    Self::apply_action(&mut sim, a);
                }
            }
        }
        let has_log = !self.input_log.is_empty();
        let mut cur = kf_gt;
        while cur < target_gt {
            if sim.is_completely_idle() {
                let next_act = if has_log {
                    self.input_log
                        .range((cur + 1)..=target_gt)
                        .next()
                        .map(|(&gt, _)| gt)
                } else {
                    None
                };
                match next_act {
                    Some(agt) if agt > cur + 1 => {
                        sim.gt = agt - 1;
                    }
                    None => {
                        sim.gt = target_gt;
                        break;
                    }
                    _ => {}
                }
            }
            sim.step_tick();
            cur = sim.gt;
            if has_log {
                if let Some(acts) = self.input_log.get(&cur) {
                    for a in acts {
                        Self::apply_action(&mut sim, a);
                    }
                }
            }
            if cur % self.keyframe_interval == 0 && !self.keyframes.contains_key(&cur) {
                let snap = sim.clone_snapshot();
                self.store_keyframe(cur, snap);
            }
        }
        self.sim = sim;
        self.current_gt = target_gt;
        if target_gt > self.max_gt {
            self.max_gt = target_gt;
        }
        self.sync_active_branch_max_gt();
    }

    /// Inject an input/block edit at `target_gt`.
    /// If `target_gt < max_gt` (editing the past!), automatically forks the active timeline
    /// into a new named branch so the old future stays preserved and switchable!
    pub fn edit_at(&mut self, target_gt: u64, action: TimelineAction) -> usize {
        if target_gt < self.max_gt {
            // Preserve current timeline branch before forking!
            self.sync_active_branch_meta();
            let parent_id = self.active_branch;
            let new_id = self.branches.len();
            // Truncate future inputs > target_gt on the new branch
            let mut forked_log: BTreeMap<u64, Vec<TimelineAction>> = self
                .input_log
                .range(..=target_gt)
                .map(|(&k, v)| (k, v.clone()))
                .collect();
            forked_log.entry(target_gt).or_default().push(action.clone());
            self.branches.push(TimelineBranch {
                id: new_id,
                name: format!("branch-{}@gt{}", new_id, target_gt),
                forked_from_branch: parent_id,
                forked_at_gt: target_gt,
                max_gt: target_gt,
                input_log: forked_log.clone(),
            });
            self.active_branch = new_id;
            self.input_log = forked_log;
            // Drop invalidated keyframes > target_gt (and at target_gt if target_gt > 0)
            let split_at = if target_gt == 0 { 1 } else { target_gt };
            self.keyframes.split_off(&split_at);
            self.last_idle_kf = None;
            self.max_gt = target_gt;
            // Rebuild state at target_gt including the new edit!
            self.replay_exact_to(target_gt);
            self.sync_active_branch_meta();
            return new_id;
        }

        // Editing at current frontier (`target_gt >= max_gt`): seek there and apply live!
        if target_gt > self.current_gt {
            self.seek(target_gt);
        }
        self.input_log.entry(target_gt).or_default().push(action.clone());
        Self::apply_action(&mut self.sim, &action);
        self.last_idle_kf = None;
        // Update keyframe if we happened to land on a keyframe boundary
        if target_gt > 0 && target_gt % self.keyframe_interval == 0 {
            self.keyframes.remove(&target_gt);
            let sim_snap = self.sim.clone();
            self.store_keyframe(target_gt, sim_snap);
        }
        self.sync_active_branch_meta();
        self.active_branch
    }

    /// Switch to another saved timeline branch and seek cleanly to `target_gt`.
    pub fn switch_branch(&mut self, branch_id: usize, target_gt: Option<u64>) -> Result<(), String> {
        if branch_id >= self.branches.len() {
            return Err(format!("unknown branch {}", branch_id));
        }
        self.sync_active_branch_meta();
        let br = self.branches[branch_id].clone();
        self.active_branch = branch_id;
        self.input_log = br.input_log;
        self.max_gt = br.max_gt;
        // Reset keyframes except gt=0 (rebuilt lazily on demand)
        let kf0 = self.keyframes.get(&0).cloned().unwrap_or_else(|| {
            std::sync::Arc::new(
                Simulator::from_circuit_version(&self.initial_circuit, self.version)
                    .with_events(true)
                    .with_bedrock_seed(self.bedrock_seed),
            )
        });
        self.keyframes.clear();
        self.keyframes.insert(0, kf0);
        self.last_idle_kf = None;
        let tgt = target_gt.unwrap_or(self.max_gt).min(self.max_gt);
        self.replay_exact_to(tgt);
        Ok(())
    }

    fn replay_exact_to(&mut self, target_gt: u64) {
        let (&kf_gt, kf_sim) = self
            .keyframes
            .range(..=target_gt)
            .next_back()
            .expect("keyframe 0 exists");
        let mut sim = (**kf_sim).clone();
        sim.gt = kf_gt;
        sim.restore_derived_caches();
        if kf_gt == 0 {
            if let Some(acts0) = self.input_log.get(&0) {
                for a in acts0 {
                    Self::apply_action(&mut sim, a);
                }
            }
        }
        let has_log = !self.input_log.is_empty();
        let mut cur = kf_gt;
        while cur < target_gt {
            if sim.is_completely_idle() {
                let next_act = if has_log {
                    self.input_log
                        .range((cur + 1)..=target_gt)
                        .next()
                        .map(|(&gt, _)| gt)
                } else {
                    None
                };
                match next_act {
                    Some(agt) if agt > cur + 1 => {
                        sim.gt = agt - 1;
                    }
                    None => {
                        sim.gt = target_gt;
                        break;
                    }
                    _ => {}
                }
            }
            sim.step_tick();
            cur = sim.gt;
            if has_log {
                if let Some(acts) = self.input_log.get(&cur) {
                    for a in acts {
                        Self::apply_action(&mut sim, a);
                    }
                }
            }
            if cur % self.keyframe_interval == 0 && !self.keyframes.contains_key(&cur) {
                let snap = sim.clone_snapshot();
                self.store_keyframe(cur, snap);
            }
        }
        self.sim = sim;
        self.current_gt = target_gt;
    }

    /// Replay a short window ending at `target_gt` with full `SubTickEvent` recording enabled!
    pub fn record_trace_window(&self, start_gt: u64, end_gt: u64) -> Vec<SubTickEvent> {
        let start = start_gt.min(end_gt);
        let (&kf_gt, kf_sim) = self
            .keyframes
            .range(..=start)
            .next_back()
            .expect("keyframe 0 exists");
        let mut sim = (**kf_sim).clone();
        sim.gt = kf_gt;
        sim.restore_derived_caches();
        sim.record_trace = false;
        sim.trace.clear();
        if kf_gt == 0 {
            if start == 0 {
                sim.record_trace = true;
            }
            if let Some(acts0) = self.input_log.get(&0) {
                for a in acts0 {
                    Self::apply_action(&mut sim, a);
                }
            }
        }
        let mut cur = kf_gt;
        while cur < end_gt {
            let next_gt = cur + 1;
            if next_gt >= start {
                sim.record_trace = true;
            }
            sim.step_tick();
            cur = sim.gt;
            if let Some(acts) = self.input_log.get(&cur) {
                for a in acts {
                    Self::apply_action(&mut sim, a);
                }
            }
        }
        std::mem::take(&mut sim.trace)
            .into_iter()
            .filter(|ev| ev.gt >= start && ev.gt <= end_gt)
            .collect()
    }

    /// Return all sub-tick micro-events that occurred during exact tick `target_gt`.
    /// When currently paused mid-tick via `step_subtick()`, returns the live partial trace for `current_gt`!
    pub fn subticks_at(&self, target_gt: u64) -> Vec<SubTickEvent> {
        if target_gt == self.current_gt
            && self.sim.subtick_stage != SubTickStage::Idle
            && self.sim.record_trace
        {
            return self
                .sim
                .trace
                .iter()
                .filter(|ev| ev.gt == target_gt)
                .cloned()
                .collect();
        }
        self.record_trace_window(target_gt, target_gt)
    }

    /// "Why did block `target_pos` change at `target_gt`?"
    /// Walks backward through the recorded sub-tick causal DAG over `[target_gt - window ..= target_gt]`
    /// and returns every upstream block/tick edge & root input cause!
    pub fn causal_backtrace(
        &self,
        target_gt: u64,
        target_pos: Pos,
        window_gt: u64,
        max_depth: usize,
    ) -> CausalTrace {
        let start_gt = target_gt.saturating_sub(window_gt.max(8));
        let trace = self.record_trace_window(start_gt, target_gt);

        // Index trace events by Pos (sorted chronologically)
        let mut by_pos: BTreeMap<Pos, Vec<usize>> = BTreeMap::new();
        for (i, ev) in trace.iter().enumerate() {
            by_pos.entry(ev.pos).or_default().push(i);
        }

        // Seed BFS with the most recent event(s) at `target_pos` at or before `target_gt`
        let mut visited_idx: HashSet<usize> = HashSet::new();
        let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
        if let Some(idxs) = by_pos.get(&target_pos) {
            if let Some(&last_idx) = idxs.iter().rev().find(|&&i| trace[i].gt <= target_gt) {
                visited_idx.insert(last_idx);
                queue.push_back((last_idx, 0));
            }
        }

        let mut collected_events: Vec<SubTickEvent> = Vec::new();
        let mut edges: Vec<CausalEdge> = Vec::new();
        let mut root_causes: Vec<(u64, Pos, String)> = Vec::new();

        while let Some((ev_idx, depth)) = queue.pop_front() {
            let ev = trace[ev_idx].clone();
            collected_events.push(ev.clone());

            if ev.causes.is_empty() || depth >= max_depth {
                if ev.causes.is_empty() {
                    root_causes.push((ev.gt, ev.pos, format!("{}: {}", ev.kind, ev.detail)));
                }
                continue;
            }

            let mut found_upstream = false;
            for &cpos in &ev.causes {
                // Find the most recent event at `cpos` strictly before `ev` (earlier gt or earlier subtick)
                let upstream = by_pos.get(&cpos).and_then(|idxs| {
                    idxs.iter()
                        .rev()
                        .copied()
                        .find(|&j| {
                            j != ev_idx
                                && (trace[j].gt < ev.gt
                                    || (trace[j].gt == ev.gt && trace[j].subtick < ev.subtick))
                        })
                });
                if let Some(u_idx) = upstream {
                    found_upstream = true;
                    let u_ev = &trace[u_idx];
                    edges.push(CausalEdge {
                        from_gt: u_ev.gt,
                        from_pos: u_ev.pos,
                        to_gt: ev.gt,
                        to_pos: ev.pos,
                        kind: ev.kind.clone(),
                        detail: ev.detail.clone(),
                    });
                    if visited_idx.insert(u_idx) {
                        queue.push_back((u_idx, depth + 1));
                    }
                } else if cpos != ev.pos {
                    // Static or direct neighbor cause with no prior event in window
                    edges.push(CausalEdge {
                        from_gt: ev.gt,
                        from_pos: cpos,
                        to_gt: ev.gt,
                        to_pos: ev.pos,
                        kind: ev.kind.clone(),
                        detail: ev.detail.clone(),
                    });
                }
            }
            if !found_upstream {
                root_causes.push((ev.gt, ev.pos, format!("{}: {}", ev.kind, ev.detail)));
            }
        }

        collected_events.sort_by_key(|e| (e.gt, e.subtick));
        CausalTrace {
            target_gt,
            target_pos,
            events: collected_events,
            edges,
            root_causes,
        }
    }
}
