"""Installable CLI entry point for RSEngineMC (`rsforge` console script & `python -m rsforge.cli`)."""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import zipfile
from pathlib import Path

from .bench import format_bench_table, run_benchmarks
from .client import RedstoneEngine
from .dsl import (
    CircuitBuilder,
    align_to_chunk,
    analyze_redstone_nets,
    analyze_timing_paths,
    apply_mcfunction_patch,
    check_piston_push_chains,
    circuit_bom,
    circuit_footprint,
    crop_circuit,
    detect_combinational_loops,
    diff_bom,
    diff_mcfunction_patch,
    diff_waveforms,
    export_vcd,
    find_blocks,
    mirror_circuit,
    normalize_origin,
    parse_vcd,
    replace_blocks,
    rotate_circuit,
    sta_markdown,
    translate_circuit,
    vcd_to_actions,
)
from .export import (
    DEFAULT_STUDIO_URL,
    export_datapack,
    export_html_report,
    export_mcfunction,
    export_sponge_schem,
    resolve_datapack_pack_format,
    studio_url,
)
from .mcp_server import RedstoneMcpServer, batch_test_files, format_batch_junit_xml, main as mcp_main
from .schematics import (
    export_litematic,
    extract_region_mca,
    inject_region_mca,
    inspect_region_mca,
    inspect_schematic,
    load_any_schematic,
    save_mcstructure,
    save_structure_nbt,
    write_region_mca,
)
from .visualizer import (
    format_cannon_report,
    format_mace_report,
    render_chunk_footprint_svg,
    render_diff_svg,
    render_html_report,
    render_html_viewer,
    render_isometric_svg,
    render_netlist_svg,
    render_waveform_diff_svg,
    render_wiring_schematic_svg,
)


def _parse_json_arg(raw: str | None, default: object = None):
    if raw is None:
        return default
    s = raw.strip()
    if not s:
        return default
    p = Path(s)
    if p.exists() and p.is_file():
        return json.loads(p.read_text(encoding="utf-8"))
    return json.loads(s)


def _parse_kv_inputs(kv_list: list[str] | None, json_raw: str | None) -> dict[str, int] | None:
    out: dict[str, int] = {}
    if json_raw:
        parsed = _parse_json_arg(json_raw, {})
        if isinstance(parsed, dict):
            for k, v in parsed.items():
                out[str(k)] = int(v)
    for item in kv_list or []:
        if "=" in item:
            k, v = item.split("=", 1)
            out[k.strip()] = int(v.strip())
    return out if out else None


def _parse_xyz_arg(raw: str) -> tuple[int, int, int]:
    parts = [p.strip() for p in str(raw).replace(" ", ",").split(",") if p.strip()]
    if len(parts) != 3:
        raise ValueError(f"Expected 3 integer coordinates X,Y,Z; got {raw!r}")
    return int(parts[0]), int(parts[1]), int(parts[2])


def _parse_scalar_val(raw: str):
    s = str(raw).strip()
    low = s.lower()
    if low == "true":
        return True
    if low == "false":
        return False
    try:
        return int(s)
    except ValueError:
        pass
    try:
        return float(s)
    except ValueError:
        return s


def _parse_item_arg(raw: str | None):
    """Item for `anvil` / `grindstone`: an id, a JSON object (or file), or `id+enchant:level+...`."""
    if raw is None:
        return None
    s = raw.strip()
    if s.startswith("{") or s.lower().endswith(".json"):
        return _parse_json_arg(s)
    item_id, *enchants = s.split("+")
    if not enchants:
        return item_id
    parsed = []
    for spec in enchants:
        eid, sep, lvl = spec.rpartition(":")
        if not sep or not lvl.isdigit():
            raise ValueError(f"Invalid enchantment {spec!r}; expected ID:LEVEL (e.g. sharpness:5)")
        parsed.append({"id": eid, "level": int(lvl)})
    return {"item": item_id, "enchants": parsed}


def _format_enchants(enchants) -> str:
    return ", ".join(f"{e['id']} {e['level']}" for e in enchants or []) or "none"


def _workshop_circuit(block: str) -> dict:
    return (
        CircuitBuilder(f"{block}_workshop", version="java_1_21_4")
        .floor(0, 0, 2, 2)
        .block(1, 1, 1, block, props={"facing": "north"})
        .to_dict()
    )


def _parse_cli_actions(action_specs: list[str] | None, json_actions: str | None) -> list[dict]:
    out: list[dict] = []
    if json_actions:
        parsed = _parse_json_arg(json_actions, [])
        if isinstance(parsed, list):
            out.extend(parsed)
    for spec in action_specs or []:
        s = str(spec).strip()
        if ":" not in s or "=" not in s:
            raise ValueError(f"Invalid --action {spec!r}; expected GT:PORT=VAL (e.g. 0:A=1)")
        gt_part, kv_part = s.split(":", 1)
        port_part, val_part = kv_part.split("=", 1)
        out.append(
            {
                "gt": int(gt_part.strip()),
                "type": "set_input",
                "port": port_part.strip(),
                "value": int(val_part.strip()),
            }
        )
    return out


def _repo_root() -> Path:
    return Path(__file__).resolve().parents[2]


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="rsforge",
        description="RSEngineMC: Multi-Version Minecraft Redstone Simulation, Verification, JIT & Hill-Climbing Engine",
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_tpl = sub.add_parser("templates", help="List built-in verified redstone, farm & physics templates")
    p_tpl.add_argument("--json", dest="as_json", action="store_true")

    p_ver_list = sub.add_parser("versions", help="List all supported Minecraft editions & redstone version rules")
    p_ver_list.add_argument("--json", dest="as_json", action="store_true")

    p_bench = sub.add_parser("bench", help="Run unified Native + JIT + Verify + Optimize + Physics + World-Logic + Slimestone + WASM benchmarks")
    p_bench.add_argument("--suite", default="all", choices=["all", "native", "jit", "verify", "optimize", "trials", "physics", "world", "slimestone", "wasm"])
    p_bench.add_argument("--quick", action="store_true", help="Fast smoke run (< 1s)")
    p_bench.add_argument("--filter", default=None, help="Case-insensitive substring filter on benchmark name")
    p_bench.add_argument("--synth", action="store_true", help="Include from-scratch gate synthesis benchmarks")
    p_bench.add_argument("--no-wasm", action="store_true", help="Skip Node.js WebAssembly benchmark")
    p_bench.add_argument("--json", dest="as_json", action="store_true", help="Emit structured JSON report")
    p_bench.add_argument("--markdown", action="store_true", help="Emit GitHub-flavored Markdown table")
    p_bench.add_argument("--save", default=None, help="Save JSON benchmark snapshot to path")
    p_bench.add_argument("--compare", default=None, help="Compare against a saved JSON baseline snapshot")

    p_cv = sub.add_parser("cross-verify", help="Verify a circuit across all 12 Minecraft versions (Beta 1.7.3 -> Java 26.1 + Bedrock)")
    p_cv.add_argument("target", help="Template name or path to circuit .json")
    p_cv.add_argument("--spec", required=True)
    p_cv.add_argument("--versions", default=None, help="Optional comma-separated Minecraft versions (default: all 12)")
    p_cv.add_argument("--settle", type=int, default=None, help="Optional settle ticks per vector (omit for engine dynamic default)")
    p_cv.add_argument("--no-drc", action="store_true", help="Disable DRC gate during cross-version verification")
    p_cv.add_argument("--json", dest="as_json", action="store_true")

    p_can = sub.add_parser("cannon", help="Optimize a TNT cannon to hit a 3D target coordinate (X Y Z)")
    p_can.add_argument("target", nargs="?", default="tnt_cannon")
    p_can.add_argument("--aim", nargs=3, type=float, default=[24.0, 2.0, 1.5], metavar=("X", "Y", "Z"))
    p_can.add_argument("--fire-port", default="FIRE", help="Trigger input port name (default FIRE)")
    p_can.add_argument("--total-ticks", type=int, default=140, help="Ballistic flight simulation horizon in GT (default 140)")
    p_can.add_argument("--steps", type=int, default=40)
    p_can.add_argument("--seed", type=int, default=42)
    p_can.add_argument("--min-charge-tnt", type=int, default=1, help="Minimum charge TNT blocks in barrel (default 1)")
    p_can.add_argument("--max-charge-tnt", type=int, default=None, help="Optional maximum charge TNT blocks in barrel")
    p_can.add_argument("--restarts", type=int, default=3, help="Number of stochastic random restarts (default 3)")
    p_can.add_argument("--exhaustive", action="store_true", help="Enumerate all charge/delay combinations when small enough")
    p_can.add_argument("--reach-tolerance", type=float, default=3.0, help="Miss distance threshold for reachability (default 3.0)")
    p_can.add_argument("--max-shots-logged", type=int, default=64, help="Maximum shot telemetry records returned (default 64)")
    p_can.add_argument("--out-json", default=None, help="Write optimized cannon circuit JSON to path")
    p_can.add_argument("--out-litematic", default=None, help="Write optimized cannon .litematic to path")
    p_can.add_argument("--out-mcfunction", default=None, help="Write optimized cannon .mcfunction to path")
    p_can.add_argument("--out-html", default=None, help="Write offline HTML engineering report with ballistic telemetry")
    p_can.add_argument("--json", dest="as_json", action="store_true")

    p_mace = sub.add_parser("mace", help="Optimize Mace enchantment loadouts (none, Breach I-IV, Density I-V) & 1-shot drop heights")
    p_mace.add_argument("--health", type=float, default=20.0, help="Target health in half-hearts (default 20.0)")
    p_mace.add_argument("--armor", type=float, default=20.0, help="Target armor points 0..30 (default 20.0)")
    p_mace.add_argument("--toughness", type=float, default=12.0, help="Target armor toughness 0..20 (default 12.0)")
    p_mace.add_argument("--protection", type=int, default=16, help="Total Protection EPF points 0..20 (default 16)")
    p_mace.add_argument("--max-height", type=int, default=64, help="Maximum drop height in blocks 2..512 (default 64)")
    p_mace.add_argument("--no-crit", action="store_true", help="Disable 1.5x falling critical multiplier")
    p_mace.add_argument("--json", dest="as_json", action="store_true", help="Emit raw JSON report")
    p_mace.add_argument("--markdown", action="store_true", help="Emit GitHub-flavored Markdown report")
    p_mace.add_argument("--out-html", default=None, help="Write standalone offline HTML report with damage curve SVG")

    item_help = "Item id, ID+ENCHANT:LEVEL+..., or JSON {item, durability, max_durability, enchants, repair_cost, name}"
    p_anv = sub.add_parser("anvil", help="Combine, repair, enchant or rename items in an anvil (XP cost, prior-work penalty)")
    p_anv.add_argument("left", help=item_help)
    p_anv.add_argument("right", nargs="?", default=None, help="Optional second item, repair material or enchanted_book")
    p_anv.add_argument("--rename", default=None, help="New item name")
    p_anv.add_argument("--creative", action="store_true", help="Ignore the 40-level limit and anvil wear")
    p_anv.add_argument("--json", dest="as_json", action="store_true")

    p_gri = sub.add_parser("grindstone", help="Strip enchantments (curses stay) or combine two items in a grindstone")
    p_gri.add_argument("left", help=item_help)
    p_gri.add_argument("right", nargs="?", default=None, help="Optional second item of the same kind")
    p_gri.add_argument("--json", dest="as_json", action="store_true")

    p_mnt = sub.add_parser("mount", help="Tame, saddle, equip, ride, jump, dash or sit a horse, donkey, mule, camel or llama in a circuit")
    p_mnt.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_mnt.add_argument("entity_id", type=int)
    p_mnt.add_argument(
        "action",
        choices=[
            "tame", "try_tame", "saddle", "equip_chest", "equip_armor", "equip_carpet", "jump", "dash", "toggle_sit",
            "mount", "dismount",
        ],
    )
    p_mnt.add_argument("--power", type=float, default=None, help="Jump / dash charge 0..1 (default 1)")
    p_mnt.add_argument("--armor", default=None, help="Horse armor for equip_armor, or the carpet for equip_carpet")
    p_mnt.add_argument("--yaw", type=float, default=None, help="Heading in Minecraft yaw (0 = south, -90 = east)")
    p_mnt.add_argument("--passenger", type=int, default=None, help="Entity id of the rider for mount / dismount")
    p_mnt.add_argument("--gt", type=int, default=0, help="Game tick to act at (default 0)")
    p_mnt.add_argument("--json", dest="as_json", action="store_true")

    p_lsh = sub.add_parser("leash", help="Lead a mob: how it, and any llama caravan, moves over --ticks game ticks")
    p_lsh.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_lsh.add_argument("entity_id", type=int)
    p_lsh_to = p_lsh.add_mutually_exclusive_group(required=True)
    p_lsh_to.add_argument("--holder", type=int, default=None, help="Entity id that holds the lead")
    p_lsh_to.add_argument("--fence", default=None, help="Fence position X,Y,Z to tie it to")
    p_lsh.add_argument("--ticks", type=int, default=40, help="Game ticks to run afterwards (default 40)")
    p_lsh.add_argument("--json", dest="as_json", action="store_true")

    p_enc = sub.add_parser("enchant", help="Show the three offers of an enchanting table for an item and XP seed")
    p_enc.add_argument("item", help="Item id, such as diamond_pickaxe or book")
    p_enc.add_argument("--xp-seed", type=int, default=0, help="The player's XpSeed (/data get entity @s XpSeed)")
    p_enc.add_argument("--bookshelves", type=int, default=None, help="Bookshelves that count (default 15)")
    p_enc.add_argument("--target", default=None, help="Circuit to count the shelves in; needs --pos")
    p_enc.add_argument("--pos", default=None, help="Enchanting table position X,Y,Z in --target")
    p_enc.add_argument("--version", default=None, help="Minecraft version; it decides the enchantments and costs")
    p_enc.add_argument("--json", dest="as_json", action="store_true")

    p_trd = sub.add_parser("trade", help="List a wandering trader's offers, or use one with --offer")
    p_trd.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_trd.add_argument("entity_id", type=int)
    p_trd.add_argument("--offer", type=int, default=None, help="Offer number to buy (from 0)")
    p_trd.add_argument("--times", type=int, default=1, help="How often to use the offer (default 1)")
    p_trd.add_argument("--world-seed", type=int, default=None)
    p_trd.add_argument("--version", default=None, help="Minecraft version; it decides which trades exist")
    p_trd.add_argument("--json", dest="as_json", action="store_true")

    p_fish = sub.add_parser("fish", help="Cast a fishing rod into a circuit, wait for a bite and reel it in")
    p_fish.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_fish.add_argument("pos", help="Bobber start position X,Y,Z (decimals allowed)")
    p_fish.add_argument("--lure", type=int, default=0, choices=range(4))
    p_fish.add_argument("--luck", type=int, default=0, choices=range(4), help="Luck of the Sea level")
    p_fish.add_argument("--max-ticks", type=int, default=1200, help="Longest wait for a bite (default 1200)")
    p_fish.add_argument("--world-seed", type=int, default=None)
    p_fish.add_argument("--json", dest="as_json", action="store_true")

    p_name = sub.add_parser("name-mob", help="Use a name tag on a mob in a circuit (Johnny, jeb_, Toast, Dinnerbone, Grumm)")
    p_name.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_name.add_argument("entity_id", type=int)
    p_name.add_argument("name")
    p_name.add_argument("--json", dest="as_json", action="store_true")

    p_mj = sub.add_parser("mujoco-export", help="Compile any Minecraft circuit into MuJoCo MJCF .xml + optional 3D OpenGL PNG")
    p_mj.add_argument("target", help="Template name or circuit .json")
    p_mj.add_argument("--out-xml", required=True)
    p_mj.add_argument("--out-png", help="Optional rendered MuJoCo 3D OpenGL PNG")

    p_mcv = sub.add_parser(
        "mc-verify",
        help="Headed differential ground-truth verify a circuit LIVE inside a real Minecraft Java 1.21.4 client",
    )
    p_mcv.add_argument("target", help="Template name or path to circuit .json")
    p_mcv.add_argument("--spec", required=True, help="e.g. 'Y = A ^ B' or 'Y = sub(A, B)'")
    p_mcv.add_argument("--player", help="Headed Minecraft Java player username")
    p_mcv.add_argument("--host", default="127.0.0.1")
    p_mcv.add_argument("--settle", type=int, default=20)
    p_mcv.add_argument("--dwell", type=float, default=0.55)
    p_mcv.add_argument("--wait-timeout", type=float, default=180.0)
    p_mcv.add_argument("--launch-client", action="store_true")
    p_mcv.add_argument("--record")
    p_mcv.add_argument("--window-title", default="Minecraft 1.21.4")
    p_mcv.add_argument("--connect-only", action="store_true")
    p_mcv.add_argument("--with-bot", action="store_true")
    p_mcv.add_argument("--rcon-port", type=int, default=25575)
    p_mcv.add_argument("--mc-port", type=int, default=25565)
    p_mcv.add_argument("--rcon-password", default="rsforge_rcon")

    p_mcs = sub.add_parser(
        "mc-server",
        help="Run the local Minecraft Java 1.21.4 verification lab server for your headed client",
    )
    p_mcs.add_argument("--deploy")
    p_mcs.add_argument("--with-bot", action="store_true")
    p_mcs.add_argument("--launch-client", action="store_true")
    p_mcs.add_argument("--mc-port", type=int, default=25565)
    p_mcs.add_argument("--rcon-port", type=int, default=25575)
    p_mcs.add_argument("--rcon-password", default="rsforge_rcon")

    p_show = sub.add_parser("show", help="Render ASCII layers of a template or JSON circuit")
    p_show.add_argument("target", help="Template name or path to circuit .json")

    p_ver = sub.add_parser("verify", help="Formally verify a circuit against a spec expression")
    p_ver.add_argument("target", help="Template name or path to circuit .json")
    p_ver.add_argument("--spec", required=True)
    p_ver.add_argument("--version", default=None)
    p_ver.add_argument("--sat", action="store_true")
    p_ver.add_argument("--hazards", action="store_true")
    p_ver.add_argument("--tile", nargs=3, type=int, metavar=("DX", "DY", "DZ"))

    p_opt = sub.add_parser("climb", help="Hill-climb / compact / synthesize a circuit under formal proof")
    p_opt.add_argument("target", help="Template name or path to circuit .json")
    p_opt.add_argument("--spec", required=True)
    p_opt.add_argument(
        "--objective",
        default="balanced",
        choices=["balanced", "volume", "latency", "components", "glitch_free", "spawn_proof", "mob_farm"],
    )
    p_opt.add_argument("--strategy", default="hybrid", choices=["hybrid", "hill_climb", "anneal"])
    p_opt.add_argument("--steps", type=int, default=1200)
    p_opt.add_argument("--restarts", type=int, default=2)
    p_opt.add_argument("--seed", type=int, default=42)
    p_opt.add_argument("--json", dest="as_json", action="store_true")
    p_opt.add_argument("--include-circuit", action="store_true", help="Include full best_circuit dict in --json output")
    p_opt.add_argument("--out-json")
    p_opt.add_argument("--out-litematic")
    p_opt.add_argument("--out-schem")
    p_opt.add_argument("--out-nbt")
    p_opt.add_argument("--out-mcfunction")
    p_opt.add_argument("--out-html")
    p_opt.add_argument("--out-svg")

    p_wl = sub.add_parser(
        "world-logic",
        help="Run Mojang-exact light BFS, mob spawning, heightmap LC rates, crops, fluids & copper analysis",
    )
    p_wl.add_argument("target")
    p_wl.add_argument("--version", default=None)
    p_wl.add_argument("--time", dest="time_of_day", type=int, default=None)
    p_wl.add_argument("--weather", default=None, choices=["clear", "rain", "thunder"])
    p_wl.add_argument("--dimension", default=None, choices=["overworld", "nether", "end"])
    p_wl.add_argument("--slime-chunk", action="store_true")
    p_wl.add_argument("--nether-fortress", action="store_true")
    p_wl.add_argument("--ocean-monument", action="store_true")
    p_wl.add_argument("--biome", default=None, help="Optional biome (plains, swamp, desert, snowy_plains, mushroom_fields, deep_dark, jungle, badlands, savanna)")
    p_wl.add_argument("--moon-phase", type=int, default=None, help="Optional moon phase 0..7 (0=full moon, 4=new moon)")
    p_wl.add_argument("--witch-hut", action="store_true")
    p_wl.add_argument("--pillager-outpost", action="store_true")
    p_wl.add_argument("--light-floor-y", type=int, default=None)
    p_wl.add_argument("--random-tick-speed", type=int, default=None)
    p_wl.add_argument("--minecart-max-speed", type=float, default=None)
    p_wl.add_argument("--world-seed", type=int, default=None)
    p_wl.add_argument("--player-pos", nargs=3, type=float, metavar=("X", "Y", "Z"))
    p_wl.add_argument("--json", dest="as_json", action="store_true")

    p_sp = sub.add_parser(
        "spawn-proof",
        aliases=["world-optimize"],
        help="Optimize world-logic objectives (spawn_proof, min_lights, mob_farm, mob_farm_patch, crop_layout) on any build",
    )
    p_sp.add_argument("target")
    p_sp.add_argument(
        "--objective",
        default="spawn_proof",
        choices=["spawn_proof", "min_lights", "mob_farm", "mob_farm_patch", "crop_layout"],
    )
    p_sp.add_argument("--version", default=None)
    p_sp.add_argument("--time", dest="time_of_day", type=int, default=None)
    p_sp.add_argument("--weather", default=None, choices=["clear", "rain", "thunder"])
    p_sp.add_argument("--dimension", default=None, choices=["overworld", "nether", "end"])
    p_sp.add_argument("--ocean-monument", action="store_true")
    p_sp.add_argument("--biome", default=None)
    p_sp.add_argument("--moon-phase", type=int, default=None)
    p_sp.add_argument("--witch-hut", action="store_true")
    p_sp.add_argument("--pillager-outpost", action="store_true")
    p_sp.add_argument("--steps", type=int, default=None, help="Optional optimization steps (omit for objective-aware engine default)")
    p_sp.add_argument("--seed", type=int, default=42)
    p_sp.add_argument("--allow-replace-blocks", action="store_true", help="For min_lights, allow replacing non-protected blocks with lanterns")
    p_sp.add_argument("--out-json")
    p_sp.add_argument("--out-litematic")
    p_sp.add_argument("--out-schem")
    p_sp.add_argument("--out-nbt")
    p_sp.add_argument("--out-mcfunction")
    p_sp.add_argument("--out-svg")
    p_sp.add_argument("--out-html", default=None, help="Write standalone offline HTML report with optimization sparkline")
    p_sp.add_argument("--json", dest="as_json", action="store_true")

    p_sim = sub.add_parser("simulate", help="Simulate a template or schematic for N game ticks")
    p_sim.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_sim.add_argument("--ticks", type=int, default=20)
    p_sim.add_argument("--version", default=None)
    p_sim.add_argument("--input", dest="input_kv", action="append", help="Input assignment PORT=VAL (repeatable)")
    p_sim.add_argument("--inputs", default=None, help="JSON object or file of input port values")
    p_sim.add_argument("--schedule", default=None, help="JSON array or file of timed schedule events")
    p_sim.add_argument("--environment", default=None, help="JSON object or file of WorldEnvironment overrides")
    p_sim.add_argument("--world-seed", type=int, default=None)
    p_sim.add_argument("--out-nbt", default=None)
    p_sim.add_argument("--out-svg", default=None)
    p_sim.add_argument("--out-litematic", default=None)
    p_sim.add_argument("--out-schem", default=None)
    p_sim.add_argument("--schem-version", type=int, default=3, choices=[2, 3])
    p_sim.add_argument("--json", dest="as_json", action="store_true")

    p_dv = sub.add_parser("diff-versions", help="Spec-free multi-version behavioral diff across Minecraft editions")
    p_dv.add_argument("target", help="Template name or path to schematic/circuit")
    p_dv.add_argument("--versions", default="java_1_21_4,java_26_1,bedrock_1_21", help="Comma-separated Minecraft versions")
    p_dv.add_argument("--ticks", type=int, default=40)
    p_dv.add_argument("--actions", default=None, help="JSON array or file of timed timeline actions")
    p_dv.add_argument("--seed", type=int, default=0)
    p_dv.add_argument("--json", dest="as_json", action="store_true")

    p_sl = sub.add_parser("slice", help="Render crisp 3D ASCII layer slices along y, x, or z")
    p_sl.add_argument("target", help="Template name or path to schematic/circuit")
    p_sl.add_argument("--axis", default="y", choices=["y", "x", "z"])
    p_sl.add_argument("--layers", default=None, help="Comma-separated layer indices (e.g. 0,1,2)")
    p_sl.add_argument("--gt", type=int, default=None)
    p_sl.add_argument("--actions", default=None, help="JSON array or file of timed timeline actions")
    p_sl.add_argument("--version", default=None)
    p_sl.add_argument("--no-state", action="store_true")
    p_sl.add_argument("--json", dest="as_json", action="store_true")

    p_wf = sub.add_parser("waveform", help="Record a multi-channel digital/analog timing waveform")
    p_wf.add_argument("target", help="Template name or path to schematic/circuit")
    p_wf.add_argument("--ticks", type=int, default=20)
    p_wf.add_argument("--actions", default=None, help="JSON array or file of timed timeline actions")
    p_wf.add_argument("--ports", default=None, help="Comma-separated port names to include")
    p_wf.add_argument("--version", default=None)
    p_wf.add_argument("--world-seed", type=int, default=None)
    p_wf.add_argument("--out-svg", default=None)
    p_wf.add_argument("--out-vcd", default=None, help="Optional destination IEEE 1364 .vcd waveform file (GTKWave / Surfer)")
    p_wf.add_argument("--timescale", default="50ms", help="VCD timescale (default '50ms' = 1 GT)")
    p_wf.add_argument("--no-subticks", action="store_true")
    p_wf.add_argument("--json", dest="as_json", action="store_true")

    p_svg = sub.add_parser("render-svg", help="Render a vector isometric/orthographic SVG, 2x2 contact sheet, 3x2 6-view sheet, netlist, footprint, or VCD waveform diff")
    p_svg.add_argument("target", nargs="?", default=None, help="Template name or path to schematic/circuit (optional when --vcd-diff is used)")
    p_svg.add_argument("--out", "--out-svg", dest="out_svg", default=None, help="Output .svg path (prints SVG to stdout if omitted)")
    p_svg.add_argument("--gt", type=int, default=None)
    p_svg.add_argument("--actions", default=None)
    p_svg.add_argument("--rotation", type=int, default=0)
    p_svg.add_argument("--projection", default="iso", choices=["iso", "top", "front", "side"])
    p_svg.add_argument("--layer-min-y", type=int, default=None)
    p_svg.add_argument("--layer-max-y", type=int, default=None)
    p_svg.add_argument("--subticks", action="store_true")
    p_svg.add_argument("--no-qc", action="store_true")
    p_svg.add_argument("--light-overlay", action="store_true")
    p_svg.add_argument("--power-heatmap", action="store_true", help="Fade structural blocks and tint redstone along SS 0..15 cold-to-hot gradient")
    p_svg.add_argument("--bundle", action="store_true", help="Render a 2x2 multi-angle contact-sheet SVG")
    p_svg.add_argument("--six-view", action="store_true", help="Render a 3x2 6-view orthographic + isometric verification sheet SVG")
    p_svg.add_argument("--wiring-schematic", action="store_true", help="Render an EDA-style 2D redstone wiring schematic SVG")
    p_svg.add_argument("--netlist", action="store_true", help="Render a flat-CAD redstone netlist DAG SVG")
    p_svg.add_argument("--footprint", action="store_true", help="Render a flat-CAD 16x16 chunk footprint SVG")
    p_svg.add_argument("--timing-overlay", action="store_true", help="Overlay Static Timing Analysis (STA) critical path & skew badges on wiring/netlist SVG")
    p_svg.add_argument("--vcd-diff", nargs=2, default=None, metavar=("EXPECTED", "ACTUAL"), help="Render waveform diff SVG comparing EXPECTED and ACTUAL .vcd files")
    p_svg.add_argument("--tol-gt", type=int, default=0, help="GT timing tolerance for --vcd-diff (default 0)")
    p_svg.add_argument("--version", default=None)
    p_svg.add_argument("--world-seed", type=int, default=None)
    p_svg.add_argument("--width", type=int, default=720)
    p_svg.add_argument("--height", type=int, default=460)
    p_svg.add_argument("--json", dest="as_json", action="store_true")

    p_exp = sub.add_parser("explain", help="Explain in plain English (P0..P5 phases) why a block changed at X Y Z")
    p_exp.add_argument("target", help="Template name or path to schematic/circuit")
    p_exp.add_argument("--pos", nargs=3, type=int, required=True, metavar=("X", "Y", "Z"))
    p_exp.add_argument("--gt", type=int, default=None)
    p_exp.add_argument("--actions", default=None)
    p_exp.add_argument("--max-depth", type=int, default=8)
    p_exp.add_argument("--version", default="java_1_21_4")
    p_exp.add_argument("--world-seed", type=int, default=None)
    p_exp.add_argument("--json", dest="as_json", action="store_true")

    p_tr = sub.add_parser("trials", help="Run parallel multi-trial verification or RNG seed sweep")
    p_tr.add_argument("target", help="Template name or path to schematic/circuit")
    p_tr.add_argument("--trials", required=True, help="JSON array (or single trial dict with --seeds) or path to JSON file")
    p_tr.add_argument("--seeds", default=None, help="Optional comma-separated seeds (e.g. 0,1,2,3) for sweep_seeds")
    p_tr.add_argument("--version", default=None)
    p_tr.add_argument("--max-threads", type=int, default=16)
    p_tr.add_argument("--world-seed", type=int, default=None)
    p_tr.add_argument("--json", dest="as_json", action="store_true")

    p_studio = sub.add_parser("studio", help="Launch RSEngineMC 3D Browser Studio (WASM + Time-Travel + JIT)")
    p_studio.add_argument("--host", default="127.0.0.1")
    p_studio.add_argument("--port", type=int, default=8765)
    p_studio.add_argument("--no-browser", action="store_true")

    p_jit = sub.add_parser("jit-bench", help="Compile static redstone circuit to flat signal-graph JIT & benchmark TPS")
    p_jit.add_argument("target")
    p_jit.add_argument("--ticks", type=int, default=500000)

    p_dec = sub.add_parser("decompile", help="Convert any Minecraft build or redstone circuit into human-readable code")
    p_dec.add_argument("target")
    p_dec.add_argument("--lang", default="pseudocode", choices=["pseudocode", "python", "javascript", "verilog", "dsl", "json"])
    p_dec.add_argument("--version", default=None)
    p_dec.add_argument("--out")

    p_lint = sub.add_parser(
        "lint",
        help="Run 1-call static audit (DRC + disconnected ports + fluid/waterlog leaks + Java/Bedrock portability)",
    )
    p_lint.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_lint.add_argument("--version", default="java_1_21_4")
    p_lint.add_argument("--json", dest="as_json", action="store_true")

    p_insp = sub.add_parser(
        "inspect-schematic",
        aliases=["inspect"],
        help="Fast header, bounds, palette, TileEntity, Entity & command summary for .litematic/.schem/.schematic/.mcstructure/.nbt/.mcfunction/.json",
    )
    p_insp.add_argument("path", help="Path to .litematic, .schem, .schematic, .mcstructure, .nbt, .mcfunction, or .json file")
    p_insp.add_argument("--json", dest="as_json", action="store_true")

    p_load = sub.add_parser(
        "load",
        help="Load any schematic (.litematic/.schem/.schematic/.mcstructure/.nbt/.mcfunction/.json) into RSEngineMC JSON",
    )
    p_load.add_argument("path", help="Path to schematic or .mcfunction file")
    p_load.add_argument("-o", "--out", default=None, help="Optional destination .json file path")
    p_load.add_argument("--json", dest="as_json", action="store_true")

    p_conv = sub.add_parser(
        "convert",
        help="Losslessly convert between .litematic, .schem (v2/v3), .schematic (input), .mcstructure (Bedrock), .nbt, .json, .mcfunction, and .zip (datapack)",
    )
    p_conv.add_argument("input", help="Input schematic file path (.litematic/.schem/.schematic/.mcstructure/.nbt/.mcfunction/.zip/.json) or built-in template name")
    p_conv.add_argument("output", help="Output file path (.litematic, .schem, .mcstructure, .nbt, .json, .mcfunction, .zip)")
    p_conv.add_argument("--schem-version", type=int, default=3, choices=[2, 3], help="Sponge schematic version for .schem output (default 3)")
    p_conv.add_argument("--no-nbt", action="store_true", help="Omit BlockEntity SNBT and entity summon commands when exporting .mcfunction or .zip")
    p_conv.add_argument("--compress-fill", action="store_true", help="Merge identical NBT-free structural blocks into 3D fill commands for .mcfunction")
    p_conv.add_argument("--no-compress-fill", action="store_true", help="Disable 3D greedy /fill compression when exporting .zip datapack")
    p_conv.add_argument("--data-merge", action="store_true", help="Emit SNBT-free setblock/fill geometry followed by `data merge block` lines for .mcfunction")
    p_conv.add_argument("--namespace", default="rsforge", help="Datapack namespace when converting to .zip (default rsforge)")
    p_conv.add_argument("--mc-version", default="1.21.4", help="Datapack target Minecraft version for .zip (1.21, 1.21.2, 1.21.4, 1.21.5)")
    p_conv.add_argument("--load-tag", action="store_true", help="Include data/minecraft/tags/function/load.json when converting to .zip")
    p_conv.add_argument("--json", dest="as_json", action="store_true")

    p_export = sub.add_parser(
        "export",
        help="Export a template or schematic to .litematic, .schem (v2/v3), .mcstructure, .nbt, .mcfunction, .zip (datapack), .svg, .html, report, or .json",
    )
    p_export.add_argument("target", help="Template name or path to schematic/circuit")
    p_export.add_argument("-o", "--out", required=True, help="Output file path")
    p_export.add_argument(
        "--format",
        dest="fmt",
        default=None,
        choices=["litematic", "schem", "schem_v2", "schem_v3", "mcstructure", "nbt", "mcfunction", "datapack", "zip", "svg", "html", "report", "html_report", "json"],
    )
    p_export.add_argument("--schem-version", type=int, default=3, choices=[2, 3], help="Sponge schematic version (2 or 3, default 3)")
    p_export.add_argument("--namespace", default="rsforge", help="Datapack namespace when exporting .zip datapack (default rsforge)")
    p_export.add_argument("--mc-version", default="1.21.4", help="Datapack target Minecraft version (1.21, 1.21.2, 1.21.4, 1.21.5)")
    p_export.add_argument("--load-tag", action="store_true", help="Include data/minecraft/tags/function/load.json in datapack .zip")
    p_export.add_argument("--origin", default="0,0,0", help="Origin X,Y,Z for .mcfunction or datapack export")
    p_export.add_argument("--no-nbt", action="store_true", help="Omit SNBT/entities for .mcfunction or datapack export")
    p_export.add_argument("--compress-fill", action="store_true", help="Enable 3D RLE fill compression for .mcfunction export")
    p_export.add_argument("--no-compress-fill", action="store_true", help="Disable 3D greedy /fill compression for .zip datapack export")
    p_export.add_argument("--data-merge", action="store_true", help="Emit clean setblock/fill geometry first, then `data merge block` lines for BlockEntities")
    p_export.add_argument("--absolute", action="store_true", help="Emit integer absolute x y z coords instead of ~x ~y ~z for .mcfunction export")
    p_export.add_argument("--positioned-origin", default=None, metavar="X,Y,Z", help="Prefix .mcfunction commands with `execute positioned X Y Z run `")
    p_export.add_argument("--no-clear", action="store_true", help="Skip air-clearing `/fill` lines in .mcfunction export")
    p_export.add_argument("--json", dest="as_json", action="store_true")

    p_mcf = sub.add_parser(
        "export-mcfunction",
        help="Export a template or schematic to a Minecraft Java 1.21.4 .mcfunction script (NBT enabled by default)",
    )
    p_mcf.add_argument("target", help="Template name or path to schematic/circuit")
    p_mcf.add_argument("-o", "--out", default=None, help="Output .mcfunction file path (prints to stdout if omitted)")
    p_mcf.add_argument("--origin", default="0,0,0", help="Relative origin offset X,Y,Z (default 0,0,0)")
    p_mcf.add_argument("--no-nbt", action="store_true", help="Disable BlockEntity SNBT and entity summon commands")
    p_mcf.add_argument("--compress-fill", action="store_true", help="Merge identical NBT-free structural blocks into 3D fill commands")
    p_mcf.add_argument("--data-merge", action="store_true", help="Emit clean setblock/fill geometry first, then `data merge block` lines for BlockEntities")
    p_mcf.add_argument("--absolute", action="store_true", help="Emit integer absolute x y z coords instead of ~x ~y ~z")
    p_mcf.add_argument("--positioned-origin", default=None, metavar="X,Y,Z", help="Prefix commands with `execute positioned X Y Z run `")
    p_mcf.add_argument("--no-clear", action="store_true", help="Skip initial air-clearing `/fill` lines")
    p_mcf.add_argument("--json", dest="as_json", action="store_true")

    p_dp = sub.add_parser(
        "export-datapack",
        help="Export a drop-in Minecraft Java 1.21+ Datapack .zip (build/clear/reset_inputs functions + Structure .nbt + optional load tag)",
    )
    p_dp.add_argument("target", help="Template name or path to schematic/circuit")
    p_dp.add_argument("-o", "--out", required=True, help="Output .zip datapack path")
    p_dp.add_argument("--namespace", default="rsforge", help="Datapack namespace (default rsforge)")
    p_dp.add_argument("--mc-version", default="1.21.4", help="Target Minecraft version (1.21, 1.21.2, 1.21.4, 1.21.5; default 1.21.4)")
    p_dp.add_argument("--load-tag", action="store_true", help="Include data/minecraft/tags/function/load.json")
    p_dp.add_argument("--origin", default="0,0,0", help="Relative origin offset X,Y,Z (default 0,0,0)")
    p_dp.add_argument("--no-nbt", action="store_true", help="Omit BlockEntity SNBT and entity summon commands")
    p_dp.add_argument("--no-compress-fill", action="store_true", help="Disable 3D greedy /fill compression")
    p_dp.add_argument("--no-clear", action="store_true", help="Skip air-clearing /fill lines in build.mcfunction")
    p_dp.add_argument("--max-commands", type=int, default=60000, help="Auto-split threshold per function file (default 60000)")
    p_dp.add_argument("--json", dest="as_json", action="store_true")

    p_nets = sub.add_parser(
        "nets",
        help="Analyze electrically connected redstone nets (drivers, dust reach 15->0, dead-wire warnings, sinks, fanout, Graphviz DOT, flat-CAD SVG)",
    )
    p_nets.add_argument("target", help="Template name or path to schematic/circuit")
    p_nets.add_argument("--dot", default=None, help="Optional destination path for Graphviz .dot graph")
    p_nets.add_argument("--svg", default=None, metavar="OUT.svg", help="Optional destination path for flat-CAD netlist SVG")
    p_nets.add_argument("--markdown", action="store_true", help="Print GitHub-flavored Markdown netlist table")
    p_nets.add_argument("--json", dest="as_json", action="store_true")

    p_fp = sub.add_parser(
        "footprint",
        help="Analyze 16x16 chunk footprint, slime-chunk membership, chunk-boundary crossings, optional SVG diagram, and 1-call chunk alignment",
    )
    p_fp.add_argument("target", help="Template name or path to schematic/circuit")
    p_fp.add_argument("--seed", type=int, default=0, help="64-bit world seed for slime-chunk check (default 0)")
    p_fp.add_argument("--version", default=None, help="Minecraft version profile for slime-chunk algorithm")
    p_fp.add_argument("--svg", default=None, metavar="OUT.svg", help="Optional destination path for flat-CAD chunk-footprint SVG")
    p_fp.add_argument("--align-out", default=None, help="Align build flush into target chunk and write to this path (.litematic/.schem/.nbt/.mcstructure/.json/.mcfunction)")
    p_fp.add_argument("--target-chunk", default="0,0", metavar="CX,CZ", help="Target chunk coordinate for --align-out (default 0,0)")
    p_fp.add_argument("--align-mode", default="we_offset", choices=["we_offset", "translate"], help="Alignment mode for --align-out (default we_offset)")
    p_fp.add_argument("--json", dest="as_json", action="store_true")

    p_dvcd = sub.add_parser(
        "diff-vcd",
        help="Compare two IEEE 1364 .vcd waveforms cycle-by-cycle OR verify a circuit/template against a golden .vcd",
    )
    p_dvcd.add_argument("expected", help="Path to expected/golden .vcd file")
    p_dvcd.add_argument("actual", help="Path to actual .vcd file OR template name / circuit file to simulate")
    p_dvcd.add_argument("--tolerance-gt", type=int, default=0, help="Allowed timing tolerance in game ticks (default 0)")
    p_dvcd.add_argument("--ticks", type=int, default=None, help="Optional tick count override when simulating a circuit")
    p_dvcd.add_argument("--action", dest="action_specs", action="append", default=None, help="Timed input action GT:PORT=VAL (repeatable)")
    p_dvcd.add_argument("--actions", default=None, help="JSON array or file of timed timeline actions")
    p_dvcd.add_argument("--version", default=None, help="Minecraft version profile when simulating a circuit")
    p_dvcd.add_argument("--world-seed", type=int, default=None, help="Optional world seed when simulating a circuit")
    p_dvcd.add_argument("--json", dest="as_json", action="store_true")

    p_exreg = sub.add_parser(
        "extract-region",
        help="Extract a 3D bounding box directly from a Java 1.18-1.21.4 Anvil world/region .mca directory into any circuit/schematic format",
    )
    p_exreg.add_argument("world_dir", help="Path to Minecraft world folder, region/ folder, or single r.<rx>.<rz>.mca file")
    p_exreg.add_argument("--bounds", nargs="+", required=True, metavar="X0,Y0,Z0,X1,Y1,Z1", help="Inclusive world bounding box (6 ints or comma-separated X0,Y0,Z0,X1,Y1,Z1)")
    p_exreg.add_argument("-o", "--out", default=None, help="Optional destination path (.json, .litematic, .schem, .mcstructure, .nbt, .mcfunction, .zip)")
    p_exreg.add_argument("--schem-version", type=int, default=3, choices=[2, 3], help="Sponge schematic version for .schem output (default 3)")
    p_exreg.add_argument("--no-entities", action="store_true", help="Skip entity extraction from chunk NBT / entities/*.mca")
    p_exreg.add_argument("--no-normalize", action="store_true", help="Preserve raw world coordinates instead of normalizing min corner to (0,0,0)")
    p_exreg.add_argument("--json", dest="as_json", action="store_true")

    p_ireg = sub.add_parser(
        "inspect-region",
        help="Fast Anvil .mca region inspector reporting populated chunks, DataVersion, Y-section ranges, and block-entity/entity counts",
    )
    p_ireg.add_argument("path", help="Path to .mca file, region/ directory, or Minecraft world directory")
    p_ireg.add_argument("--json", dest="as_json", action="store_true")

    p_inj = sub.add_parser(
        "inject-region",
        help="Inject a schematic or circuit into a Java 1.21.4 Anvil world/region .mca directory (preserving existing chunks by default)",
    )
    p_inj.add_argument("target", help="Template name or path to schematic/circuit")
    p_inj.add_argument("world_dir", help="Destination world folder, region/ folder, or single .mca file")
    p_inj.add_argument("--origin", nargs=3, type=int, default=[0, 64, 0], metavar=("X", "Y", "Z"), help="World placement origin (default 0 64 0)")
    p_inj.add_argument("--overwrite", action="store_true", help="Overwrite touched chunks instead of merging with existing blocks")
    p_inj.add_argument("--data-version", type=int, default=4189, help="Minecraft DataVersion (default 4189 for Java 1.21.4)")
    p_inj.add_argument("--json", dest="as_json", action="store_true")

    p_sta = sub.add_parser(
        "timing",
        help="Run Java 1.21.4 Static Timing Analysis (STA): critical path GT, per-output arrival range, slack, and reconvergent skew warnings",
    )
    p_sta.add_argument("target", help="Template name or path to schematic/circuit")
    p_sta.add_argument("--target-gt", type=int, default=None, help="Optional maximum allowed critical path budget in GT")
    p_sta.add_argument("--sta-md", action="store_true", help="Emit GitHub-flavored Markdown STA report")
    p_sta.add_argument("--out-html", default=None, help="Write standalone offline HTML report including STA card")
    p_sta.add_argument("--json", dest="as_json", action="store_true")

    p_watch = sub.add_parser(
        "watch",
        help="Watch a circuit/schematic file or directory via os.stat().st_mtime_ns and re-run static netlist/STA/DRC checks on change",
    )
    p_watch.add_argument("path", help="Path to schematic/circuit file or directory to watch")
    p_watch.add_argument("--interval", type=float, default=0.25, help="Polling interval in seconds (default 0.25)")
    p_watch.add_argument("--target-gt", type=int, default=None, help="Optional STA critical path GT budget")
    p_watch.add_argument("--check-loops", action="store_true", help="Flag combinational loops")
    p_watch.add_argument("--check-push-chains", action="store_true", help="Flag piston push-chain violations")
    p_watch.add_argument("--once", action="store_true", help="Run a single inspection pass and exit")
    p_watch.add_argument("--max-iters", type=int, default=None, help="Maximum polling iterations before exiting")
    p_watch.add_argument("--json", dest="as_json", action="store_true")

    p_find = sub.add_parser(
        "find",
        help="Query blocks (and optionally entities) in a circuit or schematic by kind/glob and properties",
    )
    p_find.add_argument("target", help="Template name or path to schematic/circuit")
    p_find.add_argument("--kind", action="append", default=None, help="Block/entity kind or fnmatch glob (repeatable, e.g. '*piston*')")
    p_find.add_argument("--prop", action="append", default=None, help="Required property filter K=V (repeatable)")
    p_find.add_argument("--include-entities", action="store_true", help="Also search circuit entities")
    p_find.add_argument("--json", dest="as_json", action="store_true")

    p_ru = sub.add_parser(
        "run-until",
        help="Conditional breakpoint simulation: step 1 GT at a time until a condition matches or max-ticks elapses",
    )
    p_ru.add_argument("target", help="Template name or path to schematic/circuit")
    p_ru.add_argument("--port", default=None, help="Output port name to watch")
    p_ru.add_argument("--op", default="==", choices=["==", "!=", ">", ">=", "<", "<="], help="Comparison operator (default ==)")
    p_ru.add_argument("--value", default=None, help="Target value for --port or --block-state")
    p_ru.add_argument("--block-change", default=None, metavar="X,Y,Z", help="Stop when block at X,Y,Z changes from GT 0")
    p_ru.add_argument("--block-state", nargs=2, default=None, metavar=("X,Y,Z", "FIELD"), help="Stop when block field matches --op --value")
    p_ru.add_argument("--container-items", default=None, metavar="X,Y,Z", help="Stop when container at X,Y,Z matches --op --count")
    p_ru.add_argument("--count", type=int, default=None, help="Target item/entity count for --container-items or --entity-count")
    p_ru.add_argument("--item", default=None, help="Optional item ID filter for --container-items")
    p_ru.add_argument("--entity-count", type=int, default=None, help="Stop when entity count matches --op N")
    p_ru.add_argument("--entity-type", default=None, help="Optional entity/mob type filter for --entity-count")
    p_ru.add_argument("--condition", default=None, help="Raw JSON declarative condition dict")
    p_ru.add_argument("--max-ticks", type=int, default=200, help="Maximum game ticks to run (default 200)")
    p_ru.add_argument("--action", dest="action_specs", action="append", default=None, help="Timed input action GT:PORT=VAL (repeatable)")
    p_ru.add_argument("--actions", default=None, help="JSON array or file of timed timeline actions")
    p_ru.add_argument("--version", default=None)
    p_ru.add_argument("--world-seed", type=int, default=None)
    p_ru.add_argument("--no-subticks", action="store_true")
    p_ru.add_argument("--json", dest="as_json", action="store_true")

    p_diff = sub.add_parser(
        "diff",
        help="Structural block/port/waterlog diff between two circuits/schematics with optional BOM delta & diff SVG",
    )
    p_diff.add_argument("target_a", help="Baseline template name or schematic/circuit path")
    p_diff.add_argument("target_b", help="Target template name or schematic/circuit path")
    p_diff.add_argument("--bom", action="store_true", help="Include survival Bill-of-Materials delta")
    p_diff.add_argument("--out-svg", default=None, help="Optional destination path for isometric diff SVG")
    p_diff.add_argument("--out-patch", default=None, help="Optional destination path for minimal .mcfunction diff patch")
    p_diff.add_argument("--json", dest="as_json", action="store_true")

    p_patch = sub.add_parser(
        "patch",
        help="Generate a minimal incremental .mcfunction patch from circuit_a -> circuit_b and optionally apply it closed-loop",
    )
    p_patch.add_argument("circuit_a", help="Baseline template name or schematic/circuit path")
    p_patch.add_argument("circuit_b", help="Target template name or schematic/circuit path")
    p_patch.add_argument("-o", "--out", default=None, help="Optional destination path for .mcfunction patch (prints to stdout if omitted)")
    p_patch.add_argument("--origin", default="0,0,0", help="Relative origin offset X,Y,Z (default 0,0,0)")
    p_patch.add_argument("--no-nbt", action="store_true", help="Omit BlockEntity SNBT from patch commands")
    p_patch.add_argument("--data-merge", action="store_true", help="Emit `data merge block` when only container/BlockEntity NBT changed")
    p_patch.add_argument("--include-entities", action="store_true", help="Include `summon` commands for newly added entities")
    p_patch.add_argument("--remove-entities", action="store_true", help="Include targeted `kill @e[...]` commands for deleted entities")
    p_patch.add_argument("--compress-fill", action="store_true", help="Apply 3D greedy cuboid `/fill` compression (<= 32,768 blocks per command)")
    p_patch.add_argument("--apply-to", default=None, help="Apply the generated patch onto circuit_a and save result to this output path (.json/.litematic/.schem/.mcstructure/.nbt)")
    p_patch.add_argument("--json", dest="as_json", action="store_true")

    p_ap = sub.add_parser(
        "apply-patch",
        help="Apply a .mcfunction patch file onto a base schematic/circuit and write the patched output",
    )
    p_ap.add_argument("base", help="Baseline template name or schematic/circuit path")
    p_ap.add_argument("patch_file", help="Path to .mcfunction patch file")
    p_ap.add_argument("-o", "--out", required=True, help="Output file path (.litematic, .schem, .mcstructure, .nbt, .mcfunction, .json)")
    p_ap.add_argument("--origin", default="0,0,0", help="Origin offset X,Y,Z matching patch generation (default 0,0,0)")
    p_ap.add_argument("--schem-version", type=int, default=3, choices=[2, 3])
    p_ap.add_argument("--json", dest="as_json", action="store_true")

    p_dm = sub.add_parser(
        "delay-matrix",
        help="Exhaustively simulate input vectors to measure truth table, critical-path GT latency, hazards, and optional Hamming-1 transition delays",
    )
    p_dm.add_argument("target", help="Template name or path to schematic/circuit")
    p_dm.add_argument("--settle", type=int, default=32, help="Settle window in game ticks (default 32)")
    p_dm.add_argument("--max-inputs", type=int, default=6, help="Maximum input ports allowed (default 6)")
    p_dm.add_argument("--version", default=None, help="Target Minecraft version profile")
    p_dm.add_argument("--transitions", action="store_true", help="Measure single-bit Hamming-1 rising/falling edge delays (t_PLH / t_PHL / edge hazards)")
    p_dm.add_argument("--analog-levels", default=None, metavar="L0,L1,...", help="Comma-separated signal strengths (e.g. 0,5,10,15) for analog inputs")
    p_dm.add_argument("--markdown", action="store_true", help="Print GitHub-flavored Markdown truth/delay table")
    p_dm.add_argument("--json", dest="as_json", action="store_true")

    p_xf = sub.add_parser(
        "transform",
        help="Apply 3D geometric transforms (rotate/mirror/translate/crop/replace/normalize-origin) and export to any schematic format",
    )
    p_xf.add_argument("target", help="Template name or schematic/circuit path")
    p_xf.add_argument("--out", required=True, help="Output path (.json, .litematic, .schem, .mcstructure, .nbt, .mcfunction)")
    p_xf.add_argument("--rotate", type=int, default=0, choices=[0, 90, 180, 270], help="Clockwise Y rotation in degrees")
    p_xf.add_argument("--mirror", default=None, choices=["x", "y", "z", "xz"], help="Mirror axis")
    p_xf.add_argument("--translate", nargs=3, type=int, default=None, metavar=("DX", "DY", "DZ"), help="Integer translation vector")
    p_xf.add_argument("--crop", nargs=6, type=int, default=None, metavar=("X0", "Y0", "Z0", "X1", "Y1", "Z1"), help="Inclusive 3D crop bounding box")
    p_xf.add_argument("--replace", dest="replace_specs", action="append", default=None, metavar="OLD=NEW", help="Replace block type OLD with NEW (repeatable, e.g. --replace stone=deepslate)")
    p_xf.add_argument("--normalize-origin", nargs="?", const="0,0,0", default=None, metavar="X,Y,Z", help="Shift minimum block coordinate to target X,Y,Z (default 0,0,0) and update we_offset")
    p_xf.add_argument("--schem-version", type=int, default=3, choices=[2, 3])
    p_xf.add_argument("--data-merge", action="store_true", help="Emit SNBT-free setblock/fill geometry followed by `data merge block` lines for .mcfunction")
    p_xf.add_argument("--json", dest="as_json", action="store_true")

    p_bom = sub.add_parser(
        "bom",
        help="Compute Minecraft survival Bill of Materials (64/16/1 stack-aware counts, Shulker Boxes, container items & per-Y layers)",
    )
    p_bom.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_bom.add_argument("--by-layer", action="store_true", help="Include per-Y-layer material breakdown")
    p_bom.add_argument("--markdown", action="store_true", help="Print GitHub-flavored Markdown table")
    p_bom.add_argument("--json", dest="as_json", action="store_true")

    p_share = sub.add_parser(
        "share-url",
        help="Generate a shareable RSEngineMC 3D Studio permalink (#c=<deflate-raw-b64url> or ?tpl=<name>&v=<ver>)",
    )
    p_share.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_share.add_argument("--version", default=None, help="Target Minecraft version profile")
    p_share.add_argument("--base-url", default=DEFAULT_STUDIO_URL, help="Base RSEngineMC Studio URL")
    p_share.add_argument("--inline", action="store_true", help="Embed full circuit payload as #c=... even for built-in templates")
    p_share.add_argument("--json", dest="as_json", action="store_true")

    p_rep = sub.add_parser(
        "report",
        help="Generate a standalone self-contained offline flat-CAD HTML engineering report",
    )
    p_rep.add_argument("target", help="Template name or path to schematic/circuit")
    p_rep.add_argument("-o", "--out", default=None, help="Output .html report path (prints HTML to stdout if omitted)")
    p_rep.add_argument("--version", default=None, help="Target Minecraft version profile (default java_1_21_4)")
    p_rep.add_argument("--spec", default=None, help="Optional Boolean/analog formal spec to verify across versions")
    p_rep.add_argument("--ticks", type=int, default=20, help="Ticks for waveform & version behavioral diff (default 20)")
    p_rep.add_argument("--actions", default=None, help="JSON array or file of timed timeline actions")
    p_rep.add_argument("--versions", default="all", help="Version matrix scope: all, core, none, or comma-separated list (default all)")
    p_rep.add_argument("--world-logic", dest="world_logic", action="store_true", help="Include world-logic light/spawning & Beacon/Conduit summary")
    p_rep.add_argument("--title", default=None, help="Optional custom report title")
    p_rep.add_argument("--compare", default=None, help="Optional second circuit/template for Section 07 A/B Schematic & BOM Diff")
    p_rep.add_argument("--heatmap", action="store_true", help="Include offline 6-View Power Heatmap (SS 0..15) tab")
    p_rep.add_argument("--bookmarks", default=None, help="Waveform bookmarks JSON array or path (e.g. '[{\"gt\":4,\"label\":\"Edge\"}]')")
    p_rep.add_argument("--delay-matrix", dest="delay_matrix", action="store_true", help="Include Section 08 Truth-Table & Propagation-Delay Matrix (for <= 6 inputs)")
    p_rep.add_argument("--json", dest="as_json", action="store_true")

    p_tdir = sub.add_parser(
        "test-dir",
        help="Batch CI test runner for a directory or glob of schematics & circuits (with optional JSON & JUnit XML reports)",
    )
    p_tdir.add_argument("target", help="Directory path, file path, or glob pattern")
    p_tdir.add_argument("--glob", default="*", help="Filename glob pattern when scanning directories (default '*')")
    p_tdir.add_argument("--recursive", dest="recursive", action="store_true", default=True, help="Recurse into subdirectories (default True)")
    p_tdir.add_argument("--no-recursive", dest="recursive", action="store_false", help="Only scan top-level directory")
    p_tdir.add_argument("--version", default="java_1_21_4", help="Default target Minecraft version profile (default java_1_21_4)")
    p_tdir.add_argument("--lint", dest="lint", action="store_true", default=True, help="Run DRC/portability lint on every file (default True)")
    p_tdir.add_argument("--no-lint", dest="lint", action="store_false", help="Skip DRC/portability lint")
    p_tdir.add_argument("--cross-version", dest="cross_version", action="store_true", help="Run cross-version verification or behavioral diff")
    p_tdir.add_argument("--trials-suffix", default=".trials.json", help="Sidecar trials file suffix (default '.trials.json')")
    p_tdir.add_argument("--max-threads", type=int, default=8, help="Parallel worker threads per trial batch (default 8)")
    p_tdir.add_argument("--fail-fast", dest="fail_fast", action="store_true", help="Stop immediately on first failing file")
    p_tdir.add_argument("--check-loops", dest="check_loops", action="store_true", help="Fail files containing combinational loops")
    p_tdir.add_argument("--check-push-chains", dest="check_push_chains", action="store_true", help="Fail files containing piston push-chain violations")
    p_tdir.add_argument("--max-critical-path-gt", dest="max_critical_path_gt", type=int, default=None, help="Fail files whose STA critical path exceeds N GT")
    p_tdir.add_argument("--json", dest="out_json", nargs="?", const="-", default=None, metavar="OUT_JSON", help="Print JSON to stdout or write JSON report to OUT_JSON")
    p_tdir.add_argument("--junit-xml", dest="junit_xml", default=None, metavar="OUT_XML", help="Write JUnit XML CI report to OUT_XML")

    p_mcp = sub.add_parser("mcp", help="Run Model Context Protocol (MCP) server for AI agents (Code Mode or Full Legacy)")
    p_mcp.add_argument("--mode", default="code", choices=["code", "full"])
    p_mcp.add_argument("--http", default=None, metavar="HOST:PORT")
    return parser


def main(argv: list[str] | None = None) -> None:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.cmd in ("inspect-schematic", "inspect"):
        rep = inspect_schematic(args.path)
        if args.as_json:
            print(json.dumps(rep, indent=2))
        else:
            sz = rep.get("size", [0, 0, 0])
            print(
                f"Schematic [{rep.get('name')}] format={rep.get('format')} "
                f"size={sz[0]}x{sz[1]}x{sz[2]} volume={rep.get('volume')} "
                f"blocks={rep.get('block_count')} palette={rep.get('palette_size')} "
                f"tile_entities={rep.get('tile_entity_count')} entities={rep.get('entity_count')} "
                f"bytes={rep.get('file_bytes')}"
            )
            if rep.get("data_version"):
                print(f"  DataVersion: {rep['data_version']}")
            if rep.get("commands"):
                print(f"  Commands: {rep['commands']}")
            if rep.get("tile_entities"):
                print(f"  TileEntities: {rep['tile_entities']}")
            if rep.get("entities"):
                print(f"  Entities: {rep['entities']}")
        return

    if args.cmd == "load":
        c_loaded = load_any_schematic(args.path)
        if args.out:
            out_p = Path(args.out)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(json.dumps(c_loaded, indent=2), encoding="utf-8")
        if args.as_json:
            print(json.dumps(c_loaded, indent=2))
        else:
            print(
                f"Loaded [{c_loaded.get('name')}] blocks={len(c_loaded.get('blocks') or [])} "
                f"inputs={len(c_loaded.get('inputs') or [])} outputs={len(c_loaded.get('outputs') or [])} "
                f"inventories={len(c_loaded.get('inventories') or [])} entities={len(c_loaded.get('entities') or [])}"
                + (f" -> {args.out}" if args.out else "")
            )
        return

    if args.cmd == "extract-region":
        b_tokens: list[str] = []
        for tok in args.bounds:
            b_tokens.extend(t.strip() for t in str(tok).split(",") if t.strip())
        if len(b_tokens) != 6:
            raise ValueError(f"--bounds requires exactly 6 integers (X0 Y0 Z0 X1 Y1 Z1); got {args.bounds!r}")
        x0, y0, z0, x1, y1, z1 = (int(v) for v in b_tokens)
        c_reg = extract_region_mca(
            args.world_dir,
            ((x0, y0, z0), (x1, y1, z1)),
            include_entities=not bool(args.no_entities),
            normalize_origin=not bool(args.no_normalize),
        )
        saved_path = None
        out_fmt = None
        if args.out:
            out_p = Path(args.out)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            ext = out_p.suffix.lower()
            if ext == ".litematic":
                export_litematic(c_reg, out_p)
                out_fmt = "litematic"
            elif ext == ".schem":
                export_sponge_schem(c_reg, out_p, version=args.schem_version)
                out_fmt = f"schem_v{args.schem_version}"
            elif ext == ".mcstructure":
                save_mcstructure(c_reg, out_p)
                out_fmt = "mcstructure"
            elif ext == ".nbt":
                save_structure_nbt(c_reg, out_p)
                out_fmt = "structure_nbt"
            elif ext == ".mcfunction":
                out_p.write_text(export_mcfunction(c_reg, include_nbt=True), encoding="utf-8")
                out_fmt = "mcfunction"
            elif ext == ".zip":
                export_datapack(c_reg, out_p)
                out_fmt = "datapack"
            else:
                out_p.write_text(json.dumps(c_reg, indent=2), encoding="utf-8")
                out_fmt = "json"
            saved_path = str(out_p.resolve())
        rep_reg = {
            "name": c_reg["name"],
            "region_bounds": c_reg["region_bounds"],
            "chunks_read": c_reg["chunks_read"],
            "blocks": len(c_reg.get("blocks") or []),
            "inventories": len(c_reg.get("inventories") or []),
            "entities": len(c_reg.get("entities") or []),
            "we_offset": c_reg.get("we_offset"),
            "output": saved_path,
            "format": out_fmt,
        }
        if args.as_json:
            print(json.dumps(rep_reg, indent=2))
        else:
            print(
                f"Extracted region {c_reg['region_bounds']['min']}..{c_reg['region_bounds']['max']} "
                f"(chunks={c_reg['chunks_read']}, blocks={rep_reg['blocks']}, "
                f"inventories={rep_reg['inventories']}, entities={rep_reg['entities']})"
                + (f" -> {saved_path} ({out_fmt})" if saved_path else "")
            )
        return

    if args.cmd == "inspect-region":
        rep_ir = inspect_region_mca(args.path)
        if args.as_json:
            print(json.dumps(rep_ir, indent=2))
        else:
            print(
                f"Anvil Region [{Path(rep_ir['path']).name}] chunks={rep_ir['chunk_count']} "
                f"DataVersion={rep_ir['data_version']} y_sections={rep_ir['y_section_range']} "
                f"block_entities={rep_ir['block_entity_count']} entities={rep_ir['entity_count']} "
                f"({rep_ir['elapsed_ms']:.2f} ms)"
            )
            for ch_row in rep_ir.get("chunks") or []:
                print(
                    f"  chunk ({ch_row['cx']}, {ch_row['cz']}) y_sec={ch_row['y_section_range']} "
                    f"be={ch_row['block_entity_count']} ent={ch_row['entity_count']} "
                    f"sectors={ch_row['sector_count']}@{ch_row['sector_offset']}"
                )
        return

    if args.cmd == "inject-region":
        tp_inj = Path(args.target)
        if tp_inj.exists() and tp_inj.is_file():
            c_inj = load_any_schematic(tp_inj)
            rep_inj = inject_region_mca(
                c_inj,
                args.world_dir,
                origin=(int(args.origin[0]), int(args.origin[1]), int(args.origin[2])),
                preserve_existing=not bool(args.overwrite),
                data_version=int(args.data_version),
            )
            if args.as_json:
                print(json.dumps(rep_inj, indent=2))
            else:
                print(
                    f"Injected {rep_inj['block_count']} block(s), {rep_inj['block_entity_count']} BE(s), "
                    f"{rep_inj['entity_count']} entity(s) at origin={rep_inj['origin']} -> "
                    f"{len(rep_inj['files_written'])} file(s), {len(rep_inj['chunks_written'])} chunk(s)"
                )
            return

    if args.cmd == "timing":
        tp_sta = Path(args.target)
        if tp_sta.exists() and tp_sta.is_file():
            c_sta = load_any_schematic(tp_sta)
            rep_sta = analyze_timing_paths(c_sta, target_gt=args.target_gt)
            if args.out_html:
                out_hp = Path(args.out_html)
                out_hp.parent.mkdir(parents=True, exist_ok=True)
                out_hp.write_text(render_html_report(c_sta), encoding="utf-8")
            if args.as_json:
                print(json.dumps(rep_sta, indent=2))
            elif args.sta_md:
                print(sta_markdown(rep_sta))
            else:
                print(rep_sta["summary"])
                for oname_s, max_gt_s in sorted((rep_sta.get("max_arrival_gt") or {}).items()):
                    min_gt_s = (rep_sta.get("min_arrival_gt") or {}).get(oname_s, max_gt_s)
                    print(f"  output {oname_s}: min={min_gt_s} GT max={max_gt_s} GT")
                for sw_s in rep_sta.get("reconvergent_skew_warnings") or []:
                    print(f"  [SKEW] {sw_s['message']}")
            if args.target_gt is not None and not rep_sta.get("meets_timing", True):
                sys.exit(1)
            return

    if args.cmd == "watch":
        wp = Path(args.path)
        if not wp.exists():
            raise FileNotFoundError(f"Watch path not found: {wp}")
        watch_exts = {".json", ".litematic", ".schem", ".schematic", ".mcstructure", ".nbt", ".mcfunction", ".zip"}

        def _scan_mtimes() -> dict[Path, int]:
            if wp.is_file():
                return {wp: os.stat(wp).st_mtime_ns}
            found: dict[Path, int] = {}
            for fp in sorted(wp.rglob("*")):
                if fp.is_file() and fp.suffix.lower() in watch_exts and not fp.name.endswith((".trials.json", ".spec.json")):
                    try:
                        found[fp] = os.stat(fp).st_mtime_ns
                    except OSError:
                        pass
            return found

        def _check_file(fp: Path) -> dict:
            c_w = load_any_schematic(fp)
            sta_w = analyze_timing_paths(c_w, target_gt=args.target_gt)
            nets_w = analyze_redstone_nets(c_w)
            ok_w = True
            failures_w: list[str] = []
            if args.target_gt is not None and not sta_w.get("meets_timing", True):
                ok_w = False
                failures_w.append(f"critical_path={sta_w['critical_path_gt']} GT > target={args.target_gt} GT")
            loops_w = detect_combinational_loops(c_w) if args.check_loops else None
            if loops_w is not None and loops_w.get("has_loops"):
                ok_w = False
                failures_w.append(f"{loops_w['loop_count']} loop(s)")
            push_w = check_piston_push_chains(c_w) if args.check_push_chains else None
            if push_w is not None and int(push_w.get("violation_count", 0)) > 0:
                ok_w = False
                failures_w.append(f"{push_w['violation_count']} push violation(s)")
            return {
                "file": str(fp.resolve()),
                "name": fp.name,
                "passed": ok_w,
                "blocks": len(c_w.get("blocks") or []),
                "critical_path_gt": int(sta_w.get("critical_path_gt", 0)),
                "skew_warnings": int(sta_w.get("skew_warning_count", 0)),
                "dead_wires": int((nets_w.get("stats") or {}).get("dead_wire_count", 0)),
                "loops": int(loops_w["loop_count"]) if loops_w is not None else None,
                "push_violations": int(push_w["violation_count"]) if push_w is not None else None,
                "failures": failures_w,
            }

        prev_mtimes: dict[Path, int] = {}
        iters = 0
        max_iters = 1 if args.once else args.max_iters
        interval = max(0.01, float(args.interval))
        try:
            while True:
                cur_mtimes = _scan_mtimes()
                changed = [fp for fp, mt in cur_mtimes.items() if prev_mtimes.get(fp) != mt]
                if changed or iters == 0:
                    batch_rows = [_check_file(fp) for fp in (changed if changed else sorted(cur_mtimes.keys()))]
                    if args.as_json:
                        print(json.dumps({"iteration": iters + 1, "checked": batch_rows}, indent=2), flush=True)
                    else:
                        for row in batch_rows:
                            st = "PASS" if row["passed"] else "FAIL"
                            extra = f" | FAIL: {', '.join(row['failures'])}" if row["failures"] else ""
                            print(
                                f"[watch #{iters + 1}] [{st}] {row['name']} blocks={row['blocks']} "
                                f"crit={row['critical_path_gt']} GT skew={row['skew_warnings']} dead_wires={row['dead_wires']}{extra}",
                                flush=True,
                            )
                prev_mtimes = cur_mtimes
                iters += 1
                if max_iters is not None and iters >= int(max_iters):
                    break
                time.sleep(interval)
        except KeyboardInterrupt:
            pass
        return

    if args.cmd == "render-svg" and args.vcd_diff:
        exp_p, act_p = args.vcd_diff[0], args.vcd_diff[1]
        svg_vd = render_waveform_diff_svg(
            exp_p,
            act_p,
            tol_gt=int(args.tol_gt),
            width=max(int(args.width), 820),
        )
        saved_vd = None
        if args.out_svg:
            out_vp = Path(args.out_svg)
            out_vp.parent.mkdir(parents=True, exist_ok=True)
            out_vp.write_text(svg_vd, encoding="utf-8")
            saved_vd = str(out_vp.resolve())
        rep_vd = {
            "expected": str(exp_p),
            "actual": str(act_p),
            "tol_gt": int(args.tol_gt),
            "svg_bytes": len(svg_vd.encode("utf-8")),
            "saved_to": saved_vd,
        }
        if not saved_vd:
            rep_vd["svg"] = svg_vd
        if args.as_json:
            print(json.dumps(rep_vd, indent=2))
        elif saved_vd:
            print(f"Rendered waveform diff SVG ({rep_vd['svg_bytes']} bytes) -> {saved_vd}")
        else:
            print(svg_vd)
        return

    if args.cmd == "diff-vcd":
        act_p = Path(args.actual)
        if act_p.exists() and act_p.is_file() and act_p.suffix.lower() == ".vcd":
            rep_vcd = diff_waveforms(args.expected, act_p, tolerance_gt=int(args.tolerance_gt))
            if args.as_json:
                print(json.dumps(rep_vcd, indent=2))
            else:
                print(rep_vcd["summary"])
                for mm in rep_vcd["mismatches"][:32]:
                    print(
                        f"  GT {mm['gt']:>4}  {mm['channel']:<16} expected={mm['expected']} actual={mm['actual']}"
                    )
            if not rep_vcd["match"]:
                sys.exit(1)
            return

    if args.cmd == "mcp":
        mcp_main(mode=args.mode, http=args.http)
        return

    if args.cmd == "studio":
        from .studio_server import serve_studio
        serve_studio(_repo_root() / "studio", host=args.host, port=args.port, open_browser=not args.no_browser)
        return

    if args.cmd == "bench":
        report = run_benchmarks(
            suite=args.suite,
            quick=args.quick,
            filter=args.filter,
            include_wasm=not args.no_wasm,
            include_synth=args.synth,
        )
        if args.save:
            Path(args.save).write_text(json.dumps(report, indent=2), encoding="utf-8")
        baseline = None
        if args.compare:
            baseline = json.loads(Path(args.compare).read_text(encoding="utf-8"))
        if args.as_json:
            print(json.dumps(report, indent=2))
        else:
            print(format_bench_table(report, baseline=baseline, markdown=args.markdown))
        return

    with RedstoneEngine() as eng:
        def load_target(t: str):
            p = Path(t)
            if p.exists() and p.is_file():
                return load_any_schematic(p)
            return eng.get_template(t)

        if args.cmd == "templates":
            tpls = eng.list_templates()
            if args.as_json:
                print(json.dumps(tpls, indent=2))
            else:
                for item in tpls:
                    print(f"{item['name']:<30} - {item['description']}")
        elif args.cmd == "versions":
            vers = eng.list_versions()
            if args.as_json:
                print(json.dumps(vers, indent=2))
            else:
                for v in vers:
                    print(
                        f"{v['version']:<16} QC={str(v['quasi_connectivity']):<5} "
                        f"Spit={str(v['sticky_piston_spit']):<5} "
                        f"MoveTE={str(v['movable_tile_entities']):<5} "
                        f"Bulb={str(v['has_copper_bulb']):<5} "
                        f"HostileLight<={v.get('hostile_spawn_block_light_limit', 0)} "
                        f"PearlChunk={str(v.get('ender_pearl_loads_chunks', False)):<5} "
                        f"Shelf={str(v.get('has_shelf_and_copper_golem', False)):<5}"
                    )
        elif args.cmd == "cross-verify":
            c = load_target(args.target)
            vers_cv = [v.strip() for v in args.versions.split(",") if v.strip()] if args.versions else None
            cv = eng.verify_cross_version(
                c,
                spec=args.spec,
                versions=vers_cv,
                settle_ticks=args.settle,
                require_drc=not bool(args.no_drc),
            )
            if args.as_json:
                print(json.dumps(cv, indent=2))
            else:
                for e in cv["entries"]:
                    print(f"{e['version']:<16} [{'PASS' if e['verified'] else 'FAIL'}] {e['reason']}")
        elif args.cmd == "cannon":
            c = load_target(args.target)
            res = eng.optimize_tnt_cannon(
                c,
                target=tuple(args.aim),
                fire_port=args.fire_port,
                total_ticks=args.total_ticks,
                steps=args.steps,
                seed=args.seed,
                max_charge_tnt=args.max_charge_tnt,
                min_charge_tnt=args.min_charge_tnt,
                restarts=args.restarts,
                exhaustive=bool(args.exhaustive),
                max_shots_logged=args.max_shots_logged,
                reach_tolerance=args.reach_tolerance,
            )
            best_c = res.get("best_circuit") or c
            if args.out_json:
                p_j = Path(args.out_json)
                p_j.parent.mkdir(parents=True, exist_ok=True)
                p_j.write_text(json.dumps(best_c, indent=2), encoding="utf-8")
            if args.out_litematic:
                export_litematic(best_c, args.out_litematic)
            if args.out_mcfunction:
                p_m = Path(args.out_mcfunction)
                p_m.parent.mkdir(parents=True, exist_ok=True)
                p_m.write_text(export_mcfunction(best_c, include_nbt=True), encoding="utf-8")
            if args.out_html:
                p_h = Path(args.out_html)
                p_h.parent.mkdir(parents=True, exist_ok=True)
                p_h.write_text(render_html_report(best_c, cannon_result=res), encoding="utf-8")
            if args.as_json:
                print(json.dumps({k: v for k, v in res.items() if k != "best_circuit"}, indent=2))
            else:
                print(format_cannon_report(res))
        elif args.cmd == "mace":
            res = eng.optimize_mace_loadout(
                target_health=args.health,
                armor=args.armor,
                toughness=args.toughness,
                protection=args.protection,
                max_height=args.max_height,
                critical=not bool(args.no_crit),
            )
            if args.out_html:
                p_h = Path(args.out_html)
                p_h.parent.mkdir(parents=True, exist_ok=True)
                p_h.write_text(
                    render_html_report(
                        {"name": "mace_loadout", "blocks": []},
                        title="Mace Enchantment Loadout Analysis",
                        include_footprint=False,
                        mace_result=res,
                    ),
                    encoding="utf-8",
                )
            if args.as_json:
                print(json.dumps(res, indent=2))
            elif args.markdown:
                print(format_mace_report(res))
            else:
                print(format_mace_report(res))
        elif args.cmd == "anvil":
            with eng.open_timeline(_workshop_circuit("anvil")) as tl:
                res = tl.use_anvil(
                    (1, 1, 1),
                    _parse_item_arg(args.left),
                    _parse_item_arg(args.right),
                    rename=args.rename,
                    creative=True if args.creative else None,
                )
            if args.as_json:
                print(json.dumps(res, indent=2))
            elif res.get("too_expensive"):
                print(f"Too expensive: {res['xp_level_cost']} levels")
            elif not res.get("result_item"):
                print("No result: these items do not combine")
            else:
                print(
                    f"{res['result_item']} | cost={res['xp_level_cost']} levels | "
                    f"durability={res['result_durability']} | enchants={_format_enchants(res['result_enchants'])} | "
                    f"name={res['result_name']} | repair_cost={res['new_repair_cost']}"
                )
        elif args.cmd == "grindstone":
            with eng.open_timeline(_workshop_circuit("grindstone")) as tl:
                res = tl.use_grindstone((1, 1, 1), _parse_item_arg(args.left), _parse_item_arg(args.right))
            if args.as_json:
                print(json.dumps(res, indent=2))
            elif not res.get("result_item"):
                print("No result: these items do not combine")
            else:
                print(
                    f"{res['result_item']} | xp={res['xp_dropped']} | durability={res['result_durability']} | "
                    f"stripped={_format_enchants(res['stripped_enchants'])} | "
                    f"curses={_format_enchants(res['preserved_curses'])} | repair_cost={res['new_repair_cost']}"
                )
        elif args.cmd == "mount":
            with eng.open_timeline(load_target(args.target)) as tl:
                if args.gt > 0:
                    tl.seek(args.gt)
                res = tl.mount_action(
                    args.entity_id,
                    args.action,
                    power=args.power,
                    armor=args.armor,
                    yaw_deg=args.yaw,
                    passenger_id=args.passenger,
                )
            if args.as_json:
                print(json.dumps(res, indent=2))
            else:
                shown = (
                    "tamed", "temper", "saddled", "has_chest", "horse_armor", "llama_strength", "llama_carpet", "camel_sitting",
                    "jumped_vy", "dash_cooldown", "passenger", "passenger2",
                )
                facts = ", ".join(f"{k}={res[k]}" for k in shown if res.get(k))
                status = "OK" if res.get("ok") else f"REFUSED: {res.get('reason') or 'not possible now'}"
                print(f"[{status}] {res.get('mob_type')} {args.action}: {facts or '--'}")
        elif args.cmd == "leash":
            fence = [int(v) for v in args.fence.replace(" ", ",").split(",") if v] if args.fence else None
            with eng.open_timeline(load_target(args.target)) as tl:
                res = tl.leash_mob(args.entity_id, holder_id=args.holder, fence_pos=fence)
                if res.get("ok") and args.ticks > 0:
                    res["state"] = tl.step(args.ticks)
            if args.as_json:
                print(json.dumps(res, indent=2))
            elif not res.get("ok"):
                print(f"[REFUSED: {res.get('reason')}]")
            else:
                mob = next((e for e in res["state"].get("entities", []) if e.get("id") == args.entity_id), None)
                if mob is None:
                    print(f"[OK] The mob is gone after {args.ticks} game ticks")
                else:
                    held = "still on the lead" if "leash_holder" in mob or "leash_knot" in mob else "the lead snapped"
                    print(f"[OK] After {args.ticks} game ticks at {[round(v, 2) for v in mob['pos']]}, {held}")
        elif args.cmd == "enchant":
            if (args.target is None) != (args.pos is None):
                raise ValueError("--target and --pos go together")
            spot = [int(v) for v in args.pos.replace(" ", ",").split(",") if v] if args.pos else None
            res = eng.enchanting_offers(
                args.item,
                xp_seed=args.xp_seed,
                bookshelves=args.bookshelves,
                version=args.version,
                circuit=load_target(args.target) if args.target else None,
                pos=spot,
            )
            if args.as_json:
                print(json.dumps(res, indent=2))
            else:
                print(f"{res['item']} with {res['bookshelves']} bookshelves, Minecraft {res['version']}")
                for o in res["offers"]:
                    print(
                        f"{o['slot'] + 1}: level {o['level']}, {o['lapis']} lapis, costs {o['levels_spent']} -> "
                        f"{_format_enchants(o['enchants'])}"
                    )
                if not res["matches_game"]:
                    print("This version rolls enchantments differently; levels and odds are right, the exact picks are not.")
        elif args.cmd == "trade":
            opts = {"version": args.version} if args.version else {}
            with eng.open_timeline(load_target(args.target), world_seed=args.world_seed, **opts) as tl:
                if args.offer is None:
                    res = tl.trader_offers(args.entity_id)
                else:
                    res = tl.trader_trade(args.entity_id, args.offer, times=args.times)
            if args.as_json:
                print(json.dumps(res, indent=2))
            elif args.offer is None:
                for i, o in enumerate(res["offers"]):
                    print(
                        f"{i}: {o['buy']['count']}x {o['buy']['item']} -> {o['sell']['count']}x {o['sell']['item']} "
                        f"({o['uses']}/{o['max_uses']} used)"
                    )
            elif not res.get("ok"):
                print(f"[REFUSED: {res.get('reason')}]")
            else:
                o = res["offer"]
                print(
                    f"[OK] {res['times']} trade(s): paid {res['paid']}x {o['buy']['item']}, got {res['received']}x "
                    f"{o['sell']['item']}, {res['xp_dropped']} XP, {o['max_uses'] - o['uses']} left"
                )
        elif args.cmd == "fish":
            pos = [float(v) for v in args.pos.replace(" ", ",").split(",") if v]
            if len(pos) != 3:
                raise ValueError(f"Expected bobber position X,Y,Z; got {args.pos!r}")
            with eng.open_timeline(load_target(args.target), world_seed=args.world_seed) as tl:
                bobber = int(tl.cast_fishing_rod(pos, lure=args.lure, luck_of_the_sea=args.luck)["entity_id"])
                waited = 0
                while waited < args.max_ticks:
                    state = tl.step(1)
                    waited += 1
                    ent = next((e for e in state.get("entities") or [] if e.get("id") == bobber), None)
                    if ent is None:
                        raise ValueError(f"The bobber disappeared after {waited} GT")
                    if int(ent.get("fishing_bite_ticks") or 0) > 0:
                        break
                res = {"waited_gt": waited, **tl.reel_fishing_bobber(bobber)}
            if args.as_json:
                print(json.dumps(res, indent=2))
            else:
                print(
                    f"Waited {waited} GT | biting={res.get('biting')} | open_water={res.get('in_open_water')} | "
                    f"caught={res.get('caught_item')} ({res.get('caught_category')}) | xp={res.get('xp_awarded')} | "
                    f"rod durability -{res.get('durability_cost')}"
                )
        elif args.cmd == "name-mob":
            with eng.open_timeline(load_target(args.target)) as tl:
                res = tl.name_mob(args.entity_id, args.name)
            if args.as_json:
                print(json.dumps(res, indent=2))
            else:
                print(f"Entity {res['entity_id']} is now {res['custom_name']!r} (easter egg: {res['easter_egg'] or 'none'})")
        elif args.cmd == "mujoco-export":
            from .mujoco_bridge import export_mujoco_mjcf, render_mjcf_png
            c = load_target(args.target)
            xml = export_mujoco_mjcf(c)
            Path(args.out_xml).write_text(xml, encoding="utf-8")
            print(f"Exported MuJoCo MJCF XML -> {args.out_xml}")
            if args.out_png:
                render_mjcf_png(xml, camera="iso", out_path=args.out_png)
                print(f"Rendered MuJoCo 3D OpenGL PNG -> {args.out_png}")
        elif args.cmd == "mc-verify":
            import time as _time
            from .mc_server import (
                MinecraftServer,
                MineflayerBot,
                RconClient,
                configure_headed_studio,
                differential_verify_truth_table,
                prep_lab_pad,
                start_window_recording,
                stop_window_recording,
                wait_for_headed_client,
            )
            c = load_target(args.target)
            srv = rcon = bot = rec_proc = None
            try:
                if args.connect_only:
                    rcon = RconClient(args.host, args.rcon_port, args.rcon_password).connect()
                    configure_headed_studio(rcon)
                else:
                    srv = MinecraftServer(mc_port=args.mc_port, rcon_port=args.rcon_port, rcon_password=args.rcon_password)
                    rcon = srv.start()
                if args.with_bot:
                    bot = MineflayerBot(args.host, args.mc_port, username="RedstoneAgent")
                    bot.start_and_connect()
                    rcon.command("gamemode creative RedstoneAgent")
                    rcon.command("tp RedstoneAgent 0 -58 -3")
                    _time.sleep(0.4)
                headed_player = wait_for_headed_client(
                    rcon,
                    player=args.player,
                    timeout_s=args.wait_timeout,
                    mc_host=args.host,
                    mc_port=args.mc_port,
                    launch_client=args.launch_client,
                )
                prep_lab_pad(rcon, (0, -59, 0))
                if args.record:
                    rec_proc = start_window_recording(args.record, window_title=args.window_title)
                    _time.sleep(0.5)
                rep = differential_verify_truth_table(
                    eng,
                    rcon,
                    bot,
                    c,
                    spec=args.spec,
                    settle_ticks=args.settle,
                    headed_player=headed_player,
                    dwell_s=args.dwell,
                )
                print(json.dumps(rep, indent=2))
            finally:
                stop_window_recording(rec_proc)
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
        elif args.cmd == "mc-server":
            import time as _time
            from .mc_server import (
                MinecraftServer,
                MineflayerBot,
                deploy_circuit,
                launch_minecraft_launcher,
                local_connect_addresses,
            )
            srv = MinecraftServer(mc_port=args.mc_port, rcon_port=args.rcon_port, rcon_password=args.rcon_password)
            rcon = bot = None
            try:
                print(f"Starting Minecraft Java 1.21.4 Verification Lab Server on port {args.mc_port} (RCON :{args.rcon_port})...")
                rcon = srv.start()
                if args.deploy:
                    c = load_target(args.deploy)
                    off = deploy_circuit(rcon, c, origin=(0, -59, 0))
                    print(f"Deployed '{c.get('name', args.deploy)}' at origin=(0, -59, 0), offset={off}")
                if args.with_bot:
                    bot = MineflayerBot("127.0.0.1", args.mc_port, username="RedstoneAgent")
                    info = bot.start_and_connect()
                    rcon.command("gamemode creative RedstoneAgent")
                    rcon.command("tp RedstoneAgent 0 -58 -3")
                    print(f"Mineflayer actor joined: {info}")
                if args.launch_client:
                    launched = launch_minecraft_launcher()
                    if launched:
                        print(f"Opened Minecraft Launcher: {launched}")
                addrs = " or ".join(local_connect_addresses(args.mc_port))
                print(f"Server READY! Join {addrs} in your headed Minecraft Java 1.21.4 client, or Ctrl+C to stop.")
                while True:
                    _time.sleep(1.0)
            except KeyboardInterrupt:
                print("\nStopping Minecraft verification server cleanly...")
            finally:
                if bot is not None:
                    bot.close()
                if rcon is not None:
                    rcon.close()
                srv.stop()
        elif args.cmd == "show":
            c = load_target(args.target)
            print(eng.render_ascii(c)["ascii"])
        elif args.cmd == "verify":
            c = load_target(args.target)
            tt = eng.verify_truth_table(c, spec=args.spec, version=args.version)
            out_obj: dict = {"truth_table": tt} if (args.sat or args.hazards or args.tile) else tt
            if args.sat:
                out_obj["sat"] = eng.verify_symbolic_sat(c, spec=args.spec, version=args.version)
            if args.hazards:
                out_obj["hazards"] = eng.verify_hazards(c, version=args.version)
            if args.tile:
                out_obj["tileable"] = eng.verify_tileable(c, stride=tuple(args.tile), version=args.version)
            print(json.dumps(out_obj, indent=2))
        elif args.cmd == "climb":
            c = load_target(args.target)
            res = eng.hill_climb(
                c,
                spec=args.spec,
                objective=args.objective,
                strategy=args.strategy,
                steps=args.steps,
                restarts=args.restarts,
                seed=args.seed,
            )
            best = res["best_circuit"]
            if args.as_json:
                out_json_obj = res if args.include_circuit else {k: v for k, v in res.items() if k != "best_circuit"}
                print(json.dumps(out_json_obj, indent=2))
            else:
                im, bm = res["initial_metrics"], res["best_metrics"]
                print(f"Verified: {bm['verified']} | Evals: {res['evaluations']} in {res['elapsed_ms']:.1f} ms")
                print(f"Volume: {im['volume']} -> {bm['volume']} | Latency: {im['worst_latency_gt']} -> {bm['worst_latency_gt']} GT | Blocks: {im['block_count']} -> {bm['block_count']}")
                print(eng.render_ascii(best)["ascii"])
            if args.out_json:
                Path(args.out_json).write_text(json.dumps(best, indent=2), encoding="utf-8")
            if args.out_litematic:
                export_litematic(best, args.out_litematic)
            if args.out_schem:
                export_sponge_schem(best, args.out_schem)
            if args.out_nbt:
                save_structure_nbt(best, args.out_nbt)
            if args.out_mcfunction:
                Path(args.out_mcfunction).write_text(export_mcfunction(best, include_nbt=True), encoding="utf-8")
            if args.out_html:
                sim = eng.simulate(best, ticks=12, record_frames=True)
                Path(args.out_html).write_text(
                    render_html_viewer(best, frames=sim["frames"], optimization=res),
                    encoding="utf-8",
                )
            if args.out_svg:
                Path(args.out_svg).write_text(render_isometric_svg(best), encoding="utf-8")
        elif args.cmd == "world-logic":
            c = load_target(args.target)
            env = None
            if any(
                x is not None and x is not False
                for x in (
                    args.time_of_day,
                    args.weather,
                    args.dimension,
                    args.slime_chunk,
                    args.nether_fortress,
                    args.ocean_monument,
                    args.light_floor_y,
                    args.random_tick_speed,
                    args.minecart_max_speed,
                    args.world_seed,
                    args.player_pos,
                    args.biome,
                    args.moon_phase,
                    args.witch_hut,
                    args.pillager_outpost,
                )
            ):
                env = dict(c.get("environment") or {})
                if args.time_of_day is not None:
                    env["time_of_day"] = int(args.time_of_day) % 24000
                if args.weather is not None:
                    env["weather"] = args.weather
                if args.dimension is not None:
                    env["dimension"] = args.dimension
                if args.slime_chunk:
                    env["slime_chunk"] = True
                if args.nether_fortress:
                    env["nether_fortress"] = True
                if args.ocean_monument:
                    env["ocean_monument"] = True
                if args.biome is not None:
                    env["biome"] = str(args.biome).strip().lower()
                if args.moon_phase is not None:
                    env["moon_phase"] = int(args.moon_phase) % 8
                if args.witch_hut:
                    env["witch_hut"] = True
                if args.pillager_outpost:
                    env["pillager_outpost"] = True
                if args.light_floor_y is not None:
                    env["light_floor_y"] = int(args.light_floor_y)
                if args.random_tick_speed is not None:
                    env["random_tick_speed"] = int(args.random_tick_speed)
                if args.minecart_max_speed is not None:
                    env["minecart_max_speed"] = float(args.minecart_max_speed)
                if args.world_seed is not None:
                    env["world_seed"] = int(args.world_seed)
                if args.player_pos is not None:
                    env["player_pos"] = list(args.player_pos)
            rep = eng.analyze_world_logic(c, version=args.version, environment=env)
            if args.as_json:
                print(json.dumps(rep, indent=2))
            else:
                e = rep["env"]
                print(
                    f"World-Logic Report [{c.get('name', args.target)}] | version={rep['version']} "
                    f"dim={e['dimension']} time={e['time_of_day']} weather={e['weather']} "
                    f"hostile_light<={rep['hostile_max_block_light']}"
                )
                print(
                    f"  Spawn cells: total={rep['total_spawnable_cells']} | "
                    f"interior={rep['interior_spawn_cells']} | leaks={rep['leak_spawn_cells']} | "
                    f"creeper_only={rep['creeper_only_cells']} | spider_allowed={rep['spider_allowed_cells']}"
                )
                print(
                    f"  Rates: est={rep['estimated_spawns_per_hour']:.1f}/hr | "
                    f"interior={rep['interior_spawns_per_hour']:.1f}/hr | "
                    f"creeper={rep['creeper_spawns_per_hour']:.1f}/hr | "
                    f"avg_LC_span={rep['avg_heightmap_span']:.2f}"
                )
                print(
                    f"  World checks: daylight_detectors={len(rep['daylight_detectors'])} | "
                    f"crops={len(rep['crops'])} | plants={len(rep['plants'])} | "
                    f"fluid_gens={len(rep['fluid_generators'])} | ice_melt_risks={len(rep['ice_melt_risks'])} | "
                    f"copper_blocks={len(rep['copper_oxidation'])}"
                )
                for w in rep.get("warnings", []):
                    print(f"  WARN: {w}")
        elif args.cmd in ("spawn-proof", "world-optimize"):
            c = load_target(args.target)
            env = None
            if any(
                x is not None and x is not False
                for x in (
                    args.time_of_day,
                    args.weather,
                    args.dimension,
                    args.ocean_monument,
                    args.biome,
                    args.moon_phase,
                    args.witch_hut,
                    args.pillager_outpost,
                )
            ):
                env = dict(c.get("environment") or {})
                if args.time_of_day is not None:
                    env["time_of_day"] = int(args.time_of_day) % 24000
                if args.weather is not None:
                    env["weather"] = args.weather
                if args.dimension is not None:
                    env["dimension"] = args.dimension
                if args.ocean_monument:
                    env["ocean_monument"] = True
                if args.biome is not None:
                    env["biome"] = str(args.biome).strip().lower()
                if args.moon_phase is not None:
                    env["moon_phase"] = int(args.moon_phase) % 8
                if args.witch_hut:
                    env["witch_hut"] = True
                if args.pillager_outpost:
                    env["pillager_outpost"] = True
            res = eng.optimize_world_logic(
                c,
                version=args.version,
                environment=env,
                objective=args.objective,
                steps=args.steps,
                seed=args.seed,
                allow_replace_blocks=bool(args.allow_replace_blocks),
            )
            best = res["best_circuit"]
            if args.as_json:
                print(json.dumps({k: v for k, v in res.items() if k != "best_circuit"}, indent=2))
            else:
                isp, bsp = res["initial_spawn_proof"], res["best_spawn_proof"]
                imf, bmf = res["initial_mob_farm"], res["best_mob_farm"]
                print(
                    f"World-Logic Optimize [{res['objective']}] | evals={res['evaluations']} | "
                    f"blocks_changed={res['blocks_changed']}"
                )
                print(
                    f"  Spawn-Proof: dark_cells {isp['spawnable_dark_cells']} -> {bsp['spawnable_dark_cells']} | "
                    f"is_spawn_proof={bsp['is_spawn_proof']} | proof_blocks={bsp['proof_blocks_used']}"
                )
                print(
                    f"  Mob Farm: interior={imf['interior_spawn_cells']}->{bmf['interior_spawn_cells']} | "
                    f"creeper_only={imf['creeper_only_cells']}->{bmf['creeper_only_cells']} | "
                    f"leaks={imf['exterior_leak_cells']}->{bmf['exterior_leak_cells']} | "
                    f"spawns/hr={imf['estimated_spawns_per_hour']:.1f}->{bmf['estimated_spawns_per_hour']:.1f}"
                )
                if isinstance(res.get("initial_crop_layout"), dict) and isinstance(res.get("best_crop_layout"), dict):
                    icl, bcl = res["initial_crop_layout"], res["best_crop_layout"]
                    print(
                        f"  Crop Layout: ripe/hr={icl['ripe_crops_per_hour']:.1f}->{bcl['ripe_crops_per_hour']:.1f} | "
                        f"planted={icl['planted_crops']}->{bcl['planted_crops']} "
                        f"(wheat={bcl['wheat_count']}, carrot={bcl['carrot_count']}, water={bcl['water_count']}) | "
                        f"hydrated={bcl['hydrated_crops']} penalized={bcl['penalized_crops']}"
                    )
                if isinstance(res.get("initial_min_lights"), dict) and isinstance(res.get("best_min_lights"), dict):
                    iml, bml = res["initial_min_lights"], res["best_min_lights"]
                    print(
                        f"  Min Lights: dark_cells={iml['spawnable_dark_cells']}->{bml['spawnable_dark_cells']} | "
                        f"lanterns_placed={bml['lanterns_placed']} | total_lights={bml['total_light_sources']} | "
                        f"is_spawn_proof={bml['is_spawn_proof']}"
                    )
            if args.out_json:
                Path(args.out_json).write_text(json.dumps(best, indent=2), encoding="utf-8")
            if args.out_litematic:
                export_litematic(best, args.out_litematic)
            if args.out_schem:
                export_sponge_schem(best, args.out_schem)
            if args.out_nbt:
                save_structure_nbt(best, args.out_nbt)
            if args.out_mcfunction:
                Path(args.out_mcfunction).write_text(export_mcfunction(best, include_nbt=True), encoding="utf-8")
            if args.out_svg:
                Path(args.out_svg).write_text(render_isometric_svg(best), encoding="utf-8")
            if args.out_html:
                p_wh = Path(args.out_html)
                p_wh.parent.mkdir(parents=True, exist_ok=True)
                p_wh.write_text(render_html_report(best, world_opt_result=res), encoding="utf-8")
        elif args.cmd == "simulate":
            c = load_target(args.target)
            in_map = _parse_kv_inputs(args.input_kv, args.inputs)
            sched = _parse_json_arg(args.schedule, None)
            env_arg = _parse_json_arg(args.environment, None)
            sim = eng.simulate(
                c,
                ticks=args.ticks,
                inputs=in_map,
                schedule=sched,
                version=args.version,
                environment=env_arg,
                world_seed=args.world_seed,
            )
            fc = sim.get("final_circuit") or c
            if args.out_nbt:
                save_structure_nbt(fc, args.out_nbt)
            if args.out_litematic:
                export_litematic(fc, args.out_litematic)
            if args.out_schem:
                export_sponge_schem(fc, args.out_schem, version=args.schem_version)
            if args.out_svg:
                Path(args.out_svg).write_text(render_isometric_svg(fc, gt=args.ticks), encoding="utf-8")
            if args.as_json:
                print(json.dumps(sim, indent=2))
            else:
                print(
                    f"Simulated [{c.get('name', args.target)}] {args.ticks} GT "
                    f"(version={args.version or c.get('version', 'java_1_21')}): "
                    f"outputs={sim.get('outputs', {})} | events={len(sim.get('events') or [])} "
                    f"| entities={len(fc.get('entities') or [])}"
                )
        elif args.cmd == "diff-versions":
            c = load_target(args.target)
            mcp = RedstoneMcpServer(mode="code", engine=eng)
            vers = [v.strip() for v in args.versions.split(",") if v.strip()]
            acts = _parse_json_arg(args.actions, None)
            rep = mcp._rs_api.verify.diff_versions(c, versions=vers, ticks=args.ticks, actions=acts, seed=args.seed)
            if args.as_json:
                print(json.dumps(rep, indent=2))
            else:
                print(rep["summary"])
                for d in rep["diffs"]:
                    status = "MATCH" if d["identical"] else f"DIFF@GT{d['first_diff_gt']}"
                    print(f"  {d['version']:<16} [{status}] {d['explanation']}")
        elif args.cmd == "slice":
            c = load_target(args.target)
            mcp = RedstoneMcpServer(mode="code", engine=eng)
            layers = [int(x.strip()) for x in args.layers.split(",") if x.strip()] if args.layers else None
            acts = _parse_json_arg(args.actions, None)
            rep = mcp._rs_api.viz.slice(
                c,
                axis=args.axis,
                layers=layers,
                gt=args.gt,
                actions=acts,
                version=args.version,
                show_state=not args.no_state,
            )
            if args.as_json:
                print(json.dumps(rep, indent=2))
            else:
                print(rep["ascii"])
        elif args.cmd == "waveform":
            c = load_target(args.target)
            mcp = RedstoneMcpServer(mode="code", engine=eng)
            acts = _parse_json_arg(args.actions, None)
            ports = [p.strip() for p in args.ports.split(",") if p.strip()] if args.ports else None
            rep = mcp._rs_api.timeline.waveform(
                c,
                ticks=args.ticks,
                actions=acts,
                ports=ports,
                include_subticks=not args.no_subticks,
                svg=bool(args.out_svg),
                output_path=args.out_svg,
                version=args.version,
                world_seed=args.world_seed,
            )
            if args.out_vcd:
                vcd_p = Path(args.out_vcd)
                vcd_txt = export_vcd(rep, output_path=vcd_p, timescale=str(args.timescale))
                rep["saved_vcd"] = str(vcd_p.resolve())
                rep["vcd_bytes"] = len(vcd_txt.encode("utf-8"))
            if args.as_json:
                out_wf = dict(rep)
                if args.out_svg:
                    out_wf.pop("svg", None)
                print(json.dumps(out_wf, indent=2))
            else:
                print(rep["ascii"])
                if rep.get("saved_to"):
                    print(f"Saved waveform SVG -> {rep['saved_to']}")
                if rep.get("saved_vcd"):
                    print(f"Saved waveform VCD ({rep['vcd_bytes']} bytes) -> {rep['saved_vcd']}")
        elif args.cmd == "render-svg":
            if not args.target:
                raise ValueError("render-svg requires a target schematic/template unless --vcd-diff EXPECTED ACTUAL is used.")
            c = load_target(args.target)
            mcp = RedstoneMcpServer(mode="code", engine=eng)
            acts = _parse_json_arg(args.actions, None)
            timing_arg = True if args.timing_overlay else None
            if args.netlist:
                rep = mcp._rs_api.viz.netlist_svg(
                    c,
                    width=max(args.width, 720),
                    height=max(args.height, 440),
                    timing=timing_arg,
                    output_path=args.out_svg,
                    attach=False,
                )
            elif args.footprint:
                rep = mcp._rs_api.viz.chunk_footprint_svg(
                    c,
                    world_seed=int(args.world_seed or 0),
                    width=max(args.width, 640),
                    height=max(args.height, 420),
                    version=args.version,
                    output_path=args.out_svg,
                    attach=False,
                )
            elif args.wiring_schematic or args.timing_overlay:
                rep = mcp._rs_api.viz.wiring_schematic(
                    c,
                    gt=args.gt,
                    actions=acts,
                    width=max(args.width, 960),
                    height=max(args.height, 560),
                    timing=timing_arg,
                    version=args.version,
                    world_seed=args.world_seed,
                    output_path=args.out_svg,
                    attach=False,
                )
            elif args.six_view:
                rep = mcp._rs_api.viz.six_view(
                    c,
                    gt=args.gt,
                    actions=acts,
                    light_overlay=args.light_overlay,
                    power_heatmap=args.power_heatmap,
                    attach=False,
                    version=args.version,
                    world_seed=args.world_seed,
                    qc_links=not args.no_qc,
                    show_subticks=args.subticks,
                    layer_min_y=args.layer_min_y,
                    layer_max_y=args.layer_max_y,
                    width=max(args.width, 1200),
                    height=max(args.height, 760),
                    output_path=args.out_svg,
                )
            elif args.bundle:
                rep = mcp._rs_api.viz.inspect_bundle(
                    c,
                    gt=args.gt,
                    actions=acts,
                    light_overlay=args.light_overlay,
                    power_heatmap=args.power_heatmap,
                    attach=False,
                    version=args.version,
                    world_seed=args.world_seed,
                    qc_links=not args.no_qc,
                    show_subticks=args.subticks,
                    width=max(args.width, 960),
                    height=max(args.height, 640),
                    output_path=args.out_svg,
                )
            else:
                rep = mcp._rs_api.sim.render_svg(
                    c,
                    gt=args.gt,
                    actions=acts,
                    rotation=args.rotation,
                    layer_min_y=args.layer_min_y,
                    layer_max_y=args.layer_max_y,
                    show_subticks=args.subticks,
                    qc_links=not args.no_qc,
                    output_path=args.out_svg,
                    version=args.version,
                    world_seed=args.world_seed,
                    width=args.width,
                    height=args.height,
                    projection=args.projection,
                    light_overlay=args.light_overlay,
                    power_heatmap=args.power_heatmap,
                )
            if args.as_json:
                out_s = dict(rep)
                if args.out_svg:
                    out_s.pop("svg", None)
                print(json.dumps(out_s, indent=2))
            elif rep.get("saved_to"):
                print(f"Rendered SVG ({rep['svg_bytes']} bytes) -> {rep['saved_to']}")
            else:
                print(rep["svg"])
        elif args.cmd == "explain":
            c = load_target(args.target)
            mcp = RedstoneMcpServer(mode="code", engine=eng)
            acts = _parse_json_arg(args.actions, None)
            rep = mcp._rs_api.timeline.explain(
                c,
                pos=args.pos,
                gt=args.gt,
                actions=acts,
                max_depth=args.max_depth,
                version=args.version,
                world_seed=args.world_seed,
            )
            if args.as_json:
                print(json.dumps(rep, indent=2))
            else:
                print(rep["explanation"])
        elif args.cmd == "trials":
            c = load_target(args.target)
            trials_obj = _parse_json_arg(args.trials, [])
            if args.seeds:
                mcp = RedstoneMcpServer(mode="code", engine=eng)
                seeds = [int(s.strip()) for s in args.seeds.split(",") if s.strip()]
                trial_one = trials_obj[0] if isinstance(trials_obj, list) and trials_obj else trials_obj
                rep = mcp._rs_api.trials.sweep_seeds(
                    c,
                    trial=trial_one,
                    seeds=seeds,
                    version=args.version or "java_1_21_4",
                    max_threads=args.max_threads,
                )
            else:
                trial_list = trials_obj if isinstance(trials_obj, list) else [trials_obj]
                rep = eng.run_trials(
                    c,
                    trials=trial_list,
                    version=args.version,
                    max_threads=args.max_threads,
                    world_seed=args.world_seed,
                )
            if args.as_json:
                print(json.dumps(rep, indent=2))
            else:
                print(
                    f"Trials [{c.get('name', args.target)}]: {rep.get('passed', 0)}/{rep.get('total', 0)} passed "
                    f"(failed={rep.get('failed', 0)})"
                )
        elif args.cmd == "lint":
            c = load_target(args.target)
            mcp = RedstoneMcpServer(mode="code", engine=eng)
            rep = mcp._rs_api.circuit.lint(c, version=args.version)
            if args.as_json:
                print(json.dumps(rep, indent=2))
            else:
                print(rep["summary"])
                for e in rep.get("errors") or []:
                    print(f"  ERROR [{e.get('code')}]: {e.get('message')}")
                for w in rep.get("warnings") or []:
                    print(f"  WARN  [{w.get('code')}]: {w.get('message')}")
                for pw in rep.get("portability_warnings") or []:
                    print(f"  PORT  [{pw.get('code')}]: {pw.get('message')}")
        elif args.cmd == "convert":
            c = load_target(args.input)
            out_p = Path(args.output)
            ext = out_p.suffix.lower()
            out_p.parent.mkdir(parents=True, exist_ok=True)
            if ext == ".litematic":
                export_litematic(c, out_p)
                fmt = "litematic"
            elif ext == ".schem":
                export_sponge_schem(c, out_p, version=args.schem_version)
                fmt = f"schem_v{args.schem_version}"
            elif ext == ".mcstructure":
                save_mcstructure(c, out_p)
                fmt = "mcstructure"
            elif ext == ".nbt":
                save_structure_nbt(c, out_p)
                fmt = "structure_nbt"
            elif ext == ".json":
                out_p.write_text(json.dumps(c, indent=2), encoding="utf-8")
                fmt = "json"
            elif ext == ".mcfunction":
                out_p.write_text(
                    export_mcfunction(
                        c,
                        include_nbt=not bool(args.no_nbt),
                        compress_fill=bool(args.compress_fill),
                        data_merge=bool(args.data_merge),
                    ),
                    encoding="utf-8",
                )
                fmt = "mcfunction"
            elif ext == ".zip":
                export_datapack(
                    c,
                    out_p,
                    namespace=str(args.namespace),
                    include_nbt=not bool(args.no_nbt),
                    compress_fill=not bool(args.no_compress_fill),
                    mc_version=str(args.mc_version),
                    load_tag=bool(args.load_tag),
                )
                fmt = "datapack"
            else:
                raise ValueError(
                    f"Unsupported output extension '{ext}'. Expected .litematic, .schem, .mcstructure, .nbt, .json, .mcfunction, or .zip."
                )
            rep_conv = {
                "input": str(args.input),
                "output": str(out_p.resolve()),
                "format": fmt,
                "blocks": len(c.get("blocks") or []),
                "bytes": out_p.stat().st_size,
            }
            if fmt == "datapack":
                rep_conv["namespace"] = str(args.namespace)
                rep_conv["mc_version"] = str(args.mc_version)
                rep_conv["pack_format"] = resolve_datapack_pack_format(args.mc_version)
                rep_conv["load_tag"] = bool(args.load_tag)
                rep_conv["compress_fill"] = not bool(args.no_compress_fill)
            if args.as_json:
                print(json.dumps(rep_conv, indent=2))
            else:
                print(f"Converted {args.input} -> {out_p} ({fmt}, {rep_conv['blocks']} blocks, {rep_conv['bytes']} bytes)")
        elif args.cmd == "export":
            c = load_target(args.target)
            out_p = Path(args.out)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            ext = out_p.suffix.lower()
            fmt_req = (args.fmt or "").strip().lower()
            if not fmt_req:
                fmt_req = {
                    ".litematic": "litematic",
                    ".schem": f"schem_v{args.schem_version}",
                    ".mcstructure": "mcstructure",
                    ".nbt": "nbt",
                    ".mcfunction": "mcfunction",
                    ".zip": "datapack",
                    ".svg": "svg",
                    ".html": "html",
                    ".json": "json",
                }.get(ext, "")
            if fmt_req == "litematic":
                export_litematic(c, out_p)
                fmt_out = "litematic"
            elif fmt_req in ("schem", "schem_v2", "schem_v3"):
                sver = 2 if fmt_req == "schem_v2" else (3 if fmt_req == "schem_v3" else int(args.schem_version))
                export_sponge_schem(c, out_p, version=sver)
                fmt_out = f"schem_v{sver}"
            elif fmt_req == "mcstructure":
                save_mcstructure(c, out_p)
                fmt_out = "mcstructure"
            elif fmt_req == "nbt":
                save_structure_nbt(c, out_p)
                fmt_out = "structure_nbt"
            elif fmt_req == "mcfunction":
                ox, oy, oz = _parse_xyz_arg(args.origin)
                pos_orig = _parse_xyz_arg(args.positioned_origin) if args.positioned_origin else None
                out_p.write_text(
                    export_mcfunction(
                        c,
                        origin=(ox, oy, oz),
                        include_nbt=not bool(args.no_nbt),
                        compress_fill=bool(args.compress_fill),
                        data_merge=bool(args.data_merge),
                        absolute=bool(args.absolute),
                        positioned_origin=pos_orig,
                        clear_area=not bool(args.no_clear),
                    ),
                    encoding="utf-8",
                )
                fmt_out = "mcfunction"
            elif fmt_req in ("datapack", "zip"):
                ox, oy, oz = _parse_xyz_arg(args.origin)
                export_datapack(
                    c,
                    out_p,
                    namespace=str(args.namespace),
                    origin=(ox, oy, oz),
                    include_nbt=not bool(args.no_nbt),
                    compress_fill=not bool(args.no_compress_fill),
                    clear_area=not bool(args.no_clear),
                    mc_version=str(args.mc_version),
                    load_tag=bool(args.load_tag),
                )
                fmt_out = "datapack"
            elif fmt_req == "svg":
                out_p.write_text(render_isometric_svg(c), encoding="utf-8")
                fmt_out = "svg"
            elif fmt_req == "html":
                sim = eng.simulate(c, ticks=16, record_frames=True)
                out_p.write_text(render_html_viewer(c, frames=sim.get("frames")), encoding="utf-8")
                fmt_out = "html"
            elif fmt_req in ("report", "html_report"):
                export_html_report(
                    c,
                    out_p,
                    engine=eng,
                    version=str(c.get("version") or "java_1_21_4"),
                )
                fmt_out = "html_report"
            elif fmt_req == "json":
                out_p.write_text(json.dumps(c, indent=2), encoding="utf-8")
                fmt_out = "json"
            else:
                raise ValueError(f"Unsupported export format/extension: {args.fmt or ext!r}")
            rep_exp = {
                "target": str(args.target),
                "output": str(out_p.resolve()),
                "format": fmt_out,
                "blocks": len(c.get("blocks") or []),
                "bytes": out_p.stat().st_size,
            }
            if args.as_json:
                print(json.dumps(rep_exp, indent=2))
            else:
                print(f"Exported {args.target} -> {out_p} ({fmt_out}, {rep_exp['blocks']} blocks, {rep_exp['bytes']} bytes)")
        elif args.cmd == "export-mcfunction":
            c = load_target(args.target)
            ox, oy, oz = _parse_xyz_arg(args.origin)
            pos_orig = _parse_xyz_arg(args.positioned_origin) if args.positioned_origin else None
            mcf_text = export_mcfunction(
                c,
                origin=(ox, oy, oz),
                include_nbt=not bool(args.no_nbt),
                compress_fill=bool(args.compress_fill),
                data_merge=bool(args.data_merge),
                absolute=bool(args.absolute),
                positioned_origin=pos_orig,
                clear_area=not bool(args.no_clear),
            )
            cmd_lines = [ln for ln in mcf_text.splitlines() if ln.strip() and not ln.strip().startswith("#")]
            saved_to = None
            if args.out:
                out_p = Path(args.out)
                out_p.parent.mkdir(parents=True, exist_ok=True)
                out_p.write_text(mcf_text, encoding="utf-8")
                saved_to = str(out_p.resolve())
            if args.as_json:
                print(
                    json.dumps(
                        {
                            "target": str(args.target),
                            "output": saved_to,
                            "origin": [ox, oy, oz],
                            "include_nbt": not bool(args.no_nbt),
                            "compress_fill": bool(args.compress_fill),
                            "data_merge": bool(args.data_merge),
                            "absolute": bool(args.absolute),
                            "positioned_origin": list(pos_orig) if pos_orig is not None else None,
                            "clear_area": not bool(args.no_clear),
                            "command_count": len(cmd_lines),
                            "bytes": len(mcf_text.encode("utf-8")),
                        },
                        indent=2,
                    )
                )
            elif saved_to:
                print(
                    f"Exported .mcfunction -> {saved_to} ({len(cmd_lines)} commands, "
                    f"nbt={not bool(args.no_nbt)}, compress_fill={bool(args.compress_fill)}, "
                    f"data_merge={bool(args.data_merge)})"
                )
            else:
                print(mcf_text, end="")
        elif args.cmd == "export-datapack":
            c = load_target(args.target)
            ox, oy, oz = _parse_xyz_arg(args.origin)
            pack_fmt = resolve_datapack_pack_format(args.mc_version)
            out_p = export_datapack(
                c,
                args.out,
                namespace=str(args.namespace),
                origin=(ox, oy, oz),
                include_nbt=not bool(args.no_nbt),
                compress_fill=not bool(args.no_compress_fill),
                clear_area=not bool(args.no_clear),
                max_commands_per_file=int(args.max_commands),
                mc_version=str(args.mc_version),
                load_tag=bool(args.load_tag),
            )
            with zipfile.ZipFile(out_p, "r") as zf:
                dp_files = sorted(zf.namelist())
            rep_dp = {
                "target": str(args.target),
                "output": str(out_p.resolve()),
                "format": "datapack",
                "namespace": str(args.namespace),
                "mc_version": str(args.mc_version),
                "pack_format": pack_fmt,
                "load_tag": bool(args.load_tag),
                "compress_fill": not bool(args.no_compress_fill),
                "origin": [ox, oy, oz],
                "blocks": len(c.get("blocks") or []),
                "bytes": out_p.stat().st_size,
                "files": dp_files,
            }
            if args.as_json:
                print(json.dumps(rep_dp, indent=2))
            else:
                print(
                    f"Exported Minecraft {args.mc_version} Datapack -> {out_p} "
                    f"(ns={args.namespace}, pack_format={pack_fmt}, {len(dp_files)} files, {rep_dp['bytes']} bytes)"
                )
        elif args.cmd == "diff-vcd":
            c = load_target(args.actual)
            acts = _parse_cli_actions(args.action_specs, args.actions)
            rep_vcd = eng.verify_golden_vcd(
                c,
                args.expected,
                ticks=int(args.ticks) if args.ticks is not None else None,
                actions=acts or None,
                version=args.version,
                world_seed=args.world_seed,
                tolerance_gt=int(args.tolerance_gt),
            )
            if args.as_json:
                print(json.dumps(rep_vcd, indent=2))
            else:
                print(rep_vcd["summary"])
                for mm in rep_vcd["mismatches"][:32]:
                    print(
                        f"  GT {mm['gt']:>4}  {mm['channel']:<16} expected={mm['expected']} actual={mm['actual']}"
                    )
            if not rep_vcd["match"]:
                sys.exit(1)
        elif args.cmd == "nets":
            c = load_target(args.target)
            rep_nets = analyze_redstone_nets(c)
            saved_dot = None
            if args.dot:
                dp = Path(args.dot)
                dp.parent.mkdir(parents=True, exist_ok=True)
                dp.write_text(rep_nets["dot"], encoding="utf-8")
                saved_dot = str(dp.resolve())
                rep_nets["saved_dot"] = saved_dot
            saved_svg = None
            if args.svg:
                sp = Path(args.svg)
                sp.parent.mkdir(parents=True, exist_ok=True)
                net_svg_txt = render_netlist_svg(c)
                sp.write_text(net_svg_txt, encoding="utf-8")
                saved_svg = str(sp.resolve())
                rep_nets["saved_svg"] = saved_svg
                rep_nets["svg_bytes"] = len(net_svg_txt.encode("utf-8"))
            if args.as_json:
                print(json.dumps(rep_nets, indent=2))
            elif args.markdown:
                print(rep_nets["markdown"], end="")
            else:
                st = rep_nets["stats"]
                print(
                    f"Redstone Nets [{rep_nets['circuit']}] | nets={st['net_count']} "
                    f"(wire={st['wire_net_count']}, direct={st['direct_net_count']}) | "
                    f"dust={st['total_dust']} max_len={st['max_wire_length']} "
                    f"max_fanout={st['max_fanout']} dead_wires={st['dead_wire_count']}"
                )
                for n in rep_nets["nets"]:
                    st_lbl = "DEAD_WIRE" if n["dead_wire"] else ("UNDRIVEN" if n["undriven"] else "OK")
                    print(
                        f"  {n['net_id']:<8} {n['kind']:<6} len={n['wire_length']:>2} "
                        f"ss={n['max_signal']:>2}..{n['min_signal']:<2} "
                        f"drivers={len(n['drivers'])} sinks={len(n['sinks'])} [{st_lbl}]"
                    )
                for dw in rep_nets["dead_wire_warnings"]:
                    print(f"  WARN: {dw['message']}")
                if saved_dot:
                    print(f"Saved Graphviz DOT -> {saved_dot}")
                if saved_svg:
                    print(f"Saved Netlist SVG ({rep_nets['svg_bytes']} bytes) -> {saved_svg}")
        elif args.cmd == "footprint":
            c = load_target(args.target)
            eff_ver = str(args.version or c.get("version") or "java_1_21_4")
            rep_fp = circuit_footprint(c, world_seed=int(args.seed), version=eff_ver)
            if args.svg:
                sp_fp = Path(args.svg)
                sp_fp.parent.mkdir(parents=True, exist_ok=True)
                fp_svg_txt = render_chunk_footprint_svg(c, world_seed=int(args.seed), version=eff_ver)
                sp_fp.write_text(fp_svg_txt, encoding="utf-8")
                rep_fp["saved_svg"] = str(sp_fp.resolve())
                rep_fp["svg_bytes"] = len(fp_svg_txt.encode("utf-8"))
            if args.align_out:
                tc_parts = [p.strip() for p in str(args.target_chunk).replace(" ", ",").split(",") if p.strip()]
                if len(tc_parts) != 2:
                    raise ValueError(f"Invalid --target-chunk {args.target_chunk!r}; expected CX,CZ")
                tc = (int(tc_parts[0]), int(tc_parts[1]))
                aligned_c = align_to_chunk(c, target_chunk=tc, mode=str(args.align_mode))
                out_a = Path(args.align_out)
                out_a.parent.mkdir(parents=True, exist_ok=True)
                aext = out_a.suffix.lower()
                if aext == ".litematic":
                    export_litematic(aligned_c, out_a)
                    afmt = "litematic"
                elif aext == ".schem":
                    export_sponge_schem(aligned_c, out_a, version=3)
                    afmt = "schem_v3"
                elif aext == ".mcstructure":
                    save_mcstructure(aligned_c, out_a)
                    afmt = "mcstructure"
                elif aext == ".nbt":
                    save_structure_nbt(aligned_c, out_a)
                    afmt = "structure_nbt"
                elif aext == ".mcfunction":
                    out_a.write_text(export_mcfunction(aligned_c, include_nbt=True), encoding="utf-8")
                    afmt = "mcfunction"
                else:
                    out_a.write_text(json.dumps(aligned_c, indent=2), encoding="utf-8")
                    afmt = "json"
                rep_fp["aligned_output"] = str(out_a.resolve())
                rep_fp["aligned_format"] = afmt
                rep_fp["aligned_mode"] = str(args.align_mode)
                rep_fp["aligned_target_chunk"] = [tc[0], tc[1]]
                rep_fp["aligned_we_offset"] = aligned_c.get("we_offset")
                rep_fp["aligned_footprint"] = circuit_footprint(aligned_c, world_seed=int(args.seed), version=eff_ver)
            if args.as_json:
                print(json.dumps(rep_fp, indent=2))
            else:
                print(
                    f"Chunk Footprint [{rep_fp['circuit']}] | span={rep_fp['chunk_span_str']} "
                    f"chunks={len(rep_fp['chunks'])} slime={len(rep_fp['slime_chunks'])} "
                    f"crossings={rep_fp['crossing_count']} fits_1chunk={rep_fp['fits_single_chunk']}"
                )
                for cr in rep_fp["boundary_crossings"][:32]:
                    print(f"  BORDER: {cr['warning']}")
                if rep_fp.get("aligned_output"):
                    afp = rep_fp["aligned_footprint"]
                    print(
                        f"Aligned -> {rep_fp['aligned_output']} ({rep_fp['aligned_format']}, "
                        f"span={afp['chunk_span_str']}, crossings={afp['crossing_count']})"
                    )
                if rep_fp.get("saved_svg"):
                    print(f"Saved Chunk Footprint SVG ({rep_fp['svg_bytes']} bytes) -> {rep_fp['saved_svg']}")
        elif args.cmd == "find":
            c = load_target(args.target)
            kind_arg = None
            if args.kind:
                kind_arg = args.kind[0] if len(args.kind) == 1 else list(args.kind)
            props_arg: dict = {}
            for kv in args.prop or []:
                if "=" not in kv:
                    raise ValueError(f"Invalid --prop {kv!r}; expected K=V")
                pk, pv = kv.split("=", 1)
                props_arg[pk.strip()] = _parse_scalar_val(pv)
            rep_find = find_blocks(
                c,
                kind=kind_arg,
                props=props_arg or None,
                include_entities=bool(args.include_entities),
            )
            if args.as_json:
                print(json.dumps(rep_find, indent=2))
            else:
                print(
                    f"Found {rep_find['count']} matching blocks "
                    f"(types={rep_find['types_found']}, entities={len(rep_find['entity_matches'])})"
                )
                for m in rep_find["matches"][:64]:
                    print(f"  {m['pos']}  {m['mc_id']}  {m['state']}")
                for em in rep_find["entity_matches"][:32]:
                    print(f"  ENTITY {em.get('pos')}  {em.get('mob') or em.get('type')}  {em}")
        elif args.cmd == "run-until":
            c = load_target(args.target)
            if args.condition:
                cond = _parse_json_arg(args.condition, {})
            elif args.port is not None:
                val = _parse_scalar_val(args.value) if args.value is not None else 1
                cond = {"type": "port", "port": str(args.port), "op": str(args.op), "value": val}
            elif args.block_change is not None:
                cond = {"type": "block_change", "pos": list(_parse_xyz_arg(args.block_change))}
            elif args.block_state is not None:
                pos_s, field_s = args.block_state
                val = _parse_scalar_val(args.value) if args.value is not None else True
                cond = {
                    "type": "block_state",
                    "pos": list(_parse_xyz_arg(pos_s)),
                    "field": str(field_s),
                    "op": str(args.op),
                    "value": val,
                }
            elif args.container_items is not None:
                cond = {
                    "type": "container_items",
                    "pos": list(_parse_xyz_arg(args.container_items)),
                    "op": str(args.op),
                    "count": int(args.count) if args.count is not None else 1,
                    "item": args.item,
                }
            elif args.entity_count is not None:
                cond = {
                    "type": "entity_count",
                    "entity_type": args.entity_type,
                    "op": str(args.op),
                    "count": int(args.entity_count),
                }
            else:
                raise ValueError(
                    "run-until requires one condition: --port, --block-change, --block-state, --container-items, --entity-count, or --condition"
                )
            acts = _parse_cli_actions(args.action_specs, args.actions)
            rep_ru = eng.run_until(
                c,
                condition=cond,
                max_ticks=int(args.max_ticks),
                actions=acts,
                version=args.version,
                world_seed=args.world_seed,
                include_subticks=not bool(args.no_subticks),
            )
            if args.as_json:
                print(json.dumps(rep_ru, indent=2))
            else:
                status = f"MATCHED@GT{rep_ru['trigger_gt']}" if rep_ru["matched"] else f"TIMEOUT({rep_ru['max_ticks']}GT)"
                print(
                    f"run-until [{c.get('name', args.target)}] {status} | "
                    f"outputs={rep_ru['outputs']} | subticks={len(rep_ru['subticks'])} | entities={rep_ru['entity_count']}"
                )
        elif args.cmd == "diff":
            ca = load_target(args.target_a)
            cb = load_target(args.target_b)
            mcp = RedstoneMcpServer(mode="code", engine=eng)
            rep_diff = mcp._rs_api.sim.diff_circuits(ca, cb)
            if args.bom:
                rep_diff["bom_diff"] = diff_bom(ca, cb)
            if args.out_svg:
                svg_p = Path(args.out_svg)
                svg_p.parent.mkdir(parents=True, exist_ok=True)
                svg_text = render_diff_svg(ca, cb)
                svg_p.write_text(svg_text, encoding="utf-8")
                rep_diff["saved_svg"] = str(svg_p.resolve())
                rep_diff["svg_bytes"] = len(svg_text.encode("utf-8"))
            if args.out_patch:
                patch_p = Path(args.out_patch)
                patch_p.parent.mkdir(parents=True, exist_ok=True)
                patch_text = diff_mcfunction_patch(ca, cb, include_nbt=True)
                patch_p.write_text(patch_text, encoding="utf-8")
                patch_cmds = [ln for ln in patch_text.splitlines() if ln.strip() and not ln.strip().startswith("#")]
                rep_diff["saved_patch"] = str(patch_p.resolve())
                rep_diff["patch_commands"] = len(patch_cmds)
                rep_diff["patch_bytes"] = len(patch_text.encode("utf-8"))
            if args.as_json:
                print(json.dumps(rep_diff, indent=2))
            else:
                print(rep_diff["summary"])
                if args.bom and isinstance(rep_diff.get("bom_diff"), dict):
                    bd = rep_diff["bom_diff"]
                    print(
                        f"BOM Delta: blocks={bd['net_block_delta']:+d} "
                        f"stacks={bd['net_stack_delta']:+d} "
                        f"shulker_boxes={bd['shulker_boxes_delta']:+d}"
                    )
                if rep_diff.get("saved_svg"):
                    print(f"Saved diff SVG ({rep_diff['svg_bytes']} bytes) -> {rep_diff['saved_svg']}")
                if rep_diff.get("saved_patch"):
                    print(
                        f"Saved diff patch ({rep_diff['patch_commands']} commands, "
                        f"{rep_diff['patch_bytes']} bytes) -> {rep_diff['saved_patch']}"
                    )
        elif args.cmd == "transform":
            c = load_target(args.target)
            replace_map: dict[str, str] = {}
            for spec in args.replace_specs or []:
                if "=" not in spec:
                    raise ValueError(f"Invalid --replace {spec!r}; expected OLD=NEW")
                old_k, new_v = spec.split("=", 1)
                replace_map[old_k.strip()] = new_v.strip()
            if replace_map:
                c = replace_blocks(c, replace_map)
            if args.rotate:
                c = rotate_circuit(c, degrees=args.rotate)
            if args.mirror:
                c = mirror_circuit(c, axis=args.mirror)
            if args.translate:
                c = translate_circuit(c, args.translate[0], args.translate[1], args.translate[2])
            if args.crop:
                x0, y0, z0, x1, y1, z1 = args.crop
                c = crop_circuit(c, (x0, y0, z0), (x1, y1, z1), normalize_origin=False)
            norm_target: tuple[int, int, int] | None = None
            if args.normalize_origin is not None:
                norm_target = _parse_xyz_arg(args.normalize_origin)
                c = normalize_origin(c, target=norm_target)
            out_p = Path(args.out)
            ext = out_p.suffix.lower()
            out_p.parent.mkdir(parents=True, exist_ok=True)
            if ext == ".litematic":
                export_litematic(c, out_p)
                fmt = "litematic"
            elif ext == ".schem":
                export_sponge_schem(c, out_p, version=args.schem_version)
                fmt = f"schem_v{args.schem_version}"
            elif ext == ".mcstructure":
                save_mcstructure(c, out_p)
                fmt = "mcstructure"
            elif ext == ".nbt":
                save_structure_nbt(c, out_p)
                fmt = "structure_nbt"
            elif ext == ".json":
                out_p.write_text(json.dumps(c, indent=2), encoding="utf-8")
                fmt = "json"
            elif ext == ".mcfunction":
                out_p.write_text(
                    export_mcfunction(c, include_nbt=True, data_merge=bool(args.data_merge)),
                    encoding="utf-8",
                )
                fmt = "mcfunction"
            else:
                raise ValueError(
                    f"Unsupported output extension '{ext}'. Expected .litematic, .schem, .mcstructure, .nbt, .json, or .mcfunction."
                )
            blks = c.get("blocks") or []
            if blks:
                xs = [int(b["pos"][0]) for b in blks]
                ys = [int(b["pos"][1]) for b in blks]
                zs = [int(b["pos"][2]) for b in blks]
                b_bounds = {"min": [min(xs), min(ys), min(zs)], "max": [max(xs), max(ys), max(zs)]}
            else:
                b_bounds = {"min": [0, 0, 0], "max": [0, 0, 0]}
            rep_xf = {
                "input": str(args.target),
                "output": str(out_p.resolve()),
                "format": fmt,
                "rotate": args.rotate,
                "mirror": args.mirror,
                "translate": args.translate,
                "crop": args.crop,
                "replace": replace_map,
                "normalize_origin": list(norm_target) if norm_target is not None else False,
                "we_offset": c.get("we_offset"),
                "blocks": len(blks),
                "bounds": b_bounds,
                "bytes": out_p.stat().st_size,
            }
            if args.as_json:
                print(json.dumps(rep_xf, indent=2))
            else:
                print(
                    f"Transformed {args.target} -> {out_p} ({fmt}, {rep_xf['blocks']} blocks, "
                    f"bounds={b_bounds['min']}..{b_bounds['max']}, {rep_xf['bytes']} bytes)"
                )
        elif args.cmd == "bom":
            c = load_target(args.target)
            rep_bom = circuit_bom(c, by_layer=bool(args.by_layer))
            if args.as_json:
                print(json.dumps(rep_bom, indent=2))
            elif args.markdown:
                print(rep_bom["markdown"], end="")
            else:
                print(
                    f"BOM [{rep_bom['name']}] | blocks={rep_bom['total_blocks']} "
                    f"unique={rep_bom['unique_blocks']} stacks={rep_bom['total_stacks']} "
                    f"shulker_boxes={rep_bom['shulker_boxes']}"
                )
                for row in rep_bom["items"]:
                    print(f"  {row['item']:<28} {row['count']:>6}  ({row['formatted']})")
                if rep_bom["container_items"]:
                    print(f"  Container items ({rep_bom['total_container_items']} total, {rep_bom['container_stacks']} stacks):")
                    for row in rep_bom["container_items"]:
                        print(f"    {row['item']:<26} {row['count']:>6}  ({row['formatted']})")
                if args.by_layer and rep_bom.get("layers"):
                    print("  By Y Layer:")
                    for layer in rep_bom["layers"]:
                        lsum = ", ".join(f"{r['item']}x{r['count']}" for r in layer["items"])
                        print(f"    Y={layer['y']:>3} ({layer['total_blocks']:>3}): {lsum}")
        elif args.cmd == "share-url":
            p_tgt = Path(args.target)
            if p_tgt.exists() and p_tgt.is_file():
                c = load_any_schematic(p_tgt)
                url = studio_url(c, version=args.version, base_url=args.base_url)
                mode = "inline"
            elif args.inline:
                c = eng.get_template(args.target)
                url = studio_url(c, version=args.version, base_url=args.base_url)
                mode = "inline"
            else:
                # Verify template exists before emitting clean ?tpl= permalink
                c = eng.get_template(args.target)
                ver = args.version or c.get("version") or "java_1_21_4"
                url = studio_url(template=args.target, version=ver, base_url=args.base_url)
                mode = "template"
            if args.as_json:
                print(json.dumps({"url": url, "length": len(url), "mode": mode}, indent=2))
            else:
                print(url)
        elif args.cmd == "patch":
            ca = load_target(args.circuit_a)
            cb = load_target(args.circuit_b)
            ox, oy, oz = _parse_xyz_arg(args.origin)
            patch_text = diff_mcfunction_patch(
                ca,
                cb,
                origin=(ox, oy, oz),
                include_nbt=not bool(args.no_nbt),
                data_merge=bool(args.data_merge),
                include_entities=bool(args.include_entities),
                compress_fill=bool(args.compress_fill),
                remove_entities=bool(args.remove_entities),
            )
            cmd_lines = [ln for ln in patch_text.splitlines() if ln.strip() and not ln.strip().startswith("#")]
            saved_patch: str | None = None
            if args.out:
                out_p = Path(args.out)
                out_p.parent.mkdir(parents=True, exist_ok=True)
                out_p.write_text(patch_text, encoding="utf-8")
                saved_patch = str(out_p.resolve())
            applied_to: str | None = None
            applied_blocks: int | None = None
            if args.apply_to:
                patched = apply_mcfunction_patch(ca, patch_text, origin=(ox, oy, oz))
                ap = Path(args.apply_to)
                ap.parent.mkdir(parents=True, exist_ok=True)
                aext = ap.suffix.lower()
                if aext == ".litematic":
                    export_litematic(patched, ap)
                elif aext == ".schem":
                    export_sponge_schem(patched, ap, version=3)
                elif aext == ".mcstructure":
                    save_mcstructure(patched, ap)
                elif aext == ".nbt":
                    save_structure_nbt(patched, ap)
                elif aext == ".mcfunction":
                    ap.write_text(
                        export_mcfunction(patched, include_nbt=True, data_merge=bool(args.data_merge)),
                        encoding="utf-8",
                    )
                else:
                    ap.write_text(json.dumps(patched, indent=2), encoding="utf-8")
                applied_to = str(ap.resolve())
                applied_blocks = len(patched.get("blocks") or [])
            if args.as_json:
                print(
                    json.dumps(
                        {
                            "circuit_a": str(args.circuit_a),
                            "circuit_b": str(args.circuit_b),
                            "origin": [ox, oy, oz],
                            "data_merge": bool(args.data_merge),
                            "include_entities": bool(args.include_entities),
                            "remove_entities": bool(args.remove_entities),
                            "compress_fill": bool(args.compress_fill),
                            "command_count": len(cmd_lines),
                            "bytes": len(patch_text.encode("utf-8")),
                            "output": saved_patch,
                            "applied_to": applied_to,
                            "applied_blocks": applied_blocks,
                            "patch": patch_text,
                        },
                        indent=2,
                    )
                )
            elif saved_patch or applied_to:
                msg = f"Generated .mcfunction patch ({len(cmd_lines)} commands)"
                if saved_patch:
                    msg += f" -> {saved_patch}"
                if applied_to:
                    msg += f" | applied -> {applied_to} ({applied_blocks} blocks)"
                print(msg)
            else:
                print(patch_text, end="")
        elif args.cmd == "apply-patch":
            base_c = load_target(args.base)
            p_pf = Path(args.patch_file)
            if not p_pf.exists():
                raise FileNotFoundError(f"Patch file not found: {p_pf}")
            ox, oy, oz = _parse_xyz_arg(args.origin)
            patched = apply_mcfunction_patch(base_c, p_pf.read_text(encoding="utf-8"), origin=(ox, oy, oz))
            out_p = Path(args.out)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            ext = out_p.suffix.lower()
            if ext == ".litematic":
                export_litematic(patched, out_p)
                fmt = "litematic"
            elif ext == ".schem":
                export_sponge_schem(patched, out_p, version=args.schem_version)
                fmt = f"schem_v{args.schem_version}"
            elif ext == ".mcstructure":
                save_mcstructure(patched, out_p)
                fmt = "mcstructure"
            elif ext == ".nbt":
                save_structure_nbt(patched, out_p)
                fmt = "structure_nbt"
            elif ext == ".mcfunction":
                out_p.write_text(export_mcfunction(patched, include_nbt=True), encoding="utf-8")
                fmt = "mcfunction"
            elif ext == ".json":
                out_p.write_text(json.dumps(patched, indent=2), encoding="utf-8")
                fmt = "json"
            else:
                raise ValueError(
                    f"Unsupported output extension '{ext}'. Expected .litematic, .schem, .mcstructure, .nbt, .mcfunction, or .json."
                )
            rep_ap = {
                "base": str(args.base),
                "patch_file": str(p_pf.resolve()),
                "output": str(out_p.resolve()),
                "format": fmt,
                "origin": [ox, oy, oz],
                "blocks": len(patched.get("blocks") or []),
                "entities": len(patched.get("entities") or []),
                "inventories": len(patched.get("inventories") or []),
                "bytes": out_p.stat().st_size,
            }
            if args.as_json:
                print(json.dumps(rep_ap, indent=2))
            else:
                print(
                    f"Applied patch {p_pf.name} onto {args.base} -> {out_p} "
                    f"({fmt}, {rep_ap['blocks']} blocks, {rep_ap['bytes']} bytes)"
                )
        elif args.cmd == "delay-matrix":
            c = load_target(args.target)
            an_lvls = None
            if args.analog_levels:
                an_lvls = [int(x.strip()) for x in str(args.analog_levels).split(",") if x.strip()]
            rep_dm = eng.propagation_matrix(
                c,
                max_inputs=int(args.max_inputs),
                settle_ticks=int(args.settle),
                version=args.version,
                transition_matrix=bool(args.transitions),
                analog_levels=an_lvls,
            )
            if args.as_json:
                print(json.dumps(rep_dm, indent=2))
            elif args.markdown:
                print(rep_dm["markdown"], end="")
            else:
                in_ns = rep_dm["input_names"]
                out_ns = rep_dm["output_names"]
                extra_tm = ""
                if rep_dm.get("transition_matrix"):
                    tm = rep_dm["transition_matrix"]
                    extra_tm = f" t_PLH={tm['t_PLH']} GT t_PHL={tm['t_PHL']} GT tr_hazards={tm['transition_hazard_count']}"
                print(
                    f"Delay Matrix [{rep_dm['circuit']}] ({rep_dm['version']}) | "
                    f"vectors={rep_dm['total_vectors']} critical_path={rep_dm['critical_path_gt']} GT "
                    f"min_latency={rep_dm['min_latency_gt']} GT glitches={rep_dm['glitch_vectors']}{extra_tm}"
                )
                hdr = "  " + "  ".join(f"{n:>4}" for n in in_ns) + "  |  " + "  ".join(f"{n:>4}" for n in out_ns) + "  | Settle  Status"
                print(hdr)
                for vec in rep_dm["vectors"]:
                    ins_s = "  ".join(f"{int(vec['inputs'].get(n, 0)):>4}" for n in in_ns)
                    outs_s = "  ".join(f"{int(vec['outputs'].get(n, 0)):>4}" for n in out_ns)
                    st_s = "CLEAN" if not vec["hazards"] else f"GLITCH({len(vec['hazards'])})"
                    print(f"  {ins_s}  |  {outs_s}  | {int(vec['settle_gt']):>3} GT  {st_s}")
        elif args.cmd == "report":
            c = load_target(args.target)
            cb = load_target(args.compare) if args.compare else None
            eff_ver = str(args.version or c.get("version") or "java_1_21_4")
            acts = _parse_json_arg(args.actions, None)
            bms = _parse_json_arg(args.bookmarks, None)
            html_text = render_html_report(
                c,
                engine=eng,
                version=eff_ver,
                spec=args.spec,
                ticks=int(args.ticks),
                actions=acts,
                versions=args.versions,
                include_world_logic=bool(args.world_logic),
                title=args.title,
                circuit_b=cb,
                power_heatmap=bool(args.heatmap),
                bookmarks=bms if isinstance(bms, list) else None,
                include_delay_matrix=bool(args.delay_matrix),
            )
            saved_to = None
            if args.out:
                out_p = Path(args.out)
                out_p.parent.mkdir(parents=True, exist_ok=True)
                out_p.write_text(html_text, encoding="utf-8")
                saved_to = str(out_p.resolve())
            if args.as_json:
                print(
                    json.dumps(
                        {
                            "target": str(args.target),
                            "compare": str(args.compare) if args.compare else None,
                            "circuit": str(c.get("name") or args.target),
                            "version": eff_ver,
                            "versions": args.versions,
                            "spec": args.spec,
                            "world_logic": bool(args.world_logic),
                            "power_heatmap": bool(args.heatmap),
                            "delay_matrix": bool(args.delay_matrix),
                            "bookmarks": len(bms) if isinstance(bms, list) else 0,
                            "output": saved_to,
                            "bytes": len(html_text.encode("utf-8")),
                        },
                        indent=2,
                    )
                )
            elif saved_to:
                print(f"Generated offline HTML engineering report ({len(html_text.encode('utf-8'))} bytes) -> {saved_to}")
            else:
                print(html_text, end="")
        elif args.cmd == "inject-region":
            c_inj = load_target(args.target)
            rep_inj = inject_region_mca(
                c_inj,
                args.world_dir,
                origin=(int(args.origin[0]), int(args.origin[1]), int(args.origin[2])),
                preserve_existing=not bool(args.overwrite),
                data_version=int(args.data_version),
            )
            if args.as_json:
                print(json.dumps(rep_inj, indent=2))
            else:
                print(
                    f"Injected {rep_inj['block_count']} block(s), {rep_inj['block_entity_count']} BE(s), "
                    f"{rep_inj['entity_count']} entity(s) at origin={rep_inj['origin']} -> "
                    f"{len(rep_inj['files_written'])} file(s), {len(rep_inj['chunks_written'])} chunk(s)"
                )
        elif args.cmd == "timing":
            c_sta = load_target(args.target)
            rep_sta = analyze_timing_paths(c_sta, target_gt=args.target_gt)
            if args.out_html:
                out_hp = Path(args.out_html)
                out_hp.parent.mkdir(parents=True, exist_ok=True)
                out_hp.write_text(render_html_report(c_sta), encoding="utf-8")
            if args.as_json:
                print(json.dumps(rep_sta, indent=2))
            elif args.sta_md:
                print(sta_markdown(rep_sta))
            else:
                print(rep_sta["summary"])
                for oname_s, max_gt_s in sorted((rep_sta.get("max_arrival_gt") or {}).items()):
                    min_gt_s = (rep_sta.get("min_arrival_gt") or {}).get(oname_s, max_gt_s)
                    print(f"  output {oname_s}: min={min_gt_s} GT max={max_gt_s} GT")
                for sw_s in rep_sta.get("reconvergent_skew_warnings") or []:
                    print(f"  [SKEW] {sw_s['message']}")
            if args.target_gt is not None and not rep_sta.get("meets_timing", True):
                sys.exit(1)
        elif args.cmd == "test-dir":
            rep = batch_test_files(
                args.target,
                engine=eng,
                pattern=args.glob,
                recursive=bool(args.recursive),
                version=args.version,
                run_lint=bool(args.lint),
                cross_version=bool(args.cross_version),
                trials_suffix=args.trials_suffix,
                max_threads=int(args.max_threads),
                fail_fast=bool(args.fail_fast),
                disallow_loops=bool(args.check_loops),
                max_push_violations=0 if args.check_push_chains else None,
                max_critical_path_gt=int(args.max_critical_path_gt) if args.max_critical_path_gt is not None else None,
            )
            if args.junit_xml:
                xp = Path(args.junit_xml)
                xp.parent.mkdir(parents=True, exist_ok=True)
                xp.write_text(format_batch_junit_xml(rep), encoding="utf-8")
            if args.out_json is not None:
                if args.out_json == "-":
                    print(json.dumps(rep, indent=2))
                else:
                    jp = Path(args.out_json)
                    jp.parent.mkdir(parents=True, exist_ok=True)
                    jp.write_text(json.dumps(rep, indent=2), encoding="utf-8")
                    print(rep["summary"])
            else:
                for item in rep["results"]:
                    st = "PASS" if item["passed"] else "FAIL"
                    extra = f" — {'; '.join(item['failures'])}" if item["failures"] else ""
                    print(f"[{st}] {item['name']:<32} ({item['block_count']} blocks, {item['elapsed_ms']:.1f} ms){extra}")
                print(rep["summary"])
            if not rep["passed"]:
                sys.exit(1)
        elif args.cmd == "jit-bench":
            c = load_target(args.target)
            rep = eng.jit_benchmark(c, ticks=args.ticks)
            print(json.dumps(rep, indent=2))
        elif args.cmd == "decompile":
            c = load_target(args.target)
            rep = eng.decompile_circuit(c, version=args.version)
            text = json.dumps(rep, indent=2) if args.lang == "json" else rep["code"][args.lang]
            if args.out:
                Path(args.out).write_text(text, encoding="utf-8")
                print(f"Wrote {args.lang} ({len(text)} chars) to {args.out}")
            else:
                print(text)


if __name__ == "__main__":
    main()
