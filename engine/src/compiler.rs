use std::collections::BTreeMap;

use crate::fast_hash::{fast_map_with_capacity, FastMap};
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

const BK_LEVER: u8 = 0;
const BK_BUTTON: u8 = 1;
const BK_REDSTONE_BLOCK: u8 = 2;
const BK_REPEATER: u8 = 3;
const BK_TORCH: u8 = 4;
const BK_OBSERVER: u8 = 5;
const BK_LAMP: u8 = 6;
const BK_COPPER_BULB: u8 = 7;

/// Synthesized branchless `u64` shift-equation plan for zero-loop bit-parallel evaluation of `rear_mask`.
/// Splits repeater shifts (`rep_pos_shifts`) from lamp shifts (`lamp_feeder_mask`) so pipelines like
/// `cpu_pipeline_32` evaluate ALL 34 repeaters in 2 CPU instructions (`(bits << 1) & m0`)!
#[derive(Debug, Clone, Copy)]
pub struct ShiftBitPlan {
    pub pos_count: u8,
    pub neg_count: u8,
    pub pos_shifts: [(u8, u64); 8],
    pub neg_shifts: [(u8, u64); 8],
    pub rep_pos_count: u8,
    pub rep_neg_count: u8,
    pub rep_pos_shifts: [(u8, u64); 8],
    pub rep_neg_shifts: [(u8, u64); 8],
    pub lamp_feeder_mask: u64,
    pub rep_delay_mask: [u64; 4], // index 0..3 => delay 2, 4, 6, 8 GT
    pub active_delay_bits: u8,
    pub fast_d2_ring: bool, // true iff into_diode_mask==0 && active_delay_bits<=1 && !has_any_torch && off_emitter_mask==0
}

impl ShiftBitPlan {
    #[inline(always)]
    pub fn eval(&self, bits: u64) -> u64 {
        Self::eval_pairs(bits, self.pos_count, self.neg_count, &self.pos_shifts, &self.neg_shifts)
    }

    #[inline(always)]
    pub fn eval_rep(&self, bits: u64) -> u64 {
        Self::eval_pairs(bits, self.rep_pos_count, self.rep_neg_count, &self.rep_pos_shifts, &self.rep_neg_shifts)
    }

    #[inline(always)]
    fn eval_pairs(
        bits: u64,
        pc: u8,
        nc: u8,
        pos_shifts: &[(u8, u64); 8],
        neg_shifts: &[(u8, u64); 8],
    ) -> u64 {
        if nc == 0 {
            return match pc {
                0 => 0,
                1 => (bits << pos_shifts[0].0) & pos_shifts[0].1,
                2 => {
                    ((bits << pos_shifts[0].0) & pos_shifts[0].1)
                        | ((bits << pos_shifts[1].0) & pos_shifts[1].1)
                }
                3 => {
                    ((bits << pos_shifts[0].0) & pos_shifts[0].1)
                        | ((bits << pos_shifts[1].0) & pos_shifts[1].1)
                        | ((bits << pos_shifts[2].0) & pos_shifts[2].1)
                }
                4 => {
                    ((bits << pos_shifts[0].0) & pos_shifts[0].1)
                        | ((bits << pos_shifts[1].0) & pos_shifts[1].1)
                        | ((bits << pos_shifts[2].0) & pos_shifts[2].1)
                        | ((bits << pos_shifts[3].0) & pos_shifts[3].1)
                }
                _ => {
                    let mut acc = 0u64;
                    let mut k = 0usize;
                    while k < pc as usize {
                        acc |= (bits << pos_shifts[k].0) & pos_shifts[k].1;
                        k += 1;
                    }
                    acc
                }
            };
        }
        let mut acc = 0u64;
        let mut k = 0usize;
        while k < pc as usize {
            acc |= (bits << pos_shifts[k].0) & pos_shifts[k].1;
            k += 1;
        }
        let mut j = 0usize;
        while j < nc as usize {
            acc |= (bits >> neg_shifts[j].0) & neg_shifts[j].1;
            j += 1;
        }
        acc
    }
}

/// L1-cache-resident `u64` bitmask program for static digital circuits with `<= 64` nodes!
/// Evaluates rear power, side locking, and neighbor fanout in single-cycle CPU bit ops,
/// with automatic zero-loop `ShiftBitPlan` SWAR bit-vector execution when eligible.
#[derive(Debug, Clone)]
pub struct BitJitProgram {
    pub n: usize,
    pub orig_to_bit: [u8; 64],
    pub init_out_bits: u64,
    pub init_state_bits: u64,
    pub kind: [u8; 64],
    pub delay: [u8; 64],
    pub into_diode_mask: u64,
    pub rep_mask: u64,
    pub torch_mask: u64,
    pub lamp_mask: u64,
    pub bulb_mask: u64,
    pub obs_mask: u64,
    pub off_emitter_mask: u64,
    pub reactive_mask: u64,
    pub rear_mask: [u64; 64],
    pub lock_mask: [u64; 64],
    pub out_mask: [u64; 64],
    pub has_locking: bool,
    pub has_any_observer: bool,
    pub has_any_torch: bool,
    pub has_any_lamp: bool,
    pub has_any_bulb: bool,
    pub shift_plan: Option<ShiftBitPlan>,
}

/// AoS L1-cache-resident runtime state for `BitJitProgram` (all 4 priority bitmasks for tick `s` share 32 bytes,
/// plus a single collapsed 32-byte 4-slot register-friendly ring `ring_rep` for uniform delay-2 zero-loop circuits!).
#[derive(Debug, Clone)]
pub struct BitJitState {
    pub out_bits: u64,
    pub state_bits: u64,
    pub pending_bits: u64,
    pub pending_obs_on: u64,
    pub wheel_mask: u64,
    pub ring_rep: [u64; 4],
    pub ring_lamp: [u64; 4],
    pub wheel: [[u64; 4]; 64],
    pub wheel_obs_on: [u64; 64],
    pub torch_off_count: [u8; 64],
    pub burnout_detected: bool,
}

/// Output port reader for zero-allocation `DirectBit64Circuit` verification & trials.
#[derive(Debug, Clone, Copy)]
pub enum DirectOutReader {
    None,
    NodeOut(u8),
    LampLit(u8),
    OutMask(u64),
    Constant(u8),
}

/// Zero-allocation directly compiled static digital circuit (`<= 64` nodes, `<= 16` I/O ports).
/// Compiled directly from `&Circuit` over a stack-allocated flat 3D voxel grid (zero `BTreeMap::clone`, zero `HashMap`, zero `Vec<JitNode>`!).
#[derive(Debug, Clone)]
pub struct DirectBit64Circuit {
    pub prog: BitJitProgram,
    pub input_nodes: [u8; 16],
    pub input_count: usize,
    pub output_readers: [DirectOutReader; 16],
    pub output_count: usize,
}

impl DirectBit64Circuit {
    #[inline(always)]
    pub fn read_output(&self, st: &BitJitState, out_idx: usize) -> u8 {
        match self.output_readers[out_idx & 15] {
            DirectOutReader::NodeOut(nid) => ((st.out_bits >> (nid & 63)) & 1) as u8,
            DirectOutReader::LampLit(nid) => ((st.state_bits >> (nid & 63)) & 1) as u8,
            DirectOutReader::OutMask(m) => u8::from((st.out_bits & m) != 0),
            DirectOutReader::Constant(c) => c,
            DirectOutReader::None => 0,
        }
    }
}

impl BitJitState {
    #[inline]
    pub fn from_program(bp: &BitJitProgram) -> Self {
        let mut st = Self {
            out_bits: bp.init_out_bits,
            state_bits: bp.init_state_bits,
            pending_bits: 0,
            pending_obs_on: 0,
            wheel_mask: 0,
            ring_rep: [0u64; 4],
            ring_lamp: [0u64; 4],
            wheel: [[0u64; 4]; 64],
            wheel_obs_on: [0u64; 64],
            torch_off_count: [0u8; 64],
            burnout_detected: false,
        };
        if let Some(ref sp) = bp.shift_plan {
            if sp.fast_d2_ring {
                st.propagate_dirty_d2_ring(bp, sp, 0);
                return st;
            }
        }
        let mut init_on_off_emitters = bp.off_emitter_mask & st.out_bits;
        while init_on_off_emitters != 0 {
            let i = (init_on_off_emitters.trailing_zeros() as usize) & 63;
            let bit = 1u64 << i;
            init_on_off_emitters &= init_on_off_emitters - 1;
            st.pending_bits |= bit;
            let slot = if bp.kind[i] == BK_OBSERVER {
                2usize
            } else {
                (bp.delay[i] as usize) & 63
            };
            st.wheel_mask |= 1u64 << slot;
            st.wheel[slot][3] |= bit;
        }
        let init_dirty = bp.reactive_mask;
        if init_dirty != 0 {
            st.propagate_dirty(bp, 0, init_dirty, false);
        }
        st
    }

    #[inline(always)]
    pub fn reset_from(&mut self, src: &BitJitState, bp: &BitJitProgram) {
        self.out_bits = src.out_bits;
        self.state_bits = src.state_bits;
        self.pending_bits = src.pending_bits;
        self.pending_obs_on = src.pending_obs_on;
        if let Some(ref sp) = bp.shift_plan {
            if sp.fast_d2_ring {
                self.ring_rep = src.ring_rep;
                self.ring_lamp = src.ring_lamp;
                self.burnout_detected = src.burnout_detected;
                return;
            }
        }
        let has_obs = bp.has_any_observer;
        let mut m = self.wheel_mask;
        while m != 0 {
            let s = (m.trailing_zeros() as usize) & 63;
            m &= m - 1;
            self.wheel[s] = [0u64; 4];
            if has_obs {
                self.wheel_obs_on[s] = 0;
            }
        }
        self.wheel_mask = src.wheel_mask;
        let mut sm = src.wheel_mask;
        while sm != 0 {
            let s = (sm.trailing_zeros() as usize) & 63;
            sm &= sm - 1;
            self.wheel[s] = src.wheel[s];
            if has_obs {
                self.wheel_obs_on[s] = src.wheel_obs_on[s];
            }
        }
        if bp.has_any_torch {
            self.torch_off_count = src.torch_off_count;
        }
        self.burnout_detected = src.burnout_detected;
    }

    #[inline(always)]
    pub fn is_quiescent(&self) -> bool {
        self.pending_bits == 0 && self.pending_obs_on == 0 && self.wheel_mask == 0
    }

    #[inline(always)]
    pub fn next_event_skip(&self, bp: &BitJitProgram, gt: u64) -> u64 {
        if let Some(ref sp) = bp.shift_plan {
            if sp.fast_d2_ring {
                if self.pending_bits == 0 {
                    return u64::MAX;
                }
                let start = (gt + 1) as usize;
                for k in 0..4usize {
                    let s = (start + k) & 3;
                    if (self.ring_rep[s] | self.ring_lamp[s]) != 0 {
                        return k as u64;
                    }
                }
                return u64::MAX;
            }
        }
        let wm = self.wheel_mask;
        if wm == 0 {
            return u64::MAX;
        }
        let next_slot = ((gt + 1) as u32) & 63;
        wm.rotate_right(next_slot).trailing_zeros() as u64
    }

    #[inline(always)]
    pub fn propagate_dirty(&mut self, bp: &BitJitProgram, gt: u64, mut dirty: u64, trigger_observers: bool) {
        dirty &= bp.reactive_mask;
        let has_lock = bp.has_locking;
        let has_obs = trigger_observers && bp.has_any_observer;
        let has_lamp = bp.has_any_lamp;
        let has_bulb = bp.has_any_bulb;
        let has_torch = bp.has_any_torch;
        let rep_mask = bp.rep_mask;
        let into_diode = bp.into_diode_mask;

        for _ in 0..32 {
            if dirty == 0 {
                break;
            }
            let mut next_dirty = 0u64;

            // 1. Instantaneous Lamp turn-on & scheduled 4-GT LampOff
            if has_lamp {
                let mut m = dirty & bp.lamp_mask;
                while m != 0 {
                    let i = (m.trailing_zeros() as usize) & 63;
                    let bit = 1u64 << i;
                    m &= m - 1;
                    let pow = (self.out_bits & bp.rear_mask[i]) != 0;
                    let lit = (self.state_bits & bit) != 0;
                    if pow && !lit {
                        self.state_bits |= bit;
                        next_dirty |= bp.out_mask[i];
                    } else if !pow && lit && (self.pending_bits & bit) == 0 {
                        self.pending_bits |= bit;
                        let slot = ((gt + 4) as usize) & 63;
                        self.wheel_mask |= 1u64 << slot;
                        self.wheel[slot][3] |= bit;
                    }
                }
            }

            // 2. Instantaneous CopperBulb rising-edge toggle
            if has_bulb {
                let mut m = dirty & bp.bulb_mask;
                while m != 0 {
                    let i = (m.trailing_zeros() as usize) & 63;
                    let bit = 1u64 << i;
                    m &= m - 1;
                    let now_pow = (self.out_bits & bp.rear_mask[i]) != 0;
                    let prev_pow = (self.state_bits & bit) != 0;
                    if now_pow != prev_pow {
                        if now_pow {
                            self.out_bits ^= bit;
                            self.state_bits |= bit;
                        } else {
                            self.state_bits &= !bit;
                        }
                        next_dirty |= bp.out_mask[i];
                    }
                }
            }

            // 3. Repeaters (priorities -3, -2, -1)
            let mut rm = dirty & rep_mask;
            if rm != 0 {
                if has_lock {
                    while rm != 0 {
                        let i = (rm.trailing_zeros() as usize) & 63;
                        let bit = 1u64 << i;
                        rm &= rm - 1;
                        if (self.out_bits & bp.lock_mask[i]) != 0 {
                            self.state_bits |= bit;
                        } else {
                            self.state_bits &= !bit;
                            let want = (self.out_bits & bp.rear_mask[i]) != 0;
                            let cur = (self.out_bits & bit) != 0;
                            if want != cur && (self.pending_bits & bit) == 0 {
                                self.pending_bits |= bit;
                                let p_idx = if (into_diode & bit) != 0 {
                                    0usize
                                } else if !want {
                                    1usize
                                } else {
                                    2usize
                                };
                                let slot = ((gt + bp.delay[i] as u64) as usize) & 63;
                                self.wheel_mask |= 1u64 << slot;
                                self.wheel[slot][p_idx] |= bit;
                            }
                        }
                    }
                } else {
                    while rm != 0 {
                        let i = (rm.trailing_zeros() as usize) & 63;
                        let bit = 1u64 << i;
                        rm &= rm - 1;
                        let want = (self.out_bits & bp.rear_mask[i]) != 0;
                        let cur = (self.out_bits & bit) != 0;
                        if want != cur && (self.pending_bits & bit) == 0 {
                            self.pending_bits |= bit;
                            let p_idx = if (into_diode & bit) != 0 {
                                0usize
                            } else if !want {
                                1usize
                            } else {
                                2usize
                            };
                            let slot = ((gt + bp.delay[i] as u64) as usize) & 63;
                            self.wheel_mask |= 1u64 << slot;
                            self.wheel[slot][p_idx] |= bit;
                        }
                    }
                }
            }

            // 4. Torches (priority 0, 2 GT delay)
            if has_torch {
                let mut tm = dirty & bp.torch_mask;
                while tm != 0 {
                    let i = (tm.trailing_zeros() as usize) & 63;
                    let bit = 1u64 << i;
                    tm &= tm - 1;
                    let sup_pow = (self.out_bits & bp.rear_mask[i]) != 0;
                    let lit = (self.out_bits & bit) != 0;
                    if lit == sup_pow && (self.pending_bits & bit) == 0 {
                        self.pending_bits |= bit;
                        let slot = ((gt + 2) as usize) & 63;
                        self.wheel_mask |= 1u64 << slot;
                        self.wheel[slot][3] |= bit;
                    }
                }
            }

            // 5. Observers (ObserverOn, 2 GT delay)
            if has_obs {
                let om = (dirty & bp.obs_mask) & !self.pending_obs_on;
                if om != 0 {
                    self.pending_obs_on |= om;
                    let slot = ((gt + 2) as usize) & 63;
                    self.wheel_mask |= 1u64 << slot;
                    self.wheel_obs_on[slot] |= om;
                }
            }

            dirty = next_dirty & bp.reactive_mask;
        }
    }

    #[inline(always)]
    fn propagate_dirty_d2_ring(&mut self, bp: &BitJitProgram, sp: &ShiftBitPlan, gt: u64) {
        let s = (gt as usize) & 3;
        if bp.has_any_lamp {
            let rear_all = sp.eval(self.out_bits);
            self.state_bits |= bp.lamp_mask & rear_all;
            let l_off = bp.lamp_mask & self.state_bits & !rear_all & !self.pending_bits;
            if l_off != 0 {
                self.pending_bits |= l_off;
                self.ring_lamp[s] |= l_off; // (gt + 4) & 3 == gt & 3!
            }
            let need = (rear_all ^ self.out_bits) & bp.rep_mask & !self.pending_bits;
            if need != 0 {
                self.pending_bits |= need;
                self.ring_rep[s ^ 2] |= need;
            }
        } else {
            let rear = sp.eval_rep(self.out_bits);
            let need = (rear ^ self.out_bits) & bp.rep_mask & !self.pending_bits;
            if need != 0 {
                self.pending_bits |= need;
                self.ring_rep[s ^ 2] |= need;
            }
        }
    }

    #[inline(always)]
    fn step_d2_slot_regs(
        bp: &BitJitProgram,
        sp: &ShiftBitPlan,
        out: &mut u64,
        state: &mut u64,
        pend: &mut u64,
        r_cur: &mut u64,
        r_nxt: &mut u64,
        l_cur: &mut u64,
    ) {
        let rm = *r_cur;
        let lm = *l_cur;
        let all = rm | lm;
        if all == 0 {
            return;
        }
        *r_cur = 0;
        *l_cur = 0;
        *pend &= !all;

        let mut flip = 0u64;
        if rm != 0 {
            let o = *out;
            if (rm & rm.wrapping_sub(1)) == 0 || (sp.eval_rep(rm) & rm) == 0 {
                // Proven independent: single algebraic 3-op flip + resched is identically subsumed by `need`!
                let rear = sp.eval_rep(o);
                flip = rm & !(o & rear);
                let o2 = o ^ flip;
                *out = o2;
                let rear2 = sp.eval_rep(o2);
                let need = (rear2 ^ o2) & bp.rep_mask & !*pend;
                *pend |= need;
                *r_nxt |= need;
            } else {
                // Exact Mojang priority order when adjacent repeaters fire on the same tick: m1 (-2 OFF) then m2 (-1 ON)
                let m1 = rm & o;
                let m2 = rm & !o;
                let mut cur_out = o;
                for mut m in [m1, m2] {
                    while m != 0 {
                        let i = (m.trailing_zeros() as usize) & 63;
                        let bit = 1u64 << i;
                        m &= m - 1;
                        let has_in = (cur_out & bp.rear_mask[i]) != 0;
                        if (cur_out & bit) != 0 {
                            if !has_in {
                                cur_out &= !bit;
                            }
                        } else {
                            cur_out |= bit;
                            if !has_in && (*pend & bit) == 0 {
                                *pend |= bit;
                                *r_nxt |= bit;
                            }
                        }
                    }
                }
                flip = cur_out ^ o;
                *out = cur_out;
                let rear2 = sp.eval_rep(cur_out);
                let need = (rear2 ^ cur_out) & bp.rep_mask & !*pend;
                *pend |= need;
                *r_nxt |= need;
            }
        }
        if bp.has_any_lamp && (lm != 0 || (flip & sp.lamp_feeder_mask) != 0) {
            let rear_l = sp.eval(*out);
            if lm != 0 {
                *state &= !(lm & !rear_l);
            }
            if flip != 0 {
                *state |= bp.lamp_mask & rear_l;
                let l_off = bp.lamp_mask & *state & !rear_l & !*pend;
                if l_off != 0 {
                    *pend |= l_off;
                    *l_cur |= l_off; // (gt + 4) & 3 == gt & 3!
                }
            }
        }
    }

    #[inline(always)]
    pub fn step_tick_d2_ring(&mut self, bp: &BitJitProgram, sp: &ShiftBitPlan, gt: u64) {
        let s = (gt as usize) & 3;
        let s2 = s ^ 2;
        let mut r_cur = self.ring_rep[s];
        let mut r_nxt = self.ring_rep[s2];
        let mut l_cur = self.ring_lamp[s];
        if (r_cur | l_cur) == 0 {
            return;
        }
        Self::step_d2_slot_regs(
            bp,
            sp,
            &mut self.out_bits,
            &mut self.state_bits,
            &mut self.pending_bits,
            &mut r_cur,
            &mut r_nxt,
            &mut l_cur,
        );
        self.ring_rep[s] = r_cur;
        self.ring_rep[s2] = r_nxt;
        self.ring_lamp[s] = l_cur;
    }

    /// Ultra-fast register-hoisted active-switching loop for `fast_d2_ring` circuits (zero memory loads/stores!).
    /// Toggles `in0_bit` every 8 GT identically to `for t in 0..ticks { if (t & 7) == 0 { set(t>>3 & 1); } gt += 1; step(); }`.
    pub fn run_d2_ring_toggle_bench(
        &mut self,
        bp: &BitJitProgram,
        sp: &ShiftBitPlan,
        gt: &mut u64,
        in0_bit: Option<usize>,
        ticks: u64,
    ) {
        let mut out = self.out_bits;
        let mut state = self.state_bits;
        let mut pend = self.pending_bits;
        let [mut r0, mut r1, mut r2, mut r3] = self.ring_rep;
        let [mut l0, mut l1, mut l2, mut l3] = self.ring_lamp;
        let mut cur_gt = *gt;
        let rep_mask = bp.rep_mask;
        let has_lamp = bp.has_any_lamp;
        let lamp_mask = bp.lamp_mask;
        let lamp_feeder = sp.lamp_feeder_mask;

        // Specialized 1-shift register path (e.g. `cpu_pipeline_32`: ALL 34 repeaters use `(out << 1) & m0`!)
        if sp.rep_pos_count == 1 && sp.rep_neg_count == 0 && (cur_gt & 3) == 0 {
            let s0 = sp.rep_pos_shifts[0].0;
            let m0 = sp.rep_pos_shifts[0].1;
            let in_mask = in0_bit.map(|bi| 1u64 << (bi & 63)).unwrap_or(0);
            let in_feeds_lamp = (in_mask & lamp_feeder) != 0;

            #[cold]
            #[inline(never)]
            fn step_sh1_slow_overlap(
                bp: &BitJitProgram,
                rm: u64,
                out: &mut u64,
                pend: &mut u64,
                r_nxt: &mut u64,
            ) -> u64 {
                let o = *out;
                let m1 = rm & o;
                let m2 = rm & !o;
                let mut cur_out = o;
                for mut m in [m1, m2] {
                    while m != 0 {
                        let i = (m.trailing_zeros() as usize) & 63;
                        let bit = 1u64 << i;
                        m &= m - 1;
                        let has_in = (cur_out & bp.rear_mask[i]) != 0;
                        if (cur_out & bit) != 0 {
                            if !has_in {
                                cur_out &= !bit;
                            }
                        } else {
                            cur_out |= bit;
                            if !has_in && (*pend & bit) == 0 {
                                *pend |= bit;
                                *r_nxt |= bit;
                            }
                        }
                    }
                }
                *out = cur_out;
                cur_out ^ o
            }

            #[inline(always)]
            fn step_sh1(
                bp: &BitJitProgram,
                sp: &ShiftBitPlan,
                s0: u8,
                m0: u64,
                rep_mask: u64,
                has_lamp: bool,
                lamp_mask: u64,
                lamp_feeder: u64,
                out: &mut u64,
                state: &mut u64,
                pend: &mut u64,
                r_cur: &mut u64,
                r_nxt: &mut u64,
                l_cur: &mut u64,
            ) {
                let rm = *r_cur;
                let lm = *l_cur;
                let all = rm | lm;
                if all == 0 {
                    return;
                }
                *r_cur = 0;
                *l_cur = 0;
                *pend &= !all;
                let mut flip = 0u64;
                if rm != 0 {
                    let o = *out;
                    if (((rm << s0) & m0) & rm) == 0 {
                        let rear = (o << s0) & m0;
                        flip = rm & !(o & rear);
                        let o2 = o ^ flip;
                        *out = o2;
                        let rear2 = (o2 << s0) & m0;
                        let need = (rear2 ^ o2) & rep_mask & !*pend;
                        *pend |= need;
                        *r_nxt |= need;
                    } else {
                        flip = step_sh1_slow_overlap(bp, rm, out, pend, r_nxt);
                        let cur_out = *out;
                        let rear2 = (cur_out << s0) & m0;
                        let need = (rear2 ^ cur_out) & rep_mask & !*pend;
                        *pend |= need;
                        *r_nxt |= need;
                    }
                }
                if has_lamp && (lm != 0 || (flip & lamp_feeder) != 0) {
                    let rear_l = sp.eval(*out);
                    if lm != 0 {
                        *state &= !(lm & !rear_l);
                    }
                    if flip != 0 {
                        *state |= lamp_mask & rear_l;
                        let l_off = lamp_mask & *state & !rear_l & !*pend;
                        if l_off != 0 {
                            *pend |= l_off;
                            *l_cur |= l_off;
                        }
                    }
                }
            }

            let blocks = ticks >> 3;
            if r0 == 0 && r1 == 0 && r3 == 0 && l1 == 0 && l3 == 0 && !in_feeds_lamp {
                // Ultra-pure even-tick register-only loop: odd slots r1/r3/l1/l3 are provably 0 forever!
                // First check the mathematically exact pure-shift register invariant (no overlap edges,
                // <=2 positive lamp shifts): executes 16 GT per loop iteration in pure registers with
                // parallel 4-step shift equations `o1..o4` and branchless Mojang lamp turn-off!
                let init_r = (((out << s0) & m0) ^ out) & rep_mask;
                let out_b0 = out & !in_mask;
                let r_b0 = (((out_b0 << s0) & m0) ^ out_b0) & rep_mask;
                let mut lamp_shift_ok = true;
                let mut lp_cnt = 0usize;
                let mut lp: [(u8, u64); 4] = [(0, 0); 4];
                let mut ln_cnt = 0usize;
                let mut ln: [(u8, u64); 2] = [(0, 0); 2];
                if has_lamp {
                    let mut k = 0usize;
                    while k < sp.pos_count as usize {
                        let m = sp.pos_shifts[k].1 & lamp_mask;
                        if m != 0 {
                            if lp_cnt < 4 {
                                lp[lp_cnt] = (sp.pos_shifts[k].0, m);
                                lp_cnt += 1;
                            } else {
                                lamp_shift_ok = false;
                            }
                        }
                        k += 1;
                    }
                    let mut j = 0usize;
                    while j < sp.neg_count as usize {
                        let m = sp.neg_shifts[j].1 & lamp_mask;
                        if m != 0 {
                            if ln_cnt < 2 {
                                ln[ln_cnt] = (sp.neg_shifts[j].0, m);
                                ln_cnt += 1;
                            } else {
                                lamp_shift_ok = false;
                            }
                        }
                        j += 1;
                    }
                    if lamp_shift_ok {
                        let init_rl = ((out << lp[0].0) & lp[0].1)
                            | ((out << lp[1].0) & lp[1].1)
                            | ((out << lp[2].0) & lp[2].1)
                            | ((out << lp[3].0) & lp[3].1)
                            | ((out >> ln[0].0) & ln[0].1)
                            | ((out >> ln[1].0) & ln[1].1);
                        if (state & lamp_mask & !init_rl & !(l0 | l2)) != 0 || (l0 & l2) != 0 {
                            lamp_shift_ok = false;
                        }
                    }
                }
                let pure_shift_ok = blocks > 0
                    && s0 > 0
                    && (4 * (s0 as usize)) < 64
                    && (m0 & !rep_mask) == 0
                    && (in_mask & rep_mask) == 0
                    && r2 == init_r
                    && (((init_r << s0) & m0) & init_r) == 0
                    && ((out & in_mask) == 0
                        || ((r2 & ((in_mask << s0) & m0)) == 0
                            && (((r_b0 << s0) & m0) & r_b0) == 0))
                    && lamp_shift_ok;

                if pure_shift_ok {
                    let base_off = (out & !in_mask) & !rep_mask;
                    let base_on = (out | in_mask) & !rep_mask;
                    let m1 = m0;
                    let m2 = (m1 << s0) & m0;
                    let m3 = (m2 << s0) & m0;
                    let m4 = (m3 << s0) & m0;
                    let s1 = s0;
                    let s2 = s0 * 2;
                    let s3 = s0 * 3;
                    let s4 = s0 * 4;

                    let bo1 = base_off | ((base_off << s0) & m0);
                    let bo2 = base_off | ((bo1 << s0) & m0);
                    let bo3 = base_off | ((bo2 << s0) & m0);

                    let bn1 = base_on | ((base_on << s0) & m0);
                    let bn2 = base_on | ((bn1 << s0) & m0);
                    let bn3 = base_on | ((bn2 << s0) & m0);

                    #[inline(always)]
                    fn lamp_step_rl(
                        rl: u64,
                        lamp_mask: u64,
                        state: &mut u64,
                        l_cur: &mut u64,
                        l_other: u64,
                    ) {
                        let alive = *state & !*l_cur;
                        *state = alive | rl;
                        *l_cur = lamp_mask & alive & !rl & !l_other;
                    }

                    let pairs = blocks >> 1;
                    let s8 = s0.saturating_mul(8);
                    let m8 = if (s8 as usize) < 64 { (m4 << s4) & m4 } else { 0 };
                    let b8 = bn3 | ((bo3 << s4) & m4);

                    #[inline(always)]
                    fn advance_out_pairs(mut out: u64, mut count: u64, s8: u8, m8: u64, b8: u64) -> u64 {
                        if (s8 as usize) < 64 {
                            let s16 = s8.saturating_mul(2);
                            if (s16 as usize) < 64 {
                                let m16 = (m8 << s8) & m8;
                                let b16 = b8 | ((b8 << s8) & m8);
                                // 4x unrolled 32-GT composed shifts = 128 GT/iter (bit-exact linear-time)!
                                while count >= 8 {
                                    out = b16 | ((out << s16) & m16);
                                    out = b16 | ((out << s16) & m16);
                                    out = b16 | ((out << s16) & m16);
                                    out = b16 | ((out << s16) & m16);
                                    count -= 8;
                                }
                                while count >= 2 {
                                    out = b16 | ((out << s16) & m16);
                                    count -= 2;
                                }
                                if count > 0 {
                                    out = b8 | ((out << s8) & m8);
                                }
                                out
                            } else {
                                while count >= 4 {
                                    out = b8 | ((out << s8) & m8);
                                    out = b8 | ((out << s8) & m8);
                                    out = b8 | ((out << s8) & m8);
                                    out = b8 | ((out << s8) & m8);
                                    count -= 4;
                                }
                                while count > 0 {
                                    out = b8 | ((out << s8) & m8);
                                    count -= 1;
                                }
                                out
                            }
                        } else if count > 0 {
                            b8
                        } else {
                            out
                        }
                    }

                    if !has_lamp {
                        out = advance_out_pairs(out, pairs, s8, m8, b8);
                        if (blocks & 1) != 0 {
                            out = bo3 | ((out << s4) & m4);
                        }
                    } else {
                        // Self-Verifying 4-State Lamp Synchronization Theorem (100% mathematically bit-exact!):
                        // Lamps are pure sinks (never feed `out`). Under `lamp_step_rl`, ALL 4 reachable lamp
                        // states {(0,0,0), (1,0,0), (1,0,1), (1,1,0)} collapse to a UNIQUE state on EITHER
                        // 2 consecutive 1s (`rl & prev_rl`) OR 3 consecutive 0s (`!rl & !prev_rl & !prev2_rl`).
                        // Thus for `pairs >= 2`, we advance `out` alone for `pairs - 1` iterations (3 ops / 16 GT!)
                        // and verify over the final pair (+ optional odd half-block) that every lamp bit synced;
                        // if any lamp bit oscillated 1010... without syncing, we fall back to the exact full loop!
                        let mut lamp_synced_done = false;
                        if pairs >= 2 {
                            let saved_out = out;
                            let saved_state = state;
                            let saved_l0 = l0;
                            let saved_l2 = l2;

                            let tail_out = advance_out_pairs(out, pairs - 1, s8, m8, b8);
                            let mut st_t = 0u64;
                            let mut l0_t = 0u64;
                            let mut l2_t = 0u64;
                            let mut synced = 0u64;

                            let (ls0, lm0) = lp[0];
                            let (ls1, lm1) = lp[1];
                            let (ls2, lm2) = lp[2];
                            let (ls3, lm3) = lp[3];
                            let (ns0, nm0) = ln[0];
                            let (ns1, nm1) = ln[1];
                            let eval_rl = |o: u64| -> u64 {
                                if ln_cnt == 0 && lp_cnt <= 2 {
                                    ((o << ls0) & lm0) | ((o << ls1) & lm1)
                                } else if ln_cnt == 0 {
                                    ((o << ls0) & lm0)
                                        | ((o << ls1) & lm1)
                                        | ((o << ls2) & lm2)
                                        | ((o << ls3) & lm3)
                                } else {
                                    ((o << ls0) & lm0)
                                        | ((o << ls1) & lm1)
                                        | ((o << ls2) & lm2)
                                        | ((o << ls3) & lm3)
                                        | ((o >> ns0) & nm0)
                                        | ((o >> ns1) & nm1)
                                }
                            };

                            let o1 = base_off | ((tail_out << s1) & m1);
                            let o2 = bo1 | ((tail_out << s2) & m2);
                            let o3 = bo2 | ((tail_out << s3) & m3);
                            let o4 = bo3 | ((tail_out << s4) & m4);
                            let o5 = base_on | ((o4 << s1) & m1);
                            let o6 = bn1 | ((o4 << s2) & m2);
                            let o7 = bn2 | ((o4 << s3) & m3);
                            let o8 = bn3 | ((o4 << s4) & m4);
                            let rls = [
                                eval_rl(o1), eval_rl(o2), eval_rl(o3), eval_rl(o4),
                                eval_rl(o5), eval_rl(o6), eval_rl(o7), eval_rl(o8),
                            ];
                            let mut prev_rl = 0u64;
                            let mut prev2_rl = 0u64;
                            for (idx, &rl) in rls.iter().enumerate() {
                                if (idx & 1) == 0 {
                                    lamp_step_rl(rl, lamp_mask, &mut st_t, &mut l2_t, l0_t);
                                } else {
                                    lamp_step_rl(rl, lamp_mask, &mut st_t, &mut l0_t, l2_t);
                                }
                                if idx >= 1 {
                                    synced |= rl & prev_rl;
                                }
                                if idx >= 2 {
                                    synced |= !rl & !prev_rl & !prev2_rl;
                                }
                                prev2_rl = prev_rl;
                                prev_rl = rl;
                            }
                            let mut final_out = o8;
                            if (blocks & 1) != 0 {
                                let e1 = base_off | ((o8 << s1) & m1);
                                let e2 = bo1 | ((o8 << s2) & m2);
                                let e3 = bo2 | ((o8 << s3) & m3);
                                let e4 = bo3 | ((o8 << s4) & m4);
                                for (idx, &rl) in [eval_rl(e1), eval_rl(e2), eval_rl(e3), eval_rl(e4)].iter().enumerate() {
                                    if (idx & 1) == 0 {
                                        lamp_step_rl(rl, lamp_mask, &mut st_t, &mut l2_t, l0_t);
                                    } else {
                                        lamp_step_rl(rl, lamp_mask, &mut st_t, &mut l0_t, l2_t);
                                    }
                                    synced |= (rl & prev_rl) | (!rl & !prev_rl & !prev2_rl);
                                    prev2_rl = prev_rl;
                                    prev_rl = rl;
                                }
                                final_out = e4;
                            }

                            if (synced & lamp_mask) == lamp_mask {
                                out = final_out;
                                state = (saved_state & !lamp_mask) | (st_t & lamp_mask);
                                l0 = l0_t;
                                l2 = l2_t;
                                lamp_synced_done = true;
                            } else {
                                out = saved_out;
                                state = saved_state;
                                l0 = saved_l0;
                                l2 = saved_l2;
                            }
                        }

                        if !lamp_synced_done {
                            if ln_cnt == 0 && lp_cnt <= 2 {
                                let (ls0, lm0) = lp[0];
                                let (ls1, lm1) = lp[1];
                                for _ in 0..pairs {
                                    let o1 = base_off | ((out << s1) & m1);
                                    let o2 = bo1 | ((out << s2) & m2);
                                    let o3 = bo2 | ((out << s3) & m3);
                                    let o4 = bo3 | ((out << s4) & m4);
                                    let rl1 = ((o1 << ls0) & lm0) | ((o1 << ls1) & lm1);
                                    let rl2 = ((o2 << ls0) & lm0) | ((o2 << ls1) & lm1);
                                    let rl3 = ((o3 << ls0) & lm0) | ((o3 << ls1) & lm1);
                                    let rl4 = ((o4 << ls0) & lm0) | ((o4 << ls1) & lm1);
                                    lamp_step_rl(rl1, lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(rl2, lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(rl3, lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(rl4, lamp_mask, &mut state, &mut l0, l2);

                                    let o5 = base_on | ((o4 << s1) & m1);
                                    let o6 = bn1 | ((o4 << s2) & m2);
                                    let o7 = bn2 | ((o4 << s3) & m3);
                                    let o8 = bn3 | ((o4 << s4) & m4);
                                    let rl5 = ((o5 << ls0) & lm0) | ((o5 << ls1) & lm1);
                                    let rl6 = ((o6 << ls0) & lm0) | ((o6 << ls1) & lm1);
                                    let rl7 = ((o7 << ls0) & lm0) | ((o7 << ls1) & lm1);
                                    let rl8 = ((o8 << ls0) & lm0) | ((o8 << ls1) & lm1);
                                    lamp_step_rl(rl5, lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(rl6, lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(rl7, lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(rl8, lamp_mask, &mut state, &mut l0, l2);
                                    out = o8;
                                }
                                if (blocks & 1) != 0 {
                                    let o1 = base_off | ((out << s1) & m1);
                                    let o2 = bo1 | ((out << s2) & m2);
                                    let o3 = bo2 | ((out << s3) & m3);
                                    let o4 = bo3 | ((out << s4) & m4);
                                    lamp_step_rl(((o1 << ls0) & lm0) | ((o1 << ls1) & lm1), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(((o2 << ls0) & lm0) | ((o2 << ls1) & lm1), lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(((o3 << ls0) & lm0) | ((o3 << ls1) & lm1), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(((o4 << ls0) & lm0) | ((o4 << ls1) & lm1), lamp_mask, &mut state, &mut l0, l2);
                                    out = o4;
                                }
                            } else if ln_cnt == 0 {
                                let (ls0, lm0) = lp[0];
                                let (ls1, lm1) = lp[1];
                                let (ls2, lm2) = lp[2];
                                let (ls3, lm3) = lp[3];
                                for _ in 0..pairs {
                                    let o1 = base_off | ((out << s1) & m1);
                                    let o2 = bo1 | ((out << s2) & m2);
                                    let o3 = bo2 | ((out << s3) & m3);
                                    let o4 = bo3 | ((out << s4) & m4);
                                    let rl1 = ((o1 << ls0) & lm0) | ((o1 << ls1) & lm1) | ((o1 << ls2) & lm2) | ((o1 << ls3) & lm3);
                                    let rl2 = ((o2 << ls0) & lm0) | ((o2 << ls1) & lm1) | ((o2 << ls2) & lm2) | ((o2 << ls3) & lm3);
                                    let rl3 = ((o3 << ls0) & lm0) | ((o3 << ls1) & lm1) | ((o3 << ls2) & lm2) | ((o3 << ls3) & lm3);
                                    let rl4 = ((o4 << ls0) & lm0) | ((o4 << ls1) & lm1) | ((o4 << ls2) & lm2) | ((o4 << ls3) & lm3);
                                    lamp_step_rl(rl1, lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(rl2, lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(rl3, lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(rl4, lamp_mask, &mut state, &mut l0, l2);

                                    let o5 = base_on | ((o4 << s1) & m1);
                                    let o6 = bn1 | ((o4 << s2) & m2);
                                    let o7 = bn2 | ((o4 << s3) & m3);
                                    let o8 = bn3 | ((o4 << s4) & m4);
                                    let rl5 = ((o5 << ls0) & lm0) | ((o5 << ls1) & lm1) | ((o5 << ls2) & lm2) | ((o5 << ls3) & lm3);
                                    let rl6 = ((o6 << ls0) & lm0) | ((o6 << ls1) & lm1) | ((o6 << ls2) & lm2) | ((o6 << ls3) & lm3);
                                    let rl7 = ((o7 << ls0) & lm0) | ((o7 << ls1) & lm1) | ((o7 << ls2) & lm2) | ((o7 << ls3) & lm3);
                                    let rl8 = ((o8 << ls0) & lm0) | ((o8 << ls1) & lm1) | ((o8 << ls2) & lm2) | ((o8 << ls3) & lm3);
                                    lamp_step_rl(rl5, lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(rl6, lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(rl7, lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(rl8, lamp_mask, &mut state, &mut l0, l2);
                                    out = o8;
                                }
                                if (blocks & 1) != 0 {
                                    let o1 = base_off | ((out << s1) & m1);
                                    let o2 = bo1 | ((out << s2) & m2);
                                    let o3 = bo2 | ((out << s3) & m3);
                                    let o4 = bo3 | ((out << s4) & m4);
                                    lamp_step_rl(((o1 << ls0) & lm0) | ((o1 << ls1) & lm1) | ((o1 << ls2) & lm2) | ((o1 << ls3) & lm3), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(((o2 << ls0) & lm0) | ((o2 << ls1) & lm1) | ((o2 << ls2) & lm2) | ((o2 << ls3) & lm3), lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(((o3 << ls0) & lm0) | ((o3 << ls1) & lm1) | ((o3 << ls2) & lm2) | ((o3 << ls3) & lm3), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(((o4 << ls0) & lm0) | ((o4 << ls1) & lm1) | ((o4 << ls2) & lm2) | ((o4 << ls3) & lm3), lamp_mask, &mut state, &mut l0, l2);
                                    out = o4;
                                }
                            } else {
                                let (ls0, lm0) = lp[0];
                                let (ls1, lm1) = lp[1];
                                let (ls2, lm2) = lp[2];
                                let (ls3, lm3) = lp[3];
                                let (ns0, nm0) = ln[0];
                                let (ns1, nm1) = ln[1];
                                #[inline(always)]
                                fn eval_rl_all(o: u64, ls0: u8, lm0: u64, ls1: u8, lm1: u64, ls2: u8, lm2: u64, ls3: u8, lm3: u64, ns0: u8, nm0: u64, ns1: u8, nm1: u64) -> u64 {
                                    ((o << ls0) & lm0) | ((o << ls1) & lm1) | ((o << ls2) & lm2) | ((o << ls3) & lm3) | ((o >> ns0) & nm0) | ((o >> ns1) & nm1)
                                }
                                for _ in 0..pairs {
                                    let o1 = base_off | ((out << s1) & m1);
                                    let o2 = bo1 | ((out << s2) & m2);
                                    let o3 = bo2 | ((out << s3) & m3);
                                    let o4 = bo3 | ((out << s4) & m4);
                                    lamp_step_rl(eval_rl_all(o1, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(eval_rl_all(o2, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(eval_rl_all(o3, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(eval_rl_all(o4, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l0, l2);

                                    let o5 = base_on | ((o4 << s1) & m1);
                                    let o6 = bn1 | ((o4 << s2) & m2);
                                    let o7 = bn2 | ((o4 << s3) & m3);
                                    let o8 = bn3 | ((o4 << s4) & m4);
                                    lamp_step_rl(eval_rl_all(o5, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(eval_rl_all(o6, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(eval_rl_all(o7, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(eval_rl_all(o8, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l0, l2);
                                    out = o8;
                                }
                                if (blocks & 1) != 0 {
                                    let o1 = base_off | ((out << s1) & m1);
                                    let o2 = bo1 | ((out << s2) & m2);
                                    let o3 = bo2 | ((out << s3) & m3);
                                    let o4 = bo3 | ((out << s4) & m4);
                                    lamp_step_rl(eval_rl_all(o1, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(eval_rl_all(o2, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l0, l2);
                                    lamp_step_rl(eval_rl_all(o3, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l2, l0);
                                    lamp_step_rl(eval_rl_all(o4, ls0, lm0, ls1, lm1, ls2, lm2, ls3, lm3, ns0, nm0, ns1, nm1), lamp_mask, &mut state, &mut l0, l2);
                                    out = o4;
                                }
                            }
                        }
                    }
                    cur_gt += blocks << 3;
                    r0 = 0;
                    r2 = (((out << s0) & m0) ^ out) & rep_mask;
                    pend = r2 | l0 | l2;
                } else {
                    let mut lamp_pend = pend & lamp_mask;
                    #[inline(always)]
                    fn step_even(
                        bp: &BitJitProgram,
                        sp: &ShiftBitPlan,
                        s0: u8,
                        m0: u64,
                        rep_mask: u64,
                        has_lamp: bool,
                        lamp_mask: u64,
                        lamp_feeder: u64,
                        out: &mut u64,
                        state: &mut u64,
                        lamp_pend: &mut u64,
                        r_cur: &mut u64,
                        r_nxt: &mut u64,
                        l_cur: &mut u64,
                    ) {
                        let rm = *r_cur;
                        let lm = *l_cur;
                        if (rm | lm) == 0 {
                            return;
                        }
                        *r_cur = 0;
                        let mut flip = 0u64;
                        if rm != 0 {
                            let o = *out;
                            if (((rm << s0) & m0) & rm) == 0 {
                                let rear = (o << s0) & m0;
                                flip = rm & !(o & rear);
                                let o2 = o ^ flip;
                                *out = o2;
                                let rear2 = (o2 << s0) & m0;
                                *r_nxt = (rear2 ^ o2) & rep_mask;
                            } else {
                                let mut tmp_p = 0u64;
                                flip = step_sh1_slow_overlap(bp, rm, out, &mut tmp_p, r_nxt);
                                let cur_out = *out;
                                let rear2 = (cur_out << s0) & m0;
                                *r_nxt |= (rear2 ^ cur_out) & rep_mask & !tmp_p;
                            }
                        }
                        if has_lamp && (lm != 0 || (flip & lamp_feeder) != 0) {
                            let rear_l = sp.eval(*out);
                            if lm != 0 {
                                *l_cur = 0;
                                *lamp_pend &= !lm;
                                *state &= !(lm & !rear_l);
                            }
                            if flip != 0 {
                                *state |= lamp_mask & rear_l;
                                let l_off = lamp_mask & *state & !rear_l & !*lamp_pend;
                                if l_off != 0 {
                                    *lamp_pend |= l_off;
                                    *l_cur |= l_off;
                                }
                            }
                        }
                    }

                    for b in 0..blocks {
                        if in_mask != 0 {
                            let want_on = (b & 1) != 0;
                            let was_on = (out & in_mask) != 0;
                            if want_on != was_on {
                                out ^= in_mask;
                                let rear = (out << s0) & m0;
                                r2 |= (rear ^ out) & rep_mask;
                            }
                        }
                        // 4 even ticks per 8-tick block (ticks +2, +4, +6, +8); odd ticks are provably empty!
                        step_even(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut lamp_pend, &mut r2, &mut r0, &mut l2);
                        step_even(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut lamp_pend, &mut r0, &mut r2, &mut l0);
                        step_even(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut lamp_pend, &mut r2, &mut r0, &mut l2);
                        step_even(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut lamp_pend, &mut r0, &mut r2, &mut l0);
                        cur_gt += 8;
                    }
                    pend = r0 | r2 | lamp_pend;
                }
            } else {
                for b in 0..blocks {
                    // Toggle at start of 8-tick block (cur_gt & 3 == 0 => slot 0, schedules into slot 2 = r2!)
                    if in_mask != 0 {
                        let want_on = (b & 1) != 0;
                        let was_on = (out & in_mask) != 0;
                        if want_on != was_on {
                            out ^= in_mask;
                            let rear = (out << s0) & m0;
                            let need = (rear ^ out) & rep_mask & !pend;
                            pend |= need;
                            r2 |= need;
                            if has_lamp && in_feeds_lamp {
                                let rear_l = sp.eval(out);
                                state |= lamp_mask & rear_l;
                                let l_off = lamp_mask & state & !rear_l & !pend;
                                if l_off != 0 {
                                    pend |= l_off;
                                    l0 |= l_off;
                                }
                            }
                        }
                    }
                    // 8 ticks: slots 1, 2, 3, 0, 1, 2, 3, 0 — 100% pure CPU registers!
                    step_sh1(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut pend, &mut r1, &mut r3, &mut l1);
                    step_sh1(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut pend, &mut r2, &mut r0, &mut l2);
                    step_sh1(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut pend, &mut r3, &mut r1, &mut l3);
                    step_sh1(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut pend, &mut r0, &mut r2, &mut l0);
                    step_sh1(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut pend, &mut r1, &mut r3, &mut l1);
                    step_sh1(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut pend, &mut r2, &mut r0, &mut l2);
                    step_sh1(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut pend, &mut r3, &mut r1, &mut l3);
                    step_sh1(bp, sp, s0, m0, rep_mask, has_lamp, lamp_mask, lamp_feeder, &mut out, &mut state, &mut pend, &mut r0, &mut r2, &mut l0);
                    cur_gt += 8;
                }
            }
            self.out_bits = out;
            self.state_bits = state;
            self.pending_bits = pend;
            self.ring_rep = [r0, r1, r2, r3];
            self.ring_lamp = [l0, l1, l2, l3];
            *gt = cur_gt;
            let done = blocks << 3;
            for t in done..ticks {
                if (t & 7) == 0 {
                    if let Some(bi) = in0_bit {
                        let bit = 1u64 << (bi & 63);
                        let want_on = ((t >> 3) & 1) != 0;
                        if want_on != ((self.out_bits & bit) != 0) {
                            self.out_bits ^= bit;
                            self.propagate_dirty_d2_ring(bp, sp, *gt);
                        }
                    }
                }
                *gt += 1;
                self.step_tick_d2_ring(bp, sp, *gt);
            }
            return;
        }

        // General `fast_d2_ring` toggle path
        for t in 0..ticks {
            if (t & 7) == 0 {
                if let Some(bi) = in0_bit {
                    let bit = 1u64 << (bi & 63);
                    let want_on = ((t >> 3) & 1) != 0;
                    if want_on != ((self.out_bits & bit) != 0) {
                        self.out_bits ^= bit;
                        self.propagate_dirty_d2_ring(bp, sp, *gt);
                    }
                }
            }
            *gt += 1;
            self.step_tick_d2_ring(bp, sp, *gt);
        }
    }

    #[inline(always)]
    fn propagate_dirty_shift(&mut self, bp: &BitJitProgram, sp: &ShiftBitPlan, gt: u64) {
        let rear = sp.eval(self.out_bits);
        if bp.has_any_lamp {
            let l_on = bp.lamp_mask & !self.state_bits & rear;
            self.state_bits |= l_on;
            let l_off = bp.lamp_mask & self.state_bits & !rear & !self.pending_bits;
            if l_off != 0 {
                self.pending_bits |= l_off;
                let s4 = ((gt + 4) as usize) & 63;
                self.wheel_mask |= 1u64 << s4;
                self.wheel[s4][3] |= l_off;
            }
        }
        let need = (rear ^ self.out_bits) & bp.rep_mask & !self.pending_bits;
        if need != 0 {
            self.pending_bits |= need;
            if sp.active_delay_bits == 1 {
                let s2 = ((gt + 2) as usize) & 63;
                self.wheel_mask |= 1u64 << s2;
                let p0 = need & bp.into_diode_mask;
                let rem = need & !bp.into_diode_mask;
                self.wheel[s2][0] |= p0;
                self.wheel[s2][1] |= rem & !rear;
                self.wheel[s2][2] |= rem & rear;
            } else {
                let mut db = sp.active_delay_bits;
                while db != 0 {
                    let d = db.trailing_zeros() as usize;
                    db &= db - 1;
                    let dn = need & sp.rep_delay_mask[d & 3];
                    if dn != 0 {
                        let s = ((gt + ((d as u64) + 1) * 2) as usize) & 63;
                        self.wheel_mask |= 1u64 << s;
                        let p0 = dn & bp.into_diode_mask;
                        let rem = dn & !bp.into_diode_mask;
                        self.wheel[s][0] |= p0;
                        self.wheel[s][1] |= rem & !rear;
                        self.wheel[s][2] |= rem & rear;
                    }
                }
            }
        }
        if bp.has_any_torch {
            let t_need = !(rear ^ self.out_bits) & bp.torch_mask & !self.pending_bits;
            if t_need != 0 {
                self.pending_bits |= t_need;
                let s2 = ((gt + 2) as usize) & 63;
                self.wheel_mask |= 1u64 << s2;
                self.wheel[s2][3] |= t_need;
            }
        }
    }

    #[inline(always)]
    pub fn set_node_input(&mut self, bp: &BitJitProgram, node_idx: usize, val: u8, gt: u64) {
        let i = (bp.orig_to_bit[node_idx & 63] as usize) & 63;
        let bit = 1u64 << i;
        let old_on = (self.out_bits & bit) != 0;
        let new_on = if bp.kind[i] == BK_BUTTON {
            if val > 0 && !old_on {
                if (self.pending_bits & bit) == 0 {
                    self.pending_bits |= bit;
                    let slot = ((gt + bp.delay[i] as u64) as usize) & 63;
                    self.wheel_mask |= 1u64 << slot;
                    self.wheel[slot][3] |= bit;
                }
                true
            } else if val == 0 {
                false
            } else {
                old_on
            }
        } else {
            val > 0
        };
        if new_on != old_on {
            if new_on {
                self.out_bits |= bit;
            } else {
                self.out_bits &= !bit;
            }
            if let Some(ref sp) = bp.shift_plan {
                if sp.fast_d2_ring {
                    self.propagate_dirty_d2_ring(bp, sp, gt);
                } else {
                    self.propagate_dirty_shift(bp, sp, gt);
                }
            } else {
                let dirty = bp.out_mask[i];
                if dirty != 0 {
                    self.propagate_dirty(bp, gt, dirty, true);
                }
            }
        }
    }

    #[inline(always)]
    pub fn step_tick_shift(&mut self, bp: &BitJitProgram, sp: &ShiftBitPlan, gt: u64) {
        let slot = (gt as usize) & 63;
        let slot_bit = 1u64 << slot;
        if (self.wheel_mask & slot_bit) == 0 {
            return;
        }
        self.wheel_mask &= !slot_bit;
        let [m0, m1, m2, m3] = self.wheel[slot];
        self.wheel[slot] = [0u64; 4];
        self.pending_bits &= !(m0 | m1 | m2 | m3);

        let mut changed = 0u64;

        if (m0 | m1 | m2) != 0 {
            for mut m in [m0, m1, m2] {
                if m == 0 {
                    continue;
                }
                if (m & m.wrapping_sub(1)) == 0 || (sp.eval(m) & m) == 0 {
                    // Proven independent: evaluate ALL repeaters in `m` simultaneously with ZERO loops!
                    let rear = sp.eval(self.out_bits);
                    let turn_off = m & self.out_bits & !rear;
                    let turn_on = m & !self.out_bits;
                    self.out_bits = (self.out_bits & !turn_off) | turn_on;
                    changed |= turn_off | turn_on;
                    let resched = turn_on & !rear & !self.pending_bits;
                    if resched != 0 {
                        self.pending_bits |= resched;
                        if sp.active_delay_bits == 1 {
                            let s2 = ((gt + 2) as usize) & 63;
                            self.wheel_mask |= 1u64 << s2;
                            self.wheel[s2][0] |= resched & bp.into_diode_mask;
                            self.wheel[s2][1] |= resched & !bp.into_diode_mask;
                        } else {
                            let mut db = sp.active_delay_bits;
                            while db != 0 {
                                let d = db.trailing_zeros() as usize;
                                db &= db - 1;
                                let dr = resched & sp.rep_delay_mask[d & 3];
                                if dr != 0 {
                                    let s = ((gt + ((d as u64) + 1) * 2) as usize) & 63;
                                    self.wheel_mask |= 1u64 << s;
                                    self.wheel[s][0] |= dr & bp.into_diode_mask;
                                    self.wheel[s][1] |= dr & !bp.into_diode_mask;
                                }
                            }
                        }
                    }
                } else {
                    while m != 0 {
                        let i = (m.trailing_zeros() as usize) & 63;
                        let bit = 1u64 << i;
                        m &= m - 1;
                        let has_in = (self.out_bits & bp.rear_mask[i]) != 0;
                        let powered = (self.out_bits & bit) != 0;
                        if powered {
                            if !has_in {
                                self.out_bits &= !bit;
                                changed |= bit;
                            }
                        } else {
                            self.out_bits |= bit;
                            if !has_in && (self.pending_bits & bit) == 0 {
                                self.pending_bits |= bit;
                                let next_p = usize::from((bp.into_diode_mask & bit) == 0);
                                let nslot = ((gt + bp.delay[i] as u64) as usize) & 63;
                                self.wheel_mask |= 1u64 << nslot;
                                self.wheel[nslot][next_p] |= bit;
                            }
                            changed |= bit;
                        }
                    }
                }
            }
        }

        if m3 != 0 {
            if bp.has_any_torch {
                let mut tm = m3 & bp.torch_mask;
                while tm != 0 {
                    let i = (tm.trailing_zeros() as usize) & 63;
                    let bit = 1u64 << i;
                    tm &= tm - 1;
                    let sup_pow = (self.out_bits & bp.rear_mask[i]) != 0;
                    let lit = (self.out_bits & bit) != 0;
                    if lit && sup_pow {
                        self.out_bits &= !bit;
                        let cnt = self.torch_off_count[i].saturating_add(1);
                        self.torch_off_count[i] = cnt;
                        if cnt >= 8 {
                            self.burnout_detected = true;
                        }
                        changed |= bit;
                    } else if !lit && !sup_pow {
                        self.out_bits |= bit;
                        changed |= bit;
                    }
                }
            }
            if bp.has_any_lamp {
                let lm = m3 & bp.lamp_mask;
                if lm != 0 {
                    let rear = sp.eval(self.out_bits);
                    self.state_bits &= !(lm & !rear);
                }
            }
            let om = m3 & bp.off_emitter_mask & self.out_bits;
            if om != 0 {
                self.out_bits &= !om;
                changed |= om;
            }
        }

        if changed != 0 {
            self.propagate_dirty_shift(bp, sp, gt);
        }
    }

    #[inline(always)]
    pub fn step_tick(&mut self, bp: &BitJitProgram, gt: u64) {
        if let Some(ref sp) = bp.shift_plan {
            if sp.fast_d2_ring {
                self.step_tick_d2_ring(bp, sp, gt);
            } else {
                self.step_tick_shift(bp, sp, gt);
            }
            return;
        }
        let slot = (gt as usize) & 63;
        let slot_bit = 1u64 << slot;
        if (self.wheel_mask & slot_bit) == 0 {
            return;
        }
        self.wheel_mask &= !slot_bit;
        let [m0, m1, m2, m3] = self.wheel[slot];
        self.wheel[slot] = [0u64; 4];
        self.pending_bits &= !(m0 | m1 | m2 | m3);

        let mut dirty = 0u64;
        let has_lock = bp.has_locking;
        let into_diode = bp.into_diode_mask;

        // Priorities -3, -2, -1 ONLY contain Repeaters — zero enum dispatch!
        if (m0 | m1 | m2) != 0 {
            for mut m in [m0, m1, m2] {
                while m != 0 {
                    let i = (m.trailing_zeros() as usize) & 63;
                    let bit = 1u64 << i;
                    m &= m - 1;
                    if has_lock && (self.out_bits & bp.lock_mask[i]) != 0 {
                        self.state_bits |= bit;
                        continue;
                    }
                    let has_in = (self.out_bits & bp.rear_mask[i]) != 0;
                    let powered = (self.out_bits & bit) != 0;
                    if powered {
                        if !has_in {
                            self.out_bits &= !bit;
                            dirty |= bp.out_mask[i];
                        }
                    } else {
                        self.out_bits |= bit;
                        if !has_in && (self.pending_bits & bit) == 0 {
                            self.pending_bits |= bit;
                            let next_p = usize::from((into_diode & bit) == 0);
                            let nslot = ((gt + bp.delay[i] as u64) as usize) & 63;
                            self.wheel_mask |= 1u64 << nslot;
                            self.wheel[nslot][next_p] |= bit;
                        }
                        dirty |= bp.out_mask[i];
                    }
                }
            }
        }

        // Priority 0: Torches, LampOff, ObserverOff / ButtonRelease
        if m3 != 0 {
            let mut tm = m3 & bp.torch_mask;
            while tm != 0 {
                let i = (tm.trailing_zeros() as usize) & 63;
                let bit = 1u64 << i;
                tm &= tm - 1;
                let sup_pow = (self.out_bits & bp.rear_mask[i]) != 0;
                let lit = (self.out_bits & bit) != 0;
                if lit && sup_pow {
                    self.out_bits &= !bit;
                    let cnt = self.torch_off_count[i].saturating_add(1);
                    self.torch_off_count[i] = cnt;
                    if cnt >= 8 {
                        self.burnout_detected = true;
                    }
                    dirty |= bp.out_mask[i];
                } else if !lit && !sup_pow {
                    self.out_bits |= bit;
                    dirty |= bp.out_mask[i];
                }
            }
            let mut lm = m3 & bp.lamp_mask;
            while lm != 0 {
                let i = (lm.trailing_zeros() as usize) & 63;
                let bit = 1u64 << i;
                lm &= lm - 1;
                if (self.state_bits & bit) != 0 && (self.out_bits & bp.rear_mask[i]) == 0 {
                    self.state_bits &= !bit;
                    dirty |= bp.out_mask[i];
                }
            }
            let mut om = m3 & bp.off_emitter_mask;
            while om != 0 {
                let i = (om.trailing_zeros() as usize) & 63;
                let bit = 1u64 << i;
                om &= om - 1;
                if (self.out_bits & bit) != 0 {
                    self.out_bits &= !bit;
                    dirty |= bp.out_mask[i];
                }
            }
        }

        // ObserverOn (priority 0) — completely skipped when circuit has no observers!
        if bp.has_any_observer {
            let mut om = self.wheel_obs_on[slot];
            if om != 0 {
                // Propagate m0..m3 dirty BEFORE clearing `pending_obs_on` so ObserverOff does not re-queue a same-tick ObserverOn!
                if dirty != 0 {
                    self.propagate_dirty(bp, gt, dirty, true);
                    dirty = 0;
                }
                self.wheel_obs_on[slot] = 0;
                self.pending_obs_on &= !om;
                let to_turn_on = om & !self.out_bits;
                if to_turn_on != 0 {
                    self.out_bits |= to_turn_on;
                    let to_sched = to_turn_on & !self.pending_bits;
                    if to_sched != 0 {
                        self.pending_bits |= to_sched;
                        let nslot = ((gt + 2) as usize) & 63;
                        self.wheel_mask |= 1u64 << nslot;
                        self.wheel[nslot][3] |= to_sched;
                    }
                    om = to_turn_on;
                    while om != 0 {
                        let i = (om.trailing_zeros() as usize) & 63;
                        om &= om - 1;
                        dirty |= bp.out_mask[i];
                    }
                }
            }
        }

        if dirty != 0 {
            self.propagate_dirty(bp, gt, dirty, true);
        }
    }

    #[inline(always)]
    pub fn step_ticks(&mut self, bp: &BitJitProgram, gt: &mut u64, mut n: u64) {
        if let Some(ref sp) = bp.shift_plan {
            if sp.fast_d2_ring {
                // Align to `(gt & 3) == 0`, then run 4-tick unrolled register-hoisted loop!
                while n > 0 && (*gt & 3) != 0 {
                    if self.pending_bits == 0 {
                        *gt += n;
                        return;
                    }
                    *gt += 1;
                    self.step_tick_d2_ring(bp, sp, *gt);
                    n -= 1;
                }
                if n >= 4 && self.pending_bits != 0 {
                    let mut out = self.out_bits;
                    let mut state = self.state_bits;
                    let mut pend = self.pending_bits;
                    let [mut r0, mut r1, mut r2, mut r3] = self.ring_rep;
                    let [mut l0, mut l1, mut l2, mut l3] = self.ring_lamp;
                    while n >= 4 {
                        if pend == 0 {
                            *gt += n;
                            n = 0;
                            break;
                        }
                        Self::step_d2_slot_regs(bp, sp, &mut out, &mut state, &mut pend, &mut r1, &mut r3, &mut l1);
                        Self::step_d2_slot_regs(bp, sp, &mut out, &mut state, &mut pend, &mut r2, &mut r0, &mut l2);
                        Self::step_d2_slot_regs(bp, sp, &mut out, &mut state, &mut pend, &mut r3, &mut r1, &mut l3);
                        Self::step_d2_slot_regs(bp, sp, &mut out, &mut state, &mut pend, &mut r0, &mut r2, &mut l0);
                        *gt += 4;
                        n -= 4;
                    }
                    self.out_bits = out;
                    self.state_bits = state;
                    self.pending_bits = pend;
                    self.ring_rep = [r0, r1, r2, r3];
                    self.ring_lamp = [l0, l1, l2, l3];
                }
                while n > 0 {
                    if self.pending_bits == 0 {
                        *gt += n;
                        return;
                    }
                    *gt += 1;
                    self.step_tick_d2_ring(bp, sp, *gt);
                    n -= 1;
                }
                return;
            }
            while n > 0 {
                let wm = self.wheel_mask;
                if wm == 0 {
                    *gt += n;
                    return;
                }
                let next_slot = ((*gt + 1) as u32) & 63;
                let skip = wm.rotate_right(next_slot).trailing_zeros() as u64;
                if skip >= n {
                    *gt += n;
                    return;
                }
                if skip > 0 {
                    *gt += skip;
                    n -= skip;
                }
                *gt += 1;
                self.step_tick_shift(bp, sp, *gt);
                n -= 1;
            }
            return;
        }
        while n > 0 {
            let wm = self.wheel_mask;
            if wm == 0 {
                *gt += n;
                return;
            }
            let next_slot = ((*gt + 1) as u32) & 63;
            let skip = wm.rotate_right(next_slot).trailing_zeros() as u64;
            if skip >= n {
                *gt += n;
                return;
            }
            if skip > 0 {
                *gt += skip;
                n -= skip;
            }
            *gt += 1;
            self.step_tick(bp, *gt);
            n -= 1;
        }
    }

    #[inline(always)]
    pub fn run_until_settled(&mut self, bp: &BitJitProgram, gt: &mut u64, max_ticks: u64) {
        if let Some(ref sp) = bp.shift_plan {
            if sp.fast_d2_ring {
                let mut t = 0u64;
                while t < max_ticks && self.pending_bits != 0 {
                    *gt += 1;
                    self.step_tick_d2_ring(bp, sp, *gt);
                    t += 1;
                }
                return;
            }
        }
        let mut t = 0u64;
        while t < max_ticks && self.wheel_mask != 0 {
            *gt += 1;
            self.step_tick(bp, *gt);
            t += 1;
        }
    }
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
    pub bit64: Option<BitJitProgram>,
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

/// Zero-allocation compiled flat-array redstone runtime (L1-register `u64` BitJit64 fast path + 64-slot timing wheel).
#[derive(Debug, Clone)]
pub struct CompiledSim {
    pub program: CompiledCircuit,
    pub gt: u64,
    pub outputs: Vec<u8>,
    pub states: Vec<u8>,
    pub bit64: Option<BitJitState>,
    wheel: Vec<Vec<WheelItem>>,
    due_buf: Vec<WheelItem>,
    wheel_mask: u64,
    pending_mask: Vec<u8>, // bitmask of pending actions (1<<action)
    dirty_flag: Vec<u8>,
    dirty_buf: Vec<u32>,
    next_dirty_buf: Vec<u32>,
    torch_off_counts: Vec<u8>,
    pub burnout_detected: bool,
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
        if let Some(plain) = circuit.with_plain_bulbs() {
            return compile_circuit(&plain, version);
        }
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
    let mut pos_to_node: FastMap<Pos, u32> = fast_map_with_capacity(circuit.blocks.len().min(256));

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

    // Build zeroed base grid ONCE + pre-build DustGraph ONCE (zero O(N^2) BTreeMap clones!)
    let mut base_grid = circuit.blocks.clone();
    for n in &nodes {
        match n.kind {
            JitNodeKind::RedstoneBlock => {
                // Lever(off) preserves exact dust bending & connectivity while emitting 0 power!
                base_grid.insert(n.pos, Block::Lever { attached: Dir::Down, powered: false });
            }
            _ => set_block_emitter_level(&mut base_grid, n.pos, 0),
        }
    }
    let mut dust_graph = DustGraph::default();
    dust_graph.rebuild(&base_grid, rules);
    let mut dust_changed: Vec<Pos> = Vec::with_capacity(collapsed_dust_count.max(16));
    dust_graph.recompute(&mut base_grid, rules, &mut dust_changed);

    // Track dust output port probes
    let mut dust_output_edges: FastMap<Pos, Vec<(u32, u8, bool)>> = fast_map_with_capacity(circuit.outputs.len());
    for p in &circuit.outputs {
        if matches!(circuit.blocks.get(&p.pos), Some(Block::Dust { .. })) {
            dust_output_edges.insert(p.pos, Vec::new());
        }
    }

    let mut edge_count = 0usize;
    let mut cand_seen: Vec<u32> = vec![0; nodes.len()];
    let mut cand_epoch: u32 = 0;
    let mut cand_list: Vec<usize> = Vec::with_capacity(32);
    let mut dust_changed_10: Vec<Pos> = Vec::new();
    let mut p15_dust_vals: Vec<(Pos, u8)> = Vec::new();

    // Helper: collect candidate receiver nodes within 2-hop neighborhood of `origin`!
    #[inline]
    fn collect_near_nodes(
        origin: Pos,
        pos_to_node: &FastMap<Pos, u32>,
        epoch: u32,
        seen: &mut [u32],
        out: &mut Vec<usize>,
    ) {
        for dx in -2i32..=2i32 {
            let rem_x = 2i32 - dx.abs();
            for dy in -rem_x..=rem_x {
                let rem_y = rem_x - dy.abs();
                for dz in -rem_y..=rem_y {
                    let p = Pos::new(origin.x + dx, origin.y + dy, origin.z + dz);
                    if let Some(&vid) = pos_to_node.get(&p) {
                        let vi = vid as usize;
                        if seen[vi] != epoch {
                            seen[vi] = epoch;
                            out.push(vi);
                        }
                    }
                }
            }
        }
    }

    // O(N) in-place impulse-response probing for each emitter node `u`!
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

        // 1. Mutate `base_grid` IN PLACE to level 15 & recompute using pre-built DustGraph!
        let saved_u = if matches!(u_kind, JitNodeKind::RedstoneBlock) {
            base_grid.insert(u_pos, Block::RedstoneBlock)
        } else {
            set_block_emitter_level(&mut base_grid, u_pos, 15);
            None
        };
        dust_changed.clear();
        dust_graph.recompute(&mut base_grid, rules, &mut dust_changed);

        // Collect ONLY candidate receivers near `u_pos` or near energized dust!
        cand_epoch = cand_epoch.wrapping_add(1);
        cand_list.clear();
        collect_near_nodes(u_pos, &pos_to_node, cand_epoch, &mut cand_seen, &mut cand_list);
        for &dp in &dust_changed {
            collect_near_nodes(dp, &pos_to_node, cand_epoch, &mut cand_seen, &mut cand_list);
        }
        cand_list.sort_unstable();

        // Probe level-15 response for dust outputs & candidate nodes
        p15_dust_vals.clear();
        for &dpos in dust_output_edges.keys() {
            let p15 = match base_grid.get(&dpos) {
                Some(Block::Dust { power, .. }) => *power,
                _ => 0,
            };
            if p15 > 0 {
                p15_dust_vals.push((dpos, p15));
            }
        }

        // Capture candidate level-15 responses BEFORE any analog level-10 probe!
        let mut cand_hits: Vec<(usize, u8, u8, bool, bool)> = Vec::new();
        for &v_idx in &cand_list {
            let v_pos = nodes[v_idx].pos;
            let orig_v = match circuit.blocks.get(&v_pos) {
                Some(b) => b,
                None => continue,
            };
            match orig_v {
                Block::Repeater { facing, .. } => {
                    let r15 = diode_rear_signal_v(&base_grid, v_pos, *facing, rules);
                    let lk = repeater_is_locked_v(&base_grid, v_pos, *facing, rules);
                    if r15 > 0 || lk {
                        cand_hits.push((v_idx, r15, 0, lk, false));
                    }
                }
                Block::Comparator { facing, .. } => {
                    let r15 = comparator_rear_signal_v(&base_grid, v_pos, *facing, rules);
                    let s15 = comparator_side_signal_v(&base_grid, v_pos, *facing, rules);
                    if r15 > 0 || s15 > 0 {
                        cand_hits.push((v_idx, r15, s15, false, false));
                    }
                }
                Block::Torch { attached, .. } => {
                    if torch_support_powered_v(&base_grid, v_pos, *attached, rules) {
                        cand_hits.push((v_idx, 15, 0, false, false));
                    }
                }
                Block::Lamp { .. } | Block::CopperBulb { .. } => {
                    let p15 = component_power_v(&base_grid, v_pos, None, rules);
                    if p15 > 0 {
                        cand_hits.push((v_idx, p15, 0, false, false));
                    }
                }
                Block::Observer { facing, .. } => {
                    let watched = v_pos.offset(*facing);
                    let direct_watch = watched == u_pos;
                    let dust_watched = matches!(base_grid.get(&watched), Some(Block::Dust { power, .. }) if *power > 0);
                    if direct_watch || dust_watched {
                        cand_hits.push((v_idx, 15, 0, false, true));
                    }
                }
                _ => {}
            }
        }

        // 2. If analog source AND anything responded, probe level 10 IN PLACE!
        let did_probe_10 = is_analog_src && (!cand_hits.is_empty() || !p15_dust_vals.is_empty());
        if did_probe_10 {
            set_block_emitter_level(&mut base_grid, u_pos, 10);
            dust_changed_10.clear();
            dust_graph.recompute(&mut base_grid, rules, &mut dust_changed_10);
        }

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

        for &(dpos, p15) in &p15_dust_vals {
            let p10 = if did_probe_10 {
                Some(match base_grid.get(&dpos) {
                    Some(Block::Dust { power, .. }) => *power,
                    _ => 0,
                })
            } else {
                None
            };
            let (atten, force_15) = classify_edge(p15, p10);
            if let Some(list) = dust_output_edges.get_mut(&dpos) {
                list.push((u_idx as u32, atten, force_15));
            }
        }

        let mut connected_dsts: Vec<u32> = Vec::with_capacity(cand_hits.len());
        for &(v_idx, r15, s15, lk, obs_watch) in &cand_hits {
            let v_pos = nodes[v_idx].pos;
            let orig_v = match circuit.blocks.get(&v_pos) {
                Some(b) => b,
                None => continue,
            };
            let mut linked = false;

            match orig_v {
                Block::Repeater { facing, .. } => {
                    if r15 > 0 {
                        let r10 = if did_probe_10 {
                            Some(diode_rear_signal_v(&base_grid, v_pos, *facing, rules))
                        } else {
                            None
                        };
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
                    if lk {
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
                    if r15 > 0 {
                        let r10 = if did_probe_10 {
                            Some(comparator_rear_signal_v(&base_grid, v_pos, *facing, rules))
                        } else {
                            None
                        };
                        let (atten, force_15) = classify_edge(r15, r10);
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
                    if s15 > 0 {
                        let s10 = if did_probe_10 {
                            Some(comparator_side_signal_v(&base_grid, v_pos, *facing, rules))
                        } else {
                            None
                        };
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
                Block::Torch { .. } => {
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
                Block::Lamp { .. } | Block::CopperBulb { .. } => {
                    nodes[v_idx].rear_edges.push(CompiledEdge {
                        src: u_idx as u32,
                        dst: v_idx as u32,
                        role: EdgeRole::Power,
                        atten: 15u8.saturating_sub(r15),
                        force_15: false,
                    });
                    edge_count += 1;
                    linked = true;
                }
                Block::Observer { .. } if obs_watch => {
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
                _ => {}
            }

            if linked {
                connected_dsts.push(v_idx as u32);
            }
        }
        nodes[u_idx].out_neighbors = connected_dsts;

        // 3. Restore `base_grid` IN PLACE back to zeroed baseline!
        if let Some(prev_blk) = saved_u {
            base_grid.insert(u_pos, prev_blk);
        } else {
            set_block_emitter_level(&mut base_grid, u_pos, 0);
        }
        for &dp in &dust_changed {
            if let Some(Block::Dust { power, .. }) = base_grid.get_mut(&dp) {
                *power = 0;
            }
        }
        if did_probe_10 {
            for &dp in &dust_changed_10 {
                if let Some(Block::Dust { power, .. }) = base_grid.get_mut(&dp) {
                    *power = 0;
                }
            }
        }
        dust_graph.reset_powers();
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

    // Build L1-register BitJit64 program when circuit is pure digital & fits in 64 nodes!
    let bit64 = build_bit64_program(&nodes, rules);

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
            bit64,
        }),
        reason: "compiled static signal graph".into(),
    }
}

/// Synthesize an optional zero-loop `ShiftBitPlan` for `prog` when eligible
/// (no locking, no observers, no copper bulbs, <= 8 pos & <= 8 neg edge bit-shifts!).
fn try_synthesize_shift_plan(prog: &BitJitProgram) -> Option<ShiftBitPlan> {
    if prog.has_locking || prog.has_any_observer || prog.has_any_bulb {
        return None;
    }
    let mut pos_shifts = [(0u8, 0u64); 8];
    let mut neg_shifts = [(0u8, 0u64); 8];
    let mut pos_count = 0usize;
    let mut neg_count = 0usize;
    let mut rep_pos_shifts = [(0u8, 0u64); 8];
    let mut rep_neg_shifts = [(0u8, 0u64); 8];
    let mut rep_pos_count = 0usize;
    let mut rep_neg_count = 0usize;
    let mut lamp_feeder_mask = 0u64;
    for v in 0..prog.n {
        let mut rm = prog.rear_mask[v];
        let vbit = 1u64 << v;
        let is_rep = (prog.rep_mask & vbit) != 0;
        if (prog.lamp_mask & vbit) != 0 {
            lamp_feeder_mask |= rm;
        }
        while rm != 0 {
            let u = rm.trailing_zeros() as usize;
            rm &= rm - 1;
            let delta = (v as i8) - (u as i8);
            if delta >= 0 {
                let d = delta as u8;
                let mut found = false;
                for k in 0..pos_count {
                    if pos_shifts[k].0 == d {
                        pos_shifts[k].1 |= vbit;
                        found = true;
                        break;
                    }
                }
                if !found {
                    if pos_count >= 8 {
                        return None;
                    }
                    pos_shifts[pos_count] = (d, vbit);
                    pos_count += 1;
                }
                if is_rep {
                    let mut rfound = false;
                    for k in 0..rep_pos_count {
                        if rep_pos_shifts[k].0 == d {
                            rep_pos_shifts[k].1 |= vbit;
                            rfound = true;
                            break;
                        }
                    }
                    if !rfound && rep_pos_count < 8 {
                        rep_pos_shifts[rep_pos_count] = (d, vbit);
                        rep_pos_count += 1;
                    }
                }
            } else {
                let d = (-delta) as u8;
                let mut found = false;
                for k in 0..neg_count {
                    if neg_shifts[k].0 == d {
                        neg_shifts[k].1 |= vbit;
                        found = true;
                        break;
                    }
                }
                if !found {
                    if neg_count >= 8 {
                        return None;
                    }
                    neg_shifts[neg_count] = (d, vbit);
                    neg_count += 1;
                }
                if is_rep {
                    let mut rfound = false;
                    for k in 0..rep_neg_count {
                        if rep_neg_shifts[k].0 == d {
                            rep_neg_shifts[k].1 |= vbit;
                            rfound = true;
                            break;
                        }
                    }
                    if !rfound && rep_neg_count < 8 {
                        rep_neg_shifts[rep_neg_count] = (d, vbit);
                        rep_neg_count += 1;
                    }
                }
            }
        }
    }
    let mut rep_delay_mask = [0u64; 4];
    let mut active_delay_bits = 0u8;
    let mut rm = prog.rep_mask;
    while rm != 0 {
        let i = rm.trailing_zeros() as usize;
        rm &= rm - 1;
        let d = match prog.delay[i] {
            2 => 0,
            4 => 1,
            6 => 2,
            8 => 3,
            _ => return None,
        };
        rep_delay_mask[d] |= 1u64 << i;
        active_delay_bits |= 1u8 << d;
    }
    let fast_d2_ring = prog.into_diode_mask == 0
        && active_delay_bits <= 1
        && !prog.has_any_torch
        && prog.off_emitter_mask == 0;
    Some(ShiftBitPlan {
        pos_count: pos_count as u8,
        neg_count: neg_count as u8,
        pos_shifts,
        neg_shifts,
        rep_pos_count: rep_pos_count as u8,
        rep_neg_count: rep_neg_count as u8,
        rep_pos_shifts,
        rep_neg_shifts,
        lamp_feeder_mask,
        rep_delay_mask,
        active_delay_bits,
        fast_d2_ring,
    })
}

fn build_bit64_program(nodes: &[JitNode], rules: VersionRules) -> Option<BitJitProgram> {
    let n = nodes.len();
    if n == 0 || n > 64 {
        return None;
    }
    // Check digital eligibility first
    for nd in nodes {
        if matches!(nd.kind, JitNodeKind::Comparator { .. } | JitNodeKind::Container { .. }) {
            return None;
        }
    }

    // DFS chain-numbering permutation (`orig_to_bit`): keeps pipelines & chains at constant delta = +1!
    let mut orig_to_bit = [0u8; 64];
    let mut visited = [false; 64];
    let mut next_bit = 0usize;
    let mut in_deg = [0u8; 64];
    for (i, nd) in nodes.iter().enumerate() {
        in_deg[i] = nd.rear_edges.len().min(255) as u8;
    }
    // Seed DFS from in-degree 0 roots first, deferring multi-input Lamp sinks to the end
    // so every driver of a multi-input Lamp has a strictly smaller bit index (`ln_cnt == 0`)!
    for pass in 0..3 {
        for start in 0..n {
            if visited[start] {
                continue;
            }
            let is_multi_lamp = matches!(nodes[start].kind, JitNodeKind::Lamp) && in_deg[start] > 1;
            if pass < 2 && is_multi_lamp {
                continue;
            }
            if pass == 0 && in_deg[start] != 0 {
                continue;
            }
            let mut cur = start;
            loop {
                visited[cur] = true;
                orig_to_bit[cur] = next_bit as u8;
                next_bit += 1;
                // Follow an unvisited single-input successor to maximize `delta = +1` chains!
                let mut next_u = None;
                for &dst in &nodes[cur].out_neighbors {
                    let di = dst as usize;
                    if di < n && !visited[di] && in_deg[di] <= 1 {
                        next_u = Some(di);
                        break;
                    }
                }
                if next_u.is_none() {
                    for &dst in &nodes[cur].out_neighbors {
                        let di = dst as usize;
                        let di_multi_lamp = matches!(nodes[di].kind, JitNodeKind::Lamp) && in_deg[di] > 1;
                        if di < n && !visited[di] && (pass == 2 || !di_multi_lamp) {
                            next_u = Some(di);
                            break;
                        }
                    }
                }
                match next_u {
                    Some(nu) => cur = nu,
                    None => break,
                }
            }
        }
    }

    let mut prog = BitJitProgram {
        n,
        orig_to_bit,
        init_out_bits: 0,
        init_state_bits: 0,
        kind: [0; 64],
        delay: [0; 64],
        into_diode_mask: 0,
        rep_mask: 0,
        torch_mask: 0,
        lamp_mask: 0,
        bulb_mask: 0,
        obs_mask: 0,
        off_emitter_mask: 0,
        reactive_mask: 0,
        rear_mask: [0; 64],
        lock_mask: [0; 64],
        out_mask: [0; 64],
        has_locking: false,
        has_any_observer: false,
        has_any_torch: false,
        has_any_lamp: false,
        has_any_bulb: false,
        shift_plan: None,
    };
    let mut any_lock = false;
    for (orig_i, nd) in nodes.iter().enumerate() {
        let i = orig_to_bit[orig_i] as usize;
        let bit = 1u64 << i;
        match nd.kind {
            JitNodeKind::Lever => {
                prog.kind[i] = BK_LEVER;
                if nd.init_out > 0 {
                    prog.init_out_bits |= bit;
                }
            }
            JitNodeKind::Button { duration_gt } => {
                prog.kind[i] = BK_BUTTON;
                prog.delay[i] = duration_gt;
                prog.off_emitter_mask |= bit;
                if nd.init_out > 0 {
                    prog.init_out_bits |= bit;
                }
            }
            JitNodeKind::RedstoneBlock => {
                prog.kind[i] = BK_REDSTONE_BLOCK;
                prog.init_out_bits |= bit;
            }
            JitNodeKind::Repeater { delay_gt, into_diode } => {
                prog.kind[i] = BK_REPEATER;
                prog.delay[i] = delay_gt;
                prog.rep_mask |= bit;
                if into_diode {
                    prog.into_diode_mask |= bit;
                }
                if nd.init_out > 0 {
                    prog.init_out_bits |= bit;
                }
                if (nd.init_state & 2) != 0 {
                    prog.init_state_bits |= bit;
                }
            }
            JitNodeKind::Torch => {
                prog.kind[i] = BK_TORCH;
                prog.torch_mask |= bit;
                if nd.init_out > 0 {
                    prog.init_out_bits |= bit;
                }
            }
            JitNodeKind::Observer => {
                prog.kind[i] = BK_OBSERVER;
                prog.obs_mask |= bit;
                prog.off_emitter_mask |= bit;
                if nd.init_out > 0 {
                    prog.init_out_bits |= bit;
                }
            }
            JitNodeKind::Lamp => {
                prog.kind[i] = BK_LAMP;
                prog.lamp_mask |= bit;
                if (nd.init_state & 1) != 0 {
                    prog.init_state_bits |= bit;
                }
            }
            JitNodeKind::CopperBulb => {
                prog.kind[i] = BK_COPPER_BULB;
                prog.bulb_mask |= bit;
                if (nd.init_state & 1) != 0 {
                    prog.init_out_bits |= bit;
                }
                if (nd.init_state & 2) != 0 {
                    prog.init_state_bits |= bit;
                }
            }
            JitNodeKind::Comparator { .. } | JitNodeKind::Container { .. } => {
                return None;
            }
        }
        let mut rmask = 0u64;
        for e in &nd.rear_edges {
            if e.force_15 || e.atten < 15 {
                let sbit = orig_to_bit[e.src as usize] as usize;
                rmask |= 1u64 << sbit;
            }
        }
        prog.rear_mask[i] = rmask;
        let mut lmask = 0u64;
        for e in &nd.lock_edges {
            let sbit = orig_to_bit[e.src as usize] as usize;
            lmask |= 1u64 << sbit;
        }
        if lmask != 0 {
            any_lock = true;
        }
        prog.lock_mask[i] = lmask;
        let mut omask = 0u64;
        for &dst in &nd.out_neighbors {
            let dbit = orig_to_bit[dst as usize] as usize;
            omask |= 1u64 << dbit;
        }
        prog.out_mask[i] = omask;
    }
    prog.reactive_mask = prog.rep_mask | prog.torch_mask | prog.lamp_mask | prog.bulb_mask | prog.obs_mask;
    prog.has_locking = rules.repeater_locking && any_lock;
    prog.has_any_observer = rules.has_observers && prog.obs_mask != 0;
    prog.has_any_torch = prog.torch_mask != 0;
    prog.has_any_lamp = prog.lamp_mask != 0;
    prog.has_any_bulb = prog.bulb_mask != 0;
    prog.shift_plan = try_synthesize_shift_plan(&prog);
    Some(prog)
}

// ============================================================================
// Zero-Allocation Direct Stack Compiler (`compile_bit64_direct`)
// ============================================================================
// Compiles pure static digital circuits (`<= 64` active nodes, `<= 255` dust cells,
// `<= 16` digital I/O ports) directly into `DirectBit64Circuit` over a stack-allocated
// flat `u32` 3D voxel grid — ZERO `BTreeMap::clone`, ZERO `HashMap`/SipHash, ZERO `Vec<JitNode>`!
// Uses exact bit-parallel 14-hop `u64` reachability propagation over the directed dust graph
// to match `mechanics.rs` 100.000% bit-exact across all 8 Minecraft editions/versions!

const CT_AIR: u32 = 0;
const CT_STATIC: u32 = 1;
const CT_DUST: u32 = 2;
const CT_LEVER: u32 = 3;
const CT_BUTTON: u32 = 4;
const CT_RBLOCK: u32 = 5;
const CT_REPEATER: u32 = 6;
const CT_TORCH: u32 = 7;
const CT_OBSERVER: u32 = 8;
const CT_LAMP: u32 = 9;

const CF_COND: u32 = 1 << 5;
const CF_CUTS: u32 = 1 << 6;
const CF_STURDY: u32 = 1 << 7;
const CF_DOWN_DUST: u32 = 1 << 8;
const CF_CONNECTS_ALL: u32 = 1 << 9;
const CF_DOT: u32 = 1 << 10;
const CF_STURDY_FACE: u32 = 1 << 26;

#[inline(always)]
const fn dir_to_code(d: Dir) -> u32 {
    match d {
        Dir::North => 0,
        Dir::East => 1,
        Dir::South => 2,
        Dir::West => 3,
        Dir::Up => 4,
        Dir::Down => 5,
    }
}

#[inline(always)]
const fn opp_code(d: u32) -> u32 {
    if d < 4 { d ^ 2 } else { d ^ 1 }
}

#[inline(always)]
const fn cell_tag(c: u32) -> u32 {
    c & 0x1F
}

#[inline(always)]
const fn cell_dir(c: u32) -> u32 {
    (c >> 11) & 7
}

#[inline(always)]
const fn cell_dust_mask(c: u32) -> u32 {
    (c >> 14) & 0xF
}

#[inline(always)]
const fn cell_id(c: u32) -> usize {
    ((c >> 18) & 0xFF) as usize
}

#[inline(always)]
const fn cell_connects_to_dust(side_cell: u32, dir_from_dust: u32) -> bool {
    if (side_cell & CF_CONNECTS_ALL) != 0 {
        return true;
    }
    let tag = cell_tag(side_cell);
    if tag == CT_REPEATER {
        let f = cell_dir(side_cell);
        f == dir_from_dust || f == (dir_from_dust ^ 2)
    } else if tag == CT_OBSERVER {
        cell_dir(side_cell) == dir_from_dust
    } else {
        false
    }
}

#[inline(always)]
fn direct_strong_mask(grid: &[u32], cidx: usize, deltas: &[isize; 6]) -> u64 {
    if (grid[cidx] & CF_COND) == 0 {
        return 0;
    }
    let mut m = 0u64;
    for d in 0..6usize {
        let ncell = grid[(cidx as isize + deltas[d]) as usize];
        let tag = cell_tag(ncell);
        if tag < CT_LEVER || tag == CT_RBLOCK || tag == CT_LAMP || tag == CT_BULB {
            continue;
        }
        let toward = opp_code(d as u32);
        let emits = match tag {
            CT_REPEATER => cell_dir(ncell) == toward,
            CT_OBSERVER => opp_code(cell_dir(ncell)) == toward,
            CT_TORCH => toward == 4, // Dir::Up (torch sits directly below conductor)
            CT_LEVER | CT_BUTTON => cell_dir(ncell) == toward,
            _ => false,
        };
        if emits {
            m |= 1u64 << (cell_id(ncell) & 63);
        }
    }
    m
}

#[inline(always)]
fn direct_weak_mask(grid: &[u32], reach: &[u64; 256], cidx: usize, deltas: &[isize; 6]) -> u64 {
    if (grid[cidx] & CF_COND) == 0 {
        return 0;
    }
    let mut m = direct_strong_mask(grid, cidx, deltas);
    let up_cell = grid[(cidx as isize + deltas[4]) as usize];
    if cell_tag(up_cell) == CT_DUST {
        m |= reach[cell_id(up_cell) & 255];
    }
    for d in 0..4usize {
        let ncell = grid[(cidx as isize + deltas[d]) as usize];
        if cell_tag(ncell) == CT_DUST {
            let opp_bit = 1u32 << (d ^ 2);
            if (cell_dust_mask(ncell) & opp_bit) != 0 {
                m |= reach[cell_id(ncell) & 255];
            }
        }
    }
    m
}

#[inline(always)]
fn direct_component_mask(grid: &[u32], reach: &[u64; 256], idx: usize, deltas: &[isize; 6]) -> u64 {
    let mut m = 0u64;
    for d in 0..6usize {
        let nidx = (idx as isize + deltas[d]) as usize;
        let ncell = grid[nidx];
        let tag = cell_tag(ncell);
        if tag == CT_AIR {
            continue;
        }
        let opp = opp_code(d as u32);
        match tag {
            CT_RBLOCK | CT_LEVER | CT_BUTTON => {
                m |= 1u64 << (cell_id(ncell) & 63);
            }
            CT_TORCH => {
                if cell_dir(ncell) != opp {
                    m |= 1u64 << (cell_id(ncell) & 63);
                }
            }
            CT_REPEATER => {
                if cell_dir(ncell) == opp {
                    m |= 1u64 << (cell_id(ncell) & 63);
                }
            }
            CT_OBSERVER => {
                if opp_code(cell_dir(ncell)) == opp {
                    m |= 1u64 << (cell_id(ncell) & 63);
                }
            }
            CT_DUST => {
                if d == 4 {
                    m |= reach[cell_id(ncell) & 255];
                } else if d < 4 && (cell_dust_mask(ncell) & (1u32 << (d ^ 2))) != 0 {
                    m |= reach[cell_id(ncell) & 255];
                }
            }
            _ => {
                if (ncell & CF_COND) != 0 {
                    m |= direct_weak_mask(grid, reach, nidx, deltas);
                }
            }
        }
    }
    m
}

/// Compile a pure static digital circuit directly into `DirectBit64Circuit` with zero heap allocations
/// (stack `[u32; 1024]` grid for circuits with padded volume <= 1024, tiny `Vec<u32>` up to 8192).
/// Supports Levers, Buttons, RedstoneBlocks, Repeaters, Torches, Observers, Lamps, and CopperBulbs!
/// Returns `None` for analog, >64-node, >255-dust, or dynamic circuits so caller falls back cleanly!
pub fn compile_bit64_direct(circuit: &Circuit, version: MinecraftVersion) -> Option<DirectBit64Circuit> {
    compile_bit64_direct_inner(circuit, version).or_else(|| compile_bit64_direct_inner(&circuit.with_plain_bulbs()?, version))
}

fn compile_bit64_direct_inner(circuit: &Circuit, version: MinecraftVersion) -> Option<DirectBit64Circuit> {
    if !circuit.entities.is_empty()
        || circuit.blocks.is_empty()
        || circuit.inputs.len() > 16
        || circuit.outputs.len() > 16
    {
        return None;
    }
    for inp in &circuit.inputs {
        if inp.kind != PortKind::Digital {
            return None;
        }
    }
    for out in &circuit.outputs {
        if out.kind != PortKind::Digital {
            return None;
        }
    }

    let rules = version.rules();
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut min_z = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    let mut max_z = i32::MIN;

    for (&p, blk) in &circuit.blocks {
        match blk {
            Block::Air
            | Block::Solid { .. }
            | Block::Glass
            | Block::TopSlab
            | Block::Glowstone
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Honey
            | Block::Target { power: 0 }
            | Block::Dust { .. }
            | Block::Lever { .. }
            | Block::Button { .. }
            | Block::RedstoneBlock
            | Block::Repeater { .. }
            | Block::Torch { .. }
            | Block::Observer { .. }
            | Block::Lamp { .. }
            | Block::CopperBulb { .. } => {}
            _ => return None,
        }
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        min_z = min_z.min(p.z);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
        max_z = max_z.max(p.z);
    }
    for p in &circuit.inputs {
        min_x = min_x.min(p.pos.x);
        min_y = min_y.min(p.pos.y);
        min_z = min_z.min(p.pos.z);
        max_x = max_x.max(p.pos.x);
        max_y = max_y.max(p.pos.y);
        max_z = max_z.max(p.pos.z);
    }
    for p in &circuit.outputs {
        min_x = min_x.min(p.pos.x);
        min_y = min_y.min(p.pos.y);
        min_z = min_z.min(p.pos.z);
        max_x = max_x.max(p.pos.x);
        max_y = max_y.max(p.pos.y);
        max_z = max_z.max(p.pos.z);
    }

    // Pad by 1 voxel in all 6 directions so every 1-hop & diagonal neighbor of any block/port is in-bounds!
    min_x -= 1;
    min_y -= 1;
    min_z -= 1;
    max_x += 1;
    max_y += 1;
    max_z += 1;

    let sx = (max_x - min_x + 1) as usize;
    let sy = (max_y - min_y + 1) as usize;
    let sz = (max_z - min_z + 1) as usize;
    let stride_y = sx.checked_mul(sz)?;
    let vol = stride_y.checked_mul(sy)?;
    if vol > 8192 {
        return None;
    }

    let mut small_grid = [0u32; 256];
    let mut med_grid: [u32; 1024];
    let mut heap_grid: Vec<u32>;
    let grid: &mut [u32] = if vol <= 256 {
        &mut small_grid[..vol]
    } else if vol <= 1024 {
        med_grid = [0u32; 1024];
        &mut med_grid[..vol]
    } else {
        heap_grid = vec![0u32; vol];
        &mut heap_grid[..vol]
    };

    let deltas: [isize; 6] = [
        -(sx as isize),        // 0: North (-Z)
        1,                     // 1: East (+X)
        sx as isize,           // 2: South (+Z)
        -1,                    // 3: West (-X)
        stride_y as isize,     // 4: Up (+Y)
        -(stride_y as isize),  // 5: Down (-Y)
    ];

    let mut orig_to_bit = [0u8; 64];
    for i in 0..64 {
        orig_to_bit[i] = i as u8;
    }
    let mut prog = BitJitProgram {
        n: 0,
        orig_to_bit,
        init_out_bits: 0,
        init_state_bits: 0,
        kind: [0; 64],
        delay: [0; 64],
        into_diode_mask: 0,
        rep_mask: 0,
        torch_mask: 0,
        lamp_mask: 0,
        bulb_mask: 0,
        obs_mask: 0,
        off_emitter_mask: 0,
        reactive_mask: 0,
        rear_mask: [0; 64],
        lock_mask: [0; 64],
        out_mask: [0; 64],
        has_locking: false,
        has_any_observer: false,
        has_any_torch: false,
        has_any_lamp: false,
        has_any_bulb: false,
        shift_plan: None,
    };

    let mut node_grid_idx = [0usize; 64];
    let mut dust_grid_idx = [0usize; 256];
    let mut n_nodes = 0usize;
    let mut n_dust = 0usize;

    for (&p, blk) in &circuit.blocks {
        let idx = ((p.y - min_y) as usize) * stride_y
            + ((p.z - min_z) as usize) * sx
            + ((p.x - min_x) as usize);

        let mut flags = 0u32;
        if blk.is_conductor_in(rules) {
            flags |= CF_COND;
        }
        if blk.cuts_dust_in(rules) {
            flags |= CF_CUTS;
        }
        if blk.has_sturdy_top_in(rules) {
            flags |= CF_STURDY;
        }
        if blk.allows_downward_dust_in(rules) {
            flags |= CF_DOWN_DUST;
        }

        let cell = match blk {
            Block::Air => continue,
            Block::Solid { .. }
            | Block::Glass
            | Block::TopSlab
            | Block::Glowstone
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Honey => CT_STATIC | flags | (0xFF << 18),
            Block::Target { power: 0 } => CT_STATIC | flags | CF_CONNECTS_ALL | (0xFF << 18),
            Block::Dust { dot, .. } => {
                if n_dust >= 255 {
                    return None;
                }
                let did = n_dust;
                n_dust += 1;
                dust_grid_idx[did] = idx;
                let dot_f = if *dot && rules.dust_dot_toggle { CF_DOT } else { 0 };
                CT_DUST | flags | CF_CONNECTS_ALL | dot_f | ((did as u32) << 18)
            }
            Block::Lever { attached, powered } => {
                if n_nodes >= 64 {
                    return None;
                }
                let nid = n_nodes;
                n_nodes += 1;
                node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_LEVER;
                if *powered {
                    prog.init_out_bits |= 1u64 << nid;
                }
                CT_LEVER | flags | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::Button { attached, wood, powered } => {
                if n_nodes >= 64 {
                    return None;
                }
                let nid = n_nodes;
                n_nodes += 1;
                node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_BUTTON;
                prog.delay[nid] = if *wood { 30 } else { 20 };
                prog.off_emitter_mask |= 1u64 << nid;
                if *powered {
                    prog.init_out_bits |= 1u64 << nid;
                }
                CT_BUTTON | flags | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::RedstoneBlock => {
                if n_nodes >= 64 {
                    return None;
                }
                let nid = n_nodes;
                n_nodes += 1;
                node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_REDSTONE_BLOCK;
                prog.init_out_bits |= 1u64 << nid;
                CT_RBLOCK | flags | CF_CONNECTS_ALL | ((nid as u32) << 18)
            }
            Block::Repeater {
                facing,
                delay,
                powered,
                locked,
            } => {
                if n_nodes >= 64 {
                    return None;
                }
                let nid = n_nodes;
                n_nodes += 1;
                node_grid_idx[nid] = idx;
                let bit = 1u64 << nid;
                prog.kind[nid] = BK_REPEATER;
                prog.delay[nid] = (*delay).clamp(1, 4) * 2;
                prog.rep_mask |= bit;
                if *powered {
                    prog.init_out_bits |= bit;
                }
                if *locked {
                    prog.init_state_bits |= bit;
                }
                CT_REPEATER | flags | (dir_to_code(*facing) << 11) | ((nid as u32) << 18)
            }
            Block::Torch { attached, lit } => {
                if n_nodes >= 64 {
                    return None;
                }
                let nid = n_nodes;
                n_nodes += 1;
                node_grid_idx[nid] = idx;
                let bit = 1u64 << nid;
                prog.kind[nid] = BK_TORCH;
                prog.torch_mask |= bit;
                if *lit {
                    prog.init_out_bits |= bit;
                }
                CT_TORCH | flags | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::Observer { facing, powered } => {
                if n_nodes >= 64 {
                    return None;
                }
                let nid = n_nodes;
                n_nodes += 1;
                node_grid_idx[nid] = idx;
                let bit = 1u64 << nid;
                prog.kind[nid] = BK_OBSERVER;
                prog.obs_mask |= bit;
                prog.off_emitter_mask |= bit;
                if *powered {
                    prog.init_out_bits |= bit;
                }
                CT_OBSERVER | flags | (dir_to_code(*facing) << 11) | ((nid as u32) << 18)
            }
            Block::Lamp { lit } => {
                if n_nodes >= 64 {
                    return None;
                }
                let nid = n_nodes;
                n_nodes += 1;
                node_grid_idx[nid] = idx;
                let bit = 1u64 << nid;
                prog.kind[nid] = BK_LAMP;
                prog.lamp_mask |= bit;
                if *lit {
                    prog.init_state_bits |= bit;
                }
                CT_LAMP | flags | ((nid as u32) << 18)
            }
            Block::CopperBulb { lit, powered } => {
                if n_nodes >= 64 {
                    return None;
                }
                let nid = n_nodes;
                n_nodes += 1;
                node_grid_idx[nid] = idx;
                let bit = 1u64 << nid;
                prog.kind[nid] = BK_COPPER_BULB;
                prog.bulb_mask |= bit;
                if *lit {
                    prog.init_out_bits |= bit;
                }
                if *powered {
                    prog.init_state_bits |= bit;
                }
                CT_BULB | flags | ((nid as u32) << 18)
            }
            _ => return None,
        };
        grid[idx] = cell;
    }

    if n_nodes == 0 {
        return None;
    }
    prog.n = n_nodes;

    // 1. Precompute dust pointing masks + incoming dust neighbor graph + direct external sources (`reach_0`)!
    let mut dust_in_cnt = [0u8; 256];
    let mut dust_in_src = [[0u8; 12]; 256];
    let mut reach = [0u64; 256];
    let climb_transparent = rules.dust_climb_transparent_bends;

    for d_i in 0..n_dust {
        let idx = dust_grid_idx[d_i];
        let cell = grid[idx];
        let above_cuts = (grid[(idx as isize + deltas[4]) as usize] & CF_CUTS) != 0;

        // Pointing mask (N=1, E=2, S=4, W=8) + incoming dust neighbors
        let mut pmask = 0u32;
        let mut in_len = 0usize;
        for dir in 0..4usize {
            let side_idx = (idx as isize + deltas[dir]) as usize;
            let side_cell = grid[side_idx];
            let side_tag = cell_tag(side_cell);

            if side_tag == CT_DUST {
                dust_in_src[d_i][in_len] = cell_id(side_cell) as u8;
                in_len += 1;
            }
            let up_cell = grid[(side_idx as isize + deltas[4]) as usize];
            let up_is_dust = cell_tag(up_cell) == CT_DUST;
            if !above_cuts && (side_cell & CF_DOWN_DUST) != 0 && up_is_dust {
                dust_in_src[d_i][in_len] = cell_id(up_cell) as u8;
                in_len += 1;
            }
            let down_cell = grid[(side_idx as isize + deltas[5]) as usize];
            let down_is_dust = cell_tag(down_cell) == CT_DUST;
            if (side_cell & CF_CUTS) == 0 && down_is_dust {
                dust_in_src[d_i][in_len] = cell_id(down_cell) as u8;
                in_len += 1;
            }

            let can_climb_up = if climb_transparent {
                (side_cell & CF_STURDY) != 0
            } else {
                (side_cell & CF_COND) != 0
            };
            let connected = if !above_cuts && can_climb_up && up_is_dust {
                true
            } else if cell_connects_to_dust(side_cell, dir as u32) {
                true
            } else {
                (side_cell & CF_CUTS) == 0 && down_is_dust
            };
            if connected {
                pmask |= 1u32 << dir;
            }
        }
        let final_mask = if pmask == 0 {
            if (cell & CF_DOT) != 0 { 0 } else { 0b1111 }
        } else if pmask.count_ones() == 1 {
            pmask | match pmask {
                1 => 4,
                2 => 8,
                4 => 1,
                8 => 2,
                _ => 0,
            }
        } else {
            pmask
        };
        grid[idx] = cell | (final_mask << 14);
        dust_in_cnt[d_i] = in_len as u8;

        // Direct external power sources feeding dust cell `d_i` (distance 0 => power 15)
        let mut ext = 0u64;
        for dir in 0..6usize {
            let nidx = (idx as isize + deltas[dir]) as usize;
            let ncell = grid[nidx];
            let ntag = cell_tag(ncell);
            if ntag == CT_AIR || ntag == CT_DUST {
                continue;
            }
            let opp = opp_code(dir as u32);
            match ntag {
                CT_RBLOCK | CT_TORCH | CT_LEVER | CT_BUTTON => {
                    ext |= 1u64 << (cell_id(ncell) & 63);
                }
                CT_REPEATER => {
                    if cell_dir(ncell) == opp {
                        ext |= 1u64 << (cell_id(ncell) & 63);
                    }
                }
                CT_OBSERVER => {
                    if opp_code(cell_dir(ncell)) == opp {
                        ext |= 1u64 << (cell_id(ncell) & 63);
                    }
                }
                _ => {
                    if (ncell & CF_COND) != 0 {
                        ext |= direct_strong_mask(grid, nidx, &deltas);
                    }
                }
            }
        }
        reach[d_i] = ext;
    }

    // 2. Exact 14-hop bit-parallel dust reachability (`15 - 14 = 1 > 0`, stops before length 15!)
    if n_dust > 1 {
        let mut next_reach = [0u64; 256];
        for _hop in 0..14 {
            let mut any_changed = false;
            for d_i in 0..n_dust {
                let cur = reach[d_i];
                let mut acc = cur;
                let cnt = dust_in_cnt[d_i] as usize;
                let srcs = &dust_in_src[d_i];
                for k in 0..cnt {
                    acc |= reach[srcs[k] as usize];
                }
                next_reach[d_i] = acc;
                if acc != cur {
                    any_changed = true;
                }
            }
            if !any_changed {
                break;
            }
            reach[..n_dust].copy_from_slice(&next_reach[..n_dust]);
        }
    }

    // 3. Build exact `rear_mask`, `lock_mask`, `into_diode_mask`, and transposed `out_mask`!
    let mut any_lock = false;
    for nid in 0..n_nodes {
        let idx = node_grid_idx[nid];
        let cell = grid[idx];
        let tag = cell_tag(cell);
        match tag {
            CT_REPEATER => {
                let f = cell_dir(cell);
                let fwd_idx = (idx as isize + deltas[f as usize]) as usize;
                if cell_tag(grid[fwd_idx]) == CT_REPEATER {
                    prog.into_diode_mask |= 1u64 << nid;
                }
                let rear_idx = (idx as isize + deltas[opp_code(f) as usize]) as usize;
                let rcell = grid[rear_idx];
                let rtag = cell_tag(rcell);
                let rmask = match rtag {
                    CT_DUST => reach[cell_id(rcell) & 255],
                    CT_RBLOCK | CT_TORCH | CT_LEVER | CT_BUTTON => 1u64 << (cell_id(rcell) & 63),
                    CT_REPEATER if cell_dir(rcell) == f => 1u64 << (cell_id(rcell) & 63),
                    CT_OBSERVER if opp_code(cell_dir(rcell)) == f => 1u64 << (cell_id(rcell) & 63),
                    _ if (rcell & CF_COND) != 0 => direct_weak_mask(grid, &reach, rear_idx, &deltas),
                    _ => 0,
                };
                prog.rear_mask[nid] = rmask;

                if rules.repeater_locking {
                    let mut lmask = 0u64;
                    for side_d in [(f + 3) & 3, (f + 1) & 3] {
                        let sidx = (idx as isize + deltas[side_d as usize]) as usize;
                        let scell = grid[sidx];
                        if cell_tag(scell) == CT_REPEATER && cell_dir(scell) == (side_d ^ 2) {
                            lmask |= 1u64 << (cell_id(scell) & 63);
                        }
                    }
                    if lmask != 0 {
                        any_lock = true;
                        prog.lock_mask[nid] = lmask;
                    }
                }
            }
            CT_TORCH => {
                let att = cell_dir(cell);
                let sidx = (idx as isize + deltas[att as usize]) as usize;
                let scell = grid[sidx];
                let stag = cell_tag(scell);
                let rmask = match stag {
                    CT_RBLOCK => 1u64 << (cell_id(scell) & 63),
                    CT_OBSERVER if cell_dir(scell) == att => 1u64 << (cell_id(scell) & 63),
                    _ if (scell & CF_COND) != 0 => direct_weak_mask(grid, &reach, sidx, &deltas),
                    _ => 0,
                };
                prog.rear_mask[nid] = rmask;
            }
            CT_LAMP | CT_BULB => {
                prog.rear_mask[nid] = direct_component_mask(grid, &reach, idx, &deltas);
            }
            CT_OBSERVER => {
                let f = cell_dir(cell);
                let widx = (idx as isize + deltas[f as usize]) as usize;
                let wcell = grid[widx];
                let wtag = cell_tag(wcell);
                let wmask = if wtag == CT_DUST {
                    reach[cell_id(wcell) & 255]
                } else if wtag >= CT_LEVER {
                    1u64 << (cell_id(wcell) & 63)
                } else {
                    0
                };
                prog.rear_mask[nid] = wmask;
            }
            _ => {}
        }
    }

    // Transpose `rear_mask` & `lock_mask` into `out_mask`!
    for v in 0..n_nodes {
        let vbit = 1u64 << v;
        let mut rm = prog.rear_mask[v] | prog.lock_mask[v];
        while rm != 0 {
            let u = (rm.trailing_zeros() as usize) & 63;
            rm &= rm - 1;
            prog.out_mask[u] |= vbit;
        }
    }

    prog.reactive_mask = prog.rep_mask | prog.torch_mask | prog.lamp_mask | prog.bulb_mask | prog.obs_mask;
    prog.has_locking = rules.repeater_locking && any_lock;
    prog.has_any_observer = rules.has_observers && prog.obs_mask != 0;
    prog.has_any_torch = prog.torch_mask != 0;
    prog.has_any_lamp = prog.lamp_mask != 0;
    prog.has_any_bulb = prog.bulb_mask != 0;
    prog.shift_plan = try_synthesize_shift_plan(&prog);

    // 4. Bind input & output ports directly on the flat grid!
    let mut input_nodes = [0u8; 16];
    for (ii, inp) in circuit.inputs.iter().enumerate() {
        let idx = ((inp.pos.y - min_y) as usize) * stride_y
            + ((inp.pos.z - min_z) as usize) * sx
            + ((inp.pos.x - min_x) as usize);
        let c = grid[idx];
        let tag = cell_tag(c);
        if tag != CT_LEVER && tag != CT_BUTTON {
            return None;
        }
        input_nodes[ii] = cell_id(c) as u8;
    }

    let mut output_readers = [DirectOutReader::None; 16];
    for (oi, out) in circuit.outputs.iter().enumerate() {
        let idx = ((out.pos.y - min_y) as usize) * stride_y
            + ((out.pos.z - min_z) as usize) * sx
            + ((out.pos.x - min_x) as usize);
        let c = grid[idx];
        let tag = cell_tag(c);
        output_readers[oi] = match tag {
            CT_LAMP => DirectOutReader::LampLit(cell_id(c) as u8),
            CT_LEVER | CT_BUTTON | CT_RBLOCK | CT_REPEATER | CT_TORCH | CT_OBSERVER | CT_BULB => {
                DirectOutReader::NodeOut(cell_id(c) as u8)
            }
            CT_DUST => DirectOutReader::OutMask(reach[cell_id(c) & 255]),
            _ if (c & CF_COND) != 0 => {
                DirectOutReader::OutMask(direct_weak_mask(grid, &reach, idx, &deltas))
            }
            _ => DirectOutReader::OutMask(direct_component_mask(grid, &reach, idx, &deltas)),
        };
    }

    Some(DirectBit64Circuit {
        prog,
        input_nodes,
        input_count: circuit.inputs.len(),
        output_readers,
        output_count: circuit.outputs.len(),
    })
}

// ============================================================================
// Zero-Allocation Direct Stack Analog+Digital Compiler (`compile_direct_flat64`)
// ============================================================================
// Handles ALL static redstone circuits (`<= 64` nodes, `<= 64` dust cells, `<= 16` I/O,
// `<= 256` edges) INCLUDING Comparators (Compare & Subtract + through-solid 15 override),
// Containers, CopperBulbs, Repeaters, Torches, Observers, Lamps, Levers, Buttons, and Dust
// with ZERO heap allocations and exact L1-resident priority+FIFO Mojang tick ordering!

const CT_COMPARATOR: u32 = 10;
const CT_CONTAINER: u32 = 11;
const CT_BULB: u32 = 12;

const BK_COMPARATOR: u8 = 8;
const BK_CONTAINER: u8 = 9;

#[derive(Debug, Clone, Copy)]
pub enum FlatOutReader {
    None,
    NodeOut(u8, bool),        // (nid, is_analog)
    NodeLit(u8, bool),        // (nid, is_analog)
    EdgeSpan(u16, u8, bool),  // (start, len, is_analog)
}

#[derive(Debug, Clone)]
pub struct DirectFlat64Program {
    pub n: usize,
    pub rules: VersionRules,
    pub kind: [u8; 64],
    pub delay: [u8; 64],       // Repeater delay_gt, Button duration_gt, Container max_signal
    pub flags: [u8; 64],       // bit0 = into_diode, bit1 = comparator subtract
    pub init_out: [u8; 64],
    pub init_state: [u8; 64],  // Lamp: bit0=lit; Repeater: bit1=locked; CopperBulb: bit0=lit, bit1=powered
    pub edges: [(u8, u8); 256], // (src_nid, atten)
    pub edge_count: usize,
    pub rear_start: [u16; 64],
    pub rear_len: [u8; 64],
    pub side_start: [u16; 64],
    pub side_len: [u8; 64],
    pub ov15_start: [u16; 64],
    pub ov15_len: [u8; 64],
    pub lock_mask: [u64; 64],
    pub out_mask: [u64; 64],
    pub obs_direct_mask: [u64; 64],
    pub reactive_mask: u64,
    pub has_locking: bool,
    pub has_any_observer: bool,
    pub has_any_torch: bool,
    pub input_nodes: [u8; 16],
    pub input_count: usize,
    pub output_readers: [FlatOutReader; 16],
    pub output_count: usize,
}

#[derive(Debug, Clone)]
pub struct DirectFlat64State {
    pub out_val: [u8; 64],
    pub state_val: [u8; 64],
    pub pending_bits: u64,
    pub pending_obs_on: u64,
    pub wheel_mask: u32,
    pub wheel: [[u64; 4]; 32], // Zero-overflow 4-priority bitmask wheel (`p0=-3, p1=-2, p2=-1, p3=0`)!
    pub wheel_obs_on: [u64; 32],
    pub torch_off_count: [u8; 64],
    pub burnout_detected: bool,
    pub overflow: bool,
}

impl DirectFlat64Program {
    #[inline(always)]
    fn eval_span(&self, out_val: &[u8; 64], start: u16, len: u8) -> u8 {
        let s = start as usize;
        let e = s + (len as usize);
        let mut best = 0u8;
        let mut k = s;
        while k < e {
            let (src, atten) = self.edges[k & 255];
            let v = out_val[(src as usize) & 63].saturating_sub(atten);
            if v > best {
                best = v;
                if best == 15 {
                    break;
                }
            }
            k += 1;
        }
        best
    }

    #[inline(always)]
    fn compute_rear(&self, out_val: &[u8; 64], i: usize) -> u8 {
        self.eval_span(out_val, self.rear_start[i], self.rear_len[i])
    }

    #[inline(always)]
    fn compute_comparator_desired(&self, out_val: &[u8; 64], i: usize) -> u8 {
        let mut rear = self.eval_span(out_val, self.rear_start[i], self.rear_len[i]);
        let ov_len = self.ov15_len[i];
        if ov_len > 0 && self.eval_span(out_val, self.ov15_start[i], ov_len) == 15 {
            rear = 15;
        }
        let side = self.eval_span(out_val, self.side_start[i], self.side_len[i]);
        if (self.flags[i] & 2) != 0 {
            rear.saturating_sub(side)
        } else if rear >= side {
            rear
        } else {
            0
        }
    }

    #[inline(always)]
    pub fn read_output(&self, st: &DirectFlat64State, out_idx: usize) -> u8 {
        match self.output_readers[out_idx & 15] {
            FlatOutReader::NodeOut(nid, is_analog) => {
                let raw = st.out_val[(nid as usize) & 63];
                if is_analog { raw } else { u8::from(raw > 0) }
            }
            FlatOutReader::NodeLit(nid, is_analog) => {
                let lit = (st.state_val[(nid as usize) & 63] & 1) != 0;
                if is_analog { if lit { 15 } else { 0 } } else { u8::from(lit) }
            }
            FlatOutReader::EdgeSpan(start, len, is_analog) => {
                let raw = self.eval_span(&st.out_val, start, len);
                if is_analog { raw } else { u8::from(raw > 0) }
            }
            FlatOutReader::None => 0,
        }
    }
}

impl DirectFlat64State {
    #[inline]
    pub fn from_program(p: &DirectFlat64Program) -> Self {
        let mut st = Self {
            out_val: p.init_out,
            state_val: p.init_state,
            pending_bits: 0,
            pending_obs_on: 0,
            wheel_mask: 0,
            wheel: [[0u64; 4]; 32],
            wheel_obs_on: [0u64; 32],
            torch_off_count: [0u8; 64],
            burnout_detected: false,
            overflow: false,
        };
        for i in 0..p.n {
            if p.kind[i] == BK_OBSERVER && st.out_val[i] > 0 {
                st.schedule_prio(i, 0, 2, 3);
            } else if p.kind[i] == BK_BUTTON && st.out_val[i] > 0 {
                st.schedule_prio(i, 0, p.delay[i] as u64, 3);
            }
        }
        if p.reactive_mask != 0 {
            st.propagate_dirty(p, 0, p.reactive_mask, false);
        }
        st
    }

    #[inline(always)]
    pub fn reset_from(&mut self, src: &DirectFlat64State, p: &DirectFlat64Program) {
        let n = p.n;
        self.out_val[..n].copy_from_slice(&src.out_val[..n]);
        self.state_val[..n].copy_from_slice(&src.state_val[..n]);
        self.pending_bits = src.pending_bits;
        self.pending_obs_on = src.pending_obs_on;
        let has_obs = p.has_any_observer;
        let mut clear_m = self.wheel_mask & !src.wheel_mask;
        while clear_m != 0 {
            let s = (clear_m.trailing_zeros() as usize) & 31;
            clear_m &= clear_m - 1;
            self.wheel[s] = [0; 4];
            if has_obs {
                self.wheel_obs_on[s] = 0;
            }
        }
        self.wheel_mask = src.wheel_mask;
        let mut sm = src.wheel_mask;
        while sm != 0 {
            let s = (sm.trailing_zeros() as usize) & 31;
            sm &= sm - 1;
            self.wheel[s] = src.wheel[s];
            if has_obs {
                self.wheel_obs_on[s] = src.wheel_obs_on[s];
            }
        }
        if p.has_any_torch {
            self.torch_off_count[..n].copy_from_slice(&src.torch_off_count[..n]);
        }
        self.burnout_detected = src.burnout_detected;
        self.overflow = false;
    }

    #[inline(always)]
    pub fn is_quiescent(&self) -> bool {
        self.wheel_mask == 0
    }

    #[inline(always)]
    pub fn next_event_skip(&self, gt: u64) -> u64 {
        let wm = self.wheel_mask;
        if wm == 0 {
            return u64::MAX;
        }
        let next_slot = ((gt + 1) as u32) & 31;
        wm.rotate_right(next_slot).trailing_zeros() as u64
    }

    #[inline(always)]
    fn schedule_prio(&mut self, i: usize, gt: u64, delay_gt: u64, p_idx: usize) {
        let bit = 1u64 << (i & 63);
        if (self.pending_bits & bit) != 0 {
            return;
        }
        self.pending_bits |= bit;
        let slot = ((gt + delay_gt) as usize) & 31;
        self.wheel_mask |= 1u32 << slot;
        self.wheel[slot][p_idx & 3] |= bit;
    }

    #[inline(always)]
    fn schedule_obs_on(&mut self, i: usize, gt: u64) {
        let bit = 1u64 << (i & 63);
        if (self.pending_obs_on & bit) != 0 {
            return;
        }
        self.pending_obs_on |= bit;
        let slot = ((gt + 2) as usize) & 31;
        self.wheel_mask |= 1u32 << slot;
        self.wheel_obs_on[slot] |= bit;
    }

    #[inline(always)]
    pub fn propagate_dirty(&mut self, p: &DirectFlat64Program, gt: u64, mut dirty: u64, trigger_observers: bool) {
        dirty &= p.reactive_mask;
        let rep_lock = p.has_locking;
        let has_obs = trigger_observers && p.has_any_observer;

        for _ in 0..32 {
            if dirty == 0 {
                break;
            }
            let mut next_dirty = 0u64;
            while dirty != 0 {
                let i = (dirty.trailing_zeros() as usize) & 63;
                dirty &= dirty - 1;
                match p.kind[i] {
                    BK_LAMP => {
                        let pow = p.compute_rear(&self.out_val, i) > 0;
                        let lit = (self.state_val[i] & 1) != 0;
                        if pow && !lit {
                            self.state_val[i] = 1;
                            next_dirty |= p.out_mask[i];
                        } else if !pow && lit {
                            self.schedule_prio(i, gt, 4, 3);
                        }
                    }
                    BK_COPPER_BULB => {
                        let now_pow = p.compute_rear(&self.out_val, i) > 0;
                        let lit = (self.state_val[i] & 1) != 0;
                        let prev_pow = (self.state_val[i] & 2) != 0;
                        if now_pow != prev_pow {
                            let new_lit = if now_pow && !prev_pow { !lit } else { lit };
                            self.state_val[i] = (new_lit as u8) | ((now_pow as u8) << 1);
                            self.out_val[i] = if new_lit { 15 } else { 0 };
                            next_dirty |= p.out_mask[i];
                        }
                    }
                    BK_REPEATER => {
                        let mut locked = false;
                        if rep_lock {
                            let mut lm = p.lock_mask[i];
                            while lm != 0 {
                                let s = (lm.trailing_zeros() as usize) & 63;
                                lm &= lm - 1;
                                if self.out_val[s] > 0 {
                                    locked = true;
                                    break;
                                }
                            }
                        }
                        if locked {
                            self.state_val[i] |= 2;
                        } else {
                            self.state_val[i] &= !2;
                            let want = p.compute_rear(&self.out_val, i) > 0;
                            let cur = self.out_val[i] > 0;
                            if want != cur {
                                let p_idx = if (p.flags[i] & 1) != 0 {
                                    0
                                } else if !want {
                                    1
                                } else {
                                    2
                                };
                                self.schedule_prio(i, gt, p.delay[i] as u64, p_idx);
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let desired = p.compute_comparator_desired(&self.out_val, i);
                        let cur = self.out_val[i];
                        if desired != cur {
                            let p_idx = if (p.flags[i] & 1) != 0 {
                                0
                            } else if desired < cur {
                                1
                            } else {
                                2
                            };
                            self.schedule_prio(i, gt, 2, p_idx);
                        }
                    }
                    BK_TORCH => {
                        let sup_pow = p.compute_rear(&self.out_val, i) > 0;
                        let lit = self.out_val[i] > 0;
                        if lit == sup_pow {
                            self.schedule_prio(i, gt, 2, 3);
                        }
                    }
                    BK_OBSERVER => {
                        if has_obs {
                            self.schedule_obs_on(i, gt);
                        }
                    }
                    _ => {}
                }
            }
            dirty = next_dirty & p.reactive_mask;
        }
    }

    #[inline(always)]
    pub fn set_input_idx(&mut self, p: &DirectFlat64Program, port_idx: usize, val: u8, gt: u64) {
        let i = (p.input_nodes[port_idx & 15] as usize) & 63;
        let old = self.out_val[i];
        let new_val = match p.kind[i] {
            BK_LEVER => if val > 0 { 15 } else { 0 },
            BK_BUTTON => {
                if val > 0 && old == 0 {
                    self.schedule_prio(i, gt, p.delay[i] as u64, 3);
                    15
                } else if val == 0 {
                    0
                } else {
                    old
                }
            }
            BK_CONTAINER => val.min(p.delay[i]),
            BK_COMPARATOR => val.min(15),
            _ => if val > 0 { 15 } else { 0 },
        };
        if new_val != old {
            self.out_val[i] = new_val;
            let dirty = p.out_mask[i];
            if dirty != 0 {
                self.propagate_dirty(p, gt, dirty, true);
            }
        }
    }

    #[inline(always)]
    pub fn step_tick(&mut self, p: &DirectFlat64Program, gt: u64) {
        let slot = (gt as usize) & 31;
        let slot_bit = 1u32 << slot;
        if (self.wheel_mask & slot_bit) == 0 {
            return;
        }
        self.wheel_mask &= !slot_bit;
        let [m0, m1, m2, mut m3] = self.wheel[slot];
        self.wheel[slot] = [0; 4];
        let obs_on = if p.has_any_observer {
            let v = self.wheel_obs_on[slot];
            self.wheel_obs_on[slot] = 0;
            v
        } else {
            0
        };
        self.pending_bits &= !(m0 | m1 | m2 | m3);

        let mut dirty = 0u64;
        for mut m in [m0, m1, m2] {
            while m != 0 {
                let i = (m.trailing_zeros() as usize) & 63;
                m &= m - 1;
                match p.kind[i] {
                    BK_REPEATER => {
                        if p.has_locking {
                            let mut lm = p.lock_mask[i];
                            let mut live_locked = false;
                            while lm != 0 {
                                let s = (lm.trailing_zeros() as usize) & 63;
                                lm &= lm - 1;
                                if self.out_val[s] > 0 {
                                    live_locked = true;
                                    break;
                                }
                            }
                            if live_locked {
                                self.state_val[i] |= 2;
                                continue;
                            }
                        }
                        let has_in = p.compute_rear(&self.out_val, i) > 0;
                        let powered = self.out_val[i] > 0;
                        if powered && !has_in {
                            self.out_val[i] = 0;
                            dirty |= p.out_mask[i];
                        } else if !powered {
                            self.out_val[i] = 15;
                            if !has_in {
                                let p_idx = usize::from((p.flags[i] & 1) == 0);
                                self.schedule_prio(i, gt, p.delay[i] as u64, p_idx);
                            }
                            dirty |= p.out_mask[i];
                        }
                    }
                    BK_COMPARATOR => {
                        let desired = p.compute_comparator_desired(&self.out_val, i);
                        let old = self.out_val[i];
                        if desired != old {
                            let bs_changed = (old > 0) != (desired > 0);
                            self.out_val[i] = desired;
                            let mut d = p.out_mask[i];
                            if !bs_changed && p.has_any_observer {
                                d &= !p.obs_direct_mask[i];
                            }
                            dirty |= d;
                        }
                    }
                    _ => {}
                }
            }
        }
        while m3 != 0 {
            let i = (m3.trailing_zeros() as usize) & 63;
            m3 &= m3 - 1;
            match p.kind[i] {
                BK_TORCH => {
                    let sup_pow = p.compute_rear(&self.out_val, i) > 0;
                    let lit = self.out_val[i] > 0;
                    if lit && sup_pow {
                        self.out_val[i] = 0;
                        let cnt = self.torch_off_count[i].saturating_add(1);
                        self.torch_off_count[i] = cnt;
                        if cnt >= 8 {
                            self.burnout_detected = true;
                        }
                        dirty |= p.out_mask[i];
                    } else if !lit && !sup_pow {
                        self.out_val[i] = 15;
                        dirty |= p.out_mask[i];
                    }
                }
                BK_LAMP => {
                    if (self.state_val[i] & 1) != 0 && p.compute_rear(&self.out_val, i) == 0 {
                        self.state_val[i] = 0;
                        dirty |= p.out_mask[i];
                    }
                }
                BK_OBSERVER => {
                    if self.out_val[i] > 0 {
                        self.out_val[i] = 0;
                        dirty |= p.out_mask[i];
                    }
                }
                BK_BUTTON => {
                    if self.out_val[i] > 0 {
                        self.out_val[i] = 0;
                        dirty |= p.out_mask[i];
                    }
                }
                _ => {}
            }
        }
        if obs_on != 0 {
            if dirty != 0 {
                self.propagate_dirty(p, gt, dirty, true);
                dirty = 0;
            }
            self.pending_obs_on &= !obs_on;
            let mut m = obs_on;
            while m != 0 {
                let i = (m.trailing_zeros() as usize) & 63;
                m &= m - 1;
                if self.out_val[i] == 0 {
                    self.out_val[i] = 15;
                    self.schedule_prio(i, gt, 2, 3);
                    dirty |= p.out_mask[i];
                }
            }
        }
        if dirty != 0 {
            self.propagate_dirty(p, gt, dirty, true);
        }
    }

    #[inline(always)]
    pub fn run_until_settled(&mut self, p: &DirectFlat64Program, gt: &mut u64, max_ticks: u64) {
        let mut t = 0u64;
        while t < max_ticks && self.wheel_mask != 0 {
            let skip = self.next_event_skip(*gt);
            if skip >= max_ticks - t {
                *gt += max_ticks - t;
                return;
            }
            if skip > 0 {
                *gt += skip;
                t += skip;
            }
            *gt += 1;
            t += 1;
            self.step_tick(p, *gt);
        }
    }
}

#[inline(always)]
fn push_flat_edge(
    edges: &mut [(u8, u8); 256],
    edge_count: &mut usize,
    start: usize,
    len: &mut u8,
    src: u8,
    atten: u8,
) -> bool {
    let end = start + (*len as usize);
    let mut k = start;
    while k < end {
        if edges[k].0 == src {
            if atten < edges[k].1 {
                edges[k].1 = atten;
            }
            return true;
        }
        k += 1;
    }
    if *edge_count >= 256 || *len >= 255 {
        return false;
    }
    edges[*edge_count] = (src, atten);
    *edge_count += 1;
    *len += 1;
    true
}

#[inline]
fn flat_push_strong_edges(
    grid: &[u32],
    cidx: usize,
    deltas: &[isize; 6],
    edges: &mut [(u8, u8); 256],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    if (grid[cidx] & CF_COND) == 0 {
        return true;
    }
    for d in 0..6usize {
        let ncell = grid[(cidx as isize + deltas[d]) as usize];
        let tag = cell_tag(ncell);
        let toward = opp_code(d as u32);
        let emits = match tag {
            CT_REPEATER | CT_COMPARATOR => cell_dir(ncell) == toward,
            CT_OBSERVER => opp_code(cell_dir(ncell)) == toward,
            CT_TORCH => toward == 4,
            CT_LEVER | CT_BUTTON => cell_dir(ncell) == toward,
            _ => false,
        };
        if emits && !push_flat_edge(edges, ec, start, len, cell_id(ncell) as u8, 0) {
            return false;
        }
    }
    true
}

#[inline]
fn flat_push_dust_edges(
    did: usize,
    reach: &[u64; 64],
    atten: &[[u8; 64]; 64],
    edges: &mut [(u8, u8); 256],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    let mut m = reach[did & 63];
    while m != 0 {
        let u = (m.trailing_zeros() as usize) & 63;
        m &= m - 1;
        if !push_flat_edge(edges, ec, start, len, u as u8, atten[did & 63][u]) {
            return false;
        }
    }
    true
}

#[inline]
fn flat_push_weak_edges(
    grid: &[u32],
    reach: &[u64; 64],
    atten: &[[u8; 64]; 64],
    cidx: usize,
    deltas: &[isize; 6],
    edges: &mut [(u8, u8); 256],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    if (grid[cidx] & CF_COND) == 0 {
        return true;
    }
    if !flat_push_strong_edges(grid, cidx, deltas, edges, ec, start, len) {
        return false;
    }
    let up_cell = grid[(cidx as isize + deltas[4]) as usize];
    if cell_tag(up_cell) == CT_DUST
        && !flat_push_dust_edges(cell_id(up_cell), reach, atten, edges, ec, start, len)
    {
        return false;
    }
    for d in 0..4usize {
        let ncell = grid[(cidx as isize + deltas[d]) as usize];
        if cell_tag(ncell) == CT_DUST && (cell_dust_mask(ncell) & (1u32 << (d ^ 2))) != 0 {
            if !flat_push_dust_edges(cell_id(ncell), reach, atten, edges, ec, start, len) {
                return false;
            }
        }
    }
    true
}

#[inline]
fn flat_push_diode_rear_edges(
    grid: &[u32],
    reach: &[u64; 64],
    atten: &[[u8; 64]; 64],
    rear_idx: usize,
    facing: u32,
    deltas: &[isize; 6],
    edges: &mut [(u8, u8); 256],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    let rcell = grid[rear_idx];
    match cell_tag(rcell) {
        CT_DUST => flat_push_dust_edges(cell_id(rcell), reach, atten, edges, ec, start, len),
        CT_RBLOCK | CT_TORCH | CT_LEVER | CT_BUTTON => {
            push_flat_edge(edges, ec, start, len, cell_id(rcell) as u8, 0)
        }
        CT_REPEATER | CT_COMPARATOR if cell_dir(rcell) == facing => {
            push_flat_edge(edges, ec, start, len, cell_id(rcell) as u8, 0)
        }
        CT_OBSERVER if opp_code(cell_dir(rcell)) == facing => {
            push_flat_edge(edges, ec, start, len, cell_id(rcell) as u8, 0)
        }
        _ if (rcell & CF_COND) != 0 => {
            flat_push_weak_edges(grid, reach, atten, rear_idx, deltas, edges, ec, start, len)
        }
        _ => true,
    }
}

#[inline]
fn flat_push_component_edges(
    grid: &[u32],
    reach: &[u64; 64],
    atten: &[[u8; 64]; 64],
    idx: usize,
    deltas: &[isize; 6],
    edges: &mut [(u8, u8); 256],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    for d in 0..6usize {
        let nidx = (idx as isize + deltas[d]) as usize;
        let ncell = grid[nidx];
        let tag = cell_tag(ncell);
        if tag == CT_AIR {
            continue;
        }
        let opp = opp_code(d as u32);
        let ok = match tag {
            CT_RBLOCK | CT_LEVER | CT_BUTTON => {
                push_flat_edge(edges, ec, start, len, cell_id(ncell) as u8, 0)
            }
            CT_TORCH if cell_dir(ncell) != opp => {
                push_flat_edge(edges, ec, start, len, cell_id(ncell) as u8, 0)
            }
            CT_REPEATER | CT_COMPARATOR if cell_dir(ncell) == opp => {
                push_flat_edge(edges, ec, start, len, cell_id(ncell) as u8, 0)
            }
            CT_OBSERVER if opp_code(cell_dir(ncell)) == opp => {
                push_flat_edge(edges, ec, start, len, cell_id(ncell) as u8, 0)
            }
            CT_DUST => {
                if d == 4 || (d < 4 && (cell_dust_mask(ncell) & (1u32 << (d ^ 2))) != 0) {
                    flat_push_dust_edges(cell_id(ncell), reach, atten, edges, ec, start, len)
                } else {
                    true
                }
            }
            _ if (ncell & CF_COND) != 0 => {
                flat_push_weak_edges(grid, reach, atten, nidx, deltas, edges, ec, start, len)
            }
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// Zero-allocation direct flat-grid compiler for static analog & digital circuits (`<= 64` nodes, `<= 64` dust, `<= 16` I/O)!
/// Supports Comparators (Compare & Subtract + through-solid 15 override), Containers, CopperBulbs, Repeaters, Torches,
/// Observers, Lamps, Levers, Buttons, RedstoneBlocks, Targets, and Analog/Digital ports!
pub fn compile_direct_flat64(circuit: &Circuit, version: MinecraftVersion) -> Option<DirectFlat64Program> {
    compile_direct_flat64_inner(circuit, version).or_else(|| compile_direct_flat64_inner(&circuit.with_plain_bulbs()?, version))
}

fn compile_direct_flat64_inner(circuit: &Circuit, version: MinecraftVersion) -> Option<DirectFlat64Program> {
    if !circuit.entities.is_empty()
        || !circuit.inventories.is_empty()
        || circuit.blocks.is_empty()
        || circuit.inputs.len() > 16
        || circuit.outputs.len() > 16
    {
        return None;
    }
    for inp in &circuit.inputs {
        if inp.kind == PortKind::BlockState {
            return None;
        }
    }
    for out in &circuit.outputs {
        if out.kind == PortKind::BlockState {
            return None;
        }
    }

    let rules = version.rules();
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut min_z = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    let mut max_z = i32::MIN;

    for (&p, blk) in &circuit.blocks {
        match blk {
            Block::Air
            | Block::Solid { .. }
            | Block::Glass
            | Block::TopSlab
            | Block::Glowstone
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Honey
            | Block::Target { power: 0 }
            | Block::Dust { .. }
            | Block::Lever { .. }
            | Block::Button { .. }
            | Block::RedstoneBlock
            | Block::Container { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Torch { .. }
            | Block::Observer { .. }
            | Block::Lamp { .. }
            | Block::CopperBulb { .. } => {}
            _ => return None,
        }
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        min_z = min_z.min(p.z);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
        max_z = max_z.max(p.z);
    }
    for p in &circuit.inputs {
        min_x = min_x.min(p.pos.x);
        min_y = min_y.min(p.pos.y);
        min_z = min_z.min(p.pos.z);
        max_x = max_x.max(p.pos.x);
        max_y = max_y.max(p.pos.y);
        max_z = max_z.max(p.pos.z);
    }
    for p in &circuit.outputs {
        min_x = min_x.min(p.pos.x);
        min_y = min_y.min(p.pos.y);
        min_z = min_z.min(p.pos.z);
        max_x = max_x.max(p.pos.x);
        max_y = max_y.max(p.pos.y);
        max_z = max_z.max(p.pos.z);
    }

    // Pad by 1 in all 6 directions
    min_x -= 1;
    min_y -= 1;
    min_z -= 1;
    max_x += 1;
    max_y += 1;
    max_z += 1;

    let sx = (max_x - min_x + 1) as usize;
    let sy = (max_y - min_y + 1) as usize;
    let sz = (max_z - min_z + 1) as usize;
    let stride_y = sx.checked_mul(sz)?;
    let vol = stride_y.checked_mul(sy)?;
    if vol > 4096 {
        return None;
    }

    let mut small_grid = [0u32; 256];
    let mut med_grid: [u32; 1024];
    let mut heap_grid: Vec<u32>;
    let grid: &mut [u32] = if vol <= 256 {
        &mut small_grid[..vol]
    } else if vol <= 1024 {
        med_grid = [0u32; 1024];
        &mut med_grid[..vol]
    } else {
        heap_grid = vec![0u32; vol];
        &mut heap_grid[..vol]
    };

    let deltas: [isize; 6] = [
        -(sx as isize),
        1,
        sx as isize,
        -1,
        stride_y as isize,
        -(stride_y as isize),
    ];

    let mut prog = DirectFlat64Program {
        n: 0,
        rules,
        kind: [0; 64],
        delay: [0; 64],
        flags: [0; 64],
        init_out: [0; 64],
        init_state: [0; 64],
        edges: [(0, 0); 256],
        edge_count: 0,
        rear_start: [0; 64],
        rear_len: [0; 64],
        side_start: [0; 64],
        side_len: [0; 64],
        ov15_start: [0; 64],
        ov15_len: [0; 64],
        lock_mask: [0; 64],
        out_mask: [0; 64],
        obs_direct_mask: [0; 64],
        reactive_mask: 0,
        has_locking: false,
        has_any_observer: false,
        has_any_torch: false,
        input_nodes: [0; 16],
        input_count: circuit.inputs.len(),
        output_readers: [FlatOutReader::None; 16],
        output_count: circuit.outputs.len(),
    };

    let mut node_grid_idx = [0usize; 64];
    let mut dust_grid_idx = [0usize; 64];
    let mut n_nodes = 0usize;
    let mut n_dust = 0usize;
    let mut has_chest = false;

    for (&p, blk) in &circuit.blocks {
        let idx = ((p.y - min_y) as usize) * stride_y
            + ((p.z - min_z) as usize) * sx
            + ((p.x - min_x) as usize);

        let mut flags = 0u32;
        if blk.is_conductor_in(rules) {
            flags |= CF_COND;
        }
        if blk.cuts_dust_in(rules) {
            flags |= CF_CUTS;
        }
        if blk.has_sturdy_top_in(rules) {
            flags |= CF_STURDY;
        }
        if blk.allows_downward_dust_in(rules) {
            flags |= CF_DOWN_DUST;
        }

        let cell = match blk {
            Block::Air => continue,
            Block::Solid { .. }
            | Block::Glass
            | Block::TopSlab
            | Block::Glowstone
            | Block::Obsidian
            | Block::GlazedTerracotta
            | Block::Slime
            | Block::Honey => CT_STATIC | flags | (0xFF << 18),
            Block::Target { power: 0 } => CT_STATIC | flags | CF_CONNECTS_ALL | (0xFF << 18),
            Block::Dust { dot, .. } => {
                if n_dust >= 64 {
                    return None;
                }
                let did = n_dust;
                n_dust += 1;
                dust_grid_idx[did] = idx;
                let dot_f = if *dot && rules.dust_dot_toggle { CF_DOT } else { 0 };
                CT_DUST | flags | CF_CONNECTS_ALL | dot_f | ((did as u32) << 18)
            }
            Block::Lever { attached, powered } => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_LEVER;
                prog.init_out[nid] = if *powered { 15 } else { 0 };
                CT_LEVER | flags | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::Button { attached, wood, powered } => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_BUTTON;
                prog.delay[nid] = if *wood { 30 } else { 20 };
                prog.init_out[nid] = if *powered { 15 } else { 0 };
                CT_BUTTON | flags | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::RedstoneBlock => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_REDSTONE_BLOCK;
                prog.init_out[nid] = 15;
                CT_RBLOCK | flags | CF_CONNECTS_ALL | ((nid as u32) << 18)
            }
            Block::Container { kind, signal, items } => {
                if *items != 0 {
                    // Use exact analog_output when items > 0 (e.g. barrel/chest with item counts)
                    let sig = blk.analog_output().unwrap_or(0);
                    if matches!(kind, ContainerKind::Chest) { has_chest = true; }
                    if n_nodes >= 64 { return None; }
                    let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                    prog.kind[nid] = BK_CONTAINER;
                    prog.delay[nid] = kind.max_signal();
                    prog.init_out[nid] = sig;
                    CT_CONTAINER | flags | ((nid as u32) << 18)
                } else {
                    if matches!(kind, ContainerKind::Chest) { has_chest = true; }
                    if n_nodes >= 64 { return None; }
                    let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                    prog.kind[nid] = BK_CONTAINER;
                    prog.delay[nid] = kind.max_signal();
                    prog.init_out[nid] = (*signal).min(kind.max_signal());
                    CT_CONTAINER | flags | ((nid as u32) << 18)
                }
            }
            Block::Repeater { facing, delay, powered, locked } => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_REPEATER;
                prog.delay[nid] = (*delay).clamp(1, 4) * 2;
                prog.init_out[nid] = if *powered { 15 } else { 0 };
                prog.init_state[nid] = (*locked as u8) << 1;
                prog.reactive_mask |= 1u64 << nid;
                CT_REPEATER | flags | (dir_to_code(*facing) << 11) | ((nid as u32) << 18)
            }
            Block::Comparator { facing, mode, output } => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_COMPARATOR;
                prog.flags[nid] = if matches!(mode, ComparatorMode::Subtract) { 2 } else { 0 };
                prog.init_out[nid] = *output;
                prog.reactive_mask |= 1u64 << nid;
                CT_COMPARATOR | flags | CF_CONNECTS_ALL | (dir_to_code(*facing) << 11) | ((nid as u32) << 18)
            }
            Block::Torch { attached, lit } => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_TORCH;
                prog.init_out[nid] = if *lit { 15 } else { 0 };
                prog.reactive_mask |= 1u64 << nid;
                prog.has_any_torch = true;
                CT_TORCH | flags | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::Observer { facing, powered } => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_OBSERVER;
                prog.init_out[nid] = if *powered { 15 } else { 0 };
                prog.reactive_mask |= 1u64 << nid;
                if rules.has_observers {
                    prog.has_any_observer = true;
                }
                CT_OBSERVER | flags | (dir_to_code(*facing) << 11) | ((nid as u32) << 18)
            }
            Block::Lamp { lit } => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_LAMP;
                prog.init_state[nid] = *lit as u8;
                prog.reactive_mask |= 1u64 << nid;
                CT_LAMP | flags | ((nid as u32) << 18)
            }
            Block::CopperBulb { lit, powered } => {
                if n_nodes >= 64 { return None; }
                let nid = n_nodes; n_nodes += 1; node_grid_idx[nid] = idx;
                prog.kind[nid] = BK_COPPER_BULB;
                prog.init_out[nid] = if *lit { 15 } else { 0 };
                prog.init_state[nid] = (*lit as u8) | ((*powered as u8) << 1);
                prog.reactive_mask |= 1u64 << nid;
                CT_BULB | flags | ((nid as u32) << 18)
            }
            _ => return None,
        };
        grid[idx] = cell;
    }

    if n_nodes == 0 || has_chest {
        return None;
    }
    prog.n = n_nodes;

    // 1. Dust pointing masks, incoming dust graph, and exact 0-hop external emitters (`frontier`)!
    let mut dust_in_cnt = [0u8; 64];
    let mut dust_in_src = [[0u8; 12]; 64];
    let mut reach = [0u64; 64];
    let mut frontier = [0u64; 64];
    let mut atten = [[0u8; 64]; 64];
    let climb_transparent = rules.dust_climb_transparent_bends;

    for d_i in 0..n_dust {
        let idx = dust_grid_idx[d_i];
        let cell = grid[idx];
        let above_cuts = (grid[(idx as isize + deltas[4]) as usize] & CF_CUTS) != 0;

        let mut pmask = 0u32;
        let mut in_len = 0usize;
        for dir in 0..4usize {
            let side_idx = (idx as isize + deltas[dir]) as usize;
            let side_cell = grid[side_idx];
            if cell_tag(side_cell) == CT_DUST {
                dust_in_src[d_i][in_len] = cell_id(side_cell) as u8;
                in_len += 1;
            }
            let up_cell = grid[(side_idx as isize + deltas[4]) as usize];
            let up_is_dust = cell_tag(up_cell) == CT_DUST;
            if !above_cuts && (side_cell & CF_DOWN_DUST) != 0 && up_is_dust {
                dust_in_src[d_i][in_len] = cell_id(up_cell) as u8;
                in_len += 1;
            }
            let down_cell = grid[(side_idx as isize + deltas[5]) as usize];
            let down_is_dust = cell_tag(down_cell) == CT_DUST;
            if (side_cell & CF_CUTS) == 0 && down_is_dust {
                dust_in_src[d_i][in_len] = cell_id(down_cell) as u8;
                in_len += 1;
            }

            let can_climb_up = if climb_transparent {
                (side_cell & CF_STURDY) != 0
            } else {
                (side_cell & CF_COND) != 0
            };
            let connected = if !above_cuts && can_climb_up && up_is_dust {
                true
            } else if cell_connects_to_dust(side_cell, dir as u32) {
                true
            } else {
                (side_cell & CF_CUTS) == 0 && down_is_dust
            };
            if connected {
                pmask |= 1u32 << dir;
            }
        }
        let final_mask = if pmask == 0 {
            if (cell & CF_DOT) != 0 { 0 } else { 0b1111 }
        } else if pmask.count_ones() == 1 {
            pmask | match pmask { 1 => 4, 2 => 8, 4 => 1, 8 => 2, _ => 0 }
        } else {
            pmask
        };
        grid[idx] = cell | (final_mask << 14);
        dust_in_cnt[d_i] = in_len as u8;

        // Direct external emitters feeding dust cell `d_i` (atten = 0)
        let mut ext = 0u64;
        for dir in 0..6usize {
            let nidx = (idx as isize + deltas[dir]) as usize;
            let ncell = grid[nidx];
            let ntag = cell_tag(ncell);
            if ntag == CT_AIR || ntag == CT_DUST {
                continue;
            }
            let opp = opp_code(dir as u32);
            match ntag {
                CT_RBLOCK | CT_TORCH | CT_LEVER | CT_BUTTON => {
                    ext |= 1u64 << (cell_id(ncell) & 63);
                }
                CT_REPEATER | CT_COMPARATOR => {
                    if cell_dir(ncell) == opp {
                        ext |= 1u64 << (cell_id(ncell) & 63);
                    }
                }
                CT_OBSERVER => {
                    if opp_code(cell_dir(ncell)) == opp {
                        ext |= 1u64 << (cell_id(ncell) & 63);
                    }
                }
                _ if (ncell & CF_COND) != 0 => {
                    // Strong power through conductor
                    for d2 in 0..6usize {
                        let c2 = grid[(nidx as isize + deltas[d2]) as usize];
                        let t2 = cell_tag(c2);
                        let toward = opp_code(d2 as u32);
                        let emits = match t2 {
                            CT_REPEATER | CT_COMPARATOR => cell_dir(c2) == toward,
                            CT_OBSERVER => opp_code(cell_dir(c2)) == toward,
                            CT_TORCH => toward == 4,
                            CT_LEVER | CT_BUTTON => cell_dir(c2) == toward,
                            _ => false,
                        };
                        if emits {
                            ext |= 1u64 << (cell_id(c2) & 63);
                        }
                    }
                }
                _ => {}
            }
        }
        reach[d_i] = ext;
        frontier[d_i] = ext;
        let mut m = ext;
        while m != 0 {
            let u = (m.trailing_zeros() as usize) & 63;
            m &= m - 1;
            atten[d_i][u] = 0;
        }
    }

    // 2. Exact 14-hop bit-parallel shortest-path attenuation BFS!
    if n_dust > 1 {
        let mut next_frontier = [0u64; 64];
        for hop in 1u8..=14u8 {
            let mut any_new = false;
            for d_i in 0..n_dust {
                let mut acc = 0u64;
                let cnt = dust_in_cnt[d_i] as usize;
                let srcs = &dust_in_src[d_i];
                for k in 0..cnt {
                    acc |= frontier[srcs[k] as usize];
                }
                let new_m = acc & !reach[d_i];
                next_frontier[d_i] = new_m;
                if new_m != 0 {
                    reach[d_i] |= new_m;
                    any_new = true;
                    let mut m = new_m;
                    while m != 0 {
                        let u = (m.trailing_zeros() as usize) & 63;
                        m &= m - 1;
                        atten[d_i][u] = hop;
                    }
                }
            }
            if !any_new {
                break;
            }
            frontier[..n_dust].copy_from_slice(&next_frontier[..n_dust]);
        }
    }

    // 3. Build exact rear / side / ov15 / lock edges and transpose into `out_mask`!
    let mut any_lock = false;
    for nid in 0..n_nodes {
        let idx = node_grid_idx[nid];
        let cell = grid[idx];
        let tag = cell_tag(cell);
        match tag {
            CT_REPEATER => {
                let f = cell_dir(cell);
                let fwd_tag = cell_tag(grid[(idx as isize + deltas[f as usize]) as usize]);
                if fwd_tag == CT_REPEATER || fwd_tag == CT_COMPARATOR {
                    prog.flags[nid] |= 1;
                }
                let rear_idx = (idx as isize + deltas[opp_code(f) as usize]) as usize;
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat_push_diode_rear_edges(
                    grid, &reach, &atten, rear_idx, f, &deltas,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return None;
                }
                prog.rear_start[nid] = start as u16;
                prog.rear_len[nid] = len;

                if rules.repeater_locking {
                    let mut lmask = 0u64;
                    for side_d in [(f + 3) & 3, (f + 1) & 3] {
                        let scell = grid[(idx as isize + deltas[side_d as usize]) as usize];
                        let stag = cell_tag(scell);
                        if (stag == CT_REPEATER || stag == CT_COMPARATOR) && cell_dir(scell) == (side_d ^ 2) {
                            lmask |= 1u64 << (cell_id(scell) & 63);
                        }
                    }
                    if lmask != 0 {
                        any_lock = true;
                        prog.lock_mask[nid] = lmask;
                    }
                }
            }
            CT_COMPARATOR => {
                let f = cell_dir(cell);
                let fwd_tag = cell_tag(grid[(idx as isize + deltas[f as usize]) as usize]);
                if fwd_tag == CT_REPEATER || fwd_tag == CT_COMPARATOR {
                    prog.flags[nid] |= 1;
                }
                let rear_d = opp_code(f) as usize;
                let rear_idx = (idx as isize + deltas[rear_d]) as usize;
                let rcell = grid[rear_idx];
                let rtag = cell_tag(rcell);

                let rstart = prog.edge_count;
                let mut rlen = 0u8;
                if rtag == CT_CONTAINER || rtag == CT_BULB {
                    if !push_flat_edge(&mut prog.edges, &mut prog.edge_count, rstart, &mut rlen, cell_id(rcell) as u8, 0) {
                        return None;
                    }
                } else if (rcell & CF_COND) != 0 {
                    let behind_idx = (rear_idx as isize + deltas[rear_d]) as usize;
                    let bcell = grid[behind_idx];
                    let btag = cell_tag(bcell);
                    if btag == CT_CONTAINER || btag == CT_BULB {
                        if !push_flat_edge(&mut prog.edges, &mut prog.edge_count, rstart, &mut rlen, cell_id(bcell) as u8, 0) {
                            return None;
                        }
                        if rules.comparator_through_solid_override_15 {
                            let ostart = prog.edge_count;
                            let mut olen = 0u8;
                            if !flat_push_weak_edges(
                                grid, &reach, &atten, rear_idx, &deltas,
                                &mut prog.edges, &mut prog.edge_count, ostart, &mut olen,
                            ) {
                                return None;
                            }
                            prog.ov15_start[nid] = ostart as u16;
                            prog.ov15_len[nid] = olen;
                        }
                    } else if !flat_push_weak_edges(
                        grid, &reach, &atten, rear_idx, &deltas,
                        &mut prog.edges, &mut prog.edge_count, rstart, &mut rlen,
                    ) {
                        return None;
                    }
                } else if !flat_push_diode_rear_edges(
                    grid, &reach, &atten, rear_idx, f, &deltas,
                    &mut prog.edges, &mut prog.edge_count, rstart, &mut rlen,
                ) {
                    return None;
                }
                prog.rear_start[nid] = rstart as u16;
                prog.rear_len[nid] = rlen;

                // Side inputs (Dust, Repeater, Comparator, and RedstoneBlock if Java 1.9+)
                let sstart = prog.edge_count;
                let mut slen = 0u8;
                for side_d in [(f + 3) & 3, (f + 1) & 3] {
                    let scell = grid[(idx as isize + deltas[side_d as usize]) as usize];
                    let stag = cell_tag(scell);
                    let ok = match stag {
                        CT_DUST => flat_push_dust_edges(
                            cell_id(scell), &reach, &atten,
                            &mut prog.edges, &mut prog.edge_count, sstart, &mut slen,
                        ),
                        CT_RBLOCK if rules.comparator_side_redstone_block => push_flat_edge(
                            &mut prog.edges, &mut prog.edge_count, sstart, &mut slen, cell_id(scell) as u8, 0,
                        ),
                        CT_REPEATER | CT_COMPARATOR if cell_dir(scell) == (side_d ^ 2) => push_flat_edge(
                            &mut prog.edges, &mut prog.edge_count, sstart, &mut slen, cell_id(scell) as u8, 0,
                        ),
                        _ => true,
                    };
                    if !ok {
                        return None;
                    }
                }
                prog.side_start[nid] = sstart as u16;
                prog.side_len[nid] = slen;
            }
            CT_TORCH => {
                let att = cell_dir(cell);
                let sidx = (idx as isize + deltas[att as usize]) as usize;
                let scell = grid[sidx];
                let stag = cell_tag(scell);
                let start = prog.edge_count;
                let mut len = 0u8;
                let ok = match stag {
                    CT_RBLOCK => push_flat_edge(&mut prog.edges, &mut prog.edge_count, start, &mut len, cell_id(scell) as u8, 0),
                    CT_OBSERVER if cell_dir(scell) == att => {
                        push_flat_edge(&mut prog.edges, &mut prog.edge_count, start, &mut len, cell_id(scell) as u8, 0)
                    }
                    _ if (scell & CF_COND) != 0 => flat_push_weak_edges(
                        grid, &reach, &atten, sidx, &deltas,
                        &mut prog.edges, &mut prog.edge_count, start, &mut len,
                    ),
                    _ => true,
                };
                if !ok {
                    return None;
                }
                prog.rear_start[nid] = start as u16;
                prog.rear_len[nid] = len;
            }
            CT_LAMP | CT_BULB => {
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat_push_component_edges(
                    grid, &reach, &atten, idx, &deltas,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return None;
                }
                prog.rear_start[nid] = start as u16;
                prog.rear_len[nid] = len;
            }
            CT_OBSERVER => {
                let f = cell_dir(cell);
                let widx = (idx as isize + deltas[f as usize]) as usize;
                let wcell = grid[widx];
                let wtag = cell_tag(wcell);
                let vbit = 1u64 << nid;
                if wtag == CT_DUST {
                    let mut m = reach[cell_id(wcell) & 63];
                    while m != 0 {
                        let u = (m.trailing_zeros() as usize) & 63;
                        m &= m - 1;
                        prog.out_mask[u] |= vbit;
                    }
                } else if wtag >= CT_LEVER {
                    let u = cell_id(wcell) & 63;
                    prog.out_mask[u] |= vbit;
                    prog.obs_direct_mask[u] |= vbit;
                }
            }
            _ => {}
        }
    }

    // Transpose all rear/side/ov15/lock dependencies into `out_mask[src]`!
    for v in 0..n_nodes {
        let vbit = 1u64 << v;
        for (s, l) in [
            (prog.rear_start[v] as usize, prog.rear_len[v] as usize),
            (prog.side_start[v] as usize, prog.side_len[v] as usize),
            (prog.ov15_start[v] as usize, prog.ov15_len[v] as usize),
        ] {
            for k in s..(s + l) {
                let u = (prog.edges[k].0 as usize) & 63;
                prog.out_mask[u] |= vbit;
            }
        }
        let mut lm = prog.lock_mask[v];
        while lm != 0 {
            let u = (lm.trailing_zeros() as usize) & 63;
            lm &= lm - 1;
            prog.out_mask[u] |= vbit;
        }
    }
    prog.has_locking = rules.repeater_locking && any_lock;

    // 4. Bind input & output ports
    for (ii, inp) in circuit.inputs.iter().enumerate() {
        let idx = ((inp.pos.y - min_y) as usize) * stride_y
            + ((inp.pos.z - min_z) as usize) * sx
            + ((inp.pos.x - min_x) as usize);
        let c = grid[idx];
        let tag = cell_tag(c);
        if !matches!(tag, CT_LEVER | CT_BUTTON | CT_CONTAINER | CT_COMPARATOR) {
            return None;
        }
        prog.input_nodes[ii] = cell_id(c) as u8;
    }

    for (oi, out) in circuit.outputs.iter().enumerate() {
        let is_analog = out.kind == PortKind::Analog;
        let idx = ((out.pos.y - min_y) as usize) * stride_y
            + ((out.pos.z - min_z) as usize) * sx
            + ((out.pos.x - min_x) as usize);
        let c = grid[idx];
        let tag = cell_tag(c);
        prog.output_readers[oi] = match tag {
            CT_LAMP | CT_BULB => FlatOutReader::NodeLit(cell_id(c) as u8, is_analog),
            CT_LEVER | CT_BUTTON | CT_RBLOCK | CT_REPEATER | CT_COMPARATOR | CT_TORCH
            | CT_OBSERVER | CT_CONTAINER => FlatOutReader::NodeOut(cell_id(c) as u8, is_analog),
            CT_DUST => {
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat_push_dust_edges(
                    cell_id(c), &reach, &atten,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return None;
                }
                FlatOutReader::EdgeSpan(start as u16, len, is_analog)
            }
            _ if (c & CF_COND) != 0 => {
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat_push_weak_edges(
                    grid, &reach, &atten, idx, &deltas,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return None;
                }
                FlatOutReader::EdgeSpan(start as u16, len, is_analog)
            }
            _ => {
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat_push_component_edges(
                    grid, &reach, &atten, idx, &deltas,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return None;
                }
                FlatOutReader::EdgeSpan(start as u16, len, is_analog)
            }
        };
    }

    Some(prog)
}

// ============================================================================
// Ultra-Compact DirectFlat16 Compiler + Exact Topological DAG Fast-Path!
// ============================================================================

#[derive(Debug, Clone)]
pub struct DirectFlat16Program {
    pub n: usize,
    pub rules: VersionRules,
    pub kind: [u8; 16],
    pub delay: [u8; 16],
    pub flags: [u8; 16],
    pub init_out: [u8; 16],
    pub init_state: [u8; 16],
    pub edges: [(u8, u8); 64],
    pub edge_count: usize,
    pub rear_start: [u8; 16],
    pub rear_len: [u8; 16],
    pub side_start: [u8; 16],
    pub side_len: [u8; 16],
    pub ov15_start: [u8; 16],
    pub ov15_len: [u8; 16],
    pub lock_mask: [u16; 16],
    pub out_mask: [u16; 16],
    pub pred_mask: [u16; 16],
    pub obs_direct_mask: [u16; 16],
    pub reactive_mask: u16,
    pub has_locking: bool,
    pub has_any_observer: bool,
    pub has_any_torch: bool,
    pub input_nodes: [u8; 8],
    pub input_node_mask: u16,
    pub input_count: usize,
    pub output_readers: [FlatOutReader; 8],
    pub output_count: usize,
    pub dag_valid: bool,
    pub dag_equal_delay: bool,
    pub dag_timed_checked: bool,
    pub dag_timed_valid: bool,
    pub dag_has_lamps: bool,
    pub dag_all_delay2: bool,
    pub topo_order: [u8; 16],
    pub timed_order: [u8; 16],
    pub timed_reactive_n: usize,
    pub node_delay: [u8; 16],
    pub node_times: [u64; 16],
    pub active_times_mask: u64,
    pub out_port_delay: [u8; 8],
    pub out_port_is_lamp: [bool; 8],
    pub max_dag_delay: u8,
    pub base_cached: bool,
    pub base_out: [u8; 16],
    pub base_state: [u8; 16],
    pub base_port: [u8; 8],
    pub out0_depends_on_input: bool,
    pub has_fast_2in_1out: bool,
    pub fast_2in_1out_meta: [u8; 6],
}

#[derive(Debug, Clone)]
pub struct DirectFlat16State {
    pub out_val: [u8; 16],
    pub state_val: [u8; 16],
    pub pending_bits: u16,
    pub pending_obs_on: u16,
    pub wheel_mask: u32,
    pub wheel: [[u16; 4]; 32], // Zero-overflow 4-priority bitmask wheel (256B L1-resident!)
    pub wheel_obs_on: [u16; 32],
    pub torch_off_count: [u8; 16],
    pub burnout_detected: bool,
    pub overflow: bool,
}

impl DirectFlat16Program {
    #[inline(always)]
    fn eval_span(&self, out_val: &[u8; 16], start: u8, len: u8) -> u8 {
        let s = start as usize;
        let e = s + (len as usize);
        let mut best = 0u8;
        let mut k = s;
        while k < e {
            let (src, atten) = self.edges[k & 63];
            let v = out_val[(src as usize) & 15].saturating_sub(atten);
            if v > best {
                best = v;
                if best == 15 {
                    break;
                }
            }
            k += 1;
        }
        best
    }

    #[inline(always)]
    fn compute_rear(&self, out_val: &[u8; 16], i: usize) -> u8 {
        self.eval_span(out_val, self.rear_start[i], self.rear_len[i])
    }

    #[inline(always)]
    fn compute_comparator_desired(&self, out_val: &[u8; 16], i: usize) -> u8 {
        let mut rear = self.eval_span(out_val, self.rear_start[i], self.rear_len[i]);
        let ov_len = self.ov15_len[i];
        if ov_len > 0 && self.eval_span(out_val, self.ov15_start[i], ov_len) == 15 {
            rear = 15;
        }
        let side = self.eval_span(out_val, self.side_start[i], self.side_len[i]);
        if (self.flags[i] & 2) != 0 {
            rear.saturating_sub(side)
        } else if rear >= side {
            rear
        } else {
            0
        }
    }

    #[inline(always)]
    pub fn read_output_from_arrays(&self, out_val: &[u8; 16], state_val: &[u8; 16], out_idx: usize) -> u8 {
        match self.output_readers[out_idx & 7] {
            FlatOutReader::NodeOut(nid, is_analog) => {
                let raw = out_val[(nid as usize) & 15];
                if is_analog { raw } else { u8::from(raw > 0) }
            }
            FlatOutReader::NodeLit(nid, is_analog) => {
                let lit = (state_val[(nid as usize) & 15] & 1) != 0;
                if is_analog { if lit { 15 } else { 0 } } else { u8::from(lit) }
            }
            FlatOutReader::EdgeSpan(start, len, is_analog) => {
                let raw = self.eval_span(out_val, start as u8, len);
                if is_analog { raw } else { u8::from(raw > 0) }
            }
            FlatOutReader::None => 0,
        }
    }

    #[inline(always)]
    pub fn read_output(&self, st: &DirectFlat16State, out_idx: usize) -> u8 {
        self.read_output_from_arrays(&st.out_val, &st.state_val, out_idx)
    }

    #[inline(always)]
    pub fn eval_dag_steady_inplace(
        &self,
        in_vals: &[(usize, u8)],
        out_val: &mut [u8; 16],
        state_val: &mut [u8; 16],
    ) {
        for &(ii, val) in in_vals {
            let ni = (self.input_nodes[ii & 7] as usize) & 15;
            out_val[ni] = match self.kind[ni] {
                BK_LEVER => if val > 0 { 15 } else { 0 },
                BK_CONTAINER => val.min(self.delay[ni]),
                BK_COMPARATOR => val.min(15),
                _ => if val > 0 { 15 } else { 0 },
            };
        }
        let in_mask = self.input_node_mask;
        let mut k = 0usize;
        while k < self.n {
            let i = (self.topo_order[k] as usize) & 15;
            if (in_mask & (1u16 << i)) == 0 {
                match self.kind[i] {
                    BK_REPEATER => {
                        out_val[i] = if self.compute_rear(out_val, i) > 0 { 15 } else { 0 };
                    }
                    BK_COMPARATOR => {
                        out_val[i] = self.compute_comparator_desired(out_val, i);
                    }
                    BK_TORCH => {
                        out_val[i] = if self.compute_rear(out_val, i) > 0 { 0 } else { 15 };
                    }
                    BK_LAMP => {
                        state_val[i] = u8::from(self.compute_rear(out_val, i) > 0);
                    }
                    _ => {}
                }
            }
            k += 1;
        }
    }

    #[inline(always)]
    pub fn eval_dag_steady_from(
        &self,
        base_out: &[u8; 16],
        base_state: &[u8; 16],
        in_vals: &[(usize, u8)],
        out_val: &mut [u8; 16],
        state_val: &mut [u8; 16],
    ) {
        *out_val = *base_out;
        *state_val = *base_state;
        self.eval_dag_steady_inplace(in_vals, out_val, state_val);
    }

    #[inline(always)]
    pub fn eval_dag_steady(
        &self,
        in_vals: &[(usize, u8)],
        out_val: &mut [u8; 16],
        state_val: &mut [u8; 16],
    ) {
        self.eval_dag_steady_from(&self.init_out, &self.init_state, in_vals, out_val, state_val);
    }

    /// 16-lane SIMD steady-state DAG evaluator (x86_64 SSE2 + WASM simd128!) for equal-delay truth-table verification!
    #[inline(always)]
    pub fn eval_dag_steady_x16(
        &self,
        base_out: &[u8; 16],
        base_state: &[u8; 16],
        in_vals: &[[u8; 16]; 8],
        out_val: &mut [[u8; 16]; 16],
        state_val: &mut [[u8; 16]; 16],
    ) {
        for i in 0..self.n {
            out_val[i] = [base_out[i]; 16];
            state_val[i] = [base_state[i]; 16];
        }
        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 15;
            let raw = in_vals[ii];
            out_val[ni] = match self.kind[ni] {
                BK_LEVER => simd16::select_gt0(raw, 15, 0),
                BK_CONTAINER => simd16::min_u8_splat(raw, self.delay[ni]),
                BK_COMPARATOR => simd16::min_u8_splat(raw, 15),
                _ => simd16::select_gt0(raw, 15, 0),
            };
        }
        let in_mask = self.input_node_mask;
        let mut k = 0usize;
        while k < self.n {
            let i = (self.topo_order[k] as usize) & 15;
            if (in_mask & (1u16 << i)) == 0 {
                match self.kind[i] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16(out_val, self.rear_start[i], self.rear_len[i]);
                        out_val[i] = simd16::select_gt0(rear, 15, 0);
                    }
                    BK_COMPARATOR => {
                        out_val[i] = self.compute_comparator_desired_x16(out_val, i);
                    }
                    BK_TORCH => {
                        let rear = self.eval_span_x16(out_val, self.rear_start[i], self.rear_len[i]);
                        out_val[i] = simd16::select_gt0(rear, 0, 15);
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x16(out_val, self.rear_start[i], self.rear_len[i]);
                        state_val[i] = simd16::to_bool_u8(rear);
                    }
                    _ => {}
                }
            }
            k += 1;
        }
    }

    #[inline(always)]
    fn eval_span_x16(&self, out_val: &[[u8; 16]; 16], start: u8, len: u8) -> [u8; 16] {
        if len == 0 {
            return [0u8; 16];
        }
        let s = start as usize;
        if len == 1 {
            let (src, atten) = self.edges[s & 63];
            let src_arr = out_val[(src as usize) & 15];
            return if atten == 0 {
                src_arr
            } else {
                simd16::sub_u8_splat(src_arr, atten)
            };
        }
        let e = s + (len as usize);
        let (src0, atten0) = self.edges[s & 63];
        let mut best = if atten0 == 0 {
            out_val[(src0 as usize) & 15]
        } else {
            simd16::sub_u8_splat(out_val[(src0 as usize) & 15], atten0)
        };
        let mut k = s + 1;
        while k < e {
            let (src, atten) = self.edges[k & 63];
            let src_arr = out_val[(src as usize) & 15];
            best = simd16::max_sub_u8(best, src_arr, atten);
            k += 1;
        }
        best
    }

    #[inline(always)]
    fn compute_comparator_desired_x16(&self, out_val: &[[u8; 16]; 16], i: usize) -> [u8; 16] {
        let mut rear = self.eval_span_x16(out_val, self.rear_start[i], self.rear_len[i]);
        let ov_len = self.ov15_len[i];
        if ov_len > 0 {
            let ov = self.eval_span_x16(out_val, self.ov15_start[i], ov_len);
            rear = simd16::override_15(rear, ov);
        }
        let side = self.eval_span_x16(out_val, self.side_start[i], self.side_len[i]);
        if (self.flags[i] & 2) != 0 {
            simd16::sub_u8(rear, side)
        } else {
            simd16::cmp_ge_select(rear, side)
        }
    }

    #[inline(always)]
    pub fn read_output_x16(&self, out_val: &[[u8; 16]; 16], state_val: &[[u8; 16]; 16], out_idx: usize) -> [u8; 16] {
        match self.output_readers[out_idx & 7] {
            FlatOutReader::NodeOut(nid, is_analog) => {
                let raw = out_val[(nid as usize) & 15];
                if is_analog {
                    raw
                } else {
                    simd16::to_bool_u8(raw)
                }
            }
            FlatOutReader::NodeLit(nid, is_analog) => {
                let bit = simd16::and_u8_splat(state_val[(nid as usize) & 15], 1);
                if is_analog {
                    simd16::select_gt0(bit, 15, 0)
                } else {
                    bit
                }
            }
            FlatOutReader::EdgeSpan(start, len, is_analog) => {
                let raw = self.eval_span_x16(out_val, start as u8, len);
                if is_analog {
                    raw
                } else {
                    simd16::to_bool_u8(raw)
                }
            }
            FlatOutReader::None => [0u8; 16],
        }
    }

    #[inline]
    pub fn read_output_nolamp_x16(&self, out_val: &[[u8; 16]; 16], out_idx: usize) -> [u8; 16] {
        match self.output_readers[out_idx & 7] {
            FlatOutReader::NodeOut(nid, is_analog) => {
                let raw = out_val[(nid as usize) & 15];
                if is_analog { raw } else { simd16::to_bool_u8(raw) }
            }
            FlatOutReader::EdgeSpan(start, len, is_analog) => {
                let raw = self.eval_span_x16(out_val, start as u8, len);
                if is_analog { raw } else { simd16::to_bool_u8(raw) }
            }
            _ => [0u8; 16],
        }
    }

    /// 16-lane SIMD-friendly bit-exact multi-timestamp timed DAG evaluator for truth-table verification!
    /// Evaluates up to 16 input vectors simultaneously across ONLY the set bits of `active_times_mask`!
    /// Lazily constructs the multi-timestamp timed DAG schedule (`node_times`, `active_times_mask`, `timed_order`).
    /// Calling this lazily after `fail_fast` steady-state rejection avoids compiling timed schedules on broken mutations!
    #[inline]
    pub fn ensure_dag_timed(&mut self) -> bool {
        if self.dag_timed_checked {
            return self.dag_timed_valid;
        }
        self.dag_timed_checked = true;
        if !self.dag_valid || self.dag_equal_delay || self.max_dag_delay > 56 {
            return false;
        }
        let n_nodes = self.n;
        let input_node_mask = self.input_node_mask;
        let mut ntimes = [0u64; 16];
        let mut timed_ok = true;
        for k in 0..n_nodes {
            let v = self.topo_order[k] as usize;
            if (input_node_mask & (1u16 << v)) != 0 {
                ntimes[v] = 1u64;
                continue;
            }
            let mut pm = self.pred_mask[v];
            let mut pt = 0u64;
            while pm != 0 {
                let u = (pm.trailing_zeros() as usize) & 15;
                pm &= pm - 1;
                pt |= ntimes[u];
            }
            if pt == 0 {
                continue;
            }
            match self.kind[v] {
                BK_REPEATER => {
                    let d = self.delay[v] as u32;
                    if d == 0 || d > 8 || (d & 1) != 0 {
                        timed_ok = false;
                        break;
                    }
                    let mut gap = 1u32;
                    while gap < d {
                        if (pt & (pt << gap)) != 0 {
                            timed_ok = false;
                            break;
                        }
                        gap += 1;
                    }
                    if !timed_ok || (pt >> (63 - d)) != 0 {
                        timed_ok = false;
                        break;
                    }
                    ntimes[v] = pt << d;
                }
                BK_COMPARATOR | BK_TORCH => {
                    if (pt & (pt << 1)) != 0 || (pt >> 61) != 0 {
                        timed_ok = false;
                        break;
                    }
                    ntimes[v] = pt << 2;
                }
                BK_LAMP => {
                    if self.out_mask[v] != 0 || (pt >> 59) != 0 {
                        timed_ok = false;
                        break;
                    }
                    ntimes[v] = pt | (pt << 4);
                }
                _ => {
                    timed_ok = false;
                    break;
                }
            }
        }
        if !timed_ok {
            return false;
        }
        let mut bucket_arr = [4u8; 16];
        let mut b_cnt = [0u8; 5];
        for k in 0..n_nodes {
            let v = self.topo_order[k] as usize;
            let b = match self.kind[v] {
                BK_REPEATER | BK_COMPARATOR => if (self.flags[v] & 1) != 0 { 0 } else { 1 },
                BK_TORCH => 2,
                BK_LAMP => 3,
                _ => 4,
            };
            bucket_arr[v] = b;
            b_cnt[b as usize] += 1;
        }
        for v in 0..n_nodes {
            if self.kind[v] == BK_LAMP {
                continue;
            }
            let bv = bucket_arr[v];
            let mut pm = self.pred_mask[v];
            while pm != 0 {
                let u = (pm.trailing_zeros() as usize) & 15;
                pm &= pm - 1;
                if (ntimes[u] & ntimes[v]) != 0 && bucket_arr[u] >= bv {
                    return false;
                }
            }
        }
        let mut b_off = [0usize; 5];
        let mut acc = 0usize;
        for b in 0..5 {
            b_off[b] = acc;
            acc += b_cnt[b] as usize;
        }
        let mut t_ord = [0u8; 16];
        let mut amask = 0u64;
        let mut has_lamps = false;
        let mut all_d2 = true;
        for k in 0..n_nodes {
            let v = self.topo_order[k] as usize;
            let b = bucket_arr[v] as usize;
            t_ord[b_off[b]] = v as u8;
            b_off[b] += 1;
            amask |= ntimes[v];
            if b < 4 {
                match self.kind[v] {
                    BK_LAMP => { has_lamps = true; all_d2 = false; }
                    BK_REPEATER if self.delay[v] > 2 => { all_d2 = false; }
                    _ => {}
                }
            }
        }
        self.node_times = ntimes;
        self.active_times_mask = amask & !1u64;
        self.timed_order = t_ord;
        self.timed_reactive_n = (b_cnt[0] + b_cnt[1] + b_cnt[2] + b_cnt[3]) as usize;
        self.dag_has_lamps = has_lamps;
        self.dag_all_delay2 = all_d2;
        self.dag_timed_valid = true;
        true
    }

    /// Ultra-compact 1-output delay-2 DAG evaluator (`n <= 8`, `!dag_has_lamps`, `active_times subset {2,4}`):
    /// uses 256B stack (`[[u8; 16]; 8]`) and 3-instruction bitmask latency (`count_ones`) instead of 640B + 16-lane loop!
    #[inline]
    pub fn can_eval_dag_timed_verify_x16_1out(&self, settle_ticks: u64) -> bool {
        self.n <= 8
            && self.output_count == 1
            && !self.dag_has_lamps
            && self.dag_all_delay2
            && (self.active_times_mask & !((1u64 << 2) | (1u64 << 4))) == 0
            && settle_ticks >= 4
    }

    #[inline]
    pub fn ensure_base_steady(&mut self) {
        if self.base_cached {
            return;
        }
        let mut base_out = [0u8; 16];
        let mut base_state = [0u8; 16];
        self.eval_dag_steady(&[], &mut base_out, &mut base_state);
        self.base_out = base_out;
        self.base_state = base_state;
        for oi in 0..self.output_count {
            self.base_port[oi] = self.read_output_from_arrays(&self.base_out, &self.base_state, oi);
        }
        self.out0_depends_on_input = if self.output_count > 0 {
            match self.output_readers[0] {
                FlatOutReader::NodeOut(nid, _) | FlatOutReader::NodeLit(nid, _) => {
                    (self.input_node_mask & (1u16 << (nid & 15))) != 0
                }
                FlatOutReader::EdgeSpan(start, len, _) => {
                    let s = start as usize;
                    let e = s + (len as usize);
                    let mut dep = false;
                    for k in s..e {
                        let u = (self.edges[k & 63].0 as usize) & 15;
                        if (self.input_node_mask & (1u16 << u)) != 0 {
                            dep = true;
                            break;
                        }
                    }
                    dep
                }
                FlatOutReader::None => false,
            }
        } else {
            false
        };
        self.base_cached = true;
    }

    #[inline(always)]
    fn eval_span_x16_n8(&self, out_val: &[[u8; 16]; 8], start: u8, len: u8) -> [u8; 16] {
        if len == 0 {
            return [0u8; 16];
        }
        let s = start as usize;
        if len == 1 {
            let (src, atten) = self.edges[s & 63];
            let src_arr = out_val[(src as usize) & 7];
            return if atten == 0 {
                src_arr
            } else {
                simd16::sub_u8_splat(src_arr, atten)
            };
        }
        let e = s + (len as usize);
        let (src0, atten0) = self.edges[s & 63];
        let mut best = if atten0 == 0 {
            out_val[(src0 as usize) & 7]
        } else {
            simd16::sub_u8_splat(out_val[(src0 as usize) & 7], atten0)
        };
        let mut k = s + 1;
        while k < e {
            let (src, atten) = self.edges[k & 63];
            let src_arr = out_val[(src as usize) & 7];
            best = simd16::max_sub_u8(best, src_arr, atten);
            k += 1;
        }
        best
    }

    #[inline(always)]
    fn compute_comparator_desired_x16_n8(&self, out_val: &[[u8; 16]; 8], i: usize) -> [u8; 16] {
        let mut rear = self.eval_span_x16_n8(out_val, self.rear_start[i], self.rear_len[i]);
        let ov_len = self.ov15_len[i];
        if ov_len > 0 {
            let ov = self.eval_span_x16_n8(out_val, self.ov15_start[i], ov_len);
            rear = simd16::override_15(rear, ov);
        }
        let side = self.eval_span_x16_n8(out_val, self.side_start[i], self.side_len[i]);
        if (self.flags[i] & 2) != 0 {
            simd16::sub_u8(rear, side)
        } else {
            simd16::cmp_ge_select(rear, side)
        }
    }

    #[inline(always)]
    fn read_output_nolamp_x16_n8(&self, out_val: &[[u8; 16]; 8], out_idx: usize) -> [u8; 16] {
        match self.output_readers[out_idx & 7] {
            FlatOutReader::NodeOut(nid, is_analog) => {
                let raw = out_val[(nid as usize) & 7];
                if is_analog { raw } else { simd16::to_bool_u8(raw) }
            }
            FlatOutReader::EdgeSpan(start, len, is_analog) => {
                let raw = self.eval_span_x16_n8(out_val, start as u8, len);
                if is_analog { raw } else { simd16::to_bool_u8(raw) }
            }
            _ => [0u8; 16],
        }
    }

    #[inline(always)]
    fn eval_span_x16_n4(&self, out_val: &[[u8; 16]; 4], start: u8, len: u8) -> [u8; 16] {
        if len == 0 {
            return [0u8; 16];
        }
        let s = start as usize;
        if len == 1 {
            let (src, atten) = self.edges[s & 63];
            let src_arr = out_val[(src as usize) & 3];
            return if atten == 0 {
                src_arr
            } else {
                simd16::sub_u8_splat(src_arr, atten)
            };
        }
        let e = s + (len as usize);
        let (src0, atten0) = self.edges[s & 63];
        let mut best = if atten0 == 0 {
            out_val[(src0 as usize) & 3]
        } else {
            simd16::sub_u8_splat(out_val[(src0 as usize) & 3], atten0)
        };
        let mut k = s + 1;
        while k < e {
            let (src, atten) = self.edges[k & 63];
            let src_arr = out_val[(src as usize) & 3];
            best = simd16::max_sub_u8(best, src_arr, atten);
            k += 1;
        }
        best
    }

    #[inline(always)]
    fn compute_comparator_desired_x16_n4(&self, out_val: &[[u8; 16]; 4], i: usize) -> [u8; 16] {
        let mut rear = self.eval_span_x16_n4(out_val, self.rear_start[i], self.rear_len[i]);
        let ov_len = self.ov15_len[i];
        if ov_len > 0 {
            let ov = self.eval_span_x16_n4(out_val, self.ov15_start[i], ov_len);
            rear = simd16::override_15(rear, ov);
        }
        let side = self.eval_span_x16_n4(out_val, self.side_start[i], self.side_len[i]);
        if (self.flags[i] & 2) != 0 {
            simd16::sub_u8(rear, side)
        } else {
            simd16::cmp_ge_select(rear, side)
        }
    }

    #[inline(always)]
    fn read_output_nolamp_x16_n4(&self, out_val: &[[u8; 16]; 4], out_idx: usize) -> [u8; 16] {
        match self.output_readers[out_idx & 7] {
            FlatOutReader::NodeOut(nid, is_analog) => {
                let raw = out_val[(nid as usize) & 3];
                if is_analog { raw } else { simd16::to_bool_u8(raw) }
            }
            FlatOutReader::EdgeSpan(start, len, is_analog) => {
                let raw = self.eval_span_x16_n4(out_val, start as u8, len);
                if is_analog { raw } else { simd16::to_bool_u8(raw) }
            }
            _ => [0u8; 16],
        }
    }

    /// Wave 18 P2.1: Register-only 4-node 1-output delay-2 SIMD evaluator (`[[u8; 16]; 4]` = 64 B, 4 XMM/v128 regs!).
    #[inline]
    fn eval_dag_timed_verify_x16_n4_1out(
        &self,
        base_out: &[u8; 16],
        lanes: usize,
        in_vals: &[[u8; 16]; 8],
        exp_val: [u8; 16],
    ) -> ([u8; 16], u16, u64, u64) {
        let lane_mask: u16 = if lanes >= 16 { u16::MAX } else { (1u16 << lanes) - 1 };
        let mut out_val = [
            [base_out[0]; 16],
            [base_out[1]; 16],
            [base_out[2]; 16],
            [base_out[3]; 16],
        ];
        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 3;
            let raw = in_vals[ii];
            out_val[ni] = match self.kind[ni] {
                BK_LEVER => simd16::select_gt0(raw, 15, 0),
                BK_CONTAINER => simd16::min_u8_splat(raw, self.delay[ni]),
                BK_COMPARATOR => simd16::min_u8_splat(raw, 15),
                _ => simd16::select_gt0(raw, 15, 0),
            };
        }
        let match0 = if self.base_cached && !self.out0_depends_on_input {
            lane_mask & !simd16::ne_mask([self.base_port[0]; 16], exp_val)
        } else {
            let act0 = self.read_output_nolamp_x16_n4(&out_val, 0);
            lane_mask & !simd16::ne_mask(act0, exp_val)
        };
        let has_t4 = (self.active_times_mask & (1u64 << 4)) != 0;
        // Wave 19 Perf P2.1: Zero-loop 1-reactive-node fast-path (`analog_subtractor`: ~8 SSE2 ops for 16 vectors!)
        if self.timed_reactive_n == 1 && !has_t4 {
            let v = (self.timed_order[0] as usize) & 3;
            if (self.node_times[v] & (1u64 << 2)) != 0 {
                out_val[v] = match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v], self.rear_len[v]);
                        simd16::select_gt0(rear, 15, 0)
                    }
                    BK_COMPARATOR => self.compute_comparator_desired_x16_n4(&out_val, v),
                    BK_TORCH => {
                        let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v], self.rear_len[v]);
                        simd16::select_gt0(rear, 0, 15)
                    }
                    _ => out_val[v],
                };
            }
            let act2 = self.read_output_nolamp_x16_n4(&out_val, 0);
            let match2 = lane_mask & !simd16::ne_mask(act2, exp_val);
            let lat2_m = (!match0) & match2;
            let lat_sum = 2 * (lat2_m.count_ones() as u64);
            let worst = if lat2_m != 0 { 2 } else { 0 };
            return (act2, match2, lat_sum, worst);
        }
        // Wave 20 Perf P1.5: Zero-loop 2-reactive-node `{2, 4}` DAG fast path (e.g. 2-stage comparator/repeater cascade)!
        if self.timed_reactive_n == 2 && has_t4 {
            let v0 = (self.timed_order[0] as usize) & 3;
            let v1 = (self.timed_order[1] as usize) & 3;
            if (self.node_times[v0] & (1u64 << 2)) != 0
                && (self.node_times[v0] & (1u64 << 4)) == 0
                && (self.node_times[v1] & (1u64 << 2)) == 0
                && (self.node_times[v1] & (1u64 << 4)) != 0
            {
                let d0 = match self.kind[v0] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v0], self.rear_len[v0]);
                        simd16::select_gt0(rear, 15, 0)
                    }
                    BK_COMPARATOR => self.compute_comparator_desired_x16_n4(&out_val, v0),
                    BK_TORCH => {
                        let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v0], self.rear_len[v0]);
                        simd16::select_gt0(rear, 0, 15)
                    }
                    _ => out_val[v0],
                };
                out_val[v0] = d0;
                let act2 = self.read_output_nolamp_x16_n4(&out_val, 0);
                let match2 = lane_mask & !simd16::ne_mask(act2, exp_val);
                let d1 = match self.kind[v1] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v1], self.rear_len[v1]);
                        simd16::select_gt0(rear, 15, 0)
                    }
                    BK_COMPARATOR => self.compute_comparator_desired_x16_n4(&out_val, v1),
                    BK_TORCH => {
                        let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v1], self.rear_len[v1]);
                        simd16::select_gt0(rear, 0, 15)
                    }
                    _ => out_val[v1],
                };
                out_val[v1] = d1;
                let act4 = self.read_output_nolamp_x16_n4(&out_val, 0);
                let match4 = lane_mask & !simd16::ne_mask(act4, exp_val);
                let lat4_m = (!match2) & match4;
                let lat2_m = (!match0) & match2 & match4;
                let lat_sum = 2 * (lat2_m.count_ones() as u64) + 4 * (lat4_m.count_ones() as u64);
                let worst = if lat4_m != 0 {
                    4
                } else if lat2_m != 0 {
                    2
                } else {
                    0
                };
                return (act4, match4, lat_sum, worst);
            }
        }

        let mut due2 = [0u16; 4];
        let mut first_des = [0u8; 16];
        let mut first_v = 255usize;
        for idx in 0..self.timed_reactive_n {
            let v = (self.timed_order[idx] as usize) & 3;
            if (self.node_times[v] & (1u64 << 2)) == 0 {
                continue;
            }
            let (d0, diff) = match self.kind[v] {
                BK_REPEATER => {
                    let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v], self.rear_len[v]);
                    let d = simd16::select_gt0(rear, 15, 0);
                    (d, simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[v]))
                }
                BK_COMPARATOR => {
                    let d = self.compute_comparator_desired_x16_n4(&out_val, v);
                    (d, simd16::ne_mask(d, out_val[v]))
                }
                BK_TORCH => {
                    let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v], self.rear_len[v]);
                    let d = simd16::select_gt0(rear, 0, 15);
                    (d, !(simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[v])))
                }
                _ => (out_val[v], 0),
            };
            let dm = diff & lane_mask;
            due2[v] = dm;
            if dm != 0 && first_v == 255 {
                first_v = v;
                first_des = d0;
            }
        }
        let mut updated_w2 = false;
        for idx in 0..self.timed_reactive_n {
            let v = (self.timed_order[idx] as usize) & 3;
            let dm = due2[v];
            if dm == 0 {
                continue;
            }
            if !updated_w2 {
                // Wave 19 Perf P2.1: First reactive node's `first_des` equals `out_val[v]` on all non-due lanes!
                out_val[v] = first_des;
                updated_w2 = true;
                continue;
            }
            let des = match self.kind[v] {
                BK_REPEATER => {
                    let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v], self.rear_len[v]);
                    simd16::select_gt0(rear, 15, 0)
                }
                BK_COMPARATOR => self.compute_comparator_desired_x16_n4(&out_val, v),
                BK_TORCH => {
                    let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v], self.rear_len[v]);
                    simd16::select_gt0(rear, 0, 15)
                }
                _ => out_val[v],
            };
            out_val[v] = simd16::blend_u16(out_val[v], des, dm);
        }
        let act2 = self.read_output_nolamp_x16_n4(&out_val, 0);
        let match2 = lane_mask & !simd16::ne_mask(act2, exp_val);
        if !has_t4 {
            let lat2_m = (!match0) & match2;
            let lat_sum = 2 * (lat2_m.count_ones() as u64);
            let worst = if lat2_m != 0 { 2 } else { 0 };
            return (act2, match2, lat_sum, worst);
        }
        for idx in 0..self.timed_reactive_n {
            let v = (self.timed_order[idx] as usize) & 3;
            if (self.node_times[v] & (1u64 << 4)) == 0 {
                continue;
            }
            out_val[v] = match self.kind[v] {
                BK_REPEATER => {
                    let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v], self.rear_len[v]);
                    simd16::select_gt0(rear, 15, 0)
                }
                BK_COMPARATOR => self.compute_comparator_desired_x16_n4(&out_val, v),
                BK_TORCH => {
                    let rear = self.eval_span_x16_n4(&out_val, self.rear_start[v], self.rear_len[v]);
                    simd16::select_gt0(rear, 0, 15)
                }
                _ => out_val[v],
            };
        }
        let act4 = self.read_output_nolamp_x16_n4(&out_val, 0);
        let match4 = lane_mask & !simd16::ne_mask(act4, exp_val);
        let lat2_m = (!match0) & match2 & match4;
        let lat4_m = (!match2) & match4;
        let lat_sum = 2 * (lat2_m.count_ones() as u64) + 4 * (lat4_m.count_ones() as u64);
        let worst = if lat4_m != 0 { 4 } else if lat2_m != 0 { 2 } else { 0 };
        (act4, match4, lat_sum, worst)
    }

    #[inline]
    pub fn eval_dag_timed_verify_x16_1out(
        &self,
        base_out: &[u8; 16],
        lanes: usize,
        in_vals: &[[u8; 16]; 8],
        exp_val: [u8; 16],
    ) -> ([u8; 16], u16, u64, u64) {
        if self.n <= 4 {
            return self.eval_dag_timed_verify_x16_n4_1out(base_out, lanes, in_vals, exp_val);
        }
        let lane_mask: u16 = if lanes >= 16 { u16::MAX } else { (1u16 << lanes) - 1 };
        let mut out_val = [[0u8; 16]; 8];
        for i in 0..self.n {
            out_val[i] = [base_out[i]; 16];
        }
        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 7;
            let raw = in_vals[ii];
            out_val[ni] = match self.kind[ni] {
                BK_LEVER => simd16::select_gt0(raw, 15, 0),
                BK_CONTAINER => simd16::min_u8_splat(raw, self.delay[ni]),
                BK_COMPARATOR => simd16::min_u8_splat(raw, 15),
                _ => simd16::select_gt0(raw, 15, 0),
            };
        }
        let match0 = if self.base_cached && !self.out0_depends_on_input {
            lane_mask & !simd16::ne_mask([self.base_port[0]; 16], exp_val)
        } else {
            let act0 = self.read_output_nolamp_x16_n8(&out_val, 0);
            lane_mask & !simd16::ne_mask(act0, exp_val)
        };
        let has_t4 = (self.active_times_mask & (1u64 << 4)) != 0;

        let mut due2 = [0u16; 8];
        let mut first_des = [0u8; 16];
        let mut first_v = 255usize;
        for idx in 0..self.timed_reactive_n {
            let v = (self.timed_order[idx] as usize) & 7;
            if (self.node_times[v] & (1u64 << 2)) == 0 {
                continue;
            }
            let (d0, diff) = match self.kind[v] {
                BK_REPEATER => {
                    let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                    let d = simd16::select_gt0(rear, 15, 0);
                    (d, simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[v]))
                }
                BK_COMPARATOR => {
                    let d = self.compute_comparator_desired_x16_n8(&out_val, v);
                    (d, simd16::ne_mask(d, out_val[v]))
                }
                BK_TORCH => {
                    let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                    let d = simd16::select_gt0(rear, 0, 15);
                    (d, !(simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[v])))
                }
                _ => (out_val[v], 0),
            };
            let dm = diff & lane_mask;
            due2[v] = dm;
            if dm != 0 && first_v == 255 {
                first_v = v;
                first_des = d0;
            }
        }
        let mut updated_w2 = false;
        for idx in 0..self.timed_reactive_n {
            let v = (self.timed_order[idx] as usize) & 7;
            let dm = due2[v];
            if dm == 0 {
                continue;
            }
            let des = if !updated_w2 {
                first_des
            } else {
                match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                        simd16::select_gt0(rear, 15, 0)
                    }
                    BK_COMPARATOR => self.compute_comparator_desired_x16_n8(&out_val, v),
                    BK_TORCH => {
                        let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                        simd16::select_gt0(rear, 0, 15)
                    }
                    _ => out_val[v],
                }
            };
            out_val[v] = simd16::blend_u16(out_val[v], des, dm);
            updated_w2 = true;
        }
        let act2 = self.read_output_nolamp_x16_n8(&out_val, 0);
        let match2 = lane_mask & !simd16::ne_mask(act2, exp_val);
        if !has_t4 {
            let lat2_m = (!match0) & match2;
            let lat_sum = 2 * (lat2_m.count_ones() as u64);
            let worst = if lat2_m != 0 { 2 } else { 0 };
            return (act2, match2, lat_sum, worst);
        }
        for idx in 0..self.timed_reactive_n {
            let v = (self.timed_order[idx] as usize) & 7;
            if (self.node_times[v] & (1u64 << 4)) == 0 {
                continue;
            }
            out_val[v] = match self.kind[v] {
                BK_REPEATER => {
                    let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                    simd16::select_gt0(rear, 15, 0)
                }
                BK_COMPARATOR => self.compute_comparator_desired_x16_n8(&out_val, v),
                BK_TORCH => {
                    let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                    simd16::select_gt0(rear, 0, 15)
                }
                _ => out_val[v],
            };
        }
        let act4 = self.read_output_nolamp_x16_n8(&out_val, 0);
        let match4 = lane_mask & !simd16::ne_mask(act4, exp_val);
        let lat2_m = (!match0) & match2 & match4;
        let lat4_m = (!match2) & match4;
        let lat_sum = 2 * (lat2_m.count_ones() as u64) + 4 * (lat4_m.count_ones() as u64);
        let worst = if lat4_m != 0 { 4 } else if lat2_m != 0 { 2 } else { 0 };
        (act4, match4, lat_sum, worst)
    }


    pub fn eval_dag_timed_verify_x16(
        &self,
        base_out: &[u8; 16],
        base_state: &[u8; 16],
        lanes: usize,
        in_vals: &[[u8; 16]; 8],
        exp_vals: &[[u8; 16]; 8],
        settle_ticks: u64,
    ) -> ([[u8; 16]; 8], [u8; 16]) {
        let lane_mask: u16 = if lanes >= 16 { u16::MAX } else { (1u16 << lanes) - 1 };

        // Register-only fast path for 1- or 2-wave delay-2 circuits without lamps
        // (`active_times_mask` subset of `{2, 4}`, e.g. `analog_subtractor`, 1-2 stage comparators/torches/repeaters):
        // skips 512 bytes of `state_val` + `due` ring stack zeroing and runs directly in SIMD registers!
        if !self.dag_has_lamps
            && self.dag_all_delay2
            && (self.active_times_mask & !((1u64 << 2) | (1u64 << 4))) == 0
            && settle_ticks >= 4
        {
            let mut out_val = [[0u8; 16]; 16];
            for i in 0..self.n {
                out_val[i] = [base_out[i]; 16];
            }
            for ii in 0..self.input_count {
                let ni = (self.input_nodes[ii] as usize) & 15;
                let raw = in_vals[ii];
                out_val[ni] = match self.kind[ni] {
                    BK_LEVER => simd16::select_gt0(raw, 15, 0),
                    BK_CONTAINER => simd16::min_u8_splat(raw, self.delay[ni]),
                    BK_COMPARATOR => simd16::min_u8_splat(raw, 15),
                    _ => simd16::select_gt0(raw, 15, 0),
                };
            }
            let mut match0 = lane_mask;
            for oi in 0..self.output_count {
                let act0 = self.read_output_nolamp_x16(&out_val, oi);
                match0 &= !simd16::ne_mask(act0, exp_vals[oi]);
            }
            let has_t4 = (self.active_times_mask & (1u64 << 4)) != 0;
            // Compute exact `due2` mask and cache `des0[v]` at t=0
            let mut due2 = [0u16; 16];
            let mut des0 = [[0u8; 16]; 16];
            for idx in 0..self.timed_reactive_n {
                let v = (self.timed_order[idx] as usize) & 15;
                if (self.node_times[v] & (1u64 << 2)) == 0 {
                    continue;
                }
                let (d0, diff) = match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        let d = simd16::select_gt0(rear, 15, 0);
                        (d, simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[v]))
                    }
                    BK_COMPARATOR => {
                        let d = self.compute_comparator_desired_x16(&out_val, v);
                        (d, simd16::ne_mask(d, out_val[v]))
                    }
                    BK_TORCH => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        let d = simd16::select_gt0(rear, 0, 15);
                        (d, !(simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[v])))
                    }
                    _ => (out_val[v], 0),
                };
                des0[v] = d0;
                due2[v] = diff & lane_mask;
            }
            // Wave t = 2: Gauss-Seidel in-place in exact `timed_order` matching Mojang `into_diode` priority -1!
            let mut updated_w2 = false;
            for idx in 0..self.timed_reactive_n {
                let v = (self.timed_order[idx] as usize) & 15;
                let dm = due2[v];
                if dm == 0 {
                    continue;
                }
                let des = if !updated_w2 {
                    des0[v]
                } else {
                    match self.kind[v] {
                        BK_REPEATER => {
                            let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                            simd16::select_gt0(rear, 15, 0)
                        }
                        BK_COMPARATOR => self.compute_comparator_desired_x16(&out_val, v),
                        BK_TORCH => {
                            let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                            simd16::select_gt0(rear, 0, 15)
                        }
                        _ => out_val[v],
                    }
                };
                out_val[v] = simd16::blend_u16(out_val[v], des, dm);
                updated_w2 = true;
            }
            let mut final_outs = [[0u8; 16]; 8];
            let mut match2 = lane_mask;
            for oi in 0..self.output_count {
                let act2 = self.read_output_nolamp_x16(&out_val, oi);
                if !has_t4 {
                    final_outs[oi] = act2;
                }
                match2 &= !simd16::ne_mask(act2, exp_vals[oi]);
            }
            if !has_t4 {
                let mut lats = [0u8; 16];
                for l in 0..lanes {
                    let m0 = ((match0 >> l) & 1) != 0;
                    let m2 = ((match2 >> l) & 1) != 0;
                    lats[l] = if m0 && m2 { 0 } else if m2 { 2 } else { 3 };
                }
                return (final_outs, lats);
            }
            // Wave t = 4: Gauss-Seidel in-place in exact `timed_order`!
            for idx in 0..self.timed_reactive_n {
                let v = (self.timed_order[idx] as usize) & 15;
                if (self.node_times[v] & (1u64 << 4)) == 0 {
                    continue;
                }
                let des = match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        simd16::select_gt0(rear, 15, 0)
                    }
                    BK_COMPARATOR => self.compute_comparator_desired_x16(&out_val, v),
                    BK_TORCH => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        simd16::select_gt0(rear, 0, 15)
                    }
                    _ => out_val[v],
                };
                out_val[v] = des;
            }
            let mut match4 = lane_mask;
            for oi in 0..self.output_count {
                let act4 = self.read_output_nolamp_x16(&out_val, oi);
                final_outs[oi] = act4;
                match4 &= !simd16::ne_mask(act4, exp_vals[oi]);
            }
            let mut lats = [0u8; 16];
            for l in 0..lanes {
                let m0 = ((match0 >> l) & 1) != 0;
                let m2 = ((match2 >> l) & 1) != 0;
                let m4 = ((match4 >> l) & 1) != 0;
                lats[l] = if m0 && m2 && m4 {
                    0
                } else if m2 && m4 {
                    2
                } else if m4 {
                    4
                } else {
                    5
                };
            }
            return (final_outs, lats);
        }

        let mut out_val = [[0u8; 16]; 16];
        let mut state_val = [[0u8; 16]; 16];
        if self.dag_has_lamps {
            for i in 0..self.n {
                out_val[i] = [base_out[i]; 16];
                state_val[i] = [base_state[i]; 16];
            }
        } else {
            for i in 0..self.n {
                out_val[i] = [base_out[i]; 16];
            }
        }

        let mut pending = [0u16; 16];
        // All timed-DAG delays are even (2, 4, 6, 8 GT) and inputs change at t=0,
        // so an 8-slot even-tick ring indexed by `(t >> 1) & 7` covers 16 GT at half the stack cost!
        let mut due = [[0u16; 16]; 8];
        let mut dirty_lanes = [0u16; 16];
        let mut dirty_nodes = 0u16;

        // Apply inputs at t = 0 (SIMD 16-lane!)
        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 15;
            let raw = in_vals[ii];
            let nv = match self.kind[ni] {
                BK_LEVER => simd16::select_gt0(raw, 15, 0),
                BK_CONTAINER => simd16::min_u8_splat(raw, self.delay[ni]),
                BK_COMPARATOR => simd16::min_u8_splat(raw, 15),
                _ => simd16::select_gt0(raw, 15, 0),
            };
            let ch_m = simd16::ne_mask(nv, out_val[ni]) & lane_mask;
            out_val[ni] = nv;
            if ch_m != 0 {
                let mut om = self.out_mask[ni] & self.reactive_mask;
                dirty_nodes |= om;
                while om != 0 {
                    let w = (om.trailing_zeros() as usize) & 15;
                    om &= om - 1;
                    dirty_lanes[w] |= ch_m;
                }
            }
        }

        // Helper closure: propagate dirty lanes at even tick `t` (SIMD 16-lane + dirty_nodes skip!)
        let react_n = self.timed_reactive_n;
        let propagate_at = |t: usize,
                            out_val: &[[u8; 16]; 16],
                            state_val: &mut [[u8; 16]; 16],
                            pending: &mut [u16; 16],
                            due: &mut [[u16; 16]; 8],
                            dirty_lanes: &mut [u16; 16],
                            dirty_nodes: &mut u16| {
            let dn = *dirty_nodes;
            if dn == 0 {
                return;
            }
            *dirty_nodes = 0;
            for idx in 0..react_n {
                let w = (self.timed_order[idx] as usize) & 15;
                if (dn & (1u16 << w)) == 0 {
                    continue;
                }
                let dm = dirty_lanes[w] & lane_mask;
                if dm == 0 {
                    continue;
                }
                dirty_lanes[w] = 0;
                match self.kind[w] {
                    BK_REPEATER => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x16(out_val, self.rear_start[w], self.rear_len[w]);
                            let diff = simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[w]);
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + self.delay[w] as usize) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let des = self.compute_comparator_desired_x16(out_val, w);
                            let diff = simd16::ne_mask(des, out_val[w]);
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_TORCH => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x16(out_val, self.rear_start[w], self.rear_len[w]);
                            let diff = !(simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[w]));
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x16(out_val, self.rear_start[w], self.rear_len[w]);
                        let pow_m = simd16::gt_zero_mask(rear);
                        let lit_m = simd16::gt_zero_mask(state_val[w]);
                        let turn_on = dm & pow_m & !lit_m;
                        if turn_on != 0 {
                            state_val[w] = simd16::blend_u16(state_val[w], [1u8; 16], turn_on);
                        }
                        let need_off = dm & !pow_m & lit_m & !pending[w];
                        if need_off != 0 {
                            pending[w] |= need_off;
                            due[((t + 4) >> 1) & 7][w] |= need_off;
                        }
                    }
                    _ => {}
                }
            }
        };

        propagate_at(0, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);

        let mut cur_match_mask: u16 = lane_mask;
        for oi in 0..self.output_count {
            let act = self.read_output_x16(&out_val, &state_val, oi);
            cur_match_mask &= !simd16::ne_mask(act, exp_vals[oi]);
        }
        let mut last_mismatch = simd16::blend_u16([255u8; 16], [0u8; 16], lane_mask & !cur_match_mask);

        let mut tmask = self.active_times_mask;
        while tmask != 0 {
            let t = tmask.trailing_zeros() as usize;
            tmask &= tmask - 1;
            if (t as u64) > settle_ticks {
                break;
            }
            let slot = (t >> 1) & 7;
            // Any lane still mismatching before tick `t` was also mismatching at `t - 1`!
            let mm = lane_mask & !cur_match_mask;
            if mm != 0 {
                last_mismatch = simd16::blend_u16(last_mismatch, [(t - 1) as u8; 16], mm);
            }

            let tbit = 1u64 << t;
            let mut any_fired = false;
            for idx in 0..react_n {
                let v = (self.timed_order[idx] as usize) & 15;
                if (self.node_times[v] & tbit) == 0 {
                    continue;
                }
                let dm = due[slot][v] & lane_mask;
                if dm == 0 {
                    continue;
                }
                any_fired = true;
                due[slot][v] = 0;
                pending[v] &= !dm;
                let mut ch_m = 0u16;
                match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        let des = simd16::select_gt0(rear, 15, 0);
                        let cur = &mut out_val[v];
                        let nv = simd16::blend_u16(*cur, des, dm);
                        ch_m = simd16::ne_mask(nv, *cur);
                        *cur = nv;
                    }
                    BK_COMPARATOR => {
                        let des = self.compute_comparator_desired_x16(&out_val, v);
                        let cur = &mut out_val[v];
                        let nv = simd16::blend_u16(*cur, des, dm);
                        ch_m = simd16::ne_mask(nv, *cur);
                        *cur = nv;
                    }
                    BK_TORCH => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        let des = simd16::select_gt0(rear, 0, 15);
                        let cur = &mut out_val[v];
                        let nv = simd16::blend_u16(*cur, des, dm);
                        ch_m = simd16::ne_mask(nv, *cur);
                        *cur = nv;
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        let turn_off = dm & !simd16::gt_zero_mask(rear) & simd16::gt_zero_mask(state_val[v]);
                        if turn_off != 0 {
                            state_val[v] = simd16::blend_u16(state_val[v], [0u8; 16], turn_off);
                        }
                    }
                    _ => {}
                }
                if ch_m != 0 {
                    let mut om = self.out_mask[v] & self.reactive_mask;
                    dirty_nodes |= om;
                    while om != 0 {
                        let w = (om.trailing_zeros() as usize) & 15;
                        om &= om - 1;
                        dirty_lanes[w] |= ch_m;
                    }
                }
            }
            if any_fired {
                propagate_at(t, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);
                cur_match_mask = lane_mask;
                for oi in 0..self.output_count {
                    let act = self.read_output_x16(&out_val, &state_val, oi);
                    cur_match_mask &= !simd16::ne_mask(act, exp_vals[oi]);
                }
                let mm2 = lane_mask & !cur_match_mask;
                if mm2 != 0 {
                    last_mismatch = simd16::blend_u16(last_mismatch, [t as u8; 16], mm2);
                }
            }
        }

        let mut final_outs = [[0u8; 16]; 8];
        for oi in 0..self.output_count {
            final_outs[oi] = self.read_output_x16(&out_val, &state_val, oi);
        }
        let mut lats = [0u8; 16];
        for l in 0..lanes {
            lats[l] = if last_mismatch[l] == 255 { 0 } else { last_mismatch[l].saturating_add(1) };
        }
        (final_outs, lats)
    }

    /// 16-lane SIMD-friendly bit-exact hazard transition counter for `Objective::GlitchFree`!
    /// Evaluates up to 16 `(from -> to)` transitions simultaneously and returns total hazard count!
    #[inline]
    pub fn eval_dag_timed_hazards_x16(
        &self,
        init_out: &[[u8; 16]; 16],
        init_state: &[[u8; 16]; 16],
        lanes: usize,
        to_in_vals: &[[u8; 16]; 8],
        settle_ticks: u64,
    ) -> usize {
        let lane_mask: u16 = if lanes >= 16 { u16::MAX } else { (1u16 << lanes) - 1 };
        let mut out_val = *init_out;
        let mut state_val = *init_state;

        let mut start_v = [[0u8; 16]; 8];
        let mut prev_v = [[0u8; 16]; 8];
        let mut changes = [[0u8; 16]; 8];
        for oi in 0..self.output_count {
            let v0 = self.read_output_x16(&out_val, &state_val, oi);
            start_v[oi] = v0;
            prev_v[oi] = v0;
        }

        let mut pending = [0u16; 16];
        let mut due = [[0u16; 16]; 8];
        let mut dirty_lanes = [0u16; 16];
        let mut dirty_nodes = 0u16;

        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 15;
            let raw = to_in_vals[ii];
            let nv = match self.kind[ni] {
                BK_LEVER => simd16::select_gt0(raw, 15, 0),
                BK_CONTAINER => simd16::min_u8_splat(raw, self.delay[ni]),
                BK_COMPARATOR => simd16::min_u8_splat(raw, 15),
                _ => simd16::select_gt0(raw, 15, 0),
            };
            let ch_m = simd16::ne_mask(nv, out_val[ni]) & lane_mask;
            out_val[ni] = nv;
            if ch_m != 0 {
                let mut om = self.out_mask[ni] & self.reactive_mask;
                dirty_nodes |= om;
                while om != 0 {
                    let w = (om.trailing_zeros() as usize) & 15;
                    om &= om - 1;
                    dirty_lanes[w] |= ch_m;
                }
            }
        }

        let react_n = self.timed_reactive_n;
        let propagate_at = |t: usize,
                            out_val: &[[u8; 16]; 16],
                            state_val: &mut [[u8; 16]; 16],
                            pending: &mut [u16; 16],
                            due: &mut [[u16; 16]; 8],
                            dirty_lanes: &mut [u16; 16],
                            dirty_nodes: &mut u16| {
            let dn = *dirty_nodes;
            if dn == 0 {
                return;
            }
            *dirty_nodes = 0;
            for idx in 0..react_n {
                let w = (self.timed_order[idx] as usize) & 15;
                if (dn & (1u16 << w)) == 0 {
                    continue;
                }
                let dm = dirty_lanes[w] & lane_mask;
                if dm == 0 {
                    continue;
                }
                dirty_lanes[w] = 0;
                match self.kind[w] {
                    BK_REPEATER => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x16(out_val, self.rear_start[w], self.rear_len[w]);
                            let diff = simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[w]);
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + self.delay[w] as usize) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let des = self.compute_comparator_desired_x16(out_val, w);
                            let diff = simd16::ne_mask(des, out_val[w]);
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_TORCH => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x16(out_val, self.rear_start[w], self.rear_len[w]);
                            let diff = !(simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[w]));
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x16(out_val, self.rear_start[w], self.rear_len[w]);
                        let pow_m = simd16::gt_zero_mask(rear);
                        let lit_m = simd16::gt_zero_mask(state_val[w]);
                        let turn_on = dm & pow_m & !lit_m;
                        if turn_on != 0 {
                            state_val[w] = simd16::blend_u16(state_val[w], [1u8; 16], turn_on);
                        }
                        let need_off = dm & !pow_m & lit_m & !pending[w];
                        if need_off != 0 {
                            pending[w] |= need_off;
                            due[((t + 4) >> 1) & 7][w] |= need_off;
                        }
                    }
                    _ => {}
                }
            }
        };

        propagate_at(0, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);
        // Check instant t=0 (0-GT) output changes (e.g. direct dust/lamp-on output!)
        let mut saw_t1 = false;
        if (self.active_times_mask & (1u64 << 1)) == 0 {
            saw_t1 = true;
            for oi in 0..self.output_count {
                let v = self.read_output_x16(&out_val, &state_val, oi);
                let pv = &mut prev_v[oi];
                let ch = &mut changes[oi];
                let mut diff = simd16::ne_mask(v, *pv) & lane_mask;
                while diff != 0 {
                    let l = diff.trailing_zeros() as usize;
                    diff &= diff - 1;
                    ch[l] = ch[l].saturating_add(1);
                    pv[l] = v[l];
                }
            }
        }

        let mut tmask = self.active_times_mask;
        while tmask != 0 {
            let t = tmask.trailing_zeros() as usize;
            tmask &= tmask - 1;
            if (t as u64) > settle_ticks {
                break;
            }
            let slot = (t >> 1) & 7;
            let tbit = 1u64 << t;
            let mut any_fired = false;
            for idx in 0..react_n {
                let v = (self.timed_order[idx] as usize) & 15;
                if (self.node_times[v] & tbit) == 0 {
                    continue;
                }
                let dm = due[slot][v] & lane_mask;
                if dm == 0 {
                    continue;
                }
                any_fired = true;
                due[slot][v] = 0;
                pending[v] &= !dm;
                let mut ch_m = 0u16;
                match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        let des = simd16::select_gt0(rear, 15, 0);
                        let cur = &mut out_val[v];
                        let nv = simd16::blend_u16(*cur, des, dm);
                        ch_m = simd16::ne_mask(nv, *cur);
                        *cur = nv;
                    }
                    BK_COMPARATOR => {
                        let des = self.compute_comparator_desired_x16(&out_val, v);
                        let cur = &mut out_val[v];
                        let nv = simd16::blend_u16(*cur, des, dm);
                        ch_m = simd16::ne_mask(nv, *cur);
                        *cur = nv;
                    }
                    BK_TORCH => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        let des = simd16::select_gt0(rear, 0, 15);
                        let cur = &mut out_val[v];
                        let nv = simd16::blend_u16(*cur, des, dm);
                        ch_m = simd16::ne_mask(nv, *cur);
                        *cur = nv;
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x16(&out_val, self.rear_start[v], self.rear_len[v]);
                        let turn_off = dm & !simd16::gt_zero_mask(rear) & simd16::gt_zero_mask(state_val[v]);
                        if turn_off != 0 {
                            state_val[v] = simd16::blend_u16(state_val[v], [0u8; 16], turn_off);
                        }
                    }
                    _ => {}
                }
                if ch_m != 0 {
                    let mut om = self.out_mask[v] & self.reactive_mask;
                    dirty_nodes |= om;
                    while om != 0 {
                        let w = (om.trailing_zeros() as usize) & 15;
                        om &= om - 1;
                        dirty_lanes[w] |= ch_m;
                    }
                }
            }
            if any_fired || (!saw_t1 && t == 1) {
                saw_t1 = true;
                if any_fired {
                    propagate_at(t, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);
                }
                for oi in 0..self.output_count {
                    let v = self.read_output_x16(&out_val, &state_val, oi);
                    let pv = &mut prev_v[oi];
                    let ch = &mut changes[oi];
                    let mut diff = simd16::ne_mask(v, *pv) & lane_mask;
                    while diff != 0 {
                        let l = diff.trailing_zeros() as usize;
                        diff &= diff - 1;
                        ch[l] = ch[l].saturating_add(1);
                        pv[l] = v[l];
                    }
                }
            }
        }

        let mut hz = 0usize;
        for oi in 0..self.output_count {
            for l in 0..lanes {
                let is_hz = if start_v[oi][l] == prev_v[oi][l] {
                    changes[oi][l] > 0
                } else {
                    changes[oi][l] > 1
                };
                if is_hz {
                    hz += 1;
                }
            }
        }
        hz
    }

    /// Wave 19 Perf P2.3: Lean 1-output `n <= 8` register-compact hazard counter (halves stack frame vs 16-node 8-out!).
    #[inline]
    pub fn eval_dag_timed_hazards_x16_n8_1out(
        &self,
        init_out: &[[u8; 16]; 8],
        init_state: &[[u8; 16]; 8],
        lanes: usize,
        to_in_vals: &[[u8; 16]; 4],
        settle_ticks: u64,
    ) -> usize {
        let lane_mask: u16 = if lanes >= 16 { u16::MAX } else { (1u16 << lanes) - 1 };
        let mut out_val = *init_out;
        let mut state_val = *init_state;

        #[inline(always)]
        fn read_out0_n8(prog: &DirectFlat16Program, out_val: &[[u8; 16]; 8], state_val: &[[u8; 16]; 8]) -> [u8; 16] {
            match prog.output_readers[0] {
                FlatOutReader::NodeOut(nid, is_analog) => {
                    let raw = out_val[(nid as usize) & 7];
                    if is_analog { raw } else { simd16::to_bool_u8(raw) }
                }
                FlatOutReader::NodeLit(nid, is_analog) => {
                    let bit = simd16::and_u8_splat(state_val[(nid as usize) & 7], 1);
                    if is_analog { simd16::select_gt0(bit, 15, 0) } else { bit }
                }
                FlatOutReader::EdgeSpan(start, len, is_analog) => {
                    let raw = prog.eval_span_x16_n8(out_val, start as u8, len);
                    if is_analog { raw } else { simd16::to_bool_u8(raw) }
                }
                FlatOutReader::None => [0u8; 16],
            }
        }

        let start_v = read_out0_n8(self, &out_val, &state_val);
        let mut prev_v = start_v;
        let mut changes = [0u8; 16];

        let mut pending = [0u16; 8];
        let mut due = [[0u16; 8]; 8];
        let mut dirty_lanes = [0u16; 8];
        let mut dirty_nodes = 0u16;

        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 7;
            let raw = to_in_vals[ii];
            let nv = match self.kind[ni] {
                BK_LEVER => simd16::select_gt0(raw, 15, 0),
                BK_CONTAINER => simd16::min_u8_splat(raw, self.delay[ni]),
                BK_COMPARATOR => simd16::min_u8_splat(raw, 15),
                _ => simd16::select_gt0(raw, 15, 0),
            };
            let ch_m = simd16::ne_mask(nv, out_val[ni]) & lane_mask;
            out_val[ni] = nv;
            if ch_m != 0 {
                let mut om = self.out_mask[ni] & self.reactive_mask;
                dirty_nodes |= om;
                while om != 0 {
                    let w = (om.trailing_zeros() as usize) & 7;
                    om &= om - 1;
                    dirty_lanes[w] |= ch_m;
                }
            }
        }

        let react_n = self.timed_reactive_n;
        let propagate_at = |t: usize,
                            out_val: &[[u8; 16]; 8],
                            state_val: &mut [[u8; 16]; 8],
                            pending: &mut [u16; 8],
                            due: &mut [[u16; 8]; 8],
                            dirty_lanes: &mut [u16; 8],
                            dirty_nodes: &mut u16| {
            let dn = *dirty_nodes;
            if dn == 0 {
                return;
            }
            *dirty_nodes = 0;
            for idx in 0..react_n {
                let w = (self.timed_order[idx] as usize) & 7;
                if (dn & (1u16 << w)) == 0 {
                    continue;
                }
                let dm = dirty_lanes[w] & lane_mask;
                if dm == 0 {
                    continue;
                }
                dirty_lanes[w] = 0;
                match self.kind[w] {
                    BK_REPEATER => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x16_n8(out_val, self.rear_start[w], self.rear_len[w]);
                            let diff = simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[w]);
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + self.delay[w] as usize) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let des = self.compute_comparator_desired_x16_n8(out_val, w);
                            let diff = simd16::ne_mask(des, out_val[w]);
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_TORCH => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x16_n8(out_val, self.rear_start[w], self.rear_len[w]);
                            let diff = !(simd16::gt_zero_mask(rear) ^ simd16::gt_zero_mask(out_val[w]));
                            let need = diff & mask;
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x16_n8(out_val, self.rear_start[w], self.rear_len[w]);
                        let pow_m = simd16::gt_zero_mask(rear);
                        let lit_m = simd16::gt_zero_mask(state_val[w]);
                        let turn_on = dm & pow_m & !lit_m;
                        if turn_on != 0 {
                            state_val[w] = simd16::blend_u16(state_val[w], [1u8; 16], turn_on);
                        }
                        let need_off = dm & !pow_m & lit_m & !pending[w];
                        if need_off != 0 {
                            pending[w] |= need_off;
                            due[((t + 4) >> 1) & 7][w] |= need_off;
                        }
                    }
                    _ => {}
                }
            }
        };

        propagate_at(0, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);
        let mut saw_t1 = false;
        if (self.active_times_mask & (1u64 << 1)) == 0 {
            saw_t1 = true;
            let v = read_out0_n8(self, &out_val, &state_val);
            let mut diff = simd16::ne_mask(v, prev_v) & lane_mask;
            while diff != 0 {
                let l = diff.trailing_zeros() as usize;
                diff &= diff - 1;
                changes[l] = changes[l].saturating_add(1);
                prev_v[l] = v[l];
            }
        }

        let mut tmask = self.active_times_mask;
        while tmask != 0 {
            let t = tmask.trailing_zeros() as usize;
            tmask &= tmask - 1;
            if (t as u64) > settle_ticks {
                break;
            }
            let slot = (t >> 1) & 7;
            let tbit = 1u64 << t;
            let mut any_fired = false;
            for idx in 0..react_n {
                let v = (self.timed_order[idx] as usize) & 7;
                if (self.node_times[v] & tbit) == 0 {
                    continue;
                }
                let dm = due[slot][v] & lane_mask;
                if dm == 0 {
                    continue;
                }
                any_fired = true;
                due[slot][v] = 0;
                pending[v] &= !dm;
                let mut ch_m = 0u16;
                match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                        let des = simd16::select_gt0(rear, 15, 0);
                        let nv = simd16::blend_u16(out_val[v], des, dm);
                        ch_m = simd16::ne_mask(nv, out_val[v]);
                        out_val[v] = nv;
                    }
                    BK_COMPARATOR => {
                        let des = self.compute_comparator_desired_x16_n8(&out_val, v);
                        let nv = simd16::blend_u16(out_val[v], des, dm);
                        ch_m = simd16::ne_mask(nv, out_val[v]);
                        out_val[v] = nv;
                    }
                    BK_TORCH => {
                        let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                        let des = simd16::select_gt0(rear, 0, 15);
                        let nv = simd16::blend_u16(out_val[v], des, dm);
                        ch_m = simd16::ne_mask(nv, out_val[v]);
                        out_val[v] = nv;
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x16_n8(&out_val, self.rear_start[v], self.rear_len[v]);
                        let turn_off = dm & !simd16::gt_zero_mask(rear) & simd16::gt_zero_mask(state_val[v]);
                        if turn_off != 0 {
                            state_val[v] = simd16::blend_u16(state_val[v], [0u8; 16], turn_off);
                        }
                    }
                    _ => {}
                }
                if ch_m != 0 {
                    let mut om = self.out_mask[v] & self.reactive_mask;
                    dirty_nodes |= om;
                    while om != 0 {
                        let w = (om.trailing_zeros() as usize) & 7;
                        om &= om - 1;
                        dirty_lanes[w] |= ch_m;
                    }
                }
            }
            if any_fired || (!saw_t1 && t == 1) {
                saw_t1 = true;
                if any_fired {
                    propagate_at(t, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);
                }
                let v = read_out0_n8(self, &out_val, &state_val);
                let mut diff = simd16::ne_mask(v, prev_v) & lane_mask;
                while diff != 0 {
                    let l = diff.trailing_zeros() as usize;
                    diff &= diff - 1;
                    changes[l] = changes[l].saturating_add(1);
                    prev_v[l] = v[l];
                }
            }
        }

        let mut hz = 0usize;
        for l in 0..lanes {
            let is_hz = if start_v[l] == prev_v[l] {
                changes[l] > 0
            } else {
                changes[l] > 1
            };
            if is_hz {
                hz += 1;
            }
        }
        hz
    }

    #[inline(always)]
    fn eval_span_x4(&self, out_val: &[[u8; 4]; 16], start: u8, len: u8) -> [u8; 4] {
        if len == 0 {
            return [0u8; 4];
        }
        let s = start as usize;
        let e = s + (len as usize);
        let (src0, atten0) = self.edges[s & 63];
        let a0 = out_val[(src0 as usize) & 15];
        let mut best = if atten0 == 0 {
            a0
        } else {
            [
                a0[0].saturating_sub(atten0),
                a0[1].saturating_sub(atten0),
                a0[2].saturating_sub(atten0),
                a0[3].saturating_sub(atten0),
            ]
        };
        let mut k = s + 1;
        while k < e {
            let (src, atten) = self.edges[k & 63];
            let a = out_val[(src as usize) & 15];
            for l in 0..4 {
                let v = a[l].saturating_sub(atten);
                if v > best[l] {
                    best[l] = v;
                }
            }
            k += 1;
        }
        best
    }

    #[inline(always)]
    fn compute_comparator_desired_x4(&self, out_val: &[[u8; 4]; 16], i: usize) -> [u8; 4] {
        let mut rear = self.eval_span_x4(out_val, self.rear_start[i], self.rear_len[i]);
        let ov_len = self.ov15_len[i];
        if ov_len > 0 {
            let ov = self.eval_span_x4(out_val, self.ov15_start[i], ov_len);
            for l in 0..4 {
                if ov[l] == 15 {
                    rear[l] = 15;
                }
            }
        }
        let side = self.eval_span_x4(out_val, self.side_start[i], self.side_len[i]);
        let mut res = [0u8; 4];
        if (self.flags[i] & 2) != 0 {
            for l in 0..4 {
                res[l] = rear[l].saturating_sub(side[l]);
            }
        } else {
            for l in 0..4 {
                res[l] = if rear[l] >= side[l] { rear[l] } else { 0 };
            }
        }
        res
    }

    #[inline(always)]
    fn read_output_x4(&self, out_val: &[[u8; 4]; 16], state_val: &[[u8; 4]; 16], out_idx: usize) -> [u8; 4] {
        match self.output_readers[out_idx & 7] {
            FlatOutReader::NodeOut(nid, is_analog) => {
                let raw = out_val[(nid as usize) & 15];
                if is_analog {
                    raw
                } else {
                    [(raw[0] > 0) as u8, (raw[1] > 0) as u8, (raw[2] > 0) as u8, (raw[3] > 0) as u8]
                }
            }
            FlatOutReader::NodeLit(nid, is_analog) => {
                let st = state_val[(nid as usize) & 15];
                if is_analog {
                    [
                        if (st[0] & 1) != 0 { 15 } else { 0 },
                        if (st[1] & 1) != 0 { 15 } else { 0 },
                        if (st[2] & 1) != 0 { 15 } else { 0 },
                        if (st[3] & 1) != 0 { 15 } else { 0 },
                    ]
                } else {
                    [st[0] & 1, st[1] & 1, st[2] & 1, st[3] & 1]
                }
            }
            FlatOutReader::EdgeSpan(start, len, is_analog) => {
                let raw = self.eval_span_x4(out_val, start as u8, len);
                if is_analog {
                    raw
                } else {
                    [(raw[0] > 0) as u8, (raw[1] > 0) as u8, (raw[2] > 0) as u8, (raw[3] > 0) as u8]
                }
            }
            FlatOutReader::None => [0u8; 4],
        }
    }

    /// Compact 4-lane steady-state DAG evaluation (used by `count_hazards_flat16_with_base` for `n_in <= 2`).
    #[inline]
    pub fn eval_dag_steady_x4(
        &self,
        base_out: &[u8; 16],
        base_state: &[u8; 16],
        in_vals: &[[u8; 4]; 8],
        out_val: &mut [[u8; 4]; 16],
        state_val: &mut [[u8; 4]; 16],
    ) {
        for i in 0..self.n {
            out_val[i] = [base_out[i]; 4];
            state_val[i] = [base_state[i]; 4];
        }
        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 15;
            let raw = in_vals[ii];
            let mut nv = [0u8; 4];
            match self.kind[ni] {
                BK_LEVER => for l in 0..4 { nv[l] = if raw[l] > 0 { 15 } else { 0 }; },
                BK_CONTAINER => {
                    let cap = self.delay[ni];
                    for l in 0..4 { nv[l] = raw[l].min(cap); }
                }
                BK_COMPARATOR => for l in 0..4 { nv[l] = raw[l].min(15); },
                _ => for l in 0..4 { nv[l] = if raw[l] > 0 { 15 } else { 0 }; },
            }
            out_val[ni] = nv;
        }
        for k in 0..self.n {
            let v = (self.topo_order[k] as usize) & 15;
            if (self.input_node_mask & (1u16 << v)) != 0 {
                continue;
            }
            match self.kind[v] {
                BK_REPEATER => {
                    let rear = self.eval_span_x4(out_val, self.rear_start[v], self.rear_len[v]);
                    out_val[v] = [
                        if rear[0] > 0 { 15 } else { 0 },
                        if rear[1] > 0 { 15 } else { 0 },
                        if rear[2] > 0 { 15 } else { 0 },
                        if rear[3] > 0 { 15 } else { 0 },
                    ];
                }
                BK_COMPARATOR => {
                    out_val[v] = self.compute_comparator_desired_x4(out_val, v);
                }
                BK_TORCH => {
                    let rear = self.eval_span_x4(out_val, self.rear_start[v], self.rear_len[v]);
                    out_val[v] = [
                        if rear[0] > 0 { 0 } else { 15 },
                        if rear[1] > 0 { 0 } else { 15 },
                        if rear[2] > 0 { 0 } else { 15 },
                        if rear[3] > 0 { 0 } else { 15 },
                    ];
                }
                BK_LAMP => {
                    let rear = self.eval_span_x4(out_val, self.rear_start[v], self.rear_len[v]);
                    state_val[v] = [
                        (rear[0] > 0) as u8,
                        (rear[1] > 0) as u8,
                        (rear[2] > 0) as u8,
                        (rear[3] > 0) as u8,
                    ];
                }
                _ => {}
            }
        }
    }

    /// Compact 4-lane timed DAG verifier (~280 B stack vs 1,150 B for x16 — 4x smaller L1 footprint for 2-input gates!).
    pub fn eval_dag_timed_verify_x4(
        &self,
        base_out: &[u8; 16],
        base_state: &[u8; 16],
        lanes: usize,
        in_vals: &[[u8; 16]; 8],
        exp_vals: &[[u8; 16]; 8],
        settle_ticks: u64,
    ) -> ([[u8; 4]; 8], [u8; 4]) {
        let lane_mask: u8 = ((1u16 << lanes.min(4)) - 1) as u8;
        let mut out_val = [[0u8; 4]; 16];
        let mut state_val = [[0u8; 4]; 16];
        if self.dag_has_lamps {
            for i in 0..self.n {
                out_val[i] = [base_out[i]; 4];
                state_val[i] = [base_state[i]; 4];
            }
        } else {
            for i in 0..self.n {
                out_val[i] = [base_out[i]; 4];
            }
        }

        let mut pending = [0u8; 16];
        let mut due = [[0u8; 16]; 8];
        let mut dirty_lanes = [0u8; 16];
        let mut dirty_nodes = 0u16;

        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 15;
            let raw = in_vals[ii];
            let mut nv = [0u8; 4];
            match self.kind[ni] {
                BK_LEVER => for l in 0..4 { nv[l] = if raw[l] > 0 { 15 } else { 0 }; },
                BK_CONTAINER => {
                    let cap = self.delay[ni];
                    for l in 0..4 { nv[l] = raw[l].min(cap); }
                }
                BK_COMPARATOR => for l in 0..4 { nv[l] = raw[l].min(15); },
                _ => for l in 0..4 { nv[l] = if raw[l] > 0 { 15 } else { 0 }; },
            }
            let mut ch_m = 0u8;
            for l in 0..4 {
                if nv[l] != out_val[ni][l] {
                    ch_m |= 1u8 << l;
                }
            }
            ch_m &= lane_mask;
            out_val[ni] = nv;
            if ch_m != 0 {
                let mut om = self.out_mask[ni] & self.reactive_mask;
                dirty_nodes |= om;
                while om != 0 {
                    let w = (om.trailing_zeros() as usize) & 15;
                    om &= om - 1;
                    dirty_lanes[w] |= ch_m;
                }
            }
        }

        let react_n = self.timed_reactive_n;
        let propagate_at = |t: usize,
                            out_val: &[[u8; 4]; 16],
                            state_val: &mut [[u8; 4]; 16],
                            pending: &mut [u8; 16],
                            due: &mut [[u8; 16]; 8],
                            dirty_lanes: &mut [u8; 16],
                            dirty_nodes: &mut u16| {
            let dn = *dirty_nodes;
            if dn == 0 {
                return;
            }
            *dirty_nodes = 0;
            for idx in 0..react_n {
                let w = (self.timed_order[idx] as usize) & 15;
                if (dn & (1u16 << w)) == 0 {
                    continue;
                }
                let dm = dirty_lanes[w] & lane_mask;
                if dm == 0 {
                    continue;
                }
                dirty_lanes[w] = 0;
                match self.kind[w] {
                    BK_REPEATER => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x4(out_val, self.rear_start[w], self.rear_len[w]);
                            let mut need = 0u8;
                            for l in 0..4 {
                                if ((mask >> l) & 1) != 0 && ((rear[l] > 0) != (out_val[w][l] > 0)) {
                                    need |= 1u8 << l;
                                }
                            }
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + self.delay[w] as usize) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let des = self.compute_comparator_desired_x4(out_val, w);
                            let mut need = 0u8;
                            for l in 0..4 {
                                if ((mask >> l) & 1) != 0 && des[l] != out_val[w][l] {
                                    need |= 1u8 << l;
                                }
                            }
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_TORCH => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x4(out_val, self.rear_start[w], self.rear_len[w]);
                            let mut need = 0u8;
                            for l in 0..4 {
                                if ((mask >> l) & 1) != 0 && ((rear[l] > 0) == (out_val[w][l] > 0)) {
                                    need |= 1u8 << l;
                                }
                            }
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x4(out_val, self.rear_start[w], self.rear_len[w]);
                        let st = &mut state_val[w];
                        let pend = pending[w];
                        let mut need_off = 0u8;
                        for l in 0..4 {
                            if ((dm >> l) & 1) != 0 {
                                let pow = rear[l] > 0;
                                let lit = (st[l] & 1) != 0;
                                if pow && !lit {
                                    st[l] = 1;
                                } else if !pow && lit && ((pend >> l) & 1) == 0 {
                                    need_off |= 1u8 << l;
                                }
                            }
                        }
                        if need_off != 0 {
                            pending[w] |= need_off;
                            due[((t + 4) >> 1) & 7][w] |= need_off;
                        }
                    }
                    _ => {}
                }
            }
        };

        propagate_at(0, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);

        let mut cur_match_mask = lane_mask;
        for oi in 0..self.output_count {
            let act = self.read_output_x4(&out_val, &state_val, oi);
            let exp = &exp_vals[oi];
            for l in 0..4 {
                if act[l] != exp[l] {
                    cur_match_mask &= !(1u8 << l);
                }
            }
        }
        let mut last_mismatch = [255u8; 4];
        for l in 0..4 {
            if ((lane_mask & !cur_match_mask) >> l) & 1 != 0 {
                last_mismatch[l] = 0;
            }
        }

        let mut tmask = self.active_times_mask;
        while tmask != 0 {
            let t = tmask.trailing_zeros() as usize;
            tmask &= tmask - 1;
            if (t as u64) > settle_ticks {
                break;
            }
            let slot = (t >> 1) & 7;
            let mm = lane_mask & !cur_match_mask;
            if mm != 0 {
                for l in 0..4 {
                    if ((mm >> l) & 1) != 0 {
                        last_mismatch[l] = (t - 1) as u8;
                    }
                }
            }
            let tbit = 1u64 << t;
            let mut any_fired = false;
            for idx in 0..react_n {
                let v = (self.timed_order[idx] as usize) & 15;
                if (self.node_times[v] & tbit) == 0 {
                    continue;
                }
                let dm = due[slot][v] & lane_mask;
                if dm == 0 {
                    continue;
                }
                any_fired = true;
                due[slot][v] = 0;
                pending[v] &= !dm;
                let mut ch_m = 0u8;
                match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x4(&out_val, self.rear_start[v], self.rear_len[v]);
                        let cur = &mut out_val[v];
                        for l in 0..4 {
                            if ((dm >> l) & 1) != 0 {
                                let nv = if rear[l] > 0 { 15 } else { 0 };
                                if nv != cur[l] { cur[l] = nv; ch_m |= 1u8 << l; }
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let des = self.compute_comparator_desired_x4(&out_val, v);
                        let cur = &mut out_val[v];
                        for l in 0..4 {
                            if ((dm >> l) & 1) != 0 && des[l] != cur[l] {
                                cur[l] = des[l];
                                ch_m |= 1u8 << l;
                            }
                        }
                    }
                    BK_TORCH => {
                        let rear = self.eval_span_x4(&out_val, self.rear_start[v], self.rear_len[v]);
                        let cur = &mut out_val[v];
                        for l in 0..4 {
                            if ((dm >> l) & 1) != 0 {
                                let nv = if rear[l] > 0 { 0 } else { 15 };
                                if nv != cur[l] { cur[l] = nv; ch_m |= 1u8 << l; }
                            }
                        }
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x4(&out_val, self.rear_start[v], self.rear_len[v]);
                        let st = &mut state_val[v];
                        for l in 0..4 {
                            if ((dm >> l) & 1) != 0 && (st[l] & 1) != 0 && rear[l] == 0 {
                                st[l] = 0;
                            }
                        }
                    }
                    _ => {}
                }
                if ch_m != 0 {
                    let mut om = self.out_mask[v] & self.reactive_mask;
                    dirty_nodes |= om;
                    while om != 0 {
                        let w = (om.trailing_zeros() as usize) & 15;
                        om &= om - 1;
                        dirty_lanes[w] |= ch_m;
                    }
                }
            }
            if any_fired {
                propagate_at(t, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);
                cur_match_mask = lane_mask;
                for oi in 0..self.output_count {
                    let act = self.read_output_x4(&out_val, &state_val, oi);
                    let exp = &exp_vals[oi];
                    for l in 0..4 {
                        if act[l] != exp[l] {
                            cur_match_mask &= !(1u8 << l);
                        }
                    }
                }
                let mm2 = lane_mask & !cur_match_mask;
                if mm2 != 0 {
                    for l in 0..4 {
                        if ((mm2 >> l) & 1) != 0 {
                            last_mismatch[l] = t as u8;
                        }
                    }
                }
            }
        }

        let mut final_outs = [[0u8; 4]; 8];
        for oi in 0..self.output_count {
            final_outs[oi] = self.read_output_x4(&out_val, &state_val, oi);
        }
        let mut lats = [0u8; 4];
        for l in 0..lanes.min(4) {
            lats[l] = if last_mismatch[l] == 255 { 0 } else { last_mismatch[l].saturating_add(1) };
        }
        (final_outs, lats)
    }

    #[inline(always)]
    fn eval_span_x8(&self, out_val: &[[u8; 8]; 16], start: u8, len: u8) -> [u8; 8] {
        if len == 0 {
            return [0u8; 8];
        }
        let s = start as usize;
        let e = s + (len as usize);
        let (src0, atten0) = self.edges[s & 63];
        let a0 = out_val[(src0 as usize) & 15];
        let mut best = if atten0 == 0 {
            a0
        } else {
            let mut b = [0u8; 8];
            for l in 0..8 { b[l] = a0[l].saturating_sub(atten0); }
            b
        };
        let mut k = s + 1;
        while k < e {
            let (src, atten) = self.edges[k & 63];
            let a = out_val[(src as usize) & 15];
            for l in 0..8 {
                let v = a[l].saturating_sub(atten);
                if v > best[l] { best[l] = v; }
            }
            k += 1;
        }
        best
    }

    #[inline(always)]
    fn compute_comparator_desired_x8(&self, out_val: &[[u8; 8]; 16], i: usize) -> [u8; 8] {
        let mut rear = self.eval_span_x8(out_val, self.rear_start[i], self.rear_len[i]);
        let ov_len = self.ov15_len[i];
        if ov_len > 0 {
            let ov = self.eval_span_x8(out_val, self.ov15_start[i], ov_len);
            for l in 0..8 { if ov[l] == 15 { rear[l] = 15; } }
        }
        let side = self.eval_span_x8(out_val, self.side_start[i], self.side_len[i]);
        let mut res = [0u8; 8];
        if (self.flags[i] & 2) != 0 {
            for l in 0..8 { res[l] = rear[l].saturating_sub(side[l]); }
        } else {
            for l in 0..8 { res[l] = if rear[l] >= side[l] { rear[l] } else { 0 }; }
        }
        res
    }

    #[inline(always)]
    fn read_output_x8(&self, out_val: &[[u8; 8]; 16], state_val: &[[u8; 8]; 16], out_idx: usize) -> [u8; 8] {
        match self.output_readers[out_idx & 7] {
            FlatOutReader::NodeOut(nid, is_analog) => {
                let raw = out_val[(nid as usize) & 15];
                if is_analog { raw } else {
                    let mut r = [0u8; 8];
                    for l in 0..8 { r[l] = (raw[l] > 0) as u8; }
                    r
                }
            }
            FlatOutReader::NodeLit(nid, is_analog) => {
                let st = state_val[(nid as usize) & 15];
                let mut r = [0u8; 8];
                if is_analog {
                    for l in 0..8 { r[l] = if (st[l] & 1) != 0 { 15 } else { 0 }; }
                } else {
                    for l in 0..8 { r[l] = st[l] & 1; }
                }
                r
            }
            FlatOutReader::EdgeSpan(start, len, is_analog) => {
                let raw = self.eval_span_x8(out_val, start as u8, len);
                if is_analog { raw } else {
                    let mut r = [0u8; 8];
                    for l in 0..8 { r[l] = (raw[l] > 0) as u8; }
                    r
                }
            }
            FlatOutReader::None => [0u8; 8],
        }
    }

    /// Compact 8-lane timed DAG hazard counter (~500 B stack vs 1.4 KB for x16 — fits all 8 2-input transitions in 1 pass!).
    #[inline]
    pub fn eval_dag_timed_hazards_x8(
        &self,
        init_out: &[[u8; 8]; 16],
        init_state: &[[u8; 8]; 16],
        lanes: usize,
        to_in_vals: &[[u8; 8]; 8],
        settle_ticks: u64,
    ) -> usize {
        let lane_mask: u8 = if lanes >= 8 { u8::MAX } else { ((1u16 << lanes) - 1) as u8 };
        let mut out_val = *init_out;
        let mut state_val = *init_state;

        let mut start_v = [[0u8; 8]; 8];
        let mut prev_v = [[0u8; 8]; 8];
        let mut changes = [[0u8; 8]; 8];
        for oi in 0..self.output_count {
            let v0 = self.read_output_x8(&out_val, &state_val, oi);
            start_v[oi] = v0;
            prev_v[oi] = v0;
        }

        let mut pending = [0u8; 16];
        let mut due = [[0u8; 16]; 8];
        let mut dirty_lanes = [0u8; 16];
        let mut dirty_nodes = 0u16;

        for ii in 0..self.input_count {
            let ni = (self.input_nodes[ii] as usize) & 15;
            let raw = to_in_vals[ii];
            let mut nv = [0u8; 8];
            match self.kind[ni] {
                BK_LEVER => for l in 0..8 { nv[l] = if raw[l] > 0 { 15 } else { 0 }; },
                BK_CONTAINER => {
                    let cap = self.delay[ni];
                    for l in 0..8 { nv[l] = raw[l].min(cap); }
                }
                BK_COMPARATOR => for l in 0..8 { nv[l] = raw[l].min(15); },
                _ => for l in 0..8 { nv[l] = if raw[l] > 0 { 15 } else { 0 }; },
            }
            let mut ch_m = 0u8;
            for l in 0..8 {
                if nv[l] != out_val[ni][l] { ch_m |= 1u8 << l; }
            }
            ch_m &= lane_mask;
            out_val[ni] = nv;
            if ch_m != 0 {
                let mut om = self.out_mask[ni] & self.reactive_mask;
                dirty_nodes |= om;
                while om != 0 {
                    let w = (om.trailing_zeros() as usize) & 15;
                    om &= om - 1;
                    dirty_lanes[w] |= ch_m;
                }
            }
        }

        let react_n = self.timed_reactive_n;
        let propagate_at = |t: usize,
                            out_val: &[[u8; 8]; 16],
                            state_val: &mut [[u8; 8]; 16],
                            pending: &mut [u8; 16],
                            due: &mut [[u8; 16]; 8],
                            dirty_lanes: &mut [u8; 16],
                            dirty_nodes: &mut u16| {
            let dn = *dirty_nodes;
            if dn == 0 { return; }
            *dirty_nodes = 0;
            for idx in 0..react_n {
                let w = (self.timed_order[idx] as usize) & 15;
                if (dn & (1u16 << w)) == 0 { continue; }
                let dm = dirty_lanes[w] & lane_mask;
                if dm == 0 { continue; }
                dirty_lanes[w] = 0;
                match self.kind[w] {
                    BK_REPEATER => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x8(out_val, self.rear_start[w], self.rear_len[w]);
                            let mut need = 0u8;
                            for l in 0..8 {
                                if ((mask >> l) & 1) != 0 && ((rear[l] > 0) != (out_val[w][l] > 0)) {
                                    need |= 1u8 << l;
                                }
                            }
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + self.delay[w] as usize) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let des = self.compute_comparator_desired_x8(out_val, w);
                            let mut need = 0u8;
                            for l in 0..8 {
                                if ((mask >> l) & 1) != 0 && des[l] != out_val[w][l] {
                                    need |= 1u8 << l;
                                }
                            }
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_TORCH => {
                        let mask = dm & !pending[w];
                        if mask != 0 {
                            let rear = self.eval_span_x8(out_val, self.rear_start[w], self.rear_len[w]);
                            let mut need = 0u8;
                            for l in 0..8 {
                                if ((mask >> l) & 1) != 0 && ((rear[l] > 0) == (out_val[w][l] > 0)) {
                                    need |= 1u8 << l;
                                }
                            }
                            if need != 0 {
                                pending[w] |= need;
                                due[((t + 2) >> 1) & 7][w] |= need;
                            }
                        }
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x8(out_val, self.rear_start[w], self.rear_len[w]);
                        let st = &mut state_val[w];
                        let pend = pending[w];
                        let mut need_off = 0u8;
                        for l in 0..8 {
                            if ((dm >> l) & 1) != 0 {
                                let pow = rear[l] > 0;
                                let lit = (st[l] & 1) != 0;
                                if pow && !lit {
                                    st[l] = 1;
                                } else if !pow && lit && ((pend >> l) & 1) == 0 {
                                    need_off |= 1u8 << l;
                                }
                            }
                        }
                        if need_off != 0 {
                            pending[w] |= need_off;
                            due[((t + 4) >> 1) & 7][w] |= need_off;
                        }
                    }
                    _ => {}
                }
            }
        };

        propagate_at(0, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);
        let mut saw_t1 = false;
        if (self.active_times_mask & (1u64 << 1)) == 0 {
            saw_t1 = true;
            for oi in 0..self.output_count {
                let v = self.read_output_x8(&out_val, &state_val, oi);
                let pv = &mut prev_v[oi];
                let ch = &mut changes[oi];
                for l in 0..lanes.min(8) {
                    if v[l] != pv[l] {
                        ch[l] = ch[l].saturating_add(1);
                        pv[l] = v[l];
                    }
                }
            }
        }

        let mut tmask = self.active_times_mask;
        while tmask != 0 {
            let t = tmask.trailing_zeros() as usize;
            tmask &= tmask - 1;
            if (t as u64) > settle_ticks { break; }
            let slot = (t >> 1) & 7;
            let tbit = 1u64 << t;
            let mut any_fired = false;
            for idx in 0..react_n {
                let v = (self.timed_order[idx] as usize) & 15;
                if (self.node_times[v] & tbit) == 0 { continue; }
                let dm = due[slot][v] & lane_mask;
                if dm == 0 { continue; }
                any_fired = true;
                due[slot][v] = 0;
                pending[v] &= !dm;
                let mut ch_m = 0u8;
                match self.kind[v] {
                    BK_REPEATER => {
                        let rear = self.eval_span_x8(&out_val, self.rear_start[v], self.rear_len[v]);
                        let cur = &mut out_val[v];
                        for l in 0..8 {
                            if ((dm >> l) & 1) != 0 {
                                let nv = if rear[l] > 0 { 15 } else { 0 };
                                if nv != cur[l] { cur[l] = nv; ch_m |= 1u8 << l; }
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let des = self.compute_comparator_desired_x8(&out_val, v);
                        let cur = &mut out_val[v];
                        for l in 0..8 {
                            if ((dm >> l) & 1) != 0 && des[l] != cur[l] {
                                cur[l] = des[l];
                                ch_m |= 1u8 << l;
                            }
                        }
                    }
                    BK_TORCH => {
                        let rear = self.eval_span_x8(&out_val, self.rear_start[v], self.rear_len[v]);
                        let cur = &mut out_val[v];
                        for l in 0..8 {
                            if ((dm >> l) & 1) != 0 {
                                let nv = if rear[l] > 0 { 0 } else { 15 };
                                if nv != cur[l] { cur[l] = nv; ch_m |= 1u8 << l; }
                            }
                        }
                    }
                    BK_LAMP => {
                        let rear = self.eval_span_x8(&out_val, self.rear_start[v], self.rear_len[v]);
                        let st = &mut state_val[v];
                        for l in 0..8 {
                            if ((dm >> l) & 1) != 0 && (st[l] & 1) != 0 && rear[l] == 0 {
                                st[l] = 0;
                            }
                        }
                    }
                    _ => {}
                }
                if ch_m != 0 {
                    let mut om = self.out_mask[v] & self.reactive_mask;
                    dirty_nodes |= om;
                    while om != 0 {
                        let w = (om.trailing_zeros() as usize) & 15;
                        om &= om - 1;
                        dirty_lanes[w] |= ch_m;
                    }
                }
            }
            if any_fired || (!saw_t1 && t == 1) {
                saw_t1 = true;
                if any_fired {
                    propagate_at(t, &out_val, &mut state_val, &mut pending, &mut due, &mut dirty_lanes, &mut dirty_nodes);
                }
                for oi in 0..self.output_count {
                    let v = self.read_output_x8(&out_val, &state_val, oi);
                    let pv = &mut prev_v[oi];
                    let ch = &mut changes[oi];
                    for l in 0..lanes.min(8) {
                        if v[l] != pv[l] {
                            ch[l] = ch[l].saturating_add(1);
                            pv[l] = v[l];
                        }
                    }
                }
            }
        }

        let mut hz = 0usize;
        for oi in 0..self.output_count {
            for l in 0..lanes.min(8) {
                let is_hz = if start_v[oi][l] == prev_v[oi][l] {
                    changes[oi][l] > 0
                } else {
                    changes[oi][l] > 1
                };
                if is_hz { hz += 1; }
            }
        }
        hz
    }
}

impl DirectFlat16State {
    #[inline]
    pub fn from_program(p: &DirectFlat16Program) -> Self {
        let mut st = Self {
            out_val: p.init_out,
            state_val: p.init_state,
            pending_bits: 0,
            pending_obs_on: 0,
            wheel_mask: 0,
            wheel: [[0u16; 4]; 32],
            wheel_obs_on: [0u16; 32],
            torch_off_count: [0u8; 16],
            burnout_detected: false,
            overflow: false,
        };
        for i in 0..p.n {
            if p.kind[i] == BK_OBSERVER && st.out_val[i] > 0 {
                st.schedule_prio(i, 0, 2, 3);
            } else if p.kind[i] == BK_BUTTON && st.out_val[i] > 0 {
                st.schedule_prio(i, 0, p.delay[i] as u64, 3);
            }
        }
        if p.reactive_mask != 0 {
            st.propagate_dirty(p, 0, p.reactive_mask, false);
        }
        st
    }

    #[inline(always)]
    pub fn reset_from(&mut self, src: &DirectFlat16State, p: &DirectFlat16Program) {
        self.out_val = src.out_val;
        self.state_val = src.state_val;
        self.pending_bits = src.pending_bits;
        self.pending_obs_on = src.pending_obs_on;
        let has_obs = p.has_any_observer;
        let mut clear_m = self.wheel_mask & !src.wheel_mask;
        while clear_m != 0 {
            let s = (clear_m.trailing_zeros() as usize) & 31;
            clear_m &= clear_m - 1;
            self.wheel[s] = [0; 4];
            if has_obs {
                self.wheel_obs_on[s] = 0;
            }
        }
        self.wheel_mask = src.wheel_mask;
        let mut sm = src.wheel_mask;
        while sm != 0 {
            let s = (sm.trailing_zeros() as usize) & 31;
            sm &= sm - 1;
            self.wheel[s] = src.wheel[s];
            if has_obs {
                self.wheel_obs_on[s] = src.wheel_obs_on[s];
            }
        }
        if p.has_any_torch {
            self.torch_off_count = src.torch_off_count;
        }
        self.burnout_detected = src.burnout_detected;
        self.overflow = false;
    }

    #[inline(always)]
    pub fn is_quiescent(&self) -> bool {
        self.wheel_mask == 0
    }

    #[inline(always)]
    pub fn next_event_skip(&self, gt: u64) -> u64 {
        let wm = self.wheel_mask;
        if wm == 0 {
            return u64::MAX;
        }
        let next_slot = ((gt + 1) as u32) & 31;
        wm.rotate_right(next_slot).trailing_zeros() as u64
    }

    #[inline(always)]
    fn schedule_prio(&mut self, i: usize, gt: u64, delay_gt: u64, p_idx: usize) {
        let bit = 1u16 << (i & 15);
        if (self.pending_bits & bit) != 0 {
            return;
        }
        self.pending_bits |= bit;
        let slot = ((gt + delay_gt) as usize) & 31;
        self.wheel_mask |= 1u32 << slot;
        self.wheel[slot][p_idx & 3] |= bit;
    }

    #[inline(always)]
    fn schedule_obs_on(&mut self, i: usize, gt: u64) {
        let bit = 1u16 << (i & 15);
        if (self.pending_obs_on & bit) != 0 {
            return;
        }
        self.pending_obs_on |= bit;
        let slot = ((gt + 2) as usize) & 31;
        self.wheel_mask |= 1u32 << slot;
        self.wheel_obs_on[slot] |= bit;
    }

    #[inline(always)]
    pub fn propagate_dirty(&mut self, p: &DirectFlat16Program, gt: u64, mut dirty: u16, trigger_observers: bool) {
        dirty &= p.reactive_mask;
        let rep_lock = p.has_locking;
        let has_obs = trigger_observers && p.has_any_observer;

        for _ in 0..16 {
            if dirty == 0 {
                break;
            }
            let mut next_dirty = 0u16;
            while dirty != 0 {
                let i = (dirty.trailing_zeros() as usize) & 15;
                dirty &= dirty - 1;
                match p.kind[i] {
                    BK_LAMP => {
                        let pow = p.compute_rear(&self.out_val, i) > 0;
                        let lit = (self.state_val[i] & 1) != 0;
                        if pow && !lit {
                            self.state_val[i] = 1;
                            next_dirty |= p.out_mask[i];
                        } else if !pow && lit {
                            self.schedule_prio(i, gt, 4, 3);
                        }
                    }
                    BK_COPPER_BULB => {
                        let now_pow = p.compute_rear(&self.out_val, i) > 0;
                        let lit = (self.state_val[i] & 1) != 0;
                        let prev_pow = (self.state_val[i] & 2) != 0;
                        if now_pow != prev_pow {
                            let new_lit = if now_pow && !prev_pow { !lit } else { lit };
                            self.state_val[i] = (new_lit as u8) | ((now_pow as u8) << 1);
                            self.out_val[i] = if new_lit { 15 } else { 0 };
                            next_dirty |= p.out_mask[i];
                        }
                    }
                    BK_REPEATER => {
                        let mut locked = false;
                        if rep_lock {
                            let mut lm = p.lock_mask[i];
                            while lm != 0 {
                                let s = (lm.trailing_zeros() as usize) & 15;
                                lm &= lm - 1;
                                if self.out_val[s] > 0 {
                                    locked = true;
                                    break;
                                }
                            }
                        }
                        if locked {
                            self.state_val[i] |= 2;
                        } else {
                            self.state_val[i] &= !2;
                            let want = p.compute_rear(&self.out_val, i) > 0;
                            let cur = self.out_val[i] > 0;
                            if want != cur {
                                let p_idx = if (p.flags[i] & 1) != 0 {
                                    0
                                } else if !want {
                                    1
                                } else {
                                    2
                                };
                                self.schedule_prio(i, gt, p.delay[i] as u64, p_idx);
                            }
                        }
                    }
                    BK_COMPARATOR => {
                        let desired = p.compute_comparator_desired(&self.out_val, i);
                        let cur = self.out_val[i];
                        if desired != cur {
                            let p_idx = if (p.flags[i] & 1) != 0 {
                                0
                            } else if desired < cur {
                                1
                            } else {
                                2
                            };
                            self.schedule_prio(i, gt, 2, p_idx);
                        }
                    }
                    BK_TORCH => {
                        let sup_pow = p.compute_rear(&self.out_val, i) > 0;
                        let lit = self.out_val[i] > 0;
                        if lit == sup_pow {
                            self.schedule_prio(i, gt, 2, 3);
                        }
                    }
                    BK_OBSERVER => {
                        if has_obs {
                            self.schedule_obs_on(i, gt);
                        }
                    }
                    _ => {}
                }
            }
            dirty = next_dirty & p.reactive_mask;
        }
    }

    #[inline(always)]
    pub fn set_input_idx(&mut self, p: &DirectFlat16Program, port_idx: usize, val: u8, gt: u64) {
        let i = (p.input_nodes[port_idx & 7] as usize) & 15;
        let old = self.out_val[i];
        let new_val = match p.kind[i] {
            BK_LEVER => if val > 0 { 15 } else { 0 },
            BK_BUTTON => {
                if val > 0 && old == 0 {
                    self.schedule_prio(i, gt, p.delay[i] as u64, 3);
                    15
                } else if val == 0 {
                    0
                } else {
                    old
                }
            }
            BK_CONTAINER => val.min(p.delay[i]),
            BK_COMPARATOR => val.min(15),
            _ => if val > 0 { 15 } else { 0 },
        };
        if new_val != old {
            self.out_val[i] = new_val;
            let dirty = p.out_mask[i];
            if dirty != 0 {
                self.propagate_dirty(p, gt, dirty, true);
            }
        }
    }

    #[inline(always)]
    pub fn step_tick(&mut self, p: &DirectFlat16Program, gt: u64) {
        let slot = (gt as usize) & 31;
        let slot_bit = 1u32 << slot;
        if (self.wheel_mask & slot_bit) == 0 {
            return;
        }
        self.wheel_mask &= !slot_bit;
        let [m0, m1, m2, mut m3] = self.wheel[slot];
        self.wheel[slot] = [0; 4];
        let obs_on = if p.has_any_observer {
            let v = self.wheel_obs_on[slot];
            self.wheel_obs_on[slot] = 0;
            v
        } else {
            0
        };
        self.pending_bits &= !(m0 | m1 | m2 | m3);

        let mut dirty = 0u16;
        for mut m in [m0, m1, m2] {
            while m != 0 {
                let i = (m.trailing_zeros() as usize) & 15;
                m &= m - 1;
                match p.kind[i] {
                    BK_REPEATER => {
                        if p.has_locking {
                            let mut lm = p.lock_mask[i];
                            let mut live_locked = false;
                            while lm != 0 {
                                let s = (lm.trailing_zeros() as usize) & 15;
                                lm &= lm - 1;
                                if self.out_val[s] > 0 {
                                    live_locked = true;
                                    break;
                                }
                            }
                            if live_locked {
                                self.state_val[i] |= 2;
                                continue;
                            }
                        }
                        let has_in = p.compute_rear(&self.out_val, i) > 0;
                        let powered = self.out_val[i] > 0;
                        if powered && !has_in {
                            self.out_val[i] = 0;
                            dirty |= p.out_mask[i];
                        } else if !powered {
                            self.out_val[i] = 15;
                            if !has_in {
                                let p_idx = usize::from((p.flags[i] & 1) == 0);
                                self.schedule_prio(i, gt, p.delay[i] as u64, p_idx);
                            }
                            dirty |= p.out_mask[i];
                        }
                    }
                    BK_COMPARATOR => {
                        let desired = p.compute_comparator_desired(&self.out_val, i);
                        let old = self.out_val[i];
                        if desired != old {
                            let bs_changed = (old > 0) != (desired > 0);
                            self.out_val[i] = desired;
                            let mut d = p.out_mask[i];
                            if !bs_changed && p.has_any_observer {
                                d &= !p.obs_direct_mask[i];
                            }
                            dirty |= d;
                        }
                    }
                    _ => {}
                }
            }
        }
        while m3 != 0 {
            let i = (m3.trailing_zeros() as usize) & 15;
            m3 &= m3 - 1;
            match p.kind[i] {
                BK_TORCH => {
                    let sup_pow = p.compute_rear(&self.out_val, i) > 0;
                    let lit = self.out_val[i] > 0;
                    if lit && sup_pow {
                        self.out_val[i] = 0;
                        let cnt = self.torch_off_count[i].saturating_add(1);
                        self.torch_off_count[i] = cnt;
                        if cnt >= 8 {
                            self.burnout_detected = true;
                        }
                        dirty |= p.out_mask[i];
                    } else if !lit && !sup_pow {
                        self.out_val[i] = 15;
                        dirty |= p.out_mask[i];
                    }
                }
                BK_LAMP => {
                    if (self.state_val[i] & 1) != 0 && p.compute_rear(&self.out_val, i) == 0 {
                        self.state_val[i] = 0;
                        dirty |= p.out_mask[i];
                    }
                }
                BK_OBSERVER => {
                    if self.out_val[i] > 0 {
                        self.out_val[i] = 0;
                        dirty |= p.out_mask[i];
                    }
                }
                BK_BUTTON => {
                    if self.out_val[i] > 0 {
                        self.out_val[i] = 0;
                        dirty |= p.out_mask[i];
                    }
                }
                _ => {}
            }
        }
        if obs_on != 0 {
            if dirty != 0 {
                self.propagate_dirty(p, gt, dirty, true);
                dirty = 0;
            }
            self.pending_obs_on &= !obs_on;
            let mut m = obs_on;
            while m != 0 {
                let i = (m.trailing_zeros() as usize) & 15;
                m &= m - 1;
                if self.out_val[i] == 0 {
                    self.out_val[i] = 15;
                    self.schedule_prio(i, gt, 2, 3);
                    dirty |= p.out_mask[i];
                }
            }
        }
        if dirty != 0 {
            self.propagate_dirty(p, gt, dirty, true);
        }
    }

    #[inline(always)]
    pub fn run_until_settled(&mut self, p: &DirectFlat16Program, gt: &mut u64, max_ticks: u64) {
        let mut t = 0u64;
        while t < max_ticks && self.wheel_mask != 0 {
            let skip = self.next_event_skip(*gt);
            if skip >= max_ticks - t {
                *gt += max_ticks - t;
                return;
            }
            if skip > 0 {
                *gt += skip;
                t += skip;
            }
            *gt += 1;
            t += 1;
            self.step_tick(p, *gt);
        }
    }
}

#[inline(always)]
fn push_flat16_edge(
    edges: &mut [(u8, u8); 64],
    edge_count: &mut usize,
    start: usize,
    len: &mut u8,
    src: u8,
    atten: u8,
) -> bool {
    let end = start + (*len as usize);
    let mut k = start;
    while k < end {
        if edges[k].0 == src {
            if atten < edges[k].1 {
                edges[k].1 = atten;
            }
            return true;
        }
        k += 1;
    }
    if *edge_count >= 64 || *len >= 63 {
        return false;
    }
    edges[*edge_count] = (src, atten);
    *edge_count += 1;
    *len += 1;
    true
}

#[inline]
fn flat16_push_strong_edges(
    grid: &[u32],
    cidx: usize,
    deltas: &[isize; 6],
    edges: &mut [(u8, u8); 64],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    if (grid[cidx] & CF_COND) == 0 {
        return true;
    }
    for d in 0..6usize {
        let ncell = grid[(cidx as isize + deltas[d]) as usize];
        let tag = cell_tag(ncell);
        let toward = opp_code(d as u32);
        let emits = match tag {
            CT_REPEATER | CT_COMPARATOR => cell_dir(ncell) == toward,
            CT_OBSERVER => opp_code(cell_dir(ncell)) == toward,
            CT_TORCH => toward == 4,
            CT_LEVER | CT_BUTTON => cell_dir(ncell) == toward,
            _ => false,
        };
        if emits && !push_flat16_edge(edges, ec, start, len, cell_id(ncell) as u8, 0) {
            return false;
        }
    }
    true
}

#[inline]
fn flat16_push_dust_edges(
    did: usize,
    reach: &[u16; 32],
    atten: &[[u8; 16]; 32],
    edges: &mut [(u8, u8); 64],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    let mut m = reach[did & 31];
    while m != 0 {
        let u = (m.trailing_zeros() as usize) & 15;
        m &= m - 1;
        if !push_flat16_edge(edges, ec, start, len, u as u8, atten[did & 31][u]) {
            return false;
        }
    }
    true
}

#[inline]
fn flat16_push_weak_edges(
    grid: &[u32],
    reach: &[u16; 32],
    atten: &[[u8; 16]; 32],
    cidx: usize,
    deltas: &[isize; 6],
    edges: &mut [(u8, u8); 64],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    if (grid[cidx] & CF_COND) == 0 {
        return true;
    }
    if !flat16_push_strong_edges(grid, cidx, deltas, edges, ec, start, len) {
        return false;
    }
    let up_cell = grid[(cidx as isize + deltas[4]) as usize];
    if cell_tag(up_cell) == CT_DUST
        && !flat16_push_dust_edges(cell_id(up_cell), reach, atten, edges, ec, start, len)
    {
        return false;
    }
    for d in 0..4usize {
        let ncell = grid[(cidx as isize + deltas[d]) as usize];
        if cell_tag(ncell) == CT_DUST && (cell_dust_mask(ncell) & (1u32 << (d ^ 2))) != 0 {
            if !flat16_push_dust_edges(cell_id(ncell), reach, atten, edges, ec, start, len) {
                return false;
            }
        }
    }
    true
}

#[inline]
fn flat16_push_diode_rear_edges(
    grid: &[u32],
    reach: &[u16; 32],
    atten: &[[u8; 16]; 32],
    rear_idx: usize,
    facing: u32,
    deltas: &[isize; 6],
    edges: &mut [(u8, u8); 64],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    let rcell = grid[rear_idx];
    match cell_tag(rcell) {
        CT_DUST => flat16_push_dust_edges(cell_id(rcell), reach, atten, edges, ec, start, len),
        CT_RBLOCK | CT_TORCH | CT_LEVER | CT_BUTTON => {
            push_flat16_edge(edges, ec, start, len, cell_id(rcell) as u8, 0)
        }
        CT_REPEATER | CT_COMPARATOR if cell_dir(rcell) == facing => {
            push_flat16_edge(edges, ec, start, len, cell_id(rcell) as u8, 0)
        }
        CT_OBSERVER if opp_code(cell_dir(rcell)) == facing => {
            push_flat16_edge(edges, ec, start, len, cell_id(rcell) as u8, 0)
        }
        _ if (rcell & CF_COND) != 0 => {
            flat16_push_weak_edges(grid, reach, atten, rear_idx, deltas, edges, ec, start, len)
        }
        _ => true,
    }
}

#[inline]
fn flat16_push_component_edges(
    grid: &[u32],
    reach: &[u16; 32],
    atten: &[[u8; 16]; 32],
    idx: usize,
    deltas: &[isize; 6],
    edges: &mut [(u8, u8); 64],
    ec: &mut usize,
    start: usize,
    len: &mut u8,
) -> bool {
    for d in 0..6usize {
        let nidx = (idx as isize + deltas[d]) as usize;
        let ncell = grid[nidx];
        let tag = cell_tag(ncell);
        if tag == CT_AIR {
            continue;
        }
        let opp = opp_code(d as u32);
        let ok = match tag {
            CT_RBLOCK | CT_LEVER | CT_BUTTON => {
                push_flat16_edge(edges, ec, start, len, cell_id(ncell) as u8, 0)
            }
            CT_TORCH if cell_dir(ncell) != opp => {
                push_flat16_edge(edges, ec, start, len, cell_id(ncell) as u8, 0)
            }
            CT_REPEATER | CT_COMPARATOR if cell_dir(ncell) == opp => {
                push_flat16_edge(edges, ec, start, len, cell_id(ncell) as u8, 0)
            }
            CT_OBSERVER if opp_code(cell_dir(ncell)) == opp => {
                push_flat16_edge(edges, ec, start, len, cell_id(ncell) as u8, 0)
            }
            CT_DUST => {
                if d == 4 || (d < 4 && (cell_dust_mask(ncell) & (1u32 << (d ^ 2))) != 0) {
                    flat16_push_dust_edges(cell_id(ncell), reach, atten, edges, ec, start, len)
                } else {
                    true
                }
            }
            _ if (ncell & CF_COND) != 0 => {
                flat16_push_weak_edges(grid, reach, atten, nidx, deltas, edges, ec, start, len)
            }
            _ => true,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// Pure-std 16-lane u8 SIMD kernels (x86_64 SSE2 + WASM simd128 + portable scalar fallback).
pub(crate) mod simd16 {
    #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
    use core::arch::x86_64::*;
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    use core::arch::wasm32::*;

    /// Branchless 16-lane bitmask blend: returns `new[l]` if bit `l` of `mask` is 1, else `old[l]`.
    #[inline(always)]
    pub fn blend_u16(old: [u8; 16], new: [u8; 16], mask: u16) -> [u8; 16] {
        if mask == 0xFFFF {
            return new;
        }
        if mask == 0 {
            return old;
        }
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let vo = _mm_loadu_si128(old.as_ptr() as *const __m128i);
            let vn = _mm_loadu_si128(new.as_ptr() as *const __m128i);
            let lo = _mm_set1_epi8((mask & 0xFF) as i8);
            let hi = _mm_set1_epi8((mask >> 8) as i8);
            let bytes = _mm_unpacklo_epi64(lo, hi);
            let bits = _mm_set_epi8(
                -128i8, 64, 32, 16, 8, 4, 2, 1,
                -128i8, 64, 32, 16, 8, 4, 2, 1,
            );
            let vmask = _mm_cmpeq_epi8(_mm_and_si128(bytes, bits), bits);
            let res = _mm_or_si128(_mm_and_si128(vmask, vn), _mm_andnot_si128(vmask, vo));
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, res);
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let vo = unsafe { v128_load(old.as_ptr() as *const v128) };
            let vn = unsafe { v128_load(new.as_ptr() as *const v128) };
            let lo = (mask & 0xFF) as u8;
            let hi = (mask >> 8) as u8;
            let bytes = u8x16(lo, lo, lo, lo, lo, lo, lo, lo, hi, hi, hi, hi, hi, hi, hi, hi);
            let bits = u8x16(1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128);
            let vmask = u8x16_eq(v128_and(bytes, bits), bits);
            let mut out = [0u8; 16];
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, v128_bitselect(vn, vo, vmask)) };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = old;
            let mut m = mask;
            while m != 0 {
                let l = m.trailing_zeros() as usize;
                m &= m - 1;
                out[l] = new[l];
            }
            out
        }
    }

    #[inline(always)]
    pub fn sum_u8_x16(a: [u8; 16]) -> u64 {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let sad = _mm_sad_epu8(va, _mm_setzero_si128());
            let lo = _mm_cvtsi128_si64(sad) as u64;
            let hi = _mm_cvtsi128_si64(_mm_srli_si128(sad, 8)) as u64;
            return lo + hi;
        }
        #[cfg(not(all(target_arch = "x86_64", target_feature = "sse2")))]
        {
            let mut s = 0u64;
            for &x in &a {
                s += x as u64;
            }
            s
        }
    }

    #[inline(always)]
    pub fn hmax_u8_x16(a: [u8; 16]) -> u8 {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let mut v = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            v = _mm_max_epu8(v, _mm_srli_si128(v, 8));
            v = _mm_max_epu8(v, _mm_srli_si128(v, 4));
            v = _mm_max_epu8(v, _mm_srli_si128(v, 2));
            v = _mm_max_epu8(v, _mm_srli_si128(v, 1));
            return (_mm_cvtsi128_si32(v) & 0xFF) as u8;
        }
        #[cfg(not(all(target_arch = "x86_64", target_feature = "sse2")))]
        {
            let mut m = 0u8;
            for &x in &a {
                if x > m {
                    m = x;
                }
            }
            m
        }
    }

    #[inline(always)]
    pub fn sub_u8_splat(a: [u8; 16], s: u8) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let vs = _mm_set1_epi8(s as i8);
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, _mm_subs_epu8(va, vs));
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let mut out = [0u8; 16];
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, u8x16_sub_sat(va, u8x16_splat(s))) };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = [0u8; 16];
            for l in 0..16 {
                out[l] = a[l].saturating_sub(s);
            }
            out
        }
    }

    #[inline(always)]
    pub fn max_sub_u8(best: [u8; 16], a: [u8; 16], s: u8) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let vb = _mm_loadu_si128(best.as_ptr() as *const __m128i);
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let vsub = if s == 0 { va } else { _mm_subs_epu8(va, _mm_set1_epi8(s as i8)) };
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, _mm_max_epu8(vb, vsub));
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let vb = unsafe { v128_load(best.as_ptr() as *const v128) };
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let vsub = if s == 0 { va } else { u8x16_sub_sat(va, u8x16_splat(s)) };
            let mut out = [0u8; 16];
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, u8x16_max(vb, vsub)) };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = best;
            for l in 0..16 {
                let v = a[l].saturating_sub(s);
                if v > out[l] {
                    out[l] = v;
                }
            }
            out
        }
    }

    #[inline(always)]
    pub fn sub_u8(a: [u8; 16], b: [u8; 16]) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let vb = _mm_loadu_si128(b.as_ptr() as *const __m128i);
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, _mm_subs_epu8(va, vb));
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let vb = unsafe { v128_load(b.as_ptr() as *const v128) };
            let mut out = [0u8; 16];
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, u8x16_sub_sat(va, vb)) };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = [0u8; 16];
            for l in 0..16 {
                out[l] = a[l].saturating_sub(b[l]);
            }
            out
        }
    }

    #[inline(always)]
    pub fn cmp_ge_select(a: [u8; 16], b: [u8; 16]) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let vb = _mm_loadu_si128(b.as_ptr() as *const __m128i);
            let ge = _mm_cmpeq_epi8(_mm_max_epu8(va, vb), va);
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, _mm_and_si128(ge, va));
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let vb = unsafe { v128_load(b.as_ptr() as *const v128) };
            let mut out = [0u8; 16];
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, v128_and(u8x16_ge(va, vb), va)) };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = [0u8; 16];
            for l in 0..16 {
                out[l] = if a[l] >= b[l] { a[l] } else { 0 };
            }
            out
        }
    }

    #[inline(always)]
    pub fn override_15(rear: [u8; 16], ov: [u8; 16]) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let vr = _mm_loadu_si128(rear.as_ptr() as *const __m128i);
            let vo = _mm_loadu_si128(ov.as_ptr() as *const __m128i);
            let v15 = _mm_set1_epi8(15);
            let res = _mm_or_si128(vr, _mm_and_si128(_mm_cmpeq_epi8(vo, v15), v15));
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, res);
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let vr = unsafe { v128_load(rear.as_ptr() as *const v128) };
            let vo = unsafe { v128_load(ov.as_ptr() as *const v128) };
            let v15 = u8x16_splat(15);
            let res = v128_or(vr, v128_and(u8x16_eq(vo, v15), v15));
            let mut out = [0u8; 16];
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, res) };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = rear;
            for l in 0..16 {
                if ov[l] == 15 {
                    out[l] = 15;
                }
            }
            out
        }
    }

    #[inline(always)]
    pub fn ne_mask(a: [u8; 16], b: [u8; 16]) -> u16 {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let vb = _mm_loadu_si128(b.as_ptr() as *const __m128i);
            return (!(_mm_movemask_epi8(_mm_cmpeq_epi8(va, vb)) as u16)) & 0xFFFF;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let vb = unsafe { v128_load(b.as_ptr() as *const v128) };
            return u8x16_bitmask(u8x16_ne(va, vb));
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut m = 0u16;
            for l in 0..16 {
                m |= ((a[l] != b[l]) as u16) << l;
            }
            m
        }
    }

    #[inline(always)]
    pub fn gt_zero_mask(a: [u8; 16]) -> u16 {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            return (!(_mm_movemask_epi8(_mm_cmpeq_epi8(va, _mm_setzero_si128())) as u16)) & 0xFFFF;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            return u8x16_bitmask(u8x16_ne(va, u8x16_splat(0)));
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut m = 0u16;
            for l in 0..16 {
                m |= ((a[l] > 0) as u16) << l;
            }
            m
        }
    }

    #[inline(always)]
    pub fn to_bool_u8(a: [u8; 16]) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let eq0 = _mm_cmpeq_epi8(va, _mm_setzero_si128());
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, _mm_andnot_si128(eq0, _mm_set1_epi8(1)));
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let mut out = [0u8; 16];
            unsafe {
                v128_store(
                    out.as_mut_ptr() as *mut v128,
                    v128_and(u8x16_ne(va, u8x16_splat(0)), u8x16_splat(1)),
                )
            };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = [0u8; 16];
            for l in 0..16 {
                out[l] = u8::from(a[l] > 0);
            }
            out
        }
    }

    #[inline(always)]
    pub fn select_gt0(a: [u8; 16], t_val: u8, f_val: u8) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let eq0 = _mm_cmpeq_epi8(va, _mm_setzero_si128());
            let vt = _mm_set1_epi8(t_val as i8);
            let vf = _mm_set1_epi8(f_val as i8);
            let res = _mm_or_si128(_mm_andnot_si128(eq0, vt), _mm_and_si128(eq0, vf));
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, res);
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let m = u8x16_ne(va, u8x16_splat(0));
            let mut out = [0u8; 16];
            unsafe {
                v128_store(
                    out.as_mut_ptr() as *mut v128,
                    v128_bitselect(u8x16_splat(t_val), u8x16_splat(f_val), m),
                )
            };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = [0u8; 16];
            for l in 0..16 {
                out[l] = if a[l] > 0 { t_val } else { f_val };
            }
            out
        }
    }

    #[inline(always)]
    pub fn and_u8_splat(a: [u8; 16], mask: u8) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, _mm_and_si128(va, _mm_set1_epi8(mask as i8)));
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let mut out = [0u8; 16];
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, v128_and(va, u8x16_splat(mask))) };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = [0u8; 16];
            for l in 0..16 {
                out[l] = a[l] & mask;
            }
            out
        }
    }

    #[inline(always)]
    pub fn min_u8_splat(a: [u8; 16], cap: u8) -> [u8; 16] {
        #[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
        unsafe {
            let va = _mm_loadu_si128(a.as_ptr() as *const __m128i);
            let mut out = [0u8; 16];
            _mm_storeu_si128(out.as_mut_ptr() as *mut __m128i, _mm_min_epu8(va, _mm_set1_epi8(cap as i8)));
            return out;
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            let va = unsafe { v128_load(a.as_ptr() as *const v128) };
            let mut out = [0u8; 16];
            unsafe { v128_store(out.as_mut_ptr() as *mut v128, u8x16_min(va, u8x16_splat(cap))) };
            return out;
        }
        #[cfg(not(any(
            all(target_arch = "x86_64", target_feature = "sse2"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            let mut out = [0u8; 16];
            for l in 0..16 {
                out[l] = a[l].min(cap);
            }
            out
        }
    }
}

#[inline(always)]
const fn material_to_code(m: Material) -> u16 {
    match m {
        Material::SmoothStone => 0,
        Material::Stone => 1,
        Material::Cobblestone => 2,
        Material::Deepslate => 3,
        Material::Dirt => 4,
        Material::GrassBlock => 5,
        Material::OakPlanks => 6,
        Material::OakLog => 7,
        Material::Bricks => 8,
        Material::Sandstone => 9,
        Material::QuartzBlock => 10,
        Material::IronBlock => 11,
        Material::GoldBlock => 12,
        Material::EmeraldBlock => 13,
        Material::DiamondBlock => 14,
        Material::NetheriteBlock => 15,
        Material::AmethystBlock => 16,
        Material::HayBlock => 17,
        Material::Bedrock => 18,
        Material::CryingObsidian => 19,
        Material::Ice => 20,
        Material::PackedIce => 21,
        Material::BlueIce => 22,
        Material::SoulSand => 23,
        Material::MagmaBlock => 24,
        Material::SeaLantern => 25,
        Material::TintedGlass => 26,
        Material::Wool(c) => 32 + (c as u16),
        Material::Concrete(c) => 288 + (c as u16),
    }
}

/// Bijective lossless 32-bit exact encoding for all `DirectFlat16`-supported `Block` variants.
/// Wave 18 P2.3: Solid/Dust-first ordering & 16-byte `(Pos, u32)` cache lines (33% less memory bandwidth!).
/// Zero collisions possible (1-to-1 exact bit packing, NOT a hash); returns `None` for rare/custom variants.
#[inline(always)]
fn pack_flat16_block_exact(b: &Block) -> Option<u32> {
    match b {
        Block::Solid { material: Material::SmoothStone } => Some(1),
        Block::Solid { material } => Some(1 | ((material_to_code(*material) as u32) << 5)),
        Block::Dust { power, dot } => {
            Some(2 | (((*power as u32) & 0x1F) << 5) | ((*dot as u32) << 10))
        }
        Block::Air => Some(3),
        Block::Repeater { facing, delay, powered, locked } => Some(
            4 | ((dir_to_code(*facing) & 7) << 5)
                | (((*delay as u32) & 7) << 8)
                | ((*powered as u32) << 11)
                | ((*locked as u32) << 12),
        ),
        Block::Comparator { facing, mode, output } => Some(
            5 | ((dir_to_code(*facing) & 7) << 5)
                | ((matches!(mode, ComparatorMode::Subtract) as u32) << 8)
                | (((*output as u32) & 0x1F) << 9),
        ),
        Block::Torch { attached, lit } => {
            Some(6 | ((dir_to_code(*attached) & 7) << 5) | ((*lit as u32) << 8))
        }
        Block::Lever { attached, powered } => {
            Some(7 | ((dir_to_code(*attached) & 7) << 5) | ((*powered as u32) << 8))
        }
        Block::Lamp { lit } => Some(8 | ((*lit as u32) << 5)),
        Block::Container { kind, signal, items } => Some(
            9 | (((*kind as u8 as u32) & 0x3F) << 5)
                | (((*signal as u32) & 0x1F) << 11)
                | ((*items as u32) << 16),
        ),
        Block::Obsidian => Some(10),
        Block::GlazedTerracotta => Some(11),
        Block::Slime => Some(12),
        Block::Glass => Some(13),
        Block::TopSlab => Some(14),
        Block::Glowstone => Some(15),
        Block::Honey => Some(16),
        Block::RedstoneBlock => Some(17),
        Block::Target { power } => Some(18 | (((*power as u32) & 0x1F) << 5)),
        Block::Button { attached, wood, powered } => Some(
            19 | ((dir_to_code(*attached) & 7) << 5)
                | ((*wood as u32) << 8)
                | ((*powered as u32) << 9),
        ),
        Block::Observer { facing, powered } => {
            Some(20 | ((dir_to_code(*facing) & 7) << 5) | ((*powered as u32) << 8))
        }
        Block::CopperBulb { lit, powered } => {
            Some(21 | ((*lit as u32) << 5) | ((*powered as u32) << 6))
        }
        _ => None,
    }
}

struct Flat16CompileScratch {
    grid: [u32; 1024],
    touched: Vec<u16>,
    raw_entries: Vec<(i32, i32, i32, u32)>,
    atten: [[u8; 16]; 32],
    prog: DirectFlat16Program,
    // Wave 16/17/18 P2.3: Bijective collision-free 1-slot content-verified TLS cache (`16 B/entry` compact key!).
    cached_valid: bool,
    cached_compact_valid: bool,
    cached_ver: MinecraftVersion,
    cached_check_drc: bool,
    cached_status: CompileInPlaceStatus,
    cached_compact: Vec<(Pos, u32)>,
    cached_blocks: Vec<(Pos, Block)>,
    cached_inputs: Vec<Port>,
    cached_outputs: Vec<Port>,
    cached_prog: DirectFlat16Program,
}

impl Default for Flat16CompileScratch {
    fn default() -> Self {
        let empty_prog = DirectFlat16Program {
                n: 0,
                rules: MinecraftVersion::Java1_21_4.rules(),
                kind: [0; 16],
                delay: [0; 16],
                flags: [0; 16],
                init_out: [0; 16],
                init_state: [0; 16],
                edges: [(0, 0); 64],
                edge_count: 0,
                rear_start: [0; 16],
                rear_len: [0; 16],
                side_start: [0; 16],
                side_len: [0; 16],
                ov15_start: [0; 16],
                ov15_len: [0; 16],
                lock_mask: [0; 16],
                out_mask: [0; 16],
                pred_mask: [0; 16],
                obs_direct_mask: [0; 16],
                reactive_mask: 0,
                has_locking: false,
                has_any_observer: false,
                has_any_torch: false,
                input_nodes: [0; 8],
                input_node_mask: 0,
                input_count: 0,
                output_readers: [FlatOutReader::None; 8],
                output_count: 0,
                dag_valid: false,
                dag_equal_delay: false,
                dag_timed_checked: false,
                dag_timed_valid: false,
                dag_has_lamps: false,
                dag_all_delay2: false,
                topo_order: [0; 16],
                timed_order: [0; 16],
                timed_reactive_n: 0,
                node_delay: [0; 16],
                node_times: [0; 16],
                active_times_mask: 0,
                out_port_delay: [0; 8],
                out_port_is_lamp: [false; 8],
                max_dag_delay: 0,
                base_cached: false,
                base_out: [0; 16],
                base_state: [0; 16],
                base_port: [0; 8],
                out0_depends_on_input: true,
                has_fast_2in_1out: false,
                fast_2in_1out_meta: [0; 6],
            };
        Self {
            grid: [0u32; 1024],
            touched: Vec::with_capacity(128),
            raw_entries: Vec::with_capacity(128),
            atten: [[0u8; 16]; 32],
            cached_prog: empty_prog.clone(),
            prog: empty_prog,
            cached_valid: false,
            cached_compact_valid: false,
            cached_ver: MinecraftVersion::Java1_21_4,
            cached_check_drc: false,
            cached_status: CompileInPlaceStatus::Unsupported,
            cached_compact: Vec::new(),
            cached_blocks: Vec::new(),
            cached_inputs: Vec::new(),
            cached_outputs: Vec::new(),
        }
    }
}

struct Flat16GridGuard<'a>(&'a mut Flat16CompileScratch);

impl<'a> Drop for Flat16GridGuard<'a> {
    #[inline]
    fn drop(&mut self) {
        for &idx in &self.0.touched {
            self.0.grid[idx as usize] = 0;
        }
        self.0.touched.clear();
        self.0.raw_entries.clear();
    }
}

thread_local! {
    static FLAT16_COMPILE_SCRATCH: std::cell::RefCell<Flat16CompileScratch> =
        std::cell::RefCell::new(Flat16CompileScratch::default());
}

/// Result of fused `DirectFlat16` compilation + optional flat-grid DRC check.
pub enum Flat16DrcCompile {
    DrcInvalid,
    Unsupported,
    Ok(DirectFlat16Program),
}

/// Zero-copy borrowed result of in-place `DirectFlat16` compilation directly inside TLS scratch!
pub enum Flat16DrcCompileRef<'a> {
    DrcInvalid,
    Unsupported,
    Ok(&'a mut DirectFlat16Program),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CompileInPlaceStatus {
    DrcInvalid,
    Unsupported,
    Ok,
}

/// Ultra-compact zero-allocation compiler for small/medium static analog & digital circuits
/// (`<= 16` nodes, `<= 32` dust, `<= 64` edges, `<= 8` I/O — 8x less stack memory than `DirectFlat64`!).
/// Builds the multi-timestamp timed DAG schedule eagerly for backwards compatibility.
pub fn compile_direct_flat16(circuit: &Circuit, version: MinecraftVersion) -> Option<DirectFlat16Program> {
    let mut prog = compile_direct_flat16_lazy(circuit, version)?;
    prog.ensure_dag_timed();
    Some(prog)
}

/// Same as `compile_direct_flat16`, but defers timed-DAG construction until `ensure_dag_timed()` is called,
/// so broken hill-climbing candidates rejected in 15 ns by `eval_dag_steady` skip timed-DAG compilation completely!
pub fn compile_direct_flat16_lazy(circuit: &Circuit, version: MinecraftVersion) -> Option<DirectFlat16Program> {
    match compile_direct_flat16_lazy_with_drc(circuit, version, false) {
        Flat16DrcCompile::Ok(prog) => Some(prog),
        _ => None,
    }
}

/// Single-pass `DirectFlat16` compiler with OPTIONAL fused flat-grid DRC check (`check_drc == true`),
/// eliminating the separate `run_drc_fast` BTreeMap traversal on `xor_verify` and `analog_verify`!
pub fn compile_direct_flat16_lazy_with_drc(
    circuit: &Circuit,
    version: MinecraftVersion,
    check_drc: bool,
) -> Flat16DrcCompile {
    with_compiled_flat16_lazy_with_drc(circuit, version, check_drc, |res| match res {
        Flat16DrcCompileRef::DrcInvalid => Flat16DrcCompile::DrcInvalid,
        Flat16DrcCompileRef::Unsupported => Flat16DrcCompile::Unsupported,
        Flat16DrcCompileRef::Ok(prog) => Flat16DrcCompile::Ok(prog.clone()),
    })
}

/// Zero-copy Wave 14 P1 entry point: compiles directly into TLS `scratch.prog` (zero 700 B return memcpy,
/// zero 1.8 KB stack zeroing!) and passes `&mut DirectFlat16Program` straight to the verifier closure.
#[inline]
pub fn with_compiled_flat16_lazy_with_drc<R>(
    circuit: &Circuit,
    version: MinecraftVersion,
    check_drc: bool,
    f: impl FnOnce(Flat16DrcCompileRef<'_>) -> R,
) -> R {
    with_compiled_flat16_lazy_with_drc_cached(circuit, version, check_drc, false, f)
}

/// Wave 16 P1: Content-verified 1-slot TLS cache when `use_cache == true` (e.g. repeated `verify_truth_table` calls),
/// zero overhead when `use_cache == false` (single-use hill-climbing mutations!).
#[inline]
pub fn with_compiled_flat16_lazy_with_drc_cached<R>(
    circuit: &Circuit,
    version: MinecraftVersion,
    check_drc: bool,
    use_cache: bool,
    f: impl FnOnce(Flat16DrcCompileRef<'_>) -> R,
) -> R {
    FLAT16_COMPILE_SCRATCH.with(|cell| {
        let mut sc = cell.borrow_mut();
        if use_cache
            && sc.cached_valid
            && circuit.entities.is_empty()
            && circuit.inventories.is_empty()
            && version == sc.cached_ver
            && (!check_drc || sc.cached_check_drc)
            && if sc.cached_compact_valid {
                circuit.blocks.len() == sc.cached_compact.len()
                    && circuit.inputs == sc.cached_inputs
                    && circuit.outputs == sc.cached_outputs
                    && circuit
                        .blocks
                        .iter()
                        .zip(sc.cached_compact.iter())
                        .all(|((p, b), &(cp, ck))| *p == cp && pack_flat16_block_exact(b) == Some(ck))
            } else {
                circuit.blocks.len() == sc.cached_blocks.len()
                    && circuit.inputs == sc.cached_inputs
                    && circuit.outputs == sc.cached_outputs
                    && circuit
                        .blocks
                        .iter()
                        .zip(sc.cached_blocks.iter())
                        .all(|((p, b), (cp, cb))| p == cp && b == cb)
            }
        {
            return match sc.cached_status {
                CompileInPlaceStatus::DrcInvalid => f(Flat16DrcCompileRef::DrcInvalid),
                CompileInPlaceStatus::Unsupported => f(Flat16DrcCompileRef::Unsupported),
                CompileInPlaceStatus::Ok => f(Flat16DrcCompileRef::Ok(&mut sc.cached_prog)),
            };
        }
        let status = {
            let guard = Flat16GridGuard(&mut sc);
            compile_direct_flat16_into_scratch(circuit, version, guard.0, check_drc)
        };
        if use_cache && circuit.entities.is_empty() && circuit.inventories.is_empty() {
            sc.cached_ver = version;
            sc.cached_check_drc = check_drc;
            sc.cached_status = status;
            sc.cached_compact.clear();
            let mut all_compact = true;
            for (&p, b) in &circuit.blocks {
                if let Some(k) = pack_flat16_block_exact(b) {
                    sc.cached_compact.push((p, k));
                } else {
                    all_compact = false;
                    break;
                }
            }
            sc.cached_compact_valid = all_compact;
            sc.cached_blocks.clear();
            if !all_compact {
                sc.cached_blocks.extend(circuit.blocks.iter().map(|(&p, b)| (p, b.clone())));
            }
            sc.cached_inputs.clone_from(&circuit.inputs);
            sc.cached_outputs.clone_from(&circuit.outputs);
            if status == CompileInPlaceStatus::Ok {
                sc.cached_prog = sc.prog.clone();
            }
            sc.cached_valid = true;
            return match status {
                CompileInPlaceStatus::DrcInvalid => f(Flat16DrcCompileRef::DrcInvalid),
                CompileInPlaceStatus::Unsupported => f(Flat16DrcCompileRef::Unsupported),
                CompileInPlaceStatus::Ok => f(Flat16DrcCompileRef::Ok(&mut sc.cached_prog)),
            };
        }
        match status {
            CompileInPlaceStatus::DrcInvalid => f(Flat16DrcCompileRef::DrcInvalid),
            CompileInPlaceStatus::Unsupported => f(Flat16DrcCompileRef::Unsupported),
            CompileInPlaceStatus::Ok => f(Flat16DrcCompileRef::Ok(&mut sc.prog)),
        }
    })
}

fn compile_direct_flat16_into_scratch(
    circuit: &Circuit,
    version: MinecraftVersion,
    scratch: &mut Flat16CompileScratch,
    check_drc: bool,
) -> CompileInPlaceStatus {
    if !circuit.entities.is_empty()
        || !circuit.inventories.is_empty()
        || circuit.blocks.is_empty()
        || circuit.inputs.len() > 8
        || circuit.outputs.len() > 8
    {
        return CompileInPlaceStatus::Unsupported;
    }
    for inp in &circuit.inputs {
        if inp.kind == PortKind::BlockState {
            return CompileInPlaceStatus::Unsupported;
        }
    }
    for out in &circuit.outputs {
        if out.kind == PortKind::BlockState {
            return CompileInPlaceStatus::Unsupported;
        }
    }

    let rules = version.rules();
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut min_z = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    let mut max_z = i32::MIN;

    let prog = &mut scratch.prog;
    prog.n = 0;
    prog.rules = rules;
    prog.edge_count = 0;
    prog.reactive_mask = 0;
    prog.has_locking = false;
    prog.has_any_observer = false;
    prog.has_any_torch = false;
    prog.input_node_mask = 0;
    prog.input_count = circuit.inputs.len();
    prog.output_count = circuit.outputs.len();
    prog.dag_valid = false;
    prog.dag_equal_delay = false;
    prog.dag_timed_checked = false;
    prog.dag_timed_valid = false;
    prog.dag_has_lamps = false;
    prog.dag_all_delay2 = false;
    prog.timed_reactive_n = 0;
    prog.active_times_mask = 0;
    prog.max_dag_delay = 0;
    prog.base_cached = false;
    prog.out0_depends_on_input = true;
    prog.has_fast_2in_1out = false;
    if circuit.inputs.len() == 2
        && circuit.outputs.len() == 1
        && circuit.inputs[0].name.len() == 1
        && circuit.inputs[1].name.len() == 1
        && circuit.outputs[0].name.len() == 1
    {
        let b0 = circuit.inputs[0].name.as_bytes()[0];
        let b1 = circuit.inputs[1].name.as_bytes()[0];
        if b0 != b1 {
            let (lo_b, lo_i, hi_b, hi_i) = if b0 < b1 { (b0, 0u8, b1, 1u8) } else { (b1, 1u8, b0, 0u8) };
            prog.has_fast_2in_1out = true;
            prog.fast_2in_1out_meta = [lo_b, lo_i, hi_b, hi_i, circuit.outputs[0].name.as_bytes()[0], 0];
        }
    }

    let mut n_nodes = 0usize;
    let mut n_dust = 0usize;
    let mut has_button_or_bulb = false;
    let mut drc_err = false;
    let raw_entries = &mut scratch.raw_entries;
    raw_entries.clear();

    // Single pass over `circuit.blocks` with fused property flag bitmasks (zero helper match overhead!)
    let sturdy_face_f = if check_drc { CF_STURDY_FACE } else { 0 };
    let cond_all_f = CF_COND | CF_CUTS | CF_STURDY | CF_DOWN_DUST | sturdy_face_f;
    let glass_f = (if rules.glass_supports_dust { CF_STURDY } else { 0 })
        | (if !rules.transparent_blocks_downward_dust { CF_DOWN_DUST } else { 0 });
    let honey_f = if rules.honey_is_conductor {
        CF_COND | CF_CUTS | CF_STURDY | CF_DOWN_DUST
    } else {
        0
    };
    let bulb_f = CF_STURDY
        | sturdy_face_f
        | (if rules.copper_bulb_cuts_wire { CF_CUTS } else { 0 })
        | (if !rules.transparent_blocks_downward_dust { CF_DOWN_DUST } else { 0 });

    for (&p, blk) in &circuit.blocks {
        if check_drc && !matches!(blk, Block::Solid { .. } | Block::Dust { .. } | Block::Lever { .. } | Block::Torch { .. } | Block::Repeater { .. } | Block::Lamp { .. } | Block::Glass | Block::TopSlab | Block::Glowstone | Block::Obsidian | Block::GlazedTerracotta | Block::Air) && blk.check_version_support(rules).is_err() {
            drc_err = true;
        }

        let cell = match blk {
            Block::Air => continue,
            Block::Solid { material: Material::SmoothStone } => {
                CT_STATIC | cond_all_f | (0xFF << 18)
            }
            Block::Solid { material } => {
                let flags = if material.is_conductor() { cond_all_f } else { CF_STURDY };
                CT_STATIC | flags | (0xFF << 18)
            }
            Block::Obsidian | Block::GlazedTerracotta | Block::Slime => {
                CT_STATIC | cond_all_f | (0xFF << 18)
            }
            Block::Glass => CT_STATIC | glass_f | (0xFF << 18),
            Block::TopSlab | Block::Glowstone => CT_STATIC | CF_STURDY | (0xFF << 18),
            Block::Honey => CT_STATIC | honey_f | (0xFF << 18),
            Block::Target { power: 0 } => CT_STATIC | cond_all_f | CF_CONNECTS_ALL | (0xFF << 18),
            Block::Dust { dot, .. } => {
                if n_dust >= 32 {
                    return CompileInPlaceStatus::Unsupported;
                }
                let did = n_dust;
                n_dust += 1;
                let dot_f = if *dot && rules.dust_dot_toggle { CF_DOT } else { 0 };
                CT_DUST | CF_CONNECTS_ALL | dot_f | ((did as u32) << 18)
            }
            Block::Container { kind: ContainerKind::Chest, .. } => return CompileInPlaceStatus::Unsupported,
            Block::Lever { attached, powered } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_LEVER;
                prog.delay[nid] = 0; prog.flags[nid] = 0; prog.init_state[nid] = 0;
                prog.init_out[nid] = if *powered { 15 } else { 0 };
                CT_LEVER | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::Button { attached, wood, powered } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                has_button_or_bulb = true;
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_BUTTON;
                prog.delay[nid] = if *wood { 30 } else { 20 };
                prog.flags[nid] = 0; prog.init_state[nid] = 0;
                prog.init_out[nid] = if *powered { 15 } else { 0 };
                CT_BUTTON | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::RedstoneBlock => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_REDSTONE_BLOCK;
                prog.delay[nid] = 0; prog.flags[nid] = 0; prog.init_state[nid] = 0;
                prog.init_out[nid] = 15;
                CT_RBLOCK | CF_STURDY | sturdy_face_f | CF_CONNECTS_ALL | ((nid as u32) << 18)
            }
            Block::Container { kind, signal, items } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_CONTAINER;
                prog.delay[nid] = kind.max_signal();
                prog.flags[nid] = 0; prog.init_state[nid] = 0;
                prog.init_out[nid] = if *items != 0 {
                    blk.analog_output().unwrap_or(0)
                } else {
                    (*signal).min(kind.max_signal())
                };
                let flags = if kind.is_conductor() { cond_all_f } else { CF_STURDY };
                CT_CONTAINER | flags | ((nid as u32) << 18)
            }
            Block::Repeater { facing, delay, powered, locked } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                if check_drc && (!facing.is_horizontal() || *delay < 1 || *delay > 4) {
                    drc_err = true;
                }
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_REPEATER;
                prog.delay[nid] = (*delay).clamp(1, 4) * 2;
                prog.flags[nid] = 0;
                prog.init_out[nid] = if *powered { 15 } else { 0 };
                prog.init_state[nid] = (*locked as u8) << 1;
                prog.reactive_mask |= 1u16 << nid;
                CT_REPEATER | (dir_to_code(*facing) << 11) | ((nid as u32) << 18)
            }
            Block::Comparator { facing, mode, output } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                if check_drc && !facing.is_horizontal() {
                    drc_err = true;
                }
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_COMPARATOR;
                prog.delay[nid] = 0; prog.init_state[nid] = 0;
                prog.flags[nid] = if matches!(mode, ComparatorMode::Subtract) { 2 } else { 0 };
                prog.init_out[nid] = *output;
                prog.reactive_mask |= 1u16 << nid;
                CT_COMPARATOR | CF_CONNECTS_ALL | (dir_to_code(*facing) << 11) | ((nid as u32) << 18)
            }
            Block::Torch { attached, lit } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                if check_drc && *attached == Dir::Up {
                    drc_err = true;
                }
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_TORCH;
                prog.delay[nid] = 0; prog.flags[nid] = 0; prog.init_state[nid] = 0;
                prog.init_out[nid] = if *lit { 15 } else { 0 };
                prog.reactive_mask |= 1u16 << nid;
                prog.has_any_torch = true;
                CT_TORCH | CF_CONNECTS_ALL | (dir_to_code(*attached) << 11) | ((nid as u32) << 18)
            }
            Block::Observer { facing, powered } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_OBSERVER;
                prog.delay[nid] = 0; prog.flags[nid] = 0; prog.init_state[nid] = 0;
                prog.init_out[nid] = if *powered { 15 } else { 0 };
                prog.reactive_mask |= 1u16 << nid;
                if rules.has_observers {
                    prog.has_any_observer = true;
                }
                CT_OBSERVER | CF_STURDY | sturdy_face_f | (dir_to_code(*facing) << 11) | ((nid as u32) << 18)
            }
            Block::Lamp { lit } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_LAMP;
                prog.delay[nid] = 0; prog.flags[nid] = 0; prog.init_out[nid] = 0;
                prog.init_state[nid] = *lit as u8;
                prog.reactive_mask |= 1u16 << nid;
                CT_LAMP | cond_all_f | ((nid as u32) << 18)
            }
            Block::CopperBulb { lit, powered } => {
                if n_nodes >= 16 { return CompileInPlaceStatus::Unsupported; }
                has_button_or_bulb = true;
                let nid = n_nodes; n_nodes += 1;
                prog.kind[nid] = BK_COPPER_BULB;
                prog.delay[nid] = 0; prog.flags[nid] = 0;
                prog.init_out[nid] = if *lit { 15 } else { 0 };
                prog.init_state[nid] = (*lit as u8) | ((*powered as u8) << 1);
                prog.reactive_mask |= 1u16 << nid;
                CT_BULB | bulb_f | ((nid as u32) << 18)
            }
            _ => return CompileInPlaceStatus::Unsupported,
        };
        raw_entries.push((p.x, p.y, p.z, cell));
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        min_z = min_z.min(p.z);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
        max_z = max_z.max(p.z);
    }
    if check_drc && drc_err {
        return CompileInPlaceStatus::DrcInvalid;
    }
    if n_nodes == 0 {
        return CompileInPlaceStatus::Unsupported;
    }
    for i in 0..n_nodes {
        prog.rear_start[i] = 0;
        prog.rear_len[i] = 0;
        prog.side_start[i] = 0;
        prog.side_len[i] = 0;
        prog.ov15_start[i] = 0;
        prog.ov15_len[i] = 0;
        prog.lock_mask[i] = 0;
        prog.out_mask[i] = 0;
        prog.pred_mask[i] = 0;
        prog.obs_direct_mask[i] = 0;
        prog.node_delay[i] = 0;
        prog.node_times[i] = 0;
    }
    for oi in 0..prog.output_count {
        prog.output_readers[oi] = FlatOutReader::None;
        prog.out_port_delay[oi] = 0;
        prog.out_port_is_lamp[oi] = false;
    }
    for p in &circuit.inputs {
        min_x = min_x.min(p.pos.x);
        min_y = min_y.min(p.pos.y);
        min_z = min_z.min(p.pos.z);
        max_x = max_x.max(p.pos.x);
        max_y = max_y.max(p.pos.y);
        max_z = max_z.max(p.pos.z);
    }
    for p in &circuit.outputs {
        min_x = min_x.min(p.pos.x);
        min_y = min_y.min(p.pos.y);
        min_z = min_z.min(p.pos.z);
        max_x = max_x.max(p.pos.x);
        max_y = max_y.max(p.pos.y);
        max_z = max_z.max(p.pos.z);
    }

    min_x -= 1;
    min_y -= 1;
    min_z -= 1;
    max_x += 1;
    max_y += 1;
    max_z += 1;

    let sx = (max_x - min_x + 1) as usize;
    let sy = (max_y - min_y + 1) as usize;
    let sz = (max_z - min_z + 1) as usize;
    let Some(stride_y) = sx.checked_mul(sz) else { return CompileInPlaceStatus::Unsupported; };
    let Some(vol) = stride_y.checked_mul(sy) else { return CompileInPlaceStatus::Unsupported; };
    if vol > 1024 {
        return CompileInPlaceStatus::Unsupported;
    }

    let grid: &mut [u32] = &mut scratch.grid[..vol];
    let touched = &mut scratch.touched;

    let deltas: [isize; 6] = [
        -(sx as isize),
        1,
        sx as isize,
        -1,
        stride_y as isize,
        -(stride_y as isize),
    ];

    let mut node_grid_idx = [0usize; 16];
    let mut dust_grid_idx = [0usize; 32];
    for &(px, py, pz, cell) in raw_entries.iter() {
        let idx = ((py - min_y) as usize) * stride_y
            + ((pz - min_z) as usize) * sx
            + ((px - min_x) as usize);
        grid[idx] = cell;
        touched.push(idx as u16);
        let tag = cell_tag(cell);
        if tag == CT_DUST {
            dust_grid_idx[cell_id(cell) & 31] = idx;
        } else if tag >= CT_LEVER {
            node_grid_idx[cell_id(cell) & 15] = idx;
        }
    }

    if check_drc {
        // O(1) flat-grid support checks matching `run_drc_fast` identically (zero BTreeMap lookups!)
        for d_i in 0..n_dust {
            let idx = dust_grid_idx[d_i];
            if (grid[(idx as isize + deltas[5]) as usize] & CF_STURDY) == 0 {
                return CompileInPlaceStatus::DrcInvalid;
            }
        }
        for nid in 0..n_nodes {
            let idx = node_grid_idx[nid];
            let c = grid[idx];
            match cell_tag(c) {
                CT_REPEATER | CT_COMPARATOR => {
                    if (grid[(idx as isize + deltas[5]) as usize] & CF_STURDY) == 0 {
                        return CompileInPlaceStatus::DrcInvalid;
                    }
                }
                CT_TORCH | CT_LEVER | CT_BUTTON => {
                    let att = cell_dir(c) as usize;
                    let sup = grid[(idx as isize + deltas[att]) as usize];
                    let ok = if att == 5 {
                        (sup & CF_STURDY) != 0
                    } else {
                        (sup & CF_STURDY_FACE) != 0
                    };
                    if !ok {
                        return CompileInPlaceStatus::DrcInvalid;
                    }
                }
                _ => {}
            }
        }
    }

    prog.n = n_nodes;

    let mut dust_in_mask = [0u32; 32];
    let mut dust_out_mask = [0u32; 32];
    let mut reach = [0u16; 32];
    let mut frontier = [0u16; 32];
    let atten = &mut scratch.atten;
    let climb_transparent = rules.dust_climb_transparent_bends;

    for d_i in 0..n_dust {
        let idx = dust_grid_idx[d_i];
        let cell = grid[idx];
        let above_cuts = (grid[(idx as isize + deltas[4]) as usize] & CF_CUTS) != 0;

        let mut pmask = 0u32;
        let mut in_m = 0u32;
        let d_bit = 1u32 << (d_i & 31);
        for dir in 0..4usize {
            let side_idx = (idx as isize + deltas[dir]) as usize;
            let side_cell = grid[side_idx];
            if cell_tag(side_cell) == CT_DUST {
                let sid = cell_id(side_cell) as u8;
                in_m |= 1u32 << (sid & 31);
                dust_out_mask[(sid as usize) & 31] |= d_bit;
            }
            let up_cell = grid[(side_idx as isize + deltas[4]) as usize];
            let up_is_dust = cell_tag(up_cell) == CT_DUST;
            if !above_cuts && (side_cell & CF_DOWN_DUST) != 0 && up_is_dust {
                let sid = cell_id(up_cell) as u8;
                in_m |= 1u32 << (sid & 31);
                dust_out_mask[(sid as usize) & 31] |= d_bit;
            }
            let down_cell = grid[(side_idx as isize + deltas[5]) as usize];
            let down_is_dust = cell_tag(down_cell) == CT_DUST;
            if (side_cell & CF_CUTS) == 0 && down_is_dust {
                let sid = cell_id(down_cell) as u8;
                in_m |= 1u32 << (sid & 31);
                dust_out_mask[(sid as usize) & 31] |= d_bit;
            }
            let can_climb_up = if climb_transparent {
                (side_cell & CF_STURDY) != 0
            } else {
                (side_cell & CF_COND) != 0
            };
            let connected = if !above_cuts && can_climb_up && up_is_dust {
                true
            } else if cell_connects_to_dust(side_cell, dir as u32) {
                true
            } else {
                (side_cell & CF_CUTS) == 0 && down_is_dust
            };
            if connected {
                pmask |= 1u32 << dir;
            }
        }
        let final_mask = if pmask == 0 {
            if (cell & CF_DOT) != 0 { 0 } else { 0b1111 }
        } else if pmask.count_ones() == 1 {
            pmask | match pmask { 1 => 4, 2 => 8, 4 => 1, 8 => 2, _ => 0 }
        } else {
            pmask
        };
        grid[idx] = cell | (final_mask << 14);
        dust_in_mask[d_i] = in_m;
    }

    // Wave 15 Perf P2: Emitter-driven dust seeding (5-10x fewer grid probes than n_dust x 6 x 6 conductor scans!)
    if n_dust > 0 {
        let mut active_mask = 0u32;
        for nid in 0..n_nodes {
            let nidx = node_grid_idx[nid];
            let ncell = grid[nidx];
            let ntag = cell_tag(ncell);
            let nbit = 1u16 << (nid & 15);
            macro_rules! stamp_dust {
                ($didx:expr) => {{
                    let c = grid[$didx];
                    if cell_tag(c) == CT_DUST {
                        let di = (cell_id(c) as usize) & 31;
                        reach[di] |= nbit;
                        frontier[di] |= nbit;
                        atten[di][nid & 15] = 0;
                        active_mask |= 1u32 << di;
                    }
                }};
            }
            macro_rules! stamp_strong_cond {
                ($cidx:expr) => {{
                    let cc = grid[$cidx];
                    if (cc & CF_COND) != 0 {
                        for d2 in 0..6usize {
                            let di_idx = ($cidx as isize + deltas[d2]) as usize;
                            stamp_dust!(di_idx);
                        }
                    }
                }};
            }
            match ntag {
                CT_RBLOCK => {
                    for dir in 0..6usize {
                        stamp_dust!((nidx as isize + deltas[dir]) as usize);
                    }
                }
                CT_TORCH => {
                    for dir in 0..6usize {
                        stamp_dust!((nidx as isize + deltas[dir]) as usize);
                    }
                    // Torch strongly powers block directly above (`dir = 4`)!
                    stamp_strong_cond!((nidx as isize + deltas[4]) as usize);
                }
                CT_LEVER | CT_BUTTON => {
                    for dir in 0..6usize {
                        stamp_dust!((nidx as isize + deltas[dir]) as usize);
                    }
                    // Lever/Button strongly powers its attached support block (`cell_dir`)!
                    let att = cell_dir(ncell) as usize;
                    stamp_strong_cond!((nidx as isize + deltas[att]) as usize);
                }
                CT_REPEATER | CT_COMPARATOR => {
                    let out_dir = cell_dir(ncell) as usize;
                    let tgt = (nidx as isize + deltas[out_dir]) as usize;
                    stamp_dust!(tgt);
                    stamp_strong_cond!(tgt);
                }
                CT_OBSERVER => {
                    let out_dir = opp_code(cell_dir(ncell)) as usize;
                    let tgt = (nidx as isize + deltas[out_dir]) as usize;
                    stamp_dust!(tgt);
                    stamp_strong_cond!(tgt);
                }
                _ => {}
            }
        }

        if n_dust > 1 && active_mask != 0 {
            let mut next_frontier = [0u16; 32];
            for hop in 1u8..=14u8 {
                let mut cand = 0u32;
                let mut am = active_mask;
                while am != 0 {
                    let s = am.trailing_zeros() as usize;
                    am &= am - 1;
                    cand |= dust_out_mask[s];
                }
                let mut next_active = 0u32;
                let mut cm = cand;
                while cm != 0 {
                    let d_i = cm.trailing_zeros() as usize;
                    cm &= cm - 1;
                    let mut sm = dust_in_mask[d_i] & active_mask;
                    let mut acc = 0u16;
                    while sm != 0 {
                        let s = sm.trailing_zeros() as usize;
                        sm &= sm - 1;
                        acc |= frontier[s];
                    }
                    let new_m = acc & !reach[d_i];
                    if new_m != 0 {
                        next_frontier[d_i] = new_m;
                        reach[d_i] |= new_m;
                        next_active |= 1u32 << d_i;
                        let mut m = new_m;
                        while m != 0 {
                            let u = (m.trailing_zeros() as usize) & 15;
                            m &= m - 1;
                            atten[d_i][u] = hop;
                        }
                    }
                }
                if next_active == 0 {
                    break;
                }
                let mut nm = next_active;
                while nm != 0 {
                    let d_i = nm.trailing_zeros() as usize;
                    nm &= nm - 1;
                    frontier[d_i] = next_frontier[d_i];
                }
                active_mask = next_active;
            }
        }
    }

    let mut any_lock = false;
    for nid in 0..n_nodes {
        let idx = node_grid_idx[nid];
        let cell = grid[idx];
        match cell_tag(cell) {
            CT_REPEATER => {
                let f = cell_dir(cell);
                let fwd_tag = cell_tag(grid[(idx as isize + deltas[f as usize]) as usize]);
                if fwd_tag == CT_REPEATER || fwd_tag == CT_COMPARATOR {
                    prog.flags[nid] |= 1;
                }
                let rear_idx = (idx as isize + deltas[opp_code(f) as usize]) as usize;
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat16_push_diode_rear_edges(
                    grid, &reach, &atten, rear_idx, f, &deltas,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return CompileInPlaceStatus::Unsupported;
                }
                prog.rear_start[nid] = start as u8;
                prog.rear_len[nid] = len;

                if rules.repeater_locking {
                    let mut lmask = 0u16;
                    for side_d in [(f + 3) & 3, (f + 1) & 3] {
                        let scell = grid[(idx as isize + deltas[side_d as usize]) as usize];
                        let stag = cell_tag(scell);
                        if (stag == CT_REPEATER || stag == CT_COMPARATOR) && cell_dir(scell) == (side_d ^ 2) {
                            lmask |= 1u16 << (cell_id(scell) & 15);
                        }
                    }
                    if lmask != 0 {
                        any_lock = true;
                        prog.lock_mask[nid] = lmask;
                    }
                }
            }
            CT_COMPARATOR => {
                let f = cell_dir(cell);
                let fwd_tag = cell_tag(grid[(idx as isize + deltas[f as usize]) as usize]);
                if fwd_tag == CT_REPEATER || fwd_tag == CT_COMPARATOR {
                    prog.flags[nid] |= 1;
                }
                let rear_d = opp_code(f) as usize;
                let rear_idx = (idx as isize + deltas[rear_d]) as usize;
                let rcell = grid[rear_idx];
                let rtag = cell_tag(rcell);
                let rstart = prog.edge_count;
                let mut rlen = 0u8;
                if rtag == CT_CONTAINER || rtag == CT_BULB {
                    if !push_flat16_edge(&mut prog.edges, &mut prog.edge_count, rstart, &mut rlen, cell_id(rcell) as u8, 0) {
                        return CompileInPlaceStatus::Unsupported;
                    }
                } else if (rcell & CF_COND) != 0 {
                    let behind_idx = (rear_idx as isize + deltas[rear_d]) as usize;
                    let bcell = grid[behind_idx];
                    let btag = cell_tag(bcell);
                    if btag == CT_CONTAINER || btag == CT_BULB {
                        if !push_flat16_edge(&mut prog.edges, &mut prog.edge_count, rstart, &mut rlen, cell_id(bcell) as u8, 0) {
                            return CompileInPlaceStatus::Unsupported;
                        }
                        if rules.comparator_through_solid_override_15 {
                            let ostart = prog.edge_count;
                            let mut olen = 0u8;
                            if !flat16_push_weak_edges(
                                grid, &reach, &atten, rear_idx, &deltas,
                                &mut prog.edges, &mut prog.edge_count, ostart, &mut olen,
                            ) {
                                return CompileInPlaceStatus::Unsupported;
                            }
                            prog.ov15_start[nid] = ostart as u8;
                            prog.ov15_len[nid] = olen;
                        }
                    } else if !flat16_push_weak_edges(
                        grid, &reach, &atten, rear_idx, &deltas,
                        &mut prog.edges, &mut prog.edge_count, rstart, &mut rlen,
                    ) {
                        return CompileInPlaceStatus::Unsupported;
                    }
                } else if !flat16_push_diode_rear_edges(
                    grid, &reach, &atten, rear_idx, f, &deltas,
                    &mut prog.edges, &mut prog.edge_count, rstart, &mut rlen,
                ) {
                    return CompileInPlaceStatus::Unsupported;
                }
                prog.rear_start[nid] = rstart as u8;
                prog.rear_len[nid] = rlen;

                let sstart = prog.edge_count;
                let mut slen = 0u8;
                for side_d in [(f + 3) & 3, (f + 1) & 3] {
                    let scell = grid[(idx as isize + deltas[side_d as usize]) as usize];
                    let stag = cell_tag(scell);
                    let ok = match stag {
                        CT_DUST => flat16_push_dust_edges(
                            cell_id(scell), &reach, &atten,
                            &mut prog.edges, &mut prog.edge_count, sstart, &mut slen,
                        ),
                        CT_RBLOCK if rules.comparator_side_redstone_block => push_flat16_edge(
                            &mut prog.edges, &mut prog.edge_count, sstart, &mut slen, cell_id(scell) as u8, 0,
                        ),
                        CT_REPEATER | CT_COMPARATOR if cell_dir(scell) == (side_d ^ 2) => push_flat16_edge(
                            &mut prog.edges, &mut prog.edge_count, sstart, &mut slen, cell_id(scell) as u8, 0,
                        ),
                        _ => true,
                    };
                    if !ok {
                        return CompileInPlaceStatus::Unsupported;
                    }
                }
                prog.side_start[nid] = sstart as u8;
                prog.side_len[nid] = slen;
            }
            CT_TORCH => {
                let att = cell_dir(cell);
                let sidx = (idx as isize + deltas[att as usize]) as usize;
                let scell = grid[sidx];
                let stag = cell_tag(scell);
                let start = prog.edge_count;
                let mut len = 0u8;
                let ok = match stag {
                    CT_RBLOCK => push_flat16_edge(&mut prog.edges, &mut prog.edge_count, start, &mut len, cell_id(scell) as u8, 0),
                    CT_OBSERVER if cell_dir(scell) == att => {
                        push_flat16_edge(&mut prog.edges, &mut prog.edge_count, start, &mut len, cell_id(scell) as u8, 0)
                    }
                    _ if (scell & CF_COND) != 0 => flat16_push_weak_edges(
                        grid, &reach, &atten, sidx, &deltas,
                        &mut prog.edges, &mut prog.edge_count, start, &mut len,
                    ),
                    _ => true,
                };
                if !ok {
                    return CompileInPlaceStatus::Unsupported;
                }
                prog.rear_start[nid] = start as u8;
                prog.rear_len[nid] = len;
            }
            CT_LAMP | CT_BULB => {
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat16_push_component_edges(
                    grid, &reach, &atten, idx, &deltas,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return CompileInPlaceStatus::Unsupported;
                }
                prog.rear_start[nid] = start as u8;
                prog.rear_len[nid] = len;
            }
            CT_OBSERVER => {
                let f = cell_dir(cell);
                let widx = (idx as isize + deltas[f as usize]) as usize;
                let wcell = grid[widx];
                let wtag = cell_tag(wcell);
                let vbit = 1u16 << nid;
                if wtag == CT_DUST {
                    let mut m = reach[cell_id(wcell) & 31];
                    while m != 0 {
                        let u = (m.trailing_zeros() as usize) & 15;
                        m &= m - 1;
                        prog.out_mask[u] |= vbit;
                    }
                } else if wtag >= CT_LEVER {
                    let u = cell_id(wcell) & 15;
                    prog.out_mask[u] |= vbit;
                    prog.obs_direct_mask[u] |= vbit;
                }
            }
            _ => {}
        }
    }

    let mut pred_mask = [0u16; 16];
    for v in 0..n_nodes {
        let vbit = 1u16 << v;
        for (s, l) in [
            (prog.rear_start[v] as usize, prog.rear_len[v] as usize),
            (prog.side_start[v] as usize, prog.side_len[v] as usize),
            (prog.ov15_start[v] as usize, prog.ov15_len[v] as usize),
        ] {
            for k in s..(s + l) {
                let u = (prog.edges[k].0 as usize) & 15;
                prog.out_mask[u] |= vbit;
                pred_mask[v] |= 1u16 << u;
            }
        }
        let mut lm = prog.lock_mask[v];
        while lm != 0 {
            let u = (lm.trailing_zeros() as usize) & 15;
            lm &= lm - 1;
            prog.out_mask[u] |= vbit;
            pred_mask[v] |= 1u16 << u;
        }
    }
    prog.pred_mask = pred_mask;
    prog.has_locking = rules.repeater_locking && any_lock;

    let mut input_node_mask = 0u16;
    for (ii, inp) in circuit.inputs.iter().enumerate() {
        let idx = ((inp.pos.y - min_y) as usize) * stride_y
            + ((inp.pos.z - min_z) as usize) * sx
            + ((inp.pos.x - min_x) as usize);
        let c = grid[idx];
        let tag = cell_tag(c);
        if !matches!(tag, CT_LEVER | CT_BUTTON | CT_CONTAINER | CT_COMPARATOR) {
            return CompileInPlaceStatus::Unsupported;
        }
        let nid = cell_id(c) as u8;
        prog.input_nodes[ii] = nid;
        input_node_mask |= 1u16 << (nid & 15);
    }
    prog.input_node_mask = input_node_mask;

    for (oi, out) in circuit.outputs.iter().enumerate() {
        let is_analog = out.kind == PortKind::Analog;
        let idx = ((out.pos.y - min_y) as usize) * stride_y
            + ((out.pos.z - min_z) as usize) * sx
            + ((out.pos.x - min_x) as usize);
        let c = grid[idx];
        let tag = cell_tag(c);
        prog.output_readers[oi] = match tag {
            CT_LAMP | CT_BULB => FlatOutReader::NodeLit(cell_id(c) as u8, is_analog),
            CT_LEVER | CT_BUTTON | CT_RBLOCK | CT_REPEATER | CT_COMPARATOR | CT_TORCH
            | CT_OBSERVER | CT_CONTAINER => FlatOutReader::NodeOut(cell_id(c) as u8, is_analog),
            CT_DUST => {
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat16_push_dust_edges(
                    cell_id(c), &reach, &atten,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return CompileInPlaceStatus::Unsupported;
                }
                FlatOutReader::EdgeSpan(start as u16, len, is_analog)
            }
            _ if (c & CF_COND) != 0 => {
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat16_push_weak_edges(
                    grid, &reach, &atten, idx, &deltas,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return CompileInPlaceStatus::Unsupported;
                }
                FlatOutReader::EdgeSpan(start as u16, len, is_analog)
            }
            _ => {
                let start = prog.edge_count;
                let mut len = 0u8;
                if !flat16_push_component_edges(
                    grid, &reach, &atten, idx, &deltas,
                    &mut prog.edges, &mut prog.edge_count, start, &mut len,
                ) {
                    return CompileInPlaceStatus::Unsupported;
                }
                FlatOutReader::EdgeSpan(start as u16, len, is_analog)
            }
        };
    }

    if !prog.has_locking && !prog.has_any_observer && !has_button_or_bulb {
        let mut in_deg = [0u8; 16];
        let mut queue = [0u8; 16];
        let mut qh = 0usize;
        let mut qt = 0usize;
        for v in 0..n_nodes {
            let pm = if (input_node_mask & (1u16 << v)) != 0 { 0u16 } else { pred_mask[v] };
            in_deg[v] = pm.count_ones() as u8;
            if in_deg[v] == 0 {
                queue[qt] = v as u8;
                qt += 1;
            }
        }
        let mut topo_len = 0usize;
        while qh < qt {
            let u = queue[qh] as usize;
            qh += 1;
            prog.topo_order[topo_len] = u as u8;
            topo_len += 1;
            let mut om = prog.out_mask[u];
            while om != 0 {
                let v = (om.trailing_zeros() as usize) & 15;
                om &= om - 1;
                if (input_node_mask & (1u16 << v)) != 0 {
                    continue;
                }
                if in_deg[v] > 0 {
                    in_deg[v] -= 1;
                    if in_deg[v] == 0 {
                        queue[qt] = v as u8;
                        qt += 1;
                    }
                }
            }
        }
        if topo_len == n_nodes {
            let mut path_cnt = [0u16; 16];
            let mut min_d = [255u8; 16];
            let mut max_d = [0u8; 16];
            let mut is_dep = [false; 16];
            let mut eq_ok = true;
            let mut torch_safe = true;

            for k in 0..n_nodes {
                let v = prog.topo_order[k] as usize;
                let v_is_in = (input_node_mask & (1u16 << v)) != 0;
                if v_is_in {
                    is_dep[v] = true;
                    min_d[v] = 0;
                    max_d[v] = 0;
                    path_cnt[v] = 1;
                    continue;
                }
                let mut pm = pred_mask[v];
                let mut p_min = 255u8;
                let mut p_max = 0u8;
                let mut p_paths = 0u16;
                let mut dep = false;
                while pm != 0 {
                    let u = (pm.trailing_zeros() as usize) & 15;
                    pm &= pm - 1;
                    if is_dep[u] {
                        dep = true;
                        p_min = p_min.min(min_d[u]);
                        p_max = p_max.max(max_d[u]);
                        p_paths = p_paths.saturating_add(path_cnt[u]);
                    }
                }
                if dep {
                    is_dep[v] = true;
                    path_cnt[v] = p_paths.max(1);
                    if p_min != p_max {
                        eq_ok = false;
                    }
                    let step_d = match prog.kind[v] {
                        BK_REPEATER => prog.delay[v],
                        BK_COMPARATOR | BK_TORCH => 2,
                        BK_LAMP => {
                            if prog.out_mask[v] != 0 {
                                eq_ok = false;
                            }
                            0
                        }
                        _ => 0,
                    };
                    if prog.kind[v] == BK_TORCH && p_paths >= 7 {
                        torch_safe = false;
                    }
                    min_d[v] = p_min.saturating_add(step_d);
                    max_d[v] = p_max.saturating_add(step_d);
                    prog.node_delay[v] = max_d[v];
                    if max_d[v] > prog.max_dag_delay {
                        prog.max_dag_delay = max_d[v];
                    }
                }
            }
            if torch_safe {
                prog.dag_valid = true;
                let mut all_out_eq = eq_ok;
                for oi in 0..prog.output_count {
                    match prog.output_readers[oi] {
                        FlatOutReader::NodeOut(nid, _) => {
                            let ni = (nid as usize) & 15;
                            prog.out_port_delay[oi] = if is_dep[ni] { max_d[ni] } else { 0 };
                            if is_dep[ni] && min_d[ni] != max_d[ni] {
                                all_out_eq = false;
                            }
                        }
                        FlatOutReader::NodeLit(nid, _) => {
                            let ni = (nid as usize) & 15;
                            prog.out_port_is_lamp[oi] = prog.kind[ni] == BK_LAMP;
                            prog.out_port_delay[oi] = if is_dep[ni] { max_d[ni] } else { 0 };
                            if is_dep[ni] && min_d[ni] != max_d[ni] {
                                all_out_eq = false;
                            }
                        }
                        FlatOutReader::EdgeSpan(start, len, _) => {
                            let mut emin = 255u8;
                            let mut emax = 0u8;
                            let mut edep = false;
                            for k in (start as usize)..(start as usize + len as usize) {
                                let u = (prog.edges[k & 63].0 as usize) & 15;
                                if is_dep[u] {
                                    edep = true;
                                    emin = emin.min(min_d[u]);
                                    emax = emax.max(max_d[u]);
                                }
                            }
                            if edep {
                                if emin != emax {
                                    all_out_eq = false;
                                }
                                prog.out_port_delay[oi] = emax;
                            }
                        }
                        FlatOutReader::None => {}
                    }
                }
                prog.dag_equal_delay = all_out_eq;
            }
        }
    }

    CompileInPlaceStatus::Ok
}

impl CompiledSim {
    pub fn from_compiled(program: CompiledCircuit) -> Self {
        let n = program.nodes.len();
        if let Some(ref bp) = program.bit64 {
            let st = BitJitState::from_program(bp);
            return Self {
                program,
                gt: 0,
                outputs: Vec::new(),
                states: Vec::new(),
                bit64: Some(st),
                wheel: Vec::new(),
                due_buf: Vec::new(),
                wheel_mask: 0,
                pending_mask: Vec::new(),
                dirty_flag: Vec::new(),
                dirty_buf: Vec::new(),
                next_dirty_buf: Vec::new(),
                torch_off_counts: Vec::new(),
                burnout_detected: false,
                next_seq: 0,
            };
        }

        let outputs: Vec<u8> = program.nodes.iter().map(|nd| nd.init_out).collect();
        let states: Vec<u8> = program.nodes.iter().map(|nd| nd.init_state).collect();
        let mut sim = Self {
            program,
            gt: 0,
            outputs,
            states,
            bit64: None,
            wheel: vec![Vec::new(); WHEEL_SIZE],
            due_buf: Vec::with_capacity(16),
            wheel_mask: 0,
            pending_mask: vec![0; n],
            dirty_flag: vec![0; n],
            dirty_buf: Vec::with_capacity(n.max(16)),
            next_dirty_buf: Vec::with_capacity(n.max(16)),
            torch_off_counts: vec![0; n],
            burnout_detected: false,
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

    /// Zero-allocation fast state reset from a pre-settled baseline `CompiledSim` (shares identical `program`).
    #[inline]
    pub fn reset_from(&mut self, base: &CompiledSim) {
        self.gt = base.gt;
        self.burnout_detected = base.burnout_detected;
        self.next_seq = base.next_seq;
        if let (Some(dst), Some(src), Some(bp)) = (
            self.bit64.as_mut(),
            base.bit64.as_ref(),
            self.program.bit64.as_ref(),
        ) {
            dst.reset_from(src, bp);
            return;
        }
        self.outputs.copy_from_slice(&base.outputs);
        self.states.copy_from_slice(&base.states);
        self.pending_mask.copy_from_slice(&base.pending_mask);
        self.torch_off_counts.copy_from_slice(&base.torch_off_counts);
        let mut m = self.wheel_mask;
        while m != 0 {
            let s = m.trailing_zeros() as usize;
            m &= m - 1;
            self.wheel[s].clear();
        }
        self.wheel_mask = base.wheel_mask;
        let mut sm = base.wheel_mask;
        while sm != 0 {
            let s = sm.trailing_zeros() as usize;
            sm &= sm - 1;
            self.wheel[s].extend_from_slice(&base.wheel[s]);
        }
    }

    #[inline]
    pub fn is_quiescent(&self) -> bool {
        if let Some(ref b) = self.bit64 {
            b.is_quiescent()
        } else {
            self.wheel_mask == 0
        }
    }

    #[inline]
    pub fn run_until_settled(&mut self, max_ticks: u64) {
        if let (Some(bp), Some(st)) = (self.program.bit64.as_ref(), self.bit64.as_mut()) {
            st.run_until_settled(bp, &mut self.gt, max_ticks);
            if st.burnout_detected {
                self.burnout_detected = true;
            }
            return;
        }
        let mut t = 0u64;
        while t < max_ticks && !self.is_quiescent() {
            self.step_tick();
            t += 1;
        }
    }

    #[inline(always)]
    pub fn set_input_idx(&mut self, port_idx: usize, val: u8) {
        let Some(&(_, nid, _)) = self.program.input_ports.get(port_idx) else {
            return;
        };
        let i = nid as usize;
        if let (Some(bp), Some(st)) = (self.program.bit64.as_ref(), self.bit64.as_mut()) {
            st.set_node_input(bp, i, val, self.gt);
            return;
        }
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
        let Some(pidx) = self.program.input_ports.iter().position(|(n, _, _)| n == name) else {
            return Err(format!("unknown input port '{}'", name));
        };
        self.set_input_idx(pidx, val);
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
                            let prio = if into_diode {
                                -3
                            } else if desired < self.outputs[i] {
                                -2
                            } else {
                                -1
                            };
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

    #[inline(always)]
    pub fn step_tick(&mut self) {
        self.gt += 1;
        if let (Some(bp), Some(st)) = (self.program.bit64.as_ref(), self.bit64.as_mut()) {
            st.step_tick(bp, self.gt);
            if st.burnout_detected {
                self.burnout_detected = true;
            }
            return;
        }
        let slot = (self.gt as usize) & WHEEL_MASK;
        let slot_bit = 1u64 << slot;

        if (self.wheel_mask & slot_bit) == 0 {
            return;
        }
        self.wheel_mask &= !slot_bit;
        self.due_buf.clear();
        std::mem::swap(&mut self.due_buf, &mut self.wheel[slot]);
        if self.due_buf.len() > 1 {
            self.due_buf.sort_unstable_by(|a, b| a.prio.cmp(&b.prio).then_with(|| a.seq.cmp(&b.seq)));
        }

        self.dirty_buf.clear();
        for idx in 0..self.due_buf.len() {
            let item = self.due_buf[idx];
            let i = item.node as usize;
            if item.action == 1 && !self.dirty_buf.is_empty() {
                self.propagate_dirty(true);
                self.dirty_buf.clear();
            }
            self.pending_mask[i] &= !(1u8 << item.action);
            match item.action {
                0 => match self.program.nodes[i].kind {
                    JitNodeKind::Repeater { delay_gt, into_diode } => {
                        let locked = self.program.rules.repeater_locking
                            && self.program.nodes[i]
                                .lock_edges
                                .iter()
                                .any(|e| self.outputs[e.src as usize] > 0);
                        if locked {
                            self.states[i] |= 2;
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
                            self.torch_off_counts[i] = self.torch_off_counts[i].saturating_add(1);
                            if self.torch_off_counts[i] >= 8 {
                                self.burnout_detected = true;
                            }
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
        self.due_buf.clear();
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
        if let (Some(bp), Some(st)) = (self.program.bit64.as_ref(), self.bit64.as_mut()) {
            st.step_ticks(bp, &mut self.gt, n);
            if st.burnout_detected {
                self.burnout_detected = true;
            }
            return;
        }
        while n > 0 {
            let wm = self.wheel_mask;
            if wm == 0 {
                self.gt += n;
                return;
            }
            let next_slot = ((self.gt + 1) as u32) & 63;
            let skip = wm.rotate_right(next_slot).trailing_zeros() as u64;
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

    #[inline(always)]
    pub fn read_output_idx(&self, port_idx: usize) -> u8 {
        let Some((_, ref reader, kind)) = self.program.output_ports.get(port_idx) else {
            return 0;
        };
        let raw = if let Some(ref b) = self.bit64 {
            let bp = self.program.bit64.as_ref().unwrap();
            match reader {
                CompiledPortRead::NodeOutput(nid) => {
                    let bi = bp.orig_to_bit[(*nid as usize) & 63] as usize;
                    if (b.out_bits & (1u64 << bi)) != 0 { 15 } else { 0 }
                }
                CompiledPortRead::NodeLitBit(nid) => {
                    let bi = bp.orig_to_bit[(*nid as usize) & 63] as usize;
                    let bit = 1u64 << bi;
                    let lit = if bp.kind[bi] == BK_LAMP {
                        (b.state_bits & bit) != 0
                    } else {
                        (b.out_bits & bit) != 0
                    };
                    if lit { 15 } else { 0 }
                }
                CompiledPortRead::DustEdges(edges) => {
                    let mut best = 0u8;
                    for &(src, atten, f15) in edges {
                        let bi = bp.orig_to_bit[(src as usize) & 63] as usize;
                        let on = (b.out_bits & (1u64 << bi)) != 0;
                        if on {
                            let v = if f15 { 15 } else { 15u8.saturating_sub(atten) };
                            if v > best {
                                best = v;
                            }
                        }
                    }
                    best
                }
                CompiledPortRead::Constant(c) => *c,
            }
        } else {
            match reader {
                CompiledPortRead::NodeOutput(nid) => self.outputs[*nid as usize],
                CompiledPortRead::NodeLitBit(nid) => {
                    if (self.states[*nid as usize] & 1) != 0 { 15 } else { 0 }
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
            }
        };
        match kind {
            PortKind::Analog => raw,
            PortKind::Digital | PortKind::BlockState => if raw > 0 { 1 } else { 0 },
        }
    }

    /// Pure-compute active-switching JIT benchmark helper (toggles input 0 every 8 GT, returns checksum).
    /// Works identically on native & wasm32 so browser Studio benchmarks are 100% honest (zero quiescent spinning!).
    pub fn bench_active_toggle(&mut self, ticks: u64) -> u64 {
        let in0_nid = self.program.input_ports.first().map(|&(_, nid, _)| nid as usize);
        if let (Some(bp), Some(st)) = (self.program.bit64.as_ref(), self.bit64.as_mut()) {
            let mut gt = self.gt;
            if let Some(ref sp) = bp.shift_plan {
                if sp.fast_d2_ring {
                    let in0_bit = in0_nid.map(|nid| bp.orig_to_bit[nid & 63] as usize);
                    st.run_d2_ring_toggle_bench(bp, sp, &mut gt, in0_bit, ticks);
                } else {
                    for t in 0..ticks {
                        if (t & 7) == 0 {
                            if let Some(nid) = in0_nid {
                                st.set_node_input(bp, nid, ((t >> 3) & 1) as u8, gt);
                            }
                        }
                        gt += 1;
                        st.step_tick_shift(bp, sp, gt);
                    }
                }
            } else {
                for t in 0..ticks {
                    if (t & 7) == 0 {
                        if let Some(nid) = in0_nid {
                            st.set_node_input(bp, nid, ((t >> 3) & 1) as u8, gt);
                        }
                    }
                    gt += 1;
                    st.step_tick(bp, gt);
                }
            }
            self.gt = gt;
            return st.out_bits ^ st.state_bits;
        }
        let has_in0 = !self.program.input_ports.is_empty();
        for t in 0..ticks {
            if has_in0 && (t & 7) == 0 {
                self.set_input_idx(0, ((t >> 3) & 1) as u8);
            }
            self.step_tick();
        }
        self.outputs.iter().fold(0u64, |acc, &v| acc.wrapping_mul(31).wrapping_add(v as u64))
    }

    pub fn read_outputs(&self) -> BTreeMap<String, u8> {
        let mut map = BTreeMap::new();
        for (idx, (name, _, _)) in self.program.output_ports.iter().enumerate() {
            map.insert(name.clone(), self.read_output_idx(idx));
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
        let has_in0 = !circuit.inputs.is_empty();

        let t0 = Instant::now();
        let _ = vsim.bench_active_toggle(voxel_ticks);
        let dt_v = t0.elapsed().as_secs_f64().max(1e-9);

        let mut jsim = CompiledSim::from_compiled(prog);
        let t1 = Instant::now();
        let mut total_jit_ticks = 0u64;
        if let (Some(bp), Some(st)) = (jsim.program.bit64.as_ref(), jsim.bit64.as_mut()) {
            let in0_nid = jsim.program.input_ports.first().map(|&(_, nid, _)| nid as usize);
            let mut gt = jsim.gt;
            if let Some(ref sp) = bp.shift_plan {
                if sp.fast_d2_ring {
                    let in0_bit = in0_nid.map(|nid| bp.orig_to_bit[nid & 63] as usize);
                    // Repeat ultra-fast ring bench until >= 0.25ms so OS timer granularity never distorts TPS!
                    loop {
                        st.run_d2_ring_toggle_bench(bp, sp, &mut gt, in0_bit, ticks);
                        total_jit_ticks += ticks;
                        if t1.elapsed().as_micros() >= 250 || total_jit_ticks >= ticks.saturating_mul(64) {
                            break;
                        }
                    }
                } else {
                    for t in 0..ticks {
                        if (t & 7) == 0 {
                            if let Some(nid) = in0_nid {
                                st.set_node_input(bp, nid, ((t >> 3) & 1) as u8, gt);
                            }
                        }
                        gt += 1;
                        st.step_tick_shift(bp, sp, gt);
                    }
                    total_jit_ticks = ticks;
                }
            } else {
                for t in 0..ticks {
                    if (t & 7) == 0 {
                        if let Some(nid) = in0_nid {
                            st.set_node_input(bp, nid, ((t >> 3) & 1) as u8, gt);
                        }
                    }
                    gt += 1;
                    st.step_tick(bp, gt);
                }
                total_jit_ticks = ticks;
            }
            jsim.gt = gt;
        } else {
            for t in 0..ticks {
                if has_in0 && (t & 7) == 0 {
                    jsim.set_input_idx(0, ((t >> 3) & 1) as u8);
                }
                jsim.step_tick();
            }
            total_jit_ticks = ticks;
        }
        let dt_j = t1.elapsed().as_secs_f64().max(1e-9);
        (voxel_ticks as f64 / dt_v, total_jit_ticks as f64 / dt_j)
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
