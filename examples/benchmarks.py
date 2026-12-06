"""Benchmark suite measuring RedstoneForge verification throughput and hill-climbing convergence."""

from __future__ import annotations
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import CircuitBuilder, RedstoneEngine


def main() -> None:
    with RedstoneEngine() as eng:
        print("=" * 72)
        print("RedstoneForge Benchmark Suite")
        print("=" * 72)

        # 1. Compaction benchmarks across multiple objectives on xor_bulky
        bulky = eng.get_template("xor_bulky")
        for obj in ("balanced", "volume", "latency", "glitch_free"):
            res = eng.hill_climb(
                bulky,
                spec="Y = A ^ B",
                objective=obj,
                strategy="hybrid",
                steps=600,
                restarts=2,
                seed=42,
            )
            im, bm = res["initial_metrics"], res["best_metrics"]
            print(
                f"[compact:{obj:<11}] verified={bm['verified']} | "
                f"vol {im['volume']:>3}->{bm['volume']:<3} | "
                f"lat {im['worst_latency_gt']:>2}->{bm['worst_latency_gt']:<2} GT | "
                f"blocks {im['block_count']:>2}->{bm['block_count']:<2} | "
                f"evals={res['evaluations']:>4} ({res['elapsed_ms']:.1f} ms)"
            )

        # 2. From-scratch synthesis benchmarks
        print("-" * 72)
        synth_tasks = [
            ("NOT (Y = !A)", "Y = !A", 1, ((0, 0, 0), (4, 2, 0)), 800),
            ("OR (Y = A | B)", "Y = A | B", 2, ((0, 0, 0), (3, 2, 2)), 1000),
            ("NOR (Y = !(A | B))", "Y = !(A | B)", 2, ((0, 0, 0), (5, 2, 2)), 2500),
        ]
        for label, spec, n_in, bounds, steps in synth_tasks:
            b = CircuitBuilder(label)
            mx, my, mz = bounds[1]
            b.floor(0, 0, mx, mz)
            if n_in == 1:
                b.input_lever("A", 0, 1, 0)
                b.output_lamp("Y", mx, 1, 0)
            else:
                b.input_lever("A", 0, 1, 0)
                b.input_lever("B", 0, 1, mz)
                b.output_lamp("Y", mx, 1, mz // 2)
            res = eng.hill_climb(
                b.build(),
                spec=spec,
                objective="volume",
                strategy="hybrid",
                steps=steps,
                restarts=4,
                seed=77,
                editable_bounds=bounds,
                allow_analog=False,
            )
            bm = res["best_metrics"]
            print(
                f"[synth:{label:<18}] verified={str(bm['verified']):<5} | acc={bm['accuracy']*100:5.1f}% | "
                f"vol={bm['volume']:<3} | lat={bm['worst_latency_gt']} GT | "
                f"evals={res['evaluations']:>4} ({res['elapsed_ms']:.1f} ms)"
            )

        # 3. Exhaustive 256-case analog verification speed
        sub = eng.get_template("analog_subtractor")
        t0 = time.perf_counter()
        rep = eng.verify_truth_table(sub, spec="Y = sub(A, B)")
        dt_ms = (time.perf_counter() - t0) * 1000
        print("-" * 72)
        print(
            f"[analog 16x16=256] verified={rep['verified']} ({rep['passed']}/{rep['total']}) in {dt_ms:.1f} ms"
        )


if __name__ == "__main__":
    main()
