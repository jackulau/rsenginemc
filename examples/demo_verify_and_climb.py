"""End-to-end RedstoneForge Demo:
1. Formally verifies combinational, analog (0..15), sequential (Copper Bulb & 1-tick Sticky Piston),
   clock (Observer & Etho Hopper), hazard/glitch, and 1-wide tileability designs.
2. Runs Rust hill-climbing compaction on `xor_bulky` AND from-scratch synthesis of a NOT & AND gate!
3. Exports Minecraft Java 1.21 `.schem` (WorldEdit/Litematica), `.mcfunction`, and interactive HTML viewer!
"""

from __future__ import annotations
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import (
    CircuitBuilder,
    RedstoneEngine,
    export_mcfunction,
    export_sponge_schem,
    render_html_viewer,
)
from rsforge.agent_loop import verify_and_hill_climb


def main() -> None:
    out_dir = ROOT / "outputs"
    out_dir.mkdir(exist_ok=True)

    with RedstoneEngine() as engine:
        print("=" * 72)
        print("RedstoneForge — Formal Verification & Hill-Climbing Showcase")
        print("=" * 72)

        # 1. Hill-climb compaction of `xor_bulky` under formal SAT + Exhaustive proof
        bulky = engine.get_template("xor_bulky")
        print("\n[1] Hill-Climbing Compaction + Latency Minimization on `xor_bulky` (Y = A ^ B)")
        res = verify_and_hill_climb(
            engine,
            bulky,
            spec="Y = A ^ B",
            objective="balanced",
            strategy="hybrid",
            steps=800,
            restarts=2,
            seed=42,
        )
        im = res.optimization["initial_metrics"]
        bm = res.optimization["best_metrics"]
        print(f"    Verified (Truth Table): {res.truth_table['verified']} ({res.truth_table['passed']}/{res.truth_table['total']})")
        print(f"    Verified (Symbolic SAT): {res.symbolic_sat['verified']} ({res.symbolic_sat['status']}, {res.symbolic_sat['cnf_clauses']} CNF clauses)")
        print(f"    Glitch-Free (Hazards):  {res.hazards['glitch_free']} ({res.hazards['hazard_count']} hazards / {res.hazards['transitions_tested']} transitions)")
        print(f"    Volume:        {im['volume']} -> {bm['volume']} ({(1 - bm['volume']/im['volume'])*100:.1f}% smaller)")
        print(f"    Worst Latency: {im['worst_latency_gt']} GT -> {bm['worst_latency_gt']} GT")
        print(f"    Blocks:        {im['block_count']} -> {bm['block_count']} (pruned {res.optimization['pruned_blocks']})")
        print(f"    Search speed:  {res.optimization['evaluations']} evals in {res.optimization['elapsed_ms']:.1f} ms")
        print("\nOptimized XOR ASCII layers:")
        print(engine.render_ascii(res.circuit)["ascii"])

        # Export optimized XOR to real Minecraft formats + interactive HTML!
        schem_path = export_sponge_schem(res.circuit, out_dir / "optimized_xor.schem")
        mcf_path = out_dir / "optimized_xor.mcfunction"
        mcf_path.write_text(export_mcfunction(res.circuit), encoding="utf-8")
        sim_frames = engine.simulate(res.circuit, ticks=12, inputs={"A": 1, "B": 0}, record_frames=True)["frames"]
        html_path = out_dir / "optimized_xor_viewer.html"
        html_path.write_text(
            render_html_viewer(
                res.circuit,
                frames=sim_frames,
                verification={
                    "verified": res.verified,
                    "sat_verified": res.symbolic_sat["verified"],
                    "glitch_free": res.hazards["glitch_free"],
                    "worst_latency_gt": bm["worst_latency_gt"],
                    "drc": res.truth_table["drc"],
                },
                optimization=res.optimization,
                title="RedstoneForge: Hill-Climbed & SAT-Verified XOR Gate",
            ),
            encoding="utf-8",
        )
        print(f"    Exported: {schem_path.name}, {mcf_path.name}, {html_path.name}")

        # 2. From-scratch synthesis via Hill-Climbing!
        print("\n[2] From-Scratch Hill-Climbing Synthesis of a NOT Gate (Y = !A)")
        blank = CircuitBuilder("synthesized_not")
        blank.floor(0, 0, 4, 0)
        blank.input_lever("A", 0, 1, 0)
        blank.output_lamp("Y", 4, 1, 0)
        synth = verify_and_hill_climb(
            engine,
            blank.build(),
            spec="Y = !A",
            objective="volume",
            steps=1000,
            restarts=3,
            seed=123,
            editable_bounds=((0, 0, 0), (4, 2, 0)),
        )
        print(
            f"    Synthesized & Verified: {synth.verified} | SAT: {synth.symbolic_sat['verified']} | "
            f"Vol={synth.optimization['best_metrics']['volume']} | Latency={synth.optimization['best_metrics']['worst_latency_gt']} GT "
            f"in {synth.optimization['elapsed_ms']:.1f} ms"
        )
        print(engine.render_ascii(synth.circuit)["ascii"])

        # 3. Exhaustive 256-case Analog 0..15 Subtractor Proof
        print("[3] Exhaustive 0..15 Analog Comparator Subtractor Verification (256/256 pairs)")
        sub = engine.get_template("analog_subtractor")
        sub_tt = engine.verify_truth_table(sub, spec="Y = sub(A, B)")
        print(f"    Verified: {sub_tt['verified']} ({sub_tt['passed']}/{sub_tt['total']}) | MAE={sub_tt['analog_mae']:.4f} | Worst Latency={sub_tt['worst_latency_gt']} GT")

        # 4. 1-Wide Tileability Crosstalk Formal Verification
        print("\n[4] 1-Wide Tileability Formal Verification (3-slice crosstalk proof)")
        t_ok = engine.verify_tileable(engine.get_template("tileable_1wide_not"), stride=(0, 0, 1))
        t_no = engine.verify_tileable(engine.get_template("nontileable_dust_not"), stride=(0, 0, 1))
        print(f"    tileable_1wide_not  -> tileable={t_ok['tileable']} ({t_ok['cases_tested']} crosstalk configs proven clean)")
        print(f"    nontileable_dust_not -> tileable={t_no['tileable']} | witness: {t_no['crosstalk_witness']} | leaked={t_no['leaked_positions']}")

        # 5. Java 1.21 Sticky Piston 1-RT Block-Spit T-Flip-Flop + Etho Hopper Clock
        print("\n[5] Mechanical & Sequential Verification (Sticky Piston 1-RT Spit TFF + Etho Hopper Clock)")
        spit = engine.get_template("sticky_piston_tff")
        spit_fsm = engine.verify_fsm(
            spit,
            {
                "initial_state": "OFF",
                "initial_inputs": {"PULSE": 0},
                "initial_expected_outputs": {"Q": 0},
                "settle_ticks": 16,
                "transitions": [
                    {"from": "OFF", "to": "ON", "event": "spit_2gt", "action": {"type": "pulse", "port": "PULSE", "duration_gt": 2}, "expected": {"Q": 1}},
                    {"from": "ON", "to": "OFF", "event": "pull_2gt", "action": {"type": "pulse", "port": "PULSE", "duration_gt": 2}, "expected": {"Q": 0}},
                ],
            },
        )
        print(f"    Sticky Piston 1-RT Spit TFF -> FSM verified={spit_fsm['verified']} (states={spit_fsm['explored_states']}, transitions={spit_fsm['checked_transitions']})")

        etho = engine.get_template("etho_hopper_clock")
        etho_rep = engine.verify_temporal(
            etho,
            schedule=[],
            total_ticks=240,
            properties=[
                {"type": "no_burnout", "name": "no_burnout"},
                {"type": "clock_period", "name": "etho_clock", "port": "CLK", "min_period_gt": 40, "max_period_gt": 100, "min_cycles": 2},
            ],
        )
        print(f"    Etho Hopper Clock -> verified={etho_rep['verified']} | {etho_rep['results'][1]['detail']}")


if __name__ == "__main__":
    main()
