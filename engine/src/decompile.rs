//! Build-to-Code Decompiler for RSEngineMC.
//!
//! Analyzes any 3D Minecraft build (combinational redstone logic, 0..15 analog comparator math,
//! sequential flip-flops/latches, mechanical piston doors/contraptions, storage-tech sorters &
//! shulker loaders, clocks/oscillators, physics contraptions, or architectural builds) directly
//! through the Rust simulation core and emits clean, human-readable code in 5 formats:
//!   - `pseudocode`: plain-English explanation of behavior, timing, mechanics & signal flow
//!   - `python`:     clean executable Python function/class matching the build's behavior
//!   - `javascript`: clean ES module function/class
//!   - `verilog`:    synthesizable Verilog-2001 HDL module
//!   - `dsl`:        grouped, readable RSEngineMC `CircuitBuilder` Python script (3D box-merged)

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use crate::compiler::{compile_circuit, JitNodeKind};
use crate::sim::{SimEvent, Simulator};
use crate::types::*;
use crate::versions::MinecraftVersion;

#[derive(Debug, Clone)]
pub struct DecompiledEquation {
    pub output: String,
    pub plain_expr: String,
    pub python_expr: String,
    pub js_expr: String,
    pub verilog_expr: String,
    pub latency_gt: u64,
    pub analog: bool,
}

#[derive(Debug, Clone)]
pub struct SignalFlowStep {
    pub label: String,
    pub kind: String,
    pub pos: Pos,
    pub delay_gt: u64,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct DecompileReport {
    pub name: String,
    pub kind: String,
    pub kind_label: String,
    pub headline: String,
    pub version: String,
    pub block_count: usize,
    pub redstone_count: usize,
    pub latency_gt: u64,
    pub period_gt: Option<u64>,
    pub inputs: Vec<(String, Pos, String)>,
    pub outputs: Vec<(String, Pos, String)>,
    pub equations: Vec<DecompiledEquation>,
    pub notes: Vec<String>,
    pub signal_steps: Vec<SignalFlowStep>,
    pub pseudocode: String,
    pub python: String,
    pub javascript: String,
    pub verilog: String,
    pub dsl: String,
}

#[derive(Debug, Clone)]
enum BehaviorModel {
    Combinational {
        equations: Vec<DecompiledEquation>,
        max_latency_gt: u64,
    },
    Analog {
        equations: Vec<DecompiledEquation>,
        max_latency_gt: u64,
    },
    SequentialTff {
        input: String,
        output: String,
        pulse_gt: u64,
        mechanism: String,
    },
    SequentialSrLatch {
        set_port: String,
        reset_port: String,
        q_port: String,
        qn_port: Option<String>,
    },
    SequentialDLatch {
        data_port: String,
        clk_port: String,
        q_port: String,
    },
    SequentialGeneric {
        transitions: Vec<String>,
    },
    Clock {
        period_gt: u64,
        monitored: Vec<String>,
    },
    StorageTech {
        summary_lines: Vec<String>,
    },
    Mechanical {
        moved_summary: Vec<String>,
        equations: Vec<DecompiledEquation>,
    },
    Architectural,
}

fn sanitize_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else if ch == '-' || ch == ' ' {
            out.push('_');
        }
    }
    if out.is_empty() {
        return fallback.to_string();
    }
    if out.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        out.insert(0, '_');
    }
    out
}

fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split(|c: char| !c.is_ascii_alphanumeric()) {
        if part.is_empty() {
            continue;
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            for c in chars {
                out.push(c.to_ascii_lowercase());
            }
        }
    }
    if out.is_empty() {
        "RedstoneBuild".to_string()
    } else if out.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        format!("Build{}", out)
    } else {
        out
    }
}

fn to_snake_case(raw: &str) -> String {
    let s = sanitize_ident(raw, "redstone_build").to_ascii_lowercase();
    if s.is_empty() {
        "redstone_build".into()
    } else {
        s
    }
}

fn auto_settle_ticks(c: &Circuit) -> u64 {
    let diode_budget: u64 = c
        .blocks
        .values()
        .map(|b| match b {
            Block::Repeater { delay, .. } => (*delay as u64).clamp(1, 4) * 2,
            Block::Comparator { .. } | Block::Torch { .. } | Block::Observer { .. } => 2,
            _ => 0,
        })
        .sum();
    (diode_budget + 14).clamp(24, 140)
}

fn is_redstone_component(b: &Block) -> bool {
    matches!(
        b,
        Block::Dust { .. }
            | Block::Torch { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Observer { .. }
            | Block::Piston { .. }
            | Block::PistonHead { .. }
            | Block::Lamp { .. }
            | Block::CopperBulb { .. }
            | Block::Lever { .. }
            | Block::Button { .. }
            | Block::Hopper { .. }
            | Block::Dropper { .. }
            | Block::Dispenser { .. }
            | Block::NoteBlock { .. }
            | Block::Target { .. }
            | Block::RedstoneBlock
            | Block::Rail { .. }
            | Block::Trapdoor { .. }
            | Block::Door { .. }
            | Block::FenceGate { .. }
            | Block::PressurePlate { .. }
            | Block::Tripwire { .. }
            | Block::SculkSensor { .. }
            | Block::DaylightDetector { .. }
            | Block::Tnt
    )
}

fn block_human_label(b: &Block) -> String {
    match b {
        Block::Lever { .. } => "Lever".into(),
        Block::Button { wood, .. } => if *wood { "Oak Button" } else { "Stone Button" }.into(),
        Block::Dust { .. } => "Redstone Dust".into(),
        Block::Torch { attached, .. } => {
            if matches!(attached, Dir::Down) { "Redstone Torch".into() } else { "Wall Redstone Torch".into() }
        }
        Block::Repeater { delay, .. } => format!("Repeater ({}t / {} GT)", delay, (*delay as u64) * 2),
        Block::Comparator { mode, .. } => format!("Comparator ({})", mode.as_str()),
        Block::Observer { facing, .. } => format!("Observer (facing {})", facing.as_str()),
        Block::Piston { sticky, facing, .. } => {
            format!("{} (facing {})", if *sticky { "Sticky Piston" } else { "Piston" }, facing.as_str())
        }
        Block::Lamp { .. } => "Redstone Lamp".into(),
        Block::CopperBulb { .. } => "Copper Bulb".into(),
        Block::RedstoneBlock => "Redstone Block".into(),
        Block::Target { .. } => "Target Block".into(),
        Block::Hopper { facing, .. } => format!("Hopper (facing {})", facing.as_str()),
        Block::Dropper { facing, .. } => format!("Dropper (facing {})", facing.as_str()),
        Block::Dispenser { facing, .. } => format!("Dispenser (facing {})", facing.as_str()),
        Block::Container { kind, .. } => match kind {
            ContainerKind::Barrel => "Barrel".into(),
            ContainerKind::Chest => "Chest".into(),
            ContainerKind::Furnace => "Furnace".into(),
            ContainerKind::Lectern => "Lectern".into(),
            ContainerKind::Composter => "Composter".into(),
            ContainerKind::Cauldron => "Cauldron".into(),
            ContainerKind::Crafter => "Crafter".into(),
            ContainerKind::ShulkerBox => "Shulker Box".into(),
            ContainerKind::Shelf => "Shelf".into(),
            ContainerKind::CopperChest => "Copper Chest".into(),
        },
        Block::NoteBlock { .. } => "Note Block".into(),
        Block::SculkSensor { calibrated, .. } => {
            if *calibrated { "Calibrated Sculk Sensor" } else { "Sculk Sensor" }.into()
        }
        Block::DaylightDetector { inverted, .. } => {
            if *inverted { "Daylight Detector (inverted)" } else { "Daylight Detector" }.into()
        }
        Block::PressurePlate { kind, .. } => kind.as_str().replace('_', " "),
        Block::Tnt => "TNT".into(),
        _ => b.kind_name().replace('_', " "),
    }
}

/// Ensure the circuit has usable ports (preserving declared ones, auto-detecting if none exist).
fn with_effective_ports(circuit: &Circuit) -> Circuit {
    let mut c = circuit.clone();
    if c.inputs.is_empty() {
        let mut idx = 0usize;
        for (&pos, blk) in &circuit.blocks {
            match blk {
                Block::Lever { .. } | Block::Button { .. } => {
                    let name = if idx < 26 {
                        ((b'A' + idx as u8) as char).to_string()
                    } else {
                        format!("IN{}", idx)
                    };
                    c.add_input(name, pos, PortKind::Digital);
                    idx += 1;
                }
                Block::Container { kind: ContainerKind::Lectern, .. } => {
                    let name = if idx < 26 {
                        ((b'A' + idx as u8) as char).to_string()
                    } else {
                        format!("IN{}", idx)
                    };
                    c.add_input(name, pos, PortKind::Analog);
                    idx += 1;
                }
                _ => {}
            }
        }
    }
    if c.outputs.is_empty() {
        let mut idx = 0usize;
        for (&pos, blk) in &circuit.blocks {
            if matches!(blk, Block::Lamp { .. } | Block::CopperBulb { .. }) {
                let name = if idx == 0 { "Y".into() } else { format!("Y{}", idx) };
                c.add_output(name, pos, PortKind::Digital);
                idx += 1;
            }
        }
        if c.outputs.is_empty() {
            for (&pos, blk) in &circuit.blocks {
                match blk {
                    Block::NoteBlock { .. } | Block::Door { .. } | Block::Trapdoor { .. } => {
                        let name = if idx == 0 { "Y".into() } else { format!("Y{}", idx) };
                        c.add_output(name, pos, PortKind::Digital);
                        idx += 1;
                    }
                    Block::Comparator { .. } => {
                        let name = if idx == 0 { "OUT_SS".into() } else { format!("OUT{}_SS", idx) };
                        c.add_output(name, pos, PortKind::Analog);
                        idx += 1;
                    }
                    _ => {}
                }
                if idx >= 4 {
                    break;
                }
            }
        }
    }
    c
}

// ============================================================================
// Exact Boolean Expression Minimizer (Canonical Gates + Quine-McCluskey SOP)
// ============================================================================

#[derive(Debug, Clone)]
struct BoolExprSet {
    plain: String,
    python: String,
    js: String,
    verilog: String,
}

fn synthesize_boolean_expr(in_names: &[String], table: &[u8]) -> BoolExprSet {
    let n = in_names.len();
    let total = 1usize << n;
    let ones: Vec<usize> = (0..total).filter(|&i| table[i] != 0).collect();

    if ones.is_empty() {
        return BoolExprSet {
            plain: "OFF (0)".into(),
            python: "0".into(),
            js: "0".into(),
            verilog: "1'b0".into(),
        };
    }
    if ones.len() == total {
        return BoolExprSet {
            plain: "ON (1)".into(),
            python: "1".into(),
            js: "1".into(),
            verilog: "1'b1".into(),
        };
    }

    // 1-input canonical patterns
    if n == 1 {
        let a = &in_names[0];
        if table[0] == 0 && table[1] == 1 {
            return BoolExprSet {
                plain: a.clone(),
                python: format!("int(bool({}))", a),
                js: format!("({} ? 1 : 0)", a),
                verilog: a.clone(),
            };
        }
        if table[0] == 1 && table[1] == 0 {
            return BoolExprSet {
                plain: format!("NOT {}", a),
                python: format!("int(not {})", a),
                js: format!("({} ? 0 : 1)", a),
                verilog: format!("~{}", a),
            };
        }
    }

    // 2-input canonical gate patterns (table index: bit0 = in[0], bit1 = in[1])
    if n == 2 {
        let a = &in_names[0];
        let b = &in_names[1];
        let mask = (table[0] & 1)
            | ((table[1] & 1) << 1)
            | ((table[2] & 1) << 2)
            | ((table[3] & 1) << 3);
        let hit = match mask {
            0b1000 => Some((
                format!("{} AND {}", a, b),
                format!("int(bool({}) and bool({}))", a, b),
                format!("(({} && {}) ? 1 : 0)", a, b),
                format!("{} & {}", a, b),
            )),
            0b1110 => Some((
                format!("{} OR {}", a, b),
                format!("int(bool({}) or bool({}))", a, b),
                format!("(({} || {}) ? 1 : 0)", a, b),
                format!("{} | {}", a, b),
            )),
            0b0110 => Some((
                format!("{} XOR {}", a, b),
                format!("int(bool({}) ^ bool({}))", a, b),
                format!("((Boolean({}) !== Boolean({})) ? 1 : 0)", a, b),
                format!("{} ^ {}", a, b),
            )),
            0b0111 => Some((
                format!("NOT ({} AND {})  [NAND]", a, b),
                format!("int(not (bool({}) and bool({})))", a, b),
                format!("(!({} && {}) ? 1 : 0)", a, b),
                format!("~({} & {})", a, b),
            )),
            0b0001 => Some((
                format!("NOT ({} OR {})  [NOR]", a, b),
                format!("int(not (bool({}) or bool({})))", a, b),
                format!("(!({} || {}) ? 1 : 0)", a, b),
                format!("~({} | {})", a, b),
            )),
            0b1001 => Some((
                format!("{} XNOR {}", a, b),
                format!("int(bool({}) == bool({}))", a, b),
                format!("((Boolean({}) === Boolean({})) ? 1 : 0)", a, b),
                format!("~({} ^ {})", a, b),
            )),
            0b1010 => Some((
                a.clone(),
                format!("int(bool({}))", a),
                format!("({} ? 1 : 0)", a),
                a.clone(),
            )),
            0b0101 => Some((
                format!("NOT {}", a),
                format!("int(not {})", a),
                format!("({} ? 0 : 1)", a),
                format!("~{}", a),
            )),
            0b1100 => Some((
                b.clone(),
                format!("int(bool({}))", b),
                format!("({} ? 1 : 0)", b),
                b.clone(),
            )),
            0b0011 => Some((
                format!("NOT {}", b),
                format!("int(not {})", b),
                format!("({} ? 0 : 1)", b),
                format!("~{}", b),
            )),
            0b0010 => Some((
                format!("{} AND NOT {}", a, b),
                format!("int(bool({}) and not {})", a, b),
                format!("(({} && !{}) ? 1 : 0)", a, b),
                format!("{} & ~{}", a, b),
            )),
            0b0100 => Some((
                format!("NOT {} AND {}", a, b),
                format!("int(not {} and bool({}))", a, b),
                format!("((!{} && {}) ? 1 : 0)", a, b),
                format!("~{} & {}", a, b),
            )),
            0b1011 => Some((
                format!("{} OR NOT {}", a, b),
                format!("int(bool({}) or not {})", a, b),
                format!("(({} || !{}) ? 1 : 0)", a, b),
                format!("{} | ~{}", a, b),
            )),
            0b1101 => Some((
                format!("NOT {} OR {}", a, b),
                format!("int(not {} or bool({}))", a, b),
                format!("((!{} || {}) ? 1 : 0)", a, b),
                format!("~{} | {}", a, b),
            )),
            _ => None,
        };
        if let Some((plain, python, js, verilog)) = hit {
            return BoolExprSet { plain, python, js, verilog };
        }
    }

    // 3-input common ALU / Mux patterns
    if n == 3 {
        let a = &in_names[0];
        let b = &in_names[1];
        let c = &in_names[2];
        let is_xor3 = (0..8).all(|i| table[i] == (((i & 1) ^ ((i >> 1) & 1) ^ ((i >> 2) & 1)) as u8));
        if is_xor3 {
            return BoolExprSet {
                plain: format!("{} XOR {} XOR {}", a, b, c),
                python: format!("int(bool({}) ^ bool({}) ^ bool({}))", a, b, c),
                js: format!("((({} ? 1 : 0) ^ ({} ? 1 : 0) ^ ({} ? 1 : 0)))", a, b, c),
                verilog: format!("{} ^ {} ^ {}", a, b, c),
            };
        }
        let is_maj3 = (0..8).all(|i| {
            let pop = (i & 1) + ((i >> 1) & 1) + ((i >> 2) & 1);
            table[i] == if pop >= 2 { 1 } else { 0 }
        });
        if is_maj3 {
            return BoolExprSet {
                plain: format!("MAJORITY({}, {}, {})  [Full-Adder Carry]", a, b, c),
                python: format!("int((bool({}) + bool({}) + bool({})) >= 2)", a, b, c),
                js: format!("(((({} ? 1 : 0) + ({} ? 1 : 0) + ({} ? 1 : 0)) >= 2) ? 1 : 0)", a, b, c),
                verilog: format!("({a} & {b}) | ({c} & ({a} ^ {b}))"),
            };
        }
    }

    // General Quine-McCluskey prime implicant minimization for arbitrary n-input truth tables
    // Each implicant is (bits, mask) where mask bit=1 means "don't care".
    let mut current: BTreeSet<(usize, usize)> = ones.iter().map(|&m| (m, 0usize)).collect();
    let mut primes: BTreeSet<(usize, usize)> = BTreeSet::new();
    while !current.is_empty() {
        let mut next: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut combined: BTreeSet<(usize, usize)> = BTreeSet::new();
        let vec_cur: Vec<(usize, usize)> = current.iter().copied().collect();
        for i in 0..vec_cur.len() {
            for j in (i + 1)..vec_cur.len() {
                let (b1, m1) = vec_cur[i];
                let (b2, m2) = vec_cur[j];
                if m1 == m2 {
                    let diff = (b1 ^ b2) & !m1;
                    if diff.count_ones() == 1 {
                        next.insert((b1 & !diff, m1 | diff));
                        combined.insert(vec_cur[i]);
                        combined.insert(vec_cur[j]);
                    }
                }
            }
        }
        for imp in current {
            if !combined.contains(&imp) {
                primes.insert(imp);
            }
        }
        current = next;
    }

    // Greedy set cover of minterms
    let mut uncovered: BTreeSet<usize> = ones.iter().copied().collect();
    let mut selected: Vec<(usize, usize)> = Vec::new();
    let prime_list: Vec<(usize, usize)> = primes.into_iter().collect();
    while !uncovered.is_empty() {
        let mut best_imp = None;
        let mut best_cov = 0usize;
        for &imp in &prime_list {
            let cov = uncovered.iter().filter(|&&m| (m & !imp.1) == (imp.0 & !imp.1)).count();
            if cov > best_cov {
                best_cov = cov;
                best_imp = Some(imp);
            }
        }
        let Some(chosen) = best_imp else { break; };
        selected.push(chosen);
        uncovered.retain(|&m| (m & !chosen.1) != (chosen.0 & !chosen.1));
    }

    let fmt_term = |imp: (usize, usize), mode: &str| -> String {
        let mut lits = Vec::new();
        for bit in 0..n {
            if (imp.1 & (1 << bit)) != 0 {
                continue;
            }
            let pos = (imp.0 & (1 << bit)) != 0;
            let v = &in_names[bit];
            match mode {
                "plain" => lits.push(if pos { v.clone() } else { format!("NOT {}", v) }),
                "py" => lits.push(if pos { format!("bool({})", v) } else { format!("not {}", v) }),
                "js" => lits.push(if pos { format!("Boolean({})", v) } else { format!("!{}", v) }),
                _ => lits.push(if pos { v.clone() } else { format!("~{}", v) }),
            }
        }
        if lits.is_empty() {
            return match mode { "v" => "1'b1".into(), _ => "1".into() };
        }
        let joiner = match mode {
            "plain" => " AND ",
            "py" => " and ",
            "js" => " && ",
            _ => " & ",
        };
        if lits.len() == 1 {
            lits.pop().unwrap()
        } else {
            format!("({})", lits.join(joiner))
        }
    };

    let plain = selected.iter().map(|&i| fmt_term(i, "plain")).collect::<Vec<_>>().join(" OR ");
    let py_raw = selected.iter().map(|&i| fmt_term(i, "py")).collect::<Vec<_>>().join(" or ");
    let js_raw = selected.iter().map(|&i| fmt_term(i, "js")).collect::<Vec<_>>().join(" || ");
    let v_raw = selected.iter().map(|&i| fmt_term(i, "v")).collect::<Vec<_>>().join(" | ");

    BoolExprSet {
        plain,
        python: format!("int({})", py_raw),
        js: format!("(({}) ? 1 : 0)", js_raw),
        verilog: v_raw,
    }
}

// ============================================================================
// Behavioral Analysis & Signal-Flow Extraction
// ============================================================================

fn analyze_storage_notes(c: &Circuit) -> Vec<String> {
    let mut notes = Vec::new();
    for (&pos, blk) in &c.blocks {
        if let Block::Hopper { facing, locked, .. } = blk {
            let target_pos = pos.offset(*facing);
            let target_lbl = c
                .blocks
                .get(&target_pos)
                .map(block_human_label)
                .unwrap_or_else(|| "Air".into());
            if let Some(inv) = c.inventories.get(&pos) {
                let non_empty: Vec<_> = inv.slots.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|st| (i, st))).collect();
                if inv.slots.len() == 5 && non_empty.len() == 5 {
                    let s0 = non_empty[0].1;
                    let fillers_match = non_empty[1..].iter().all(|(_, st)| st.count == 1 && st.item != s0.item);
                    if fillers_match {
                        notes.push(format!(
                            "Item filter at ({},{},{}): holds {}x '{}' + 4 filler slots (idle signal = {}) -> drains into {} at ({},{},{}) when unlocked.",
                            pos.x, pos.y, pos.z,
                            s0.count, s0.item,
                            inv.comparator_signal(false),
                            target_lbl, target_pos.x, target_pos.y, target_pos.z
                        ));
                        continue;
                    }
                }
                notes.push(format!(
                    "Hopper at ({},{},{}) ({}, {} items, SS={}) -> feeds {} at ({},{},{}).",
                    pos.x, pos.y, pos.z,
                    if *locked { "initially locked" } else { "unlocked" },
                    inv.total_items(),
                    inv.comparator_signal(false),
                    target_lbl, target_pos.x, target_pos.y, target_pos.z
                ));
            } else {
                notes.push(format!(
                    "Hopper at ({},{},{}) ({}) -> feeds {} at ({},{},{}).",
                    pos.x, pos.y, pos.z,
                    if *locked { "initially locked" } else { "unlocked" },
                    target_lbl, target_pos.x, target_pos.y, target_pos.z
                ));
            }
        } else if let Block::Container { kind: ContainerKind::ShulkerBox, .. } = blk {
            let items = c.inventories.get(&pos).map(|iv| iv.total_items()).unwrap_or(0);
            let sig = c.inventories.get(&pos).map(|iv| iv.comparator_signal(false)).unwrap_or(0);
            notes.push(format!(
                "Shulker Box at ({},{},{}): {} items loaded (comparator SS={}/15; breaks into dropped item when pushed by piston).",
                pos.x, pos.y, pos.z, items, sig
            ));
        }
    }
    notes
}

fn analyze_piston_mechanics(c: &Circuit, version: MinecraftVersion, settle: u64) -> Vec<String> {
    let mut notes = Vec::new();
    let piston_count = c.blocks.values().filter(|b| matches!(b, Block::Piston { .. })).count();
    if piston_count == 0 {
        return notes;
    }
    let sticky_count = c.blocks.values().filter(|b| matches!(b, Block::Piston { sticky: true, .. })).count();
    let normal_count = piston_count - sticky_count;
    let slime_count = c.blocks.values().filter(|b| matches!(b, Block::Slime)).count();
    let honey_count = c.blocks.values().filter(|b| matches!(b, Block::Honey)).count();

    if slime_count > 0 || honey_count > 0 {
        notes.push(format!(
            "Piston structure uses {} Slime and {} Honey block(s) (Slime & Honey never stick to each other; push limit = 12 blocks).",
            slime_count, honey_count
        ));
    }

    // Probe each digital input to observe which real blocks move!
    for inp in c.inputs.iter().filter(|p| p.kind == PortKind::Digital).take(3) {
        let mut s0 = Simulator::from_circuit_version(c, version);
        let _ = s0.set_input(&inp.name, 0);
        s0.step_ticks(settle.min(30));

        let mut s1 = s0.clone();
        let _ = s1.set_input(&inp.name, 1);
        s1.step_ticks(settle.min(30));

        let mut extended_now = 0usize;
        let mut pushed_kinds: BTreeMap<String, usize> = BTreeMap::new();
        for (&pos, blk) in &s1.blocks {
            if matches!(blk, Block::Piston { extended: true, .. })
                && !matches!(s0.blocks.get(&pos), Some(Block::Piston { extended: true, .. }))
            {
                extended_now += 1;
            }
            if !matches!(blk, Block::PistonHead { .. } | Block::MovingPiston { .. } | Block::Dust { .. }) {
                let changed = match s0.blocks.get(&pos) {
                    None => true,
                    Some(prev) => prev.kind_name() != blk.kind_name(),
                };
                if changed {
                    *pushed_kinds.entry(blk.kind_name()).or_insert(0) += 1;
                }
            }
        }
        if extended_now > 0 {
            let mut s2 = s1.clone();
            let _ = s2.set_input(&inp.name, 0);
            s2.step_ticks(settle.min(30));
            let retracted = s2.blocks.values().filter(|b| matches!(b, Block::Piston { extended: false, .. })).count();
            let moved_desc: Vec<String> = pushed_kinds
                .iter()
                .map(|(k, v)| format!("{}x {}", v, k.replace('_', " ")))
                .collect();
            if moved_desc.is_empty() {
                notes.push(format!(
                    "When {} = ON: {} piston(s) extend (retract cleanly when {} = OFF).",
                    inp.name, extended_now, inp.name
                ));
            } else {
                notes.push(format!(
                    "When {} = ON: {} piston(s) push {} ({} piston(s) retracted after {} = OFF).",
                    inp.name, extended_now, moved_desc.join(", "), retracted, inp.name
                ));
            }
        }
    }
    if notes.is_empty() {
        notes.push(format!(
            "Contains {} Sticky Piston(s) and {} Normal Piston(s).",
            sticky_count, normal_count
        ));
    }
    notes
}

fn extract_signal_steps(c: &Circuit, version: MinecraftVersion) -> Vec<SignalFlowStep> {
    let mut steps = Vec::new();
    let outcome = compile_circuit(c, version);
    if let Some(prog) = outcome.compiled {
        // BFS topological walk starting from input/emitter nodes!
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        for &(ref name, nid, _) in &prog.input_ports {
            if visited.insert(nid) {
                queue.push_back((nid, Some(name.clone())));
            }
        }
        if queue.is_empty() {
            for n in &prog.nodes {
                if matches!(n.kind, JitNodeKind::Lever | JitNodeKind::Button { .. } | JitNodeKind::RedstoneBlock | JitNodeKind::Container { .. } | JitNodeKind::Observer) {
                    if visited.insert(n.id) {
                        queue.push_back((n.id, None));
                    }
                }
            }
        }
        let mut out_names_by_pos: HashMap<Pos, String> = HashMap::new();
        for p in &c.outputs {
            out_names_by_pos.insert(p.pos, p.name.clone());
        }

        while let Some((nid, port_name)) = queue.pop_front() {
            let n = &prog.nodes[nid as usize];
            let delay_gt = match n.kind {
                JitNodeKind::Repeater { delay_gt, .. } => delay_gt as u64,
                JitNodeKind::Comparator { .. } | JitNodeKind::Torch | JitNodeKind::Observer => 2,
                JitNodeKind::CopperBulb => 1,
                _ => 0,
            };
            let blk_lbl = c
                .blocks
                .get(&n.pos)
                .map(block_human_label)
                .unwrap_or_else(|| "Component".into());
            let role_tag = if let Some(pn) = &port_name {
                format!("Input {} ({})", pn, blk_lbl)
            } else if let Some(on) = out_names_by_pos.get(&n.pos) {
                format!("Output {} ({})", on, blk_lbl)
            } else {
                blk_lbl
            };
            let kind = if port_name.is_some() {
                "input"
            } else if out_names_by_pos.contains_key(&n.pos) {
                "output"
            } else {
                "stage"
            };
            let mut detail_parts = Vec::new();
            if delay_gt > 0 {
                detail_parts.push(format!("+{} GT", delay_gt));
            }
            if !n.out_neighbors.is_empty() {
                detail_parts.push(format!("drives {} node{}", n.out_neighbors.len(), if n.out_neighbors.len() == 1 { "" } else { "s" }));
            }
            steps.push(SignalFlowStep {
                label: role_tag,
                kind: kind.into(),
                pos: n.pos,
                delay_gt,
                detail: detail_parts.join(" · "),
            });
            for &dst in &n.out_neighbors {
                if visited.insert(dst) {
                    queue.push_back((dst, None));
                }
            }
            if steps.len() >= 24 {
                break;
            }
        }
        return steps;
    }

    // Fallback for dynamic builds (pistons, hoppers, fluids, TNT, sculk): list key ordered components!
    let mut in_map: HashMap<Pos, String> = HashMap::new();
    for p in &c.inputs {
        in_map.insert(p.pos, p.name.clone());
    }
    let mut out_map: HashMap<Pos, String> = HashMap::new();
    for p in &c.outputs {
        out_map.insert(p.pos, p.name.clone());
    }
    for (&pos, blk) in &c.blocks {
        if !is_redstone_component(blk) && !matches!(blk, Block::Container { .. }) {
            continue;
        }
        if matches!(blk, Block::Dust { .. }) {
            continue;
        }
        let delay_gt = match blk {
            Block::Repeater { delay, .. } => (*delay as u64) * 2,
            Block::Comparator { .. } | Block::Torch { .. } | Block::Observer { .. } => 2,
            Block::Piston { .. } => 3,
            Block::Hopper { .. } => 8,
            _ => 0,
        };
        let (kind, label) = if let Some(nm) = in_map.get(&pos) {
            ("input", format!("Input {} ({})", nm, block_human_label(blk)))
        } else if let Some(nm) = out_map.get(&pos) {
            ("output", format!("Output {} ({})", nm, block_human_label(blk)))
        } else {
            ("stage", block_human_label(blk))
        };
        steps.push(SignalFlowStep {
            label,
            kind: kind.into(),
            pos,
            delay_gt,
            detail: if delay_gt > 0 { format!("{} GT", delay_gt) } else { String::new() },
        });
        if steps.len() >= 24 {
            break;
        }
    }
    steps
}

fn analyze_behavior(
    c: &Circuit,
    version: MinecraftVersion,
    settle: u64,
    storage_notes: &[String],
    piston_notes: &[String],
) -> (BehaviorModel, u64, Option<u64>) {
    let has_hoppers = c.blocks.values().any(|b| matches!(b, Block::Hopper { .. }));
    let has_pistons = c.blocks.values().any(|b| matches!(b, Block::Piston { .. }));
    let has_redstone = c.blocks.values().any(is_redstone_component);

    if !has_redstone {
        return (BehaviorModel::Architectural, 0, None);
    }

    let digital_in: Vec<&Port> = c.inputs.iter().filter(|p| p.kind == PortKind::Digital).collect();
    let analog_in: Vec<&Port> = c.inputs.iter().filter(|p| p.kind == PortKind::Analog).collect();
    let digital_out: Vec<&Port> = c.outputs.iter().filter(|p| p.kind == PortKind::Digital).collect();
    let analog_out: Vec<&Port> = c.outputs.iter().filter(|p| p.kind == PortKind::Analog).collect();

    // 1. Storage-Tech Pipeline (e.g., ImpulseSV Item Sorter, Unstackable Sorter, Shulker Box Loader)
    if has_hoppers && !storage_notes.is_empty() && (!c.inventories.is_empty() || c.inputs.is_empty()) {
        return (
            BehaviorModel::StorageTech {
                summary_lines: storage_notes.to_vec(),
            },
            8,
            None,
        );
    }

    // 2. Clock / Oscillator (zero inputs, periodic oscillation)
    if c.inputs.is_empty() {
        let has_pistons = c.blocks.values().any(|b| matches!(b, Block::Piston { .. }));
        let mut sim = Simulator::from_circuit_version(c, version);
        if has_pistons {
            sim = sim.with_trace(true);
        }
        let watch_pos: Vec<(String, Pos)> = if !c.outputs.is_empty() {
            c.outputs.iter().map(|p| (p.name.clone(), p.pos)).collect()
        } else {
            c.blocks
                .iter()
                .filter(|(_, b)| matches!(b, Block::Observer { .. } | Block::Torch { .. } | Block::Repeater { .. } | Block::Lamp { .. } | Block::Piston { .. }))
                .take(4)
                .map(|(&pos, b)| (block_human_label(b), pos))
                .collect()
        };
        let mut rising_edges: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        let mut prev_vals: BTreeMap<String, u8> = BTreeMap::new();
        for gt in 0..=48u64 {
            let trace_start = sim.trace.len();
            for (nm, pos) in &watch_pos {
                let v = match sim.blocks.get(pos) {
                    Some(Block::Lamp { lit }) | Some(Block::Torch { lit, .. }) | Some(Block::CopperBulb { lit, .. }) => *lit as u8,
                    Some(Block::Repeater { powered, .. }) | Some(Block::Observer { powered, .. }) => *powered as u8,
                    Some(Block::Piston { extended, .. }) => *extended as u8,
                    Some(Block::Dust { power, .. }) => (*power > 0) as u8,
                    Some(Block::Comparator { output, .. }) => (*output > 0) as u8,
                    _ => 0,
                };
                if let Some(&pv) = prev_vals.get(nm) {
                    if pv == 0 && v > 0 {
                        rising_edges.entry(nm.clone()).or_default().push(gt);
                    }
                }
                prev_vals.insert(nm.clone(), v);
            }
            sim.step_tick();
            if has_pistons && sim.trace.len() > trace_start {
                for (nm, pos) in &watch_pos {
                    let pulsed = sim.trace[trace_start..].iter().any(|ev| {
                        ev.pos == *pos && (ev.kind == "piston_extend" || ev.kind == "note_block")
                    });
                    if pulsed {
                        let list = rising_edges.entry(nm.clone()).or_default();
                        if list.last().copied() != Some(gt + 1) {
                            list.push(gt + 1);
                        }
                    }
                }
            }
        }
        let mut best_period: Option<u64> = None;
        let mut monitored = Vec::new();
        for (nm, edges) in &rising_edges {
            if edges.len() >= 2 {
                let d = edges[edges.len() - 1] - edges[edges.len() - 2];
                if d > 0 {
                    monitored.push(nm.clone());
                    best_period = Some(best_period.map_or(d, |cur| cur.min(d)));
                }
            }
        }
        if let Some(period) = best_period {
            return (BehaviorModel::Clock { period_gt: period, monitored }, period, Some(period));
        }
    }

    // 3. Analog 0..15 Transfer Function Probing
    if !analog_in.is_empty() && !analog_out.is_empty() && analog_in.len() <= 2 {
        let probes: Vec<(u8, u8)> = vec![(15, 0), (15, 5), (15, 10), (10, 15), (7, 7), (12, 4), (0, 0), (9, 3)];
        let mut eqs = Vec::new();
        let mut max_lat = 2u64;
        for outp in &analog_out {
            let mut results = Vec::new();
            for &(a, b) in &probes {
                let mut sim = Simulator::from_circuit_version(c, version);
                let _ = sim.set_input(&analog_in[0].name, a);
                if analog_in.len() > 1 {
                    let _ = sim.set_input(&analog_in[1].name, b);
                }
                let mut last_val = sim.read_output(&outp.name).unwrap_or(0);
                let mut change_gt = 0u64;
                for t in 1..=settle.min(30) {
                    sim.step_tick();
                    let cur = sim.read_output(&outp.name).unwrap_or(0);
                    if cur != last_val {
                        last_val = cur;
                        change_gt = t;
                    }
                }
                max_lat = max_lat.max(change_gt);
                results.push((a, b, last_val));
            }
            let a_nm = sanitize_ident(&analog_in[0].name, "A");
            let b_nm = if analog_in.len() > 1 { sanitize_ident(&analog_in[1].name, "B") } else { "0".into() };
            let is_sub = analog_in.len() == 2 && results.iter().all(|&(a, b, y)| y == a.saturating_sub(b));
            let is_cmp = analog_in.len() == 2 && results.iter().all(|&(a, b, y)| y == if a >= b { a } else { 0 });
            let is_pass = results.iter().all(|&(a, _, y)| y == a);
            let (plain, py, js, v) = if is_sub {
                (
                    format!("max(0, {} - {})  [0..15 Analog Subtract]", a_nm, b_nm),
                    format!("max(0, {} - {})", a_nm, b_nm),
                    format!("Math.max(0, {} - {})", a_nm, b_nm),
                    format!("({a_nm} > {b_nm}) ? ({a_nm} - {b_nm}) : 4'd0"),
                )
            } else if is_cmp {
                (
                    format!("{} if {} >= {} else 0  [0..15 Analog Compare]", a_nm, a_nm, b_nm),
                    format!("{} if {} >= {} else 0", a_nm, a_nm, b_nm),
                    format!("({} >= {} ? {} : 0)", a_nm, b_nm, a_nm),
                    format!("({a_nm} >= {b_nm}) ? {a_nm} : 4'd0"),
                )
            } else if is_pass {
                (
                    format!("{}  [0..15 Analog Buffer]", a_nm),
                    format!("max(0, min(15, {}))", a_nm),
                    format!("Math.max(0, Math.min(15, {}))", a_nm),
                    a_nm.clone(),
                )
            } else {
                let sample = results.iter().take(4).map(|(a, b, y)| format!("({},{})->{}", a, b, y)).collect::<Vec<_>>().join(", ");
                (
                    format!("analog_fn({}, {})  [samples: {}]", a_nm, b_nm, sample),
                    format!("max(0, min(15, {}))", a_nm),
                    format!("Math.max(0, Math.min(15, {}))", a_nm),
                    a_nm.clone(),
                )
            };
            eqs.push(DecompiledEquation {
                output: outp.name.clone(),
                plain_expr: plain,
                python_expr: py,
                js_expr: js,
                verilog_expr: v,
                latency_gt: max_lat,
                analog: true,
            });
        }
        return (BehaviorModel::Analog { equations: eqs, max_latency_gt: max_lat }, max_lat, None);
    }

    // 4. Digital Probing (Forward & Reverse sweep on single Simulator -> Combinational vs Sequential!)
    if !digital_in.is_empty() && digital_in.len() <= 5 && !digital_out.is_empty() {
        let n = digital_in.len();
        let total = 1usize << n;
        let in_names: Vec<String> = digital_in.iter().map(|p| sanitize_ident(&p.name, "IN")).collect();

        let mut sim = Simulator::from_circuit_version(c, version);
        sim.step_ticks(6);

        let mut fwd: Vec<Vec<u8>> = vec![vec![0; total]; digital_out.len()];
        let mut rev: Vec<Vec<u8>> = vec![vec![0; total]; digital_out.len()];
        let mut out_lat: Vec<u64> = vec![0; digital_out.len()];

        for idx in 0..total {
            let mut prev: Vec<u8> = digital_out
                .iter()
                .map(|o| (sim.read_output(&o.name).unwrap_or(0) > 0) as u8)
                .collect();
            for (bit, inp) in digital_in.iter().enumerate() {
                let val = ((idx >> bit) & 1) as u8;
                let _ = sim.set_input(&inp.name, val);
            }
            // Instant 0-GT outputs change immediately during Phase 5 of `set_input` (latency_gt = 0)!
            for (oi, o) in digital_out.iter().enumerate() {
                let cur = (sim.read_output(&o.name).unwrap_or(0) > 0) as u8;
                if cur != prev[oi] {
                    prev[oi] = cur;
                }
            }
            for t in 1..=settle {
                sim.step_tick();
                for (oi, o) in digital_out.iter().enumerate() {
                    let cur = (sim.read_output(&o.name).unwrap_or(0) > 0) as u8;
                    if cur != prev[oi] {
                        prev[oi] = cur;
                        out_lat[oi] = out_lat[oi].max(t);
                    }
                }
            }
            for (oi, &v) in prev.iter().enumerate() {
                fwd[oi][idx] = v;
            }
        }

        for idx in (0..total).rev() {
            for (bit, inp) in digital_in.iter().enumerate() {
                let val = ((idx >> bit) & 1) as u8;
                let _ = sim.set_input(&inp.name, val);
            }
            sim.step_ticks(settle);
            for (oi, o) in digital_out.iter().enumerate() {
                rev[oi][idx] = (sim.read_output(&o.name).unwrap_or(0) > 0) as u8;
            }
        }

        let mut fresh: Vec<Vec<u8>> = vec![vec![0; total]; digital_out.len()];
        for idx in 0..total {
            let mut fsim = Simulator::from_circuit_version(c, version);
            for (bit, inp) in digital_in.iter().enumerate() {
                let val = ((idx >> bit) & 1) as u8;
                let _ = fsim.set_input(&inp.name, val);
            }
            fsim.step_ticks(settle);
            for (oi, o) in digital_out.iter().enumerate() {
                fresh[oi][idx] = (fsim.read_output(&o.name).unwrap_or(0) > 0) as u8;
            }
        }

        let is_combinational = fwd == rev && fwd == fresh;

        // Check single-input pulse toggle (Copper Bulb TFF or Sticky Piston 2-GT block-spitting TFF!)
        if n == 1 && (!is_combinational || has_pistons) {
            let inp = &digital_in[0].name;
            let out = &digital_out[0].name;
            let pulse_candidates: &[u64] = if is_combinational { &[2u64] } else { &[4u64, 2u64] };
            for &pulse_gt in pulse_candidates {
                let mut ps = Simulator::from_circuit_version(c, version);
                let _ = ps.set_input(inp, 0);
                ps.step_ticks(10);
                let q0 = (ps.read_output(out).unwrap_or(0) > 0) as u8;
                let _ = ps.set_input(inp, 1);
                ps.step_ticks(pulse_gt);
                let _ = ps.set_input(inp, 0);
                ps.step_ticks(16);
                let q1 = (ps.read_output(out).unwrap_or(0) > 0) as u8;
                let _ = ps.set_input(inp, 1);
                ps.step_ticks(pulse_gt);
                let _ = ps.set_input(inp, 0);
                ps.step_ticks(16);
                let q2 = (ps.read_output(out).unwrap_or(0) > 0) as u8;
                if q1 != q0 && q2 == q0 {
                    let mech = if c.blocks.values().any(|b| matches!(b, Block::CopperBulb { .. })) {
                        "Copper Bulb rising-edge toggle".into()
                    } else if has_pistons {
                        format!("{}-GT sticky piston block-spitting toggle", pulse_gt)
                    } else {
                        "Redstone rising-edge toggle".into()
                    };
                    return (
                        BehaviorModel::SequentialTff {
                            input: inp.clone(),
                            output: out.clone(),
                            pulse_gt,
                            mechanism: mech,
                        },
                        pulse_gt + 2,
                        None,
                    );
                }
            }
        }

        // Check 2-input SR Latch & D-Latch when stateful!
        if n == 2 && !is_combinational {
            let i0 = &digital_in[0].name;
            let i1 = &digital_in[1].name;
            let o0 = &digital_out[0].name;
            let o1 = digital_out.get(1).map(|p| p.name.clone());

            // Test SR Latch: i0 sets Q=1 (and holds when 0,0), i1 resets Q=0 (and holds when 0,0)
            let mut sr = Simulator::from_circuit_version(c, version);
            let _ = sr.set_input(i0, 1);
            let _ = sr.set_input(i1, 0);
            sr.step_ticks(16);
            let q_set = (sr.read_output(o0).unwrap_or(0) > 0) as u8;
            let _ = sr.set_input(i0, 0);
            sr.step_ticks(16);
            let q_hold1 = (sr.read_output(o0).unwrap_or(0) > 0) as u8;
            let _ = sr.set_input(i1, 1);
            sr.step_ticks(16);
            let q_rst = (sr.read_output(o0).unwrap_or(0) > 0) as u8;
            let _ = sr.set_input(i1, 0);
            sr.step_ticks(16);
            let q_hold0 = (sr.read_output(o0).unwrap_or(0) > 0) as u8;
            if q_set == 1 && q_hold1 == 1 && q_rst == 0 && q_hold0 == 0 {
                return (
                    BehaviorModel::SequentialSrLatch {
                        set_port: i0.clone(),
                        reset_port: i1.clone(),
                        q_port: o0.clone(),
                        qn_port: o1,
                    },
                    4,
                    None,
                );
            }

            // Test D-Latch: try both (D=i0, CLK=i1) and (D=i1, CLK=i0)
            for &(d_name, clk_name) in &[(i0, i1), (i1, i0)] {
                let mut dl = Simulator::from_circuit_version(c, version);
                // Transparent/unlocked state (try clk=0 unlocked vs clk=1 unlocked)
                let _ = dl.set_input(clk_name, 0);
                let _ = dl.set_input(d_name, 1);
                dl.step_ticks(16);
                let q_cap1 = (dl.read_output(o0).unwrap_or(0) > 0) as u8;
                let _ = dl.set_input(clk_name, 1); // lock
                dl.step_ticks(8);
                let _ = dl.set_input(d_name, 0);
                dl.step_ticks(16);
                let q_locked = (dl.read_output(o0).unwrap_or(0) > 0) as u8;
                let _ = dl.set_input(clk_name, 0); // unlock -> drops to 0
                dl.step_ticks(16);
                let q_cap0 = (dl.read_output(o0).unwrap_or(0) > 0) as u8;
                if q_cap1 == 1 && q_locked == 1 && q_cap0 == 0 {
                    return (
                        BehaviorModel::SequentialDLatch {
                            data_port: d_name.clone(),
                            clk_port: clk_name.clone(),
                            q_port: o0.clone(),
                        },
                        4,
                        None,
                    );
                }
            }

            let mut transitions = Vec::new();
            for idx in 0..total {
                let ins = digital_in
                    .iter()
                    .enumerate()
                    .map(|(b, p)| format!("{}={}", p.name, (idx >> b) & 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                let outs = digital_out
                    .iter()
                    .enumerate()
                    .map(|(oi, o)| format!("{}={} (rev={})", o.name, fwd[oi][idx], rev[oi][idx]))
                    .collect::<Vec<_>>()
                    .join(", ");
                transitions.push(format!("({}) -> {}", ins, outs));
            }
            return (BehaviorModel::SequentialGeneric { transitions }, settle, None);
        }

        // Pure combinational (or mechanical door driven cleanly by combinational logic!)
        let mut eqs = Vec::new();
        let mut max_lat = 0u64;
        for (oi, outp) in digital_out.iter().enumerate() {
            let exprs = synthesize_boolean_expr(&in_names, &fwd[oi]);
            let lat = out_lat[oi];
            max_lat = max_lat.max(lat);
            eqs.push(DecompiledEquation {
                output: outp.name.clone(),
                plain_expr: exprs.plain,
                python_expr: exprs.python,
                js_expr: exprs.js,
                verilog_expr: exprs.verilog,
                latency_gt: lat,
                analog: false,
            });
        }
        if has_pistons && !piston_notes.is_empty() {
            return (
                BehaviorModel::Mechanical {
                    moved_summary: piston_notes.to_vec(),
                    equations: eqs,
                },
                max_lat,
                None,
            );
        }
        return (BehaviorModel::Combinational { equations: eqs, max_latency_gt: max_lat }, max_lat, None);
    }

    if has_pistons && !piston_notes.is_empty() {
        return (
            BehaviorModel::Mechanical {
                moved_summary: piston_notes.to_vec(),
                equations: Vec::new(),
            },
            4,
            None,
        );
    }

    (BehaviorModel::Architectural, 0, None)
}

// ============================================================================
// Multi-Language Code Generators (Pseudocode, Python, JS, Verilog, Build DSL)
// ============================================================================

fn emit_pseudocode(
    c: &Circuit,
    model: &BehaviorModel,
    headline: &str,
    notes: &[String],
    steps: &[SignalFlowStep],
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Build: {}\n", c.name));
    out.push_str(&format!("# Summary: {}\n\n", headline));

    if !c.inputs.is_empty() || !c.outputs.is_empty() {
        out.push_str("PORTS:\n");
        for p in &c.inputs {
            let blk = c.blocks.get(&p.pos).map(block_human_label).unwrap_or_else(|| "Input".into());
            out.push_str(&format!("  INPUT  {:10} <- {} at ({},{},{}) [{}]\n", p.name, blk, p.pos.x, p.pos.y, p.pos.z, p.kind.as_str()));
        }
        for p in &c.outputs {
            let blk = c.blocks.get(&p.pos).map(block_human_label).unwrap_or_else(|| "Output".into());
            out.push_str(&format!("  OUTPUT {:10} -> {} at ({},{},{}) [{}]\n", p.name, blk, p.pos.x, p.pos.y, p.pos.z, p.kind.as_str()));
        }
        out.push('\n');
    }

    out.push_str("BEHAVIOR:\n");
    match model {
        BehaviorModel::Combinational { equations, .. } | BehaviorModel::Analog { equations, .. } => {
            for eq in equations {
                out.push_str(&format!(
                    "  SET {} = {}   // settles in {} GT ({:.1} RT)\n",
                    eq.output, eq.plain_expr, eq.latency_gt, eq.latency_gt as f64 / 2.0
                ));
            }
        }
        BehaviorModel::SequentialTff { input, output, pulse_gt, mechanism } => {
            out.push_str(&format!("  STATE {} = OFF  // {}\n", output, mechanism));
            out.push_str(&format!("  ON RISING PULSE {} ({} GT):\n", input, pulse_gt));
            out.push_str(&format!("    {} = NOT {}   // toggles and remembers state\n", output, output));
        }
        BehaviorModel::SequentialSrLatch { set_port, reset_port, q_port, qn_port } => {
            out.push_str(&format!("  STATE {} = OFF\n", q_port));
            out.push_str(&format!("  IF {} == ON:   {} = ON   // Set\n", set_port, q_port));
            out.push_str(&format!("  IF {} == ON:   {} = OFF  // Reset\n", reset_port, q_port));
            out.push_str(&format!("  OTHERWISE:    HOLD {}\n", q_port));
            if let Some(qn) = qn_port {
                out.push_str(&format!("  SET {} = NOT {}\n", qn, q_port));
            }
        }
        BehaviorModel::SequentialDLatch { data_port, clk_port, q_port } => {
            out.push_str(&format!("  STATE {} = OFF\n", q_port));
            out.push_str(&format!("  IF {} == ON:   HOLD {}   // Repeater locked\n", clk_port, q_port));
            out.push_str(&format!("  ELSE:          {} = {}   // Transparent capture\n", q_port, data_port));
        }
        BehaviorModel::SequentialGeneric { transitions } => {
            out.push_str("  STATEFUL REDSTONE MACHINE (output depends on prior ticks):\n");
            for t in transitions {
                out.push_str(&format!("    {}\n", t));
            }
        }
        BehaviorModel::Clock { period_gt, monitored } => {
            let hz = 20.0 / (*period_gt as f64);
            out.push_str(&format!(
                "  LOOP EVERY {} GT ({:.1} RT, {:.2} Hz):\n",
                period_gt, *period_gt as f64 / 2.0, hz
            ));
            out.push_str(&format!("    PULSE {}\n", monitored.join(", ")));
        }
        BehaviorModel::StorageTech { summary_lines } => {
            for line in summary_lines {
                out.push_str(&format!("  - {}\n", line));
            }
        }
        BehaviorModel::Mechanical { moved_summary, equations, .. } => {
            for line in moved_summary {
                out.push_str(&format!("  - {}\n", line));
            }
            for eq in equations {
                out.push_str(&format!("  SET {} = {}   // {} GT\n", eq.output, eq.plain_expr, eq.latency_gt));
            }
        }
        BehaviorModel::Architectural => {
            out.push_str(&format!(
                "  STATIC MINECRAFT STRUCTURE ({} blocks across {} unique block types).\n",
                c.blocks.len(),
                c.blocks.values().map(|b| b.kind_name()).collect::<BTreeSet<_>>().len()
            ));
            out.push_str("  Add levers, buttons, redstone dust, repeaters, pistons, or hoppers to generate live logic.\n");
        }
    }

    if !notes.is_empty() {
        out.push_str("\nMECHANICS & NOTES:\n");
        for n in notes {
            out.push_str(&format!("  * {}\n", n));
        }
    }

    if !steps.is_empty() {
        out.push_str("\nSIGNAL FLOW:\n");
        for (i, st) in steps.iter().take(12).enumerate() {
            let extra = if st.detail.is_empty() { String::new() } else { format!(" — {}", st.detail) };
            out.push_str(&format!(
                "  {:>2}. {} at ({},{},{}){}\n",
                i + 1, st.label, st.pos.x, st.pos.y, st.pos.z, extra
            ));
        }
    }
    out
}

fn emit_python(c: &Circuit, model: &BehaviorModel, headline: &str) -> String {
    let fn_name = to_snake_case(&c.name);
    let cls_name = to_pascal_case(&c.name);
    let in_args: Vec<String> = c.inputs.iter().map(|p| format!("{}: int", sanitize_ident(&p.name, "in"))).collect();
    let mut out = String::new();
    out.push_str(&format!("\"\"\"Auto-decompiled from Minecraft build '{}'.\n\n{}\n\"\"\"\n\n", c.name, headline));

    match model {
        BehaviorModel::Combinational { equations, max_latency_gt }
        | BehaviorModel::Analog { equations, max_latency_gt } => {
            out.push_str(&format!("def {}({}) -> dict[str, int]:\n", fn_name, in_args.join(", ")));
            out.push_str(&format!("    \"\"\"Settles in {} game ticks ({:.1} redstone ticks).\"\"\"\n", max_latency_gt, *max_latency_gt as f64 / 2.0));
            out.push_str("    return {\n");
            for eq in equations {
                out.push_str(&format!("        \"{}\": {},  # {} GT\n", eq.output, eq.python_expr, eq.latency_gt));
            }
            out.push_str("    }\n");
        }
        BehaviorModel::SequentialTff { input, output, pulse_gt, mechanism } => {
            let in_id = sanitize_ident(input, "clk");
            out.push_str(&format!("class {}:\n", cls_name));
            out.push_str(&format!("    \"\"\"{}.\"\"\"\n\n", mechanism));
            out.push_str("    def __init__(self) -> None:\n");
            out.push_str("        self.q: int = 0\n");
            out.push_str("        self._prev_in: int = 0\n\n");
            out.push_str(&format!("    def step(self, {}: int) -> dict[str, int]:\n", in_id));
            out.push_str(&format!("        \"\"\"Toggles state on rising edge (pulse width {} GT).\"\"\"\n", pulse_gt));
            out.push_str(&format!("        cur = int(bool({}))\n", in_id));
            out.push_str("        if cur == 1 and self._prev_in == 0:\n");
            out.push_str("            self.q ^= 1\n");
            out.push_str("        self._prev_in = cur\n");
            out.push_str(&format!("        return {{\"{}\": self.q}}\n", output));
        }
        BehaviorModel::SequentialSrLatch { set_port, reset_port, q_port, qn_port } => {
            let s_id = sanitize_ident(set_port, "s");
            let r_id = sanitize_ident(reset_port, "r");
            out.push_str(&format!("class {}:\n", cls_name));
            out.push_str("    def __init__(self) -> None:\n");
            out.push_str("        self.q: int = 0\n\n");
            out.push_str(&format!("    def step(self, {}: int, {}: int) -> dict[str, int]:\n", s_id, r_id));
            out.push_str(&format!("        if {}:\n            self.q = 1\n", s_id));
            out.push_str(&format!("        elif {}:\n            self.q = 0\n", r_id));
            if let Some(qn) = qn_port {
                out.push_str(&format!("        return {{\"{}\": self.q, \"{}\": int(not self.q)}}\n", q_port, qn));
            } else {
                out.push_str(&format!("        return {{\"{}\": self.q}}\n", q_port));
            }
        }
        BehaviorModel::SequentialDLatch { data_port, clk_port, q_port } => {
            let d_id = sanitize_ident(data_port, "d");
            let c_id = sanitize_ident(clk_port, "clk");
            out.push_str(&format!("class {}:\n", cls_name));
            out.push_str("    def __init__(self) -> None:\n");
            out.push_str("        self.q: int = 0\n\n");
            out.push_str(&format!("    def step(self, {}: int, {}: int) -> dict[str, int]:\n", d_id, c_id));
            out.push_str(&format!("        if not {}:  # unlocked repeater captures D\n", c_id));
            out.push_str(&format!("            self.q = int(bool({}))\n", d_id));
            out.push_str(&format!("        return {{\"{}\": self.q}}\n", q_port));
        }
        BehaviorModel::Clock { period_gt, monitored } => {
            out.push_str(&format!("PERIOD_GT = {}  # {:.2} Hz\n\n", period_gt, 20.0 / (*period_gt as f64)));
            out.push_str(&format!("def {}_tick(gt: int) -> dict[str, int]:\n", fn_name));
            out.push_str("    pulse = int((gt % PERIOD_GT) < 2)\n");
            out.push_str("    return {\n");
            for m in monitored {
                out.push_str(&format!("        \"{}\": pulse,\n", m));
            }
            out.push_str("    }\n");
        }
        BehaviorModel::Mechanical { moved_summary, equations, .. } => {
            out.push_str(&format!("def {}({}) -> dict[str, object]:\n", fn_name, in_args.join(", ")));
            for line in moved_summary {
                out.push_str(&format!("    # {}\n", line));
            }
            out.push_str("    return {\n");
            for eq in equations {
                out.push_str(&format!("        \"{}\": {},\n", eq.output, eq.python_expr));
            }
            if let Some(inp) = c.inputs.first() {
                let id = sanitize_ident(&inp.name, "in0");
                out.push_str(&format!("        \"pistons_extended\": bool({}),\n", id));
            }
            out.push_str("    }\n");
        }
        BehaviorModel::StorageTech { summary_lines } => {
            out.push_str(&format!("class {}:\n", cls_name));
            for line in summary_lines {
                out.push_str(&format!("    # {}\n", line));
            }
            out.push_str("    def __init__(self) -> None:\n");
            out.push_str("        self.sorted_items: list[str] = []\n\n");
            out.push_str("    def process_item(self, item: str, filter_item: str = \"diamond\") -> bool:\n");
            out.push_str("        if item == filter_item:\n");
            out.push_str("            self.sorted_items.append(item)\n");
            out.push_str("            return True\n");
            out.push_str("        return False\n");
        }
        _ => {
            out.push_str(&format!("def {}_info() -> dict[str, int]:\n", fn_name));
            out.push_str(&format!("    return {{\"blocks\": {}}}\n", c.blocks.len()));
        }
    }
    out
}

fn emit_javascript(c: &Circuit, model: &BehaviorModel, headline: &str) -> String {
    let fn_name = to_snake_case(&c.name);
    let cls_name = to_pascal_case(&c.name);
    let in_names: Vec<String> = c.inputs.iter().map(|p| sanitize_ident(&p.name, "in")).collect();
    let destruct = if in_names.is_empty() { String::new() } else { format!("{{ {} }}", in_names.join(", ")) };
    let mut out = String::new();
    out.push_str(&format!("/**\n * Auto-decompiled from Minecraft build '{}'.\n * {}\n */\n\n", c.name, headline));

    match model {
        BehaviorModel::Combinational { equations, max_latency_gt }
        | BehaviorModel::Analog { equations, max_latency_gt } => {
            out.push_str(&format!("export const LATENCY_GT = {};\n\n", max_latency_gt));
            out.push_str(&format!("export function {}({}) {{\n", fn_name, destruct));
            out.push_str("  return {\n");
            for eq in equations {
                out.push_str(&format!("    {}: {}, // {} GT\n", sanitize_ident(&eq.output, "Y"), eq.js_expr, eq.latency_gt));
            }
            out.push_str("  };\n}\n");
        }
        BehaviorModel::SequentialTff { input, output, pulse_gt, mechanism } => {
            let in_id = sanitize_ident(input, "clk");
            out.push_str(&format!("export class {} {{\n", cls_name));
            out.push_str(&format!("  // {} ({}-GT pulse)\n", mechanism, pulse_gt));
            out.push_str("  constructor() { this.q = 0; this.prev = 0; }\n");
            out.push_str(&format!("  step({{ {} }}) {{\n", in_id));
            out.push_str(&format!("    const cur = {} ? 1 : 0;\n", in_id));
            out.push_str("    if (cur === 1 && this.prev === 0) this.q ^= 1;\n");
            out.push_str("    this.prev = cur;\n");
            out.push_str(&format!("    return {{ {}: this.q }};\n  }}\n}}\n", sanitize_ident(output, "Q")));
        }
        BehaviorModel::SequentialSrLatch { set_port, reset_port, q_port, qn_port } => {
            let s_id = sanitize_ident(set_port, "S");
            let r_id = sanitize_ident(reset_port, "R");
            out.push_str(&format!("export class {} {{\n", cls_name));
            out.push_str("  constructor() { this.q = 0; }\n");
            out.push_str(&format!("  step({{ {}, {} }}) {{\n", s_id, r_id));
            out.push_str(&format!("    if ({}) this.q = 1;\n    else if ({}) this.q = 0;\n", s_id, r_id));
            if let Some(qn) = qn_port {
                out.push_str(&format!("    return {{ {}: this.q, {}: this.q ? 0 : 1 }};\n  }}\n}}\n", sanitize_ident(q_port, "Q"), sanitize_ident(qn, "Qn")));
            } else {
                out.push_str(&format!("    return {{ {}: this.q }};\n  }}\n}}\n", sanitize_ident(q_port, "Q")));
            }
        }
        BehaviorModel::SequentialDLatch { data_port, clk_port, q_port } => {
            let d_id = sanitize_ident(data_port, "D");
            let c_id = sanitize_ident(clk_port, "CLK");
            out.push_str(&format!("export class {} {{\n", cls_name));
            out.push_str("  constructor() { this.q = 0; }\n");
            out.push_str(&format!("  step({{ {}, {} }}) {{\n", d_id, c_id));
            out.push_str(&format!("    if (!{}) this.q = {} ? 1 : 0;\n", c_id, d_id));
            out.push_str(&format!("    return {{ {}: this.q }};\n  }}\n}}\n", sanitize_ident(q_port, "Q")));
        }
        BehaviorModel::Clock { period_gt, monitored } => {
            out.push_str(&format!("export const PERIOD_GT = {};\n\n", period_gt));
            out.push_str(&format!("export function {}Tick(gt) {{\n", fn_name));
            out.push_str("  const pulse = (gt % PERIOD_GT) < 2 ? 1 : 0;\n  return {\n");
            for m in monitored {
                out.push_str(&format!("    {}: pulse,\n", sanitize_ident(m, "CLK")));
            }
            out.push_str("  };\n}\n");
        }
        BehaviorModel::Mechanical { moved_summary, equations, .. } => {
            out.push_str(&format!("export function {}({}) {{\n", fn_name, destruct));
            for line in moved_summary {
                out.push_str(&format!("  // {}\n", line));
            }
            out.push_str("  return {\n");
            for eq in equations {
                out.push_str(&format!("    {}: {},\n", sanitize_ident(&eq.output, "Y"), eq.js_expr));
            }
            if let Some(inp) = c.inputs.first() {
                out.push_str(&format!("    pistonsExtended: Boolean({}),\n", sanitize_ident(&inp.name, "in0")));
            }
            out.push_str("  };\n}\n");
        }
        BehaviorModel::StorageTech { summary_lines } => {
            out.push_str(&format!("export class {} {{\n", cls_name));
            for line in summary_lines {
                out.push_str(&format!("  // {}\n", line));
            }
            out.push_str("  constructor() { this.sorted = []; }\n");
            out.push_str("  processItem(item, filter = 'diamond') {\n");
            out.push_str("    if (item === filter) { this.sorted.push(item); return true; }\n");
            out.push_str("    return false;\n  }\n}\n");
        }
        _ => {
            out.push_str(&format!("export const buildInfo = {{ name: '{}', blocks: {} }};\n", c.name, c.blocks.len()));
        }
    }
    out
}

fn emit_verilog(c: &Circuit, model: &BehaviorModel, headline: &str) -> String {
    let mod_name = to_snake_case(&c.name);
    let mut out = String::new();
    out.push_str(&format!("// Auto-decompiled from Minecraft build '{}'\n", c.name));
    out.push_str(&format!("// {}\n\n", headline));

    let is_reg_out = matches!(
        model,
        BehaviorModel::SequentialTff { .. }
            | BehaviorModel::SequentialSrLatch { .. }
            | BehaviorModel::SequentialDLatch { .. }
    );
    let mut ports = Vec::new();
    for p in &c.inputs {
        let nm = sanitize_ident(&p.name, "in");
        if p.kind == PortKind::Analog {
            ports.push(format!("  input  wire [3:0] {}", nm));
        } else {
            ports.push(format!("  input  wire       {}", nm));
        }
    }
    for p in &c.outputs {
        let nm = sanitize_ident(&p.name, "out");
        let kw = if is_reg_out { "reg " } else { "wire" };
        if p.kind == PortKind::Analog {
            ports.push(format!("  output {} [3:0] {}", kw, nm));
        } else {
            ports.push(format!("  output {}       {}", kw, nm));
        }
    }
    if ports.is_empty() {
        ports.push("  input  wire       gt_clk".into());
    }

    out.push_str(&format!("module {} (\n{}\n);\n\n", mod_name, ports.join(",\n")));

    match model {
        BehaviorModel::Combinational { equations, .. }
        | BehaviorModel::Analog { equations, .. }
        | BehaviorModel::Mechanical { equations, .. } => {
            for eq in equations {
                out.push_str(&format!(
                    "  assign {} = {}; // {} GT\n",
                    sanitize_ident(&eq.output, "Y"), eq.verilog_expr, eq.latency_gt
                ));
            }
            if equations.is_empty() {
                out.push_str("  // Mechanical piston build — no digital outputs declared.\n");
            }
        }
        BehaviorModel::SequentialTff { input, output, pulse_gt, .. } => {
            let clk = sanitize_ident(input, "clk");
            let q = sanitize_ident(output, "Q");
            out.push_str(&format!("  initial {} = 1'b0;\n", q));
            out.push_str(&format!("  always @(posedge {}) begin // {}-GT toggle pulse\n", clk, pulse_gt));
            out.push_str(&format!("    {} <= ~{};\n  end\n", q, q));
        }
        BehaviorModel::SequentialSrLatch { set_port, reset_port, q_port, qn_port } => {
            let s = sanitize_ident(set_port, "S");
            let r = sanitize_ident(reset_port, "R");
            let q = sanitize_ident(q_port, "Q");
            out.push_str(&format!("  initial {} = 1'b0;\n", q));
            out.push_str(&format!("  always @(*) begin\n    if ({}) {} = 1'b1;\n    else if ({}) {} = 1'b0;\n  end\n", s, q, r, q));
            if let Some(qn) = qn_port {
                out.push_str(&format!("  always @(*) {} = ~{};\n", sanitize_ident(qn, "Qn"), q));
            }
        }
        BehaviorModel::SequentialDLatch { data_port, clk_port, q_port } => {
            let d = sanitize_ident(data_port, "D");
            let clk = sanitize_ident(clk_port, "CLK");
            let q = sanitize_ident(q_port, "Q");
            out.push_str(&format!("  initial {} = 1'b0;\n", q));
            out.push_str(&format!("  always @(*) begin\n    if (!{}) {} = {};\n  end\n", clk, q, d));
        }
        BehaviorModel::Clock { period_gt, .. } => {
            out.push_str(&format!("  // Free-running Minecraft oscillator: period = {} game ticks\n", period_gt));
        }
        BehaviorModel::StorageTech { summary_lines } => {
            for line in summary_lines {
                out.push_str(&format!("  // {}\n", line));
            }
        }
        _ => {
            out.push_str(&format!("  // Structural build: {} Minecraft blocks\n", c.blocks.len()));
        }
    }
    out.push_str("\nendmodule\n");
    out
}

fn py_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn py_bool(v: bool) -> &'static str {
    if v { "True" } else { "False" }
}

/// Probe sub-tick & 0-tick redstone mechanics (0-tick `TRIGGER_DROP` spit, 2-GT block spit,
/// same-GT Phase 2 BED cascades, rail update-order sensitivity, 0-GT Wallstone, 1-GT Leafstone/Scaffolding,
/// and 0-GT Copper Bulb toggles) so decompiled reports highlight timing subtleties!
fn analyze_subtick_mechanics(c: &Circuit, version: MinecraftVersion, settle: u64) -> Vec<String> {
    let has_interesting = c.blocks.values().any(|b| {
        matches!(
            b,
            Block::Piston { .. }
                | Block::Rail { kind: RailKind::Powered | RailKind::Activator, .. }
                | Block::CopperBulb { .. }
                | Block::Leaves { .. }
        ) || matches!(
            b,
            Block::Custom { id, .. }
                if id.ends_with("_wall") || id.ends_with("_leaves") || id == "scaffolding"
        )
    });
    if !has_interesting {
        return Vec::new();
    }

    let digital_inputs: Vec<&Port> = c
        .inputs
        .iter()
        .filter(|p| p.kind == PortKind::Digital)
        .take(3)
        .collect();
    let probe_ticks = settle.clamp(8, 24);
    let mut notes: Vec<String> = Vec::new();
    let mut push_unique = |msg: String| {
        if !notes.contains(&msg) {
            notes.push(msg);
        }
    };

    let mut run_probe = |toggle_port: Option<(&str, u8)>| {
        let mut sim = Simulator::from_circuit_version(c, version)
            .with_events(true)
            .with_trace(true);
        if let Some((pname, val)) = toggle_port {
            let _ = sim.set_input(pname, val);
        }
        sim.step_ticks(probe_ticks);

        // 1. Detect 0-tick TRIGGER_DROP (same-GT extend + retract spit) vs 2-GT spit
        let mut extends_by_pos: BTreeMap<Pos, Vec<u64>> = BTreeMap::new();
        for ev in &sim.events {
            if let SimEvent::PistonExtend { gt, pos, .. } = ev {
                extends_by_pos.entry(*pos).or_default().push(*gt);
            }
        }
        for ev in &sim.events {
            if let SimEvent::PistonRetract { gt, pos, spit: true, .. } = ev {
                let same_gt = extends_by_pos
                    .get(pos)
                    .map(|gts| gts.contains(gt))
                    .unwrap_or(false);
                if same_gt {
                    push_unique(format!(
                        "0-tick pulse (TRIGGER_DROP): Sticky Piston at {} extends and spits in the same game tick (GT {}).",
                        pos, gt
                    ));
                } else {
                    push_unique(format!(
                        "2-GT (1-RT) block spit: Sticky Piston at {} spits its payload block at GT {}.",
                        pos, gt
                    ));
                }
            }
        }

        // 2. Detect same-GT Phase 2 BED cascades, rail update-order sensitivity, Wallstone, Leafstone/Scaffolding, CopperBulb
        let mut p2_pistons_by_gt: BTreeMap<u64, Vec<Pos>> = BTreeMap::new();
        let mut rail_wave_gts: BTreeSet<u64> = BTreeSet::new();
        let mut saw_wallstone = false;
        let mut saw_leafstone = false;
        let mut saw_scaffolding = false;
        let mut saw_bulb = false;
        for tr in &sim.trace {
            if tr.phase == 2 && (tr.kind == "piston_extend" || tr.kind == "piston_retract") {
                let list = p2_pistons_by_gt.entry(tr.gt).or_default();
                if !list.contains(&tr.pos) {
                    list.push(tr.pos);
                }
            } else if tr.phase == 5 && tr.kind == "rail" {
                rail_wave_gts.insert(tr.gt);
            } else if tr.kind == "wallstone" {
                saw_wallstone = true;
            } else if tr.kind == "leafstone" {
                saw_leafstone = true;
            } else if tr.kind == "scaffolding" {
                saw_scaffolding = true;
            } else if tr.kind == "copper_bulb" {
                saw_bulb = true;
            }
        }
        for (gt, plist) in &p2_pistons_by_gt {
            if plist.len() >= 2 {
                let order_str = plist
                    .iter()
                    .take(4)
                    .map(|p| format!("{}", p))
                    .collect::<Vec<_>>()
                    .join(" -> ");
                push_unique(format!(
                    "0-GT Phase 2 BED cascade at GT {}: {} pistons fire in sub-tick order [{}].",
                    gt,
                    plist.len(),
                    order_str
                ));
                if rail_wave_gts.contains(gt) || (*gt > 0 && rail_wave_gts.contains(&(gt - 1))) || (*gt >= 2 && rail_wave_gts.contains(&(gt - 2))) {
                    push_unique(
                        "Sub-tick update-order sensitive: Phase 5 powered/activator rail wave dictates Phase 2 piston execution order."
                            .into(),
                    );
                }
            }
        }
        if saw_wallstone {
            push_unique("0-GT vertical Wallstone column propagation detected.".into());
        }
        if saw_leafstone {
            push_unique("1-GT/block Leafstone distance wire propagation detected.".into());
        }
        if saw_scaffolding {
            push_unique("1-GT/block Scaffolding distance wire propagation detected.".into());
        }
        if saw_bulb {
            push_unique("0-GT rising-edge Copper Bulb stateful toggle detected.".into());
        }
    };

    if digital_inputs.is_empty() {
        run_probe(None);
    } else {
        for inp in digital_inputs {
            // Check initial lever polarity so initially-ON circuits (like `instant_repeater_wire`) probe `1 -> 0` too!
            let init_on = matches!(
                c.blocks.get(&inp.pos),
                Some(Block::Lever { powered: true, .. }) | Some(Block::Button { powered: true, .. })
            );
            run_probe(Some((&inp.name, if init_on { 0 } else { 1 })));
        }
    }
    notes
}

/// Emit a clean, lossless, executable RSEngineMC `CircuitBuilder` Python script with 3D box merging!
fn emit_dsl(c: &Circuit) -> String {
    let mut out = String::new();
    out.push_str("from rsforge import CircuitBuilder\n\n");
    out.push_str(&format!("b = CircuitBuilder(\"{}\")\n", py_escape(&c.name)));
    out.push_str(&format!("b.version = \"{}\"\n", c.version.as_str()));
    if c.world_time != 0 {
        out.push_str(&format!("b.world_time = {}\n", c.world_time));
    }

    // Preserve WorldEnvironment if configured
    if let Some(ref env) = c.environment {
        let mut args: Vec<String> = Vec::new();
        args.push(format!("time_of_day={}", env.time_of_day));
        if env.weather != crate::world_logic::Weather::Clear {
            args.push(format!("weather=\"{}\"", env.weather.as_str()));
        }
        if env.dimension != crate::world_logic::Dimension::Overworld {
            args.push(format!("dimension=\"{}\"", env.dimension.as_str()));
        }
        if let Some([px, py, pz]) = env.player_pos {
            args.push(format!("player_pos=({:.3}, {:.3}, {:.3})", px, py, pz));
        }
        if env.slime_chunk {
            args.push("slime_chunk=True".into());
        }
        if env.nether_fortress {
            args.push("nether_fortress=True".into());
        }
        if env.ocean_monument {
            args.push("ocean_monument=True".into());
        }
        if let Some(fy) = env.light_floor_y {
            args.push(format!("light_floor_y={}", fy));
        }
        if env.random_tick_speed != 3 {
            args.push(format!("random_tick_speed={}", env.random_tick_speed));
        }
        if let Some(spd) = env.minecart_max_speed {
            args.push(format!("minecart_max_speed={:.2}", spd));
        }
        if let Some(mbe) = env.movable_block_entities {
            args.push(format!("movable_block_entities={}", py_bool(mbe)));
        }
        out.push_str(&format!("b.set_environment({})\n", args.join(", ")));
    }
    if !c.waterlogged.is_empty() {
        for &pos in &c.waterlogged {
            out.push_str(&format!("b.waterlog({}, {}, {})\n", pos.x, pos.y, pos.z));
        }
    }

    // Separate static simple blocks (eligible for 3D box merging) from stateful/oriented blocks
    let mut simple_by_key: BTreeMap<String, BTreeSet<Pos>> = BTreeMap::new();
    let mut special: Vec<(Pos, &Block)> = Vec::new();

    for (&pos, blk) in &c.blocks {
        match blk {
            Block::Solid { material } => {
                simple_by_key.entry(material.as_str()).or_default().insert(pos);
            }
            Block::Glass
            | Block::TopSlab
            | Block::Glowstone
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Honey
            | Block::RedstoneBlock
            | Block::Tnt => {
                simple_by_key.entry(blk.kind_name()).or_default().insert(pos);
            }
            Block::Falling { kind } => {
                simple_by_key.entry(kind.as_str()).or_default().insert(pos);
            }
            Block::Custom { id, props, .. }
                if props.is_empty()
                    && !matches!(
                        id.as_str(),
                        "smooth_stone_slab"
                            | "iron_trapdoor"
                            | "pointed_dripstone"
                            | "chest"
                            | "trapped_chest"
                            | "rail"
                    ) =>
            {
                simple_by_key.entry(id.clone()).or_default().insert(pos);
            }
            Block::Dust { power: 0, dot: false } => {
                simple_by_key.entry("dust".into()).or_default().insert(pos);
            }
            _ => special.push((pos, blk)),
        }
    }

    // Greedy 3D box merging per block kind
    let mut structural_lines = Vec::new();
    let mut dust_lines = Vec::new();
    for (kind, mut positions) in simple_by_key {
        while let Some(&p0) = positions.iter().next() {
            let mut x1 = p0.x;
            while positions.contains(&Pos::new(x1 + 1, p0.y, p0.z)) {
                x1 += 1;
            }
            let mut z1 = p0.z;
            'grow_z: loop {
                let nz = z1 + 1;
                for x in p0.x..=x1 {
                    if !positions.contains(&Pos::new(x, p0.y, nz)) {
                        break 'grow_z;
                    }
                }
                z1 = nz;
            }
            let mut y1 = p0.y;
            'grow_y: loop {
                let ny = y1 + 1;
                for x in p0.x..=x1 {
                    for z in p0.z..=z1 {
                        if !positions.contains(&Pos::new(x, ny, z)) {
                            break 'grow_y;
                        }
                    }
                }
                y1 = ny;
            }
            for x in p0.x..=x1 {
                for y in p0.y..=y1 {
                    for z in p0.z..=z1 {
                        positions.remove(&Pos::new(x, y, z));
                    }
                }
            }
            let line = if p0.x == x1 && p0.y == y1 && p0.z == z1 {
                format!("b.block({}, {}, {}, \"{}\")", p0.x, p0.y, p0.z, py_escape(&kind))
            } else {
                format!(
                    "b.fill_box(({}, {}, {}), ({}, {}, {}), \"{}\")",
                    p0.x, p0.y, p0.z, x1, y1, z1, py_escape(&kind)
                )
            };
            if kind == "dust" {
                dust_lines.push(line);
            } else {
                structural_lines.push(line);
            }
        }
    }

    if !structural_lines.is_empty() {
        out.push_str("\n# Structure & building blocks\n");
        for l in &structural_lines {
            out.push_str(l);
            out.push('\n');
        }
    }

    if !dust_lines.is_empty() || !special.is_empty() {
        out.push_str("\n# Redstone, mechanics & oriented blocks\n");
        for l in &dust_lines {
            out.push_str(l);
            out.push('\n');
        }
        for (pos, blk) in special {
            let line = match blk {
                Block::Dust { power, dot } => format!(
                    "b.block({}, {}, {}, \"dust\", power={}, dot={})",
                    pos.x, pos.y, pos.z, power, py_bool(*dot)
                ),
                Block::Target { power } => format!(
                    "b.block({}, {}, {}, \"target\", power={})",
                    pos.x, pos.y, pos.z, power
                ),
                Block::Lever { attached, powered } => format!(
                    "b.block({}, {}, {}, \"lever\", attached=\"{}\", powered={})",
                    pos.x, pos.y, pos.z, attached.as_str(), py_bool(*powered)
                ),
                Block::Button { attached, wood, powered } => format!(
                    "b.block({}, {}, {}, \"button\", attached=\"{}\", wood={}, powered={})",
                    pos.x, pos.y, pos.z, attached.as_str(), py_bool(*wood), py_bool(*powered)
                ),
                Block::Torch { attached, lit } => format!(
                    "b.block({}, {}, {}, \"torch\", attached=\"{}\", lit={})",
                    pos.x, pos.y, pos.z, attached.as_str(), py_bool(*lit)
                ),
                Block::Repeater { facing, delay, powered, locked } => format!(
                    "b.block({}, {}, {}, \"repeater\", facing=\"{}\", delay={}, powered={}, locked={})",
                    pos.x, pos.y, pos.z, facing.as_str(), delay, py_bool(*powered), py_bool(*locked)
                ),
                Block::Comparator { facing, mode, output } => format!(
                    "b.block({}, {}, {}, \"comparator\", facing=\"{}\", mode=\"{}\", output={})",
                    pos.x, pos.y, pos.z, facing.as_str(), mode.as_str(), output
                ),
                Block::Observer { facing, powered } => format!(
                    "b.block({}, {}, {}, \"observer\", facing=\"{}\", powered={})",
                    pos.x, pos.y, pos.z, facing.as_str(), py_bool(*powered)
                ),
                Block::Piston { facing, sticky, extended } => format!(
                    "b.block({}, {}, {}, \"{}\", facing=\"{}\", extended={})",
                    pos.x, pos.y, pos.z, if *sticky { "sticky_piston" } else { "piston" }, facing.as_str(), py_bool(*extended)
                ),
                Block::PistonHead { facing, sticky } => format!(
                    "b.block({}, {}, {}, \"piston_head\", facing=\"{}\", sticky={})",
                    pos.x, pos.y, pos.z, facing.as_str(), py_bool(*sticky)
                ),
                Block::Hopper { facing, items, cooldown, locked } => format!(
                    "b.block({}, {}, {}, \"hopper\", facing=\"{}\", items={}, cooldown={}, locked={})",
                    pos.x, pos.y, pos.z, facing.as_str(), items, cooldown, py_bool(*locked)
                ),
                Block::Dropper { facing, items, triggered } => format!(
                    "b.block({}, {}, {}, \"dropper\", facing=\"{}\", items={}, triggered={})",
                    pos.x, pos.y, pos.z, facing.as_str(), items, py_bool(*triggered)
                ),
                Block::Dispenser { facing, payload, items, triggered } => format!(
                    "b.block({}, {}, {}, \"dispenser\", facing=\"{}\", payload=\"{}\", items={}, triggered={})",
                    pos.x, pos.y, pos.z, facing.as_str(), payload.as_str(), items, py_bool(*triggered)
                ),
                Block::Container { kind, signal, items } => format!(
                    "b.block({}, {}, {}, \"container\", kind=\"{}\", signal={}, items={})",
                    pos.x, pos.y, pos.z, kind.as_str(), signal, items
                ),
                Block::Lamp { lit } => format!(
                    "b.block({}, {}, {}, \"lamp\", lit={})",
                    pos.x, pos.y, pos.z, py_bool(*lit)
                ),
                Block::CopperBulb { lit, powered } => format!(
                    "b.block({}, {}, {}, \"copper_bulb\", lit={}, powered={})",
                    pos.x, pos.y, pos.z, py_bool(*lit), py_bool(*powered)
                ),
                Block::NoteBlock { powered, note } => format!(
                    "b.block({}, {}, {}, \"note_block\", note={}, powered={})",
                    pos.x, pos.y, pos.z, note, py_bool(*powered)
                ),
                Block::Rail { kind, axis, powered } => format!(
                    "b.block({}, {}, {}, \"rail\", kind=\"{}\", axis=\"{}\", powered={})",
                    pos.x, pos.y, pos.z, kind.as_str(), axis.as_str(), py_bool(*powered)
                ),
                Block::Trapdoor { open } => format!(
                    "b.block({}, {}, {}, \"trapdoor\", open={})",
                    pos.x, pos.y, pos.z, py_bool(*open)
                ),
                Block::Door { iron, open } => format!(
                    "b.block({}, {}, {}, \"door\", iron={}, open={})",
                    pos.x, pos.y, pos.z, py_bool(*iron), py_bool(*open)
                ),
                Block::FenceGate { open } => format!(
                    "b.block({}, {}, {}, \"fence_gate\", open={})",
                    pos.x, pos.y, pos.z, py_bool(*open)
                ),
                Block::Fluid { kind, level } => format!(
                    "b.block({}, {}, {}, \"{}\", level={})",
                    pos.x, pos.y, pos.z, kind.as_str(), level
                ),
                Block::BubbleColumn { upward } => format!(
                    "b.block({}, {}, {}, \"bubble_column\", upward={})",
                    pos.x, pos.y, pos.z, py_bool(*upward)
                ),
                Block::PressurePlate { kind, power } => format!(
                    "b.block({}, {}, {}, \"{}\", power={})",
                    pos.x, pos.y, pos.z, kind.as_str(), power
                ),
                Block::Tripwire { triggered } => format!(
                    "b.block({}, {}, {}, \"tripwire\", triggered={})",
                    pos.x, pos.y, pos.z, py_bool(*triggered)
                ),
                Block::SculkSensor { calibrated, facing, power, frequency, cooldown } => format!(
                    "b.block({}, {}, {}, \"{}\", calibrated={}, facing=\"{}\", power={}, frequency={}, cooldown={})",
                    pos.x, pos.y, pos.z, if *calibrated { "calibrated_sculk_sensor" } else { "sculk_sensor" }, py_bool(*calibrated), facing.as_str(), power, frequency, cooldown
                ),
                Block::DaylightDetector { inverted, power } => format!(
                    "b.block({}, {}, {}, \"daylight_detector\", inverted={}, power={})",
                    pos.x, pos.y, pos.z, py_bool(*inverted), power
                ),
                Block::Custom { id, props, .. } => {
                    let p_str = props
                        .iter()
                        .map(|(k, v)| format!("\"{}\": \"{}\"", py_escape(k), py_escape(v)))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!(
                        "b.block({}, {}, {}, \"{}\", props={{{}}})",
                        pos.x, pos.y, pos.z, py_escape(id), p_str
                    )
                }
                _ => format!("b.block({}, {}, {}, \"{}\")", pos.x, pos.y, pos.z, blk.kind_name()),
            };
            out.push_str(&line);
            out.push('\n');
        }
    }

    // Preserve sparse typed Inventories (Chests, Hoppers, Furnaces, Crafters, Shulkers, Shelves, Dispensers)
    if !c.inventories.is_empty() {
        out.push_str("\n# Typed inventories\n");
        for (pos, inv) in &c.inventories {
            let slots_str = inv
                .slots
                .iter()
                .enumerate()
                .filter_map(|(idx, opt)| {
                    opt.as_ref().map(|st| {
                        format!(
                            "{{\"slot\": {}, \"item\": \"{}\", \"count\": {}, \"max_stack\": {}}}",
                            idx,
                            py_escape(&st.item),
                            st.count,
                            st.max_stack
                        )
                    })
                })
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!(
                "b.set_inventory({}, {}, {}, [{}], size={}, locked_slots={}, is_shulker={})\n",
                pos.x,
                pos.y,
                pos.z,
                slots_str,
                inv.slots.len(),
                inv.locked_slots,
                py_bool(inv.is_shulker)
            ));
        }
    }

    // Preserve Entities (Mobs, Minecarts, Items, Boats, Projectiles, Armor Stands, Primed TNT)
    if !c.entities.is_empty() {
        out.push_str("\n# Entities\n");
        let fmt_inv_items = |inv: &crate::storage::Inventory| -> String {
            let mut items = Vec::new();
            for stack in inv.slots.iter().flatten() {
                if stack.count > 0 {
                    items.push(format!(
                        "{{\"item\": \"{}\", \"count\": {}, \"max_stack\": {}}}",
                        py_escape(&stack.item),
                        stack.count,
                        stack.max_stack
                    ));
                }
            }
            items.join(", ")
        };
        for ent in &c.entities {
            let pos_s = format!("({:.4}, {:.4}, {:.4})", ent.pos[0], ent.pos[1], ent.pos[2]);
            let vel_s = format!("({:.4}, {:.4}, {:.4})", ent.vel[0], ent.vel[1], ent.vel[2]);
            let line = match &ent.kind {
                EntityKind::FallingBlock { kind } => format!(
                    "b.add_entity(\"falling_block\", {}, vel={}, block=\"{}\")",
                    pos_s, vel_s, py_escape(&kind.as_str())
                ),
                EntityKind::PrimedTnt { fuse } => format!(
                    "b.add_entity(\"primed_tnt\", {}, vel={}, fuse={})",
                    pos_s, vel_s, fuse
                ),
                EntityKind::Item { name, count } => format!(
                    "b.add_entity(\"item\", {}, vel={}, item=\"{}\", count={})",
                    pos_s, vel_s, py_escape(name), count
                ),
                EntityKind::Arrow { stuck } => format!(
                    "b.add_entity(\"arrow\", {}, vel={}, stuck={})",
                    pos_s, vel_s, py_bool(*stuck)
                ),
                EntityKind::Projectile { kind, stuck } => format!(
                    "b.add_entity(\"{}\", {}, vel={}, stuck={})",
                    kind.as_str(), pos_s, vel_s, py_bool(*stuck)
                ),
                EntityKind::Minecart { axis, variant, fuse, inventory } => {
                    let mut extra = format!("axis=\"{}\"", axis.as_str());
                    if let Some(f) = fuse {
                        extra.push_str(&format!(", fuse={}", f));
                    }
                    if let Some(inv) = inventory {
                        let items_s = fmt_inv_items(inv);
                        if !items_s.is_empty() {
                            extra.push_str(&format!(", items=[{}]", items_s));
                        }
                    }
                    format!(
                        "b.add_entity(\"{}\", {}, vel={}, {})",
                        variant.as_str(), pos_s, vel_s, extra
                    )
                }
                EntityKind::Mob {
                    mob_type,
                    health,
                    max_health,
                    sheared,
                    baby,
                    ..
                } => format!(
                    "b.mob(\"{}\", {}, vel={}, health={:.1}, max_health={:.1}, sheared={}, baby={})",
                    mob_type.as_str(), pos_s, vel_s, health, max_health, py_bool(*sheared), py_bool(*baby)
                ),
                EntityKind::Boat { wood, inventory } => {
                    if let Some(inv) = inventory {
                        let items_s = fmt_inv_items(inv);
                        format!(
                            "b.boat({}, wood=\"{}\", chest=True, items=[{}])",
                            pos_s, py_escape(wood), items_s
                        )
                    } else {
                        format!(
                            "b.boat({}, wood=\"{}\")",
                            pos_s, py_escape(wood)
                        )
                    }
                }
                EntityKind::ItemFrame { facing, has_item, rotation, glow } => format!(
                    "b.add_entity(\"item_frame\", {}, facing=\"{}\", has_item={}, rotation={}, glow={})",
                    pos_s, facing.as_str(), py_bool(*has_item), rotation, py_bool(*glow)
                ),
                EntityKind::ArmorStand => format!("b.armor_stand({})", pos_s),
                EntityKind::XpOrb { value } => format!(
                    "b.add_entity(\"xp_orb\", {}, vel={}, value={})",
                    pos_s, vel_s, value
                ),
                EntityKind::EndCrystal { show_bottom, .. } => format!(
                    "b.add_entity(\"end_crystal\", {}, show_bottom={})",
                    pos_s, py_bool(*show_bottom)
                ),
                EntityKind::AreaEffectCloud { effect, radius, duration, is_dragon_breath, .. } => format!(
                    "b.add_entity(\"area_effect_cloud\", {}, effect=\"{}\", radius={:.2}, duration={}, is_dragon_breath={})",
                    pos_s, py_escape(effect), radius, duration, py_bool(*is_dragon_breath)
                ),
                EntityKind::EvokerFangs { warmup, life, owner_id } => format!(
                    "b.add_entity(\"evoker_fangs\", {}, warmup={}, life={}, owner_id={})",
                    pos_s, warmup, life, owner_id
                ),
            };
            out.push_str(&line);
            out.push('\n');
        }
    }

    if !c.inputs.is_empty() || !c.outputs.is_empty() {
        out.push_str("\n# Ports\n");
        for p in &c.inputs {
            out.push_str(&format!(
                "b.input_port(\"{}\", {}, {}, {}, kind=\"{}\")\n",
                py_escape(&p.name), p.pos.x, p.pos.y, p.pos.z, p.kind.as_str()
            ));
        }
        for p in &c.outputs {
            out.push_str(&format!(
                "b.output_port(\"{}\", {}, {}, {}, kind=\"{}\")\n",
                py_escape(&p.name), p.pos.x, p.pos.y, p.pos.z, p.kind.as_str()
            ));
        }
    }

    out.push_str("\ncircuit = b.build()\n");
    out
}

/// Decompile any 3D Minecraft build into human-readable code (Pseudocode, Python, JS, Verilog, Build DSL).
pub fn decompile_circuit(circuit: &Circuit, version: MinecraftVersion) -> DecompileReport {
    let eff = with_effective_ports(circuit);
    let settle = auto_settle_ticks(&eff);
    let block_count = eff.blocks.len();
    let redstone_count = eff.blocks.values().filter(|b| is_redstone_component(b)).count();

    let storage_notes = analyze_storage_notes(&eff);
    let piston_notes = analyze_piston_mechanics(&eff, version, settle);
    let subtick_notes = analyze_subtick_mechanics(&eff, version, settle);
    let (model, latency_gt, period_gt) =
        analyze_behavior(&eff, version, settle, &storage_notes, &piston_notes);
    let signal_steps = extract_signal_steps(&eff, version);

    let mut notes = Vec::new();
    if !matches!(model, BehaviorModel::StorageTech { .. }) {
        notes.extend(storage_notes.clone());
    }
    if !matches!(model, BehaviorModel::Mechanical { .. }) {
        notes.extend(piston_notes.clone());
    }
    for sn in subtick_notes {
        if !notes.contains(&sn) {
            notes.push(sn);
        }
    }
    if eff.blocks.values().any(|b| matches!(b, Block::Tnt)) {
        notes.push("Contains TNT blocks (projectile/explosion physics enabled).".into());
    }
    if eff.blocks.values().any(|b| matches!(b, Block::SculkSensor { .. })) {
        notes.push("Uses Sculk Sensor wireless vibration detection (wool blocks damp vibrations).".into());
    }

    let (kind, kind_label, headline, equations) = match &model {
        BehaviorModel::Combinational { equations, max_latency_gt } => {
            let eq_summary = equations
                .iter()
                .map(|e| format!("{} = {}", e.output, e.plain_expr))
                .collect::<Vec<_>>()
                .join("; ");
            (
                "combinational",
                "Combinational Logic",
                format!("{} ({} GT / {:.1} RT)", eq_summary, max_latency_gt, *max_latency_gt as f64 / 2.0),
                equations.clone(),
            )
        }
        BehaviorModel::Analog { equations, max_latency_gt } => {
            let eq_summary = equations
                .iter()
                .map(|e| format!("{} = {}", e.output, e.plain_expr))
                .collect::<Vec<_>>()
                .join("; ");
            (
                "analog",
                "Analog Signal Logic (0..15)",
                format!("{} ({} GT)", eq_summary, max_latency_gt),
                equations.clone(),
            )
        }
        BehaviorModel::SequentialTff { input, output, pulse_gt, mechanism } => (
            "sequential_tff",
            "T-Flip-Flop (Toggle Memory)",
            format!("Toggles {} on every {}-GT rising pulse of {} ({})", output, pulse_gt, input, mechanism),
            vec![DecompiledEquation {
                output: output.clone(),
                plain_expr: format!("TOGGLE on rising {}", input),
                python_expr: "self.q ^= 1".into(),
                js_expr: "this.q ^= 1".into(),
                verilog_expr: format!("~{}", sanitize_ident(output, "Q")),
                latency_gt: *pulse_gt + 2,
                analog: false,
            }],
        ),
        BehaviorModel::SequentialSrLatch { set_port, reset_port, q_port, .. } => (
            "sequential_sr",
            "SR Latch (Memory)",
            format!("{} sets {} = ON, {} resets {} = OFF, holds state otherwise", set_port, q_port, reset_port, q_port),
            Vec::new(),
        ),
        BehaviorModel::SequentialDLatch { data_port, clk_port, q_port } => (
            "sequential_dlatch",
            "D-Latch (Clocked Memory)",
            format!("Captures {} -> {} when {} = OFF, locks {} when {} = ON", data_port, q_port, clk_port, q_port, clk_port),
            Vec::new(),
        ),
        BehaviorModel::SequentialGeneric { .. } => (
            "sequential",
            "Stateful Sequential Circuit",
            format!("Output depends on prior tick history ({} blocks, {} redstone parts)", block_count, redstone_count),
            Vec::new(),
        ),
        BehaviorModel::Clock { period_gt, .. } => (
            "clock",
            "Clock / Oscillator",
            format!("Free-running oscillator: period {} GT ({:.1} RT, {:.2} Hz)", period_gt, *period_gt as f64 / 2.0, 20.0 / (*period_gt as f64)),
            Vec::new(),
        ),
        BehaviorModel::StorageTech { summary_lines } => (
            "storage",
            "Storage-Tech Pipeline",
            summary_lines.first().cloned().unwrap_or_else(|| "Automated hopper/container storage pipeline".into()),
            Vec::new(),
        ),
        BehaviorModel::Mechanical { moved_summary, equations, .. } => (
            "mechanical",
            "Mechanical Piston Build",
            moved_summary.first().cloned().unwrap_or_else(|| "Piston-actuated Minecraft contraption".into()),
            equations.clone(),
        ),
        BehaviorModel::Architectural => (
            "architectural",
            "Minecraft Build",
            format!("{} blocks ({} redstone components)", block_count, redstone_count),
            Vec::new(),
        ),
    };

    let pseudocode = emit_pseudocode(&eff, &model, &headline, &notes, &signal_steps);
    let python = emit_python(&eff, &model, &headline);
    let javascript = emit_javascript(&eff, &model, &headline);
    let verilog = emit_verilog(&eff, &model, &headline);
    let dsl = emit_dsl(&eff);

    DecompileReport {
        name: eff.name.clone(),
        kind: kind.into(),
        kind_label: kind_label.into(),
        headline,
        version: version.as_str().into(),
        block_count,
        redstone_count,
        latency_gt,
        period_gt,
        inputs: eff.inputs.iter().map(|p| (p.name.clone(), p.pos, p.kind.as_str().into())).collect(),
        outputs: eff.outputs.iter().map(|p| (p.name.clone(), p.pos, p.kind.as_str().into())).collect(),
        equations,
        notes,
        signal_steps,
        pseudocode,
        python,
        javascript,
        verilog,
        dsl,
    }
}
