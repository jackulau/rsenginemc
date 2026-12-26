use std::collections::{BTreeMap, HashMap};

use crate::mechanics::*;
use crate::sim::Simulator;
use crate::types::*;
use crate::versions::{MinecraftVersion, VersionRules};

/// Input edge role in the compiled static signal graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeRole {
    Rear,
    Side,
    Lock,
    Support,
    Power,
    WatchBlockState,
    ThroughSolidOverride15,
}

#[derive(Debug, Clone, Copy)]
pub struct CompiledEdge {
    pub src: u32,
    pub dst: u32,
    pub role: EdgeRole,
    pub atten: u8,
    pub force_15: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JitNodeKind {
    Lever,
    Button { duration_gt: u8 },
    RedstoneBlock,
    Container { max_signal: u8 },
    Repeater { delay_gt: u8, into_diode: bool },
    Comparator { subtract: bool, into_diode: bool },
    Torch,
    Observer,
    Lamp,
    CopperBulb,
}

#[derive(Debug, Clone)]
pub struct JitNode {
    pub id: u32,
    pub pos: Pos,
    pub kind: JitNodeKind,
    pub init_out: u8,
    pub init_state: u8, // e.g. CopperBulb: bit0=lit, bit1=powered; Repeater: bit0=powered, bit1=locked
    pub rear_edges: Vec<CompiledEdge>,
    pub side_edges: Vec<CompiledEdge>,
    pub lock_edges: Vec<CompiledEdge>,
    pub override15_edges: Vec<CompiledEdge>,
    pub out_neighbors: Vec<u32>,
}

#[derive(Debug, Clone)]
pub enum CompiledPortRead {
    NodeOutput(u32),
    NodeLitBit(u32),
    DustEdges(Vec<(u32, u8, bool)>),
    Constant(u8),
}

#[derive(Debug, Clone)]
pub struct CompiledCircuit {
    pub name: String,
    pub version: MinecraftVersion,
    pub rules: VersionRules,
    pub nodes: Vec<JitNode>,
    pub input_ports: Vec<(String, u32, PortKind)>,
    pub output_ports: Vec<(String, CompiledPortRead, PortKind)>,
    pub original_blocks: usize,
    pub collapsed_dust_count: usize,
    pub edge_count: usize,
}

#[derive(Debug, Clone)]
pub struct CompileOutcome {
    pub compiled: Option<CompiledCircuit>,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct JitBenchmarkReport {
    pub compiled: bool,
    pub reason: String,
    pub node_count: usize,
    pub edge_count: usize,
    pub collapsed_dust: usize,
    pub ticks_benchmarked: u64,
    pub voxel_tps: f64,
    pub jit_tps: f64,
    pub speedup_x: f64,
    pub bit_exact: bool,
    pub checks_passed: usize,
    pub checks_total: usize,
}

const WHEEL_SIZE: usize = 64;
const WHEEL_MASK: usize = WHEEL_SIZE - 1;

#[derive(Debug, Clone, Copy)]
struct WheelItem {
    node: u32,
    prio: i8,
    seq: u64,
    action: u8, // 0=normal eval, 1=observer_on, 2=observer_off, 3=lamp_off, 4=button_release
}

/// Zero-allocation compiled flat-array redstone runtime (64-slot timing-wheel fast path).
#[derive(Debug, Clone)]
pub struct CompiledSim {
    pub program: CompiledCircuit,
    pub gt: u64,
    pub outputs: Vec<u8>,
    pub states: Vec<u8>,
    wheel: Vec<Vec<WheelItem>>,
    wheel_mask: u64,
    pending_mask: Vec<u8>, // bitmask of pending actions (1<<action)
    dirty_flag: Vec<u8>,
    dirty_buf: Vec<u32>,
    next_dirty_buf: Vec<u32>,
    next_seq: u64,
}

#[inline]
fn eval_edge(out_val: u8, atten: u8, force_15: bool) -> u8 {
    if out_val == 0 {
        0
    } else if force_15 {
        15
    } else {
        out_val.saturating_sub(atten)
    }
}

fn is_static_compilable(circuit: &Circuit) -> Result<(), String> {
    if !circuit.entities.is_empty() {
        return Err("circuit contains dynamic 3D entities".into());
    }
    for blk in circuit.blocks.values() {
        match blk {
            Block::Piston { .. }
            | Block::PistonHead { .. }
            | Block::MovingPiston { .. }
            | Block::Hopper { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::Falling { .. }
            | Block::Fluid { .. }
            | Block::BubbleColumn { .. }
            | Block::Tnt
            | Block::SculkSensor { .. }
            | Block::PressurePlate { .. }
            | Block::Tripwire { .. }
            | Block::Rail { .. }
            | Block::DaylightDetector { .. } => {
                return Err(format!(
                    "dynamic block '{}' requires voxel/physics engine",
                    blk.kind_name()
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

fn set_block_emitter_level(blocks: &mut BTreeMap<Pos, Block>, pos: Pos, level: u8) {
    if let Some(blk) = blocks.get_mut(&pos) {
        match blk {
            Block::Lever { powered, .. } => *powered = level > 0,
            Block::Button { powered, .. } => *powered = level > 0,
            Block::RedstoneBlock => {
                if level == 0 {
                    blocks.remove(&pos);
                }
            }
            Block::Container { signal, items, .. } => {
                *signal = level;
                *items = 0;
            }
            Block::Repeater { powered, .. } => *powered = level > 0,
            Block::Comparator { output, .. } => *output = level,
            Block::Torch { lit, .. } => *lit = level > 0,
            Block::Observer { powered, .. } => *powered = level > 0,
            Block::CopperBulb { lit, .. } => *lit = level > 0,
            _ => {}
        }
    } else if level > 0 {
        blocks.insert(pos, Block::RedstoneBlock);
    }
}

/// Compile a static redstone circuit into a flat-array weighted signal graph using exact
/// compile-time impulse-response probing against `mechanics.rs`!
pub fn compile_circuit(circuit: &Circuit, version: MinecraftVersion) -> CompileOutcome {
    if let Err(reason) = is_static_compilable(circuit) {
        return CompileOutcome {
            compiled: None,
            reason,
        };
    }
    let rules = version.rules();
    let collapsed_dust_count = circuit
        .blocks
        .values()
        .filter(|b| matches!(b, Block::Dust { .. }))
        .count();

    let mut nodes: Vec<JitNode> = Vec::new();
    let mut pos_to_node: HashMap<Pos, u32> = HashMap::new();

    for (&pos, blk) in &circuit.blocks {
        let (kind, init_out, init_state) = match blk {
            Block::Lever { powered, .. } => (JitNodeKind::Lever, if *powered { 15 } else { 0 }, *powered as u8),
            Block::Button { wood, powered, .. } => (
                JitNodeKind::Button {
                    duration_gt: if *wood { 30 } else { 20 },
                },
                if *powered { 15 } else { 0 },
                *powered as u8,
            ),
            Block::RedstoneBlock => (JitNodeKind::RedstoneBlock, 15, 1),
            Block::Container { kind, signal, .. } => (
                JitNodeKind::Container {
                    max_signal: kind.max_signal(),
                },
                (*signal).min(kind.max_signal()),
                0,
            ),
            Block::Repeater {
                facing,
                delay,
                powered,
                locked,
            } => (
                JitNodeKind::Repeater {
                    delay_gt: (*delay).clamp(1, 4) * 2,
                    into_diode: get_block(&circuit.blocks, pos.offset(*facing)).is_diode(),
                },
                if *powered { 15 } else { 0 },
                (*powered as u8) | ((*locked as u8) << 1),
            ),
            Block::Comparator {
                facing,
                mode,
                output,
            } => (
                JitNodeKind::Comparator {
                    subtract: matches!(mode, ComparatorMode::Subtract),
                    into_diode: get_block(&circuit.blocks, pos.offset(*facing)).is_diode(),
                },
                *output,
                0,
            ),
            Block::Torch { lit, .. } => (JitNodeKind::Torch, if *lit { 15 } else { 0 }, *lit as u8),
            Block::Observer { powered, .. } => (JitNodeKind::Observer, if *powered { 15 } else { 0 }, *powered as u8),
            Block::Lamp { lit } => (JitNodeKind::Lamp, 0, *lit as u8),
            Block::CopperBulb { lit, powered } => (
                JitNodeKind::CopperBulb,
                if *lit { 15 } else { 0 },
                (*lit as u8) | ((*powered as u8) << 1),
            ),
            _ => continue,
        };
        let id = nodes.len() as u32;
        pos_to_node.insert(pos, id);
        nodes.push(JitNode {
            id,
            pos,
            kind,
            init_out,
            init_state,
            rear_edges: Vec::new(),
            side_edges: Vec::new(),
            lock_edges: Vec::new(),
            override15_edges: Vec::new(),
            out_neighbors: Vec::new(),
        });
    }

    // Build zeroed base grid (all active emitters off, keeping geometry intact!)
    let mut base_grid = circuit.blocks.clone();
    for n in &nodes {
        match n.kind {
            JitNodeKind::RedstoneBlock => {
                // Keep a non-conductive placeholder? No, removing RedstoneBlock might change dust bending!
                // Handle RedstoneBlock separately by keeping a Lever(off) during other probes so dust geometry matches!
                base_grid.insert(n.pos, Block::Lever { attached: Dir::Down, powered: false });
            }
            _ => set_block_emitter_level(&mut base_grid, n.pos, 0),
        }
    }
    recompute_all_dust_v(&mut base_grid, rules);

    // Track dust output port probes
    let mut dust_output_edges: HashMap<Pos, Vec<(u32, u8, bool)>> = HashMap::new();
    for p in &circuit.outputs {
        if matches!(circuit.blocks.get(&p.pos), Some(Block::Dust { .. })) {
            dust_output_edges.insert(p.pos, Vec::new());
        }
    }

    // Also inspect baseline dust values (in case anything is nonzero, though shouldn't be)
    let mut edge_count = 0usize;

    // Impulse-response probing for each emitter node `u`!
    for u_idx in 0..nodes.len() {
        let u_pos = nodes[u_idx].pos;
        let u_kind = nodes[u_idx].kind;
        if matches!(u_kind, JitNodeKind::Lamp) {
            continue; // Lamps do not emit redstone power (only Observer watches them!)
        }

        let is_analog_src = matches!(
            u_kind,
            JitNodeKind::Comparator { .. } | JitNodeKind::Container { .. }
        );

        let mut g15 = base_grid.clone();
        if matches!(u_kind, JitNodeKind::RedstoneBlock) {
            g15.insert(u_pos, Block::RedstoneBlock);
        } else {
            set_block_emitter_level(&mut g15, u_pos, 15);
        }
        recompute_all_dust_v(&mut g15, rules);

        let g10 = if is_analog_src {
            let mut g = base_grid.clone();
            set_block_emitter_level(&mut g, u_pos, 10);
            recompute_all_dust_v(&mut g, rules);
            Some(g)
        } else {
            None
        };

        let classify_edge = |p15: u8, p10_opt: Option<u8>| -> (u8, bool) {
            if let Some(p10) = p10_opt {
                if p15 == 15 && p10 == 15 {
                    (0, true)
                } else {
                    (15u8.saturating_sub(p15), false)
                }
            } else {
                (15u8.saturating_sub(p15), false)
            }
        };

        // Check dust output probes
        for (&dpos, list) in &mut dust_output_edges {
            let p15 = match g15.get(&dpos) {
                Some(Block::Dust { power, .. }) => *power,
                _ => 0,
            };
            if p15 > 0 {
                let p10 = g10.as_ref().map(|g| match g.get(&dpos) {
                    Some(Block::Dust { power, .. }) => *power,
                    _ => 0,
                });
                let (atten, force_15) = classify_edge(p15, p10);
                list.push((u_idx as u32, atten, force_15));
            }
        }

        // Check every receiver node `v`!
        let mut connected_dsts: Vec<u32> = Vec::new();
        for v_idx in 0..nodes.len() {
            if v_idx == u_idx {
                continue;
            }
            let v_pos = nodes[v_idx].pos;
            let orig_v = match circuit.blocks.get(&v_pos) {
                Some(b) => b,
                None => continue,
            };
            let mut linked = false;

            match orig_v {
                Block::Repeater { facing, .. } => {
                    let r15 = diode_rear_signal_v(&g15, v_pos, *facing, rules);
                    if r15 > 0 {
                        let r10 = g10.as_ref().map(|g| diode_rear_signal_v(g, v_pos, *facing, rules));
                        let (atten, force_15) = classify_edge(r15, r10);
                        nodes[v_idx].rear_edges.push(CompiledEdge {
                            src: u_idx as u32,
                            dst: v_idx as u32,
                            role: EdgeRole::Rear,
                            atten,
                            force_15,
                        });
                        edge_count += 1;
                        linked = true;
                    }
                    if repeater_is_locked_v(&g15, v_pos, *facing, rules) {
                        nodes[v_idx].lock_edges.push(CompiledEdge {
                            src: u_idx as u32,
                            dst: v_idx as u32,
                            role: EdgeRole::Lock,
                            atten: 0,
                            force_15: false,
                        });
                        edge_count += 1;
                        linked = true;
                    }
                }
                Block::Comparator { facing, .. } => {
                    // Check direct rear & through-solid container override!
                    let r15 = comparator_rear_signal_v(&g15, v_pos, *facing, rules);
                    if r15 > 0 {
                        let r10 = g10.as_ref().map(|g| comparator_rear_signal_v(g, v_pos, *facing, rules));
                        let (atten, force_15) = classify_edge(r15, r10);
                        // Detect if `v` has a container behind a solid block and `u` powers that solid block!
                        let rear_pos = v_pos.offset(facing.opposite());
                        let behind_pos = rear_pos.offset(facing.opposite());
                        let has_behind_container = get_block(&circuit.blocks, rear_pos).is_conductor_in(rules)
                            && get_block(&circuit.blocks, behind_pos).analog_output().is_some();
                        if has_behind_container && u_pos != behind_pos && rules.comparator_through_solid_override_15 {
                            nodes[v_idx].override15_edges.push(CompiledEdge {
                                src: u_idx as u32,
                                dst: v_idx as u32,
                                role: EdgeRole::ThroughSolidOverride15,
                                atten,
                                force_15,
                            });
                        } else {
                            nodes[v_idx].rear_edges.push(CompiledEdge {
                                src: u_idx as u32,
                                dst: v_idx as u32,
                                role: EdgeRole::Rear,
                                atten,
                                force_15,
                            });
                        }
                        edge_count += 1;
                        linked = true;
                    }
                    let s15 = comparator_side_signal_v(&g15, v_pos, *facing, rules);
                    if s15 > 0 {
                        let s10 = g10.as_ref().map(|g| comparator_side_signal_v(g, v_pos, *facing, rules));
                        let (atten, force_15) = classify_edge(s15, s10);
                        nodes[v_idx].side_edges.push(CompiledEdge {
                            src: u_idx as u32,
                            dst: v_idx as u32,
                            role: EdgeRole::Side,
                            atten,
                            force_15,
                        });
                        edge_count += 1;
                        linked = true;
                    }
                }
                Block::Torch { attached, .. } => {
                    if torch_support_powered_v(&g15, v_pos, *attached, rules) {
                        nodes[v_idx].rear_edges.push(CompiledEdge {
                            src: u_idx as u32,
                            dst: v_idx as u32,
                            role: EdgeRole::Support,
                            atten: 0,
                            force_15: false,
                        });
                        edge_count += 1;
                        linked = true;
                    }
                }
                Block::Lamp { .. } | Block::CopperBulb { .. } => {
                    let p15 = component_power_v(&g15, v_pos, None, rules);
                    if p15 > 0 {
                        nodes[v_idx].rear_edges.push(CompiledEdge {
                            src: u_idx as u32,
                            dst: v_idx as u32,
                            role: EdgeRole::Power,
                            atten: 15u8.saturating_sub(p15),
                            force_15: false,
                        });
                        edge_count += 1;
                        linked = true;
                    }
                }
                Block::Observer { facing, .. } => {
                    let watched = v_pos.offset(*facing);
                    let direct_watch = watched == u_pos;
                    let dust_watched = matches!(g15.get(&watched), Some(Block::Dust { power, .. }) if *power > 0);
                    if direct_watch || dust_watched {
                        nodes[v_idx].rear_edges.push(CompiledEdge {
                            src: u_idx as u32,
                            dst: v_idx as u32,
                            role: EdgeRole::WatchBlockState,
                            atten: 0,
                            force_15: false,
                        });
                        edge_count += 1;
                        linked = true;
                    }
                }
                _ => {}
            }

            if linked {
                connected_dsts.push(v_idx as u32);
            }
        }
        nodes[u_idx].out_neighbors = connected_dsts;
    }

    // Also link Lamp -> Observer if an Observer directly watches a Lamp!
    for u_idx in 0..nodes.len() {
        if !matches!(nodes[u_idx].kind, JitNodeKind::Lamp) {
            continue;
        }
        let u_pos = nodes[u_idx].pos;
        let mut dsts = Vec::new();
        for v_idx in 0..nodes.len() {
            if let Some(Block::Observer { facing, .. }) = circuit.blocks.get(&nodes[v_idx].pos) {
                if nodes[v_idx].pos.offset(*facing) == u_pos {
                    nodes[v_idx].rear_edges.push(CompiledEdge {
                        src: u_idx as u32,
                        dst: v_idx as u32,
                        role: EdgeRole::WatchBlockState,
                        atten: 0,
                        force_15: false,
                    });
                    edge_count += 1;
                    dsts.push(v_idx as u32);
                }
            }
        }
        nodes[u_idx].out_neighbors = dsts;
    }

    // Map input & output ports
    let mut input_ports = Vec::new();
    for inp in &circuit.inputs {
        if let Some(&nid) = pos_to_node.get(&inp.pos) {
            input_ports.push((inp.name.clone(), nid, inp.kind));
        }
    }

    let mut output_ports = Vec::new();
    for out in &circuit.outputs {
        let reader = if let Some(&nid) = pos_to_node.get(&out.pos) {
            match nodes[nid as usize].kind {
                JitNodeKind::Lamp | JitNodeKind::CopperBulb => CompiledPortRead::NodeLitBit(nid),
                _ => CompiledPortRead::NodeOutput(nid),
            }
        } else if let Some(edges) = dust_output_edges.get(&out.pos) {
            CompiledPortRead::DustEdges(edges.clone())
        } else {
            CompiledPortRead::Constant(read_port_value_v(&circuit.blocks, out, rules))
        };
        output_ports.push((out.name.clone(), reader, out.kind));
    }

    CompileOutcome {
        compiled: Some(CompiledCircuit {
            name: circuit.name.clone(),
            version,
            rules,
            nodes,
            input_ports,
            output_ports,
            original_blocks: circuit.blocks.len(),
            collapsed_dust_count,
            edge_count,
        }),
        reason: "compiled static signal graph".into(),
    }
}

impl CompiledSim {
    pub fn from_compiled(program: CompiledCircuit) -> Self {
        let n = program.nodes.len();
        let outputs: Vec<u8> = program.nodes.iter().map(|nd| nd.init_out).collect();
        let states: Vec<u8> = program.nodes.iter().map(|nd| nd.init_state).collect();
        let mut sim = Self {
            program,
            gt: 0,
            outputs,
            states,
            wheel: vec![Vec::new(); WHEEL_SIZE],
            wheel_mask: 0,
            pending_mask: vec![0; n],
            dirty_flag: vec![0; n],
            dirty_buf: Vec::with_capacity(n.max(16)),
            next_dirty_buf: Vec::with_capacity(n.max(16)),
            next_seq: 0,
        };
        // Initial evaluation wave (matches Simulator::initialize_world)
        for i in 0..n {
            if matches!(sim.program.nodes[i].kind, JitNodeKind::Observer) && sim.outputs[i] > 0 {
                sim.schedule(i as u32, 2, 0, 2); // ObserverOff
            } else if let JitNodeKind::Button { duration_gt } = sim.program.nodes[i].kind {
                if sim.outputs[i] > 0 {
                    sim.schedule(i as u32, duration_gt as u64, 0, 4);
                }
            }
            sim.dirty_buf.push(i as u32);
            sim.dirty_flag[i] = 1;
        }
        sim.propagate_dirty(false);
        sim
    }

    #[inline]
    fn schedule(&mut self, node: u32, delay_gt: u64, prio: i8, action: u8) {
        let bit = 1u8 << action;
        let idx = node as usize;
        if (self.pending_mask[idx] & bit) != 0 {
            return;
        }
        self.pending_mask[idx] |= bit;
        let seq = self.next_seq;
        self.next_seq += 1;
        let slot = ((self.gt + delay_gt) as usize) & WHEEL_MASK;
        self.wheel_mask |= 1u64 << slot;
        self.wheel[slot].push(WheelItem {
            node,
            prio,
            seq,
            action,
        });
    }

    #[inline]
    fn mark_neighbors_dirty(&mut self, src: u32) {
        let neigh = &self.program.nodes[src as usize].out_neighbors;
        for &dst in neigh {
            let di = dst as usize;
            if self.dirty_flag[di] == 0 {
                self.dirty_flag[di] = 1;
                self.next_dirty_buf.push(dst);
            }
        }
    }

    pub fn set_input(&mut self, name: &str, val: u8) -> Result<(), String> {
        let Some(&(_, nid, _)) = self.program.input_ports.iter().find(|(n, _, _)| n == name) else {
            return Err(format!("unknown input port '{}'", name));
        };
        let i = nid as usize;
        let old = self.outputs[i];
        let new_val = match self.program.nodes[i].kind {
            JitNodeKind::Lever => {
                self.states[i] = (val > 0) as u8;
                if val > 0 { 15 } else { 0 }
            }
            JitNodeKind::Button { duration_gt } => {
                if val > 0 && self.outputs[i] == 0 {
                    self.states[i] = 1;
                    self.schedule(nid, duration_gt as u64, 0, 4);
                    15
                } else if val == 0 {
                    self.states[i] = 0;
                    0
                } else {
                    old
                }
            }
            JitNodeKind::Container { max_signal } => val.min(max_signal),
            JitNodeKind::Comparator { .. } => val.min(15),
            _ => if val > 0 { 15 } else { 0 },
        };
        if new_val != old {
            self.outputs[i] = new_val;
            self.dirty_buf.clear();
            let neigh = &self.program.nodes[i].out_neighbors;
            for &dst in neigh {
                let di = dst as usize;
                if self.dirty_flag[di] == 0 {
                    self.dirty_flag[di] = 1;
                    self.dirty_buf.push(dst);
                }
            }
            self.propagate_dirty(true);
        }
        Ok(())
    }

    #[inline]
    fn compute_rear(&self, idx: usize) -> u8 {
        let mut best = 0u8;
        for e in &self.program.nodes[idx].rear_edges {
            let v = eval_edge(self.outputs[e.src as usize], e.atten, e.force_15);
            if v > best {
                best = v;
            }
        }
        best
    }

    #[inline]
    fn compute_side(&self, idx: usize) -> u8 {
        let mut best = 0u8;
        for e in &self.program.nodes[idx].side_edges {
            let v = eval_edge(self.outputs[e.src as usize], e.atten, e.force_15);
            if v > best {
                best = v;
            }
        }
        best
    }

    #[inline]
    fn compute_comparator_desired(&self, idx: usize, subtract: bool) -> u8 {
        let mut rear = self.compute_rear(idx);
        for e in &self.program.nodes[idx].override15_edges {
            let v = eval_edge(self.outputs[e.src as usize], e.atten, e.force_15);
            if v == 15 {
                rear = 15;
                break;
            }
        }
        let side = self.compute_side(idx);
        if subtract {
            rear.saturating_sub(side)
        } else if rear >= side {
            rear
        } else {
            0
        }
    }

    fn propagate_dirty(&mut self, trigger_observers: bool) {
        let repeater_locking = self.program.rules.repeater_locking;
        let has_observers = self.program.rules.has_observers;

        for _ in 0..32 {
            if self.dirty_buf.is_empty() {
                break;
            }
            self.next_dirty_buf.clear();
            let count = self.dirty_buf.len();
            for k in 0..count {
                let nid = self.dirty_buf[k];
                let i = nid as usize;
                self.dirty_flag[i] = 0;

                match self.program.nodes[i].kind {
                    JitNodeKind::Lamp => {
                        let pow = self.compute_rear(i) > 0;
                        let lit = self.states[i] != 0;
                        if pow && !lit {
                            self.states[i] = 1;
                            self.mark_neighbors_dirty(nid);
                        } else if !pow && lit {
                            self.schedule(nid, 4, 0, 3); // LampOff
                        }
                    }
                    JitNodeKind::CopperBulb => {
                        let now_pow = self.compute_rear(i) > 0;
                        let lit = (self.states[i] & 1) != 0;
                        let prev_pow = (self.states[i] & 2) != 0;
                        if now_pow != prev_pow {
                            let new_lit = if now_pow && !prev_pow { !lit } else { lit };
                            self.states[i] = (new_lit as u8) | ((now_pow as u8) << 1);
                            self.outputs[i] = if new_lit { 15 } else { 0 };
                            self.mark_neighbors_dirty(nid);
                        }
                    }
                    JitNodeKind::Repeater { delay_gt, into_diode } => {
                        let locked = repeater_locking
                            && self.program.nodes[i]
                                .lock_edges
                                .iter()
                                .any(|e| self.outputs[e.src as usize] > 0);
                        let prev_locked = (self.states[i] & 2) != 0;
                        if locked != prev_locked {
                            self.states[i] = (self.states[i] & 1) | ((locked as u8) << 1);
                        }
                        if !locked {
                            let want = self.compute_rear(i) > 0;
                            let cur = self.outputs[i] > 0;
                            if want != cur {
                                let prio = if into_diode {
                                    -3
                                } else if !want {
                                    -2
                                } else {
                                    -1
                                };
                                self.schedule(nid, delay_gt as u64, prio, 0);
                            }
                        }
                    }
                    JitNodeKind::Comparator { subtract, into_diode } => {
                        let desired = self.compute_comparator_desired(i, subtract);
                        if desired != self.outputs[i] {
                            let prio = if into_diode { -1 } else { 0 };
                            self.schedule(nid, 2, prio, 0);
                        }
                    }
                    JitNodeKind::Torch => {
                        let sup_pow = self.compute_rear(i) > 0;
                        let lit = self.outputs[i] > 0;
                        if lit == sup_pow {
                            self.schedule(nid, 2, 0, 0);
                        }
                    }
                    JitNodeKind::Observer => {
                        if trigger_observers && has_observers {
                            self.schedule(nid, 2, 0, 1); // ObserverOn
                        }
                    }
                    _ => {}
                }
            }
            std::mem::swap(&mut self.dirty_buf, &mut self.next_dirty_buf);
        }
    }

    #[inline]
    pub fn step_tick(&mut self) {
        self.gt += 1;
        let slot = (self.gt as usize) & WHEEL_MASK;
        let slot_bit = 1u64 << slot;
        if (self.wheel_mask & slot_bit) == 0 {
            return;
        }
        self.wheel_mask &= !slot_bit;
        let mut due = std::mem::take(&mut self.wheel[slot]);
        if due.len() > 1 {
            due.sort_unstable_by(|a, b| a.prio.cmp(&b.prio).then_with(|| a.seq.cmp(&b.seq)));
        }

        self.dirty_buf.clear();
        for item in due.iter().copied() {
            let i = item.node as usize;
            self.pending_mask[i] &= !(1u8 << item.action);
            match item.action {
                0 => match self.program.nodes[i].kind {
                    JitNodeKind::Repeater { delay_gt, into_diode } => {
                        let locked = (self.states[i] & 2) != 0 && self.program.rules.repeater_locking;
                        if locked {
                            continue;
                        }
                        let has_in = self.compute_rear(i) > 0;
                        let powered = self.outputs[i] > 0;
                        if powered && !has_in {
                            self.outputs[i] = 0;
                            self.states[i] &= !1;
                            self.queue_out_to_dirty(item.node);
                        } else if !powered {
                            self.outputs[i] = 15;
                            self.states[i] |= 1;
                            if !has_in {
                                let prio = if into_diode { -3 } else { -2 };
                                self.schedule(item.node, delay_gt as u64, prio, 0);
                            }
                            self.queue_out_to_dirty(item.node);
                        }
                    }
                    JitNodeKind::Comparator { subtract, .. } => {
                        let desired = self.compute_comparator_desired(i, subtract);
                        if desired != self.outputs[i] {
                            let bs_changed = (self.outputs[i] > 0) != (desired > 0);
                            self.outputs[i] = desired;
                            let neigh = &self.program.nodes[i].out_neighbors;
                            for &dst in neigh {
                                if !bs_changed
                                    && matches!(self.program.nodes[dst as usize].kind, JitNodeKind::Observer)
                                {
                                    continue;
                                }
                                let di = dst as usize;
                                if self.dirty_flag[di] == 0 {
                                    self.dirty_flag[di] = 1;
                                    self.dirty_buf.push(dst);
                                }
                            }
                        }
                    }
                    JitNodeKind::Torch => {
                        let sup_pow = self.compute_rear(i) > 0;
                        let lit = self.outputs[i] > 0;
                        if lit && sup_pow {
                            self.outputs[i] = 0;
                            self.states[i] = 0;
                            self.queue_out_to_dirty(item.node);
                        } else if !lit && !sup_pow {
                            self.outputs[i] = 15;
                            self.states[i] = 1;
                            self.queue_out_to_dirty(item.node);
                        }
                    }
                    _ => {}
                },
                1 => {
                    // ObserverOn
                    if self.outputs[i] == 0 {
                        self.outputs[i] = 15;
                        self.states[i] = 1;
                        self.schedule(item.node, 2, 0, 2); // ObserverOff
                        self.queue_out_to_dirty(item.node);
                    }
                }
                2 => {
                    // ObserverOff
                    if self.outputs[i] > 0 {
                        self.outputs[i] = 0;
                        self.states[i] = 0;
                        self.queue_out_to_dirty(item.node);
                    }
                }
                3 => {
                    // LampOff
                    if self.states[i] != 0 && self.compute_rear(i) == 0 {
                        self.states[i] = 0;
                        self.queue_out_to_dirty(item.node);
                    }
                }
                4 => {
                    // ButtonRelease
                    if self.outputs[i] > 0 {
                        self.outputs[i] = 0;
                        self.states[i] = 0;
                        self.queue_out_to_dirty(item.node);
                    }
                }
                _ => {}
            }
        }
        due.clear();
        self.wheel[slot] = due;
        if !self.dirty_buf.is_empty() {
            self.propagate_dirty(true);
        }
    }

    #[inline]
    fn queue_out_to_dirty(&mut self, src: u32) {
        let neigh = &self.program.nodes[src as usize].out_neighbors;
        for &dst in neigh {
            let di = dst as usize;
            if self.dirty_flag[di] == 0 {
                self.dirty_flag[di] = 1;
                self.dirty_buf.push(dst);
            }
        }
    }

    pub fn step_ticks(&mut self, mut n: u64) {
        while n > 0 {
            if self.wheel_mask == 0 {
                self.gt += n;
                return;
            }
            let next_slot = ((self.gt + 1) as u32) & 63;
            let skip = self.wheel_mask.rotate_right(next_slot).trailing_zeros() as u64;
            if skip >= n {
                self.gt += n;
                return;
            }
            if skip > 0 {
                self.gt += skip;
                n -= skip;
            }
            self.step_tick();
            n -= 1;
        }
    }

    pub fn read_outputs(&self) -> BTreeMap<String, u8> {
        let mut map = BTreeMap::new();
        for (name, reader, kind) in &self.program.output_ports {
            let raw = match reader {
                CompiledPortRead::NodeOutput(nid) => self.outputs[*nid as usize],
                CompiledPortRead::NodeLitBit(nid) => {
                    if (self.states[*nid as usize] & 1) != 0 {
                        15
                    } else {
                        0
                    }
                }
                CompiledPortRead::DustEdges(edges) => {
                    let mut best = 0u8;
                    for &(src, atten, f15) in edges {
                        let v = eval_edge(self.outputs[src as usize], atten, f15);
                        if v > best {
                            best = v;
                        }
                    }
                    best
                }
                CompiledPortRead::Constant(c) => *c,
            };
            let val = match kind {
                PortKind::Analog => raw,
                PortKind::Digital | PortKind::BlockState => if raw > 0 { 1 } else { 0 },
            };
            map.insert(name.clone(), val);
        }
        map
    }
}

/// Cross-check a compiled JIT circuit against the full 3D voxel `Simulator` AND benchmark exact speedup!
pub fn verify_and_benchmark_jit(
    circuit: &Circuit,
    version: MinecraftVersion,
    bench_ticks: u64,
) -> JitBenchmarkReport {
    let outcome = compile_circuit(circuit, version);
    let Some(prog) = outcome.compiled else {
        return JitBenchmarkReport {
            compiled: false,
            reason: outcome.reason,
            node_count: 0,
            edge_count: 0,
            collapsed_dust: 0,
            ticks_benchmarked: 0,
            voxel_tps: 0.0,
            jit_tps: 0.0,
            speedup_x: 0.0,
            bit_exact: false,
            checks_passed: 0,
            checks_total: 0,
        };
    };

    let node_count = prog.nodes.len();
    let edge_count = prog.edge_count;
    let collapsed_dust = prog.collapsed_dust_count;

    // 1. Equivalence verification across up to 16 deterministic input patterns!
    let mut voxel_v = Simulator::from_circuit_version(circuit, version);
    let mut jit_v = CompiledSim::from_compiled(prog.clone());
    voxel_v.step_ticks(24);
    jit_v.step_ticks(24);

    let mut checks_total = 1usize;
    let mut checks_passed = usize::from(voxel_v.read_outputs() == jit_v.read_outputs());

    let n_in = circuit.inputs.len();
    if n_in > 0 {
        let trials = (1usize << n_in.min(4)).min(16);
        for pat in 0..trials {
            for (bit, inp) in circuit.inputs.iter().enumerate() {
                let val = if inp.kind == PortKind::Analog {
                    (((pat >> (bit % 4)) & 1) as u8) * 10 + (((pat + bit) % 5) as u8)
                } else {
                    ((pat >> (bit % 4)) & 1) as u8
                };
                let _ = voxel_v.set_input(&inp.name, val);
                let _ = jit_v.set_input(&inp.name, val);
            }
            voxel_v.step_ticks(24);
            jit_v.step_ticks(24);
            checks_total += 1;
            if voxel_v.read_outputs() == jit_v.read_outputs() {
                checks_passed += 1;
            }
        }
    }

    // 2. Active-switching benchmark (toggling input 0 every 8 GT so real work happens!)
    let ticks = bench_ticks.max(200);

    #[cfg(not(target_arch = "wasm32"))]
    let (voxel_tps, jit_tps) = {
        use std::time::Instant;
        let voxel_ticks = ticks.min(2000);
        let mut vsim = Simulator::from_circuit_version(circuit, version);
        let first_in = circuit.inputs.first().map(|p| p.name.clone());

        let t0 = Instant::now();
        for t in 0..voxel_ticks {
            if let Some(ref nm) = first_in {
                if t % 8 == 0 {
                    let _ = vsim.set_input(nm, ((t / 8) % 2) as u8);
                }
            }
            vsim.step_tick();
        }
        let dt_v = t0.elapsed().as_secs_f64().max(1e-9);

        let mut jsim = CompiledSim::from_compiled(prog);
        let t1 = Instant::now();
        for t in 0..ticks {
            if let Some(ref nm) = first_in {
                if t % 8 == 0 {
                    let _ = jsim.set_input(nm, ((t / 8) % 2) as u8);
                }
            }
            jsim.step_tick();
        }
        let dt_j = t1.elapsed().as_secs_f64().max(1e-9);
        (voxel_ticks as f64 / dt_v, ticks as f64 / dt_j)
    };

    #[cfg(target_arch = "wasm32")]
    let (voxel_tps, jit_tps) = {
        // In wasm32 (without std::time::Instant), JS measures wall-clock time around `jit_step`!
        let mut jsim = CompiledSim::from_compiled(prog);
        jsim.step_ticks(ticks.min(4000));
        (0.0, 0.0)
    };

    let speedup_x = if voxel_tps > 0.0 { jit_tps / voxel_tps } else { 0.0 };

    JitBenchmarkReport {
        compiled: true,
        reason: "compiled static signal graph".into(),
        node_count,
        edge_count,
        collapsed_dust,
        ticks_benchmarked: ticks,
        voxel_tps,
        jit_tps,
        speedup_x,
        bit_exact: checks_passed == checks_total,
        checks_passed,
        checks_total,
    }
}
