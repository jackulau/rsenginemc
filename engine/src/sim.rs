use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use crate::mechanics::*;
use crate::physics::*;
use crate::storage::{default_max_stack, sync_block_from_inventory, Inventory};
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
    CrafterFire,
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
    CrafterCraft { gt: u64, pos: Pos, item: String, count: u16 },
}

/// Fine-grained sub-tick causal event for Time-Travel Debugging & "Why Did This Fire?" 3D Backtrace!
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubTickEvent {
    pub gt: u64,
    pub subtick: u32,
    /// 0=Input, 1=TileTick, 2=BlockEvent, 3=BlockEntity/Storage, 4=Physics, 5=InstantProp
    pub phase: u8,
    pub pos: Pos,
    pub kind: String,
    pub detail: String,
    pub causes: Vec<Pos>,
}

/// Multi-Version Minecraft Redstone + 3D Physics, Storage Tech, Fluids, Entities, TNT & Sculk Simulator!
#[derive(Debug, Clone)]
pub struct Simulator {
    pub gt: u64,
    pub version: MinecraftVersion,
    pub rules: VersionRules,
    pub world_time: u64,
    pub blocks: BTreeMap<Pos, Block>,
    pub inventories: BTreeMap<Pos, Inventory>,
    pub entities: Vec<Entity>,
    pub next_entity_id: u32,
    pub fluid_bounds: Bounds,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    pub tick_queue: BinaryHeap<ScheduledTick>,
    pub pending_ticks: HashSet<(Pos, TickKind)>,
    pub pending_tick_causes: HashMap<(Pos, TickKind), Pos>,
    pub block_events: VecDeque<BlockEvent>,
    pub pending_block_events: HashSet<BlockEvent>,
    pub pending_be_causes: HashMap<BlockEvent, Pos>,
    pub next_seq: u64,
    pub torch_toggles: HashMap<Pos, VecDeque<u64>>,
    pub burned_out_torches: HashSet<Pos>,
    pub crafter_powered: HashSet<Pos>,
    pub moving_owners: HashMap<Pos, Pos>,
    pub events: Vec<SimEvent>,
    pub explosions: Vec<ExplosionRecord>,
    pub water_floods: Vec<WaterFloodRecord>,
    pub record_events: bool,
    pub record_trace: bool,
    pub trace: Vec<SubTickEvent>,
    pub current_subtick: u32,
    pub burnout_count: u32,
    pub piston_blocked_count: u32,
    pub items_lost: u32,
    /// Optional PRNG seed for testing Bedrock Edition random simultaneous piston order!
    pub bedrock_rng_state: u64,
    /// Fast presence flags so pure-redstone ticks skip O(N) physics/fluid/hopper/sculk/rail scans!
    pub has_falling: bool,
    pub has_fluids: bool,
    pub has_entity_sensors: bool,
    pub has_hoppers: bool,
    pub has_sculk_sensors: bool,
    pub has_powered_rails: bool,
    pub has_moving_pistons: bool,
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
            inventories: circuit.inventories.clone(),
            entities: circuit.entities.clone(),
            next_entity_id: max_eid + 1,
            fluid_bounds,
            inputs: circuit.inputs.clone(),
            outputs: circuit.outputs.clone(),
            tick_queue: BinaryHeap::new(),
            pending_ticks: HashSet::new(),
            pending_tick_causes: HashMap::new(),
            block_events: VecDeque::new(),
            pending_block_events: HashSet::new(),
            pending_be_causes: HashMap::new(),
            next_seq: 0,
            torch_toggles: HashMap::new(),
            burned_out_torches: HashSet::new(),
            crafter_powered: HashSet::new(),
            moving_owners: HashMap::new(),
            events: Vec::new(),
            explosions: Vec::new(),
            water_floods: Vec::new(),
            record_events: false,
            record_trace: false,
            trace: Vec::new(),
            current_subtick: 0,
            burnout_count: 0,
            piston_blocked_count: 0,
            items_lost: 0,
            bedrock_rng_state: 0,
            has_falling: false,
            has_fluids: false,
            has_entity_sensors: false,
            has_hoppers: false,
            has_sculk_sensors: false,
            has_powered_rails: false,
            has_moving_pistons: false,
        };
        sim.refresh_presence_flags();
        // Synchronize cached block signals/counts from any slot-accurate inventories!
        for (&pos, inv) in &sim.inventories {
            if let Some(blk) = sim.blocks.get_mut(&pos) {
                sync_block_from_inventory(blk, inv);
            }
        }
        sim.initialize_world();
        sim
    }

    pub fn with_events(mut self, enabled: bool) -> Self {
        self.record_events = enabled;
        self
    }

    pub fn with_trace(mut self, enabled: bool) -> Self {
        self.record_trace = enabled;
        self
    }

    #[inline]
    pub fn push_trace(
        &mut self,
        phase: u8,
        pos: Pos,
        kind: &str,
        detail: impl Into<String>,
        causes: Vec<Pos>,
    ) {
        if !self.record_trace {
            return;
        }
        let st = self.current_subtick;
        self.current_subtick = self.current_subtick.saturating_add(1);
        self.trace.push(SubTickEvent {
            gt: self.gt,
            subtick: st,
            phase,
            pos,
            kind: kind.to_string(),
            detail: detail.into(),
            causes,
        });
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

    fn refresh_presence_flags(&mut self) {
        let mut falling = false;
        let mut fluids = false;
        let mut sensors = false;
        let mut hoppers = false;
        let mut sculk = false;
        let mut rails = false;
        let mut moving = false;
        for b in self.blocks.values() {
            match b {
                Block::Falling { .. } => falling = true,
                Block::Fluid { .. } | Block::BubbleColumn { .. } => fluids = true,
                Block::PressurePlate { .. }
                | Block::Tripwire { .. }
                | Block::Rail { kind: RailKind::Detector, .. } => sensors = true,
                Block::Hopper { .. } => hoppers = true,
                Block::SculkSensor { .. } => sculk = true,
                Block::Rail { kind: RailKind::Powered | RailKind::Activator, .. } => rails = true,
                Block::MovingPiston { .. } => moving = true,
                _ => {}
            }
        }
        self.has_falling = falling;
        self.has_fluids = fluids;
        self.has_entity_sensors = sensors;
        self.has_hoppers = hoppers;
        self.has_sculk_sensors = sculk;
        self.has_powered_rails = rails;
        self.has_moving_pistons = moving;
    }

    #[inline]
    fn note_block_inserted(&mut self, b: &Block) {
        match b {
            Block::Falling { .. } => self.has_falling = true,
            Block::Fluid { .. } | Block::BubbleColumn { .. } => self.has_fluids = true,
            Block::PressurePlate { .. }
            | Block::Tripwire { .. }
            | Block::Rail { kind: RailKind::Detector, .. } => self.has_entity_sensors = true,
            Block::Hopper { .. } => self.has_hoppers = true,
            Block::SculkSensor { .. } => self.has_sculk_sensors = true,
            Block::Rail { kind: RailKind::Powered | RailKind::Activator, .. } => self.has_powered_rails = true,
            Block::MovingPiston { .. } => self.has_moving_pistons = true,
            _ => {}
        }
    }

    fn initialize_world(&mut self) {
        // Initialize DaylightDetectors & BubbleColumns
        self.sync_daylight_detectors();
        if self.has_fluids {
            update_bubble_columns(&mut self.blocks, self.rules);
        }
        recompute_all_dust_v(&mut self.blocks, self.rules);
        if self.has_powered_rails {
            recompute_all_rails_v(&mut self.blocks, self.rules);
        }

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
        for (p, inv) in &self.inventories {
            p.hash(&mut h);
            inv.hash(&mut h);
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
        if self.has_moving_pistons {
            return false;
        }
        // Moving physics entities (falling sand, primed TNT, flying projectiles, rolling minecarts, burning mobs) keep simulation active!
        if self.entities.iter().any(|e| {
            e.alive
                && match e.kind {
                    EntityKind::PrimedTnt { .. } | EntityKind::FallingBlock { .. } => true,
                    EntityKind::Arrow { stuck } | EntityKind::Projectile { stuck, .. } => !stuck,
                    EntityKind::Minecart { fuse: Some(_), .. } => true,
                    EntityKind::Mob { on_fire, .. } if on_fire > 0 => true,
                    _ => (e.vel[0].abs() + e.vel[1].abs() + e.vel[2].abs()) > 1e-3,
                }
        }) {
            return false;
        }
        true
    }

    fn schedule_tick(&mut self, pos: Pos, kind: TickKind, delay_gt: u64, priority: i8) {
        self.schedule_tick_caused(pos, kind, delay_gt, priority, None);
    }

    fn schedule_tick_caused(
        &mut self,
        pos: Pos,
        kind: TickKind,
        delay_gt: u64,
        priority: i8,
        cause: Option<Pos>,
    ) {
        if self.pending_ticks.contains(&(pos, kind)) {
            return;
        }
        self.pending_ticks.insert((pos, kind));
        if let Some(c) = cause {
            self.pending_tick_causes.insert((pos, kind), c);
        }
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

    fn queue_block_event_caused(&mut self, ev: BlockEvent, cause: Option<Pos>) {
        if self.pending_block_events.insert(ev) {
            if let Some(c) = cause {
                self.pending_be_causes.insert(ev, c);
            }
            self.block_events.push_back(ev);
        }
    }

    /// Emit a Sculk vibration at `src` with frequency `freq` (1..15), respecting Wool occlusion & Calibrated filtering!
    pub fn emit_vibration(&mut self, src: Pos, freq: u8) {
        if !self.rules.has_sculk || !self.has_sculk_sensors {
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
            self.push_trace(
                0,
                pos,
                "input",
                format!("{} = {}", port.name, val),
                vec![],
            );
            self.propagate_instant(&[pos], true);
            if let Some(f) = vib {
                self.emit_vibration(pos, f);
            }
        }
    }

    pub fn trigger_block_update(&mut self, pos: Pos) {
        self.push_trace(0, pos, "update", "manual block update", vec![]);
        self.propagate_instant(&[pos], true);
    }

    pub fn set_block_live(&mut self, pos: Pos, blk: Block) {
        let old = self.blocks.get(&pos).cloned().unwrap_or(Block::Air);
        if old == blk {
            return;
        }
        let is_break = blk.is_air();
        let detail = format!("{} -> {}", old.kind_name(), blk.kind_name());
        if is_break {
            self.blocks.remove(&pos);
            self.inventories.remove(&pos);
        } else {
            self.note_block_inserted(&blk);
            self.blocks.insert(pos, blk);
        }
        self.push_trace(0, pos, "edit", detail, vec![]);
        self.propagate_instant(&[pos], true);
        self.emit_vibration(pos, if is_break { VIB_BLOCK_DESTROY } else { VIB_BLOCK_PLACE });
    }

    /// Insert typed items directly into a container/hopper/dropper/dispenser at `pos` (Storage-Tech API).
    pub fn insert_item_live(&mut self, pos: Pos, item: &str, count: u16, max_stack: u8) -> u16 {
        let Some(blk) = self.blocks.get(&pos).cloned() else {
            return 0;
        };
        let inv = self
            .inventories
            .entry(pos)
            .or_insert_with(|| Inventory::for_block(&blk).unwrap_or_else(|| Inventory::new(27)));
        let ms = if max_stack == 0 {
            default_max_stack(item)
        } else {
            max_stack.clamp(1, 64)
        };
        let inserted = inv.insert_many(item, count, ms);
        if inserted > 0 {
            if let Some(bmut) = self.blocks.get_mut(&pos) {
                sync_block_from_inventory(bmut, inv);
            }
            self.push_trace(
                0,
                pos,
                "insert_item",
                format!("+{}x {}", inserted, item),
                vec![],
            );
            self.propagate_instant_ex(&[pos], true, false);
        }
        inserted
    }

    /// Spawn a live 3D dropped item entity (for Blue Ice item streams & Storage-Tech sorters!).
    pub fn spawn_item_entity(&mut self, pos: [f64; 3], vel: [f64; 3], item: &str, count: u16) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        self.entities.push(Entity {
            id,
            pos,
            vel,
            kind: EntityKind::Item {
                name: crate::storage::normalize_item_name(item),
                count,
            },
            age: 0,
            on_ground: false,
            alive: true,
        });
        let bp = Pos::new(pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32);
        self.push_trace(0, bp, "spawn_item", format!("{}x {}", count, item), vec![]);
        id
    }

    /// Spawn any live 3D Minecraft entity (Mobs, Minecart variants, Boats, ArmorStands, Projectiles, TNT, Items).
    pub fn spawn_entity_live(&mut self, mut entity: Entity) -> u32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        entity.id = id;
        entity.alive = true;
        let bp = entity.block_pos();
        let desc = match &entity.kind {
            EntityKind::Mob { mob_type, .. } => mob_type.as_str().to_string(),
            EntityKind::Item { name, count } => format!("{}x {}", count, name),
            _ => entity.kind_name().to_string(),
        };
        self.entities.push(entity);
        self.push_trace(0, bp, "spawn_entity", desc, vec![]);
        let s_ch = update_entity_sensors(&mut self.blocks, &self.entities);
        if !s_ch.is_empty() {
            self.propagate_instant(&s_ch, true);
        }
        id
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
        self.current_subtick = 0;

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
            let cause = self.pending_tick_causes.remove(&(tick.pos, tick.kind));
            self.execute_tile_tick(tick, cause);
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
            let cause = self.pending_be_causes.remove(&ev);
            self.execute_block_event(ev, cause);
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
        if !self.has_falling && !self.has_fluids && self.entities.is_empty() && !self.has_entity_sensors {
            return;
        }
        let mut changed = Vec::new();
        let mut vibs = Vec::new();

        // 1. Gravity blocks (Sand/Gravel/ConcretePowder/Anvil) & Water Concrete Hardening
        if self.has_falling {
            let (g_ch, spawned) = scan_gravity_and_concrete(&mut self.blocks, &mut self.next_entity_id);
            changed.extend(g_ch);
            self.entities.extend(spawned);
        }

        // 2. Bubble columns + Water/Lava flow & Cobble/Obsidian/Stone generation
        if self.has_fluids {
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
        }

        // 3. 3D Entities (FallingBlock, PrimedTnt + Explosions, Item, Arrow, Minecart, Mobs, ArmorStands, Boats, Projectiles)
        if !self.entities.is_empty() {
            let (e_ch, exps, e_vibs) = tick_entities(
                self.gt,
                &mut self.blocks,
                &mut self.inventories,
                &mut self.entities,
                &mut self.next_entity_id,
                &mut self.items_lost,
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
        if self.has_entity_sensors {
            let s_ch = update_entity_sensors(&mut self.blocks, &self.entities);
            changed.extend(s_ch);
        }

        if !changed.is_empty() {
            self.propagate_instant(&changed, true);
        }
        for (vp, freq) in vibs {
            self.emit_vibration(vp, freq);
        }
    }

    fn execute_tile_tick(&mut self, tick: ScheduledTick, cause: Option<Pos>) {
        let pos = tick.pos;
        let causes = cause.into_iter().collect::<Vec<_>>();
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
                    self.push_trace(1, pos, "repeater", "powered true -> false", causes);
                    self.propagate_instant(&[pos], true);
                } else if !powered {
                    if let Some(Block::Repeater { powered: p, .. }) = self.blocks.get_mut(&pos) {
                        *p = true;
                    }
                    self.push_trace(1, pos, "repeater", "powered false -> true", causes);
                    if !has_input {
                        let prio = if get_block(&self.blocks, pos.offset(facing)).is_diode() {
                            -3
                        } else {
                            -2
                        };
                        self.schedule_tick_caused(pos, TickKind::Repeater, (delay as u64) * 2, prio, Some(pos));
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
                let desired = comparator_desired_output_full_v(
                    &self.blocks,
                    Some(&self.inventories),
                    Some(&self.entities),
                    pos,
                    facing,
                    mode,
                    self.rules,
                );
                if desired != output {
                    let blockstate_changed = (output > 0) != (desired > 0);
                    if let Some(Block::Comparator { output: o, .. }) = self.blocks.get_mut(&pos) {
                        *o = desired;
                    }
                    self.push_trace(
                        1,
                        pos,
                        "comparator",
                        format!("output {} -> {}", output, desired),
                        causes,
                    );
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
                    let burned_out = hist.len() >= 8;
                    if let Some(Block::Torch { lit: l, .. }) = self.blocks.get_mut(&pos) {
                        *l = false;
                    }
                    self.push_trace(1, pos, "torch", "lit true -> false", causes);
                    if burned_out {
                        self.burned_out_torches.insert(pos);
                        self.burnout_count += 1;
                        if self.record_events {
                            self.events.push(SimEvent::TorchBurnout { gt: self.gt, pos });
                        }
                        self.push_trace(1, pos, "torch_burnout", "8 toggles in 60 GT", vec![pos]);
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
                    self.push_trace(1, pos, "torch", "lit false -> true", causes);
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
                        self.push_trace(1, pos, "torch_recover", "lit false -> true", vec![pos]);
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
                        self.push_trace(1, pos, "observer", "pulse ON (2 GT)", causes);
                        self.schedule_tick_caused(pos, TickKind::ObserverOff, 2, 0, Some(pos));
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::ObserverOff => {
                if let Some(Block::Observer { powered, .. }) = self.blocks.get_mut(&pos) {
                    if *powered {
                        *powered = false;
                        self.push_trace(1, pos, "observer", "pulse OFF", causes);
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
                        self.push_trace(1, pos, "lamp", "lit true -> false", causes);
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::ButtonRelease => {
                if let Some(Block::Button { powered, .. }) = self.blocks.get_mut(&pos) {
                    if *powered {
                        *powered = false;
                        self.push_trace(1, pos, "button", "released", vec![pos]);
                        self.propagate_instant(&[pos], true);
                    }
                }
            }
            TickKind::DropperFire => {
                let Some(Block::Dropper { facing, items, .. }) = self.blocks.get(&pos).cloned()
                else {
                    return;
                };
                let dst = pos.offset(facing);
                // Slot-accurate inventory mode if source has a typed Inventory!
                if self.inventories.contains_key(&pos) {
                    let extracted = self.inventories.get_mut(&pos).and_then(|inv| inv.extract_first());
                    let Some(stack) = extracted else {
                        return;
                    };
                    if let (Some(blk), Some(inv)) = (self.blocks.get_mut(&pos), self.inventories.get(&pos)) {
                        sync_block_from_inventory(blk, inv);
                    }
                    let mut inserted_container = false;
                    if let Some(dst_blk) = self.blocks.get(&dst).cloned() {
                        if Inventory::for_block(&dst_blk).is_some() {
                            let is_crafter = matches!(
                                dst_blk,
                                Block::Container {
                                    kind: ContainerKind::Crafter,
                                    ..
                                }
                            );
                            let dst_inv = self
                                .inventories
                                .entry(dst)
                                .or_insert_with(|| Inventory::for_block(&dst_blk).unwrap());
                            let ok = if is_crafter {
                                dst_inv.insert_one_crafter(&stack.item, stack.max_stack)
                            } else {
                                dst_inv.insert_one(&stack.item, stack.max_stack)
                            };
                            if ok {
                                if let Some(bmut) = self.blocks.get_mut(&dst) {
                                    sync_block_from_inventory(bmut, dst_inv);
                                }
                                inserted_container = true;
                            } else {
                                // Destination container full: put item back in dropper!
                                if let Some(src_inv) = self.inventories.get_mut(&pos) {
                                    src_inv.insert_one(&stack.item, stack.max_stack);
                                    if let Some(bmut) = self.blocks.get_mut(&pos) {
                                        sync_block_from_inventory(bmut, src_inv);
                                    }
                                }
                                return;
                            }
                        }
                    }
                    // Also insert into Chest/Hopper Minecart sitting at `dst`!
                    if !inserted_container {
                        for ent in &mut self.entities {
                            if !ent.alive || ent.block_pos() != dst {
                                continue;
                            }
                            if let EntityKind::Minecart {
                                variant: MinecartKind::Chest | MinecartKind::Hopper,
                                inventory: Some(minv),
                                ..
                            } = &mut ent.kind
                            {
                                if minv.insert_one(&stack.item, stack.max_stack) {
                                    inserted_container = true;
                                    break;
                                }
                            }
                        }
                    }
                    if !inserted_container {
                        let (dx, dy, dz) = facing.delta();
                        // Glass / solid-block item elevator: if dst is collidable, pop item upward out of column!
                        let mut spawn_bp = dst;
                        let mut spawn_vel = [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25];
                        if get_block(&self.blocks, dst).is_collidable() {
                            for step in 1..=32 {
                                let up = Pos::new(dst.x, dst.y + step, dst.z);
                                if !get_block(&self.blocks, up).is_collidable() {
                                    spawn_bp = up;
                                    spawn_vel = [0.0, 0.16, 0.0];
                                    break;
                                }
                            }
                        }
                        let id = self.next_entity_id;
                        self.next_entity_id += 1;
                        self.entities.push(Entity {
                            id,
                            pos: [spawn_bp.x as f64 + 0.5, spawn_bp.y as f64 + 0.3, spawn_bp.z as f64 + 0.5],
                            vel: spawn_vel,
                            kind: EntityKind::Item {
                                name: stack.item.clone(),
                                count: 1,
                            },
                            age: 0,
                            on_ground: false,
                            alive: true,
                        });
                    }
                    if self.record_events {
                        self.events.push(SimEvent::DropperTransfer {
                            gt: self.gt,
                            from: pos,
                            to: dst,
                        });
                    }
                    self.push_trace(
                        1,
                        pos,
                        "dropper",
                        format!("{} -> {}", stack.item, dst),
                        causes,
                    );
                    self.propagate_instant_ex(&[pos, dst], true, false);
                    return;
                }
                if items == 0 {
                    return;
                }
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
                        kind: ContainerKind::Barrel | ContainerKind::Chest | ContainerKind::ShulkerBox,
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
                    for ent in &mut self.entities {
                        if !ent.alive || ent.block_pos() != dst {
                            continue;
                        }
                        if let EntityKind::Minecart {
                            variant: MinecartKind::Chest | MinecartKind::Hopper,
                            inventory: Some(minv),
                            ..
                        } = &mut ent.kind
                        {
                            if minv.insert_one("stone", 64) {
                                inserted_container = true;
                                break;
                            }
                        }
                    }
                }
                if !inserted_container {
                    let (dx, dy, dz) = facing.delta();
                    let mut spawn_bp = dst;
                    let mut spawn_vel = [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25];
                    if get_block(&self.blocks, dst).is_collidable() {
                        for step in 1..=32 {
                            let up = Pos::new(dst.x, dst.y + step, dst.z);
                            if !get_block(&self.blocks, up).is_collidable() {
                                spawn_bp = up;
                                spawn_vel = [0.0, 0.16, 0.0];
                                break;
                            }
                        }
                    }
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id,
                        pos: [
                            spawn_bp.x as f64 + 0.5,
                            spawn_bp.y as f64 + 0.3,
                            spawn_bp.z as f64 + 0.5,
                        ],
                        vel: spawn_vel,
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
                self.push_trace(1, pos, "dropper", format!("item -> {}", dst), causes);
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
                let dst = pos.offset(facing);
                let (dx, dy, dz) = facing.delta();
                let mut changed = vec![pos];

                // Authentic 9-slot Inventory-driven Dispenser mode (Shears, Bone Meal, Buckets, Shulker Boxes,
                // Minecarts, Boats, Armor Stands, Spawn Eggs, Projectiles, TNT, Generic Items)!
                if self.inventories.contains_key(&pos) {
                    let slot_pick = self.inventories.get(&pos).and_then(|inv| {
                        inv.slots
                            .iter()
                            .enumerate()
                            .find_map(|(idx, s)| s.as_ref().filter(|st| st.count > 0).map(|st| (idx, st.item.clone())))
                    });
                    let Some((slot_idx, item_name)) = slot_pick else {
                        return;
                    };

                    let mut consume_one = false;
                    let mut replace_with: Option<&'static str> = None;
                    let mut trace_detail = format!("dispense {}", item_name);

                    match item_name.as_str() {
                        "shears" => {
                            // Shear any unsheared Sheep in front of the Dispenser!
                            let dst_c = dst.center();
                            let mut sheared_pos: Option<[f64; 3]> = None;
                            for ent in &mut self.entities {
                                if !ent.alive {
                                    continue;
                                }
                                let d2 = (ent.pos[0] - dst_c[0]).powi(2)
                                    + (ent.pos[1] - (dst.y as f64)).powi(2)
                                    + (ent.pos[2] - dst_c[2]).powi(2);
                                if ent.block_pos() == dst || d2 <= 1.44 {
                                    if let EntityKind::Mob {
                                        mob_type: MobKind::Sheep,
                                        sheared,
                                        ..
                                    } = &mut ent.kind
                                    {
                                        if !*sheared {
                                            *sheared = true;
                                            sheared_pos = Some([ent.pos[0], ent.pos[1] + 0.5, ent.pos[2]]);
                                            break;
                                        }
                                    }
                                }
                            }
                            if let Some(sp) = sheared_pos {
                                let id = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(Entity {
                                    id,
                                    pos: sp,
                                    vel: [0.0, 0.12, 0.0],
                                    kind: EntityKind::Item {
                                        name: "white_wool".into(),
                                        count: 2,
                                    },
                                    age: 0,
                                    on_ground: false,
                                    alive: true,
                                });
                                trace_detail = "sheared sheep -> 2x white_wool".into();
                                self.emit_vibration(dst, VIB_ACTIVATE);
                            }
                        }
                        "bone_meal" => {
                            // Grow Bamboo, Sugar Cane, Wheat/Crops, or Dirt -> Grass!
                            let target_blk = get_block(&self.blocks, dst).clone();
                            match target_blk {
                                Block::Custom { ref id, .. } if id == "bamboo" || id == "bamboo_sapling" => {
                                    let mut top = dst;
                                    while matches!(
                                        get_block(&self.blocks, top.offset(Dir::Up)),
                                        Block::Custom { id: ref u, .. } if u == "bamboo"
                                    ) {
                                        top = top.offset(Dir::Up);
                                    }
                                    let mut grew = 0;
                                    for _ in 0..2 {
                                        let next_up = top.offset(Dir::Up);
                                        if next_up.y - dst.y < 6 && get_block(&self.blocks, next_up).is_air() {
                                            self.blocks.insert(next_up, Block::custom("bamboo", BTreeMap::new()));
                                            changed.push(next_up);
                                            top = next_up;
                                            grew += 1;
                                        }
                                    }
                                    if grew > 0 {
                                        consume_one = true;
                                        trace_detail = format!("bonemeal grew bamboo +{}", grew);
                                    }
                                }
                                Block::Custom { ref id, .. } if id == "sugar_cane" => {
                                    let mut top = dst;
                                    while matches!(
                                        get_block(&self.blocks, top.offset(Dir::Up)),
                                        Block::Custom { id: ref u, .. } if u == "sugar_cane"
                                    ) {
                                        top = top.offset(Dir::Up);
                                    }
                                    let next_up = top.offset(Dir::Up);
                                    if next_up.y - dst.y < 3 && get_block(&self.blocks, next_up).is_air() {
                                        self.blocks.insert(next_up, Block::custom("sugar_cane", BTreeMap::new()));
                                        changed.push(next_up);
                                        consume_one = true;
                                        trace_detail = "bonemeal grew sugar_cane +1".into();
                                    }
                                }
                                Block::Custom { ref id, ref props, .. }
                                    if matches!(id.as_str(), "wheat" | "carrots" | "potatoes" | "beetroots") =>
                                {
                                    let cur_age = props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0);
                                    if cur_age < 7 {
                                        let mut np = props.clone();
                                        np.insert("age".into(), (cur_age + 3).min(7).to_string());
                                        self.blocks.insert(dst, Block::custom(id, np));
                                        changed.push(dst);
                                        consume_one = true;
                                        trace_detail = format!("bonemeal grew {} -> age {}", id, (cur_age + 3).min(7));
                                    }
                                }
                                b if b.is_dirt() => {
                                    self.blocks.insert(dst, Block::solid_mat(Material::GrassBlock));
                                    changed.push(dst);
                                    consume_one = true;
                                }
                                _ => {}
                            }
                        }
                        "water_bucket" => {
                            if get_block(&self.blocks, dst).is_air() || get_block(&self.blocks, dst).is_water_breakable() {
                                self.blocks.insert(dst, Block::Fluid { kind: FluidKind::Water, level: 0 });
                                self.has_fluids = true;
                                replace_with = Some("bucket");
                                changed.push(dst);
                            }
                        }
                        "lava_bucket" => {
                            if get_block(&self.blocks, dst).is_air() {
                                self.blocks.insert(dst, Block::Fluid { kind: FluidKind::Lava, level: 0 });
                                self.has_fluids = true;
                                replace_with = Some("bucket");
                                changed.push(dst);
                            }
                        }
                        "bucket" => match get_block(&self.blocks, dst) {
                            Block::Fluid { kind: FluidKind::Water, level: 0 } | Block::BubbleColumn { .. } => {
                                self.blocks.remove(&dst);
                                replace_with = Some("water_bucket");
                                changed.push(dst);
                            }
                            Block::Fluid { kind: FluidKind::Lava, level: 0 } => {
                                self.blocks.remove(&dst);
                                replace_with = Some("lava_bucket");
                                changed.push(dst);
                            }
                            _ => {}
                        },
                        s if s == "shulker_box" || s.ends_with("_shulker_box") => {
                            if get_block(&self.blocks, dst).is_air() {
                                self.blocks.insert(
                                    dst,
                                    Block::Container {
                                        kind: ContainerKind::ShulkerBox,
                                        signal: 0,
                                        items: 0,
                                    },
                                );
                                self.inventories.insert(dst, Inventory::shulker());
                                changed.push(dst);
                                consume_one = true;
                            }
                        }
                        "tnt" => {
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
                            if self.record_events {
                                self.events.push(SimEvent::TntIgnited { gt: self.gt, pos: dst });
                            }
                            consume_one = true;
                        }
                        "arrow" => {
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
                            consume_one = true;
                        }
                        "trident" | "egg" | "snowball" | "ender_pearl" => {
                            let pk = ProjectileKind::from_str(&item_name).unwrap();
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.5, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.9, dy as f64 * 0.9 + 0.06, dz as f64 * 0.9],
                                kind: EntityKind::Projectile { kind: pk, stuck: false },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            consume_one = true;
                        }
                        "minecart" | "hopper_minecart" | "chest_minecart" | "tnt_minecart" => {
                            if let Block::Rail { axis, .. } = get_block(&self.blocks, dst).clone() {
                                let mk = MinecartKind::from_str(&item_name).unwrap_or(MinecartKind::Normal);
                                let id = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(Entity::new_minecart(
                                    id,
                                    [dst.x as f64 + 0.5, dst.y as f64 + 0.0625, dst.z as f64 + 0.5],
                                    [0.0, 0.0, 0.0],
                                    axis,
                                    mk,
                                ));
                                consume_one = true;
                            }
                        }
                        s if s == "boat" || s.ends_with("_boat") => {
                            let wood = s.strip_suffix("_boat").unwrap_or("oak").to_string();
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.1, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.15, 0.0, dz as f64 * 0.15],
                                kind: EntityKind::Boat { wood },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            consume_one = true;
                        }
                        "armor_stand" => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.05, dst.z as f64 + 0.5],
                                vel: [0.0, 0.0, 0.0],
                                kind: EntityKind::ArmorStand,
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            consume_one = true;
                        }
                        s if s.ends_with("_spawn_egg") => {
                            if let Some(mk) = MobKind::from_str(s) {
                                let id = self.next_entity_id;
                                self.next_entity_id += 1;
                                self.entities.push(Entity::new_mob(
                                    id,
                                    [dst.x as f64 + 0.5, dst.y as f64 + 0.05, dst.z as f64 + 0.5],
                                    [0.0, 0.0, 0.0],
                                    mk,
                                ));
                                consume_one = true;
                            }
                        }
                        _ => {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dst.x as f64 + 0.5, dst.y as f64 + 0.3, dst.z as f64 + 0.5],
                                vel: [dx as f64 * 0.25, dy as f64 * 0.2 + 0.08, dz as f64 * 0.25],
                                kind: EntityKind::Item {
                                    name: item_name.clone(),
                                    count: 1,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            consume_one = true;
                        }
                    }

                    if let Some(new_item) = replace_with {
                        if let Some(inv) = self.inventories.get_mut(&pos) {
                            inv.set_slot(slot_idx, Some(crate::storage::ItemStack::new(new_item, 1)));
                        }
                    } else if consume_one {
                        if let Some(inv) = self.inventories.get_mut(&pos) {
                            if let Some(st) = inv.slots.get_mut(slot_idx).and_then(|s| s.as_mut()) {
                                st.count = st.count.saturating_sub(1);
                                if st.count == 0 {
                                    inv.slots[slot_idx] = None;
                                }
                            }
                        }
                    }
                    if let (Some(blk), Some(inv)) = (self.blocks.get_mut(&pos), self.inventories.get(&pos)) {
                        sync_block_from_inventory(blk, inv);
                    }
                    self.push_trace(1, pos, "dispenser", trace_detail, causes);
                    self.propagate_instant(&changed, true);
                    return;
                }

                if items == 0 && payload != DispenserPayload::EmptyBucket {
                    return;
                }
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
                            self.has_fluids = true;
                            if let Some(Block::Dispenser { payload: pl, .. }) = self.blocks.get_mut(&pos) {
                                *pl = DispenserPayload::EmptyBucket;
                            }
                            changed.push(dst);
                        }
                    }
                    DispenserPayload::LavaBucket => {
                        if get_block(&self.blocks, dst).is_air() {
                            self.blocks.insert(dst, Block::Fluid { kind: FluidKind::Lava, level: 0 });
                            self.has_fluids = true;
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
            TickKind::CrafterFire => {
                if !self.rules.has_crafter {
                    return;
                }
                if !matches!(
                    self.blocks.get(&pos),
                    Some(Block::Container {
                        kind: ContainerKind::Crafter,
                        ..
                    })
                ) {
                    return;
                }
                let recipe = self.inventories.get(&pos).and_then(|inv| inv.match_crafter_recipe());
                let Some((out_item, out_count)) = recipe else {
                    return;
                };
                if let Some(inv) = self.inventories.get_mut(&pos) {
                    inv.consume_crafter_ingredients();
                }
                if let (Some(blk), Some(inv)) = (self.blocks.get_mut(&pos), self.inventories.get(&pos)) {
                    sync_block_from_inventory(blk, inv);
                }

                // Output into adjacent destination container (Barrel/Chest/ShulkerBox first, then non-feeding Hopper/Dropper), else drop item!
                let search_dirs = [Dir::East, Dir::Down, Dir::North, Dir::South, Dir::West, Dir::Up];
                let mut target_dst: Option<Pos> = None;
                for pass in 0..2 {
                    for &d in &search_dirs {
                        let cand = pos.offset(d);
                        let Some(cblk) = self.blocks.get(&cand) else {
                            continue;
                        };
                        let ok = if pass == 0 {
                            matches!(
                                cblk,
                                Block::Container {
                                    kind: ContainerKind::Barrel | ContainerKind::Chest | ContainerKind::ShulkerBox,
                                    ..
                                }
                            )
                        } else {
                            match cblk {
                                Block::Hopper { facing, .. } => cand.offset(*facing) != pos,
                                Block::Dropper { .. } | Block::Dispenser { .. } => true,
                                _ => false,
                            }
                        };
                        if ok {
                            target_dst = Some(cand);
                            break;
                        }
                    }
                    if target_dst.is_some() {
                        break;
                    }
                }

                let mut changed = vec![pos];
                let ms = default_max_stack(out_item);
                let mut leftover = out_count;
                if let Some(dst) = target_dst {
                    if let Some(dst_blk) = self.blocks.get(&dst).cloned() {
                        let dst_inv = self
                            .inventories
                            .entry(dst)
                            .or_insert_with(|| Inventory::for_block(&dst_blk).unwrap_or_else(|| Inventory::new(27)));
                        let inserted = dst_inv.insert_many(out_item, leftover, ms);
                        leftover -= inserted;
                        if let Some(db) = self.blocks.get_mut(&dst) {
                            sync_block_from_inventory(db, dst_inv);
                        }
                        changed.push(dst);
                    }
                }
                if leftover > 0 {
                    let drop_bp = pos.offset(Dir::East);
                    let id = self.next_entity_id;
                    self.next_entity_id += 1;
                    self.entities.push(Entity {
                        id,
                        pos: [drop_bp.x as f64 + 0.5, drop_bp.y as f64 + 0.35, drop_bp.z as f64 + 0.5],
                        vel: [0.22, 0.1, 0.0],
                        kind: EntityKind::Item {
                            name: out_item.into(),
                            count: leftover,
                        },
                        age: 0,
                        on_ground: false,
                        alive: true,
                    });
                }
                if self.record_events {
                    self.events.push(SimEvent::CrafterCraft {
                        gt: self.gt,
                        pos,
                        item: out_item.into(),
                        count: out_count,
                    });
                }
                self.push_trace(
                    1,
                    pos,
                    "crafter",
                    format!("crafted {}x {}", out_count, out_item),
                    causes,
                );
                self.propagate_instant_ex(&changed, true, false);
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

    fn execute_block_event(&mut self, ev: BlockEvent, cause: Option<Pos>) {
        let causes = cause.into_iter().collect::<Vec<_>>();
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
                    self.push_trace(2, pos, "piston_blocked", "push limit or immovable block", causes);
                    return;
                };

                let mut changed = vec![pos, head_pos];
                let pre_existing_ent_len = self.entities.len();
                for &dpos in &structure.to_destroy {
                    if let Some(destroyed) = self.blocks.remove(&dpos) {
                        self.inventories.remove(&dpos);
                        if matches!(
                            destroyed,
                            Block::Container {
                                kind: ContainerKind::ShulkerBox,
                                ..
                            }
                        ) {
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                                vel: [0.0, 0.05, 0.0],
                                kind: EntityKind::Item {
                                    name: "shulker_box".into(),
                                    count: 1,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            self.push_trace(2, dpos, "shulker_break", "dropped shulker_box item", vec![pos]);
                        } else if let Some((drop_item, drop_cnt)) = destroyed.harvest_item_drop() {
                            // Crop / Plant harvest drop (bamboo, sugar_cane, melon, pumpkin, wheat, cactus)!
                            let id = self.next_entity_id;
                            self.next_entity_id += 1;
                            self.entities.push(Entity {
                                id,
                                pos: [dpos.x as f64 + 0.5, dpos.y as f64 + 0.25, dpos.z as f64 + 0.5],
                                vel: [0.0, 0.08, 0.0],
                                kind: EntityKind::Item {
                                    name: drop_item.into(),
                                    count: drop_cnt,
                                },
                                age: 0,
                                on_ground: false,
                                alive: true,
                            });
                            self.push_trace(
                                2,
                                dpos,
                                "harvest",
                                format!("{}x {}", drop_cnt, drop_item),
                                vec![pos],
                            );
                            // Cascading break for tall column plants (bamboo, sugar_cane, cactus)!
                            if destroyed.is_column_plant() {
                                let mut up = dpos.offset(Dir::Up);
                                for _ in 0..16 {
                                    let up_blk = get_block(&self.blocks, up).clone();
                                    if up_blk.is_column_plant() {
                                        self.blocks.remove(&up);
                                        if let Some((ui, uc)) = up_blk.harvest_item_drop() {
                                            let uid = self.next_entity_id;
                                            self.next_entity_id += 1;
                                            self.entities.push(Entity {
                                                id: uid,
                                                pos: [up.x as f64 + 0.5, up.y as f64 + 0.25, up.z as f64 + 0.5],
                                                vel: [0.0, 0.06, 0.0],
                                                kind: EntityKind::Item {
                                                    name: ui.into(),
                                                    count: uc,
                                                },
                                                age: 0,
                                                on_ground: false,
                                                alive: true,
                                            });
                                        }
                                        changed.push(up);
                                        up = up.offset(Dir::Up);
                                    } else {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    changed.push(dpos);
                }

                // Slime block launch impulse + Piston entity pushing + Trident Killer!
                let (fdx, fdy, fdz) = facing.delta();
                let mut slime_destinations = Vec::new();
                let mut pushed_cells = vec![head_pos];

                let mut moved_pairs: Vec<(Pos, Block)> = Vec::with_capacity(structure.to_move.len());
                for &mpos in &structure.to_move {
                    if let Some(blk) = self.blocks.remove(&mpos) {
                        if matches!(blk, Block::Slime) {
                            slime_destinations.push(mpos.offset(facing));
                        }
                        pushed_cells.push(mpos.offset(facing));
                        moved_pairs.push((mpos, blk));
                        changed.push(mpos);
                    }
                }

                // Push pre-existing entities occupying swept piston cells + track pushed Tridents for Trident Killer!
                let mut pushed_tridents: Vec<[f64; 3]> = Vec::new();
                for ent in &mut self.entities[..pre_existing_ent_len] {
                    if !ent.alive {
                        continue;
                    }
                    let ebp = ent.block_pos();
                    if pushed_cells.contains(&ebp) {
                        let nx = ent.pos[0] + fdx as f64 * 0.65;
                        let ny = ent.pos[1] + fdy as f64 * 0.65;
                        let nz = ent.pos[2] + fdz as f64 * 0.65;
                        let dst_ent_bp = Pos::new(nx.floor() as i32, ny.floor() as i32, nz.floor() as i32);
                        if !get_block(&self.blocks, dst_ent_bp).is_collidable() {
                            ent.pos[0] = nx;
                            ent.pos[1] = ny;
                            ent.pos[2] = nz;
                        }
                        ent.vel[0] += fdx as f64 * 0.25;
                        ent.vel[1] += fdy as f64 * 0.25;
                        ent.vel[2] += fdz as f64 * 0.25;
                        if matches!(
                            ent.kind,
                            EntityKind::Projectile {
                                kind: ProjectileKind::Trident,
                                ..
                            }
                        ) {
                            pushed_tridents.push(ent.pos);
                        }
                    }
                }
                // Trident Killer: any Trident pushed by a Piston strikes nearby Mobs for 8.0 damage!
                for tpos in pushed_tridents {
                    let mut killed_drops: Vec<Entity> = Vec::new();
                    for ent in &mut self.entities {
                        if !ent.alive {
                            continue;
                        }
                        let d2 = (ent.pos[0] - tpos[0]).powi(2)
                            + (ent.pos[1] - tpos[1]).powi(2)
                            + (ent.pos[2] - tpos[2]).powi(2);
                        if d2 <= 2.25 {
                            if let EntityKind::Mob {
                                mob_type,
                                health,
                                sheared,
                                hurt_cooldown,
                                on_fire,
                                ..
                            } = &mut ent.kind
                            {
                                if *hurt_cooldown == 0 {
                                    *health -= 8.0;
                                    *hurt_cooldown = 10;
                                    if *health <= 0.0 {
                                        ent.alive = false;
                                        let dp = [ent.pos[0], ent.pos[1] + 0.2, ent.pos[2]];
                                        for (li, lc) in mob_type.death_loot(*sheared, *on_fire > 0) {
                                            let lid = self.next_entity_id;
                                            self.next_entity_id += 1;
                                            killed_drops.push(Entity {
                                                id: lid,
                                                pos: dp,
                                                vel: [0.0, 0.06, 0.0],
                                                kind: EntityKind::Item {
                                                    name: li.into(),
                                                    count: lc,
                                                },
                                                age: 0,
                                                on_ground: false,
                                                alive: true,
                                            });
                                        }
                                        let xp = mob_type.xp_value();
                                        if xp > 0 {
                                            let xid = self.next_entity_id;
                                            self.next_entity_id += 1;
                                            killed_drops.push(Entity {
                                                id: xid,
                                                pos: dp,
                                                vel: [0.0, 0.08, 0.0],
                                                kind: EntityKind::XpOrb { value: xp },
                                                age: 0,
                                                on_ground: false,
                                                alive: true,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    self.entities.extend(killed_drops);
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
                self.has_moving_pistons = true;

                if self.record_events {
                    self.events.push(SimEvent::PistonExtend {
                        gt: self.gt,
                        pos,
                        moved: moved_count,
                    });
                }
                self.push_trace(
                    2,
                    pos,
                    "piston_extend",
                    format!("facing={} moved={}", facing.as_str(), moved_count),
                    causes,
                );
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
                    self.push_trace(
                        2,
                        pos,
                        "piston_retract",
                        format!("spit={} pulled={}", did_spit, pulled_count),
                        causes,
                    );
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
                self.push_trace(
                    2,
                    pos,
                    "piston_retract",
                    format!("spit=false pulled={}", pulled_count),
                    causes,
                );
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
            self.has_moving_pistons = true;
            changed.push(dst_pos);
        }
        pulled_count
    }

    fn tick_block_entities(&mut self) {
        if !self.has_moving_pistons && !self.has_hoppers {
            return;
        }
        let mut changed = Vec::new();
        let finish_threshold = self.rules.piston_travel_gt;

        if self.has_moving_pistons {
            let moving_positions: Vec<Pos> = self
                .blocks
                .iter()
                .filter_map(|(&p, b)| matches!(b, Block::MovingPiston { .. }).then_some(p))
                .collect();

            let mut still_moving = false;
            for mpos in moving_positions {
                let mut finished_block: Option<Block> = None;
                if let Some(Block::MovingPiston {
                    moved, progress, ..
                }) = self.blocks.get_mut(&mpos)
                {
                    *progress += 1;
                    if *progress >= finish_threshold {
                        finished_block = Some((**moved).clone());
                    } else {
                        still_moving = true;
                    }
                }
                if let Some(mut blk) = finished_block {
                    let owner = self.moving_owners.remove(&mpos);
                    let mut schedule_obs_pulse = false;
                    if let Block::Observer { powered, .. } = &mut blk {
                        if *powered {
                            *powered = false;
                        } else {
                            schedule_obs_pulse = true;
                        }
                    }
                    let arrived_name = blk.kind_name().to_string();
                    if blk.is_air() {
                        self.blocks.remove(&mpos);
                    } else {
                        self.note_block_inserted(&blk);
                        self.blocks.insert(mpos, blk);
                    }
                    if schedule_obs_pulse {
                        self.schedule_tick_caused(mpos, TickKind::ObserverOn, 2, 0, owner);
                    }
                    self.push_trace(
                        3,
                        mpos,
                        "piston_arrive",
                        format!("{} arrived", arrived_name),
                        owner.into_iter().collect(),
                    );
                    changed.push(mpos);
                }
            }
            self.has_moving_pistons = still_moving;
        }

        let hopper_positions: Vec<Pos> = if self.has_hoppers {
            self.blocks
                .iter()
                .filter_map(|(&p, b)| matches!(b, Block::Hopper { .. }).then_some(p))
                .collect()
        } else {
            Vec::new()
        };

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
            if locked {
                continue;
            }

            let dst = hpos.offset(facing);
            let above = hpos.offset(Dir::Up);
            let cart_at_dst = self.entities.iter().any(|e| {
                e.alive
                    && e.block_pos() == dst
                    && matches!(
                        e.kind,
                        EntityKind::Minecart {
                            variant: MinecartKind::Chest | MinecartKind::Hopper,
                            inventory: Some(_),
                            ..
                        }
                    )
            });
            let cart_above = self.entities.iter().any(|e| {
                e.alive
                    && e.block_pos() == above
                    && matches!(
                        e.kind,
                        EntityKind::Minecart {
                            variant: MinecartKind::Chest | MinecartKind::Hopper,
                            inventory: Some(_),
                            ..
                        }
                    )
            });
            let typed_mode = self.inventories.contains_key(&hpos)
                || self.inventories.contains_key(&dst)
                || self.inventories.contains_key(&above)
                || cart_at_dst
                || cart_above;

            if typed_mode {
                let mut did_action = false;

                // 1. PUSH 1 item from `hpos` into `dst` (block container OR Chest/Hopper Minecart!)
                if let Some(dst_blk) = self.blocks.get(&dst).cloned() {
                    if Inventory::for_block(&dst_blk).is_some() && self.inventories.contains_key(&hpos) {
                        if !self.inventories.contains_key(&dst) {
                            self.inventories.insert(dst, Inventory::for_block(&dst_blk).unwrap());
                        }
                        let is_crafter = matches!(
                            dst_blk,
                            Block::Container {
                                kind: ContainerKind::Crafter,
                                ..
                            }
                        );
                        let dst_accepts = |st: &crate::storage::ItemStack| -> bool {
                            self.inventories
                                .get(&dst)
                                .map(|di| di.can_insert_one(&st.item, st.max_stack))
                                .unwrap_or(false)
                        };
                        let chosen = self.inventories.get(&hpos).and_then(|hi| {
                            hi.slots
                                .iter()
                                .flatten()
                                .find(|st| st.count > 0 && dst_accepts(st))
                                .cloned()
                        });
                        if let Some(pick) = chosen {
                            if let Some(hi) = self.inventories.get_mut(&hpos) {
                                hi.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                            }
                            if let Some(di) = self.inventories.get_mut(&dst) {
                                if is_crafter {
                                    di.insert_one_crafter(&pick.item, pick.max_stack);
                                } else {
                                    di.insert_one(&pick.item, pick.max_stack);
                                }
                            }
                            if let (Some(sb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                                sync_block_from_inventory(sb, hi);
                            }
                            if let (Some(db), Some(di)) = (self.blocks.get_mut(&dst), self.inventories.get(&dst)) {
                                sync_block_from_inventory(db, di);
                            }
                            if let Some(Block::Hopper { cooldown: dst_cd, .. }) = self.blocks.get_mut(&dst) {
                                if *dst_cd == 0 {
                                    *dst_cd = 8;
                                }
                            }
                            if self.record_events {
                                self.events.push(SimEvent::HopperTransfer {
                                    gt: self.gt,
                                    from: hpos,
                                    to: dst,
                                });
                            }
                            self.push_trace(
                                3,
                                dst,
                                "hopper_push",
                                format!("1x {} from {}", pick.item, hpos),
                                vec![hpos],
                            );
                            inv_changed.push(hpos);
                            inv_changed.push(dst);
                            did_action = true;
                        }
                    }
                }
                // 1b. PUSH 1 item from `hpos` into a Chest/Hopper Minecart at `dst`!
                if !did_action && cart_at_dst && self.inventories.contains_key(&hpos) {
                    if let Some(ci) = self.entities.iter().position(|e| {
                        e.alive
                            && e.block_pos() == dst
                            && matches!(
                                e.kind,
                                EntityKind::Minecart {
                                    variant: MinecartKind::Chest | MinecartKind::Hopper,
                                    inventory: Some(_),
                                    ..
                                }
                            )
                    }) {
                        let chosen = if let EntityKind::Minecart {
                            inventory: Some(ref minv),
                            ..
                        } = self.entities[ci].kind
                        {
                            self.inventories.get(&hpos).and_then(|hi| {
                                hi.slots
                                    .iter()
                                    .flatten()
                                    .find(|st| st.count > 0 && minv.can_insert_one(&st.item, st.max_stack))
                                    .cloned()
                            })
                        } else {
                            None
                        };
                        if let Some(pick) = chosen {
                            if let Some(hi) = self.inventories.get_mut(&hpos) {
                                hi.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                            }
                            if let EntityKind::Minecart {
                                inventory: Some(ref mut minv),
                                ..
                            } = self.entities[ci].kind
                            {
                                minv.insert_one(&pick.item, pick.max_stack);
                            }
                            if let (Some(sb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                                sync_block_from_inventory(sb, hi);
                            }
                            self.push_trace(
                                3,
                                dst,
                                "hopper_push_cart",
                                format!("1x {} -> minecart", pick.item),
                                vec![hpos],
                            );
                            inv_changed.push(hpos);
                            inv_changed.push(dst);
                            did_action = true;
                        }
                    }
                }

                // 2. PULL 1 item from container directly ABOVE `hpos` (block container OR Chest/Hopper Minecart!)
                let mut pulled = false;
                if let Some(above_blk) = self.blocks.get(&above).cloned() {
                    if Inventory::for_block(&above_blk).is_some() && self.inventories.contains_key(&above) {
                        if !self.inventories.contains_key(&hpos) {
                            self.inventories.insert(hpos, Inventory::new(5));
                        }
                        let chosen = self.inventories.get(&above).and_then(|ai| {
                            let hi = self.inventories.get(&hpos)?;
                            ai.slots
                                .iter()
                                .flatten()
                                .find(|st| st.count > 0 && hi.can_insert_one(&st.item, st.max_stack))
                                .cloned()
                        });
                        if let Some(pick) = chosen {
                            if let Some(ai) = self.inventories.get_mut(&above) {
                                ai.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                            }
                            if let Some(hi) = self.inventories.get_mut(&hpos) {
                                hi.insert_one(&pick.item, pick.max_stack);
                            }
                            if let (Some(ab), Some(ai)) = (self.blocks.get_mut(&above), self.inventories.get(&above)) {
                                sync_block_from_inventory(ab, ai);
                            }
                            if let (Some(hb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                                sync_block_from_inventory(hb, hi);
                            }
                            if self.record_events {
                                self.events.push(SimEvent::HopperTransfer {
                                    gt: self.gt,
                                    from: above,
                                    to: hpos,
                                });
                            }
                            self.push_trace(
                                3,
                                hpos,
                                "hopper_pull",
                                format!("1x {} from {}", pick.item, above),
                                vec![above],
                            );
                            inv_changed.push(above);
                            inv_changed.push(hpos);
                            did_action = true;
                            pulled = true;
                        }
                    }
                }
                // 2b. PULL 1 item from Chest/Hopper Minecart sitting on rail directly ABOVE `hpos`!
                if !pulled && cart_above {
                    if !self.inventories.contains_key(&hpos) {
                        self.inventories.insert(hpos, Inventory::new(5));
                    }
                    if let Some(ci) = self.entities.iter().position(|e| {
                        e.alive
                            && e.block_pos() == above
                            && matches!(
                                e.kind,
                                EntityKind::Minecart {
                                    variant: MinecartKind::Chest | MinecartKind::Hopper,
                                    inventory: Some(_),
                                    ..
                                }
                            )
                    }) {
                        let chosen = if let EntityKind::Minecart {
                            inventory: Some(ref minv),
                            ..
                        } = self.entities[ci].kind
                        {
                            let hi = self.inventories.get(&hpos).unwrap();
                            minv.slots
                                .iter()
                                .flatten()
                                .find(|st| st.count > 0 && hi.can_insert_one(&st.item, st.max_stack))
                                .cloned()
                        } else {
                            None
                        };
                        if let Some(pick) = chosen {
                            if let EntityKind::Minecart {
                                inventory: Some(ref mut minv),
                                ..
                            } = self.entities[ci].kind
                            {
                                minv.extract_one_where(|s| s.item == pick.item && s.max_stack == pick.max_stack);
                            }
                            if let Some(hi) = self.inventories.get_mut(&hpos) {
                                hi.insert_one(&pick.item, pick.max_stack);
                            }
                            if let (Some(hb), Some(hi)) = (self.blocks.get_mut(&hpos), self.inventories.get(&hpos)) {
                                sync_block_from_inventory(hb, hi);
                            }
                            if self.record_events {
                                self.events.push(SimEvent::HopperTransfer {
                                    gt: self.gt,
                                    from: above,
                                    to: hpos,
                                });
                            }
                            self.push_trace(
                                3,
                                hpos,
                                "hopper_pull_cart",
                                format!("1x {} from minecart", pick.item),
                                vec![above],
                            );
                            inv_changed.push(above);
                            inv_changed.push(hpos);
                            did_action = true;
                        }
                    }
                }

                if did_action {
                    if let Some(Block::Hopper { cooldown: src_cd, .. }) = self.blocks.get_mut(&hpos) {
                        *src_cd = 8;
                    }
                }
                continue;
            }

            if items == 0 {
                continue;
            }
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
                    kind: ContainerKind::Barrel | ContainerKind::Chest | ContainerKind::ShulkerBox,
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
                self.push_trace(3, dst, "hopper_push", format!("1 item from {}", hpos), vec![hpos]);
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
            let prev_sources = if self.record_trace {
                newly_changed.clone()
            } else {
                Vec::new()
            };
            let dust_changed = recompute_all_dust_v(&mut self.blocks, self.rules);
            if self.record_trace && !dust_changed.is_empty() {
                for &dp in &dust_changed {
                    let pwr = match self.blocks.get(&dp) {
                        Some(Block::Dust { power, .. }) => *power,
                        _ => 0,
                    };
                    let cause = prev_sources
                        .iter()
                        .min_by_key(|&&sp| sp.manhattan(dp))
                        .copied()
                        .into_iter()
                        .collect();
                    self.push_trace(5, dp, "dust", format!("power={}", pwr), cause);
                }
            }
            newly_changed.extend(dust_changed);

            if self.has_powered_rails {
                let rail_changed = recompute_all_rails_v(&mut self.blocks, self.rules);
                newly_changed.extend(rail_changed);
            }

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
                                self.schedule_tick_caused(opos, TickKind::ObserverOn, 2, 0, Some(cpos));
                            }
                        }
                    }
                }
            }

            let mut update_targets: HashSet<Pos> = HashSet::new();
            let mut target_cause: HashMap<Pos, Pos> = HashMap::new();
            for &cpos in &newly_changed {
                update_targets.insert(cpos);
                if self.record_trace {
                    target_cause.entry(cpos).or_insert(cpos);
                }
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
                        | Block::Rail { kind: RailKind::Detector, .. }
                );
                for d1 in Dir::ALL {
                    let n1 = cpos.offset(d1);
                    update_targets.insert(n1);
                    if self.record_trace {
                        target_cause.entry(n1).or_insert(cpos);
                    }
                    let n1_blk = get_block(&self.blocks, n1);
                    let n1_is_cond = n1_blk.is_conductor_in(self.rules)
                        || (self.rules.soft_inversion_piston_torch
                            && matches!(n1_blk, Block::Piston { .. }));
                    if n1_is_cond || c_is_wire_or_src {
                        for d2 in Dir::ALL {
                            let n2 = n1.offset(d2);
                            update_targets.insert(n2);
                            if self.record_trace {
                                target_cause.entry(n2).or_insert(cpos);
                            }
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
                let cause_opt = if self.record_trace {
                    target_cause.get(&tpos).copied()
                } else {
                    None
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
                            self.push_trace(5, tpos, "tnt_ignite", "fuse=80 GT", cause_opt.into_iter().collect());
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
                            self.push_trace(5, tpos, "lamp", "lit false -> true", cause_opt.into_iter().collect());
                            newly_changed.push(tpos);
                        } else if !pow && lit {
                            self.schedule_tick_caused(tpos, TickKind::LampOff, 4, 0, cause_opt);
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
                            self.push_trace(
                                5,
                                tpos,
                                "copper_bulb",
                                format!("lit={} powered={}", new_lit, now_pow),
                                cause_opt.into_iter().collect(),
                            );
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
                            self.push_trace(
                                5,
                                tpos,
                                "hopper_lock",
                                format!("locked={}", now_locked),
                                cause_opt.into_iter().collect(),
                            );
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
                            self.push_trace(
                                5,
                                tpos,
                                "repeater_lock",
                                format!("locked={}", now_locked),
                                cause_opt.into_iter().collect(),
                            );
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
                                self.schedule_tick_caused(
                                    tpos,
                                    TickKind::Repeater,
                                    (delay as u64) * 2,
                                    prio,
                                    cause_opt,
                                );
                            }
                        }
                    }
                    Block::Comparator {
                        facing,
                        mode,
                        output,
                    } => {
                        let desired = comparator_desired_output_full_v(
                            &self.blocks,
                            Some(&self.inventories),
                            Some(&self.entities),
                            tpos,
                            facing,
                            mode,
                            self.rules,
                        );
                        if desired != output {
                            let into_diode =
                                get_block(&self.blocks, tpos.offset(facing)).is_diode();
                            let prio = if into_diode { -1 } else { 0 };
                            self.schedule_tick_caused(tpos, TickKind::Comparator, 2, prio, cause_opt);
                        }
                    }
                    Block::Container {
                        kind: ContainerKind::Crafter,
                        ..
                    } if self.rules.has_crafter => {
                        let now_pow = component_power_v(&self.blocks, tpos, None, self.rules) > 0;
                        let was_pow = self.crafter_powered.contains(&tpos);
                        if now_pow && !was_pow {
                            self.crafter_powered.insert(tpos);
                            self.schedule_tick_caused(tpos, TickKind::CrafterFire, 4, 0, cause_opt);
                        } else if !now_pow && was_pow {
                            self.crafter_powered.remove(&tpos);
                        }
                    }
                    Block::Torch { attached, lit } => {
                        if !self.burned_out_torches.contains(&tpos) {
                            let sup_pow =
                                torch_support_powered_v(&self.blocks, tpos, attached, self.rules);
                            if lit == sup_pow {
                                self.schedule_tick_caused(tpos, TickKind::Torch, 2, 0, cause_opt);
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
                            self.schedule_tick_caused(tpos, TickKind::DropperFire, 4, 0, cause_opt);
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
                            self.schedule_tick_caused(tpos, TickKind::DispenserFire, 4, 0, cause_opt);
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
                            self.queue_block_event_caused(BlockEvent::PistonExtend(tpos), cause_opt);
                        } else if !want && extended {
                            self.queue_block_event_caused(BlockEvent::PistonRetract(tpos), cause_opt);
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
