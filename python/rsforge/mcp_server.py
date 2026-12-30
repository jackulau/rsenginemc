"""Zero-dependency Model Context Protocol (MCP) stdio JSON-RPC 2.0 server for RedstoneForge.

Allows any AI agent (Claude, Gemini, Codex, etc.) to natively build, inspect, simulate,
formally verify (Truth Table, SAT, FSM, LTL-B Temporal, Hazards, Tileability),
hill-climb, and export Minecraft Java 1.21+ redstone circuits!

Run via:
    python -m rsforge.mcp_server
"""

from __future__ import annotations
import json
import sys
from pathlib import Path
from typing import Any, Dict, List

from .client import RedstoneEngine
from .dsl import CircuitBuilder
from .export import export_mcfunction, export_sponge_schem
from .schematics import export_litematic, load_any_schematic
from .visualizer import render_html_viewer


TOOLS: List[Dict[str, Any]] = [
    {
        "name": "rs_list_templates",
        "description": "List all built-in verified Minecraft Java 1.21+ redstone circuit templates.",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "rs_load_template",
        "description": "Load a built-in template into the workspace under a circuit_id and return its ASCII layout and metrics.",
        "inputSchema": {
            "type": "object",
            "required": ["template", "circuit_id"],
            "properties": {
                "template": {"type": "string"},
                "circuit_id": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_create_circuit",
        "description": "Create or overwrite a 3D redstone circuit from blocks, inputs, and outputs.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "blocks": {"type": "array", "items": {"type": "object"}},
                "inputs": {"type": "array", "items": {"type": "object"}},
                "outputs": {"type": "array", "items": {"type": "object"}},
            },
        },
    },
    {
        "name": "rs_edit_blocks",
        "description": "Incrementally place or remove blocks on an existing workspace circuit.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "edits"],
            "properties": {
                "circuit_id": {"type": "string"},
                "edits": {
                    "type": "array",
                    "description": "List of block objects each with 'pos': [x,y,z] and 'type' (use 'air' to delete).",
                    "items": {"type": "object"},
                },
            },
        },
    },
    {
        "name": "rs_render_ascii",
        "description": "Render layer-by-layer ASCII map and bounding-box metrics of a workspace circuit.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {"circuit_id": {"type": "string"}},
        },
    },
    {
        "name": "rs_drc",
        "description": "Run static Design Rule Check (floating blocks, torch support, QC warnings, invalid facings).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {"circuit_id": {"type": "string"}},
        },
    },
    {
        "name": "rs_simulate",
        "description": "Simulate a circuit for N game ticks (20 GT/s) with optional input values or timed schedule.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "ticks": {"type": "integer", "default": 20},
                "inputs": {"type": "object"},
                "schedule": {"type": "array", "items": {"type": "object"}},
            },
        },
    },
    {
        "name": "rs_verify_truth_table",
        "description": "Exhaustively verify a Boolean or Analog (0..15) specification against the exact 3D simulator.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string", "description": "e.g. 'Y = A ^ B', 'S = A ^ B; C = A & B', 'Y = sub(A, B)'"},
                "settle_ticks": {"type": "integer", "default": 24},
                "require_drc": {"type": "boolean", "default": True},
            },
        },
    },
    {
        "name": "rs_verify_symbolic_sat",
        "description": "Mathematically prove Boolean equivalence over all 2^N inputs using static netlist extraction + DPLL SAT miter.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string"},
                "settle_ticks": {"type": "integer", "default": 24},
            },
        },
    },
    {
        "name": "rs_verify_fsm",
        "description": "Explicit-state BFS model checker for sequential redstone circuits (T-flip-flops, latches, counters).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "fsm"],
            "properties": {
                "circuit_id": {"type": "string"},
                "fsm": {"type": "object"},
                "max_states": {"type": "integer", "default": 256},
            },
        },
    },
    {
        "name": "rs_verify_temporal",
        "description": "Verify bounded LTL temporal properties, clock periods, burnout safety, and mechanical piston positions.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "properties"],
            "properties": {
                "circuit_id": {"type": "string"},
                "schedule": {"type": "array", "items": {"type": "object"}, "default": []},
                "total_ticks": {"type": "integer", "default": 60},
                "properties": {"type": "array", "items": {"type": "object"}},
            },
        },
    },
    {
        "name": "rs_verify_hazards",
        "description": "Exhaustively test input transitions for static-0, static-1, and dynamic redstone output glitches.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "settle_ticks": {"type": "integer", "default": 24},
                "all_pairs": {"type": "boolean", "default": False},
            },
        },
    },
    {
        "name": "rs_verify_tileable",
        "description": "Formally verify 1-wide or k-wide side-by-side tileability across 3 adjacent slices (zero collision & crosstalk).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "stride": {"type": "array", "items": {"type": "integer"}, "default": [0, 0, 1]},
                "settle_ticks": {"type": "integer", "default": 20},
            },
        },
    },
    {
        "name": "rs_hill_climb",
        "description": "Hill-climb / simulated-anneal / prune a circuit to synthesize from spec or minimize volume, latency, and block count while preserving formal equivalence.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "save_as": {"type": "string", "description": "Optional target circuit_id for best optimized circuit."},
                "spec": {"type": "string"},
                "strategy": {"type": "string", "enum": ["hybrid", "hill_climb", "anneal"], "default": "hybrid"},
                "objective": {"type": "string", "enum": ["balanced", "volume", "latency", "components", "glitch_free"], "default": "balanced"},
                "steps": {"type": "integer", "default": 1200},
                "restarts": {"type": "integer", "default": 2},
                "seed": {"type": "integer", "default": 42},
                "tile_stride": {"type": "array", "items": {"type": "integer"}},
            },
        },
    },
    {
        "name": "rs_list_versions",
        "description": "List all supported Minecraft redstone versions & editions (Java Beta 1.7.3 through Java 1.21 Experimental + Bedrock 1.21) and their exact mechanical rule flags.",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "rs_verify_cross_version",
        "description": "Formally verify a circuit simultaneously across multiple Minecraft versions & editions (Java + Bedrock compatibility matrix).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string"},
                "versions": {"type": "array", "items": {"type": "string"}},
                "settle_ticks": {"type": "integer", "default": 24},
            },
        },
    },
    {
        "name": "rs_verify_bedrock_determinism",
        "description": "Test a Bedrock Edition circuit across randomized simultaneous piston update orders to prove race-freedom.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string"},
                "trials": {"type": "integer", "default": 16},
            },
        },
    },
    {
        "name": "rs_verify_physics",
        "description": "Run full 3D Minecraft physics (gravity, fluids, TNT explosions, items, minecarts, Sculk sensors) and verify assertions.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "assertions"],
            "properties": {
                "circuit_id": {"type": "string"},
                "schedule": {"type": "array", "items": {"type": "object"}, "default": []},
                "total_ticks": {"type": "integer", "default": 120},
                "assertions": {"type": "array", "items": {"type": "object"}},
            },
        },
    },
    {
        "name": "rs_optimize_tnt_cannon",
        "description": "Hill-climb a Minecraft TNT cannon's repeater delays & propellant charges to hit a 3D target coordinate with zero self-damage.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "target"],
            "properties": {
                "circuit_id": {"type": "string"},
                "target": {"type": "array", "items": {"type": "number"}},
                "fire_port": {"type": "string", "default": "FIRE"},
                "steps": {"type": "integer", "default": 40},
                "save_as": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_load_schematic",
        "description": "Load a real Minecraft schematic (.litematic, .schem, .nbt, or .json) into the workspace under circuit_id with full blockstate and inventory fidelity.",
        "inputSchema": {
            "type": "object",
            "required": ["path", "circuit_id"],
            "properties": {
                "path": {"type": "string"},
                "circuit_id": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_jit_benchmark",
        "description": "Compile a static redstone circuit into the flat signal-graph JIT engine, verify bit-exact equivalence against the voxel simulator, and benchmark native TPS speedup.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "ticks": {"type": "integer", "default": 50000},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_run_trials",
        "description": "Run hundreds of automated redstone & storage-tech test trials in parallel across CPU cores, returning exact pass/fail status and first failure game-tick.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "trials"],
            "properties": {
                "circuit_id": {"type": "string"},
                "trials": {"type": "array", "items": {"type": "object"}},
                "max_threads": {"type": "integer", "default": 16},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_causal_backtrace",
        "description": "Run deterministic time-travel simulation on a circuit and trace the exact sub-tick causal dependency chain ('Why did block (x,y,z) fire at tick gt?').",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "pos"],
            "properties": {
                "circuit_id": {"type": "string"},
                "pos": {"type": "array", "items": {"type": "integer"}},
                "gt": {"type": "integer", "default": 20},
                "actions": {"type": "array", "items": {"type": "object"}, "default": []},
                "window_gt": {"type": "integer", "default": 24},
            },
        },
    },
    {
        "name": "rs_export",
        "description": "Export a workspace circuit to Minecraft .mcfunction, Litematica .litematic, Sponge Schematic .schem, or interactive HTML viewer.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "format", "output_path"],
            "properties": {
                "circuit_id": {"type": "string"},
                "format": {"type": "string", "enum": ["mcfunction", "litematic", "schem", "html", "json"]},
                "output_path": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_decompile_circuit",
        "description": "Convert any 3D Minecraft build or redstone circuit into human-readable code (plain-English pseudocode, executable Python, JavaScript, synthesizable Verilog HDL, and grouped CircuitBuilder Python DSL) with timing and signal-flow analysis.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "version": {"type": "string", "description": "Optional Minecraft edition rules (default java_1_21)."},
                "lang": {
                    "type": "string",
                    "enum": ["all", "pseudocode", "python", "javascript", "verilog", "dsl"],
                    "default": "all",
                },
            },
        },
    },
    {
        "name": "rs_mc_verify_ground_truth",
        "description": "Headed differential ground-truth verification LIVE inside a real rendered Minecraft Java 1.21.4 client window (requires a real Minecraft Java player connected; auto-frames Spectator camera + live HUD).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string", "description": "e.g. 'Y = A ^ B', 'S = A ^ B; C = A & B', 'Y = sub(A, B)'"},
                "player": {"type": "string", "description": "Optional headed Minecraft player username; auto-detects first real player online if omitted."},
                "host": {"type": "string", "default": "127.0.0.1"},
                "settle_ticks": {"type": "integer", "default": 20},
                "dwell_s": {"type": "number", "default": 0.55},
                "wait_timeout": {"type": "number", "default": 180.0},
                "launch_client": {"type": "boolean", "default": False},
                "use_mineflayer": {"type": "boolean", "default": False},
                "auto_start_server": {"type": "boolean", "default": True},
                "rcon_port": {"type": "integer", "default": 25575},
                "mc_port": {"type": "integer", "default": 25565},
                "rcon_password": {"type": "string", "default": "rsforge_rcon"},
            },
        },
    },
    {
        "name": "rs_spawn_entity",
        "description": "Add a Minecraft entity (mob: sheep/iron_golem/chicken/zombie/skeleton/creeper/cow/pig/villager/enderman, minecart/hopper_minecart/chest_minecart/tnt_minecart, armor_stand, boat, trident, item, primed_tnt) to a workspace circuit.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "entity"],
            "properties": {
                "circuit_id": {"type": "string"},
                "entity": {
                    "type": "object",
                    "description": "Entity object with 'type' (e.g. 'sheep', 'iron_golem', 'hopper_minecart', 'chest_minecart', 'armor_stand', 'boat', 'trident', 'item'), 'pos': [x,y,z], optional 'vel', 'items', 'axis', 'count'.",
                },
            },
        },
    },
    {
        "name": "rs_mc_deploy",
        "description": "Paste a workspace circuit directly into a live local Minecraft Java 1.21.4 server via RCON at the given world origin.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "origin": {"type": "array", "items": {"type": "integer"}, "default": [0, -59, 0]},
                "rcon_port": {"type": "integer", "default": 25575},
                "rcon_password": {"type": "string", "default": "rsforge_rcon"},
            },
        },
    },
]


class RedstoneMcpServer:
    def __init__(self) -> None:
        self.engine = RedstoneEngine().start()
        self.circuits: Dict[str, Dict[str, Any]] = {}

    def _get(self, cid: str) -> Dict[str, Any]:
        if cid not in self.circuits:
            raise ValueError(f"Unknown circuit_id '{cid}'. Load a template or create a circuit first.")
        return self.circuits[cid]

    def call_tool(self, name: str, args: Dict[str, Any]) -> Any:
        if name == "rs_list_templates":
            return self.engine.list_templates()

        if name == "rs_load_template":
            c = self.engine.get_template(args["template"])
            cid = args["circuit_id"]
            c["name"] = cid
            self.circuits[cid] = c
            rendered = self.engine.render_ascii(c)
            return {"circuit_id": cid, **rendered}

        if name == "rs_create_circuit":
            cid = args["circuit_id"]
            c = {
                "name": cid,
                "blocks": args.get("blocks", []),
                "inputs": args.get("inputs", []),
                "outputs": args.get("outputs", []),
            }
            self.circuits[cid] = c
            return {"circuit_id": cid, **self.engine.render_ascii(c)}

        if name == "rs_edit_blocks":
            cid = args["circuit_id"]
            c = self._get(cid)
            b = CircuitBuilder.from_dict(c)
            for ed in args.get("edits", []):
                x, y, z = ed["pos"]
                blk = {k: v for k, v in ed.items() if k != "pos"}
                b.set(x, y, z, blk)
            updated = b.build()
            self.circuits[cid] = updated
            return {"circuit_id": cid, **self.engine.render_ascii(updated)}

        if name == "rs_render_ascii":
            return self.engine.render_ascii(self._get(args["circuit_id"]))

        if name == "rs_drc":
            return self.engine.drc(self._get(args["circuit_id"]))

        if name == "rs_simulate":
            return self.engine.simulate(
                self._get(args["circuit_id"]),
                ticks=int(args.get("ticks", 20)),
                inputs=args.get("inputs"),
                schedule=args.get("schedule"),
            )

        if name == "rs_verify_truth_table":
            return self.engine.verify_truth_table(
                self._get(args["circuit_id"]),
                spec=args["spec"],
                settle_ticks=int(args.get("settle_ticks", 24)),
                require_drc=bool(args.get("require_drc", True)),
            )

        if name == "rs_verify_symbolic_sat":
            return self.engine.verify_symbolic_sat(
                self._get(args["circuit_id"]),
                spec=args["spec"],
                settle_ticks=int(args.get("settle_ticks", 24)),
            )

        if name == "rs_verify_fsm":
            return self.engine.verify_fsm(
                self._get(args["circuit_id"]),
                fsm=args["fsm"],
                max_states=int(args.get("max_states", 256)),
            )

        if name == "rs_verify_temporal":
            return self.engine.verify_temporal(
                self._get(args["circuit_id"]),
                schedule=args.get("schedule", []),
                total_ticks=int(args.get("total_ticks", 60)),
                properties=args["properties"],
            )

        if name == "rs_verify_hazards":
            return self.engine.verify_hazards(
                self._get(args["circuit_id"]),
                settle_ticks=int(args.get("settle_ticks", 24)),
                all_pairs=bool(args.get("all_pairs", False)),
            )

        if name == "rs_verify_tileable":
            stride = tuple(args.get("stride", [0, 0, 1]))
            return self.engine.verify_tileable(
                self._get(args["circuit_id"]),
                stride=stride,
                settle_ticks=int(args.get("settle_ticks", 20)),
            )

        if name == "rs_hill_climb":
            cid = args["circuit_id"]
            ts = tuple(args["tile_stride"]) if args.get("tile_stride") else None
            res = self.engine.hill_climb(
                self._get(cid),
                spec=args["spec"],
                strategy=args.get("strategy", "hybrid"),
                objective=args.get("objective", "balanced"),
                steps=int(args.get("steps", 1200)),
                restarts=int(args.get("restarts", 2)),
                seed=int(args.get("seed", 42)),
                tile_stride=ts,
            )
            save_id = args.get("save_as") or cid
            best = res["best_circuit"]
            best["name"] = save_id
            self.circuits[save_id] = best
            return {
                "saved_as": save_id,
                "elapsed_ms": res["elapsed_ms"],
                "evaluations": res["evaluations"],
                "pruned_blocks": res["pruned_blocks"],
                "initial_metrics": res["initial_metrics"],
                "best_metrics": res["best_metrics"],
                "pareto_front": res["pareto_front"],
                "ascii": self.engine.render_ascii(best)["ascii"],
            }

        if name == "rs_list_versions":
            return self.engine.list_versions()

        if name == "rs_verify_cross_version":
            return self.engine.verify_cross_version(
                self._get(args["circuit_id"]),
                spec=args["spec"],
                versions=args.get("versions"),
                settle_ticks=int(args.get("settle_ticks", 24)),
            )

        if name == "rs_verify_bedrock_determinism":
            return self.engine.verify_bedrock_determinism(
                self._get(args["circuit_id"]),
                spec=args["spec"],
                trials=int(args.get("trials", 16)),
            )

        if name == "rs_verify_physics":
            return self.engine.verify_physics(
                self._get(args["circuit_id"]),
                assertions=args["assertions"],
                schedule=args.get("schedule", []),
                total_ticks=int(args.get("total_ticks", 120)),
            )

        if name == "rs_optimize_tnt_cannon":
            cid = args["circuit_id"]
            res = self.engine.optimize_tnt_cannon(
                self._get(cid),
                target=tuple(args["target"]),
                fire_port=args.get("fire_port", "FIRE"),
                steps=int(args.get("steps", 40)),
            )
            save_id = args.get("save_as") or cid
            best = res["best_circuit"]
            best["name"] = save_id
            self.circuits[save_id] = best
            return {
                "saved_as": save_id,
                "initial_dist": res["initial_dist"],
                "best_dist": res["best_dist"],
                "best_impact_pos": res["best_impact_pos"],
                "self_damage": res["self_damage"],
                "evaluations": res["evaluations"],
            }

        if name == "rs_load_schematic":
            c = load_any_schematic(args["path"])
            cid = args["circuit_id"]
            c["name"] = cid
            self.circuits[cid] = c
            rendered = self.engine.render_ascii(c)
            return {
                "circuit_id": cid,
                "inputs": c.get("inputs", []),
                "outputs": c.get("outputs", []),
                "inventories": len(c.get("inventories", [])),
                **rendered,
            }

        if name == "rs_jit_benchmark":
            return self.engine.jit_benchmark(
                self._get(args["circuit_id"]),
                version=args.get("version"),
                ticks=int(args.get("ticks", 50000)),
            )

        if name == "rs_run_trials":
            return self.engine.run_trials(
                self._get(args["circuit_id"]),
                trials=args["trials"],
                version=args.get("version"),
                max_threads=int(args.get("max_threads", 16)),
            )

        if name == "rs_causal_backtrace":
            c = self._get(args["circuit_id"])
            gt = int(args.get("gt", 20))
            tl = self.engine.timeline_open(c, actions=args.get("actions", []))
            tid = int(tl["timeline_id"])
            try:
                self.engine.timeline_seek(tid, gt)
                pos = tuple(int(v) for v in args["pos"][:3])
                return self.engine.timeline_causal_trace(
                    tid, pos=pos, gt=gt, window_gt=int(args.get("window_gt", 24))
                )
            finally:
                self.engine.timeline_close(tid)

        if name == "rs_export":
            c = self._get(args["circuit_id"])
            fmt = args["format"]
            out = Path(args["output_path"])
            out.parent.mkdir(parents=True, exist_ok=True)
            if fmt == "mcfunction":
                text = export_mcfunction(c)
                out.write_text(text, encoding="utf-8")
            elif fmt == "litematic":
                export_litematic(c, out)
            elif fmt == "schem":
                export_sponge_schem(c, out)
            elif fmt == "html":
                sim = self.engine.simulate(c, ticks=16, record_frames=True)
                html = render_html_viewer(c, frames=sim.get("frames"))
                out.write_text(html, encoding="utf-8")
            elif fmt == "json":
                out.write_text(json.dumps(c, indent=2), encoding="utf-8")
            else:
                raise ValueError(f"Unsupported format: {fmt}")
            return {"exported": str(out.resolve()), "format": fmt, "bytes": out.stat().st_size}

        if name == "rs_decompile_circuit":
            rep = self.engine.decompile_circuit(
                self._get(args["circuit_id"]),
                version=args.get("version"),
            )
            lang = args.get("lang", "all")
            if lang != "all" and lang in rep.get("code", {}):
                return {
                    "name": rep["name"],
                    "kind": rep["kind"],
                    "kind_label": rep["kind_label"],
                    "headline": rep["headline"],
                    "latency_gt": rep["latency_gt"],
                    "equations": rep["equations"],
                    "lang": lang,
                    "code": rep["code"][lang],
                }
            return rep

        if name == "rs_mc_verify_ground_truth":
            import time as _time
            from .mc_server import (
                MinecraftServer,
                MineflayerBot,
                RconClient,
                configure_headed_studio,
                differential_verify_truth_table,
                prep_lab_pad,
                wait_for_headed_client,
            )
            c = self._get(args["circuit_id"])
            host = str(args.get("host", "127.0.0.1"))
            rcon_port = int(args.get("rcon_port", 25575))
            mc_port = int(args.get("mc_port", 25565))
            rcon_pw = str(args.get("rcon_password", "rsforge_rcon"))
            use_bot = bool(args.get("use_mineflayer", False))
            auto_start = bool(args.get("auto_start_server", True))
            settle = int(args.get("settle_ticks", 20))
            dwell_s = float(args.get("dwell_s", 0.55))
            wait_timeout = float(args.get("wait_timeout", 180.0))
            player_arg = args.get("player")
            launch_client = bool(args.get("launch_client", False))

            srv = None
            rcon = None
            bot = None
            try:
                try:
                    rcon = RconClient(host, rcon_port, rcon_pw, timeout=2.0).connect()
                    configure_headed_studio(rcon)
                except Exception:
                    if not auto_start:
                        raise
                    srv = MinecraftServer(mc_port=mc_port, rcon_port=rcon_port, rcon_password=rcon_pw)
                    rcon = srv.start()
                if use_bot:
                    bot = MineflayerBot(host, mc_port, username="RedstoneAgent")
                    bot.start_and_connect()
                    rcon.command("gamemode creative RedstoneAgent")
                    rcon.command("tp RedstoneAgent 0 -58 -3")
                    _time.sleep(0.4)
                headed_player = wait_for_headed_client(
                    rcon,
                    player=player_arg,
                    timeout_s=wait_timeout,
                    mc_host=host,
                    mc_port=mc_port,
                    launch_client=launch_client,
                )
                prep_lab_pad(rcon, (0, -59, 0))
                return differential_verify_truth_table(
                    self.engine,
                    rcon,
                    bot,
                    c,
                    spec=args["spec"],
                    settle_ticks=settle,
                    headed_player=headed_player,
                    dwell_s=dwell_s,
                )
            finally:
                if bot is not None:
                    bot.close()
                if rcon is not None:
                    try:
                        rcon.command("tick rate 20")
                        rcon.command("tick unfreeze")
                    except Exception:
                        pass
                    rcon.close()
                if srv is not None:
                    srv.stop()

        if name == "rs_spawn_entity":
            c = self._get(args["circuit_id"])
            ent = dict(args["entity"])
            ents = list(c.get("entities") or [])
            ents.append(ent)
            c["entities"] = ents
            return {
                "circuit_id": args["circuit_id"],
                "entity_count": len(ents),
                "added": ent,
            }

        if name == "rs_mc_deploy":
            from .mc_server import RconClient, deploy_circuit
            c = self._get(args["circuit_id"])
            origin = tuple(args.get("origin", [0, -59, 0]))
            rcon_port = int(args.get("rcon_port", 25575))
            rcon_pw = str(args.get("rcon_password", "rsforge_rcon"))
            with RconClient("127.0.0.1", rcon_port, rcon_pw) as rcon:
                off = deploy_circuit(rcon, c, origin=origin)
            return {
                "deployed": args["circuit_id"],
                "origin": list(origin),
                "offset": list(off),
                "blocks": len(c.get("blocks", [])),
            }

        raise ValueError(f"Unknown tool: {name}")

    def handle_jsonrpc(self, msg: Dict[str, Any]) -> Dict[str, Any] | None:
        mid = msg.get("id")
        method = msg.get("method", "")
        params = msg.get("params") or {}

        if method == "initialize":
            return {
                "jsonrpc": "2.0",
                "id": mid,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "serverInfo": {"name": "redstoneforge", "version": "0.3.0"},
                    "capabilities": {"tools": {}},
                },
            }
        if method == "notifications/initialized":
            return None
        if method == "tools/list":
            return {"jsonrpc": "2.0", "id": mid, "result": {"tools": TOOLS}}
        if method == "tools/call":
            tname = params.get("name", "")
            targs = params.get("arguments") or {}
            try:
                res = self.call_tool(tname, targs)
                return {
                    "jsonrpc": "2.0",
                    "id": mid,
                    "result": {
                        "content": [{"type": "text", "text": json.dumps(res, indent=2)}],
                        "isError": False,
                    },
                }
            except Exception as e:
                return {
                    "jsonrpc": "2.0",
                    "id": mid,
                    "result": {
                        "content": [{"type": "text", "text": f"Error: {e}"}],
                        "isError": True,
                    },
                }
        return {
            "jsonrpc": "2.0",
            "id": mid,
            "error": {"code": -32601, "message": f"Method not found: {method}"},
        }

    def run_stdio(self) -> None:
        try:
            for line in sys.stdin:
                line = line.strip()
                if not line:
                    continue
                msg = json.loads(line)
                resp = self.handle_jsonrpc(msg)
                if resp is not None:
                    sys.stdout.write(json.dumps(resp) + "\n")
                    sys.stdout.flush()
        finally:
            self.engine.close()


def main() -> None:
    RedstoneMcpServer().run_stdio()


if __name__ == "__main__":
    main()
