#!/usr/bin/env python3
"""Does a circuit end the same way in the game when its blocks are placed in another order?

Builds the settling circuits that differed between the engine and Java 1.21.4 in `rare_cases.json` three times each:
in the usual order, backwards and shuffled. A circuit that ends the same way every time and still differs from the
engine points at the engine; one that does not depends on how it was built.

Needs what `live_parity_recorder.py` needs: the server with RCON and the signed-in rendered client on it.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path
from typing import Any, Dict, List

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live_parity_old_versions as old  # noqa: E402
import live_parity_recorder as R  # noqa: E402
from rsforge import mc_server  # noqa: E402

CASES = {"sticky": (1028, 1045, 1055), "bulbs": (1017, 1022, 1034, 1049), "dynamic": (1030, 1051), "chaos": (1143,)}
deploy_in_usual_order = mc_server.deploy_circuit


class Later:
    """Passes commands on until the first block is placed, and keeps the rest."""

    def __init__(self, rcon: Any):
        self.rcon, self.cmds = rcon, []  # type: ignore[var-annotated]

    def command(self, cmd: str, *args: Any, **kw: Any) -> str:
        if not self.cmds and not cmd.startswith("setblock"):
            return self.rcon.command(cmd, *args, **kw)
        self.cmds.append(cmd)
        return ""

    def __getattr__(self, name: str) -> Any:
        return getattr(self.rcon, name)


def deploy(order: int) -> Any:
    def run(rcon: Any, circuit: Dict[str, Any], origin: R.Pos = (0, -59, 0), **kw: Any) -> R.Pos:
        later = Later(rcon)
        off = deploy_in_usual_order(later, circuit, origin=origin, **kw)  # type: ignore[arg-type]
        for cmd in old.reorder(later.cmds, circuit, off, order) if order else later.cmds:
            rcon.command(cmd)
        return off

    return run


def order_probes(lab: R.Lab) -> List[Dict[str, Any]]:
    probes: List[Dict[str, Any]] = []
    table: Dict[str, Any] = {}
    for mode, seeds in CASES.items():
        for seed in seeds:
            row = []
            for order, name in enumerate(old.ORDERS):
                mc_server.deploy_circuit = deploy(order)
                try:
                    p = R.fuzz_probe(lab, mode, seed)
                finally:
                    mc_server.deploy_circuit = deploy_in_usual_order
                p["name"], p["build_order"] = f"order_{mode}_{seed}_{name.replace(' ', '_')}", name
                row.append(p)
            same = [p["observed"] == row[0]["observed"] for p in row]
            table[f"{mode}_{seed}"] = {"same_in_every_order": all(same), "orders": {
                n: {"ends_like_the_first": s, "diffs_to_engine": len(p["engine"]["diffs"])} for n, s, p in zip(old.ORDERS, same, row)}}
            print(f"  {mode}_{seed}: {table[f'{mode}_{seed}']}", flush=True)
            probes += row
    lab.summary["orders"] = table
    lab.summary["notes"] = "Build orders: blocks without support needs first, then those that lie on or hang from others; backwards and shuffled change the order inside both groups, with rails first in the second. diffs_to_engine counts the cells of the first differing snapshot."
    return probes


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    ap.add_argument("--port", type=int, default=25565)
    ap.add_argument("--rcon-port", type=int, default=25575)
    ap.add_argument("--rcon-password-file", type=Path)
    args = ap.parse_args()
    R.SECTIONS["order"] = ("order_check", order_probes)
    sys.argv = [sys.argv[0], "--sections", "order", "--port", str(args.port), "--rcon-port", str(args.rcon_port)]
    sys.argv += ["--rcon-password-file", str(args.rcon_password_file)] if args.rcon_password_file else []
    return R.main()


if __name__ == "__main__":
    raise SystemExit(main())
