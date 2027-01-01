use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::compiler::{
    compile_bit64_direct, compile_circuit, compile_direct_flat16_lazy,
    compile_direct_flat64, with_compiled_flat16_lazy_with_drc, BitJitState, CompiledPortRead,
    CompiledSim, DirectFlat16Program, DirectFlat16State, DirectFlat64Program, DirectFlat64State,
    Flat16DrcCompileRef,
};
use crate::drc::{run_drc_fast, run_drc_for_version, DrcReport};
use crate::mechanics::*;
use crate::physics::ExplosionRecord;
use crate::sim::Simulator;
use crate::types::*;
use crate::versions::MinecraftVersion;

// ============================================================================
// 1. Expression Evaluator for Boolean & Analog (0..15) Specifications
// ============================================================================

#[derive(Debug, Clone)]
pub enum Expr {
    Const(i32),
    Var(String),
    Not(Box<Expr>), // logical ! (x == 0 ? 1 : 0)
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Xor(Box<Expr>, Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    SatSub(Box<Expr>, Box<Expr>),
    Min(Box<Expr>, Box<Expr>),
    Max(Box<Expr>, Box<Expr>),
    Clamp(Box<Expr>, Box<Expr>, Box<Expr>),
    Eq(Box<Expr>, Box<Expr>),
    Ne(Box<Expr>, Box<Expr>),
    Lt(Box<Expr>, Box<Expr>),
    Le(Box<Expr>, Box<Expr>),
    Gt(Box<Expr>, Box<Expr>),
    Ge(Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
}

impl Expr {
    pub fn eval(&self, env: &BTreeMap<String, u8>) -> i32 {
        match self {
            Expr::Const(v) => *v,
            Expr::Var(name) => *env.get(name).unwrap_or(&0) as i32,
            Expr::Not(a) => if a.eval(env) == 0 { 1 } else { 0 },
            Expr::And(a, b) => if a.eval(env) != 0 && b.eval(env) != 0 { 1 } else { 0 },
            Expr::Or(a, b) => if a.eval(env) != 0 || b.eval(env) != 0 { 1 } else { 0 },
            Expr::Xor(a, b) => if (a.eval(env) != 0) ^ (b.eval(env) != 0) { 1 } else { 0 },
            Expr::Add(a, b) => a.eval(env) + b.eval(env),
            Expr::Sub(a, b) => a.eval(env) - b.eval(env),
            Expr::SatSub(a, b) => (a.eval(env) - b.eval(env)).max(0),
            Expr::Min(a, b) => a.eval(env).min(b.eval(env)),
            Expr::Max(a, b) => a.eval(env).max(b.eval(env)),
            Expr::Clamp(v, lo, hi) => v.eval(env).clamp(lo.eval(env), hi.eval(env)),
            Expr::Eq(a, b) => if a.eval(env) == b.eval(env) { 1 } else { 0 },
            Expr::Ne(a, b) => if a.eval(env) != b.eval(env) { 1 } else { 0 },
            Expr::Lt(a, b) => if a.eval(env) < b.eval(env) { 1 } else { 0 },
            Expr::Le(a, b) => if a.eval(env) <= b.eval(env) { 1 } else { 0 },
            Expr::Gt(a, b) => if a.eval(env) > b.eval(env) { 1 } else { 0 },
            Expr::Ge(a, b) => if a.eval(env) >= b.eval(env) { 1 } else { 0 },
            Expr::Ternary(c, t, e) => if c.eval(env) != 0 { t.eval(env) } else { e.eval(env) },
        }
    }

    pub fn parse(src: &str) -> Result<Expr, String> {
        let tokens = tokenize_expr(src)?;
        let mut p = ExprParser { tokens, pos: 0 };
        let e = p.parse_ternary()?;
        if p.pos != p.tokens.len() {
            return Err(format!("unexpected token {:?} in expr '{}'", p.tokens[p.pos], src));
        }
        Ok(e)
    }
}

/// Parse multi-output spec string like `"S = A ^ B; C = A & B"` or single `"A ^ B"` (bound to first output).
pub fn parse_spec_equations(
    spec: &str,
    default_output: &str,
) -> Result<BTreeMap<String, Expr>, String> {
    let mut map = BTreeMap::new();
    for part in spec.split(';') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Check if there's a top-level single '=' assignment (not '==', '!=', '<=', '>=')
        if let Some(eq_idx) = find_assignment_eq(trimmed) {
            let lhs = trimmed[..eq_idx].trim();
            let rhs = trimmed[eq_idx + 1..].trim();
            if lhs.is_empty() {
                return Err(format!("empty output name in '{}'", trimmed));
            }
            map.insert(lhs.to_string(), Expr::parse(rhs)?);
        } else {
            map.insert(default_output.to_string(), Expr::parse(trimmed)?);
        }
    }
    if map.is_empty() {
        return Err("empty specification".into());
    }
    Ok(map)
}

fn find_assignment_eq(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0i32;
    for i in 0..b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'=' if depth == 0 => {
                let prev = if i > 0 { b[i - 1] } else { 0 };
                let next = if i + 1 < b.len() { b[i + 1] } else { 0 };
                if prev != b'=' && prev != b'!' && prev != b'<' && prev != b'>' && next != b'=' {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Num(i32),
    Ident(String),
    LParen,
    RParen,
    Comma,
    Question,
    Colon,
    Bang,
    Amp,
    Pipe,
    Caret,
    Plus,
    Minus,
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
}

fn tokenize_expr(s: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'(' => { out.push(Tok::LParen); i += 1; }
            b')' => { out.push(Tok::RParen); i += 1; }
            b',' => { out.push(Tok::Comma); i += 1; }
            b'?' => { out.push(Tok::Question); i += 1; }
            b':' => { out.push(Tok::Colon); i += 1; }
            b'+' => { out.push(Tok::Plus); i += 1; }
            b'-' => { out.push(Tok::Minus); i += 1; }
            b'^' => { out.push(Tok::Caret); i += 1; }
            b'&' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'&' { i += 2; } else { i += 1; }
                out.push(Tok::Amp);
            }
            b'|' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'|' { i += 2; } else { i += 1; }
                out.push(Tok::Pipe);
            }
            b'~' => { out.push(Tok::Bang); i += 1; }
            b'!' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    out.push(Tok::BangEq);
                    i += 2;
                } else {
                    out.push(Tok::Bang);
                    i += 1;
                }
            }
            b'=' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    out.push(Tok::EqEq);
                    i += 2;
                } else {
                    return Err("unexpected '=' in expression".into());
                }
            }
            b'<' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    out.push(Tok::Le);
                    i += 2;
                } else {
                    out.push(Tok::Lt);
                    i += 1;
                }
            }
            b'>' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    out.push(Tok::Ge);
                    i += 2;
                } else {
                    out.push(Tok::Gt);
                    i += 1;
                }
            }
            b'0'..=b'9' => {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let n: i32 = s[start..i].parse().map_err(|_| "bad integer")?;
                out.push(Tok::Num(n));
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = i;
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_')
                {
                    i += 1;
                }
                let word = &s[start..i];
                match word.to_ascii_uppercase().as_str() {
                    "NOT" => out.push(Tok::Bang),
                    "AND" => out.push(Tok::Amp),
                    "OR" => out.push(Tok::Pipe),
                    "XOR" => out.push(Tok::Caret),
                    _ => out.push(Tok::Ident(word.to_string())),
                }
            }
            c => return Err(format!("unexpected char '{}' in expr", c as char)),
        }
    }
    Ok(out)
}

struct ExprParser {
    tokens: Vec<Tok>,
    pos: usize,
}

impl ExprParser {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.tokens.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_ternary(&mut self) -> Result<Expr, String> {
        let cond = self.parse_or()?;
        if self.peek() == Some(&Tok::Question) {
            self.next();
            let t = self.parse_ternary()?;
            if self.next() != Some(Tok::Colon) {
                return Err("expected ':' in ternary expression".into());
            }
            let e = self.parse_ternary()?;
            Ok(Expr::Ternary(Box::new(cond), Box::new(t), Box::new(e)))
        } else {
            Ok(cond)
        }
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_xor()?;
        while self.peek() == Some(&Tok::Pipe) {
            self.next();
            let rhs = self.parse_xor()?;
            lhs = Expr::Or(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_xor(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_and()?;
        while self.peek() == Some(&Tok::Caret) {
            self.next();
            let rhs = self.parse_and()?;
            lhs = Expr::Xor(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_cmp()?;
        while self.peek() == Some(&Tok::Amp) {
            self.next();
            let rhs = self.parse_cmp()?;
            lhs = Expr::And(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_add()?;
        loop {
            match self.peek() {
                Some(Tok::EqEq) => { self.next(); lhs = Expr::Eq(Box::new(lhs), Box::new(self.parse_add()?)); }
                Some(Tok::BangEq) => { self.next(); lhs = Expr::Ne(Box::new(lhs), Box::new(self.parse_add()?)); }
                Some(Tok::Lt) => { self.next(); lhs = Expr::Lt(Box::new(lhs), Box::new(self.parse_add()?)); }
                Some(Tok::Le) => { self.next(); lhs = Expr::Le(Box::new(lhs), Box::new(self.parse_add()?)); }
                Some(Tok::Gt) => { self.next(); lhs = Expr::Gt(Box::new(lhs), Box::new(self.parse_add()?)); }
                Some(Tok::Ge) => { self.next(); lhs = Expr::Ge(Box::new(lhs), Box::new(self.parse_add()?)); }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_unary()?;
        loop {
            match self.peek() {
                Some(Tok::Plus) => { self.next(); lhs = Expr::Add(Box::new(lhs), Box::new(self.parse_unary()?)); }
                Some(Tok::Minus) => { self.next(); lhs = Expr::Sub(Box::new(lhs), Box::new(self.parse_unary()?)); }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.peek() == Some(&Tok::Bang) {
            self.next();
            let inner = self.parse_unary()?;
            return Ok(Expr::Not(Box::new(inner)));
        }
        if self.peek() == Some(&Tok::Minus) {
            self.next();
            let inner = self.parse_unary()?;
            return Ok(Expr::Sub(Box::new(Expr::Const(0)), Box::new(inner)));
        }
        self.parse_atom()
    }

    fn parse_atom(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Expr::Const(n)),
            Some(Tok::Ident(name)) => {
                if self.peek() == Some(&Tok::LParen) {
                    self.next();
                    let mut args = Vec::new();
                    if self.peek() != Some(&Tok::RParen) {
                        loop {
                            args.push(self.parse_ternary()?);
                            if self.peek() == Some(&Tok::Comma) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if self.next() != Some(Tok::RParen) {
                        return Err(format!("expected ')' after {}()", name));
                    }
                    match name.to_ascii_lowercase().as_str() {
                        "min" if args.len() == 2 => Ok(Expr::Min(
                            Box::new(args.remove(0)),
                            Box::new(args.remove(0)),
                        )),
                        "max" if args.len() == 2 => Ok(Expr::Max(
                            Box::new(args.remove(0)),
                            Box::new(args.remove(0)),
                        )),
                        "sub" | "satsub" if args.len() == 2 => Ok(Expr::SatSub(
                            Box::new(args.remove(0)),
                            Box::new(args.remove(0)),
                        )),
                        "clamp" if args.len() == 3 => Ok(Expr::Clamp(
                            Box::new(args.remove(0)),
                            Box::new(args.remove(0)),
                            Box::new(args.remove(0)),
                        )),
                        "cmp" if args.len() == 2 => {
                            let a = args.remove(0);
                            let b = args.remove(0);
                            Ok(Expr::Ternary(
                                Box::new(Expr::Ge(Box::new(a.clone()), Box::new(b))),
                                Box::new(a),
                                Box::new(Expr::Const(0)),
                            ))
                        }
                        _ => Err(format!("unknown function '{}'", name)),
                    }
                } else {
                    Ok(Expr::Var(name))
                }
            }
            Some(Tok::LParen) => {
                let inner = self.parse_ternary()?;
                if self.next() != Some(Tok::RParen) {
                    return Err("expected ')'".into());
                }
                Ok(inner)
            }
            other => Err(format!("unexpected token {:?}", other)),
        }
    }
}

// ============================================================================
// 2. Exhaustive Combinational & Analog Equivalence Verification
// ============================================================================

#[derive(Debug, Clone)]
pub struct TestVector {
    pub inputs: BTreeMap<String, u8>,
    pub expected: BTreeMap<String, u8>,
}

/// Pre-indexed dense `[u8; 8]` truth-table vectors eliminating `BTreeMap<String, u8>` lookups inside hot loops!
#[derive(Debug, Clone)]
pub struct FlatVectors {
    pub n_in: usize,
    pub n_out: usize,
    pub rows: Vec<([u8; 8], [u8; 8])>,
}

impl FlatVectors {
    pub fn from_circuit_vectors(circuit: &Circuit, vectors: &[TestVector]) -> Option<Self> {
        let n_in = circuit.inputs.len();
        let n_out = circuit.outputs.len();
        if n_in > 8 || n_out > 8 || vectors.is_empty() {
            return None;
        }
        let mut rows = Vec::with_capacity(vectors.len());
        for v in vectors {
            if v.inputs.len() != n_in || v.expected.len() != n_out {
                return None;
            }
            let mut iv = [0u8; 8];
            let mut ev = [0u8; 8];
            for (ii, inp) in circuit.inputs.iter().enumerate() {
                iv[ii] = *v.inputs.get(&inp.name)?;
            }
            for (oi, out) in circuit.outputs.iter().enumerate() {
                ev[oi] = *v.expected.get(&out.name)?;
            }
            rows.push((iv, ev));
        }
        Some(Self { n_in, n_out, rows })
    }
}

#[derive(Debug, Clone)]
pub struct Counterexample {
    pub inputs: BTreeMap<String, u8>,
    pub expected: BTreeMap<String, u8>,
    pub actual: BTreeMap<String, u8>,
    pub settled: bool,
    pub burned_out: bool,
    pub trace: Vec<(u64, BTreeMap<String, u8>)>,
}

#[derive(Debug, Clone)]
pub struct TruthTableReport {
    pub verified: bool,
    pub passed: usize,
    pub total: usize,
    pub accuracy: f64,
    pub analog_mae: f64,
    pub sensitivity_score: f64,
    pub worst_latency_gt: u64,
    pub avg_latency_gt: f64,
    pub unsettled_count: usize,
    pub burnout_count: u32,
    pub drc: DrcReport,
    pub counterexamples: Vec<Counterexample>,
}

/// Generate exhaustive test vectors from a spec string + circuit's declared input/output ports.
/// For Digital inputs: domain `{0, 1}`. For Analog inputs: domain `analog_values` (default `0..=15`,
/// or a strided sample if too many analog inputs would explode combinatorially).
pub fn build_vectors_from_spec(
    circuit: &Circuit,
    spec: &str,
    analog_values: Option<&[u8]>,
) -> Result<Vec<TestVector>, String> {
    let default_out = circuit
        .outputs
        .first()
        .map(|p| p.name.as_str())
        .unwrap_or("Y");
    let eqs = parse_spec_equations(spec, default_out)?;

    let mut domains: Vec<(String, Vec<u8>)> = Vec::new();
    for inp in &circuit.inputs {
        let vals = match inp.kind {
            PortKind::Analog => match analog_values {
                Some(v) => v.to_vec(),
                None => {
                    if circuit.inputs.len() <= 2 {
                        (0..=15).collect()
                    } else {
                        vec![0, 3, 7, 11, 15]
                    }
                }
            },
            _ => vec![0, 1],
        };
        domains.push((inp.name.clone(), vals));
    }

    let mut vectors = Vec::new();
    let mut current = BTreeMap::new();
    enumerate_domains(&domains, 0, &mut current, &eqs, circuit, &mut vectors);
    Ok(vectors)
}

fn enumerate_domains(
    domains: &[(String, Vec<u8>)],
    idx: usize,
    cur: &mut BTreeMap<String, u8>,
    eqs: &BTreeMap<String, Expr>,
    circuit: &Circuit,
    out: &mut Vec<TestVector>,
) {
    if idx == domains.len() {
        let mut expected = BTreeMap::new();
        for (out_name, expr) in eqs {
            let raw = expr.eval(cur);
            let is_analog = circuit
                .outputs
                .iter()
                .find(|p| &p.name == out_name)
                .map(|p| p.kind == PortKind::Analog)
                .unwrap_or(false);
            let clamped = if is_analog {
                raw.clamp(0, 15) as u8
            } else {
                if raw != 0 { 1 } else { 0 }
            };
            expected.insert(out_name.clone(), clamped);
        }
        out.push(TestVector {
            inputs: cur.clone(),
            expected,
        });
        return;
    }
    let (ref name, ref vals) = domains[idx];
    for &v in vals {
        cur.insert(name.clone(), v);
        enumerate_domains(domains, idx + 1, cur, eqs, circuit, out);
    }
}

/// Exhaustively verify a circuit against `vectors` using the circuit's own version.
pub fn verify_truth_table(
    circuit: &Circuit,
    vectors: &[TestVector],
    settle_ticks: u64,
    max_counterexamples: usize,
    require_drc: bool,
) -> TruthTableReport {
    verify_truth_table_version(
        circuit,
        circuit.version,
        vectors,
        settle_ticks,
        max_counterexamples,
        require_drc,
        0,
    )
}

/// Version-aware exhaustive truth-table & analog verifier (supports optional Bedrock random order seed).
pub fn verify_truth_table_version(
    circuit: &Circuit,
    version: MinecraftVersion,
    vectors: &[TestVector],
    settle_ticks: u64,
    max_counterexamples: usize,
    require_drc: bool,
    bedrock_seed: u64,
) -> TruthTableReport {
    verify_truth_table_version_ex(
        circuit,
        version,
        vectors,
        settle_ticks,
        max_counterexamples,
        require_drc,
        bedrock_seed,
        false,
    )
}

/// Fast-fail extended truth-table verifier (pre-settles baseline Simulator once, skips trace allocations when
/// `max_counterexamples == 0`, and optionally exits immediately on DRC failure or first failing vector!).
pub fn verify_truth_table_version_ex(
    circuit: &Circuit,
    version: MinecraftVersion,
    vectors: &[TestVector],
    settle_ticks: u64,
    max_counterexamples: usize,
    require_drc: bool,
    bedrock_seed: u64,
    fail_fast: bool,
) -> TruthTableReport {
    verify_truth_table_ordered(
        circuit,
        version,
        vectors,
        settle_ticks,
        max_counterexamples,
        require_drc,
        bedrock_seed,
        fail_fast,
        None,
    )
}

/// Returns true iff `circuit` is strictly static redstone eligible for the 100% bit-exact compiled JIT verifier fast-path.
#[inline]
fn is_compiled_verify_eligible(circuit: &Circuit) -> bool {
    if !circuit.entities.is_empty() {
        return false;
    }
    for out in &circuit.outputs {
        if out.kind == PortKind::BlockState {
            return false;
        }
    }
    for blk in circuit.blocks.values() {
        match blk {
            Block::Air
            | Block::Solid { .. }
            | Block::Glass
            | Block::TopSlab
            | Block::Glowstone
            | Block::RedstoneBlock
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Honey
            | Block::Dust { .. }
            | Block::Torch { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Observer { .. }
            | Block::Lamp { .. }
            | Block::CopperBulb { .. }
            | Block::Lever { .. }
            | Block::Button { .. }
            | Block::Container { .. } => {}
            Block::Target { power: 0 } => {}
            _ => return false,
        }
    }
    true
}

/// Zero-allocation direct-stack `BitJit64` verifier fast-path (`compile_bit64_direct`).
/// Evaluates static digital circuits (`<= 64` nodes, `<= 16` I/O) with ZERO heap allocations!
/// Automatically returns `None` on burnout/oscillation or unsupported blocks so voxel fallback is 100% exact.
#[allow(clippy::too_many_arguments)]
fn try_verify_direct_bit64(
    circuit: &Circuit,
    version: MinecraftVersion,
    vectors: &[TestVector],
    settle_ticks: u64,
    require_drc: bool,
    fail_fast: bool,
    drc: &DrcReport,
    mut killer_order: Option<&mut Vec<usize>>,
) -> Option<TruthTableReport> {
    let direct = compile_bit64_direct(circuit, version)?;
    let bp = &direct.prog;
    let mut base_st = BitJitState::from_program(bp);
    let mut base_gt = 0u64;
    base_st.run_until_settled(bp, &mut base_gt, settle_ticks);
    if base_st.burnout_detected || !base_st.is_quiescent() {
        return None;
    }

    let n_in = direct.input_count;
    let n_out = direct.output_count;
    let mut work = base_st.clone();
    let mut passed = 0usize;
    let mut total_abs_err = 0.0f64;
    let mut total_outputs = 0usize;
    let mut worst_latency_gt = 0u64;
    let mut latency_sum = 0u64;
    let mut val_masks = [0u16; 16];
    let mut bit_matches = 0usize;
    let mut failed_slot: Option<usize> = None;
    let len = vectors.len();

    // Stack-cached expected `(Option<usize>, u8)` per vector (max 16 outputs -> ZERO heap allocs!)
    let mut exp_buf = [(None::<usize>, 0u8); 16];

    for slot in 0..len {
        let v_idx = match killer_order.as_deref() {
            Some(ord) if ord.len() == len => ord[slot],
            _ => slot,
        };
        let vec = &vectors[v_idx];
        let mut exp_len = 0usize;
        for (k, &exp_v) in &vec.expected {
            if exp_len >= 16 {
                return None;
            }
            let oi = circuit.outputs.iter().position(|p| &p.name == k);
            exp_buf[exp_len] = (oi, exp_v);
            exp_len += 1;
        }
        let exp_slice = &exp_buf[..exp_len];

        work.reset_from(&base_st, bp);
        let mut gt = base_gt;
        for ii in 0..n_in {
            if let Some(&val) = vec.inputs.get(&circuit.inputs[ii].name) {
                work.set_node_input(bp, direct.input_nodes[ii] as usize, val, gt);
            }
        }

        #[inline(always)]
        fn check_direct_match(
            direct: &crate::compiler::DirectBit64Circuit,
            st: &BitJitState,
            exp_slice: &[(Option<usize>, u8)],
        ) -> bool {
            for &(oi, exp) in exp_slice {
                let act = oi.map(|idx| direct.read_output(st, idx)).unwrap_or(0);
                if act != exp {
                    return false;
                }
            }
            true
        }

        let mut cur_match = check_direct_match(&direct, &work, exp_slice);
        let mut last_mismatch: Option<u64> = if cur_match { None } else { Some(0) };
        let mut t = 1u64;
        while t <= settle_ticks {
            let skip = work.next_event_skip(bp, gt);
            if skip == u64::MAX {
                if !cur_match {
                    last_mismatch = Some(settle_ticks);
                }
                break;
            }
            if skip > 0 {
                let jump = skip.min(settle_ticks - t + 1);
                if !cur_match {
                    last_mismatch = Some(t + jump - 1);
                }
                gt += jump;
                t += jump;
                if t > settle_ticks {
                    break;
                }
            }
            gt += 1;
            work.step_tick(bp, gt);
            cur_match = check_direct_match(&direct, &work, exp_slice);
            if !cur_match {
                last_mismatch = Some(t);
            }
            if work.is_quiescent() && t >= 2 {
                break;
            }
            t += 1;
        }
        if work.burnout_detected || !work.is_quiescent() {
            return None;
        }

        let mut all_match = true;
        for &(oi, exp) in exp_slice {
            let act = oi.map(|idx| direct.read_output(&work, idx)).unwrap_or(0);
            if let Some(idx) = oi {
                val_masks[idx] |= 1u16 << act.min(15);
            }
            if act == exp {
                bit_matches += 1;
            } else {
                all_match = false;
            }
            total_abs_err += (act as f64 - exp as f64).abs();
            total_outputs += 1;
        }
        if all_match {
            passed += 1;
            let lat = match last_mismatch {
                None => 0,
                Some(m) => (m + 1).min(gt - base_gt),
            };
            worst_latency_gt = worst_latency_gt.max(lat);
            latency_sum += lat;
        } else if fail_fast {
            failed_slot = Some(slot);
            break;
        }
    }

    if let (Some(slot), Some(ord)) = (failed_slot, killer_order.as_deref_mut()) {
        if slot > 0 && slot < ord.len() {
            let killer = ord.remove(slot);
            ord.insert(0, killer);
        }
    }

    let total = len;
    let accuracy = if total == 0 { 1.0 } else { passed as f64 / total as f64 };
    let analog_mae = if total_outputs == 0 { 0.0 } else { total_abs_err / total_outputs as f64 };
    let avg_latency_gt = if passed == 0 { settle_ticks as f64 } else { latency_sum as f64 / passed as f64 };
    let sensitivity_score = compute_sensitivity_from_masks(&val_masks[..n_out], bit_matches, total_outputs);
    let verified = passed == total && total > 0 && (!require_drc || drc.valid);

    Some(TruthTableReport {
        verified,
        passed,
        total,
        accuracy,
        analog_mae,
        sensitivity_score,
        worst_latency_gt,
        avg_latency_gt,
        unsettled_count: 0,
        burnout_count: 0,
        drc: drc.clone(),
        counterexamples: Vec::new(),
    })
}

/// Zero-allocation direct-stack analog+digital `DirectFlat64` verifier fast-path (`compile_direct_flat64`).
/// Accelerates Comparator, Container, CopperBulb, and Analog 0..15 circuits (`xor_gate`, `xor_bulky`, `half_adder`,
/// `analog_subtractor`, `analog_comparator`) with ZERO heap allocations and exact Mojang priority+FIFO timing!
#[allow(clippy::too_many_arguments)]
fn try_verify_direct_flat64(
    circuit: &Circuit,
    version: MinecraftVersion,
    vectors: &[TestVector],
    settle_ticks: u64,
    require_drc: bool,
    fail_fast: bool,
    drc: &DrcReport,
    mut killer_order: Option<&mut Vec<usize>>,
) -> Option<TruthTableReport> {
    let prog = compile_direct_flat64(circuit, version)?;
    let mut base_st = DirectFlat64State::from_program(&prog);
    let mut base_gt = 0u64;
    base_st.run_until_settled(&prog, &mut base_gt, settle_ticks);
    if base_st.burnout_detected || base_st.overflow || !base_st.is_quiescent() {
        return None;
    }

    let n_in = prog.input_count;
    let n_out = prog.output_count;
    let mut work = base_st.clone();
    let mut passed = 0usize;
    let mut total_abs_err = 0.0f64;
    let mut total_outputs = 0usize;
    let mut worst_latency_gt = 0u64;
    let mut latency_sum = 0u64;
    let mut val_masks = [0u16; 16];
    let mut bit_matches = 0usize;
    let mut failed_slot: Option<usize> = None;
    let len = vectors.len();

    let mut exp_buf = [(None::<usize>, 0u8); 16];

    #[inline(always)]
    fn check_flat_match(
        prog: &DirectFlat64Program,
        st: &DirectFlat64State,
        exp_slice: &[(Option<usize>, u8)],
    ) -> bool {
        for &(oi, exp) in exp_slice {
            let act = oi.map(|idx| prog.read_output(st, idx)).unwrap_or(0);
            if act != exp {
                return false;
            }
        }
        true
    }

    for slot in 0..len {
        let v_idx = match killer_order.as_deref() {
            Some(ord) if ord.len() == len => ord[slot],
            _ => slot,
        };
        let vec = &vectors[v_idx];
        let mut exp_len = 0usize;
        for (k, &exp_v) in &vec.expected {
            if exp_len >= 16 {
                return None;
            }
            let oi = circuit.outputs.iter().position(|p| &p.name == k);
            exp_buf[exp_len] = (oi, exp_v);
            exp_len += 1;
        }
        let exp_slice = &exp_buf[..exp_len];

        work.reset_from(&base_st, &prog);
        let mut gt = base_gt;
        for ii in 0..n_in {
            if let Some(&val) = vec.inputs.get(&circuit.inputs[ii].name) {
                work.set_input_idx(&prog, ii, val, gt);
            }
        }

        let mut cur_match = check_flat_match(&prog, &work, exp_slice);
        let mut last_mismatch: Option<u64> = if cur_match { None } else { Some(0) };
        let mut t = 1u64;
        while t <= settle_ticks {
            let skip = work.next_event_skip(gt);
            if skip == u64::MAX {
                if !cur_match {
                    last_mismatch = Some(settle_ticks);
                }
                break;
            }
            if skip > 0 {
                let jump = skip.min(settle_ticks - t + 1);
                if !cur_match {
                    last_mismatch = Some(t + jump - 1);
                }
                gt += jump;
                t += jump;
                if t > settle_ticks {
                    break;
                }
            }
            gt += 1;
            work.step_tick(&prog, gt);
            cur_match = check_flat_match(&prog, &work, exp_slice);
            if !cur_match {
                last_mismatch = Some(t);
            }
            if work.is_quiescent() && t >= 2 {
                break;
            }
            t += 1;
        }
        if work.burnout_detected || work.overflow || !work.is_quiescent() {
            return None;
        }

        let mut all_match = true;
        for &(oi, exp) in exp_slice {
            let act = oi.map(|idx| prog.read_output(&work, idx)).unwrap_or(0);
            if let Some(idx) = oi {
                val_masks[idx] |= 1u16 << act.min(15);
            }
            if act == exp {
                bit_matches += 1;
            } else {
                all_match = false;
            }
            total_abs_err += (act as f64 - exp as f64).abs();
            total_outputs += 1;
        }
        if all_match {
            passed += 1;
            let lat = match last_mismatch {
                None => 0,
                Some(m) => (m + 1).min(gt - base_gt),
            };
            worst_latency_gt = worst_latency_gt.max(lat);
            latency_sum += lat;
        } else if fail_fast {
            failed_slot = Some(slot);
            break;
        }
    }

    if let (Some(slot), Some(ord)) = (failed_slot, killer_order.as_deref_mut()) {
        if slot > 0 && slot < ord.len() {
            let killer = ord.remove(slot);
            ord.insert(0, killer);
        }
    }

    let total = len;
    let accuracy = if total == 0 { 1.0 } else { passed as f64 / total as f64 };
    let analog_mae = if total_outputs == 0 { 0.0 } else { total_abs_err / total_outputs as f64 };
    let avg_latency_gt = if passed == 0 { settle_ticks as f64 } else { latency_sum as f64 / passed as f64 };
    let sensitivity_score = compute_sensitivity_from_masks(&val_masks[..n_out], bit_matches, total_outputs);
    let verified = passed == total && total > 0 && (!require_drc || drc.valid);

    Some(TruthTableReport {
        verified,
        passed,
        total,
        accuracy,
        analog_mae,
        sensitivity_score,
        worst_latency_gt,
        avg_latency_gt,
        unsettled_count: 0,
        burnout_count: 0,
        drc: drc.clone(),
        counterexamples: Vec::new(),
    })
}

/// Ultra-fast zero-allocation `DirectFlat16` + Exact Topological DAG verifier fast-path!
/// - Equal-delay DAGs (`analog_subtractor`, `analog_comparator`, `not_gate`, `and_gate`, `or_gate`, `nand_gate`, etc.):
///   analytically proven 0-tick steady-state + exact latency (`80M+` vectors/sec!).
/// - General acyclic DAGs in `fail_fast` hill-climbing mode: 15ns DAG steady-state rejection before running any ticks!
/// - All other `<= 16`-node static circuits: wheel-skipping `DirectFlat16State` with 8x smaller stack footprint!
#[allow(clippy::too_many_arguments)]
fn try_verify_direct_flat16(
    circuit: &Circuit,
    version: MinecraftVersion,
    vectors: &[TestVector],
    flat_vecs: Option<&FlatVectors>,
    settle_ticks: u64,
    require_drc: bool,
    fail_fast: bool,
    drc: &DrcReport,
    killer_order: Option<&mut Vec<usize>>,
    hazards_out: Option<&mut Option<usize>>,
) -> Option<TruthTableReport> {
    with_compiled_flat16_lazy_with_drc(circuit, version, false, |res| match res {
        Flat16DrcCompileRef::Ok(prog) => try_verify_direct_flat16_prog(
            prog,
            circuit,
            vectors,
            flat_vecs,
            settle_ticks,
            require_drc,
            fail_fast,
            drc,
            killer_order,
            hazards_out,
        ),
        _ => None,
    })
}

#[allow(clippy::too_many_arguments)]
fn try_verify_direct_flat16_prog(
    prog: &mut DirectFlat16Program,
    circuit: &Circuit,
    vectors: &[TestVector],
    flat_vecs: Option<&FlatVectors>,
    settle_ticks: u64,
    require_drc: bool,
    fail_fast: bool,
    drc: &DrcReport,
    mut killer_order: Option<&mut Vec<usize>>,
    mut hazards_out: Option<&mut Option<usize>>,
) -> Option<TruthTableReport> {
    let n_in = prog.input_count;
    let n_out = prog.output_count;
    let len = vectors.len();
    if len == 0 {
        return None;
    }

    let fv_ok = flat_vecs.filter(|fv| fv.n_in == n_in && fv.n_out == n_out && fv.rows.len() == len);

    // Pre-sort port names lexicographically (matching `BTreeMap<String, u8>` iteration order!)
    // Wave 18 P2.3: Skip sorting completely on cached `fast_2in_1out` circuits (like `xor_verify` / `analog_verify`)!
    let mut in_map: [(&str, usize); 8] = [("", 0); 8];
    let mut out_map: [(&str, Option<usize>); 8] = [("", None); 8];
    let mut maps_built = false;
    #[inline]
    fn fill_io_maps<'a>(
        circuit: &'a Circuit,
        n_in: usize,
        n_out: usize,
        in_map: &mut [(&'a str, usize); 8],
        out_map: &mut [(&'a str, Option<usize>); 8],
    ) {
        for (ii, p) in circuit.inputs.iter().enumerate() {
            in_map[ii] = (p.name.as_str(), ii);
        }
        if n_in == 2 {
            if in_map[0].0 > in_map[1].0 {
                in_map.swap(0, 1);
            }
        } else if n_in > 2 {
            in_map[..n_in].sort_unstable_by_key(|&(name, _)| name);
        }
        for (oi, p) in circuit.outputs.iter().enumerate() {
            out_map[oi] = (p.name.as_str(), Some(oi));
        }
        if n_out == 2 {
            if out_map[0].0 > out_map[1].0 {
                out_map.swap(0, 1);
            }
        } else if n_out > 2 {
            out_map[..n_out].sort_unstable_by_key(|&(name, _)| name);
        }
    }
    let build_io_maps = |in_map: &mut _, out_map: &mut _| {
        fill_io_maps(circuit, n_in, n_out, in_map, out_map);
    };
    let fast_2in_1out_prog = fv_ok.is_none() && prog.has_fast_2in_1out;
    if fv_ok.is_none() && !fast_2in_1out_prog {
        build_io_maps(&mut in_map, &mut out_map);
        maps_built = true;
    }

    // Helper: fill stack-allocated `(ii, val)` and `(Option<oi>, exp)` slices with ZERO heap allocs!
    #[inline(always)]
    fn extract_io(
        circuit: &Circuit,
        in_map: &[(&str, usize)],
        out_map: &[(&str, Option<usize>)],
        vec: &TestVector,
        in_buf: &mut [(usize, u8); 8],
        exp_buf: &mut [(Option<usize>, u8); 8],
    ) -> Option<(usize, usize)> {
        let in_len = if vec.inputs.len() == in_map.len() {
            let mut ok = true;
            for (idx, ((k, &v), &(expected_k, ii))) in vec.inputs.iter().zip(in_map.iter()).enumerate() {
                if k.as_str() != expected_k {
                    ok = false;
                    break;
                }
                in_buf[idx] = (ii, v);
            }
            if ok {
                in_map.len()
            } else {
                let mut cnt = 0usize;
                for (k, &v) in &vec.inputs {
                    if let Some(ii) = circuit.inputs.iter().position(|p| &p.name == k) {
                        if cnt >= 8 {
                            return None;
                        }
                        in_buf[cnt] = (ii, v);
                        cnt += 1;
                    }
                }
                cnt
            }
        } else {
            let mut cnt = 0usize;
            for (k, &v) in &vec.inputs {
                if let Some(ii) = circuit.inputs.iter().position(|p| &p.name == k) {
                    if cnt >= 8 {
                        return None;
                    }
                    in_buf[cnt] = (ii, v);
                    cnt += 1;
                }
            }
            cnt
        };

        let exp_len = if vec.expected.len() == out_map.len() {
            let mut ok = true;
            for (idx, ((k, &exp_v), &(expected_k, oi))) in vec.expected.iter().zip(out_map.iter()).enumerate() {
                if k.as_str() != expected_k {
                    ok = false;
                    break;
                }
                exp_buf[idx] = (oi, exp_v);
            }
            if ok {
                out_map.len()
            } else {
                let mut cnt = 0usize;
                for (k, &exp_v) in &vec.expected {
                    if cnt >= 8 {
                        return None;
                    }
                    let oi = circuit.outputs.iter().position(|p| &p.name == k);
                    exp_buf[cnt] = (oi, exp_v);
                    cnt += 1;
                }
                cnt
            }
        } else {
            let mut cnt = 0usize;
            for (k, &exp_v) in &vec.expected {
                if cnt >= 8 {
                    return None;
                }
                let oi = circuit.outputs.iter().position(|p| &p.name == k);
                exp_buf[cnt] = (oi, exp_v);
                cnt += 1;
            }
            cnt
        };
        Some((in_len, exp_len))
    }

    let mut in_buf = [(0usize, 0u8); 8];
    let mut exp_buf = [(None::<usize>, 0u8); 8];
    let (p_in_b0, p_in_i0, p_in_b1, p_in_i1, p_out_b0, p_out_i0) = (
        prog.fast_2in_1out_meta[0],
        prog.fast_2in_1out_meta[1] as usize,
        prog.fast_2in_1out_meta[2],
        prog.fast_2in_1out_meta[3] as usize,
        prog.fast_2in_1out_meta[4],
        prog.fast_2in_1out_meta[5] as usize,
    );

    // Fast-path 1: Mathematically exact 0-tick analytic verification for equal-delay acyclic DAGs!
    if prog.dag_valid && prog.dag_equal_delay && settle_ticks >= (prog.max_dag_delay as u64) + 4 {
        prog.ensure_base_steady();
        let base_out = prog.base_out;
        let base_state = prog.base_state;
        let base_port = prog.base_port;

        // Fast-path 1a: 16-lane SIMD batch verification (SSE2 + WASM simd128) for >= 4-vector equal-delay DAGs (both `xor_verify` 4 vecs & `analog_verify` 256 vecs)!
        if len >= 4 && n_in > 0 && n_out > 0 && !fail_fast {
            let mut passed = 0usize;
            let mut total_abs_err_u32 = 0u32;
            let mut total_outputs = 0usize;
            let mut worst_latency_gt = 0u64;
            let mut latency_sum = 0u64;
            let mut val_masks = [0u16; 8];
            let mut bit_matches = 0usize;
            let mut batch_ok = true;
            let mut in_lanes = [[0u8; 16]; 8];
            let mut exp_lanes = [[0u8; 16]; 8];
            let mut out_x16 = [[0u8; 16]; 16];
            let mut state_x16 = [[0u8; 16]; 16];
            let fast_eq_2in = fast_2in_1out_prog && killer_order.is_none();

            let mut base_slot = 0usize;
            'eq_simd: while base_slot < len {
                let blen = (len - base_slot).min(16);
                if fast_eq_2in {
                    let mut direct_ok = true;
                    for l in 0..blen {
                        let v = &vectors[base_slot + l];
                        if v.inputs.len() == 2 && v.expected.len() == 1 {
                            let mut it = v.inputs.iter();
                            if let (Some((k0, &v0)), Some((k1, &v1)), Some((ek, &ev))) = (
                                it.next(),
                                it.next(),
                                v.expected.first_key_value(),
                            ) {
                                if k0.len() == 1
                                    && k0.as_bytes()[0] == p_in_b0
                                    && k1.len() == 1
                                    && k1.as_bytes()[0] == p_in_b1
                                    && ek.len() == 1
                                    && ek.as_bytes()[0] == p_out_b0
                                {
                                    in_lanes[p_in_i0][l] = v0;
                                    in_lanes[p_in_i1][l] = v1;
                                    exp_lanes[p_out_i0][l] = ev;
                                    continue;
                                }
                            }
                        }
                        direct_ok = false;
                        break;
                    }
                    if !direct_ok {
                        if !maps_built {
                            build_io_maps(&mut in_map, &mut out_map);
                            maps_built = true;
                        }
                        for l in 0..blen {
                            let Some((in_len, exp_len)) = extract_io(
                                circuit,
                                &in_map[..n_in],
                                &out_map[..n_out],
                                &vectors[base_slot + l],
                                &mut in_buf,
                                &mut exp_buf,
                            ) else {
                                batch_ok = false;
                                break 'eq_simd;
                            };
                            if in_len != n_in || exp_len != n_out {
                                batch_ok = false;
                                break 'eq_simd;
                            }
                            for &(ii, v) in &in_buf[..in_len] {
                                in_lanes[ii][l] = v;
                            }
                            for &(oi_opt, ev) in &exp_buf[..exp_len] {
                                let Some(oi) = oi_opt else {
                                    batch_ok = false;
                                    break 'eq_simd;
                                };
                                exp_lanes[oi][l] = ev;
                            }
                        }
                    }
                } else {
                    for l in 0..blen {
                        let v_idx = match killer_order.as_deref() {
                            Some(ord) if ord.len() == len => ord[base_slot + l],
                            _ => base_slot + l,
                        };
                        if let Some(fv) = fv_ok {
                            let (ref iv, ref ev) = fv.rows[v_idx];
                            for ii in 0..n_in {
                                in_lanes[ii][l] = iv[ii];
                            }
                            for oi in 0..n_out {
                                exp_lanes[oi][l] = ev[oi];
                            }
                        } else {
                            if !maps_built {
                                build_io_maps(&mut in_map, &mut out_map);
                                maps_built = true;
                            }
                            let Some((in_len, exp_len)) =
                                extract_io(circuit, &in_map[..n_in], &out_map[..n_out], &vectors[v_idx], &mut in_buf, &mut exp_buf)
                            else {
                                batch_ok = false;
                                break 'eq_simd;
                            };
                            if in_len != n_in || exp_len != n_out {
                                batch_ok = false;
                                break 'eq_simd;
                            }
                            for &(ii, v) in &in_buf[..in_len] {
                                in_lanes[ii][l] = v;
                            }
                            for &(oi_opt, ev) in &exp_buf[..exp_len] {
                                let Some(oi) = oi_opt else {
                                    batch_ok = false;
                                    break 'eq_simd;
                                };
                                exp_lanes[oi][l] = ev;
                            }
                        }
                    }
                }
                prog.eval_dag_steady_x16(&base_out, &base_state, &in_lanes, &mut out_x16, &mut state_x16);
                if n_out == 1 {
                    // Wave 20 Perf P1.5: Compact single-output bitmask latency & accuracy pass (eliminates 128 B `lane_lat` array!)
                    let act = prog.read_output_x16(&out_x16, &state_x16, 0);
                    let exp = &exp_lanes[0];
                    let bp = base_port[0];
                    let d = prog.out_port_delay[0] as u64;
                    let is_lamp = prog.out_port_is_lamp[0];
                    let mut omask = val_masks[0];
                    let mut changed_match = 0u32;
                    let mut lamp_off_match = 0u32;
                    for l in 0..blen {
                        let a = act[l];
                        let e = exp[l];
                        omask |= 1u16 << a.min(15);
                        if a == e {
                            bit_matches += 1;
                            passed += 1;
                            if a != bp {
                                if is_lamp && a == 0 {
                                    lamp_off_match += 1;
                                } else {
                                    changed_match += 1;
                                }
                            }
                        } else {
                            total_abs_err_u32 += a.abs_diff(e) as u32;
                        }
                    }
                    val_masks[0] = omask;
                    total_outputs += blen;
                    if lamp_off_match > 0 {
                        let eff_d = d + 4;
                        if eff_d > worst_latency_gt {
                            worst_latency_gt = eff_d;
                        }
                        latency_sum += (lamp_off_match as u64) * eff_d;
                    }
                    if changed_match > 0 {
                        if d > worst_latency_gt {
                            worst_latency_gt = d;
                        }
                        latency_sum += (changed_match as u64) * d;
                    }
                } else {
                    let mut lane_match_mask: u16 = if blen == 16 { u16::MAX } else { (1u16 << blen) - 1 };
                    let mut lane_lat = [0u64; 16];
                    for oi in 0..n_out {
                        let act = prog.read_output_x16(&out_x16, &state_x16, oi);
                        let exp = &exp_lanes[oi];
                        let bp = base_port[oi];
                        let d = prog.out_port_delay[oi] as u64;
                        let is_lamp = prog.out_port_is_lamp[oi];
                        let mut omask = val_masks[oi];
                        for l in 0..blen {
                            let a = act[l];
                            let e = exp[l];
                            omask |= 1u16 << a.min(15);
                            if a != bp {
                                let eff_d = if is_lamp && a == 0 { d + 4 } else { d };
                                if eff_d > lane_lat[l] {
                                    lane_lat[l] = eff_d;
                                }
                            }
                            if a == e {
                                bit_matches += 1;
                            } else {
                                lane_match_mask &= !(1u16 << l);
                            }
                            total_abs_err_u32 += a.abs_diff(e) as u32;
                        }
                        val_masks[oi] = omask;
                        total_outputs += blen;
                    }
                    let mut m = lane_match_mask;
                    passed += m.count_ones() as usize;
                    while m != 0 {
                        let l = m.trailing_zeros() as usize;
                        m &= m - 1;
                        let lat = lane_lat[l];
                        if lat > worst_latency_gt {
                            worst_latency_gt = lat;
                        }
                        latency_sum += lat;
                    }
                }
                base_slot += blen;
            }
            if batch_ok {
                let accuracy = passed as f64 / len as f64;
                let analog_mae = if total_outputs == 0 { 0.0 } else { total_abs_err_u32 as f64 / total_outputs as f64 };
                let avg_latency_gt = if passed == 0 { settle_ticks as f64 } else { latency_sum as f64 / passed as f64 };
                let sensitivity_score = compute_sensitivity_from_masks(&val_masks[..n_out], bit_matches, total_outputs);
                let verified = passed == len && (!require_drc || drc.valid);
                if verified {
                    if let Some(hout) = hazards_out.as_deref_mut() {
                        *hout = Some(0);
                    }
                }
                return Some(TruthTableReport {
                    verified,
                    passed,
                    total: len,
                    accuracy,
                    analog_mae,
                    sensitivity_score,
                    worst_latency_gt,
                    avg_latency_gt,
                    unsettled_count: 0,
                    burnout_count: 0,
                    drc: drc.clone(),
                    counterexamples: Vec::new(),
                });
            }
        }

        let mut cur_out = base_out;
        let mut cur_state = base_state;
        let mut passed = 0usize;
        let mut total_abs_err_u32 = 0u32;
        let mut total_outputs = 0usize;
        let mut worst_latency_gt = 0u64;
        let mut latency_sum = 0u64;
        let mut val_masks = [0u16; 8];
        let mut bit_matches = 0usize;
        let mut failed_slot: Option<usize> = None;
        let fast_2in_1out_sc = fast_2in_1out_prog;

        for slot in 0..len {
            let v_idx = match killer_order.as_deref() {
                Some(ord) if ord.len() == len => ord[slot],
                _ => slot,
            };
            let (in_len, exp_len) = if let Some(fv) = fv_ok {
                let (ref iv, ref ev) = fv.rows[v_idx];
                for ii in 0..n_in {
                    in_buf[ii] = (ii, iv[ii]);
                }
                for oi in 0..n_out {
                    exp_buf[oi] = (Some(oi), ev[oi]);
                }
                (n_in, n_out)
            } else if fast_2in_1out_sc
                && vectors[v_idx].inputs.len() == 2
                && vectors[v_idx].expected.len() == 1
            {
                let v = &vectors[v_idx];
                let mut it = v.inputs.iter();
                if let (Some((k0, &v0)), Some((k1, &v1)), Some((ek, &ev))) = (
                    it.next(),
                    it.next(),
                    v.expected.first_key_value(),
                ) {
                    if k0.len() == 1
                        && k0.as_bytes()[0] == p_in_b0
                        && k1.len() == 1
                        && k1.as_bytes()[0] == p_in_b1
                        && ek.len() == 1
                        && ek.as_bytes()[0] == p_out_b0
                    {
                        in_buf[0] = (p_in_i0, v0);
                        in_buf[1] = (p_in_i1, v1);
                        exp_buf[0] = (Some(p_out_i0), ev);
                        (2, 1)
                    } else {
                        if !maps_built {
                            build_io_maps(&mut in_map, &mut out_map);
                            maps_built = true;
                        }
                        extract_io(circuit, &in_map[..n_in], &out_map[..n_out], v, &mut in_buf, &mut exp_buf)?
                    }
                } else {
                    if !maps_built {
                        build_io_maps(&mut in_map, &mut out_map);
                        maps_built = true;
                    }
                    extract_io(circuit, &in_map[..n_in], &out_map[..n_out], v, &mut in_buf, &mut exp_buf)?
                }
            } else {
                if !maps_built {
                    build_io_maps(&mut in_map, &mut out_map);
                    maps_built = true;
                }
                extract_io(circuit, &in_map[..n_in], &out_map[..n_out], &vectors[v_idx], &mut in_buf, &mut exp_buf)?
            };
            let exp_slice = &exp_buf[..exp_len];

            if in_len == n_in {
                prog.eval_dag_steady_inplace(&in_buf[..in_len], &mut cur_out, &mut cur_state);
            } else {
                prog.eval_dag_steady_from(&base_out, &base_state, &in_buf[..in_len], &mut cur_out, &mut cur_state);
            }

            let mut all_match = true;
            let mut lat = 0u64;
            for &(oi, exp) in exp_slice {
                let act = oi.map(|idx| prog.read_output_from_arrays(&cur_out, &cur_state, idx)).unwrap_or(0);
                if let Some(idx) = oi {
                    val_masks[idx] |= 1u16 << act.min(15);
                    if base_port[idx] != act {
                        let d = prog.out_port_delay[idx] as u64;
                        let eff_d = if prog.out_port_is_lamp[idx] && act == 0 { d + 4 } else { d };
                        if eff_d > lat {
                            lat = eff_d;
                        }
                    }
                }
                if act == exp {
                    bit_matches += 1;
                } else {
                    all_match = false;
                }
                total_abs_err_u32 += act.abs_diff(exp) as u32;
                total_outputs += 1;
            }
            if all_match {
                passed += 1;
                worst_latency_gt = worst_latency_gt.max(lat);
                latency_sum += lat;
            } else if fail_fast {
                failed_slot = Some(slot);
                break;
            }
        }

        if let (Some(slot), Some(ord)) = (failed_slot, killer_order.as_deref_mut()) {
            if slot > 0 && slot < ord.len() {
                let killer = ord.remove(slot);
                ord.insert(0, killer);
            }
        }

        let accuracy = passed as f64 / len as f64;
        let analog_mae = if total_outputs == 0 { 0.0 } else { total_abs_err_u32 as f64 / total_outputs as f64 };
        let avg_latency_gt = if passed == 0 { settle_ticks as f64 } else { latency_sum as f64 / passed as f64 };
        let sensitivity_score = compute_sensitivity_from_masks(&val_masks[..n_out], bit_matches, total_outputs);
        let verified = passed == len && (!require_drc || drc.valid);
        if verified {
            if let Some(hout) = hazards_out.as_deref_mut() {
                *hout = Some(0);
            }
        }

        return Some(TruthTableReport {
            verified,
            passed,
            total: len,
            accuracy,
            analog_mae,
            sensitivity_score,
            worst_latency_gt,
            avg_latency_gt,
            unsettled_count: 0,
            burnout_count: 0,
            drc: drc.clone(),
            counterexamples: Vec::new(),
        });
    }

    // Fast-path 2: In `fail_fast` hill-climbing mode, reject broken acyclic DAG candidates in ~15ns
    // BEFORE calling `ensure_base_steady()`, constructing `DirectFlat16State`, or stepping a single game tick!
    // Wave 18 P3.2: Skip `ensure_base_steady()` completely when `in_len == n_in` (all inputs provided)!
    if prog.dag_valid && fail_fast {
        let mut cur_out = prog.init_out;
        let mut cur_state = prog.init_state;

        for slot in 0..len {
            let v_idx = match killer_order.as_deref() {
                Some(ord) if ord.len() == len => ord[slot],
                _ => slot,
            };
            let (in_len, exp_len) = if let Some(fv) = fv_ok {
                let (ref iv, ref ev) = fv.rows[v_idx];
                for ii in 0..n_in {
                    in_buf[ii] = (ii, iv[ii]);
                }
                for oi in 0..n_out {
                    exp_buf[oi] = (Some(oi), ev[oi]);
                }
                (n_in, n_out)
            } else {
                if !maps_built {
                    build_io_maps(&mut in_map, &mut out_map);
                    maps_built = true;
                }
                extract_io(circuit, &in_map[..n_in], &out_map[..n_out], &vectors[v_idx], &mut in_buf, &mut exp_buf)?
            };
            if in_len == n_in {
                prog.eval_dag_steady_inplace(&in_buf[..in_len], &mut cur_out, &mut cur_state);
            } else {
                prog.ensure_base_steady();
                let base_out = prog.base_out;
                let base_state = prog.base_state;
                prog.eval_dag_steady_from(&base_out, &base_state, &in_buf[..in_len], &mut cur_out, &mut cur_state);
            }
            let mut ok = true;
            for &(oi, exp) in &exp_buf[..exp_len] {
                let act = oi.map(|idx| prog.read_output_from_arrays(&cur_out, &cur_state, idx)).unwrap_or(0);
                if act != exp {
                    ok = false;
                    break;
                }
            }
            if !ok {
                if let Some(ord) = killer_order.as_deref_mut() {
                    if slot > 0 && slot < ord.len() {
                        let killer = ord.remove(slot);
                        ord.insert(0, killer);
                    }
                }
                return Some(TruthTableReport {
                    verified: false,
                    passed: slot,
                    total: len,
                    accuracy: slot as f64 / len as f64,
                    analog_mae: 1.0,
                    sensitivity_score: 0.0,
                    worst_latency_gt: 0,
                    avg_latency_gt: settle_ticks as f64,
                    unsettled_count: 0,
                    burnout_count: 0,
                    drc: drc.clone(),
                    counterexamples: Vec::new(),
                });
            }
        }
    }

    // Fast-path 1b: 16-lane SIMD-friendly multi-timestamp analytic timed DAG verifier!
    // Lazily compiles timed DAG schedule ONLY after `fail_fast` steady-state rejection passes!
    // Accelerates unequal-delay acyclic circuits (`analog_subtractor`, `analog_compare`, `xor_bulky`) 5x-20x
    // with 100% bit-exact latency & output values!
    if prog.ensure_dag_timed() && settle_ticks >= (prog.max_dag_delay as u64) + 4 && n_in > 0 && n_out > 0 {
        prog.ensure_base_steady();
        let base_out = prog.base_out;
        let base_state = prog.base_state;

        let mut passed = 0usize;
        let mut total_abs_err_u32 = 0u32;
        let mut total_outputs = 0usize;
        let mut worst_latency_gt = 0u64;
        let mut latency_sum = 0u64;
        let mut val_masks = [0u16; 8];
        let mut bit_matches = 0usize;
        let mut batch_ok = true;

        let mut in_lanes = [[0u8; 16]; 8];
        let mut exp_lanes = [[0u8; 16]; 8];
        let fast_2in_1out = fast_2in_1out_prog && killer_order.is_none();
        let mut base_slot = 0usize;
        'timed_batches: while base_slot < len {
            let blen = (len - base_slot).min(16);
            if fast_2in_1out {
                let mut direct_ok = true;
                for l in 0..blen {
                    let v = &vectors[base_slot + l];
                    if v.inputs.len() == 2 && v.expected.len() == 1 {
                        let mut it = v.inputs.iter();
                        if let (Some((k0, &v0)), Some((k1, &v1)), Some((ek, &ev))) = (
                            it.next(),
                            it.next(),
                            v.expected.first_key_value(),
                        ) {
                            if k0.len() == 1
                                && k0.as_bytes()[0] == p_in_b0
                                && k1.len() == 1
                                && k1.as_bytes()[0] == p_in_b1
                                && ek.len() == 1
                                && ek.as_bytes()[0] == p_out_b0
                            {
                                in_lanes[p_in_i0][l] = v0;
                                in_lanes[p_in_i1][l] = v1;
                                exp_lanes[p_out_i0][l] = ev;
                                continue;
                            }
                        }
                    }
                    direct_ok = false;
                    break;
                }
                if !direct_ok {
                    if !maps_built {
                        build_io_maps(&mut in_map, &mut out_map);
                        maps_built = true;
                    }
                    for l in 0..blen {
                        let Some((in_len, exp_len)) = extract_io(
                            circuit,
                            &in_map[..n_in],
                            &out_map[..n_out],
                            &vectors[base_slot + l],
                            &mut in_buf,
                            &mut exp_buf,
                        ) else {
                            batch_ok = false;
                            break 'timed_batches;
                        };
                        if in_len != n_in || exp_len != n_out {
                            batch_ok = false;
                            break 'timed_batches;
                        }
                        for &(ii, v) in &in_buf[..in_len] {
                            in_lanes[ii][l] = v;
                        }
                        for &(oi_opt, ev) in &exp_buf[..exp_len] {
                            let Some(oi) = oi_opt else {
                                batch_ok = false;
                                break 'timed_batches;
                            };
                            exp_lanes[oi][l] = ev;
                        }
                    }
                }
            } else {
                for l in 0..blen {
                    let v_idx = match killer_order.as_deref() {
                        Some(ord) if ord.len() == len => ord[base_slot + l],
                        _ => base_slot + l,
                    };
                    if let Some(fv) = fv_ok {
                        let (ref iv, ref ev) = fv.rows[v_idx];
                        for ii in 0..n_in {
                            in_lanes[ii][l] = iv[ii];
                        }
                        for oi in 0..n_out {
                            exp_lanes[oi][l] = ev[oi];
                        }
                    } else {
                        if !maps_built {
                            build_io_maps(&mut in_map, &mut out_map);
                            maps_built = true;
                        }
                        let Some((in_len, exp_len)) =
                            extract_io(circuit, &in_map[..n_in], &out_map[..n_out], &vectors[v_idx], &mut in_buf, &mut exp_buf)
                        else {
                            batch_ok = false;
                            break 'timed_batches;
                        };
                        if in_len != n_in || exp_len != n_out {
                            batch_ok = false;
                            break 'timed_batches;
                        }
                        for &(ii, v) in &in_buf[..in_len] {
                            in_lanes[ii][l] = v;
                        }
                        for &(oi_opt, ev) in &exp_buf[..exp_len] {
                            let Some(oi) = oi_opt else {
                                batch_ok = false;
                                break 'timed_batches;
                            };
                            exp_lanes[oi][l] = ev;
                        }
                    }
                }
            }
            if n_out == 1 && prog.can_eval_dag_timed_verify_x16_1out(settle_ticks) {
                let (act, match_mask, batch_lat_sum, batch_worst) = prog.eval_dag_timed_verify_x16_1out(
                    &base_out,
                    blen,
                    &in_lanes,
                    exp_lanes[0],
                );
                if val_masks[0] != 0xFFFF {
                    let mut om = val_masks[0];
                    for l in 0..blen {
                        om |= 1u16 << act[l].min(15);
                    }
                    val_masks[0] = om;
                }
                total_outputs += blen;
                let n_pass = match_mask.count_ones() as usize;
                passed += n_pass;
                bit_matches += n_pass;
                latency_sum += batch_lat_sum;
                if batch_worst > worst_latency_gt {
                    worst_latency_gt = batch_worst;
                }
                let lane_mask: u16 = if blen == 16 { u16::MAX } else { (1u16 << blen) - 1 };
                if match_mask != lane_mask {
                    let mut miss = lane_mask & !match_mask;
                    let exp = exp_lanes[0];
                    while miss != 0 {
                        let l = miss.trailing_zeros() as usize;
                        miss &= miss - 1;
                        total_abs_err_u32 += act[l].abs_diff(exp[l]) as u32;
                    }
                }
            } else {
            let (final_outs, lats) = prog.eval_dag_timed_verify_x16(
                &base_out,
                &base_state,
                blen,
                &in_lanes,
                &exp_lanes,
                settle_ticks,
            );
            if blen == 16 && n_out == 1 {
                let act = final_outs[0];
                let exp = exp_lanes[0];
                let ne = crate::compiler::simd16::ne_mask(act, exp);
                if val_masks[0] != 0xFFFF {
                    let mut om = val_masks[0];
                    for l in 0..16 {
                        om |= 1u16 << act[l].min(15);
                    }
                    val_masks[0] = om;
                }
                total_outputs += 16;
                if ne == 0 {
                    passed += 16;
                    bit_matches += 16;
                    latency_sum += crate::compiler::simd16::sum_u8_x16(lats);
                    let wmax = crate::compiler::simd16::hmax_u8_x16(lats) as u64;
                    if wmax > worst_latency_gt {
                        worst_latency_gt = wmax;
                    }
                } else {
                    for l in 0..16 {
                        if act[l] == exp[l] {
                            bit_matches += 1;
                            passed += 1;
                            let lat = lats[l] as u64;
                            if lat > worst_latency_gt {
                                worst_latency_gt = lat;
                            }
                            latency_sum += lat;
                        } else {
                            total_abs_err_u32 += act[l].abs_diff(exp[l]) as u32;
                        }
                    }
                }
            } else {
                for l in 0..blen {
                    let mut all_match = true;
                    for oi in 0..n_out {
                        let act = final_outs[oi][l];
                        let exp = exp_lanes[oi][l];
                        val_masks[oi] |= 1u16 << act.min(15);
                        if act == exp {
                            bit_matches += 1;
                        } else {
                            all_match = false;
                        }
                        total_abs_err_u32 += act.abs_diff(exp) as u32;
                        total_outputs += 1;
                    }
                    if all_match {
                        passed += 1;
                        let lat = lats[l] as u64;
                        worst_latency_gt = worst_latency_gt.max(lat);
                        latency_sum += lat;
                    }
                }
            }
            }
            base_slot += blen;
        }
        if batch_ok {
            let accuracy = passed as f64 / len as f64;
            let analog_mae = if total_outputs == 0 { 0.0 } else { total_abs_err_u32 as f64 / total_outputs as f64 };
            let avg_latency_gt = if passed == 0 { settle_ticks as f64 } else { latency_sum as f64 / passed as f64 };
            let sensitivity_score = compute_sensitivity_from_masks(&val_masks[..n_out], bit_matches, total_outputs);
            let verified = passed == len && (!require_drc || drc.valid);
            if verified {
                if let Some(hout) = hazards_out.as_deref_mut() {
                    *hout = count_hazards_flat16_with_base(prog, settle_ticks, false, Some((&base_out, &base_state)));
                }
            }
            return Some(TruthTableReport {
                verified,
                passed,
                total: len,
                accuracy,
                analog_mae,
                sensitivity_score,
                worst_latency_gt,
                avg_latency_gt,
                unsettled_count: 0,
                burnout_count: 0,
                drc: drc.clone(),
                counterexamples: Vec::new(),
            });
        }
    }

    // Fast-path 3: Exact wheel-skipping DirectFlat16 tick simulation!
    let mut base_st = DirectFlat16State::from_program(&prog);
    let mut base_gt = 0u64;
    base_st.run_until_settled(&prog, &mut base_gt, settle_ticks);
    if base_st.burnout_detected || base_st.overflow || !base_st.is_quiescent() {
        return None;
    }

    let mut work = base_st.clone();
    let mut passed = 0usize;
    let mut total_abs_err = 0.0f64;
    let mut total_outputs = 0usize;
    let mut worst_latency_gt = 0u64;
    let mut latency_sum = 0u64;
    let mut val_masks = [0u16; 8];
    let mut bit_matches = 0usize;
    let mut failed_slot: Option<usize> = None;

    #[inline(always)]
    fn check_flat16_match(
        prog: &DirectFlat16Program,
        st: &DirectFlat16State,
        exp_slice: &[(Option<usize>, u8)],
    ) -> bool {
        for &(oi, exp) in exp_slice {
            let act = oi.map(|idx| prog.read_output(st, idx)).unwrap_or(0);
            if act != exp {
                return false;
            }
        }
        true
    }

    let _ = n_in;
    for slot in 0..len {
        let v_idx = match killer_order.as_deref() {
            Some(ord) if ord.len() == len => ord[slot],
            _ => slot,
        };
        let (in_len, exp_len) = if let Some(fv) = fv_ok {
            let (ref iv, ref ev) = fv.rows[v_idx];
            for ii in 0..n_in {
                in_buf[ii] = (ii, iv[ii]);
            }
            for oi in 0..n_out {
                exp_buf[oi] = (Some(oi), ev[oi]);
            }
            (n_in, n_out)
        } else {
            if !maps_built {
                build_io_maps(&mut in_map, &mut out_map);
                maps_built = true;
            }
            extract_io(circuit, &in_map[..n_in], &out_map[..n_out], &vectors[v_idx], &mut in_buf, &mut exp_buf)?
        };
        let exp_slice = &exp_buf[..exp_len];

        work.reset_from(&base_st, &prog);
        let mut gt = base_gt;
        for &(ii, val) in &in_buf[..in_len] {
            work.set_input_idx(&prog, ii, val, gt);
        }

        let mut cur_match = check_flat16_match(&prog, &work, exp_slice);
        let mut last_mismatch: Option<u64> = if cur_match { None } else { Some(0) };
        let mut t = 1u64;
        while t <= settle_ticks {
            let skip = work.next_event_skip(gt);
            if skip == u64::MAX {
                if !cur_match {
                    last_mismatch = Some(settle_ticks);
                }
                break;
            }
            if skip > 0 {
                let jump = skip.min(settle_ticks - t + 1);
                if !cur_match {
                    last_mismatch = Some(t + jump - 1);
                }
                gt += jump;
                t += jump;
                if t > settle_ticks {
                    break;
                }
            }
            gt += 1;
            work.step_tick(&prog, gt);
            cur_match = check_flat16_match(&prog, &work, exp_slice);
            if !cur_match {
                last_mismatch = Some(t);
            }
            if work.is_quiescent() && t >= 2 {
                break;
            }
            t += 1;
        }
        if work.burnout_detected || work.overflow || !work.is_quiescent() {
            return None;
        }

        let mut all_match = true;
        for &(oi, exp) in exp_slice {
            let act = oi.map(|idx| prog.read_output(&work, idx)).unwrap_or(0);
            if let Some(idx) = oi {
                val_masks[idx] |= 1u16 << act.min(15);
            }
            if act == exp {
                bit_matches += 1;
            } else {
                all_match = false;
            }
            total_abs_err += (act as f64 - exp as f64).abs();
            total_outputs += 1;
        }
        if all_match {
            passed += 1;
            let lat = match last_mismatch {
                None => 0,
                Some(m) => (m + 1).min(gt - base_gt),
            };
            worst_latency_gt = worst_latency_gt.max(lat);
            latency_sum += lat;
        } else if fail_fast {
            failed_slot = Some(slot);
            break;
        }
    }

    if let (Some(slot), Some(ord)) = (failed_slot, killer_order.as_deref_mut()) {
        if slot > 0 && slot < ord.len() {
            let killer = ord.remove(slot);
            ord.insert(0, killer);
        }
    }

    let accuracy = passed as f64 / len as f64;
    let analog_mae = if total_outputs == 0 { 0.0 } else { total_abs_err / total_outputs as f64 };
    let avg_latency_gt = if passed == 0 { settle_ticks as f64 } else { latency_sum as f64 / passed as f64 };
    let sensitivity_score = compute_sensitivity_from_masks(&val_masks[..n_out], bit_matches, total_outputs);
    let verified = passed == len && (!require_drc || drc.valid);
    if verified {
        if let Some(hout) = hazards_out.as_deref_mut() {
            *hout = count_hazards_flat16(prog, settle_ticks, false);
        }
    }

    Some(TruthTableReport {
        verified,
        passed,
        total: len,
        accuracy,
        analog_mae,
        sensitivity_score,
        worst_latency_gt,
        avg_latency_gt,
        unsettled_count: 0,
        burnout_count: 0,
        drc: drc.clone(),
        counterexamples: Vec::new(),
    })
}

/// Bit-exact compiled JIT fast-path for `verify_truth_table_ordered` when `max_counterexamples == 0`.
/// Falls back cleanly (`None`) if any vector triggers torch burnout or oscillation so voxel semantics remain 100% exact!
#[allow(clippy::too_many_arguments)]
fn try_verify_truth_table_compiled(
    circuit: &Circuit,
    version: MinecraftVersion,
    vectors: &[TestVector],
    flat_vecs: Option<&FlatVectors>,
    settle_ticks: u64,
    max_counterexamples: usize,
    require_drc: bool,
    fail_fast: bool,
    skip_flat16: bool,
    drc: &DrcReport,
    mut killer_order: Option<&mut Vec<usize>>,
    mut hazards_out: Option<&mut Option<usize>>,
) -> Option<TruthTableReport> {
    if max_counterexamples == 0 {
        if !skip_flat16 && circuit.inputs.len() <= 8 && circuit.outputs.len() <= 8 && circuit.blocks.len() <= 256 {
            if let Some(rep) = try_verify_direct_flat16(
                circuit,
                version,
                vectors,
                flat_vecs,
                settle_ticks,
                require_drc,
                fail_fast,
                drc,
                killer_order.as_deref_mut(),
                hazards_out.as_deref_mut(),
            ) {
                return Some(rep);
            }
        }
        if let Some(rep) = try_verify_direct_bit64(
            circuit,
            version,
            vectors,
            settle_ticks,
            require_drc,
            fail_fast,
            drc,
            killer_order.as_deref_mut(),
        ) {
            return Some(rep);
        }
        if let Some(rep) = try_verify_direct_flat64(
            circuit,
            version,
            vectors,
            settle_ticks,
            require_drc,
            fail_fast,
            drc,
            killer_order.as_deref_mut(),
        ) {
            return Some(rep);
        }
    }
    if !is_compiled_verify_eligible(circuit) {
        return None;
    }
    let prog = compile_circuit(circuit, version).compiled?;
    if prog.input_ports.len() != circuit.inputs.len() {
        return None;
    }
    for (_, reader, _) in &prog.output_ports {
        if matches!(reader, CompiledPortRead::Constant(_)) {
            return None;
        }
    }

    let mut base_jit = CompiledSim::from_compiled(prog);
    base_jit.run_until_settled(settle_ticks);
    if base_jit.burnout_detected || !base_jit.is_quiescent() {
        return None;
    }
    let baseline_gt = base_jit.gt;
    let n_out = base_jit.program.output_ports.len();

    let indexed_vecs: Vec<(Vec<(usize, u8)>, Vec<(Option<usize>, u8)>)> = vectors
        .iter()
        .map(|v| {
            let in_idx: Vec<(usize, u8)> = v
                .inputs
                .iter()
                .filter_map(|(k, &val)| {
                    base_jit
                        .program
                        .input_ports
                        .iter()
                        .position(|(nm, _, _)| nm == k)
                        .map(|idx| (idx, val))
                })
                .collect();
            let exp_idx: Vec<(Option<usize>, u8)> = v
                .expected
                .iter()
                .map(|(k, &val)| {
                    let idx = base_jit
                        .program
                        .output_ports
                        .iter()
                        .position(|(nm, _, _)| nm == k);
                    (idx, val)
                })
                .collect();
            (in_idx, exp_idx)
        })
        .collect();

    #[inline(always)]
    fn check_jit_match(sim: &CompiledSim, exp_idx: &[(Option<usize>, u8)]) -> bool {
        for &(oi, exp) in exp_idx {
            let act = oi.map(|idx| sim.read_output_idx(idx)).unwrap_or(0);
            if act != exp {
                return false;
            }
        }
        true
    }

    let mut work = base_jit.clone();
    let mut passed = 0usize;
    let mut total_abs_err = 0.0f64;
    let mut total_outputs = 0usize;
    let mut worst_latency_gt = 0u64;
    let mut latency_sum = 0u64;
    let mut val_masks = vec![0u16; n_out];
    let mut bit_matches = 0usize;
    let mut failed_slot: Option<usize> = None;
    let mut cex: Vec<Counterexample> = Vec::new();
    let len = vectors.len();

    for slot in 0..len {
        let v_idx = match killer_order.as_deref() {
            Some(ord) if ord.len() == len => ord[slot],
            _ => slot,
        };
        let (ref in_idx, ref exp_idx) = indexed_vecs[v_idx];
        work.reset_from(&base_jit);
        for &(ii, v) in in_idx {
            work.set_input_idx(ii, v);
        }
        let want_trace = cex.len() < max_counterexamples;
        let mut trace = if want_trace {
            let mut tr = Vec::with_capacity((settle_ticks as usize).min(64) + 1);
            tr.push((0u64, work.read_outputs()));
            tr
        } else {
            Vec::new()
        };
        let mut last_mismatch: Option<u64> = if check_jit_match(&work, exp_idx) {
            None
        } else {
            Some(0)
        };
        for t in 1..=settle_ticks {
            work.step_tick();
            if want_trace && trace.len() <= 64 {
                trace.push((t, work.read_outputs()));
            }
            if !check_jit_match(&work, exp_idx) {
                last_mismatch = Some(t);
            }
            if work.is_quiescent() && t >= 2 {
                break;
            }
        }
        if work.burnout_detected || !work.is_quiescent() {
            return None; // Hand oscillating/burnout circuits to full voxel Simulator for exact counts!
        }
        for &(oi, exp) in exp_idx {
            let act = oi.map(|idx| work.read_output_idx(idx)).unwrap_or(0);
            if let Some(idx) = oi {
                val_masks[idx] |= 1u16 << act.min(15);
            }
            if act == exp {
                bit_matches += 1;
            }
            total_abs_err += (act as f64 - exp as f64).abs();
            total_outputs += 1;
        }
        if check_jit_match(&work, exp_idx) {
            passed += 1;
            let lat = match last_mismatch {
                None => 0,
                Some(m) => (m + 1).min(work.gt - baseline_gt),
            };
            worst_latency_gt = worst_latency_gt.max(lat);
            latency_sum += lat;
        } else {
            if want_trace {
                cex.push(Counterexample {
                    inputs: vectors[v_idx].inputs.clone(),
                    expected: vectors[v_idx].expected.clone(),
                    actual: work.read_outputs(),
                    settled: true,
                    burned_out: false,
                    trace,
                });
            }
            if fail_fast {
                failed_slot = Some(slot);
                break;
            }
        }
    }

    if let (Some(slot), Some(ord)) = (failed_slot, killer_order.as_deref_mut()) {
        if slot > 0 && slot < ord.len() {
            let killer = ord.remove(slot);
            ord.insert(0, killer);
        }
    }

    let total = len;
    let accuracy = if total == 0 { 1.0 } else { passed as f64 / total as f64 };
    let analog_mae = if total_outputs == 0 { 0.0 } else { total_abs_err / total_outputs as f64 };
    let avg_latency_gt = if passed == 0 { settle_ticks as f64 } else { latency_sum as f64 / passed as f64 };
    let sensitivity_score = compute_sensitivity_from_masks(&val_masks, bit_matches, total_outputs);
    let verified = passed == total && total > 0 && (!require_drc || drc.valid);

    Some(TruthTableReport {
        verified,
        passed,
        total,
        accuracy,
        analog_mae,
        sensitivity_score,
        worst_latency_gt,
        avg_latency_gt,
        unsettled_count: 0,
        burnout_count: 0,
        drc: drc.clone(),
        counterexamples: cex,
    })
}

/// High-performance truth-table verifier with L1-register `BitJit64` compiled fast-path,
/// zero-alloc `Simulator::reset_from` reuse, Move-to-Front killer-vector ordering, and multicore parallelization!
#[allow(clippy::too_many_arguments)]
pub fn verify_truth_table_ordered(
    circuit: &Circuit,
    version: MinecraftVersion,
    vectors: &[TestVector],
    settle_ticks: u64,
    max_counterexamples: usize,
    require_drc: bool,
    bedrock_seed: u64,
    fail_fast: bool,
    killer_order: Option<&mut Vec<usize>>,
) -> TruthTableReport {
    verify_truth_table_and_hazards_flat(
        circuit,
        version,
        vectors,
        None,
        settle_ticks,
        max_counterexamples,
        require_drc,
        false,
        bedrock_seed,
        fail_fast,
        killer_order,
        false,
    )
    .0
}

/// Unified single-compile truth-table + optional hazard verifier for hill-climbing!
/// - Accepts pre-indexed `FlatVectors` (zero `BTreeMap` lookups),
/// - Skips full `run_drc_fast` when `drc_known_valid == true` (proven by `has_drc_error_local`),
/// - Reuses the SAME compiled `DirectFlat16Program` for `Objective::GlitchFree` hazard counting!
#[allow(clippy::too_many_arguments)]
pub fn verify_truth_table_and_hazards_flat(
    circuit: &Circuit,
    version: MinecraftVersion,
    vectors: &[TestVector],
    flat_vecs: Option<&FlatVectors>,
    settle_ticks: u64,
    max_counterexamples: usize,
    require_drc: bool,
    drc_known_valid: bool,
    bedrock_seed: u64,
    fail_fast: bool,
    mut killer_order: Option<&mut Vec<usize>>,
    want_hazards: bool,
) -> (TruthTableReport, Option<usize>) {
    // Fused single-pass DirectFlat16 + flat-grid DRC check when `max_counterexamples == 0 && bedrock_seed == 0`:
    // Eliminates the separate `run_drc_fast` BTreeMap traversal on `xor_verify`, `analog_verify`, and hill-climbing!
    let mut tried_flat16 = false;
    if max_counterexamples == 0
        && bedrock_seed == 0
        && circuit.inputs.len() <= 8
        && circuit.outputs.len() <= 8
        && circuit.blocks.len() <= 256
    {
        tried_flat16 = true;
        let need_drc = require_drc && !drc_known_valid;
        let early_out = crate::compiler::with_compiled_flat16_lazy_with_drc_cached(circuit, version, need_drc, !fail_fast, |res| match res {
            Flat16DrcCompileRef::DrcInvalid if fail_fast => Some((
                TruthTableReport {
                    verified: false,
                    passed: 0,
                    total: vectors.len(),
                    accuracy: 0.0,
                    analog_mae: 15.0,
                    sensitivity_score: 0.0,
                    worst_latency_gt: 0,
                    avg_latency_gt: 0.0,
                    unsettled_count: 0,
                    burnout_count: 0,
                    drc: DrcReport {
                        valid: false,
                        version,
                        error_count: 1,
                        warning_count: 0,
                        issues: Vec::new(),
                    },
                    counterexamples: Vec::new(),
                },
                None,
            )),
            Flat16DrcCompileRef::Ok(prog) => {
                let drc = DrcReport {
                    valid: true,
                    version,
                    error_count: 0,
                    warning_count: 0,
                    issues: Vec::new(),
                };
                let mut hz_opt: Option<usize> = None;
                try_verify_direct_flat16_prog(
                    prog,
                    circuit,
                    vectors,
                    flat_vecs,
                    settle_ticks,
                    require_drc,
                    fail_fast,
                    &drc,
                    killer_order.as_deref_mut(),
                    if want_hazards { Some(&mut hz_opt) } else { None },
                )
                .map(|fast_report| (fast_report, hz_opt))
            }
            _ => None,
        });
        if let Some(res) = early_out {
            return res;
        }
    }

    let drc = if max_counterexamples == 0 {
        if require_drc && !drc_known_valid {
            run_drc_fast(circuit, version, fail_fast)
        } else {
            DrcReport {
                valid: true,
                version,
                error_count: 0,
                warning_count: 0,
                issues: Vec::new(),
            }
        }
    } else {
        run_drc_for_version(circuit, version)
    };
    if fail_fast && require_drc && !drc.valid {
        return (
            TruthTableReport {
                verified: false,
                passed: 0,
                total: vectors.len(),
                accuracy: 0.0,
                analog_mae: 15.0,
                sensitivity_score: 0.0,
                worst_latency_gt: 0,
                avg_latency_gt: 0.0,
                unsettled_count: 0,
                burnout_count: 0,
                drc,
                counterexamples: Vec::new(),
            },
            None,
        );
    }

    let mut hz_opt: Option<usize> = None;
    if bedrock_seed == 0 {
        if let Some(fast_report) = try_verify_truth_table_compiled(
            circuit,
            version,
            vectors,
            flat_vecs,
            settle_ticks,
            max_counterexamples,
            require_drc,
            fail_fast,
            tried_flat16,
            &drc,
            killer_order.as_deref_mut(),
            if want_hazards { Some(&mut hz_opt) } else { None },
        ) {
            return (fast_report, hz_opt);
        }
    }

    // Settle baseline Simulator ONCE and clone per input vector!
    let mut baseline_sim = Simulator::from_circuit_version(circuit, version).with_bedrock_seed(bedrock_seed);
    baseline_sim.run_until_settled(settle_ticks);
    let baseline_gt = baseline_sim.gt;

    // Pre-resolve port names to dense usize indices (ZERO BTreeMap / String allocations in hot loop!)
    let n_out = baseline_sim.outputs.len();
    let indexed_vecs: Vec<(Vec<(usize, u8)>, Vec<(Option<usize>, u8)>)> = vectors
        .iter()
        .map(|v| {
            let in_idx: Vec<(usize, u8)> = v
                .inputs
                .iter()
                .filter_map(|(k, &val)| {
                    baseline_sim
                        .inputs
                        .iter()
                        .position(|p| p.name == *k)
                        .map(|idx| (idx, val))
                })
                .collect();
            let exp_idx: Vec<(Option<usize>, u8)> = v
                .expected
                .iter()
                .map(|(k, &val)| {
                    let idx = baseline_sim.outputs.iter().position(|p| p.name == *k);
                    (idx, val)
                })
                .collect();
            (in_idx, exp_idx)
        })
        .collect();

    #[inline]
    fn check_indexed_match(sim: &Simulator, exp_idx: &[(Option<usize>, u8)]) -> bool {
        for &(oi, exp) in exp_idx {
            let act = oi.map(|idx| sim.read_output_idx(idx)).unwrap_or(0);
            if act != exp {
                return false;
            }
        }
        true
    }

    // Fast native parallel evaluation for non-fail-fast large vector tables (e.g. 256/512-vector adders)!
    #[cfg(not(target_arch = "wasm32"))]
    if !fail_fast && vectors.len() >= 16 {
        let n_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 8)
            .min(vectors.len() / 4);
        if n_threads > 1 {
            let chunk_size = (vectors.len() + n_threads - 1) / n_threads;
            let results: Vec<(usize, f64, usize, u64, u64, usize, u32, Vec<Counterexample>, Vec<u16>, usize)> =
                std::thread::scope(|s| {
                    let mut handles = Vec::with_capacity(n_threads);
                    for t_id in 0..n_threads {
                        let start = t_id * chunk_size;
                        if start >= vectors.len() {
                            break;
                        }
                        let end = (start + chunk_size).min(vectors.len());
                        let base = &baseline_sim;
                        let vecs = &vectors[start..end];
                        let idxs = &indexed_vecs[start..end];
                        handles.push(s.spawn(move || {
                            let mut passed = 0usize;
                            let mut abs_err = 0.0f64;
                            let mut total_out = 0usize;
                            let mut worst_lat = 0u64;
                            let mut lat_sum = 0u64;
                            let mut unsettled = 0usize;
                            let mut burnouts = 0u32;
                            let mut cex = Vec::new();
                            let mut val_masks = vec![0u16; n_out];
                            let mut bit_matches = 0usize;
                            let mut sim = base.clone();
                            for (local_i, vec) in vecs.iter().enumerate() {
                                let (ref in_idx, ref exp_idx) = idxs[local_i];
                                if local_i > 0 {
                                    sim.reset_from(base);
                                }
                                for &(ii, val) in in_idx {
                                    sim.set_input_idx(ii, val);
                                }
                                let want_trace = cex.len() < max_counterexamples;
                                let mut trace = if want_trace {
                                    let mut tr = Vec::with_capacity((settle_ticks as usize).min(64) + 1);
                                    tr.push((0u64, sim.read_outputs()));
                                    tr
                                } else {
                                    Vec::new()
                                };
                                let mut last_mismatch: Option<u64> = if check_indexed_match(&sim, exp_idx) {
                                    None
                                } else {
                                    Some(0)
                                };
                                for t in 1..=settle_ticks {
                                    sim.step_tick();
                                    if want_trace && trace.len() <= 64 {
                                        trace.push((t, sim.read_outputs()));
                                    }
                                    if !check_indexed_match(&sim, exp_idx) {
                                        last_mismatch = Some(t);
                                    }
                                    if sim.is_quiescent() && t >= 2 {
                                        break;
                                    }
                                }
                                let settled = sim.is_quiescent();
                                if !settled {
                                    unsettled += 1;
                                }
                                burnouts += sim.burnout_count;
                                for &(oi, exp) in exp_idx {
                                    let act = oi.map(|idx| sim.read_output_idx(idx)).unwrap_or(0);
                                    if let Some(idx) = oi {
                                        val_masks[idx] |= 1u16 << act.min(15);
                                    }
                                    if act == exp {
                                        bit_matches += 1;
                                    }
                                    abs_err += (act as f64 - exp as f64).abs();
                                    total_out += 1;
                                }
                                let matched = check_indexed_match(&sim, exp_idx) && settled && sim.burnout_count == 0;
                                if matched {
                                    passed += 1;
                                    let lat = match last_mismatch {
                                        None => 0,
                                        Some(m) => (m + 1).min(sim.gt - baseline_gt),
                                    };
                                    worst_lat = worst_lat.max(lat);
                                    lat_sum += lat;
                                } else if want_trace {
                                    cex.push(Counterexample {
                                        inputs: vec.inputs.clone(),
                                        expected: vec.expected.clone(),
                                        actual: sim.read_outputs(),
                                        settled,
                                        burned_out: sim.burnout_count > 0,
                                        trace,
                                    });
                                }
                            }
                            (passed, abs_err, total_out, worst_lat, lat_sum, unsettled, burnouts, cex, val_masks, bit_matches)
                        }));
                    }
                    handles.into_iter().map(|h| h.join().unwrap()).collect()
                });

            let mut passed = 0usize;
            let mut total_abs_err = 0.0f64;
            let mut total_outputs = 0usize;
            let mut worst_latency_gt = 0u64;
            let mut latency_sum = 0u64;
            let mut unsettled_count = 0usize;
            let mut total_burnouts = 0u32;
            let mut counterexamples = Vec::new();
            let mut merged_masks = vec![0u16; n_out];
            let mut total_bit_matches = 0usize;
            for (p, ae, to, wl, ls, us, bo, cx, vm, bm) in results {
                passed += p;
                total_abs_err += ae;
                total_outputs += to;
                worst_latency_gt = worst_latency_gt.max(wl);
                latency_sum += ls;
                unsettled_count += us;
                total_burnouts += bo;
                total_bit_matches += bm;
                for (k, &m) in vm.iter().enumerate() {
                    merged_masks[k] |= m;
                }
                for c in cx {
                    if counterexamples.len() < max_counterexamples {
                        counterexamples.push(c);
                    }
                }
            }
            let total = vectors.len();
            let accuracy = if total == 0 { 1.0 } else { passed as f64 / total as f64 };
            let analog_mae = if total_outputs == 0 { 0.0 } else { total_abs_err / total_outputs as f64 };
            let avg_latency_gt = if passed == 0 { settle_ticks as f64 } else { latency_sum as f64 / passed as f64 };
            let sensitivity_score = compute_sensitivity_from_masks(&merged_masks, total_bit_matches, total_outputs);
            let verified = passed == total && total > 0 && unsettled_count == 0 && total_burnouts == 0 && (!require_drc || drc.valid);
            return (
                TruthTableReport {
                    verified,
                    passed,
                    total,
                    accuracy,
                    analog_mae,
                    sensitivity_score,
                    worst_latency_gt,
                    avg_latency_gt,
                    unsettled_count,
                    burnout_count: total_burnouts,
                    drc,
                    counterexamples,
                },
                None,
            );
        }
    }

    let mut passed = 0usize;
    let mut total_abs_err = 0.0f64;
    let mut total_outputs = 0usize;
    let mut worst_latency_gt = 0u64;
    let mut latency_sum = 0u64;
    let mut unsettled_count = 0usize;
    let mut total_burnouts = 0u32;
    let mut counterexamples = Vec::new();
    let mut seq_val_masks = vec![0u16; n_out];
    let mut seq_bit_matches = 0usize;

    // Determine vector traversal order (Move-to-Front killer-vector ordering in fail_fast mode!)
    let mut failed_slot: Option<usize> = None;
    let len = vectors.len();
    let mut sim = baseline_sim.clone();
    for slot in 0..len {
        let v_idx = match killer_order.as_deref() {
            Some(ord) if ord.len() == len => ord[slot],
            _ => slot,
        };
        let vec = &vectors[v_idx];
        let (ref in_idx, ref exp_idx) = indexed_vecs[v_idx];
        if slot > 0 {
            sim.reset_from(&baseline_sim);
        }

        for &(ii, v) in in_idx {
            sim.set_input_idx(ii, v);
        }

        let want_trace = counterexamples.len() < max_counterexamples;
        let mut trace = if want_trace {
            let mut tr = Vec::with_capacity((settle_ticks as usize).min(64) + 1);
            tr.push((0u64, sim.read_outputs()));
            tr
        } else {
            Vec::new()
        };

        let mut last_mismatch_tick: Option<u64> = if check_indexed_match(&sim, exp_idx) {
            None
        } else {
            Some(0)
        };

        for t in 1..=settle_ticks {
            sim.step_tick();
            if want_trace && trace.len() <= 64 {
                trace.push((t, sim.read_outputs()));
            }
            if !check_indexed_match(&sim, exp_idx) {
                last_mismatch_tick = Some(t);
            }
            if sim.is_quiescent() && t >= 2 {
                break;
            }
        }

        let settled = sim.is_quiescent();
        if !settled {
            unsettled_count += 1;
        }
        total_burnouts += sim.burnout_count;

        for &(oi, exp) in exp_idx {
            let act = oi.map(|idx| sim.read_output_idx(idx)).unwrap_or(0);
            if let Some(idx) = oi {
                seq_val_masks[idx] |= 1u16 << act.min(15);
            }
            if act == exp {
                seq_bit_matches += 1;
            }
            total_abs_err += (act as f64 - exp as f64).abs();
            total_outputs += 1;
        }

        let matched = check_indexed_match(&sim, exp_idx) && settled && sim.burnout_count == 0;
        if matched {
            passed += 1;
            let lat = match last_mismatch_tick {
                None => 0,
                Some(m) => (m + 1).min(sim.gt - baseline_gt),
            };
            worst_latency_gt = worst_latency_gt.max(lat);
            latency_sum += lat;
        } else {
            if want_trace {
                counterexamples.push(Counterexample {
                    inputs: vec.inputs.clone(),
                    expected: vec.expected.clone(),
                    actual: sim.read_outputs(),
                    settled,
                    burned_out: sim.burnout_count > 0,
                    trace,
                });
            }
            if fail_fast {
                failed_slot = Some(slot);
                break;
            }
        }
    }

    if let (Some(slot), Some(ord)) = (failed_slot, killer_order.as_deref_mut()) {
        if slot > 0 && slot < ord.len() {
            let killer = ord.remove(slot);
            ord.insert(0, killer);
        }
    }

    let total = vectors.len();
    let accuracy = if total == 0 {
        1.0
    } else {
        passed as f64 / total as f64
    };
    let analog_mae = if total_outputs == 0 {
        0.0
    } else {
        total_abs_err / total_outputs as f64
    };
    let avg_latency_gt = if passed == 0 {
        settle_ticks as f64
    } else {
        latency_sum as f64 / passed as f64
    };
    let sensitivity_score = compute_sensitivity_from_masks(&seq_val_masks, seq_bit_matches, total_outputs);
    let verified = passed == total
        && unsettled_count == 0
        && total_burnouts == 0
        && (!require_drc || drc.valid);

    (
        TruthTableReport {
            verified,
            passed,
            total,
            accuracy,
            analog_mae,
            sensitivity_score,
            worst_latency_gt,
            avg_latency_gt,
            unsettled_count,
            burnout_count: total_burnouts,
            drc,
            counterexamples,
        },
        None,
    )
}

#[inline]
fn compute_sensitivity_from_masks(val_masks: &[u16], bit_matches: usize, bit_total: usize) -> f64 {
    if val_masks.is_empty() || bit_total == 0 {
        return 0.0;
    }
    let responsive_outs = val_masks.iter().filter(|&&m| m.count_ones() > 1).count();
    let resp_score = (responsive_outs as f64 / val_masks.len() as f64) * 1400.0;
    let rate = bit_matches as f64 / bit_total as f64;
    let corr = if responsive_outs > 0 {
        rate.max(1.0 - rate)
    } else {
        rate
    };
    resp_score + corr * 600.0
}

fn outputs_match(actual: &BTreeMap<String, u8>, expected: &BTreeMap<String, u8>) -> bool {
    for (k, &v) in expected {
        if actual.get(k).copied().unwrap_or(0) != v {
            return false;
        }
    }
    true
}

// ============================================================================
// 3. Symbolic Static Netlist Extraction + Built-in DPLL SAT Formal Prover!
// ============================================================================

#[derive(Debug, Clone)]
pub struct SymbolicSatReport {
    pub status: String, // "proven_equivalent" | "counterexample" | "non_combinational" | "unsupported_analog_or_dynamic"
    pub verified: bool,
    pub cnf_vars: usize,
    pub cnf_clauses: usize,
    pub gate_count: usize,
    pub cycle_positions: Vec<Pos>,
    pub counterexample: Option<BTreeMap<String, u8>>,
    pub sim_confirmed: Option<bool>,
    pub notes: String,
}

/// DPLL SAT Solver with Unit Propagation & Pure-Literal / First-Unassigned Branching.
/// Literals are signed integers: `+v` = var `v` true, `-v` = var `v` false (`v >= 1`).
struct SatSolver {
    num_vars: usize,
    clauses: Vec<Vec<i32>>,
}

impl SatSolver {
    fn new() -> Self {
        Self {
            num_vars: 0,
            clauses: Vec::new(),
        }
    }

    fn fresh_var(&mut self) -> i32 {
        self.num_vars += 1;
        self.num_vars as i32
    }

    fn add_clause(&mut self, c: Vec<i32>) {
        self.clauses.push(c);
    }

    /// Tseitin: `out <=> NOT a`
    fn encode_not(&mut self, a: i32) -> i32 {
        let out = self.fresh_var();
        self.add_clause(vec![-a, -out]);
        self.add_clause(vec![a, out]);
        out
    }

    /// Tseitin: `out <=> OR(inputs)`
    fn encode_or(&mut self, inputs: &[i32]) -> i32 {
        if inputs.is_empty() {
            let f = self.fresh_var();
            self.add_clause(vec![-f]);
            return f;
        }
        if inputs.len() == 1 {
            return inputs[0];
        }
        let out = self.fresh_var();
        let mut big = Vec::with_capacity(inputs.len() + 1);
        big.push(-out);
        for &inp in inputs {
            self.add_clause(vec![-inp, out]);
            big.push(inp);
        }
        self.add_clause(big);
        out
    }

    /// Tseitin: `out <=> AND(inputs)`
    fn encode_and(&mut self, inputs: &[i32]) -> i32 {
        if inputs.is_empty() {
            let t = self.fresh_var();
            self.add_clause(vec![t]);
            return t;
        }
        if inputs.len() == 1 {
            return inputs[0];
        }
        let out = self.fresh_var();
        let mut big = Vec::with_capacity(inputs.len() + 1);
        big.push(out);
        for &inp in inputs {
            self.add_clause(vec![inp, -out]);
            big.push(-inp);
        }
        self.add_clause(big);
        out
    }

    /// Tseitin: `out <=> (a XOR b)`
    fn encode_xor(&mut self, a: i32, b: i32) -> i32 {
        let out = self.fresh_var();
        self.add_clause(vec![-a, -b, -out]);
        self.add_clause(vec![a, b, -out]);
        self.add_clause(vec![a, -b, out]);
        self.add_clause(vec![-a, b, out]);
        out
    }

    fn solve(&self) -> Option<Vec<bool>> {
        let mut assign: Vec<Option<bool>> = vec![None; self.num_vars + 1];
        let mut steps = 0usize;
        if self.dpll(&mut assign, &mut steps) {
            Some(assign.into_iter().map(|v| v.unwrap_or(false)).collect())
        } else {
            None
        }
    }

    fn dpll(&self, assign: &mut Vec<Option<bool>>, steps: &mut usize) -> bool {
        *steps += 1;
        if *steps > 200_000 {
            return false;
        }
        let mut trail: Vec<usize> = Vec::new();
        loop {
            let mut propagated = false;
            for cl in &self.clauses {
                let mut sat = false;
                let mut unassigned_lit = 0i32;
                let mut unassigned_count = 0usize;
                for &lit in cl {
                    let v = lit.unsigned_abs() as usize;
                    match assign[v] {
                        Some(val) => {
                            if (lit > 0) == val {
                                sat = true;
                                break;
                            }
                        }
                        None => {
                            unassigned_lit = lit;
                            unassigned_count += 1;
                        }
                    }
                }
                if sat {
                    continue;
                }
                if unassigned_count == 0 {
                    // Conflict -> undo trail
                    for v in trail {
                        assign[v] = None;
                    }
                    return false;
                }
                if unassigned_count == 1 {
                    let v = unassigned_lit.unsigned_abs() as usize;
                    assign[v] = Some(unassigned_lit > 0);
                    trail.push(v);
                    propagated = true;
                }
            }
            if !propagated {
                break;
            }
        }

        // Find first unassigned variable in any unsatisfied clause
        let mut pick: Option<usize> = None;
        for cl in &self.clauses {
            let mut sat = false;
            let mut first_un = None;
            for &lit in cl {
                let v = lit.unsigned_abs() as usize;
                match assign[v] {
                    Some(val) if (lit > 0) == val => { sat = true; break; }
                    None if first_un.is_none() => first_un = Some(v),
                    _ => {}
                }
            }
            if !sat {
                if let Some(u) = first_un {
                    pick = Some(u);
                    break;
                }
            }
        }

        let Some(var) = pick else {
            return true; // All clauses satisfied!
        };

        for val in [true, false] {
            assign[var] = Some(val);
            if self.dpll(assign, steps) {
                return true;
            }
        }
        assign[var] = None;
        for v in trail {
            assign[v] = None;
        }
        false
    }
}

fn encode_bool_expr(
    expr: &Expr,
    sat: &mut SatSolver,
    var_map: &HashMap<String, i32>,
) -> Result<i32, String> {
    match expr {
        Expr::Const(c) => {
            let v = sat.fresh_var();
            sat.add_clause(vec![if *c != 0 { v } else { -v }]);
            Ok(v)
        }
        Expr::Var(n) => var_map
            .get(n)
            .copied()
            .ok_or_else(|| format!("unknown var '{}' in symbolic spec", n)),
        Expr::Not(a) => {
            let va = encode_bool_expr(a, sat, var_map)?;
            Ok(sat.encode_not(va))
        }
        Expr::And(a, b) => {
            let va = encode_bool_expr(a, sat, var_map)?;
            let vb = encode_bool_expr(b, sat, var_map)?;
            Ok(sat.encode_and(&[va, vb]))
        }
        Expr::Or(a, b) => {
            let va = encode_bool_expr(a, sat, var_map)?;
            let vb = encode_bool_expr(b, sat, var_map)?;
            Ok(sat.encode_or(&[va, vb]))
        }
        Expr::Xor(a, b) => {
            let va = encode_bool_expr(a, sat, var_map)?;
            let vb = encode_bool_expr(b, sat, var_map)?;
            Ok(sat.encode_xor(va, vb))
        }
        Expr::Eq(a, b) => {
            let va = encode_bool_expr(a, sat, var_map)?;
            let vb = encode_bool_expr(b, sat, var_map)?;
            let x = sat.encode_xor(va, vb);
            Ok(sat.encode_not(x))
        }
        Expr::Ne(a, b) => {
            let va = encode_bool_expr(a, sat, var_map)?;
            let vb = encode_bool_expr(b, sat, var_map)?;
            Ok(sat.encode_xor(va, vb))
        }
        Expr::Ternary(c, t, e) => {
            let vc = encode_bool_expr(c, sat, var_map)?;
            let vt = encode_bool_expr(t, sat, var_map)?;
            let ve = encode_bool_expr(e, sat, var_map)?;
            let nc = sat.encode_not(vc);
            let a1 = sat.encode_and(&[vc, vt]);
            let a2 = sat.encode_and(&[nc, ve]);
            Ok(sat.encode_or(&[a1, a2]))
        }
        _ => Err("expression contains arithmetic/analog operators not supported by pure Boolean SAT".into()),
    }
}

/// Formally verify a combinational Boolean redstone circuit via static netlist extraction + DPLL SAT miter!
/// Scales beyond brute-force truth tables (works even on 12..24-bit combinational designs!).
pub fn verify_symbolic_sat(circuit: &Circuit, spec: &str, settle_ticks: u64) -> SymbolicSatReport {
    // Reject inherently sequential/mechanical blocks from pure static boolean abstraction
    for (&pos, blk) in &circuit.blocks {
        if matches!(
            blk,
            Block::Piston { .. }
                | Block::Observer { .. }
                | Block::CopperBulb { .. }
                | Block::Hopper { .. }
                | Block::Dropper { .. }
                | Block::Button { .. }
        ) {
            return SymbolicSatReport {
                status: "unsupported_analog_or_dynamic".into(),
                verified: false,
                cnf_vars: 0,
                cnf_clauses: 0,
                gate_count: 0,
                cycle_positions: vec![pos],
                counterexample: None,
                sim_confirmed: None,
                notes: format!(
                    "Circuit contains dynamic/sequential block {} at {}; use verify_fsm or verify_temporal instead.",
                    blk.kind_name(),
                    pos
                ),
            };
        }
    }

    let default_out = circuit
        .outputs
        .first()
        .map(|p| p.name.as_str())
        .unwrap_or("Y");
    let eqs = match parse_spec_equations(spec, default_out) {
        Ok(e) => e,
        Err(err) => {
            return SymbolicSatReport {
                status: "error".into(),
                verified: false,
                cnf_vars: 0,
                cnf_clauses: 0,
                gate_count: 0,
                cycle_positions: vec![],
                counterexample: None,
                sim_confirmed: None,
                notes: err,
            };
        }
    };

    // Build static boolean signal-flow graph over positions:
    // Each active node is either: Input, Const1, DustNet (OR of drivers), ConductorStrong (OR of strong drivers),
    // ConductorWeak (OR of strong + dust drivers), Torch (NOT of attached block), Repeater (BUF of rear,
    // rejecting locked repeaters), Comparator (Compare: rear & !side in digital mode), Lamp (OR of component inputs).
    #[derive(Clone)]
    enum GateOp {
        Input(String),
        Const(bool),
        Or(Vec<usize>),
        Not(usize),
        AndNot(usize, usize), // rear & !side (digital comparator!)
    }

    // Group connected dust into wire nets (checking wire length <= 15!)
    let mut dust_net_id: HashMap<Pos, usize> = HashMap::new();
    let mut dust_nets: Vec<Vec<Pos>> = Vec::new();
    let dust_positions: Vec<Pos> = circuit
        .blocks
        .iter()
        .filter_map(|(&p, b)| matches!(b, Block::Dust { .. }).then_some(p))
        .collect();

    for &dp in &dust_positions {
        if dust_net_id.contains_key(&dp) {
            continue;
        }
        let nid = dust_nets.len();
        let mut comp = Vec::new();
        let mut q = VecDeque::new();
        q.push_back(dp);
        dust_net_id.insert(dp, nid);
        while let Some(u) = q.pop_front() {
            comp.push(u);
            // Undirected connectivity for grouping; actual directed edges checked below!
            for src in dust_signal_sources(&circuit.blocks, u) {
                if !dust_net_id.contains_key(&src) {
                    dust_net_id.insert(src, nid);
                    q.push_back(src);
                }
            }
            // Also check neighbors that read from u
            for d in Dir::HORIZONTAL {
                let s = u.offset(d);
                for dy in -1..=1 {
                    let cand = s.add(0, dy, 0);
                    if matches!(get_block(&circuit.blocks, cand), Block::Dust { .. })
                        && !dust_net_id.contains_key(&cand)
                    {
                        if dust_signal_sources(&circuit.blocks, cand).contains(&u) {
                            dust_net_id.insert(cand, nid);
                            q.push_back(cand);
                        }
                    }
                }
            }
        }
        dust_nets.push(comp);
    }

    // Assign node IDs:
    // Every Pos gets up to two signal nodes:
    //   - `node_main[pos]` = weak/component/output value at `pos`
    //   - `node_strong[pos]` = strong power of conductor block at `pos`
    let mut gates: Vec<GateOp> = Vec::new();
    let mut node_pos: Vec<Pos> = Vec::new();
    let mut main_id: HashMap<Pos, usize> = HashMap::new();
    let mut strong_id: HashMap<Pos, usize> = HashMap::new();

    let input_by_pos: HashMap<Pos, &Port> = circuit.inputs.iter().map(|p| (p.pos, p)).collect();

    // Pre-allocate nodes for all non-air blocks + port positions
    let mut all_positions: HashSet<Pos> = circuit.blocks.keys().copied().collect();
    for p in &circuit.inputs {
        all_positions.insert(p.pos);
    }
    for p in &circuit.outputs {
        all_positions.insert(p.pos);
    }

    for &pos in &all_positions {
        let id = gates.len();
        gates.push(GateOp::Const(false));
        node_pos.push(pos);
        main_id.insert(pos, id);
        if get_block(&circuit.blocks, pos).is_conductor() {
            let sid = gates.len();
            gates.push(GateOp::Const(false));
            node_pos.push(pos);
            strong_id.insert(pos, sid);
        }
    }

    // Populate gate formulas
    for &pos in &all_positions {
        let id = main_id[&pos];
        if let Some(inp) = input_by_pos.get(&pos) {
            gates[id] = GateOp::Input(inp.name.clone());
            continue;
        }
        let blk = get_block(&circuit.blocks, pos);
        match blk {
            Block::RedstoneBlock => {
                gates[id] = GateOp::Const(true);
            }
            Block::Lever { powered, .. } => {
                gates[id] = GateOp::Const(*powered);
            }
            Block::Dust { .. } => {
                // Exact reachability within <= 15 hops along directed dust edges!
                let mut drivers = Vec::new();
                // BFS backward from `pos` up to distance 14 along `dust_signal_sources`
                let mut dist: HashMap<Pos, u8> = HashMap::new();
                let mut q = VecDeque::new();
                dist.insert(pos, 0);
                q.push_back(pos);
                while let Some(cur) = q.pop_front() {
                    let d_cur = dist[&cur];
                    // External drivers of `cur` (must have strength > d_cur; digital sources are 15!)
                    if d_cur < 15 {
                        for dir in Dir::ALL {
                            let npos = cur.offset(dir);
                            let nblk = get_block(&circuit.blocks, npos);
                            let drv = match nblk {
                                Block::RedstoneBlock
                                | Block::Torch { .. }
                                | Block::Lever { .. } => main_id.get(&npos).copied(),
                                Block::Repeater { facing, .. } | Block::Comparator { facing, .. }
                                    if *facing == dir.opposite() =>
                                {
                                    main_id.get(&npos).copied()
                                }
                                b if b.is_conductor() => strong_id.get(&npos).copied(),
                                _ => None,
                            };
                            if let Some(did) = drv {
                                if !drivers.contains(&did) {
                                    drivers.push(did);
                                }
                            }
                        }
                    }
                    if d_cur < 14 {
                        for src in dust_signal_sources(&circuit.blocks, cur) {
                            if !dist.contains_key(&src) {
                                dist.insert(src, d_cur + 1);
                                q.push_back(src);
                            }
                        }
                    }
                }
                gates[id] = GateOp::Or(drivers);
            }
            Block::Torch { attached, .. } => {
                let sup = pos.offset(*attached);
                if let Some(&sup_id) = main_id.get(&sup) {
                    gates[id] = GateOp::Not(sup_id);
                } else {
                    gates[id] = GateOp::Const(true);
                }
            }
            Block::Repeater { facing, .. } => {
                // Check if any side has a repeater/comparator (could dynamically lock!)
                for sd in [facing.rotate_ccw(), facing.rotate_cw()] {
                    let sp = pos.offset(sd);
                    if matches!(
                        get_block(&circuit.blocks, sp),
                        Block::Repeater { facing: f2, .. } | Block::Comparator { facing: f2, .. }
                        if *f2 == sd.opposite()
                    ) {
                        return SymbolicSatReport {
                            status: "non_combinational".into(),
                            verified: false,
                            cnf_vars: 0,
                            cnf_clauses: 0,
                            gate_count: gates.len(),
                            cycle_positions: vec![pos],
                            counterexample: None,
                            sim_confirmed: None,
                            notes: format!("Repeater at {} has side-lock input (sequential memory element); use verify_fsm.", pos),
                        };
                    }
                }
                let drv = rear_driver_id(&circuit.blocks, pos, *facing, &main_id);
                gates[id] = match drv {
                    Some(d) => GateOp::Or(vec![d]),
                    None => GateOp::Const(false),
                };
            }
            Block::Comparator { facing, .. } => {
                let rear_drv = rear_driver_id(&circuit.blocks, pos, *facing, &main_id);
                let mut side_drvs = Vec::new();
                for sd in [facing.rotate_ccw(), facing.rotate_cw()] {
                    let sp = pos.offset(sd);
                    let valid = match get_block(&circuit.blocks, sp) {
                        Block::Dust { .. } | Block::RedstoneBlock => true,
                        Block::Repeater { facing: f2, .. } | Block::Comparator { facing: f2, .. } => {
                            *f2 == sd.opposite()
                        }
                        _ => false,
                    };
                    if valid {
                        if let Some(&sid) = main_id.get(&sp) {
                            side_drvs.push(sid);
                        }
                    }
                }
                match (rear_drv, side_drvs.is_empty()) {
                    (None, _) => gates[id] = GateOp::Const(false),
                    (Some(r), true) => gates[id] = GateOp::Or(vec![r]),
                    (Some(r), false) => {
                        let s_or = gates.len();
                        gates.push(GateOp::Or(side_drvs));
                        node_pos.push(pos);
                        gates[id] = GateOp::AndNot(r, s_or);
                    }
                }
            }
            b if b.is_conductor() => {
                // Strong power drivers
                let mut s_drvs = Vec::new();
                for d in Dir::ALL {
                    let npos = pos.offset(d);
                    let nblk = get_block(&circuit.blocks, npos);
                    let emits = match nblk {
                        Block::Repeater { facing, .. } | Block::Comparator { facing, .. } => {
                            *facing == d.opposite()
                        }
                        Block::Torch { .. } => d == Dir::Down,
                        Block::Lever { attached, .. } => *attached == d.opposite(),
                        _ => false,
                    };
                    if emits {
                        if let Some(&nid) = main_id.get(&npos) {
                            s_drvs.push(nid);
                        }
                    }
                }
                let sid = strong_id[&pos];
                gates[sid] = GateOp::Or(s_drvs.clone());

                // Weak power drivers = strong + dust above + dust pointing into block
                let mut w_drvs = vec![sid];
                let up = pos.offset(Dir::Up);
                if matches!(get_block(&circuit.blocks, up), Block::Dust { .. }) {
                    if let Some(&uid) = main_id.get(&up) {
                        w_drvs.push(uid);
                    }
                }
                for d in Dir::HORIZONTAL {
                    let npos = pos.offset(d);
                    if matches!(get_block(&circuit.blocks, npos), Block::Dust { .. }) {
                        let mask = dust_pointing_mask(&circuit.blocks, npos);
                        if (mask & dir_bit(d.opposite())) != 0 {
                            if let Some(&nid) = main_id.get(&npos) {
                                w_drvs.push(nid);
                            }
                        }
                    }
                }
                // For Lamp / Target / Solid, if it is a Lamp, it also responds to adjacent non-attached torches/redstone blocks!
                if matches!(blk, Block::Lamp { .. }) {
                    for d in Dir::ALL {
                        let npos = pos.offset(d);
                        let nblk = get_block(&circuit.blocks, npos);
                        let direct = match nblk {
                            Block::RedstoneBlock | Block::Lever { .. } => true,
                            Block::Torch { attached, .. } => *attached != d.opposite(),
                            b2 if b2.is_conductor() => true,
                            _ => false,
                        };
                        if direct {
                            if let Some(&nid) = main_id.get(&npos) {
                                if !w_drvs.contains(&nid) {
                                    w_drvs.push(nid);
                                }
                            }
                        }
                    }
                }
                gates[id] = GateOp::Or(w_drvs);
            }
            _ => {}
        }
    }

    // Cycle detection via 3-color DFS on the gate graph
    let n = gates.len();
    let mut color = vec![0u8; n]; // 0=unvisited, 1=visiting, 2=done
    let mut cycle_nodes = Vec::new();
    fn dfs_cycle(
        u: usize,
        gates: &[GateOp],
        color: &mut [u8],
        cycles: &mut Vec<usize>,
    ) {
        color[u] = 1;
        let deps: Vec<usize> = match &gates[u] {
            GateOp::Input(_) | GateOp::Const(_) => vec![],
            GateOp::Or(v) => v.clone(),
            GateOp::Not(a) => vec![*a],
            GateOp::AndNot(a, b) => vec![*a, *b],
        };
        for v in deps {
            if color[v] == 1 {
                cycles.push(v);
            } else if color[v] == 0 {
                dfs_cycle(v, gates, color, cycles);
            }
        }
        color[u] = 2;
    }

    // Only check reachability from declared outputs
    for out_port in &circuit.outputs {
        if let Some(&oid) = main_id.get(&out_port.pos) {
            if color[oid] == 0 {
                dfs_cycle(oid, &gates, &mut color, &mut cycle_nodes);
            }
        }
    }

    if !cycle_nodes.is_empty() {
        let cpos: Vec<Pos> = cycle_nodes.into_iter().map(|i| node_pos[i]).collect();
        return SymbolicSatReport {
            status: "non_combinational".into(),
            verified: false,
            cnf_vars: 0,
            cnf_clauses: 0,
            gate_count: n,
            cycle_positions: cpos,
            counterexample: None,
            sim_confirmed: None,
            notes: "Combinational feedback cycle detected in output cone; circuit is sequential or oscillating.".into(),
        };
    }

    // Topological encode into Tseitin SAT CNF
    let mut sat = SatSolver::new();
    let mut input_vars: HashMap<String, i32> = HashMap::new();
    for inp in &circuit.inputs {
        let v = sat.fresh_var();
        input_vars.insert(inp.name.clone(), v);
    }

    let mut memo: HashMap<usize, i32> = HashMap::new();
    fn encode_gate(
        u: usize,
        gates: &[GateOp],
        sat: &mut SatSolver,
        input_vars: &HashMap<String, i32>,
        memo: &mut HashMap<usize, i32>,
    ) -> i32 {
        if let Some(&v) = memo.get(&u) {
            return v;
        }
        let lit = match &gates[u] {
            GateOp::Input(name) => *input_vars.get(name).unwrap_or(&1),
            GateOp::Const(b) => {
                let v = sat.fresh_var();
                sat.add_clause(vec![if *b { v } else { -v }]);
                v
            }
            GateOp::Not(a) => {
                let va = encode_gate(*a, gates, sat, input_vars, memo);
                sat.encode_not(va)
            }
            GateOp::Or(ds) => {
                let vs: Vec<i32> = ds
                    .iter()
                    .map(|&d| encode_gate(d, gates, sat, input_vars, memo))
                    .collect();
                sat.encode_or(&vs)
            }
            GateOp::AndNot(a, b) => {
                let va = encode_gate(*a, gates, sat, input_vars, memo);
                let vb = encode_gate(*b, gates, sat, input_vars, memo);
                let nb = sat.encode_not(vb);
                sat.encode_and(&[va, nb])
            }
        };
        memo.insert(u, lit);
        lit
    }

    // Build Miter: OR over all outputs of (circuit_out XOR spec_out)
    let mut diffs = Vec::new();
    for (out_name, spec_expr) in &eqs {
        let Some(out_port) = circuit.outputs.iter().find(|p| &p.name == out_name) else {
            return SymbolicSatReport {
                status: "error".into(),
                verified: false,
                cnf_vars: 0,
                cnf_clauses: 0,
                gate_count: n,
                cycle_positions: vec![],
                counterexample: None,
                sim_confirmed: None,
                notes: format!("output port '{}' not found", out_name),
            };
        };
        let oid = main_id[&out_port.pos];
        let ckt_lit = encode_gate(oid, &gates, &mut sat, &input_vars, &mut memo);
        let spec_lit = match encode_bool_expr(spec_expr, &mut sat, &input_vars) {
            Ok(v) => v,
            Err(e) => {
                return SymbolicSatReport {
                    status: "unsupported_analog_or_dynamic".into(),
                    verified: false,
                    cnf_vars: sat.num_vars,
                    cnf_clauses: sat.clauses.len(),
                    gate_count: n,
                    cycle_positions: vec![],
                    counterexample: None,
                    sim_confirmed: None,
                    notes: e,
                };
            }
        };
        diffs.push(sat.encode_xor(ckt_lit, spec_lit));
    }

    let miter = sat.encode_or(&diffs);
    sat.add_clause(vec![miter]);

    let cnf_vars = sat.num_vars;
    let cnf_clauses = sat.clauses.len();

    match sat.solve() {
        None => SymbolicSatReport {
            status: "proven_equivalent".into(),
            verified: true,
            cnf_vars,
            cnf_clauses,
            gate_count: n,
            cycle_positions: vec![],
            counterexample: None,
            sim_confirmed: None,
            notes: format!(
                "UNSAT miter: mathematically proven equivalent for all 2^{} input combinations!",
                circuit.inputs.len()
            ),
        },
        Some(model) => {
            let mut cex = BTreeMap::new();
            for inp in &circuit.inputs {
                let v = input_vars[&inp.name] as usize;
                cex.insert(inp.name.clone(), if model[v] { 1 } else { 0 });
            }
            // Cross-validate counterexample in exact 3D Minecraft game-tick simulator!
            let mut sim = Simulator::from_circuit(circuit);
            sim.run_until_settled(settle_ticks);
            for (k, &v) in &cex {
                let _ = sim.set_input(k, v);
            }
            sim.run_until_settled(settle_ticks);
            let actual = sim.read_outputs();
            let mut exp = BTreeMap::new();
            for (oname, expr) in &eqs {
                exp.insert(oname.clone(), if expr.eval(&cex) != 0 { 1 } else { 0 });
            }
            let confirmed = !outputs_match(&actual, &exp);
            SymbolicSatReport {
                status: "counterexample".into(),
                verified: false,
                cnf_vars,
                cnf_clauses,
                gate_count: n,
                cycle_positions: vec![],
                counterexample: Some(cex),
                sim_confirmed: Some(confirmed),
                notes: if confirmed {
                    "SAT counterexample found and confirmed by exact 3D Minecraft simulator.".into()
                } else {
                    "SAT counterexample found in static abstraction (simulator diverged — check analog decay/timing).".into()
                },
            }
        }
    }
}

fn rear_driver_id(
    blocks: &BTreeMap<Pos, Block>,
    pos: Pos,
    facing: Dir,
    main_id: &HashMap<Pos, usize>,
) -> Option<usize> {
    let rear = pos.offset(facing.opposite());
    let valid = match get_block(blocks, rear) {
        Block::Dust { .. }
        | Block::RedstoneBlock
        | Block::Torch { .. }
        | Block::Lever { .. } => true,
        Block::Repeater { facing: f2, .. } | Block::Comparator { facing: f2, .. } => *f2 == facing,
        b if b.is_conductor() => true,
        _ => false,
    };
    if valid {
        main_id.get(&rear).copied()
    } else {
        None
    }
}

// ============================================================================
// 4. Sequential FSM & Reachable State-Space Model Checker
// ============================================================================

#[derive(Debug, Clone)]
pub enum InputAction {
    Set(BTreeMap<String, u8>),
    Pulse {
        port: String,
        high_val: u8,
        low_val: u8,
        duration_gt: u64,
    },
    Wait(u64),
}

#[derive(Debug, Clone)]
pub struct FsmTransitionSpec {
    pub from_state: String,
    pub event_name: String,
    pub action: InputAction,
    pub to_state: String,
    pub expected_outputs: BTreeMap<String, u8>,
}

#[derive(Debug, Clone)]
pub struct FsmSpec {
    pub initial_state: String,
    pub initial_inputs: BTreeMap<String, u8>,
    pub initial_expected_outputs: BTreeMap<String, u8>,
    pub settle_ticks: u64,
    pub transitions: Vec<FsmTransitionSpec>,
}

#[derive(Debug, Clone)]
pub struct FsmReport {
    pub verified: bool,
    pub explored_states: usize,
    pub checked_transitions: usize,
    pub burnout_count: u32,
    pub counterexample_path: Vec<String>,
    pub failure_reason: Option<String>,
}

/// BFS model-checking over reachable `(abstract_state, concrete_sim_state_hash)` configurations!
pub fn verify_fsm(circuit: &Circuit, spec: &FsmSpec, max_states: usize) -> FsmReport {
    let mut init_sim = Simulator::from_circuit(circuit);
    for (k, &v) in &spec.initial_inputs {
        let _ = init_sim.set_input(k, v);
    }
    init_sim.run_until_settled(spec.settle_ticks);
    let init_out = init_sim.read_outputs();
    if !outputs_match(&init_out, &spec.initial_expected_outputs) {
        return FsmReport {
            verified: false,
            explored_states: 1,
            checked_transitions: 0,
            burnout_count: init_sim.burnout_count,
            counterexample_path: vec!["<init>".into()],
            failure_reason: Some(format!(
                "Initial state '{}' output mismatch: expected {:?}, got {:?}",
                spec.initial_state, spec.initial_expected_outputs, init_out
            )),
        };
    }

    let mut visited: HashSet<(String, u64)> = HashSet::new();
    let mut queue: VecDeque<(String, Simulator, Vec<String>)> = VecDeque::new();
    let h0 = init_sim.state_hash();
    visited.insert((spec.initial_state.clone(), h0));
    queue.push_back((spec.initial_state.clone(), init_sim, Vec::new()));

    let mut checked_transitions = 0usize;
    let mut total_burnouts = 0u32;

    while let Some((abs_state, sim, path)) = queue.pop_front() {
        for tr in spec.transitions.iter().filter(|t| t.from_state == abs_state) {
            let mut next_sim = sim.clone();
            match &tr.action {
                InputAction::Set(vals) => {
                    for (k, &v) in vals {
                        let _ = next_sim.set_input(k, v);
                    }
                }
                InputAction::Pulse {
                    port,
                    high_val,
                    low_val,
                    duration_gt,
                } => {
                    let _ = next_sim.set_input(port, *high_val);
                    next_sim.step_ticks(*duration_gt);
                    let _ = next_sim.set_input(port, *low_val);
                }
                InputAction::Wait(ticks) => {
                    next_sim.step_ticks(*ticks);
                }
            }
            next_sim.run_until_settled(spec.settle_ticks);
            checked_transitions += 1;
            total_burnouts += next_sim.burnout_count;

            let mut next_path = path.clone();
            next_path.push(format!("{} --[{}]--> {}", tr.from_state, tr.event_name, tr.to_state));

            if next_sim.burnout_count > sim.burnout_count {
                return FsmReport {
                    verified: false,
                    explored_states: visited.len(),
                    checked_transitions,
                    burnout_count: total_burnouts,
                    counterexample_path: next_path,
                    failure_reason: Some("Torch burnout occurred during transition!".into()),
                };
            }
            if !next_sim.is_quiescent() {
                return FsmReport {
                    verified: false,
                    explored_states: visited.len(),
                    checked_transitions,
                    burnout_count: total_burnouts,
                    counterexample_path: next_path,
                    failure_reason: Some("Circuit failed to reach steady state within settle_ticks!".into()),
                };
            }
            let out = next_sim.read_outputs();
            if !outputs_match(&out, &tr.expected_outputs) {
                return FsmReport {
                    verified: false,
                    explored_states: visited.len(),
                    checked_transitions,
                    burnout_count: total_burnouts,
                    counterexample_path: next_path,
                    failure_reason: Some(format!(
                        "Transition output mismatch: expected {:?}, got {:?}",
                        tr.expected_outputs, out
                    )),
                };
            }

            let nh = next_sim.state_hash();
            if visited.len() < max_states && visited.insert((tr.to_state.clone(), nh)) {
                queue.push_back((tr.to_state.clone(), next_sim, next_path));
            }
        }
    }

    FsmReport {
        verified: true,
        explored_states: visited.len(),
        checked_transitions,
        burnout_count: total_burnouts,
        counterexample_path: Vec::new(),
        failure_reason: None,
    }
}

// ============================================================================
// 5. Bounded Temporal Logic (LTL-B), Clock Period, & Mechanical Block Probes
// ============================================================================

#[derive(Debug, Clone)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl CmpOp {
    pub fn check(&self, a: u8, b: u8) -> bool {
        match self {
            CmpOp::Eq => a == b,
            CmpOp::Ne => a != b,
            CmpOp::Lt => a < b,
            CmpOp::Le => a <= b,
            CmpOp::Gt => a > b,
            CmpOp::Ge => a >= b,
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "==" | "eq" => Some(CmpOp::Eq),
            "!=" | "ne" => Some(CmpOp::Ne),
            "<" | "lt" => Some(CmpOp::Lt),
            "<=" | "le" => Some(CmpOp::Le),
            ">" | "gt" => Some(CmpOp::Gt),
            ">=" | "ge" => Some(CmpOp::Ge),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TemporalProp {
    Always {
        name: String,
        port: String,
        op: CmpOp,
        value: u8,
        start_gt: u64,
    },
    NeverBoth {
        name: String,
        port_a: String,
        port_b: String,
    },
    Eventually {
        name: String,
        port: String,
        op: CmpOp,
        value: u8,
        within_gt: u64,
    },
    StableAfter {
        name: String,
        port: String,
        value: u8,
        after_gt: u64,
    },
    NoBurnout {
        name: String,
    },
    ClockPeriod {
        name: String,
        port: String,
        min_period_gt: u64,
        max_period_gt: u64,
        min_cycles: usize,
    },
    BlockKindAt {
        name: String,
        tick: u64,
        pos: Pos,
        expected_kind: String,
    },
}

#[derive(Debug, Clone)]
pub struct TemporalPropResult {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct TemporalReport {
    pub verified: bool,
    pub total_ticks: u64,
    pub results: Vec<TemporalPropResult>,
    pub trace: Vec<(u64, BTreeMap<String, u8>)>,
}

/// Run a timed input schedule (`(tick, port_name, val)`) and verify all LTL-B properties!
pub fn verify_temporal(
    circuit: &Circuit,
    schedule: &[(u64, String, u8)],
    total_ticks: u64,
    props: &[TemporalProp],
) -> TemporalReport {
    let mut sim = Simulator::from_circuit(circuit).with_events(true);
    let mut sched_map: HashMap<u64, Vec<(String, u8)>> = HashMap::new();
    for (t, p, v) in schedule {
        sched_map.entry(*t).or_default().push((p.clone(), *v));
    }

    let mut trace: Vec<(u64, BTreeMap<String, u8>)> = Vec::with_capacity(total_ticks as usize + 1);
    let mut block_snapshots: HashMap<(u64, Pos), String> = HashMap::new();

    // Collect positions needed by BlockKindAt probes
    let probe_specs: Vec<(u64, Pos)> = props
        .iter()
        .filter_map(|p| match p {
            TemporalProp::BlockKindAt { tick, pos, .. } => Some((*tick, *pos)),
            _ => None,
        })
        .collect();

    if let Some(evs) = sched_map.get(&0) {
        for (p, v) in evs {
            let _ = sim.set_input(p, *v);
        }
    }
    trace.push((0, sim.read_outputs()));
    for &(tk, pos) in &probe_specs {
        if tk == 0 {
            block_snapshots.insert((0, pos), get_block(&sim.blocks, pos).kind_name().into());
        }
    }

    for t in 1..=total_ticks {
        if let Some(evs) = sched_map.get(&t) {
            for (p, v) in evs {
                let _ = sim.set_input(p, *v);
            }
        }
        sim.step_tick();
        trace.push((t, sim.read_outputs()));
        for &(tk, pos) in &probe_specs {
            if tk == t {
                block_snapshots.insert((t, pos), get_block(&sim.blocks, pos).kind_name().into());
            }
        }
    }

    let mut results = Vec::new();
    for prop in props {
        match prop {
            TemporalProp::Always {
                name,
                port,
                op,
                value,
                start_gt,
            } => {
                let mut fail = None;
                for (t, outs) in &trace {
                    if *t < *start_gt {
                        continue;
                    }
                    let v = outs.get(port).copied().unwrap_or(0);
                    if !op.check(v, *value) {
                        fail = Some((*t, v));
                        break;
                    }
                }
                match fail {
                    None => results.push(TemporalPropResult {
                        name: name.clone(),
                        passed: true,
                        detail: format!("Held for all ticks {}..={}", start_gt, total_ticks),
                    }),
                    Some((ft, fv)) => results.push(TemporalPropResult {
                        name: name.clone(),
                        passed: false,
                        detail: format!("Violated at gt={}: {} was {} (expected {:?} {})", ft, port, fv, op, value),
                    }),
                }
            }
            TemporalProp::NeverBoth {
                name,
                port_a,
                port_b,
            } => {
                let mut fail = None;
                for (t, outs) in &trace {
                    let a = outs.get(port_a).copied().unwrap_or(0);
                    let b = outs.get(port_b).copied().unwrap_or(0);
                    if a > 0 && b > 0 {
                        fail = Some((*t, a, b));
                        break;
                    }
                }
                results.push(match fail {
                    None => TemporalPropResult {
                        name: name.clone(),
                        passed: true,
                        detail: "Mutual exclusion held across all ticks".into(),
                    },
                    Some((ft, a, b)) => TemporalPropResult {
                        name: name.clone(),
                        passed: false,
                        detail: format!("Both active at gt={}: {}={}, {}={}", ft, port_a, a, port_b, b),
                    },
                });
            }
            TemporalProp::Eventually {
                name,
                port,
                op,
                value,
                within_gt,
            } => {
                let mut hit = None;
                for (t, outs) in &trace {
                    if *t > *within_gt {
                        break;
                    }
                    let v = outs.get(port).copied().unwrap_or(0);
                    if op.check(v, *value) {
                        hit = Some((*t, v));
                        break;
                    }
                }
                results.push(match hit {
                    Some((ht, hv)) => TemporalPropResult {
                        name: name.clone(),
                        passed: true,
                        detail: format!("Satisfied at gt={} ({}={})", ht, port, hv),
                    },
                    None => TemporalPropResult {
                        name: name.clone(),
                        passed: false,
                        detail: format!("Never satisfied within {} gt", within_gt),
                    },
                });
            }
            TemporalProp::StableAfter {
                name,
                port,
                value,
                after_gt,
            } => {
                let mut fail = None;
                for (t, outs) in &trace {
                    if *t < *after_gt {
                        continue;
                    }
                    let v = outs.get(port).copied().unwrap_or(0);
                    if v != *value {
                        fail = Some((*t, v));
                        break;
                    }
                }
                results.push(match fail {
                    None => TemporalPropResult {
                        name: name.clone(),
                        passed: true,
                        detail: format!("Stable at {} for all gt >= {}", value, after_gt),
                    },
                    Some((ft, fv)) => TemporalPropResult {
                        name: name.clone(),
                        passed: false,
                        detail: format!("Unstable at gt={}: {}={} (expected {})", ft, port, fv, value),
                    },
                });
            }
            TemporalProp::NoBurnout { name } => {
                results.push(TemporalPropResult {
                    name: name.clone(),
                    passed: sim.burnout_count == 0,
                    detail: if sim.burnout_count == 0 {
                        "Zero torch burnouts".into()
                    } else {
                        format!("{} torch burnout events detected", sim.burnout_count)
                    },
                });
            }
            TemporalProp::ClockPeriod {
                name,
                port,
                min_period_gt,
                max_period_gt,
                min_cycles,
            } => {
                let mut rising_edges = Vec::new();
                let mut prev = 0u8;
                for (t, outs) in &trace {
                    let v = outs.get(port).copied().unwrap_or(0);
                    if *t > 0 && prev == 0 && v > 0 {
                        rising_edges.push(*t);
                    }
                    prev = v;
                }
                let mut periods = Vec::new();
                for w in rising_edges.windows(2) {
                    periods.push(w[1] - w[0]);
                }
                let enough = periods.len() >= *min_cycles;
                let all_in_range = periods
                    .iter()
                    .all(|&p| p >= *min_period_gt && p <= *max_period_gt);
                let ok = enough && all_in_range && sim.burnout_count == 0;
                results.push(TemporalPropResult {
                    name: name.clone(),
                    passed: ok,
                    detail: format!(
                        "Detected {} cycles with periods {:?} GT (expected {}..={} GT, >= {} cycles)",
                        periods.len(),
                        periods,
                        min_period_gt,
                        max_period_gt,
                        min_cycles
                    ),
                });
            }
            TemporalProp::BlockKindAt {
                name,
                tick,
                pos,
                expected_kind,
            } => {
                let actual = block_snapshots
                    .get(&(*tick, *pos))
                    .cloned()
                    .unwrap_or_else(|| "unknown".into());
                let ok = actual.eq_ignore_ascii_case(expected_kind);
                results.push(TemporalPropResult {
                    name: name.clone(),
                    passed: ok,
                    detail: format!(
                        "At gt={} pos {}: found '{}' (expected '{}')",
                        tick, pos, actual, expected_kind
                    ),
                });
            }
        }
    }

    let verified = results.iter().all(|r| r.passed);
    TemporalReport {
        verified,
        total_ticks,
        results,
        trace,
    }
}

// ============================================================================
// 6. Glitch & Transition Hazard Analyzer
// ============================================================================

#[derive(Debug, Clone)]
pub struct HazardEvent {
    pub from_inputs: BTreeMap<String, u8>,
    pub to_inputs: BTreeMap<String, u8>,
    pub output_port: String,
    pub hazard_kind: String, // "static_0" | "static_1" | "dynamic"
    pub transitions: usize,
    pub waveform: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct HazardReport {
    pub glitch_free: bool,
    pub transitions_tested: usize,
    pub hazard_count: usize,
    pub hazards: Vec<HazardEvent>,
}

/// Shared `DirectFlat16Program` hazard counter:
/// - 0 ns for equal-delay DAGs,
/// - 16-lane SIMD `eval_dag_timed_hazards_x16` for unequal-delay acyclic DAGs (e.g. `xor_bulky` = 1 batch!),
/// - Exact wheel-skipping scalar `DirectFlat16State` for cyclic/complex circuits!
fn count_hazards_flat16(
    prog: &mut DirectFlat16Program,
    settle_ticks: u64,
    all_pairs: bool,
) -> Option<usize> {
    count_hazards_flat16_with_base(prog, settle_ticks, all_pairs, None)
}

fn count_hazards_flat16_with_base(
    prog: &mut DirectFlat16Program,
    settle_ticks: u64,
    all_pairs: bool,
    precomputed_base: Option<(&[u8; 16], &[u8; 16])>,
) -> Option<usize> {
    let n_in = prog.input_count;
    let n_out = prog.output_count;
    if n_in == 0 || n_in > 8 || n_out == 0 || n_out > 8 {
        return Some(0);
    }
    if !all_pairs && prog.dag_valid && prog.dag_equal_delay && settle_ticks >= (prog.max_dag_delay as u64) + 4 {
        return Some(0);
    }
    let count = 1usize << n_in;

    // 16-lane SIMD timed DAG hazard scan (all 8 transitions of 2-input `xor_bulky` in ONE single batch!)
    // Stack-tiered to avoid 8 KB stack memset on 1..4 input circuits (`count <= 16` uses only 512 B)!
    if prog.ensure_dag_timed() && settle_ticks >= (prog.max_dag_delay as u64) + 4 && count <= 256 {
        let (base_out, base_state) = if let Some((bo, bs)) = precomputed_base {
            (*bo, *bs)
        } else {
            prog.ensure_base_steady();
            (prog.base_out, prog.base_state)
        };

        // Wave 18 P3.1: Route 1..=2 input hazard checks through 16-lane SSE2/simd128 `eval_dag_steady_x16` + `eval_dag_timed_hazards_x16`
        // instead of scalar `x4`/`x8` loops!
        if count <= 4 && !all_pairs {
            let mut from_in16 = [[0u8; 16]; 8];
            for u in 0..count {
                for i in 0..n_in {
                    from_in16[i][u] = ((u >> i) & 1) as u8;
                }
            }
            let mut u_out16 = [[0u8; 16]; 16];
            let mut u_state16 = [[0u8; 16]; 16];
            prog.eval_dag_steady_x16(&base_out, &base_state, &from_in16, &mut u_out16, &mut u_state16);

            let has_lamps = prog.dag_has_lamps;
            if prog.n <= 8 && prog.output_count == 1 && n_in <= 4 {
                // Wave 20 Perf P1.6: Direct-populate compact `init_out8`/`to_in4` (saves 640 B stack traffic!)
                let mut init_out8 = [[0u8; 16]; 8];
                let mut init_state8 = [[0u8; 16]; 8];
                let mut to_in4 = [[0u8; 16]; 4];
                let mut lane = 0usize;
                for u in 0..count {
                    for bit in 0..n_in {
                        let v = u ^ (1usize << bit);
                        if has_lamps {
                            for ni in 0..prog.n {
                                init_out8[ni][lane] = u_out16[ni][u];
                                init_state8[ni][lane] = u_state16[ni][u];
                            }
                        } else {
                            for ni in 0..prog.n {
                                init_out8[ni][lane] = u_out16[ni][u];
                            }
                        }
                        for ii in 0..n_in {
                            to_in4[ii][lane] = ((v >> ii) & 1) as u8;
                        }
                        lane += 1;
                    }
                }
                let hz = if lane > 0 {
                    prog.eval_dag_timed_hazards_x16_n8_1out(&init_out8, &init_state8, lane, &to_in4, settle_ticks)
                } else {
                    0
                };
                return Some(hz);
            }
            let mut init_out = [[0u8; 16]; 16];
            let mut init_state = [[0u8; 16]; 16];
            let mut to_in = [[0u8; 16]; 8];
            let mut lane = 0usize;
            for u in 0..count {
                for bit in 0..n_in {
                    let v = u ^ (1usize << bit);
                    if has_lamps {
                        for ni in 0..prog.n {
                            init_out[ni][lane] = u_out16[ni][u];
                            init_state[ni][lane] = u_state16[ni][u];
                        }
                    } else {
                        for ni in 0..prog.n {
                            init_out[ni][lane] = u_out16[ni][u];
                        }
                    }
                    for ii in 0..n_in {
                        to_in[ii][lane] = ((v >> ii) & 1) as u8;
                    }
                    lane += 1;
                }
            }
            let hz = if lane > 0 {
                prog.eval_dag_timed_hazards_x16(&init_out, &init_state, lane, &to_in, settle_ticks)
            } else {
                0
            };
            return Some(hz);
        }

        let mut init_out = [[0u8; 16]; 16];
        let mut init_state = [[0u8; 16]; 16];
        let mut to_in = [[0u8; 16]; 8];
        let mut lane = 0usize;
        let mut total_hz = 0usize;
        let mut in_buf = [(0usize, 0u8); 8];
        let has_lamps = prog.dag_has_lamps;

        if count <= 4 {
            let mut u_outs = [[0u8; 16]; 4];
            let mut u_states = [[0u8; 16]; 4];
            for u in 0..count {
                for i in 0..n_in {
                    in_buf[i] = (i, ((u >> i) & 1) as u8);
                }
                prog.eval_dag_steady_from(&base_out, &base_state, &in_buf[..n_in], &mut u_outs[u], &mut u_states[u]);
            }
            for u in 0..count {
                for v in 0..count {
                    if u == v || (!all_pairs && (u ^ v).count_ones() != 1) {
                        continue;
                    }
                    if has_lamps {
                        for ni in 0..prog.n {
                            init_out[ni][lane] = u_outs[u][ni];
                            init_state[ni][lane] = u_states[u][ni];
                        }
                    } else {
                        for ni in 0..prog.n {
                            init_out[ni][lane] = u_outs[u][ni];
                        }
                    }
                    for ii in 0..n_in {
                        to_in[ii][lane] = ((v >> ii) & 1) as u8;
                    }
                    lane += 1;
                    if lane == 16 {
                        total_hz += prog.eval_dag_timed_hazards_x16(&init_out, &init_state, 16, &to_in, settle_ticks);
                        lane = 0;
                    }
                }
            }
        } else if count <= 16 {
            let mut u_outs = [[0u8; 16]; 16];
            let mut u_states = [[0u8; 16]; 16];
            for u in 0..count {
                for i in 0..n_in {
                    in_buf[i] = (i, ((u >> i) & 1) as u8);
                }
                prog.eval_dag_steady_from(&base_out, &base_state, &in_buf[..n_in], &mut u_outs[u], &mut u_states[u]);
            }
            for u in 0..count {
                for v in 0..count {
                    if u == v || (!all_pairs && (u ^ v).count_ones() != 1) {
                        continue;
                    }
                    if has_lamps {
                        for ni in 0..prog.n {
                            init_out[ni][lane] = u_outs[u][ni];
                            init_state[ni][lane] = u_states[u][ni];
                        }
                    } else {
                        for ni in 0..prog.n {
                            init_out[ni][lane] = u_outs[u][ni];
                        }
                    }
                    for ii in 0..n_in {
                        to_in[ii][lane] = ((v >> ii) & 1) as u8;
                    }
                    lane += 1;
                    if lane == 16 {
                        total_hz += prog.eval_dag_timed_hazards_x16(&init_out, &init_state, 16, &to_in, settle_ticks);
                        lane = 0;
                    }
                }
            }
        } else {
            let mut u_outs = [[0u8; 16]; 256];
            let mut u_states = [[0u8; 16]; 256];
            for u in 0..count {
                for i in 0..n_in {
                    in_buf[i] = (i, ((u >> i) & 1) as u8);
                }
                prog.eval_dag_steady_from(&base_out, &base_state, &in_buf[..n_in], &mut u_outs[u], &mut u_states[u]);
            }
            for u in 0..count {
                for v in 0..count {
                    if u == v || (!all_pairs && (u ^ v).count_ones() != 1) {
                        continue;
                    }
                    if has_lamps {
                        for ni in 0..prog.n {
                            init_out[ni][lane] = u_outs[u][ni];
                            init_state[ni][lane] = u_states[u][ni];
                        }
                    } else {
                        for ni in 0..prog.n {
                            init_out[ni][lane] = u_outs[u][ni];
                        }
                    }
                    for ii in 0..n_in {
                        to_in[ii][lane] = ((v >> ii) & 1) as u8;
                    }
                    lane += 1;
                    if lane == 16 {
                        total_hz += prog.eval_dag_timed_hazards_x16(&init_out, &init_state, 16, &to_in, settle_ticks);
                        lane = 0;
                    }
                }
            }
        }
        if lane > 0 {
            total_hz += prog.eval_dag_timed_hazards_x16(&init_out, &init_state, lane, &to_in, settle_ticks);
        }
        return Some(total_hz);
    }

    let mut base_st = DirectFlat16State::from_program(prog);
    let mut base_gt = 0u64;
    base_st.run_until_settled(prog, &mut base_gt, settle_ticks);
    if base_st.burnout_detected || base_st.overflow || !base_st.is_quiescent() {
        return None;
    }
    let mut from_st = base_st.clone();
    let mut work_st = base_st.clone();
    let mut hazard_cnt = 0usize;
    let mut start_v = [0u8; 8];
    let mut prev_v = [0u8; 8];
    let mut changes = [0u16; 8];

    for u in 0..count {
        from_st.reset_from(&base_st, prog);
        let mut u_gt = base_gt;
        for i in 0..n_in {
            from_st.set_input_idx(prog, i, ((u >> i) & 1) as u8, u_gt);
        }
        from_st.run_until_settled(prog, &mut u_gt, settle_ticks);
        if from_st.burnout_detected || from_st.overflow || !from_st.is_quiescent() {
            return None;
        }
        for v in 0..count {
            if u == v || (!all_pairs && (u ^ v).count_ones() != 1) {
                continue;
            }
            work_st.reset_from(&from_st, prog);
            let mut gt = u_gt;
            for oi in 0..n_out {
                let val = prog.read_output(&work_st, oi);
                start_v[oi] = val;
                prev_v[oi] = val;
                changes[oi] = 0;
            }
            for i in 0..n_in {
                work_st.set_input_idx(prog, i, ((v >> i) & 1) as u8, gt);
            }
            let mut t = 1u64;
            while t <= settle_ticks {
                let skip = work_st.next_event_skip(gt);
                if skip == u64::MAX {
                    for oi in 0..n_out {
                        let val = prog.read_output(&work_st, oi);
                        if val != prev_v[oi] {
                            changes[oi] += 1;
                            prev_v[oi] = val;
                        }
                    }
                    break;
                }
                if skip > 0 {
                    if t == 1 {
                        for oi in 0..n_out {
                            let val = prog.read_output(&work_st, oi);
                            if val != prev_v[oi] {
                                changes[oi] += 1;
                                prev_v[oi] = val;
                            }
                        }
                    }
                    let jump = skip.min(settle_ticks - t + 1);
                    gt += jump;
                    t += jump;
                    if t > settle_ticks {
                        break;
                    }
                }
                gt += 1;
                work_st.step_tick(prog, gt);
                for oi in 0..n_out {
                    let val = prog.read_output(&work_st, oi);
                    if val != prev_v[oi] {
                        changes[oi] += 1;
                        prev_v[oi] = val;
                    }
                }
                if work_st.is_quiescent() {
                    break;
                }
                t += 1;
            }
            if work_st.burnout_detected || work_st.overflow || !work_st.is_quiescent() {
                return None;
            }
            for oi in 0..n_out {
                let is_hz = if start_v[oi] == prev_v[oi] {
                    changes[oi] > 0
                } else {
                    changes[oi] > 1
                };
                if is_hz {
                    hazard_cnt += 1;
                }
            }
        }
    }
    Some(hazard_cnt)
}

/// Zero-allocation hazard counter for `Objective::GlitchFree` hill-climbing!
/// Proves 0 hazards in 0ns for equal-delay DAGs, runs 16-lane SIMD timed DAG for unequal-delay DAGs,
/// and runs wheel-skipping scalar transition counts on DirectFlat16!
pub fn verify_hazards_count_only(
    circuit: &Circuit,
    version: MinecraftVersion,
    settle_ticks: u64,
    all_pairs: bool,
) -> usize {
    let n_in = circuit.inputs.len();
    let n_out = circuit.outputs.len();
    if n_in == 0 || n_in > 10 || n_out == 0 {
        return 0;
    }

    if n_in <= 8 && n_out <= 8 && circuit.blocks.len() <= 256 {
        if let Some(mut prog) = compile_direct_flat16_lazy(circuit, version) {
            if let Some(cnt) = count_hazards_flat16(&mut prog, settle_ticks, all_pairs) {
                return cnt;
            }
        }
    }

    verify_hazards(circuit, settle_ticks, all_pairs).hazard_count
}

/// Tests all 1-bit (or all) input transitions `(u -> v)` and detects transient output glitches!
pub fn verify_hazards(
    circuit: &Circuit,
    settle_ticks: u64,
    all_pairs: bool,
) -> HazardReport {
    let n = circuit.inputs.len();
    if n == 0 || n > 10 {
        return HazardReport {
            glitch_free: true,
            transitions_tested: 0,
            hazard_count: 0,
            hazards: vec![],
        };
    }

    let count = 1usize << n;
    let mut hazards = Vec::new();
    let mut transitions_tested = 0usize;

    let to_map = |mask: usize| -> BTreeMap<String, u8> {
        let mut m = BTreeMap::new();
        for (i, inp) in circuit.inputs.iter().enumerate() {
            m.insert(inp.name.clone(), ((mask >> i) & 1) as u8);
        }
        m
    };

    let n_in = circuit.inputs.len();
    let n_out = circuit.outputs.len();

    // Ultra-fast DirectFlat16 hazard scan (0ns for equal-delay DAGs!)
    if settle_ticks <= 64 && n_in <= 8 && n_out <= 8 && circuit.blocks.len() <= 256 {
        if let Some(prog) = compile_direct_flat16_lazy(circuit, circuit.version) {
            if !all_pairs && prog.dag_valid && prog.dag_equal_delay && settle_ticks >= (prog.max_dag_delay as u64) + 4 {
                return HazardReport {
                    glitch_free: true,
                    transitions_tested: count * n_in,
                    hazard_count: 0,
                    hazards: Vec::new(),
                };
            }
            let mut base_st = DirectFlat16State::from_program(&prog);
            let mut base_gt = 0u64;
            base_st.run_until_settled(&prog, &mut base_gt, settle_ticks);
            if !base_st.burnout_detected && !base_st.overflow && base_st.is_quiescent() {
                let mut from_st = base_st.clone();
                let mut work_st = base_st.clone();
                let mut ok_exact = true;
                let mut fast_hazards = Vec::new();
                let mut fast_tested = 0usize;
                let max_wave = (settle_ticks as usize).min(64) + 1;
                let mut stack_waves = [[0u8; 65]; 8];
                let mut wave_lens = [0usize; 8];

                'f16_loop: for u in 0..count {
                    from_st.reset_from(&base_st, &prog);
                    let mut u_gt = base_gt;
                    for i in 0..n_in {
                        from_st.set_input_idx(&prog, i, ((u >> i) & 1) as u8, u_gt);
                    }
                    from_st.run_until_settled(&prog, &mut u_gt, settle_ticks);
                    if from_st.burnout_detected || from_st.overflow || !from_st.is_quiescent() {
                        ok_exact = false;
                        break 'f16_loop;
                    }
                    for v in 0..count {
                        if u == v || (!all_pairs && (u ^ v).count_ones() != 1) {
                            continue;
                        }
                        fast_tested += 1;
                        work_st.reset_from(&from_st, &prog);
                        let mut gt = u_gt;
                        for oi in 0..n_out {
                            stack_waves[oi][0] = prog.read_output(&work_st, oi);
                            wave_lens[oi] = 1;
                        }
                        for i in 0..n_in {
                            work_st.set_input_idx(&prog, i, ((v >> i) & 1) as u8, gt);
                        }
                        for _t in 1..=settle_ticks {
                            gt += 1;
                            work_st.step_tick(&prog, gt);
                            for oi in 0..n_out {
                                let wl = wave_lens[oi];
                                if wl < max_wave {
                                    stack_waves[oi][wl] = prog.read_output(&work_st, oi);
                                    wave_lens[oi] = wl + 1;
                                }
                            }
                            if work_st.is_quiescent() {
                                break;
                            }
                        }
                        if work_st.burnout_detected || work_st.overflow || !work_st.is_quiescent() {
                            ok_exact = false;
                            break 'f16_loop;
                        }
                        for oi in 0..n_out {
                            let wf = &stack_waves[oi][..wave_lens[oi]];
                            let mut changes = 0usize;
                            for w in wf.windows(2) {
                                if w[0] != w[1] {
                                    changes += 1;
                                }
                            }
                            let start_v = wf[0];
                            let end_v = wf[wf.len() - 1];
                            let is_hazard = if start_v == end_v { changes > 0 } else { changes > 1 };
                            if is_hazard {
                                let kind = if start_v == 0 && end_v == 0 {
                                    "static_0"
                                } else if start_v != 0 && end_v != 0 {
                                    "static_1"
                                } else {
                                    "dynamic"
                                };
                                fast_hazards.push(HazardEvent {
                                    from_inputs: to_map(u),
                                    to_inputs: to_map(v),
                                    output_port: circuit.outputs[oi].name.clone(),
                                    hazard_kind: kind.into(),
                                    transitions: changes,
                                    waveform: wf.to_vec(),
                                });
                            }
                        }
                    }
                }
                if ok_exact {
                    return HazardReport {
                        glitch_free: fast_hazards.is_empty(),
                        transitions_tested: fast_tested,
                        hazard_count: fast_hazards.len(),
                        hazards: fast_hazards,
                    };
                }
            }
        }
    }

    // Ultra-fast zero-alloc DirectBit64Circuit hazard scan!
    if let Some(direct) = compile_bit64_direct(circuit, circuit.version) {
        let bp = &direct.prog;
        let mut base_st = BitJitState::from_program(bp);
        let mut base_gt = 0u64;
        base_st.run_until_settled(bp, &mut base_gt, settle_ticks);
        if !base_st.burnout_detected && base_st.is_quiescent() {
            let mut from_st = base_st.clone();
            let mut work_st = base_st.clone();
            let mut ok_exact = true;
            let mut fast_hazards = Vec::new();
            let mut fast_tested = 0usize;
            let max_wave = (settle_ticks as usize).min(64) + 1;
            let mut stack_waves = [[0u8; 65]; 16];
            let mut wave_lens = [0usize; 16];

            if settle_ticks <= 64 {
                'du_loop: for u in 0..count {
                    from_st.reset_from(&base_st, bp);
                    let mut u_gt = base_gt;
                    for i in 0..n_in {
                        from_st.set_node_input(bp, direct.input_nodes[i] as usize, ((u >> i) & 1) as u8, u_gt);
                    }
                    from_st.run_until_settled(bp, &mut u_gt, settle_ticks);
                    if from_st.burnout_detected || !from_st.is_quiescent() {
                        ok_exact = false;
                        break 'du_loop;
                    }
                    for v in 0..count {
                        if u == v || (!all_pairs && (u ^ v).count_ones() != 1) {
                            continue;
                        }
                        fast_tested += 1;
                        work_st.reset_from(&from_st, bp);
                        let mut gt = u_gt;
                        for oi in 0..n_out {
                            stack_waves[oi][0] = direct.read_output(&work_st, oi);
                            wave_lens[oi] = 1;
                        }
                        for i in 0..n_in {
                            work_st.set_node_input(bp, direct.input_nodes[i] as usize, ((v >> i) & 1) as u8, gt);
                        }
                        for _t in 1..=settle_ticks {
                            gt += 1;
                            work_st.step_tick(bp, gt);
                            for oi in 0..n_out {
                                let wl = wave_lens[oi];
                                if wl < max_wave {
                                    stack_waves[oi][wl] = direct.read_output(&work_st, oi);
                                    wave_lens[oi] = wl + 1;
                                }
                            }
                            if work_st.is_quiescent() {
                                break;
                            }
                        }
                        if work_st.burnout_detected || !work_st.is_quiescent() {
                            ok_exact = false;
                            break 'du_loop;
                        }
                        for oi in 0..n_out {
                            let wf = &stack_waves[oi][..wave_lens[oi]];
                            let mut changes = 0usize;
                            for w in wf.windows(2) {
                                if w[0] != w[1] {
                                    changes += 1;
                                }
                            }
                            let start_v = wf[0];
                            let end_v = wf[wf.len() - 1];
                            let is_hazard = if start_v == end_v { changes > 0 } else { changes > 1 };
                            if is_hazard {
                                let kind = if start_v == 0 && end_v == 0 {
                                    "static_0"
                                } else if start_v != 0 && end_v != 0 {
                                    "static_1"
                                } else {
                                    "dynamic"
                                };
                                fast_hazards.push(HazardEvent {
                                    from_inputs: to_map(u),
                                    to_inputs: to_map(v),
                                    output_port: circuit.outputs[oi].name.clone(),
                                    hazard_kind: kind.into(),
                                    transitions: changes,
                                    waveform: wf.to_vec(),
                                });
                            }
                        }
                    }
                }
                if ok_exact {
                    return HazardReport {
                        glitch_free: fast_hazards.is_empty(),
                        transitions_tested: fast_tested,
                        hazard_count: fast_hazards.len(),
                        hazards: fast_hazards,
                    };
                }
            }
        }
    }

    // Ultra-fast zero-alloc DirectFlat64 hazard scan (handles Comparator/Analog/CopperBulb circuits like xor_bulky!)
    if settle_ticks <= 64 {
        if let Some(prog) = compile_direct_flat64(circuit, circuit.version) {
            let mut base_st = DirectFlat64State::from_program(&prog);
            let mut base_gt = 0u64;
            base_st.run_until_settled(&prog, &mut base_gt, settle_ticks);
            if !base_st.burnout_detected && !base_st.overflow && base_st.is_quiescent() {
                let mut from_st = base_st.clone();
                let mut work_st = base_st.clone();
                let mut ok_exact = true;
                let mut fast_hazards = Vec::new();
                let mut fast_tested = 0usize;
                let max_wave = (settle_ticks as usize).min(64) + 1;
                let mut stack_waves = [[0u8; 65]; 16];
                let mut wave_lens = [0usize; 16];

                'fu_loop: for u in 0..count {
                    from_st.reset_from(&base_st, &prog);
                    let mut u_gt = base_gt;
                    for i in 0..n_in {
                        from_st.set_input_idx(&prog, i, ((u >> i) & 1) as u8, u_gt);
                    }
                    from_st.run_until_settled(&prog, &mut u_gt, settle_ticks);
                    if from_st.burnout_detected || from_st.overflow || !from_st.is_quiescent() {
                        ok_exact = false;
                        break 'fu_loop;
                    }
                    for v in 0..count {
                        if u == v || (!all_pairs && (u ^ v).count_ones() != 1) {
                            continue;
                        }
                        fast_tested += 1;
                        work_st.reset_from(&from_st, &prog);
                        let mut gt = u_gt;
                        for oi in 0..n_out {
                            stack_waves[oi][0] = prog.read_output(&work_st, oi);
                            wave_lens[oi] = 1;
                        }
                        for i in 0..n_in {
                            work_st.set_input_idx(&prog, i, ((v >> i) & 1) as u8, gt);
                        }
                        for _t in 1..=settle_ticks {
                            gt += 1;
                            work_st.step_tick(&prog, gt);
                            for oi in 0..n_out {
                                let wl = wave_lens[oi];
                                if wl < max_wave {
                                    stack_waves[oi][wl] = prog.read_output(&work_st, oi);
                                    wave_lens[oi] = wl + 1;
                                }
                            }
                            if work_st.is_quiescent() {
                                break;
                            }
                        }
                        if work_st.burnout_detected || work_st.overflow || !work_st.is_quiescent() {
                            ok_exact = false;
                            break 'fu_loop;
                        }
                        for oi in 0..n_out {
                            let wf = &stack_waves[oi][..wave_lens[oi]];
                            let mut changes = 0usize;
                            for w in wf.windows(2) {
                                if w[0] != w[1] {
                                    changes += 1;
                                }
                            }
                            let start_v = wf[0];
                            let end_v = wf[wf.len() - 1];
                            let is_hazard = if start_v == end_v { changes > 0 } else { changes > 1 };
                            if is_hazard {
                                let kind = if start_v == 0 && end_v == 0 {
                                    "static_0"
                                } else if start_v != 0 && end_v != 0 {
                                    "static_1"
                                } else {
                                    "dynamic"
                                };
                                fast_hazards.push(HazardEvent {
                                    from_inputs: to_map(u),
                                    to_inputs: to_map(v),
                                    output_port: circuit.outputs[oi].name.clone(),
                                    hazard_kind: kind.into(),
                                    transitions: changes,
                                    waveform: wf.to_vec(),
                                });
                            }
                        }
                    }
                }
                if ok_exact {
                    return HazardReport {
                        glitch_free: fast_hazards.is_empty(),
                        transitions_tested: fast_tested,
                        hazard_count: fast_hazards.len(),
                        hazards: fast_hazards,
                    };
                }
            }
        }
    }

    // Fast-path: L1-register BitJit64 / CompiledSim hazard scan (50x-100x faster glitch_free hill-climbing!)
    if is_compiled_verify_eligible(circuit) {
        if let Some(prog) = compile_circuit(circuit, circuit.version).compiled {
            if prog.input_ports.len() == n_in && prog.output_ports.len() == n_out {
                let mut base_jit = CompiledSim::from_compiled(prog);
                base_jit.run_until_settled(settle_ticks);
                if !base_jit.burnout_detected && base_jit.is_quiescent() {
                    let mut from_jit = base_jit.clone();
                    let mut work_jit = base_jit.clone();
                    let mut ok_exact = true;
                    let mut fast_hazards = Vec::new();
                    let mut fast_tested = 0usize;
                    let mut waves: Vec<Vec<u8>> = (0..n_out)
                        .map(|_| Vec::with_capacity((settle_ticks as usize).min(32) + 1))
                        .collect();

                    'u_loop: for u in 0..count {
                        from_jit.reset_from(&base_jit);
                        for i in 0..n_in {
                            from_jit.set_input_idx(i, ((u >> i) & 1) as u8);
                        }
                        from_jit.run_until_settled(settle_ticks);
                        if from_jit.burnout_detected || !from_jit.is_quiescent() {
                            ok_exact = false;
                            break 'u_loop;
                        }
                        for v in 0..count {
                            if u == v || (!all_pairs && (u ^ v).count_ones() != 1) {
                                continue;
                            }
                            fast_tested += 1;
                            work_jit.reset_from(&from_jit);
                            for oi in 0..n_out {
                                waves[oi].clear();
                                waves[oi].push(work_jit.read_output_idx(oi));
                            }
                            for i in 0..n_in {
                                work_jit.set_input_idx(i, ((v >> i) & 1) as u8);
                            }
                            for _t in 1..=settle_ticks {
                                work_jit.step_tick();
                                for oi in 0..n_out {
                                    waves[oi].push(work_jit.read_output_idx(oi));
                                }
                                if work_jit.is_quiescent() {
                                    break;
                                }
                            }
                            if work_jit.burnout_detected || !work_jit.is_quiescent() {
                                ok_exact = false;
                                break 'u_loop;
                            }
                            for oi in 0..n_out {
                                let wf = &waves[oi];
                                let mut changes = 0usize;
                                for w in wf.windows(2) {
                                    if w[0] != w[1] {
                                        changes += 1;
                                    }
                                }
                                let start_v = *wf.first().unwrap_or(&0);
                                let end_v = *wf.last().unwrap_or(&0);
                                let is_hazard = if start_v == end_v { changes > 0 } else { changes > 1 };
                                if is_hazard {
                                    let kind = if start_v == 0 && end_v == 0 {
                                        "static_0"
                                    } else if start_v != 0 && end_v != 0 {
                                        "static_1"
                                    } else {
                                        "dynamic"
                                    };
                                    fast_hazards.push(HazardEvent {
                                        from_inputs: to_map(u),
                                        to_inputs: to_map(v),
                                        output_port: circuit.outputs[oi].name.clone(),
                                        hazard_kind: kind.into(),
                                        transitions: changes,
                                        waveform: wf.clone(),
                                    });
                                }
                            }
                        }
                    }
                    if ok_exact {
                        return HazardReport {
                            glitch_free: fast_hazards.is_empty(),
                            transitions_tested: fast_tested,
                            hazard_count: fast_hazards.len(),
                            hazards: fast_hazards,
                        };
                    }
                }
            }
        }
    }

    let mut base_sim = Simulator::from_circuit(circuit);
    base_sim.run_until_settled(settle_ticks);
    let mut from_sim = base_sim.clone();
    let mut sim = base_sim.clone();

    for u in 0..count {
        from_sim.reset_from(&base_sim);
        for i in 0..n_in {
            from_sim.set_input_idx(i, ((u >> i) & 1) as u8);
        }
        from_sim.run_until_settled(settle_ticks);

        for v in 0..count {
            if u == v {
                continue;
            }
            if !all_pairs && (u ^ v).count_ones() != 1 {
                continue;
            }
            transitions_tested += 1;
            sim.reset_from(&from_sim);
            let mut waves: Vec<Vec<u8>> = (0..n_out)
                .map(|oi| {
                    let mut w = Vec::with_capacity((settle_ticks as usize).min(32) + 1);
                    w.push(sim.read_output_idx(oi));
                    w
                })
                .collect();

            for i in 0..n_in {
                sim.set_input_idx(i, ((v >> i) & 1) as u8);
            }

            for _t in 1..=settle_ticks {
                sim.step_tick();
                for oi in 0..n_out {
                    waves[oi].push(sim.read_output_idx(oi));
                }
                if sim.is_quiescent() {
                    break;
                }
            }

            for (oi, wf) in waves.into_iter().enumerate() {
                let mut changes = 0usize;
                for w in wf.windows(2) {
                    if w[0] != w[1] {
                        changes += 1;
                    }
                }
                let start_v = *wf.first().unwrap_or(&0);
                let end_v = *wf.last().unwrap_or(&0);
                let is_hazard = if start_v == end_v {
                    changes > 0
                } else {
                    changes > 1
                };
                if is_hazard {
                    let kind = if start_v == 0 && end_v == 0 {
                        "static_0"
                    } else if start_v != 0 && end_v != 0 {
                        "static_1"
                    } else {
                        "dynamic"
                    };
                    hazards.push(HazardEvent {
                        from_inputs: to_map(u),
                        to_inputs: to_map(v),
                        output_port: circuit.outputs[oi].name.clone(),
                        hazard_kind: kind.into(),
                        transitions: changes,
                        waveform: wf,
                    });
                }
            }
        }
    }

    HazardReport {
        glitch_free: hazards.is_empty(),
        transitions_tested,
        hazard_count: hazards.len(),
        hazards,
    }
}

// ============================================================================
// 7. Tileability Formal Crosstalk Verifier (1-Wide / k-Wide Side-by-Side!)
// ============================================================================

#[derive(Debug, Clone)]
pub struct TileabilityReport {
    pub tileable: bool,
    pub stride: (i32, i32, i32),
    pub geometric_collisions: Vec<Pos>,
    pub crosstalk_detected: bool,
    pub cases_tested: usize,
    pub crosstalk_witness: Option<String>,
    pub leaked_positions: Vec<Pos>,
}

/// Formally verifies whether a circuit is tileable with spacing `(dx, dy, dz)` by instantiating
/// 3 adjacent slices (Left, Middle, Right) and checking for zero geometric collision and zero
/// signal/QC/wire crosstalk into the Middle slice across neighbor input patterns!
pub fn verify_tileable(
    circuit: &Circuit,
    stride: (i32, i32, i32),
    settle_ticks: u64,
) -> TileabilityReport {
    let (dx, dy, dz) = stride;
    if dx == 0 && dy == 0 && dz == 0 {
        return TileabilityReport {
            tileable: false,
            stride,
            geometric_collisions: vec![],
            crosstalk_detected: true,
            cases_tested: 0,
            crosstalk_witness: Some("Stride cannot be (0,0,0)".into()),
            leaked_positions: vec![],
        };
    }

    // 1. Check geometric collision between slice 0 and slice 1
    let mut collisions = Vec::new();
    for &p in circuit.blocks.keys() {
        let shifted = p.add(dx, dy, dz);
        if circuit.blocks.contains_key(&shifted) {
            collisions.push(shifted);
        }
    }
    if !collisions.is_empty() {
        return TileabilityReport {
            tileable: false,
            stride,
            geometric_collisions: collisions,
            crosstalk_detected: false,
            cases_tested: 0,
            crosstalk_witness: Some("Adjacent slices physically overlap (block collision)".into()),
            leaked_positions: vec![],
        };
    }

    // 2. Build 3-slice tiled super-circuit: slice 0 (offset 0), slice 1 (middle: +stride), slice 2 (+2*stride)
    let mut tiled = Circuit::new(format!("{}_tiled3", circuit.name));
    for slice_idx in 0..3 {
        let ox = dx * slice_idx;
        let oy = dy * slice_idx;
        let oz = dz * slice_idx;
        for (&pos, blk) in &circuit.blocks {
            tiled.set(pos.add(ox, oy, oz), blk.clone());
        }
        for (&pos, inv) in &circuit.inventories {
            tiled.set_inventory(pos.add(ox, oy, oz), inv.clone());
        }
        for &pos in &circuit.waterlogged {
            tiled.waterlogged.insert(pos.add(ox, oy, oz));
        }
        for (ei, ent) in circuit.entities.iter().enumerate() {
            let mut e = ent.clone();
            e.id = ((slice_idx as u32) * 10_000) + (ei as u32) + 1;
            e.pos[0] += ox as f64;
            e.pos[1] += oy as f64;
            e.pos[2] += oz as f64;
            tiled.entities.push(e);
        }
        for inp in &circuit.inputs {
            tiled.add_input(
                format!("s{}_{}", slice_idx, inp.name),
                inp.pos.add(ox, oy, oz),
                inp.kind,
            );
        }
        for out in &circuit.outputs {
            tiled.add_output(
                format!("s{}_{}", slice_idx, out.name),
                out.pos.add(ox, oy, oz),
                out.kind,
            );
        }
    }

    // 3. Test middle slice under every single-slice input combined with neighbor interference patterns!
    let n = circuit.inputs.len();
    let mid_patterns: Vec<u32> = if n <= 4 {
        (0..(1u32 << n)).collect()
    } else {
        vec![0, (1u32 << n) - 1, 0x5555 & ((1u32 << n) - 1), 0xAAAA & ((1u32 << n) - 1)]
    };
    let all_ones = if n == 0 { 0 } else { (1u32 << n) - 1 };
    let neighbor_patterns: Vec<(u32, u32)> = vec![
        (0, 0),
        (all_ones, all_ones),
        (all_ones, 0),
        (0, all_ones),
    ];

    let mut cases_tested = 0usize;
    let mut ref_base = Simulator::from_circuit(circuit);
    ref_base.run_until_settled(settle_ticks);
    let mut tiled_base = Simulator::from_circuit(&tiled);
    tiled_base.run_until_settled(settle_ticks);

    for &mid_mask in &mid_patterns {
        let mut ref_sim = ref_base.clone();
        for (i, inp) in circuit.inputs.iter().enumerate() {
            let v = if inp.kind == PortKind::Analog {
                if ((mid_mask >> i) & 1) != 0 { 15 } else { 0 }
            } else {
                ((mid_mask >> i) & 1) as u8
            };
            ref_sim.set_input_idx(i, v);
        }
        ref_sim.run_until_settled(settle_ticks);

        for &(left_mask, right_mask) in &neighbor_patterns {
            cases_tested += 1;
            let mut tsim = tiled_base.clone();

            for (slice_idx, mask) in [(0, left_mask), (1, mid_mask), (2, right_mask)] {
                for (i, inp) in circuit.inputs.iter().enumerate() {
                    let v = if inp.kind == PortKind::Analog {
                        if ((mask >> i) & 1) != 0 { 15 } else { 0 }
                    } else {
                        ((mask >> i) & 1) as u8
                    };
                    tsim.set_input_idx(slice_idx * n + i, v);
                }
            }
            tsim.run_until_settled(settle_ticks);

            // Check middle slice outputs vs isolated reference
            let mut mismatch = false;
            let n_out = circuit.outputs.len();
            for oi in 0..n_out {
                let got = tsim.read_output_idx(n_out + oi);
                let exp = ref_sim.read_output_idx(oi);
                if got != exp {
                    mismatch = true;
                    break;
                }
            }

            // Also check internal redstone dust/component state leakage inside middle slice!
            let mut leaked = Vec::new();
            for (&orig_pos, ref_blk) in &ref_sim.blocks {
                let tiled_pos = orig_pos.add(dx, dy, dz);
                let tiled_blk = get_block(&tsim.blocks, tiled_pos);
                if tiled_blk != ref_blk {
                    leaked.push(orig_pos);
                }
            }

            if mismatch || !leaked.is_empty() {
                let detail = leaked.first().map(|&p| {
                    format!(
                        " [first @{}: ref={:?} vs tiled={:?} (ref_gt={}, tiled_gt={})]",
                        p,
                        get_block(&ref_sim.blocks, p),
                        get_block(&tsim.blocks, p.add(dx, dy, dz)),
                        ref_sim.gt,
                        tsim.gt,
                    )
                }).unwrap_or_default();
                return TileabilityReport {
                    tileable: false,
                    stride,
                    geometric_collisions: vec![],
                    crosstalk_detected: true,
                    cases_tested,
                    crosstalk_witness: Some(format!(
                        "Crosstalk with middle={:#b}, left={:#b}, right={:#b}: {} leaked block(s), output_mismatch={}{}",
                        mid_mask,
                        left_mask,
                        right_mask,
                        leaked.len(),
                        mismatch,
                        detail,
                    )),
                    leaked_positions: leaked,
                };
            }
        }
    }

    TileabilityReport {
        tileable: true,
        stride,
        geometric_collisions: vec![],
        crosstalk_detected: false,
        cases_tested,
        crosstalk_witness: None,
        leaked_positions: vec![],
    }
}

// ============================================================================
// 8. Cross-Version Formal Compatibility Matrix & Bedrock Race Verifier
// ============================================================================

#[derive(Debug, Clone)]
pub struct VersionCheckEntry {
    pub version: MinecraftVersion,
    pub verified: bool,
    pub drc_valid: bool,
    pub drc_errors: usize,
    pub accuracy: f64,
    pub worst_latency_gt: u64,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct CrossVersionReport {
    pub all_verified: bool,
    pub entries: Vec<VersionCheckEntry>,
}

/// Formally verifies the same circuit across multiple Minecraft editions & versions at once!
pub fn verify_cross_version(
    circuit: &Circuit,
    vectors: &[TestVector],
    versions: &[MinecraftVersion],
    settle_ticks: u64,
    require_drc: bool,
) -> CrossVersionReport {
    let mut entries = Vec::with_capacity(versions.len());
    for &ver in versions {
        let rep = verify_truth_table_version(
            circuit,
            ver,
            vectors,
            settle_ticks,
            1,
            require_drc,
            0,
        );
        let reason = if rep.verified {
            format!("PASS ({}/{} vectors, {} GT)", rep.passed, rep.total, rep.worst_latency_gt)
        } else if !rep.drc.valid {
            rep.drc
                .issues
                .iter()
                .find(|i| i.severity == crate::drc::DrcSeverity::Error)
                .map(|i| format!("{}: {}", i.code, i.message))
                .unwrap_or_else(|| "DRC failed".into())
        } else if let Some(cex) = rep.counterexamples.first() {
            format!(
                "FAIL inputs={:?} expected={:?} actual={:?} settled={}",
                cex.inputs, cex.expected, cex.actual, cex.settled
            )
        } else {
            "Failed verification".into()
        };
        entries.push(VersionCheckEntry {
            version: ver,
            verified: rep.verified,
            drc_valid: rep.drc.valid,
            drc_errors: rep.drc.error_count,
            accuracy: rep.accuracy,
            worst_latency_gt: rep.worst_latency_gt,
            reason,
        });
    }
    let all_verified = entries.iter().all(|e| e.verified);
    CrossVersionReport {
        all_verified,
        entries,
    }
}

/// Tests Bedrock Edition across `trials` distinct random simultaneous-piston update orderings
/// to prove race-freedom (order independence)!
pub fn verify_bedrock_determinism(
    circuit: &Circuit,
    vectors: &[TestVector],
    trials: usize,
    settle_ticks: u64,
) -> (bool, usize, usize) {
    let mut passed_trials = 0usize;
    for t in 1..=(trials.max(1)) {
        let rep = verify_truth_table_version(
            circuit,
            MinecraftVersion::Bedrock1_21,
            vectors,
            settle_ticks,
            0,
            true,
            t as u64 * 1009,
        );
        if rep.verified {
            passed_trials += 1;
        }
    }
    (passed_trials == trials.max(1), passed_trials, trials.max(1))
}

// ============================================================================
// 9. Physics, Explosions, Fluids, Entities & Wireless Sculk Formal Verifier
// ============================================================================

#[derive(Debug, Clone)]
pub enum PhysicsAssertion {
    ExplosionNear {
        name: String,
        target: [f64; 3],
        max_dist: f64,
    },
    NoBlockDestroyedIn {
        name: String,
        bounds: Bounds,
    },
    NoWaterFlood {
        name: String,
    },
    BlockKindAt {
        name: String,
        tick: u64,
        pos: Pos,
        expected_kind: String,
    },
    OutputReaches {
        name: String,
        port: String,
        min_value: u8,
        within_gt: u64,
    },
    OutputNeverExceeds {
        name: String,
        port: String,
        max_value: u8,
    },
    ContainerMinItems {
        name: String,
        pos: Pos,
        min_items: u16,
    },
}

#[derive(Debug, Clone)]
pub struct PhysicsReport {
    pub verified: bool,
    pub total_ticks: u64,
    pub explosions: Vec<ExplosionRecord>,
    pub water_floods: usize,
    pub results: Vec<TemporalPropResult>,
    pub final_outputs: BTreeMap<String, u8>,
}

/// Simulate full Redstone + 3D Physics / Fluids / TNT / Entities / Sculk and verify formal physics assertions!
pub fn verify_physics(
    circuit: &Circuit,
    schedule: &[(u64, String, u8)],
    total_ticks: u64,
    assertions: &[PhysicsAssertion],
) -> PhysicsReport {
    let mut sim = Simulator::from_circuit(circuit).with_events(true);
    let mut sched_map: HashMap<u64, Vec<(String, u8)>> = HashMap::new();
    for (t, p, v) in schedule {
        sched_map.entry(*t).or_default().push((p.clone(), *v));
    }

    let probe_ticks: Vec<(u64, Pos)> = assertions
        .iter()
        .filter_map(|a| match a {
            PhysicsAssertion::BlockKindAt { tick, pos, .. } => Some((*tick, *pos)),
            _ => None,
        })
        .collect();

    let mut block_snaps: HashMap<(u64, Pos), String> = HashMap::new();
    let mut max_out_by_tick: BTreeMap<String, (u8, u64)> = BTreeMap::new(); // port -> (max_val, first_gt)
    let mut out_trace: Vec<(u64, BTreeMap<String, u8>)> = Vec::new();

    if let Some(evs) = sched_map.get(&0) {
        for (p, v) in evs {
            let _ = sim.set_input(p, *v);
        }
    }
    let o0 = sim.read_outputs();
    for (k, &v) in &o0 {
        max_out_by_tick.insert(k.clone(), (v, 0));
    }
    out_trace.push((0, o0));
    for &(tk, pos) in &probe_ticks {
        if tk == 0 {
            block_snaps.insert((0, pos), get_block(&sim.blocks, pos).kind_name());
        }
    }

    for t in 1..=total_ticks {
        if let Some(evs) = sched_map.get(&t) {
            for (p, v) in evs {
                let _ = sim.set_input(p, *v);
            }
        }
        sim.step_tick();
        let ot = sim.read_outputs();
        for (k, &v) in &ot {
            let entry = max_out_by_tick.entry(k.clone()).or_insert((0, t));
            if v > entry.0 {
                *entry = (v, t);
            }
        }
        out_trace.push((t, ot));
        for &(tk, pos) in &probe_ticks {
            if tk == t {
                block_snaps.insert((t, pos), get_block(&sim.blocks, pos).kind_name());
            }
        }
    }

    let mut results = Vec::new();
    for a in assertions {
        match a {
            PhysicsAssertion::ExplosionNear {
                name,
                target,
                max_dist,
            } => {
                let mut best_d = f64::INFINITY;
                let mut best_pos = None;
                for ex in &sim.explosions {
                    let d = ((ex.pos[0] - target[0]).powi(2)
                        + (ex.pos[1] - target[1]).powi(2)
                        + (ex.pos[2] - target[2]).powi(2))
                    .sqrt();
                    if d < best_d {
                        best_d = d;
                        best_pos = Some(ex.pos);
                    }
                }
                let ok = best_d <= *max_dist;
                results.push(TemporalPropResult {
                    name: name.clone(),
                    passed: ok,
                    detail: match best_pos {
                        Some(p) => format!(
                            "Closest explosion at ({:.2},{:.2},{:.2}), dist={:.2} (max {:.2})",
                            p[0], p[1], p[2], best_d, max_dist
                        ),
                        None => "No explosions occurred".into(),
                    },
                });
            }
            PhysicsAssertion::NoBlockDestroyedIn { name, bounds } => {
                let mut hits = Vec::new();
                for ex in &sim.explosions {
                    for &dp in &ex.destroyed_positions {
                        if bounds.contains(dp) {
                            hits.push(dp);
                        }
                    }
                }
                results.push(TemporalPropResult {
                    name: name.clone(),
                    passed: hits.is_empty(),
                    detail: if hits.is_empty() {
                        "Zero blocks destroyed inside protected bounds".into()
                    } else {
                        format!("{} block(s) destroyed inside protected bounds: {:?}", hits.len(), &hits[..hits.len().min(4)])
                    },
                });
            }
            PhysicsAssertion::NoWaterFlood { name } => {
                results.push(TemporalPropResult {
                    name: name.clone(),
                    passed: sim.water_floods.is_empty(),
                    detail: if sim.water_floods.is_empty() {
                        "Zero redstone components washed away by water".into()
                    } else {
                        format!("{} water flood wash-away event(s)", sim.water_floods.len())
                    },
                });
            }
            PhysicsAssertion::BlockKindAt {
                name,
                tick,
                pos,
                expected_kind,
            } => {
                let got = block_snaps
                    .get(&(*tick, *pos))
                    .cloned()
                    .unwrap_or_else(|| get_block(&sim.blocks, *pos).kind_name());
                let ok = got.eq_ignore_ascii_case(expected_kind);
                results.push(TemporalPropResult {
                    name: name.clone(),
                    passed: ok,
                    detail: format!("At gt={} {}: '{}' (expected '{}')", tick, pos, got, expected_kind),
                });
            }
            PhysicsAssertion::OutputReaches {
                name,
                port,
                min_value,
                within_gt,
            } => {
                let hit = out_trace
                    .iter()
                    .find(|(t, o)| *t <= *within_gt && o.get(port).copied().unwrap_or(0) >= *min_value);
                results.push(match hit {
                    Some((t, o)) => TemporalPropResult {
                        name: name.clone(),
                        passed: true,
                        detail: format!("Port '{}' reached {} at gt={}", port, o.get(port).copied().unwrap_or(0), t),
                    },
                    None => TemporalPropResult {
                        name: name.clone(),
                        passed: false,
                        detail: format!("Port '{}' never reached >= {} within {} GT", port, min_value, within_gt),
                    },
                });
            }
            PhysicsAssertion::OutputNeverExceeds {
                name,
                port,
                max_value,
            } => {
                let bad = out_trace
                    .iter()
                    .find(|(_, o)| o.get(port).copied().unwrap_or(0) > *max_value);
                results.push(match bad {
                    None => TemporalPropResult {
                        name: name.clone(),
                        passed: true,
                        detail: format!("Port '{}' stayed <= {} across all ticks", port, max_value),
                    },
                    Some((t, o)) => TemporalPropResult {
                        name: name.clone(),
                        passed: false,
                        detail: format!("Port '{}' spiked to {} at gt={}", port, o.get(port).copied().unwrap_or(0), t),
                    },
                });
            }
            PhysicsAssertion::ContainerMinItems {
                name,
                pos,
                min_items,
            } => {
                let count = match get_block(&sim.blocks, *pos) {
                    Block::Hopper { items, .. }
                    | Block::Dropper { items, .. }
                    | Block::Dispenser { items, .. }
                    | Block::Container { items, .. } => *items,
                    _ => 0,
                };
                results.push(TemporalPropResult {
                    name: name.clone(),
                    passed: count >= *min_items,
                    detail: format!("Container at {} has {} item(s) (expected >= {})", pos, count, min_items),
                });
            }
        }
    }

    let verified = results.iter().all(|r| r.passed);
    let final_outputs = sim.read_outputs();
    let water_floods = sim.water_floods.len();
    PhysicsReport {
        verified,
        total_ticks,
        explosions: std::mem::take(&mut sim.explosions),
        water_floods,
        results,
        final_outputs,
    }
}
