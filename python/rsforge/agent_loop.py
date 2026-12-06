"""Autonomous Agentic CEGIS + Hill-Climbing Loop for Minecraft Redstone Design.

Demonstrates how an AI agent (or automated synthesis pipeline) iterates between:
  1. Structured circuit drafting / seeding
  2. Multi-modal formal verification (Truth Table + Symbolic SAT + Hazards + DRC + Tileability)
  3. Diagnostic counterexample feedback
  4. High-speed Rust hill-climbing / simulated annealing compaction & latency optimization
"""

from __future__ import annotations
from dataclasses import dataclass, field
from typing import Any, Dict, List, Optional, Tuple

from .client import RedstoneEngine


@dataclass
class SynthesisResult:
    verified: bool
    circuit: Dict[str, Any]
    truth_table: Dict[str, Any]
    symbolic_sat: Dict[str, Any]
    hazards: Dict[str, Any]
    tileability: Optional[Dict[str, Any]]
    optimization: Dict[str, Any]
    diagnostics: List[str] = field(default_factory=list)


def diagnose_failure(tt_report: Dict[str, Any], drc: Dict[str, Any]) -> List[str]:
    """Produce human- & LLM-readable redstone engineering diagnostics from formal counterexamples."""
    notes: List[str] = []
    if not drc.get("valid", True):
        for iss in drc.get("issues", [])[:5]:
            notes.append(f"[DRC {iss['code']}] {iss['message']}")
    if tt_report.get("burnout_count", 0) > 0:
        notes.append("[BURNOUT] Redstone torch burned out (>=8 toggles in 60 GT); add repeater delay or break feedback loop.")
    if tt_report.get("unsettled_count", 0) > 0:
        notes.append("[OSCILLATION] Circuit failed to settle (combinational loop or clock feedback detected).")
    for cex in tt_report.get("counterexamples", [])[:3]:
        notes.append(
            f"[COUNTEREXAMPLE] inputs={cex['inputs']} -> expected={cex['expected']}, got={cex['actual']} (settled={cex['settled']})"
        )
    return notes


def verify_and_hill_climb(
    engine: RedstoneEngine,
    initial_circuit: Dict[str, Any],
    spec: str,
    objective: str = "balanced",
    strategy: str = "hybrid",
    steps: int = 1200,
    restarts: int = 2,
    seed: int = 42,
    tile_stride: Optional[Tuple[int, int, int]] = None,
    editable_bounds: Optional[Tuple[Tuple[int, int, int], Tuple[int, int, int]]] = None,
) -> SynthesisResult:
    """Full formal-verification + hill-climbing pipeline ready for autonomous agents."""
    opt = engine.hill_climb(
        initial_circuit,
        spec=spec,
        strategy=strategy,
        objective=objective,
        steps=steps,
        restarts=restarts,
        seed=seed,
        editable_bounds=editable_bounds,
        tile_stride=tile_stride,
    )
    best = opt["best_circuit"]
    tt = engine.verify_truth_table(best, spec=spec)
    sat = engine.verify_symbolic_sat(best, spec=spec)
    hazards = engine.verify_hazards(best)
    tile = engine.verify_tileable(best, stride=tile_stride) if tile_stride else None
    diags = diagnose_failure(tt, tt.get("drc", {}))
    if not hazards.get("glitch_free", True):
        diags.append(
            f"[HAZARD] {hazards['hazard_count']} transient glitch(es) across {hazards['transitions_tested']} transitions; equalize path delays with repeaters."
        )
    if tile and not tile.get("tileable", True):
        diags.append(f"[TILEABILITY] {tile.get('crosstalk_witness')} leaked={tile.get('leaked_positions')}")

    return SynthesisResult(
        verified=bool(tt["verified"]) and (tile is None or bool(tile["tileable"])),
        circuit=best,
        truth_table=tt,
        symbolic_sat=sat,
        hazards=hazards,
        tileability=tile,
        optimization=opt,
        diagnostics=diags,
    )
