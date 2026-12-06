use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::mechanics::*;
use crate::physics::*;
use crate::types::*;
use crate::versions::{MinecraftVersion, VersionRules};

/// Scheduled tile tick types matching Minecraft Java & Bedrock Editions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TickKind {
    Repeater,
    Comparator,
    Torch,
    TorchBurnoutRecover,
    ObserverOn,
    ObserverOff,
    LampOff,
    ButtonRelease,
    DropperFire,
    DispenserFire,
    SculkOff,
    SculkCooldownEnd,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledTick {
    pub trigger_gt: u64,
    pub priority: i8,
    pub seq: u64,
    pub pos: Pos,
    pub kind: TickKind,
}

impl Ord for ScheduledTick {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .trigger_gt
            .cmp(&self.trigger_gt)
            .then_with(|| other.priority.cmp(&self.priority))
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

impl PartialOrd for ScheduledTick {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockEvent {
    PistonExtend(Pos),
    PistonRetract(Pos),
}

#[derive(Debug, Clone, PartialEq)]
pub enum SimEvent {
    TorchBurnout { gt: u64, pos: Pos },
    PistonExtend { gt: u64, pos: Pos, moved: usize },
    PistonRetract { gt: u64, pos: Pos, pulled: usize, spit: bool },
    PistonBlocked { gt: u64, pos: Pos },
    ObserverPulse { gt: u64, pos: Pos },
    CopperBulbToggle { gt: u64, pos: Pos, lit: bool },
    DropperTransfer { gt: u64, from: Pos, to: Pos },
    HopperTransfer { gt: u64, from: Pos, to: Pos },
    TntIgnited { gt: u64, pos: Pos },
    Explosion { gt: u64, pos: [f64; 3], blocks_destroyed: usize, entities_pushed: usize },
    WaterFlood { gt: u64, pos: Pos, destroyed: String },
    SculkTriggered { gt: u64, pos: Pos, freq: u8 },
}

/// Multi-Version Minecraft Redstone + 3D Physics, Fluids, Entities, TNT & Sculk Simulator!
#[derive(Debug, Clone)]
pub struct Simulator {
    pub gt: u64,
    pub version: MinecraftVersion,
    pub rules: VersionRules,
    pub world_time: u64,
    pub blocks: BTreeMap<Pos, Block>,
    pub entities: Vec<Entity>,
    pub next_entity_id: u32,
    pub fluid_bounds: Bounds,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    pub tick_queue: BinaryHeap<ScheduledTick>,
    pub pending_ticks: HashSet<(Pos, TickKind)>,
    pub block_events: VecDeque<BlockEvent>,
    pub pending_block_events: HashSet<BlockEvent>,
    pub next_seq: u64,
    pub torch_toggles: HashMap<Pos, VecDeque<u64>>,
    pub burned_out_torches: HashSet<Pos>,
    pub moving_owners: HashMap<Pos, Pos>,
    pub events: Vec<SimEvent>,
    pub explosions: Vec<ExplosionRecord>,
    pub water_floods: Vec<WaterFloodRecord>,
    pub record_events: bool,
    pub burnout_count: u32,
    pub piston_blocked_count: u32,
    /// Optional PRNG seed for testing Bedrock Edition random simultaneous piston order!
    pub bedrock_rng_state: u64,
}

impl Simulator {
    pub fn from_circuit(circuit: &Circuit) -> Self {
        Self::from_circuit_version(circuit, circuit.version)
    }

    pub fn from_circuit_version(circuit: &Circuit, version: MinecraftVersion) -> Self {
        let rules = version.rules();
        let b = circuit.bounds().unwrap_or(Bounds::new(Pos::new(0, 0, 0), Pos::new(8, 8, 8)));
        let fluid_bounds = Bounds::new(
            b.min.add(-6, -6, -6),
            b.max.add(6, 6, 6),
        );
        let max_eid = circuit.entities.iter().map(|e| e.id).max().unwrap_or(0);
        let mut sim = Self {
            gt: 0,
            version,
            rules,
            world_time: circuit.world_time,
            blocks: circuit.blocks.clone(),
            entities: circuit.entities.clone(),
            next_entity_id: max_eid + 1,
            fluid_bounds,
            inputs: circuit.inputs.clone(),
            outputs: circuit.outputs.clone(),
            tick_queue: BinaryHeap::new(),
            pending_ticks: HashSet::new(),
            block_events: VecDeque::new(),
            pending_block_events: HashSet::new(),
            next_seq: 0,
            torch_toggles: HashMap::new(),
            burned_out_torches: HashSet::new(),
            moving_owners: HashMap::new(),
            events: Vec::new(),
            explosions: Vec::new(),
            water_floods: Vec::new(),
            record_events: false,
            burnout_count: 0,
            piston_blocked_count: 0,
            bedrock_rng_state: 0,
        };
        sim.initialize_world();
        sim
    }

    pub fn with_events(mut self, enabled: bool) -> Self {
        self.record_events = enabled;
        self
    }

    pub fn with_bedrock_seed(mut self, seed: u64) -> Self {
        self.bedrock_rng_state = seed;
        self
    }

    fn next_rand_u64(&mut self) -> u64 {
        let mut z = self.bedrock_rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.bedrock_rng_state = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn initialize_world(&mut self) {
        // Initialize DaylightDetectors & BubbleColumns
        self.sync_daylight_detectors();
        update_bubble_columns(&mut self.blocks, self.rules);
        recompute_all_dust_v(&mut self.blocks, self.rules);
        recompute_all_rails_v(&mut self.blocks, self.rules);

        let init_specials: Vec<(Pos, TickKind, u64)> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::Observer { powered: true, .. } => Some((p, TickKind::ObserverOff, 2)),
                Block::Button {
                    powered: true,
                    wood,
                    ..
                } => Some((p, TickKind::ButtonRelease, if *wood { 30 } else { 20 })),
                _ => None,
            })
            .collect();
        for (p, kind, delay) in init_specials {
            self.schedule_tick(p, kind, delay, 0);
        }
        let all_positions: Vec<Pos> = self.blocks.keys().copied().collect();
        self.propagate_instant(&all_positions, false);
    }

    fn sync_daylight_detectors(&mut self) -> Vec<Pos> {
        let mut ch = Vec::new();
        let positions: Vec<(Pos, bool, u8)> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::DaylightDetector { inverted, power } => Some((p, *inverted, *power)),
                _ => None,
            })
            .collect();
        for (p, inv, cur) in positions {
            let want = daylight_signal(self.world_time, inv);
            if want != cur {
                if let Some(Block::DaylightDetector { power, .. }) = self.blocks.get_mut(&p) {
                    *power = want;
                }
                ch.push(p);
            }
        }
        ch
    }

    pub fn set_world_time(&mut self, time: u64) {
        self.world_time = time % 24000;
        let ch = self.sync_daylight_detectors();
        if !ch.is_empty() {
            self.propagate_instant(&ch, true);
        }
    }

    pub fn state_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for (p, b) in &self.blocks {
            p.hash(&mut h);
            b.hash(&mut h);
        }
        for e in &self.entities {
            e.kind_name().hash(&mut h);
            e.block_pos().hash(&mut h);
        }
        let mut ticks: Vec<(u64, i8, Pos, TickKind)> = self
            .tick_queue
            .iter()
            .map(|t| (t.trigger_gt.saturating_sub(self.gt), t.priority, t.pos, t.kind))
            .collect();
        ticks.sort_by_key(|t| (t.0, t.1, t.2));
        ticks.hash(&mut h);
        let events: Vec<BlockEvent> = self.block_events.iter().copied().collect();
        events.hash(&mut h);
        let mut burned: Vec<Pos> = self.burned_out_torches.iter().copied().collect();
        burned.sort();
        burned.hash(&mut h);
        h.finish()
    }

    pub fn is_quiescent(&self) -> bool {
        if !self.tick_queue.is_empty() || !self.block_events.is_empty() {
            return false;
        }
        if self
            .blocks
            .values()
            .any(|b| matches!(b, Block::MovingPiston { .. }))
        {
            return false;
        }
        // Moving physics entities (falling sand, primed TNT, flying arrows, rolling minecarts) keep simulation active!
        if self.entities.iter().any(|e| {
            e.alive
                && match e.kind {
                    EntityKind::PrimedTnt { .. } | EntityKind::FallingBlock { .. } => true,
                    EntityKind::Arrow { stuck } => !stuck,
                    _ => (e.vel[0].abs() + e.vel[1].abs() + e.vel[2].abs()) > 1e-3,
                }
        }) {
            return false;
        }
        true
    }

    fn schedule_tick(&mut self, pos: Pos, kind: TickKind, delay_gt: u64, priority: i8) {
        if self.pending_ticks.contains(&(pos, kind)) {
            return;
        }
        self.pending_ticks.insert((pos, kind));
        let seq = self.next_seq;
        self.next_seq += 1;
        self.tick_queue.push(ScheduledTick {
            trigger_gt: self.gt + delay_gt,
            priority,
            seq,
            pos,
            kind,
        });
    }

    fn queue_block_event(&mut self, ev: BlockEvent) {
        if self.pending_block_events.insert(ev) {
            self.block_events.push_back(ev);
        }
    }

    /// Emit a Sculk vibration at `src` with frequency `freq` (1..15), respecting Wool occlusion & Calibrated filtering!
    pub fn emit_vibration(&mut self, src: Pos, freq: u8) {
        if !self.rules.has_sculk {
            return;
        }
        let sensors: Vec<(Pos, bool, Dir, u8, u8)> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| match b {
                Block::SculkSensor {
                    calibrated,
                    facing,
                    power,
                    cooldown,
                } => Some((p, *calibrated, *facing, *power, *cooldown)),
                _ => None,
            })
            .collect();

        if sensors.is_empty() {
            return;
        }

        let src_c = src.center();
        let mut triggered = Vec::new();

        for (spos, calibrated, facing, power, cooldown) in sensors {
            if spos == src || power > 0 || cooldown > 0 {
                continue;
            }
            let sc = spos.center();
            let dist = ((sc[0] - src_c[0]).powi(2)
                + (sc[1] - src_c[1]).powi(2)
                + (sc[2] - src_c[2]).powi(2))
            .sqrt();
            let radius = if calibrated { 16.0 } else { 8.0 };
            if dist > radius {
                continue;
            }
            // Calibrated Sculk Sensor side amethyst frequency filter (reads rear = `facing.opposite()`)
            if calibrated {
                let filter_sig = diode_rear_signal_v(&self.blocks, spos, facing, self.rules);
                if filter_sig > 0 && filter_sig != freq {
                    continue;
                }
            }
            // Vanilla Wool occlusion check along 3D line-of-sight!
            if is_wool_occluded(&self.blocks, src_c, sc) {
                continue;
            }
            if let Some(Block::SculkSensor { power: p, .. }) = self.blocks.get_mut(&spos) {
                *p = freq.clamp(1, 15);
            }
            let active_gt = if calibrated { 10 } else { 30 };
            self.schedule_tick(spos, TickKind::SculkOff, active_gt, 0);
            if self.record_events {
                self.events.push(SimEvent::SculkTriggered {
                    gt: self.gt,
                    pos: spos,
                    freq,
                });
            }
            triggered.push(spos);
        }

        if !triggered.is_empty() {
            self.propagate_instant(&triggered, true);
        }
    }

    pub fn set_input(&mut self, name: &str, val: u8) -> Result<(), String> {
        let port = self
            .inputs
            .iter()
            .find(|p| p.name == name)
            .cloned()
            .ok_or_else(|| format!("unknown input port '{}'", name))?;
        self.set_input_port(&port, val);
        Ok(())
    }

    pub fn set_input_port(&mut self, port: &Port, val: u8) {
        let pos = port.pos;
        let mut changed = false;
        let mut vib: Option<u8> = None;
        match self.blocks.get_mut(&pos) {
            Some(Block::Lever { powered, .. }) => {
                let want = val > 0;
                if *powered != want {
                    *powered = want;
                    changed = true;
                    vib = Some(VIB_ACTIVATE);
                }
            }
            Some(Block::Button { wood, powered, .. }) => {
                if val > 0 && !*powered {
                    *powered = true;
                    let dur = if *wood { 30 } else { 20 };
                    self.schedule_tick(pos, TickKind::ButtonRelease, dur, 0);
                    changed = true;
                    vib = Some(VIB_ACTIVATE);
                } else if val == 0 && *powered {
                    *powered = false;
                    changed = true;
                }
            }
            Some(Block::Container { kind, signal, items }) => {
                let want = val.min(kind.max_signal());
                if *signal != want {
                    *signal = want;
                    *items = 0;
                    changed = true;
                }
            }
            Some(Block::RedstoneBlock) if val == 0 => {
                self.blocks.remove(&pos);
                changed = true;
                vib = Some(VIB_BLOCK_DESTROY);
            }
            None if val > 0 && port.kind == PortKind::BlockState => {
                self.blocks.insert(pos, Block::RedstoneBlock);
                changed = true;
                vib = Some(VIB_BLOCK_PLACE);
            }
            Some(Block::Comparator { output, .. }) => {
                let want = val.min(15);
                if *output != want {
                    *output = want;
                    changed = true;
                }
            }
            _ => {
                if port.kind == PortKind::Analog {
                    let want = val.min(15);
                    self.blocks.insert(
                        pos,
                        Block::Container {
                            kind: ContainerKind::Lectern,
                            signal: want,
                            items: 0,
                        },
                    );
                    changed = true;
                } else {
                    self.blocks.insert(
                        pos,
                        Block::Lever {
                            attached: Dir::Down,
                            powered: val > 0,
                        },
                    );
                    changed = true;
                }
            }
        }
        if changed {
            self.propagate_instant(&[pos], true);
            if let Some(f) = vib {
                self.emit_vibration(pos, f);
            }
        }
    }

    pub fn trigger_block_update(&mut self, pos: Pos) {
        self.propagate_instant(&[pos], true);
    }

    pub fn set_block_live(&mut self, pos: Pos, blk: Block) {
        let old = self.blocks.get(&pos).cloned().unwrap_or(Block::Air);
        if old == blk {
            return;
        }
        let is_break = blk.is_air();
        if is_break {
            self.blocks.remove(&pos);
        } else {
            self.blocks.insert(pos, blk);
        }
        self.propagate_instant(&[pos], true);
        self.emit_vibration(pos, if is_break { VIB_BLOCK_DESTROY } else { VIB_BLOCK_PLACE });
    }

    pub fn read_outputs(&self) -> BTreeMap<String, u8> {
        let mut map = BTreeMap::new();
        for p in &self.outputs {
            map.insert(p.name.clone(), read_port_value_v(&self.blocks, p, self.rules));
        }
        map
    }

    pub fn read_output(&self, name: &str) -> Option<u8> {
        self.outputs
            .iter()
            .find(|p| p.name == name)
            .map(|p| read_port_value_v(&self.blocks, p, self.rules))
    }

    /// Advance simulation by 1 Game Tick (50 ms):
    /// 1. Scheduled Tile Ticks (priority -3..-1..0)
    /// 2. Block Events (Pistons — randomized order when `bedrock_random_order && seed != 0`!)
    /// 3. Block Entities (MovingPiston B36 + Hoppers)
    /// 4. World Physics (Gravity/FallingBlocks, Fluids/Cobble/BubbleColumns, 3D Entities/TNT/Explosions/Minecarts, Entity Sensors)
    pub fn step_tick(&mut self) {
        self.gt += 1;

        // === PHASE 1: SCHEDULED TILE TICKS ===
        let mut due_now: Vec<ScheduledTick> = Vec::new();
        while let Some(top) = self.tick_queue.peek() {
            if top.trigger_gt <= self.gt {
                due_now.push(self.tick_queue.pop().unwrap());
            } else {
                break;
            }
        }
        for tick in due_now {
            self.pending_ticks.remove(&(tick.pos, tick.kind));
            self.execute_tile_tick(tick);
        }

        // === PHASE 2: BLOCK EVENTS (PISTONS) ===
        let mut guard = 0usize;
        while !self.block_events.is_empty() && guard < 256 {
            // Bedrock Edition randomized simultaneous piston order!
            let ev = if self.rules.bedrock_random_order
                && self.bedrock_rng_state != 0
                && self.block_events.len() > 1
            {
                let idx = (self.next_rand_u64() as usize) % self.block_events.len();
                self.block_events.remove(idx).unwrap()
            } else {
                self.block_events.pop_front().unwrap()
            };
            self.pending_block_events.remove(&ev);
            self.execute_block_event(ev);
            guard += 1;
        }

        // === PHASE 3: BLOCK ENTITIES (B36 & HOPPERS) ===
        self.tick_block_entities();

        // === PHASE 4: 3D PHYSICS, FLUIDS, ENTITIES & SENSORS ===
        self.tick_world_physics();
    }

    pub fn step_ticks(&mut self, n: u64) {
        for _ in 0..n {
            self.step_tick();
        }
    }

    pub fn run_until_settled(&mut self, max_ticks: u64) -> u64 {
        let mut count = 0;
        while count < max_ticks && !self.is_quiescent() {
            self.step_tick();
            count += 1;
        }
        count
    }

    fn tick_world_physics(&mut self) {
        let mut changed = Vec::new();
        let mut vibs = Vec::new();

        // 1. Gravity blocks (Sand/Gravel/ConcretePowder/Anvil) & Water Concrete Hardening
        let (g_ch, spawned) = scan_gravity_and_concrete(&mut self.blocks, &mut self.next_entity_id);
        changed.extend(g_ch);
        self.entities.extend(spawned);

        // 2. Bubble columns + Water/Lava flow & Cobble/Obsidian/Stone generation
        let bc_ch = update_bubble_columns(&mut self.blocks, self.rules);
        changed.extend(bc_ch);

        let (fl_ch, floods) = tick_fluids(self.gt, &mut self.blocks, self.fluid_bounds);
        changed.extend(fl_ch);
        for f in floods {
            if self.record_events {
                self.events.push(SimEvent::WaterFlood {
                    gt: f.gt,
                    pos: f.pos,
                    destroyed: f.destroyed_kind.clone(),
                });
            }
            self.water_floods.push(f);
        }

        // 3. 3D Entities (FallingBlock, PrimedTnt + Explosions, Item, Arrow, Minecart)
        if !self.entities.is_empty() {
            let (e_ch, exps, e_vibs) = tick_entities(
                self.gt,
                &mut self.blocks,
                &mut self.entities,
                &mut self.next_entity_id,
            );
            changed.extend(e_ch);
            vibs.extend(e_vibs);
            for ex in exps {
                if self.record_events {
                    self.events.push(SimEvent::Explosion {
                        gt: ex.gt,
                        pos: ex.pos,
                        blocks_destroyed: ex.blocks_destroyed,
                        entities_pushed: ex.entities_pushed,
                    });
                }
                self.explosions.push(ex);
            }
        }

        // 4. Entity Sensors (Pressure Plates, Tripwires, Detector Rails)
        let s_ch = update_entity_sensors(&mut self.blocks, &self.entities);
        changed.extend(s_ch);

        if !changed.is_empty() {
            self.propagate_instant(&changed, true);
        }
        for (vp, freq) in vibs {
            self.emit_vibration(vp, freq);
        }
    }

    fn execute_tile_tick(&mut self, tick: ScheduledTick) {
        let pos = tick.pos;
        match tick.kind {
            TickKind::Repeater => {
                let Some(Block::Repeater {
                    facing,
                    delay,
                    powered,
                    locked,
                }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                if locked && self.rules.repeater_locking {
                    return;
                }
                let has_input = diode_rear_signal_v(&self.blocks, pos, facing, self.rules) > 0;
                if powered && !has_input {
                    if let Some(Block::Repeater { powered: p, .. }) = self.blocks.get_mut(&pos) {
                        *p = false;
                    }
                    self.propagate_instant(&[pos], true);
                } else if !powered {
                    if let Some(Block::Repeater { powered: p, .. }) = self.blocks.get_mut(&pos) {
                        *p = true;
                    }
                    if !has_input {
                        let prio = if get_block(&self.blocks, pos.offset(facing)).is_diode() {
                            -3
                        } else {
                            -2
                        };
                        self.schedule_tick(pos, TickKind::Repeater, (delay as u64) * 2, prio);
                    }
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::Comparator => {
                let Some(Block::Comparator {
                    facing,
                    mode,
                    output,
                }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                let desired =
                    comparator_desired_output_v(&self.blocks, pos, facing, mode, self.rules);
                if desired != output {
                    let blockstate_changed = (output > 0) != (desired > 0);
                    if let Some(Block::Comparator { output: o, .. }) = self.blocks.get_mut(&pos) {
                        *o = desired;
                    }
                    // Mojang Java 1.21.4: Comparator BlockState only tracks boolean `powered` (`output > 0`).
                    // Analog changes while staying powered (e.g., 5 -> 6) update downstream dust/diodes
                    // WITHOUT triggering an Observer directly watching the Comparator!
                    self.propagate_instant_ex(&[pos], true, blockstate_changed);
                }
            }
            TickKind::Torch => {
                let Some(Block::Torch { attached, lit }) = self.blocks.get(&pos).cloned() else {
                    return;
                };
                let sup_pow = torch_support_powered_v(&self.blocks, pos, attached, self.rules);
                if lit && sup_pow {
                    let hist = self.torch_toggles.entry(pos).or_default();
                    while let Some(&old_gt) = hist.front() {
                        if self.gt.saturating_sub(old_gt) > 60 {
                            hist.pop_front();
                        } else {
                            break;
                        }
                    }
                    hist.push_back(self.gt);
                    if let Some(Block::Torch { lit: l, .. }) = self.blocks.get_mut(&pos) {
                        *l = false;
                    }
                    if hist.len() >= 8 {
                        self.burned_out_torches.insert(pos);
                        self.burnout_count += 1;
                        if self.record_events {
                            self.events.push(SimEvent::TorchBurnout { gt: self.gt, pos });
                        }
                        self.schedule_tick(pos, TickKind::TorchBurnoutRecover, 160, 0);
                    }
                    self.propagate_instant(&[pos], true);
                } else if !lit && !sup_pow {
                    if self.burned_out_torches.contains(&pos) {
                        return;
                    }
                    if let Some(Block::Torch { lit: l, .. }) = self.blocks.get_mut(&pos) {
                        *l = true;
                    }
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::TorchBurnoutRecover => {
                self.burned_out_torches.remove(&pos);
                self.torch_toggles.remove(&pos);
                if let Some(Block::Torch { attached, lit }) = self.blocks.get(&pos).cloned() {
                    if !lit && !torch_support_powered_v(&self.blocks, pos, attached, self.rules) {
                        if let Some(Block::Torch { lit: l, .. }) = self.blocks.get_mut(&pos) {
                            *l = true;
                        }
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::ObserverOn => {
                if let Some(Block::Observer { powered, .. }) = self.blocks.get_mut(&pos) {
                    if !*powered {
                        *powered = true;
                        if self.record_events {
                            self.events.push(SimEvent::ObserverPulse { gt: self.gt, pos });
                        }
                        self.schedule_tick(pos, TickKind::ObserverOff, 2, 0);
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::ObserverOff => {
                if let Some(Block::Observer { powered, .. }) = self.blocks.get_mut(&pos) {
                    if *powered {
                        *powered = false;
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::LampOff => {
                if let Some(Block::Lamp { lit: true }) = self.blocks.get(&pos) {
                    if component_power_v(&self.blocks, pos, None, self.rules) == 0 {
                        if let Some(Block::Lamp { lit }) = self.blocks.get_mut(&pos) {
                            *lit = false;
                        }
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::ButtonRelease => {
                if let Some(Block::Button { powered, .. }) = self.blocks.get_mut(&pos) {
                    if *powered {
                        *powered = false;
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::DropperFire => {
                let Some(Block::Dropper { facing, items, .. }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                if items == 0 {
                    return;
                }
                let dst = pos.offset(facing);
                let mut inserted_container = false;
                match self.blocks.get_mut(&dst) {
                    Some(Block::Dropper { items: dst_i, .. }) => {
                        *dst_i = dst_i.saturating_add(1);
                        inserted_container = true;
                    }
                    Some(Block::Dispenser { items: dst_i, .. }) => {
                        *dst_i = dst_i.saturating_add(1);
                        inserted_container = true;
                    }
                    Some(Block::Hopper { items: dst_i, .. }) => {
                        *dst_i = dst_i.saturating_add(1);
                        inserted_container = true;
                    }
                    Some(Block::Container {
                        kind: ContainerKind::Barrel | ContainerKind::Chest,
                        items: dst_i,
                        signal,
                    }) => {
                        *dst_i = dst_i.saturating_add(1);
                        *signal = container_items_to_signal(*dst_i, 27);
                        inserted_container = true;
                    }
                    _ => {}
                }
                if !inserted_container {
                    // Eject a real 3D Item entity into the world!
                    let (dx, dy, dz) = facing.delta();
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id,
                        pos: [
                            dst.x as f64 + 0.5,
                            dst.y as f64 + 0.3,
                            dst.z as f64 + 0.5,
                        ],
                        vel: [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25],
                        kind: EntityKind::Item {
                            name: "stone".into(),
                            count: 1,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                }
                if let Some(Block::Dropper { items: src_i, .. }) = self.blocks.get_mut(&pos) {
                    *src_i = src_i.saturating_sub(1);
                }
                if self.record_events {
                    self.events.push(SimEvent::DropperTransfer {
                        gt: self.gt,
                        from: pos,
                        to: dst,
                    });
                }
                self.propagate_instant_ex(&[pos, dst], true, false);
            }
            TickKind::DispenserFire => {
                let Some(Block::Dispenser {
                    facing,
                    payload,
                    items,
                    ..
                }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                if items == 0 && payload != DispenserPayload::EmptyBucket {
                    return;
                }
                let dst = pos.offset(facing);
                let (dx, dy, dz) = facing.delta();
                let mut changed = vec![pos];
                match payload {
                    DispenserPayload::Tnt => {
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.05, dst.z as f64 + 0.5],
                            vel: [0.0, 0.2, 0.0],
                            kind: EntityKind::PrimedTnt { fuse: 80 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        if let Some(Block::Dispenser { items: i, .. }) = self.blocks.get_mut(&pos) {
                            *i = i.saturating_sub(1);
                        }
                        if self.record_events {
                            self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: dst });
                        }
                    }
                    DispenserPayload::Arrows => {
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.5, dst.z as f64 + 0.5],
                            vel: [dx as f64 * 1.1, dy as f64 * 1.1 + 0.05, dz as f64 * 1.1],
                            kind: EntityKind::Arrow { stuck: false },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        if let Some(Block::Dispenser { items: i, .. }) = self.blocks.get_mut(&pos) {
                            *i = i.saturating_sub(1);
                        }
                    }
                    DispenserPayload::WaterBucket => {
                        if get_block(&self.blocks, dst).is_air() || get_block(&self.blocks, dst).is_water_breakable() {
                            self.blocks.insert(dst, Block::Fluid { kind: FluidKind::Water, level: 0 });
                            if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                *pl = DispenserPayload::EmptyBucket;
                            }
                            changed.push(dst);
                        }
                    }
                    DispenserPayload::LavaBucket => {
                        if get_block(&self.blocks, dst).is_air() {
                            self.blocks.insert(dst, Block::Fluid { kind: FluidKind::Lava, level: 0 });
                            if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                *pl = DispenserPayload::EmptyBucket;
                            }
                            changed.push(dst);
                        }
                    }
                    DispenserPayload::EmptyBucket => {
                        match get_block(&self.blocks, dst) {
                            Block::Fluid { kind: FluidKind::Water, level: 0 } | Block::BubbleColumn { .. } => {
                                self.blocks.remove(&dst);
                                if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                    *pl = DispenserPayload::WaterBucket;
                                }
                                changed.push(dst);
                            }
                            Block::Fluid { kind: FluidKind::Lava, level: 0 } => {
                                self.blocks.remove(&dst);
                                if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                    *pl = DispenserPayload::LavaBucket;
                                }
                                changed.push(dst);
                            }
                            _ => {}
                        }
                    }
                    DispenserPayload::Items => {
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.3, dst.z as f64 + 0.5],
                            vel: [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25],
                            kind: EntityKind::Item { name: "item".into(), count: 1 },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                        if let Some(Block::Dispenser { items: i, .. }) = self.blocks.get_mut(&pos) {
                            *i = i.saturating_sub(1);
                        }
                    }
                }
                self.propagate_instant(&changed, true);
            }
            TickKind::SculkOff => {
                if let Some(Block::SculkSensor {
                    power, cooldown, ..
                }) = self.blocks.get_mut(&pos)
                {
                    *power = 0;
                    *cooldown = 10;
                    self.schedule_tick(pos, TickKind::SculkCooldownEnd, 10, 0);
                    self.propagate_instant(&[pos], true);
                }
            }
            TickKind::SculkCooldownEnd => {
                if let Some(Block::SculkSensor { cooldown, .. }) = self.blocks.get_mut(&pos) {
                    *cooldown = 0;
                }
            }
        }
    }

    fn execute_block_event(&mut self, ev: BlockEvent) {
        match ev {
            BlockEvent::PistonExtend(pos) => {
                let Some(Block::Piston {
                    facing,
                    sticky,
                    extended,
                }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                if extended {
                    return;
                }
                let head_pos = pos.offset(facing);
                let Some(structure) =
                    resolve_piston_structure_v(&self.blocks, pos, facing, head_pos, self.rules)
                else {
                    self.piston_blocked_count += 1;
                    if self.record_events {
                        self.events.push(SimEvent::PistonBlocked { gt: self.gt, pos });
                    }
                    return;
                };

                let mut changed = vec![pos, head_pos];
                for &dpos in &structure.to_destroy {
                    self.blocks.remove(&dpos);
                    changed.push(dpos);
                }

                // Slime block launch impulse on adjacent entities!
                let (fdx, fdy, fdz) = facing.delta();
                let mut slime_destinations = Vec::new();

                let mut moved_pairs: Vec<(Pos, Block)> = Vec::with_capacity(structure.to_move.len());
                for &mpos in &structure.to_move {
                    if let Some(blk) = self.blocks.remove(&mpos) {
                        if matches!(blk, Block::Slime) {
                            slime_destinations.push(mpos.offset(facing));
                        }
                        moved_pairs.push((mpos, blk));
                        changed.push(mpos);
                    }
                }

                // Launch any entity in front of a pushed Slime block!
                for sd in slime_destinations {
                    let s_front = sd.offset(facing).center();
                    for ent in &mut self.entities {
                        if !ent.alive {
                            continue;
                        }
                        let d2 = (ent.pos[0] - s_front[0]).powi(2)
                            + (ent.pos[1] - s_front[1]).powi(2)
                            + (ent.pos[2] - s_front[2]).powi(2);
                        if d2 <= 2.25 {
                            ent.vel[0] = fdx as f64 * 1.0;
                            ent.vel[1] = if fdy != 0 { fdy as f64 * 1.0 } else { 0.35 };
                            ent.vel[2] = fdz as f64 * 1.0;
                            ent.on_ground = false;
                        }
                    }
                }

                let moved_count = moved_pairs.len();
                for (src_pos, blk) in moved_pairs {
                    let dst_pos = src_pos.offset(facing);
                    self.blocks.insert(
                        dst_pos,
                        Block::MovingPiston {
                            moved: Box::new(blk),
                            facing,
                            extending: true,
                            progress: 0,
                        },
                    );
                    self.moving_owners.insert(dst_pos, pos);
                    changed.push(dst_pos);
                }

                self.blocks.insert(
                    pos,
                    Block::Piston {
                        facing,
                        sticky,
                        extended: true,
                    },
                );
                self.blocks.insert(
                    head_pos,
                    Block::MovingPiston {
                        moved: Box::new(Block::PistonHead { facing, sticky }),
                        facing,
                        extending: true,
                        progress: 0,
                    },
                );
                self.moving_owners.insert(head_pos, pos);

                if self.record_events {
                    self.events.push(SimEvent::PistonExtend {
                        gt: self.gt,
                        pos,
                        moved: moved_count,
                    });
                }
                self.pop_unsupported_dependents(&mut changed);
                self.propagate_instant(&changed, true);
                self.emit_vibration(pos, VIB_PISTON);
            }
            BlockEvent::PistonRetract(pos) => {
                let Some(Block::Piston {
                    facing,
                    sticky,
                    extended,
                }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                if !extended {
                    return;
                }
                let head_pos = pos.offset(facing);
                let mut changed = vec![pos, head_pos];

                let head_is_moving = matches!(
                    self.blocks.get(&head_pos),
                    Some(Block::MovingPiston {
                        extending: true,
                        ..
                    })
                );

                // In Java (`rules.sticky_piston_spit == true`), retracting while head is still MovingPiston SPITS pushed blocks!
                // In Bedrock (`rules.sticky_piston_spit == false`), sticky piston finishes extension AND STILL PULLS IT BACK!
                if head_is_moving && self.rules.sticky_piston_spit {
                    let owned: Vec<Pos> = self
                        .moving_owners
                        .iter()
                        .filter_map(|(&mpos, &owner)| {
                            if owner == pos && mpos != head_pos {
                                Some(mpos)
                            } else {
                                None
                            }
                        })
                        .collect();
                    let did_spit = !owned.is_empty();
                    for mpos in owned {
                        self.moving_owners.remove(&mpos);
                        if let Some(Block::MovingPiston { mut moved, .. }) = self.blocks.remove(&mpos) {
                            let mut schedule_obs_pulse = false;
                            if let Block::Observer { powered, .. } = &mut *moved {
                                if *powered {
                                    *powered = false;
                                } else {
                                    schedule_obs_pulse = true;
                                }
                            }
                            if !moved.is_air() {
                                self.blocks.insert(mpos, *moved);
                            }
                            if schedule_obs_pulse {
                                self.schedule_tick(mpos, TickKind::ObserverOn, 2, 0);
                            }
                            changed.push(mpos);
                        }
                    }
                    self.moving_owners.remove(&head_pos);
                    self.blocks.remove(&head_pos);
                    self.blocks.insert(
                        pos,
                        Block::Piston {
                            facing,
                            sticky,
                            extended: false,
                        },
                    );
                    let mut pulled_count = 0usize;
                    if sticky && !did_spit {
                        pulled_count = self.try_sticky_pull(pos, facing, &mut changed);
                    }
                    if self.record_events {
                        self.events.push(SimEvent::PistonRetract {
                            gt: self.gt,
                            pos,
                            pulled: pulled_count,
                            spit: did_spit,
                        });
                    }
                    self.pop_unsupported_dependents(&mut changed);
                    self.propagate_instant(&changed, true);
                    self.emit_vibration(pos, VIB_PISTON);
                    return;
                }

                // If Bedrock retracted early (`!sticky_piston_spit`), materialize any owned in-flight blocks first so they get pulled right back!
                if head_is_moving && !self.rules.sticky_piston_spit {
                    let owned: Vec<Pos> = self
                        .moving_owners
                        .iter()
                        .filter_map(|(&mpos, &owner)| {
                            if owner == pos && mpos != head_pos {
                                Some(mpos)
                            } else {
                                None
                            }
                        })
                        .collect();
                    for mpos in owned {
                        self.moving_owners.remove(&mpos);
                        if let Some(Block::MovingPiston { moved, .. }) = self.blocks.remove(&mpos) {
                            if !moved.is_air() {
                                self.blocks.insert(mpos, *moved);
                            }
                            changed.push(mpos);
                        }
                    }
                }

                // Normal retraction
                self.blocks.remove(&head_pos);
                self.moving_owners.remove(&head_pos);
                self.blocks.insert(
                    pos,
                    Block::Piston {
                        facing,
                        sticky,
                        extended: false,
                    },
                );

                let pulled_count = if sticky {
                    self.try_sticky_pull(pos, facing, &mut changed)
                } else {
                    0
                };

                if self.record_events {
                    self.events.push(SimEvent::PistonRetract {
                        gt: self.gt,
                        pos,
                        pulled: pulled_count,
                        spit: false,
                    });
                }
                self.pop_unsupported_dependents(&mut changed);
                self.propagate_instant(&changed, true);
                self.emit_vibration(pos, VIB_PISTON);
            }
        }
    }

    fn try_sticky_pull(&mut self, pos: Pos, facing: Dir, changed: &mut Vec<Pos>) -> usize {
        let pull_origin = pos.offset_n(facing, 2);
        let pull_blk = get_block(&self.blocks, pull_origin);
        if !pull_blk.is_pullable_in(self.rules) {
            return 0;
        }
        let Some(structure) = resolve_piston_structure_v(
            &self.blocks,
            pos,
            facing.opposite(),
            pull_origin,
            self.rules,
        ) else {
            return 0;
        };
        for &dpos in &structure.to_destroy {
            self.blocks.remove(&dpos);
            changed.push(dpos);
        }
        let mut pulled_pairs = Vec::with_capacity(structure.to_move.len());
        for &mpos in &structure.to_move {
            if let Some(blk) = self.blocks.remove(&mpos) {
                pulled_pairs.push((mpos, blk));
                changed.push(mpos);
            }
        }
        let pulled_count = pulled_pairs.len();
        for (src_pos, blk) in pulled_pairs {
            let dst_pos = src_pos.offset(facing.opposite());
            self.blocks.insert(
                dst_pos,
                Block::MovingPiston {
                    moved: Box::new(blk),
                    facing: facing.opposite(),
                    extending: false,
                    progress: 0,
                },
            );
            self.moving_owners.insert(dst_pos, pos);
            changed.push(dst_pos);
        }
        pulled_count
    }

    fn tick_block_entities(&mut self) {
        let mut changed = Vec::new();
        let finish_threshold = self.rules.piston_travel_gt;

        let moving_positions: Vec<Pos> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| matches!(b, Block::MovingPiston { .. }).then_some(p))
            .collect();

        for mpos in moving_positions {
            let mut finished_block: Option<Block> = None;
            if let Some(Block::MovingPiston {
                moved, progress, ..
            }) = self.blocks.get_mut(&mpos)
            {
                *progress += 1;
                if *progress >= finish_threshold {
                    finished_block = Some((**moved).clone());
                }
            }
            if let Some(mut blk) = finished_block {
                self.moving_owners.remove(&mpos);
                let mut schedule_obs_pulse = false;
                if let Block::Observer { powered, .. } = &mut blk {
                    if *powered {
                        // Mojang Java 1.21.4 `ObserverBlock.onPlace`: a powered Observer moved by a
                        // piston silently clears `powered = false` on arrival without re-pulsing!
                        *powered = false;
                    } else {
                        schedule_obs_pulse = true;
                    }
                }
                if blk.is_air() {
                    self.blocks.remove(&mpos);
                } else {
                    self.blocks.insert(mpos, blk);
                }
                if schedule_obs_pulse {
                    self.schedule_tick(mpos, TickKind::ObserverOn, 2, 0);
                }
                changed.push(mpos);
            }
        }

        let hopper_positions: Vec<Pos> = self
            .blocks
            .iter()
            .filter_map(|(&p, b)| matches!(b, Block::Hopper { .. }).then_some(p))
            .collect();

        let mut inv_changed = Vec::new();
        for hpos in hopper_positions {
            let Some(Block::Hopper {
                facing,
                items,
                cooldown,
                locked,
            }) = self.blocks.get(&hpos).cloned()
            else {
                continue;
            };
            if cooldown > 0 {
                if let Some(Block::Hopper { cooldown: cd, .. }) = self.blocks.get_mut(&hpos) {
                    *cd -= 1;
                }
                continue;
            }
            if locked || items == 0 {
                continue;
            }
            let dst = hpos.offset(facing);
            let mut transferred = false;
            match self.blocks.get_mut(&dst) {
                Some(Block::Hopper {
                    items: dst_i,
                    cooldown: dst_cd,
                    ..
                }) if *dst_i < 320 => {
                    *dst_i += 1;
                    if *dst_cd == 0 {
                        *dst_cd = 8;
                    }
                    transferred = true;
                }
                Some(Block::Dropper { items: dst_i, .. }) | Some(Block::Dispenser { items: dst_i, .. })
                    if *dst_i < 576 =>
                {
                    *dst_i += 1;
                    transferred = true;
                }
                Some(Block::Container {
                    kind: ContainerKind::Barrel | ContainerKind::Chest,
                    items: dst_i,
                    signal,
                }) if *dst_i < 1728 => {
                    *dst_i += 1;
                    *signal = container_items_to_signal(*dst_i, 27);
                    transferred = true;
                }
                _ => {}
            }
            if transferred {
                if let Some(Block::Hopper {
                    items: src_i,
                    cooldown: src_cd,
                    ..
                }) = self.blocks.get_mut(&hpos)
                {
                    *src_i -= 1;
                    *src_cd = 8;
                }
                if self.record_events {
                    self.events.push(SimEvent::HopperTransfer {
                        gt: self.gt,
                        from: hpos,
                        to: dst,
                    });
                }
                inv_changed.push(hpos);
                inv_changed.push(dst);
            }
        }

        if !changed.is_empty() {
            self.pop_unsupported_dependents(&mut changed);
            self.propagate_instant(&changed, true);
        }
        if !inv_changed.is_empty() {
            self.propagate_instant_ex(&inv_changed, true, false);
        }
    }

    /// Break any support-dependent blocks (`Dust`, `Torch`, `Repeater`, `Comparator`, `Lever`,
    /// `Button`, `Rail`, `PressurePlate`) whose supporting block was moved or removed!
    fn pop_unsupported_dependents(&mut self, changed: &mut Vec<Pos>) {
        let mut to_check: HashSet<Pos> = HashSet::new();
        for &cpos in changed.iter() {
            to_check.insert(cpos);
            for d in Dir::ALL {
                to_check.insert(cpos.offset(d));
            }
        }
        let mut popped = Vec::new();
        for pos in to_check {
            let blk = get_block(&self.blocks, pos);
            let Some(sup_dir) = blk.support_dir() else {
                continue;
            };
            let sup_blk = get_block(&self.blocks, pos.offset(sup_dir));
            let ok = if sup_dir == Dir::Down {
                if matches!(blk, Block::Torch { .. }) {
                    sup_blk.has_center_top_in(self.rules)
                } else {
                    sup_blk.has_sturdy_top_in(self.rules)
                }
            } else {
                sup_blk.has_sturdy_face()
            };
            if !ok {
                popped.push(pos);
            }
        }
        for p in popped {
            self.blocks.remove(&p);
            changed.push(p);
        }
    }

    fn propagate_instant(&mut self, initial_changed: &[Pos], trigger_observers: bool) {
        self.propagate_instant_ex(initial_changed, trigger_observers, trigger_observers);
    }

    fn propagate_instant_ex(
        &mut self,
        initial_changed: &[Pos],
        trigger_observers: bool,
        initial_blockstate_changed: bool,
    ) {
        let mut newly_changed: Vec<Pos> = initial_changed.to_vec();
        let mut pending_vibs: Vec<(Pos, u8)> = Vec::new();

        for pass in 0..64 {
            let allow_bud_qc = trigger_observers || pass > 0;
            let initial_len = newly_changed.len();
            let dust_changed = recompute_all_dust_v(&mut self.blocks, self.rules);
            newly_changed.extend(dust_changed);

            let rail_changed = recompute_all_rails_v(&mut self.blocks, self.rules);
            newly_changed.extend(rail_changed);

            if newly_changed.is_empty() {
                break;
            }

            if trigger_observers && self.rules.has_observers {
                let obs_start = if pass == 0 && !initial_blockstate_changed {
                    initial_len
                } else {
                    0
                };
                for &cpos in &newly_changed[obs_start..] {
                    for d in Dir::ALL {
                        let opos = cpos.offset(d);
                        if let Some(Block::Observer { facing, .. }) = self.blocks.get(&opos) {
                            if opos.offset(*facing) == cpos {
                                self.schedule_tick(opos, TickKind::ObserverOn, 2, 0);
                            }
                        }
                    }
                }
            }

            let mut update_targets: HashSet<Pos> = HashSet::new();
            for &cpos in &newly_changed {
                update_targets.insert(cpos);
                for d1 in Dir::ALL {
                    let n1 = cpos.offset(d1);
                    update_targets.insert(n1);
                    let n1_blk = get_block(&self.blocks, n1);
                    let n1_is_cond = n1_blk.is_conductor_in(self.rules)
                        || (self.rules.soft_inversion_piston_torch
                            && matches!(n1_blk, Block::Piston { .. }));
                    let c_is_wire_or_src = matches!(
                        get_block(&self.blocks, cpos),
                        Block::Dust { .. }
                            | Block::Repeater { .. }
                            | Block::Comparator { .. }
                            | Block::Torch { .. }
                            | Block::Observer { .. }
                            | Block::Lever { .. }
                            | Block::Button { .. }
                            | Block::Container { .. }
                            | Block::Hopper { .. }
                            | Block::Dropper { .. }
                            | Block::Dispenser { .. }
                            | Block::CopperBulb { .. }
                            | Block::PressurePlate { .. }
                            | Block::SculkSensor { .. }
                            | Block::DaylightDetector { .. }
                    );
                    if n1_is_cond || c_is_wire_or_src {
                        for d2 in Dir::ALL {
                            update_targets.insert(n1.offset(d2));
                        }
                    }
                }
            }

            newly_changed.clear();
            let mut sorted_targets: Vec<Pos> = update_targets.into_iter().collect();
            sorted_targets.sort();

            for tpos in sorted_targets {
                let blk = match self.blocks.get(&tpos) {
                    Some(b) => b.clone(),
                    None => continue,
                };
                match blk {
                    Block::Tnt => {
                        if component_power_v(&self.blocks, tpos, None, self.rules) > 0 {
                            self.blocks.remove(&tpos);
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [tpos.x as f64 + 0.5, tpos.y as f64 + 0.05, tpos.z as f64 + 0.5],
                                vel: [0.0, 0.2, 0.0],
                                kind: EntityKind::PrimedTnt { fuse: 80 },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            if self.record_events {
                                self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: tpos });
                            }
                            newly_changed.push(tpos);
                            pending_vibs.push((tpos, VIB_ACTIVATE));
                        }
                    }
                    Block::Lamp { lit } => {
                        let pow = component_power_v(&self.blocks, tpos, None, self.rules) > 0;
                        if pow && !lit {
                            if let Some(Block::Lamp { lit: l }) = self.blocks.get_mut(&tpos) {
                                *l = true;
                            }
                            newly_changed.push(tpos);
                        } else if !pow && lit {
                            self.schedule_tick(tpos, TickKind::LampOff, 4, 0);
                        }
                    }
                    Block::CopperBulb { lit, powered } => {
                        let now_pow = component_power_v(&self.blocks, tpos, None, self.rules) > 0;
                        if now_pow != powered {
                            let new_lit = if now_pow && !powered { !lit } else { lit };
                            if let Some(Block::CopperBulb {
                                lit: l,
                                powered: p,
                            }) = self.blocks.get_mut(&tpos)
                            {
                                *l = new_lit;
                                *p = now_pow;
                            }
                            if new_lit != lit && self.record_events {
                                self.events.push(SimEvent::CopperBulbToggle {
                                    gt: self.gt,
                                    pos: tpos,
                                    lit: new_lit,
                                });
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    Block::NoteBlock { powered, .. } => {
                        let now_pow = component_power_v(&self.blocks, tpos, None, self.rules) > 0;
                        if now_pow != powered {
                            if let Some(Block::NoteBlock { powered: p, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *p = now_pow;
                            }
                            if now_pow && !powered {
                                pending_vibs.push((tpos, VIB_NOTE_BLOCK));
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    Block::Trapdoor { open } => {
                        let now_open = component_power_v(&self.blocks, tpos, None, self.rules) > 0;
                        if now_open != open {
                            if let Some(Block::Trapdoor { open: o }) = self.blocks.get_mut(&tpos) {
                                *o = now_open;
                            }
                            pending_vibs.push((tpos, VIB_ACTIVATE));
                            newly_changed.push(tpos);
                        }
                    }
                    Block::Door { open, .. } => {
                        let now_open = component_power_v(&self.blocks, tpos, None, self.rules) > 0;
                        if now_open != open {
                            if let Some(Block::Door { open: o, .. }) = self.blocks.get_mut(&tpos) {
                                *o = now_open;
                            }
                            pending_vibs.push((tpos, VIB_ACTIVATE));
                            newly_changed.push(tpos);
                        }
                    }
                    Block::FenceGate { open } => {
                        let now_open = component_power_v(&self.blocks, tpos, None, self.rules) > 0;
                        if now_open != open {
                            if let Some(Block::FenceGate { open: o }) = self.blocks.get_mut(&tpos) {
                                *o = now_open;
                            }
                            pending_vibs.push((tpos, VIB_ACTIVATE));
                            newly_changed.push(tpos);
                        }
                    }
                    Block::Hopper { locked, .. } => {
                        let now_locked = component_power_v(&self.blocks, tpos, None, self.rules) > 0;
                        if now_locked != locked {
                            if let Some(Block::Hopper { locked: l, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *l = now_locked;
                            }
                            newly_changed.push(tpos);
                        }
                    }
                    Block::Repeater {
                        facing,
                        delay,
                        powered,
                        locked,
                    } => {
                        let now_locked = repeater_is_locked_v(&self.blocks, tpos, facing, self.rules);
                        if now_locked != locked {
                            if let Some(Block::Repeater { locked: l, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *l = now_locked;
                            }
                            newly_changed.push(tpos);
                        }
                        if !now_locked {
                            let want = diode_rear_signal_v(&self.blocks, tpos, facing, self.rules) > 0;
                            if want != powered {
                                let into_diode =
                                    get_block(&self.blocks, tpos.offset(facing)).is_diode();
                                let prio = if into_diode {
                                    -3
                                } else if !want {
                                    -2
                                } else {
                                    -1
                                };
                                self.schedule_tick(
                                    tpos,
                                    TickKind::Repeater,
                                    (delay as u64) * 2,
                                    prio,
                                );
                            }
                        }
                    }
                    Block::Comparator {
                        facing,
                        mode,
                        output,
                    } => {
                        let desired =
                            comparator_desired_output_v(&self.blocks, tpos, facing, mode, self.rules);
                        if desired != output {
                            let into_diode =
                                get_block(&self.blocks, tpos.offset(facing)).is_diode();
                            let prio = if into_diode { -1 } else { 0 };
                            self.schedule_tick(tpos, TickKind::Comparator, 2, prio);
                        }
                    }
                    Block::Torch { attached, lit } => {
                        if !self.burned_out_torches.contains(&tpos) {
                            let sup_pow =
                                torch_support_powered_v(&self.blocks, tpos, attached, self.rules);
                            if lit == sup_pow {
                                self.schedule_tick(tpos, TickKind::Torch, 2, 0);
                            }
                        }
                    }
                    Block::Dropper { triggered, .. } => {
                        let now_pow = if !triggered && !allow_bud_qc {
                            component_power_v(&self.blocks, tpos, None, self.rules) > 0
                        } else {
                            is_powered_with_qc_v(&self.blocks, tpos, None, self.rules)
                        };
                        if now_pow && !triggered {
                            if let Some(Block::Dropper { triggered: tr, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *tr = true;
                            }
                            self.schedule_tick(tpos, TickKind::DropperFire, 4, 0);
                        } else if !now_pow && triggered {
                            if let Some(Block::Dropper { triggered: tr, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *tr = false;
                            }
                        }
                    }
                    Block::Dispenser { triggered, .. } => {
                        let now_pow = if !triggered && !allow_bud_qc {
                            component_power_v(&self.blocks, tpos, None, self.rules) > 0
                        } else {
                            is_powered_with_qc_v(&self.blocks, tpos, None, self.rules)
                        };
                        if now_pow && !triggered {
                            if let Some(Block::Dispenser { triggered: tr, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *tr = true;
                            }
                            self.schedule_tick(tpos, TickKind::DispenserFire, 4, 0);
                        } else if !now_pow && triggered {
                            if let Some(Block::Dispenser { triggered: tr, .. }) =
                                self.blocks.get_mut(&tpos)
                            {
                                *tr = false;
                            }
                        }
                    }
                    Block::Piston {
                        facing, extended, ..
                    } => {
                        let want = if !extended && !allow_bud_qc {
                            component_power_v(&self.blocks, tpos, Some(facing), self.rules) > 0
                        } else {
                            is_powered_with_qc_v(&self.blocks, tpos, Some(facing), self.rules)
                        };
                        if want && !extended {
                            self.queue_block_event(BlockEvent::PistonExtend(tpos));
                        } else if !want && extended {
                            self.queue_block_event(BlockEvent::PistonRetract(tpos));
                        }
                    }
                    _ => {}
                }
            }
        }

        for (vp, freq) in pending_vibs {
            self.emit_vibration(vp, freq);
        }
    }
}
