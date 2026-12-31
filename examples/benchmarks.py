"""Unified benchmark runner entry point (delegates to `rsforge.bench`)."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))

from rsforge.bench import format_bench_table, run_benchmarks


def main() -> None:
    p = argparse.ArgumentParser(description="RSEngineMC Unified Benchmark Suite")
    p.add_argument("--suite", default="all", choices=["all", "native", "jit", "verify", "optimize", "trials", "physics", "world", "wasm"])
    p.add_argument("--quick", action="store_true")
    p.add_argument("--filter", default=None)
    p.add_argument("--synth", action="store_true", default=True)
    p.add_argument("--no-wasm", action="store_true")
    p.add_argument("--json", dest="as_json", action="store_true")
    p.add_argument("--markdown", action="store_true")
    p.add_argument("--save", default=None)
    p.add_argument("--compare", default=None)
    args = p.parse_args()

    rep = run_benchmarks(
        suite=args.suite,
        quick=args.quick,
        filter=args.filter,
        include_wasm=not args.no_wasm,
        include_synth=args.synth,
    )
    if args.save:
        Path(args.save).write_text(json.dumps(rep, indent=2), encoding="utf-8")
    baseline = json.loads(Path(args.compare).read_text(encoding="utf-8")) if args.compare else None
    if args.as_json:
        print(json.dumps(rep, indent=2))
    else:
        print(format_bench_table(rep, baseline=baseline, markdown=args.markdown))


if __name__ == "__main__":
    main()
