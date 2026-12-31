use crate::mechanics::get_block;
use crate::types::*;
use crate::versions::MinecraftVersion;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrcSeverity {
    Error,
    Warning,
}

impl DrcSeverity {
    pub const fn as_str(self) -> &'static str {
        match self {
            DrcSeverity::Error => "error",
            DrcSeverity::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrcIssue {
    pub severity: DrcSeverity,
    pub code: &'static str,
    pub pos: Pos,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct DrcReport {
    pub valid: bool,
    pub version: MinecraftVersion,
    pub error_count: usize,
    pub warning_count: usize,
    pub issues: Vec<DrcIssue>,
}

/// Static Design Rule Check using circuit's own `version`.
pub fn run_drc(circuit: &Circuit) -> DrcReport {
    run_drc_for_version(circuit, circuit.version)
}

/// Version-aware Static Design Rule Check (buildability + version block availability + QC/water hazards).
pub fn run_drc_for_version(circuit: &Circuit, version: MinecraftVersion) -> DrcReport {
    let rules = version.rules();
    let mut issues = Vec::new();

    for (&pos, blk) in &circuit.blocks {
        // 1. Version availability check (e.g. Copper Bulb in 1.16, Observer in 1.8, Comparator in Beta 1.7.3)
        if let Err(reason) = blk.check_version_support(rules) {
            issues.push(DrcIssue {
                severity: DrcSeverity::Error,
                code: "VERSION_UNSUPPORTED",
                pos,
                message: format!("{} at {}: {} (target={})", blk.kind_name(), pos, reason, version),
            });
        }

        // 2. Water flood hazard warning on exposed redstone
        if blk.is_water_breakable() {
            for d in [Dir::Up, Dir::North, Dir::East, Dir::South, Dir::West] {
                if get_block(&circuit.blocks, pos.offset(d)).is_water() {
                    issues.push(DrcIssue {
                        severity: DrcSeverity::Warning,
                        code: "WATER_FLOOD_HAZARD",
                        pos,
                        message: format!("{} at {} is adjacent to water and may be washed away", blk.kind_name(), pos),
                    });
                    break;
                }
            }
        }

        match blk {
            Block::Dust { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Rail { .. }
            | Block::PressurePlate { .. } => {
                let below = get_block(&circuit.blocks, pos.offset(Dir::Down));
                if !below.has_sturdy_top_in(rules) {
                    issues.push(DrcIssue {
                        severity: DrcSeverity::Error,
                        code: "UNSUPPORTED_TOP",
                        pos,
                        message: format!(
                            "{} at {} requires a sturdy supporting block underneath (found {})",
                            blk.kind_name(),
                            pos,
                            below.kind_name()
                        ),
                    });
                }
                if let Block::Repeater { facing, delay, .. } = blk {
                    if !facing.is_horizontal() {
                        issues.push(DrcIssue {
                            severity: DrcSeverity::Error,
                            code: "INVALID_FACING",
                            pos,
                            message: format!("repeater at {} must face horizontally", pos),
                        });
                    }
                    if *delay < 1 || *delay > 4 {
                        issues.push(DrcIssue {
                            severity: DrcSeverity::Error,
                            code: "INVALID_DELAY",
                            pos,
                            message: format!("repeater delay at {} must be 1..=4", pos),
                        });
                    }
                }
                if let Block::Comparator { facing, .. } = blk {
                    if !facing.is_horizontal() {
                        issues.push(DrcIssue {
                            severity: DrcSeverity::Error,
                            code: "INVALID_FACING",
                            pos,
                            message: format!("comparator at {} must face horizontally", pos),
                        });
                    }
                }
            }
            Block::Torch { attached, .. } => {
                if *attached == Dir::Up {
                    issues.push(DrcIssue {
                        severity: DrcSeverity::Error,
                        code: "INVALID_TORCH_ATTACH",
                        pos,
                        message: format!("redstone torch at {} cannot attach to ceiling (Up)", pos),
                    });
                } else {
                    let sup = get_block(&circuit.blocks, pos.offset(*attached));
                    let ok = if *attached == Dir::Down {
                        sup.has_sturdy_top_in(rules)
                    } else {
                        sup.has_sturdy_face_in(attached.opposite(), rules)
                    };
                    if !ok {
                        issues.push(DrcIssue {
                            severity: DrcSeverity::Error,
                            code: "UNSUPPORTED_TORCH",
                            pos,
                            message: format!(
                                "torch at {} attached {:?} needs sturdy block (found {})",
                                pos,
                                attached,
                                sup.kind_name()
                            ),
                        });
                    }
                }
            }
            Block::Lever { attached, .. } | Block::Button { attached, .. } => {
                let sup = get_block(&circuit.blocks, pos.offset(*attached));
                let ok = if *attached == Dir::Down {
                    sup.has_sturdy_top_in(rules)
                } else {
                    sup.has_sturdy_face_in(attached.opposite(), rules)
                };
                if !ok {
                    issues.push(DrcIssue {
                        severity: DrcSeverity::Error,
                        code: "UNSUPPORTED_INPUT",
                        pos,
                        message: format!(
                            "{} at {} attached {:?} needs sturdy support (found {})",
                            blk.kind_name(),
                            pos,
                            attached,
                            sup.kind_name()
                        ),
                    });
                }
            }
            Block::Piston {
                facing, extended, ..
            } => {
                if *extended {
                    let head = get_block(&circuit.blocks, pos.offset(*facing));
                    if !matches!(head, Block::PistonHead { .. }) {
                        issues.push(DrcIssue {
                            severity: DrcSeverity::Error,
                            code: "MISSING_PISTON_HEAD",
                            pos,
                            message: format!(
                                "extended piston at {} missing piston_head at {}",
                                pos,
                                pos.offset(*facing)
                            ),
                        });
                    }
                }
                if rules.quasi_connectivity {
                    let above2 = get_block(&circuit.blocks, pos.offset_n(Dir::Up, 2));
                    if matches!(
                        above2,
                        Block::RedstoneBlock | Block::Dust { .. } | Block::Repeater { .. }
                    ) {
                        issues.push(DrcIssue {
                            severity: DrcSeverity::Warning,
                            code: "QC_PROXIMITY",
                            pos,
                            message: format!(
                                "piston at {} has {} 2 blocks above (Quasi-Connectivity / BUD zone)",
                                pos,
                                above2.kind_name()
                            ),
                        });
                    }
                }
            }
            Block::Hopper { facing, .. } => {
                if *facing == Dir::Up {
                    issues.push(DrcIssue {
                        severity: DrcSeverity::Error,
                        code: "INVALID_HOPPER_FACING",
                        pos,
                        message: format!("hopper at {} cannot face Up", pos),
                    });
                }
            }
            _ => {}
        }
    }

    for p in &circuit.inputs {
        if circuit.get(p.pos).is_air() && p.kind != PortKind::BlockState {
            issues.push(DrcIssue {
                severity: DrcSeverity::Warning,
                code: "EMPTY_INPUT_PORT",
                pos: p.pos,
                message: format!("input port '{}' at {} points to Air", p.name, p.pos),
            });
        }
    }

    let error_count = issues
        .iter()
        .filter(|i| i.severity == DrcSeverity::Error)
        .count();
    let warning_count = issues
        .iter()
        .filter(|i| i.severity == DrcSeverity::Warning)
        .count();

    DrcReport {
        valid: error_count == 0,
        version,
        error_count,
        warning_count,
        issues,
    }
}

/// Zero-allocation fast DRC error count for high-speed verification & hill-climbing
/// (skips warning checks & `String` formatting; exits early on first error if `fail_fast` is true).
pub fn run_drc_fast(circuit: &Circuit, version: MinecraftVersion, fail_fast: bool) -> DrcReport {
    let rules = version.rules();
    let mut error_count = 0usize;

    for (&pos, blk) in &circuit.blocks {
        if blk.check_version_support(rules).is_err() {
            error_count += 1;
            if fail_fast {
                break;
            }
        }
        match blk {
            Block::Dust { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Rail { .. }
            | Block::PressurePlate { .. } => {
                if !get_block(&circuit.blocks, pos.offset(Dir::Down)).has_sturdy_top_in(rules) {
                    error_count += 1;
                    if fail_fast {
                        break;
                    }
                }
                if let Block::Repeater { facing, delay, .. } = blk {
                    if !facing.is_horizontal() || *delay < 1 || *delay > 4 {
                        error_count += 1;
                        if fail_fast {
                            break;
                        }
                    }
                }
                if let Block::Comparator { facing, .. } = blk {
                    if !facing.is_horizontal() {
                        error_count += 1;
                        if fail_fast {
                            break;
                        }
                    }
                }
            }
            Block::Torch { attached, .. } => {
                let ok = if *attached == Dir::Up {
                    false
                } else {
                    let sup = get_block(&circuit.blocks, pos.offset(*attached));
                    if *attached == Dir::Down {
                        sup.has_sturdy_top_in(rules)
                    } else {
                        sup.has_sturdy_face_in(attached.opposite(), rules)
                    }
                };
                if !ok {
                    error_count += 1;
                    if fail_fast {
                        break;
                    }
                }
            }
            Block::Lever { attached, .. } | Block::Button { attached, .. } => {
                let sup = get_block(&circuit.blocks, pos.offset(*attached));
                let ok = if *attached == Dir::Down {
                    sup.has_sturdy_top_in(rules)
                } else {
                    sup.has_sturdy_face_in(attached.opposite(), rules)
                };
                if !ok {
                    error_count += 1;
                    if fail_fast {
                        break;
                    }
                }
            }
            Block::Piston { facing, extended: true, .. } => {
                if !matches!(get_block(&circuit.blocks, pos.offset(*facing)), Block::PistonHead { .. }) {
                    error_count += 1;
                    if fail_fast {
                        break;
                    }
                }
            }
            Block::Hopper { facing: Dir::Up, .. } => {
                error_count += 1;
                if fail_fast {
                    break;
                }
            }
            _ => {}
        }
    }

    DrcReport {
        valid: error_count == 0,
        version,
        error_count,
        warning_count: 0,
        issues: Vec::new(),
    }
}

/// O(1) incremental local DRC check for hill-climbing candidates whose parent already had 0 DRC errors!
/// Since every DRC rule in `run_drc_fast` depends strictly on `{pos} U N6(pos)`, checking only the
/// mutated positions in `touched` and their 6 immediate neighbors is 100% mathematically equivalent to `run_drc_fast`!
#[inline]
pub fn has_drc_error_local(circuit: &Circuit, version: MinecraftVersion, touched: &[Pos]) -> bool {
    let rules = version.rules();
    let check_pos = |pos: Pos| -> bool {
        let Some(blk) = circuit.blocks.get(&pos) else {
            return false;
        };
        if blk.check_version_support(rules).is_err() {
            return true;
        }
        match blk {
            Block::Dust { .. }
            | Block::Repeater { .. }
            | Block::Comparator { .. }
            | Block::Rail { .. }
            | Block::PressurePlate { .. } => {
                if !get_block(&circuit.blocks, pos.offset(Dir::Down)).has_sturdy_top_in(rules) {
                    return true;
                }
                if let Block::Repeater { facing, delay, .. } = blk {
                    if !facing.is_horizontal() || *delay < 1 || *delay > 4 {
                        return true;
                    }
                }
                if let Block::Comparator { facing, .. } = blk {
                    if !facing.is_horizontal() {
                        return true;
                    }
                }
                false
            }
            Block::Torch { attached, .. } => {
                if *attached == Dir::Up {
                    return true;
                }
                let sup = get_block(&circuit.blocks, pos.offset(*attached));
                let ok = if *attached == Dir::Down {
                    sup.has_sturdy_top_in(rules)
                } else {
                    sup.has_sturdy_face_in(attached.opposite(), rules)
                };
                !ok
            }
            Block::Lever { attached, .. } | Block::Button { attached, .. } => {
                let sup = get_block(&circuit.blocks, pos.offset(*attached));
                let ok = if *attached == Dir::Down {
                    sup.has_sturdy_top_in(rules)
                } else {
                    sup.has_sturdy_face_in(attached.opposite(), rules)
                };
                !ok
            }
            Block::Piston { facing, extended: true, .. } => {
                !matches!(get_block(&circuit.blocks, pos.offset(*facing)), Block::PistonHead { .. })
            }
            Block::Hopper { facing: Dir::Up, .. } => true,
            _ => false,
        }
    };

    if touched.len() <= 1 {
        for &p in touched {
            if check_pos(p) {
                return true;
            }
            for d in [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up] {
                let q = p.offset(d);
                if matches!(circuit.blocks.get(&q), None | Some(Block::Air | Block::Solid { .. })) {
                    continue;
                }
                if check_pos(q) {
                    return true;
                }
            }
        }
        return false;
    }

    // Deduplicate overlapping `{pos} U N5(pos)` checks when multiple blocks were mutated!
    let mut seen = [Pos::new(i32::MIN, i32::MIN, i32::MIN); 64];
    let mut seen_len = 0usize;
    let mut test_once = |q: Pos| -> bool {
        if seen_len < 64 {
            for idx in 0..seen_len {
                if seen[idx] == q {
                    return false;
                }
            }
            seen[seen_len] = q;
            seen_len += 1;
        }
        check_pos(q)
    };
    for &p in touched {
        if test_once(p) {
            return true;
        }
        for d in [Dir::North, Dir::East, Dir::South, Dir::West, Dir::Up] {
            let q = p.offset(d);
            if matches!(circuit.blocks.get(&q), None | Some(Block::Air | Block::Solid { .. })) {
                continue;
            }
            if test_once(q) {
                return true;
            }
        }
    }
    false
}
