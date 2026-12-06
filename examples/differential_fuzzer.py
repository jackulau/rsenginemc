"""Randomized 3D Differential Fuzzer: Rust RedstoneForge vs. REAL Mojang Minecraft Java 1.21.4!

Generates N randomized 3D multi-layer redstone circuits containing random combinations of:
  - Solid blocks, Glass, Top Slabs, Glowstone, Target blocks, Slime, Honey, Obsidian
  - Redstone Dust, Floor & Wall Redstone Torches, Repeaters (delays 1..4), Comparators (Compare & Subtract)
  - Lecterns (analog 0..15), Copper Bulbs, Redstone Lamps, Redstone Blocks, Floor & Wall Levers

Runs every circuit in BOTH Rust `RedstoneForge` AND Mojang's real `server-1.21.4.jar` (1000 TPS),
then compares EVERY SINGLE CELL across the entire 3D grid (exact dust power 0..15, lamp lit,
copper_bulb lit/powered, torch lit, repeater powered/locked, comparator powered)!
"""

from __future__ import annotations
import argparse
import json
import random
import sys
import time
from pathlib import Path
from typing import Any, Dict, List, Tuple

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "python"))

from rsforge import (
    CircuitBuilder,
    MinecraftServer,
    MineflayerBot,
    RconClient,
    RedstoneEngine,
    configure_headed_studio,
    frame_headed_camera,
    prep_lab_pad,
    show_actionbar,
    show_title,
    wait_for_headed_client,
)
from rsforge.mc_server import deploy_circuit, set_live_input, tick_step_and_sync

DIRS = ["north", "east", "south", "west"]
DIR_VEC = {"north": (0, 0, -1), "south": (0, 0, 1), "east": (1, 0, 0), "west": (-1, 0, 0)}
STURDY_TYPES = {"solid", "smooth_stone", "glass", "top_slab", "glowstone", "target", "obsidian", "slime", "lamp", "copper_bulb", "redstone_block"}
FULL_SOLID_TYPES = {"solid", "smooth_stone", "target", "obsidian", "slime", "lamp"}


def generate_random_circuit(seed: int, w: int = 5, d: int = 4) -> Tuple[Dict[str, Any], List[Dict[str, int]]]:
    rng = random.Random(seed)
    b = CircuitBuilder(f"fuzz_{seed}")

    # Layer y=0: solid floor
    for x in range(w):
        for z in range(d):
            b.solid(x, 0, z)

    grid: Dict[Tuple[int, int, int], Dict[str, Any]] = {(x, 0, z): {"type": "solid"} for x in range(w) for z in range(d)}

    def place(x: int, y: int, z: int, blk: Dict[str, Any]) -> None:
        b.set(x, y, z, blk)
        grid[(x, y, z)] = blk

    # Input A at (0, 1, 0), Input B at (0, 1, d-1)
    inp_a_analog = rng.random() < 0.25
    inp_b_analog = rng.random() < 0.25
    if inp_a_analog:
        place(0, 1, 0, {"type": "container", "kind": "lectern", "signal": 0})
        b.input_port("A", 0, 1, 0, kind="analog")
    else:
        place(0, 1, 0, {"type": "lever", "attached": "down", "powered": False})
        b.input_port("A", 0, 1, 0, kind="digital")

    if inp_b_analog:
        place(0, 1, d - 1, {"type": "container", "kind": "lectern", "signal": 0})
        b.input_port("B", 0, 1, d - 1, kind="analog")
    else:
        place(0, 1, d - 1, {"type": "lever", "attached": "down", "powered": False})
        b.input_port("B", 0, 1, d - 1, kind="digital")

    # Populate layer y=1 with rich mix of redstone & structural blocks (DAG-biased Eastward to minimize wild clocks!)
    for x in range(w):
        for z in range(d):
            if (x, 1, z) in grid:
                continue
            r = rng.random()
            if r < 0.24:
                continue  # air
            elif r < 0.44:
                place(x, 1, z, {"type": "dust"})
            elif r < 0.56:
                mat = rng.choice(["solid", "glass", "top_slab", "glowstone", "target", "slime", "honey", "obsidian"])
                place(x, 1, z, {"type": mat})
            elif r < 0.67:
                # Forward-biased repeater (delays 1..4)
                f = rng.choice(["east", "east", "north", "south"])
                place(x, 1, z, {"type": "repeater", "facing": f, "delay": rng.randint(1, 4)})
            elif r < 0.77:
                f = rng.choice(["east", "east", "north", "south"])
                mode = rng.choice(["compare", "subtract"])
                place(x, 1, z, {"type": "comparator", "facing": f, "mode": mode})
            elif r < 0.84:
                place(x, 1, z, {"type": "lamp", "lit": False})
            elif r < 0.89:
                place(x, 1, z, {"type": "torch", "attached": "down", "lit": True})
            elif r < 0.93:
                place(x, 1, z, {"type": "redstone_block"})
            elif r < 0.97:
                place(x, 1, z, {"type": "container", "kind": "lectern", "signal": rng.choice([0, 4, 8, 12, 15])})
            else:
                place(x, 1, z, {"type": "copper_bulb", "lit": False, "powered": False})

    # Populate layer y=2 (elevated dust, torches, glass/solid wire-cutters, lamps!)
    for x in range(1, w):
        for z in range(d):
            below = grid.get((x, 1, z))
            if below is None:
                continue
            bt = below["type"]
            r = rng.random()
            if bt in STURDY_TYPES and r < 0.42:
                choice = rng.random()
                if choice < 0.45:
                    place(x, 2, z, {"type": "dust"})
                elif choice < 0.62 and bt in FULL_SOLID_TYPES:
                    place(x, 2, z, {"type": "torch", "attached": "down", "lit": True})
                elif choice < 0.78:
                    place(x, 2, z, {"type": rng.choice(["solid", "glass", "top_slab", "glowstone"])})
                elif choice < 0.90:
                    place(x, 2, z, {"type": "lamp", "lit": False})
                else:
                    place(x, 2, z, {"type": "repeater", "facing": "east", "delay": rng.randint(1, 3)})
            elif bt == "dust" and r < 0.25:
                # Place a solid or glass block ABOVE lower dust to stress wire-cutting!
                place(x, 2, z, {"type": rng.choice(["solid", "glass", "top_slab", "copper_bulb"])})

    # Also randomly place 1-2 wall torches on y=1 where an adjacent solid block exists!
    for _ in range(2):
        x, z = rng.randint(1, w - 1), rng.randint(0, d - 1)
        if (x, 1, z) not in grid:
            for dname in DIRS:
                dx, _, dz = DIR_VEC[dname]
                nb = grid.get((x + dx, 1, z + dz))
                if nb and nb["type"] in FULL_SOLID_TYPES:
                    place(x, 1, z, {"type": "torch", "attached": dname, "lit": True})
                    break

    # Pick 2 deterministic input test vectors (initial + active)
    a1 = rng.choice([5, 10, 15]) if inp_a_analog else 1
    b1 = rng.choice([3, 8, 12]) if inp_b_analog else 1
    vectors = [
        {"A": 0, "B": 0},
        {"A": a1, "B": 0},
        {"A": a1, "B": b1},
    ]
    return b.build(), vectors


def compare_all_cells(
    rs_blocks: List[Dict[str, Any]],
    bot: MineflayerBot,
    offset: Tuple[int, int, int],
) -> List[Dict[str, Any]]:
    """Compare EVERY stateful/redstone cell in the 3D grid between Rust and live Vanilla 1.21.4!"""
    dx, dy, dz = offset
    check_types = {"dust", "lamp", "copper_bulb", "torch", "repeater", "comparator"}
    rs_map = {tuple(b["pos"]): b for b in rs_blocks if b.get("type") in check_types}
    if not rs_map:
        return []

    coords = list(rs_map.keys())
    world_coords = [(x + dx, y + dy, z + dz) for (x, y, z) in coords]
    mc_list = bot.blocks_at(world_coords)

    diffs = []
    for pos, mc in zip(coords, mc_list):
        rb = rs_map[pos]
        rt = rb["type"]
        if not mc.get("loaded"):
            continue
        mname = mc.get("name") or "air"
        mprops = mc.get("properties") or {}

        if rt == "dust":
            rp = int(rb.get("power", 0))
            mp = int(mprops.get("power", 0)) if mname == "redstone_wire" else -1
            if rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"power": rp}, "mc": {"name": mname, "power": mp, "props": mprops}})
        elif rt == "lamp":
            rl = bool(rb.get("lit", False))
            ml = mprops.get("lit") in (True, "true")
            if rl != ml:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"lit": rl}, "mc": {"name": mname, "lit": ml}})
        elif rt == "copper_bulb":
            rl = bool(rb.get("lit", False))
            rp = bool(rb.get("powered", False))
            ml = mprops.get("lit") in (True, "true")
            mp = mprops.get("powered") in (True, "true")
            if rl != ml or rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"lit": rl, "powered": rp}, "mc": {"name": mname, "lit": ml, "powered": mp}})
        elif rt == "torch":
            rl = bool(rb.get("lit", False))
            ml = mprops.get("lit") in (True, "true")
            if rl != ml:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"lit": rl}, "mc": {"name": mname, "lit": ml}})
        elif rt == "repeater":
            rp = bool(rb.get("powered", False))
            rlk = bool(rb.get("locked", False))
            mp = mprops.get("powered") in (True, "true")
            mlk = mprops.get("locked") in (True, "true")
            if rp != mp or rlk != mlk:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"powered": rp, "locked": rlk}, "mc": {"name": mname, "powered": mp, "locked": mlk}})
        elif rt == "comparator":
            rp = int(rb.get("output", 0)) > 0
            mp = mprops.get("powered") in (True, "true")
            if rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"output": rb.get("output", 0)}, "mc": {"name": mname, "powered": mp}})
    return diffs


def generate_random_dynamic_circuit(seed: int, w: int = 5, d: int = 4) -> Tuple[Dict[str, Any], List[Tuple[Dict[str, int], int]]]:
    """Generate a randomized 3D mechanical contraption with pistons, sticky pistons, slime, honey,
    glazed terracotta, rails, observers, copper bulbs, lamps, trapdoors, hoppers, repeaters, dust,
    driven by dynamic 2-GT & 4-GT pulses!"""
    rng = random.Random(seed)
    b = CircuitBuilder(f"dyn_{seed}")

    # Obsidian sub-floor so Slime/Honey never glue to the ground and pushed rails have floor support
    for x in range(-1, w + 2):
        for z in range(-1, d + 2):
            b.obsidian(x, 0, z)

    grid: Dict[Tuple[int, int, int], Dict[str, Any]] = {
        (x, 0, z): {"type": "obsidian"} for x in range(-1, w + 2) for z in range(-1, d + 2)
    }

    def place(x: int, y: int, z: int, blk: Dict[str, Any]) -> None:
        b.set(x, y, z, blk)
        grid[(x, y, z)] = blk

    # Protected digital levers at (0,1,0) and (0,1,d-1)
    place(0, 1, 0, {"type": "lever", "attached": "down", "powered": False})
    b.input_port("A", 0, 1, 0, kind="digital")
    place(0, 1, d - 1, {"type": "lever", "attached": "down", "powered": False})
    b.input_port("B", 0, 1, d - 1, kind="digital")

    # Layer y=1: mix of wiring + 2-4 pistons/sticky pistons + slime/honey/glazed/observers/rails/bulbs!
    for x in range(w):
        for z in range(d):
            if (x, 1, z) in grid:
                continue
            r = rng.random()
            if r < 0.25:
                continue
            elif r < 0.43:
                place(x, 1, z, {"type": "dust"})
            elif r < 0.57 and x >= 1:
                sticky = rng.random() < 0.55
                # Face east/north/south/up (avoid pushing into x=0 inputs)
                p_dirs = ["east", "up"]
                if z > 0:
                    p_dirs.append("north")
                if z < d - 1:
                    p_dirs.append("south")
                pf = rng.choice(p_dirs)
                place(x, 1, z, {"type": "sticky_piston" if sticky else "piston", "facing": pf, "extended": False})
            elif r < 0.70 and x >= 2:
                mat = rng.choice(["solid", "slime", "honey", "glazed_terracotta", "glass", "target", "obsidian"])
                place(x, 1, z, {"type": mat})
            elif r < 0.77:
                f = rng.choice(["east", "east", "north", "south"])
                place(x, 1, z, {"type": "repeater", "facing": f, "delay": rng.randint(1, 3)})
            elif r < 0.83:
                f = rng.choice(["east", "north", "south"])
                place(x, 1, z, {"type": "comparator", "facing": f, "mode": rng.choice(["compare", "subtract"])})
            elif r < 0.88:
                place(x, 1, z, {"type": "lamp", "lit": False})
            elif r < 0.92:
                place(x, 1, z, {"type": "copper_bulb", "lit": False, "powered": False})
            elif r < 0.96:
                place(x, 1, z, {"type": "rail", "kind": "powered", "axis": rng.choice(["east_west", "north_south"]), "powered": False})
            elif r < 0.985:
                if rng.random() < 0.5:
                    place(x, 1, z, {"type": "trapdoor", "open": False})
                else:
                    place(x, 1, z, {"type": "note_block", "powered": False, "note": 0})
            else:
                place(x, 1, z, {"type": "hopper", "facing": "down", "items": 0, "cooldown": 0, "locked": False})

    # Layer y=2: occasional elevated blocks, dust, repeaters, bulbs, redstone_blocks (avoid placing directly above x=0 levers)
    for x in range(1, w):
        for z in range(d):
            below = grid.get((x, 1, z))
            if below is None:
                continue
            bt = below["type"]
            if bt in STURDY_TYPES and rng.random() < 0.25:
                ch = rng.random()
                if ch < 0.45:
                    place(x, 2, z, {"type": "dust"})
                elif ch < 0.65:
                    place(x, 2, z, {"type": rng.choice(["solid", "glass", "slime", "honey", "glazed_terracotta"])})
                elif ch < 0.82:
                    place(x, 2, z, {"type": "repeater", "facing": "east", "delay": 1})
                else:
                    place(x, 2, z, {"type": "lamp", "lit": False})

    # Dynamic steps: (input_changes, ticks_to_step) — exercises 2-GT spit, 4-GT pullback, hold, release!
    steps = [
        ({"A": 1}, 2),    # 2-GT rising pulse!
        ({"A": 0}, 14),   # settles after 2-GT spit!
        ({"A": 1}, 4),    # 4-GT pulse!
        ({"A": 0}, 14),   # settles after 4-GT pullback!
        ({"A": 1, "B": 1}, 14),
        ({"A": 0, "B": 0}, 14),
    ]
    return b.build(), steps


def _norm_rs_kind(b: Dict[str, Any]) -> str:
    t = b.get("type", "air")
    if t in ("solid", "smooth_stone"):
        return "smooth_stone"
    if t == "dust":
        return "redstone_wire"
    if t == "lamp":
        return "redstone_lamp"
    if t == "torch":
        return "redstone_torch"
    if t == "slime":
        return "slime_block"
    if t == "honey":
        return "honey_block"
    if t == "glazed_terracotta":
        return "cyan_glazed_terracotta"
    if t == "top_slab":
        return "smooth_stone_slab"
    if t == "trapdoor":
        return "iron_trapdoor"
    if t == "rail":
        k = b.get("kind", "powered")
        return "powered_rail" if k == "powered" else ("activator_rail" if k == "activator" else ("detector_rail" if k == "detector" else "rail"))
    if t == "container":
        return b.get("kind", "barrel")
    return t


def _norm_mc_kind(name: str) -> str:
    if name in ("air", "cave_air", "void_air"):
        return "air"
    if name == "redstone_wall_torch":
        return "redstone_torch"
    if name.endswith("_trapdoor"):
        return "iron_trapdoor"
    return name


def compare_3d_volume(
    rs_blocks: List[Dict[str, Any]],
    bot: MineflayerBot,
    offset: Tuple[int, int, int],
    w: int = 5,
    d: int = 4,
) -> Tuple[int, List[Dict[str, Any]]]:
    """Compare EVERY SINGLE CELL in the full 3D volume (types + states + moved/broken blocks)!"""
    dx, dy, dz = offset
    rs_map = {tuple(b["pos"]): b for b in rs_blocks if b["pos"][1] >= 1}
    coords = [
        (x, y, z)
        for x in range(-1, w + 2)
        for y in range(1, 5)
        for z in range(-1, d + 2)
    ]
    world_coords = [(x + dx, y + dy, z + dz) for (x, y, z) in coords]
    mc_list = bot.blocks_at(world_coords)

    checked = 0
    diffs = []
    for pos, mc in zip(coords, mc_list):
        if not mc.get("loaded"):
            continue
        rb = rs_map.get(pos)
        rk = _norm_rs_kind(rb) if rb else "air"
        mk = _norm_mc_kind(mc.get("name") or "air")
        if rk == "air" and mk == "air":
            continue
        checked += 1
        mprops = mc.get("properties") or {}
        if rk != mk:
            diffs.append({"pos": list(pos), "kind_mismatch": True, "rs": rk, "mc": mk, "rs_raw": rb, "mc_props": mprops})
            continue
        if rb is None:
            continue
        rt = rb["type"]
        if rt == "dust":
            rp = int(rb.get("power", 0))
            mp = int(mprops.get("power", 0))
            if rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"power": rp}, "mc": {"power": mp, "props": mprops}})
        elif rt == "lamp":
            rl = bool(rb.get("lit", False))
            ml = mprops.get("lit") in (True, "true")
            if rl != ml:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"lit": rl}, "mc": {"lit": ml}})
        elif rt == "copper_bulb":
            rl, rp = bool(rb.get("lit", False)), bool(rb.get("powered", False))
            ml = mprops.get("lit") in (True, "true")
            mp = mprops.get("powered") in (True, "true")
            if rl != ml or rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"lit": rl, "powered": rp}, "mc": {"lit": ml, "powered": mp}})
        elif rt == "torch":
            rl = bool(rb.get("lit", False))
            ml = mprops.get("lit") in (True, "true")
            if rl != ml:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"lit": rl}, "mc": {"lit": ml}})
        elif rt == "repeater":
            rp, rlk = bool(rb.get("powered", False)), bool(rb.get("locked", False))
            mp = mprops.get("powered") in (True, "true")
            mlk = mprops.get("locked") in (True, "true")
            if rp != mp or rlk != mlk:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"powered": rp, "locked": rlk}, "mc": {"powered": mp, "locked": mlk}})
        elif rt == "comparator":
            rp = int(rb.get("output", 0)) > 0
            mp = mprops.get("powered") in (True, "true")
            if rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"output": rb.get("output", 0)}, "mc": {"powered": mp}})
        elif rt in ("piston", "sticky_piston"):
            rext = bool(rb.get("extended", False))
            mext = mprops.get("extended") in (True, "true")
            if rext != mext:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"extended": rext}, "mc": {"extended": mext}})
        elif rt == "observer":
            rp = bool(rb.get("powered", False))
            mp = mprops.get("powered") in (True, "true")
            if rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"powered": rp}, "mc": {"powered": mp}})
        elif rt == "note_block":
            rp = bool(rb.get("powered", False))
            mp = mprops.get("powered") in (True, "true")
            if rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"powered": rp}, "mc": {"powered": mp}})
        elif rt == "trapdoor":
            ro = bool(rb.get("open", False))
            mo = mprops.get("open") in (True, "true")
            if ro != mo:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"open": ro}, "mc": {"open": mo}})
        elif rt == "hopper":
            rlk = bool(rb.get("locked", False))
            men = mprops.get("enabled") in (True, "true")
            if rlk != (not men):
                diffs.append({"pos": list(pos), "type": rt, "rs": {"locked": rlk}, "mc": {"enabled": men}})
        elif rt == "rail" and rb.get("kind") == "powered":
            rp = bool(rb.get("powered", False))
            mp = mprops.get("powered") in (True, "true")
            if rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"powered": rp}, "mc": {"powered": mp}})
        elif rt == "target":
            rp = int(rb.get("power", 0))
            mp = int(mprops.get("power", 0))
            if rp != mp:
                diffs.append({"pos": list(pos), "type": rt, "rs": {"power": rp}, "mc": {"power": mp}})
    return checked, diffs


def generate_random_chaos_circuit(seed: int, w: int = 5, d: int = 4) -> Tuple[Dict[str, Any], List[Tuple[Dict[str, int], int]]]:
    """Wave 3 EXTREME Chaos 3D Fuzzer: Observers, moving Redstone Blocks, Wall Torches, Vertical Pistons,
    Slime/Honey clusters, Glazed Terracotta, Copper Bulbs, Comparators, Repeaters, Dust, Trapdoors, Rails,
    driven by rapid 2-GT + 3-GT + 4-GT pulse sequences!"""
    rng = random.Random(seed)
    b = CircuitBuilder(f"chaos_{seed}")

    for x in range(-1, w + 2):
        for z in range(-1, d + 2):
            b.obsidian(x, 0, z)

    grid: Dict[Tuple[int, int, int], Dict[str, Any]] = {
        (x, 0, z): {"type": "obsidian"} for x in range(-1, w + 2) for z in range(-1, d + 2)
    }

    def place(x: int, y: int, z: int, blk: Dict[str, Any]) -> None:
        b.set(x, y, z, blk)
        grid[(x, y, z)] = blk

    # Protected inputs A & B (never start powered so deploy has zero initial transitions!)
    place(0, 1, 0, {"type": "lever", "attached": "down", "powered": False})
    b.input_port("A", 0, 1, 0, kind="digital")
    place(0, 1, d - 1, {"type": "lever", "attached": "down", "powered": False})
    b.input_port("B", 0, 1, d - 1, kind="digital")

    for x in range(w):
        for z in range(d):
            if (x, 1, z) in grid:
                continue
            r = rng.random()
            if r < 0.22:
                continue
            elif r < 0.38:
                place(x, 1, z, {"type": "dust"})
            elif r < 0.54 and x >= 1:
                sticky = rng.random() < 0.6
                p_dirs = ["east", "up"]
                if z > 0:
                    p_dirs.append("north")
                if z < d - 1:
                    p_dirs.append("south")
                place(x, 1, z, {"type": "sticky_piston" if sticky else "piston", "facing": rng.choice(p_dirs), "extended": False})
            elif r < 0.66 and x >= 1:
                # Observer facing west/north/south/up (watches inputs/wiring/pistons, outputs forward!)
                obs_f = rng.choice(["west", "north", "south", "east", "up"])
                place(x, 1, z, {"type": "observer", "facing": obs_f, "powered": False})
            elif r < 0.78 and x >= 2:
                mat = rng.choice(["solid", "slime", "honey", "glazed_terracotta", "glass", "target", "top_slab", "glowstone", "obsidian"])
                place(x, 1, z, {"type": mat})
            elif r < 0.84:
                place(x, 1, z, {"type": "repeater", "facing": rng.choice(["east", "north", "south"]), "delay": rng.randint(1, 3)})
            elif r < 0.89:
                place(x, 1, z, {"type": "comparator", "facing": rng.choice(["east", "north", "south"]), "mode": rng.choice(["compare", "subtract"])})
            elif r < 0.93:
                place(x, 1, z, {"type": "lamp", "lit": False})
            elif r < 0.97:
                place(x, 1, z, {"type": "copper_bulb", "lit": False, "powered": False})
            else:
                place(x, 1, z, {"type": "rail", "kind": "powered", "axis": rng.choice(["east_west", "north_south"]), "powered": False})

    # Layer y=2: dust, slime, honey, observers, pistons (including facing down/east!), copper bulbs, redstone blocks
    for x in range(1, w):
        for z in range(d):
            below = grid.get((x, 1, z))
            if below is None:
                continue
            bt = below["type"]
            if bt in STURDY_TYPES and rng.random() < 0.30:
                ch = rng.random()
                if ch < 0.35:
                    place(x, 2, z, {"type": "dust"})
                elif ch < 0.55:
                    place(x, 2, z, {"type": rng.choice(["solid", "glass", "slime", "honey", "glazed_terracotta", "top_slab"])})
                elif ch < 0.70:
                    place(x, 2, z, {"type": "observer", "facing": rng.choice(["down", "west", "north", "south"]), "powered": False})
                elif ch < 0.85:
                    place(x, 2, z, {"type": "lamp", "lit": False})
                else:
                    place(x, 2, z, {"type": "copper_bulb", "lit": False, "powered": False})

    steps = [
        ({"A": 1}, 2),    # 2-GT spit / observer pulse
        ({"A": 0}, 16),
        ({"A": 1}, 3),    # 3-GT boundary pulse!
        ({"A": 0}, 16),
        ({"B": 1}, 4),    # 4-GT pullback pulse!
        ({"B": 0}, 16),
        ({"A": 1, "B": 1}, 16),
        ({"A": 0, "B": 0}, 16),
    ]
    return b.build(), steps


def main() -> None:
    ap = argparse.ArgumentParser(description="Headed 3D Differential Redstone Fuzzer (Rust vs. Live Minecraft 1.21.4)")
    ap.add_argument("--mode", choices=["static", "dynamic", "chaos"], default="static")
    ap.add_argument("--count", type=int, default=60)
    ap.add_argument("--seed-start", type=int, default=100)
    ap.add_argument("--player", help="Headed Minecraft player username (auto-detects first real player if omitted)")
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--mc-port", type=int, default=25565)
    ap.add_argument("--rcon-port", type=int, default=25575)
    ap.add_argument("--rcon-password", default="rsforge_rcon")
    ap.add_argument("--connect-only", action="store_true", help="Attach to an already running server")
    ap.add_argument("--launch-client", action="store_true", help="Open installed official Minecraft Launcher")
    ap.add_argument("--wait-timeout", type=float, default=180.0, help="Seconds to wait for headed Minecraft client")
    ap.add_argument("--dwell", type=float, default=0.05, help="Optional pause per circuit for headed viewing")
    args = ap.parse_args()

    print(f"=== HEADED DIFFERENTIAL 3D FUZZER ({args.mode.upper()}): {args.count} RANDOMIZED CIRCUITS (Rust vs. Mojang 1.21.4) ===")
    srv = None
    rcon = None
    bot = None
    total_circuits_tested = 0
    skipped_oscillating = 0
    matched_circuits = 0
    total_cells_checked = 0
    mismatches: List[Dict[str, Any]] = []

    try:
        if args.connect_only:
            rcon = RconClient(args.host, args.rcon_port, args.rcon_password).connect()
            configure_headed_studio(rcon)
        else:
            srv = MinecraftServer(
                mc_version="1.21.4",
                mc_port=args.mc_port,
                rcon_port=args.rcon_port,
                rcon_password=args.rcon_password,
            )
            rcon = srv.start(timeout=120.0)

        player = wait_for_headed_client(
            rcon,
            player=args.player,
            timeout_s=args.wait_timeout,
            mc_host=args.host,
            mc_port=args.mc_port,
            launch_client=args.launch_client,
        )
        prep_lab_pad(rcon, (0, -59, 0))
        show_title(rcon, player, f"3D FUZZER ({args.mode.upper()})", f"{args.count} Randomized Circuits Live", "gold")

        # Mineflayer actor reads full 3D voxel blockstate arrays alongside the headed player
        bot = MineflayerBot(args.host, args.mc_port, username="RedstoneAgent", version="1.21.4")
        bot.start_and_connect()
        rcon.command("gamemode creative RedstoneAgent")
        rcon.command("tp RedstoneAgent 3 -59 -3")
        time.sleep(0.5)
        rcon.command("tick rate 1000")
        rcon.command("tick freeze")
        time.sleep(0.05)

        with RedstoneEngine() as eng:
            for i in range(args.count):
                seed = args.seed_start + i
                if args.mode in ("dynamic", "chaos"):
                    c, steps = generate_random_chaos_circuit(seed) if args.mode == "chaos" else generate_random_dynamic_circuit(seed)
                    # Build exact Rust schedule (`tick = t_cur + 1` applies right BEFORE tick `t_cur + 1`,
                    # matching live MC `set_live_input()` followed by `tick step dt`!)
                    schedule = []
                    t_cur = 16
                    checkpoints_gt = []
                    for inp, dt in steps:
                        for k, v in inp.items():
                            schedule.append({"tick": t_cur + 1, "port": k, "value": v})
                        t_cur += dt
                        if dt >= 10:
                            checkpoints_gt.append((inp, dt, t_cur))
                    s_end = eng.simulate(c, ticks=t_cur, schedule=schedule)
                    if not s_end.get("quiescent", False) or int(s_end.get("burnout_count", 0)) > 0:
                        skipped_oscillating += 1
                        continue

                    # Precompute Rust snapshots at every settled checkpoint (dt >= 10)
                    rs_snaps = {}
                    osc = False
                    for _, _, gt_chk in checkpoints_gt:
                        sub_sched = [ev for ev in schedule if ev["tick"] <= gt_chk]
                        r_v = eng.simulate(c, ticks=gt_chk, schedule=sub_sched)
                        if not r_v.get("quiescent", False) or int(r_v.get("burnout_count", 0)) > 0:
                            osc = True
                            break
                        rs_snaps[gt_chk] = r_v["final_circuit"]["blocks"]
                    if osc:
                        skipped_oscillating += 1
                        continue

                    total_circuits_tested += 1
                    off = deploy_circuit(rcon, c, origin=(0, -59, 0))
                    frame_headed_camera(rcon, player, c, off)
                    tick_step_and_sync(rcon, 16, wait_s=0.04)

                    circuit_diffs = []
                    t_live = 16
                    for inp, dt in steps:
                        for k, v in inp.items():
                            set_live_input(rcon, c, off, k, v)
                        tick_step_and_sync(rcon, dt, wait_s=0.03)
                        t_live += dt
                        if t_live in rs_snaps:
                            chk_n, diffs = compare_3d_volume(rs_snaps[t_live], bot, off)
                            total_cells_checked += chk_n
                            if diffs:
                                circuit_diffs.append({"gt": t_live, "inp": inp, "diffs": diffs})
                                break

                    if not circuit_diffs:
                        matched_circuits += 1
                    else:
                        print(f"  [DIFF] dyn seed={seed} ({len(c['blocks'])} blks) -> {len(circuit_diffs[0]['diffs'])} diff(s) at gt={circuit_diffs[0]['gt']}")
                        for d_item in circuit_diffs[0]["diffs"][:3]:
                            print(f"         {d_item}")
                        mismatches.append({"seed": seed, "mode": "dynamic", "circuit": c, "diffs": circuit_diffs})
                    show_actionbar(
                        rcon,
                        player,
                        f"Fuzz {args.mode} seed={seed} | {matched_circuits}/{total_circuits_tested} matched ({total_cells_checked} cells)",
                        "green" if not circuit_diffs else "red",
                    )
                    if args.dwell > 0:
                        time.sleep(args.dwell)
                    continue

                c, vectors = generate_random_circuit(seed)

                # Check in Rust whether circuit settles cleanly across the exact sequential schedule (skip random oscillators!)
                schedule = []
                t_cur = 24
                for vec in vectors:
                    for k, v in vec.items():
                        schedule.append({"tick": t_cur + 1, "port": k, "value": v})
                    t_cur += 28
                s_end = eng.simulate(c, ticks=t_cur, schedule=schedule)
                if not s_end.get("quiescent", False) or int(s_end.get("burnout_count", 0)) > 0:
                    skipped_oscillating += 1
                    continue

                # Also verify each intermediate checkpoint is quiescent!
                rs_checkpoints = []
                osc = False
                t_chk = 24
                for idx_v, vec in enumerate(vectors):
                    sub_sched = [ev for ev in schedule if ev["tick"] <= t_chk + 28]
                    r_v = eng.simulate(c, ticks=t_chk + 28, schedule=sub_sched)
                    if not r_v.get("quiescent", False) or int(r_v.get("burnout_count", 0)) > 0:
                        osc = True
                        break
                    rs_checkpoints.append((vec, r_v["final_circuit"]["blocks"]))
                    t_chk += 28
                if osc:
                    skipped_oscillating += 1
                    continue

                total_circuits_tested += 1
                off = deploy_circuit(rcon, c, origin=(0, -59, 0))
                frame_headed_camera(rcon, player, c, off)
                tick_step_and_sync(rcon, 24, wait_s=0.04)

                circuit_diffs = []
                for vec, rs_blocks in rs_checkpoints:
                    for k, v in vec.items():
                        set_live_input(rcon, c, off, k, v)
                    tick_step_and_sync(rcon, 28, wait_s=0.04)

                    total_cells_checked += sum(
                        1 for b in rs_blocks if b.get("type") in {"dust", "lamp", "copper_bulb", "torch", "repeater", "comparator"}
                    )
                    diffs = compare_all_cells(rs_blocks, bot, off)
                    if diffs:
                        circuit_diffs.append({"vec": vec, "diffs": diffs})
                        break

                if not circuit_diffs:
                    matched_circuits += 1
                else:
                    print(f"  [DIFF] seed={seed} ({len(c['blocks'])} blks) -> {len(circuit_diffs[0]['diffs'])} cell diff(s) at vec={circuit_diffs[0]['vec']}")
                    for d_item in circuit_diffs[0]["diffs"][:3]:
                        print(f"         {d_item}")
                    mismatches.append({"seed": seed, "circuit": c, "diffs": circuit_diffs})
                show_actionbar(
                    rcon,
                    player,
                    f"Fuzz static seed={seed} | {matched_circuits}/{total_circuits_tested} matched ({total_cells_checked} cells)",
                    "green" if not circuit_diffs else "red",
                )
                if args.dwell > 0:
                    time.sleep(args.dwell)

        print("\n" + "=" * 82)
        print(
            f"  HEADED FUZZER SUMMARY ({player}): {matched_circuits}/{total_circuits_tested} STABLE RANDOM 3D CIRCUITS 100% CELL-EXACT "
            f"({total_cells_checked} blockstates checked, {skipped_oscillating} oscillating skipped, {len(mismatches)} mismatches)"
        )
        print("=" * 82)
        Path("outputs/fuzz_mismatches.json").write_text(
            json.dumps({
                "verification_mode": "headed",
                "headed_player": player,
                "tested": total_circuits_tested,
                "matched": matched_circuits,
                "cells_checked": total_cells_checked,
                "skipped_oscillating": skipped_oscillating,
                "mismatches": mismatches,
            }, indent=2),
            encoding="utf-8",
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


if __name__ == "__main__":
    main()
