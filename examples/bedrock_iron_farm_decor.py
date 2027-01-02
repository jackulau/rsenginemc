"""Do beds, workstations, bells or villagers placed nearby break a Minecraft Bedrock iron farm?

Builds a working farm (20 villagers that each have a bed and a workstation they can walk to, a golem platform with
water, a lava kill spot, hoppers into a chest) above a trading hall, puts decorations at many distances beside, above
and below it, runs them in the engine and prints one table.

The engine's Bedrock villages follow published measurements and the wiki. They were not compared with the real game.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Queue
from typing import Any, Dict, List, Optional, Sequence, Tuple

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import CircuitBuilder, RedstoneEngine

TICKS_PER_HOUR: int = 72_000

# Farm vertical layout kept high so 128-block offsets above and below stay in [10, 305].
FARM_BASE_Y: int = 160
FARM_VILLAGER_Y: int = FARM_BASE_Y + 1  # 161
FARM_HOPPER_Y: int = FARM_BASE_Y + 2  # 162
PIT_SIGN_Y: int = FARM_BASE_Y + 4  # 164
FARM_CHANNEL_FLOOR_Y: int = FARM_BASE_Y + 5  # 165
FARM_WING_FLOOR_Y: int = FARM_BASE_Y + 6  # 166
FARM_WATER_Y: int = FARM_BASE_Y + 7  # 167
FARM_TOP_WALL_Y: int = FARM_BASE_Y + 8  # 168

# Platform outer bounds (including perimeter walls at +-10 and central kill pit).
PLATFORM_HALF_X: int = 10
PLATFORM_HALF_Z: int = 10
CHEST_POS: Tuple[int, int, int] = (0, FARM_VILLAGER_Y, 0)

HALL_DEPTH: int = 10
DEFAULT_DECOR_COUNT: int = 4

SWEEP_DISTANCES: Tuple[int, ...] = (0, 8, 16, 24, 32, 48, 64, 80, 96, 112, 128)
SWEEP_KINDS: Tuple[str, ...] = ("beds", "workstations", "bells", "beds_with_villagers")
SWEEP_DIRECTIONS: Tuple[str, ...] = ("beside", "above", "below")

WORKSTATION_BLOCKS: Tuple[str, ...] = (
    "fletching_table",
    "smithing_table",
    "cartography_table",
    "stonecutter",
    "loom",
)


def _hopper_positions() -> List[Tuple[int, int, int]]:
    return [
        (x, FARM_HOPPER_Y, z)
        for x in (-1, 0, 1)
        for z in (-1, 0, 1)
    ]


def build_farm() -> CircuitBuilder:
    """Build a classic Bedrock 1.21 iron farm with 20 beds, 20 villagers, and a lava kill spot."""
    b = CircuitBuilder("bedrock_iron_farm", version="bedrock_1_21", world_time=6000)
    b.set_environment(time_of_day=6000, weather="clear", dimension="overworld")

    # One glass room for all villagers, so that everyone can walk to every bed and workstation.
    b.fill_box((-7, FARM_BASE_Y, -5), (7, FARM_BASE_Y, 5), "glass")
    for y in (FARM_VILLAGER_Y, FARM_VILLAGER_Y + 1):
        for x in range(-7, 8):
            b.glass(x, y, -5)
            b.glass(x, y, 5)
        for z in range(-4, 5):
            b.glass(-7, y, z)
            b.glass(7, y, z)
    # Two rows of ten beds, a row of fletching tables behind each, and a villager on the foot of every bed.
    for n in range(20):
        x, side = n % 10 - 5, -1 if n < 10 else 1
        b.bed(x, FARM_VILLAGER_Y, 2 * side, color="red", facing="north" if side < 0 else "south")
        b.block(x, FARM_VILLAGER_Y, 4 * side, "fletching_table")
        b.villager((x + 0.5, FARM_VILLAGER_Y + 0.5625, 3 * side + 0.5), home_pos=[x, FARM_VILLAGER_Y, 3 * side],
                   workstation_pos=[x, FARM_VILLAGER_Y, 4 * side], villager_profession="fletcher")
    # The loot shaft in the middle stays closed.
    for x in (-1, 0, 1):
        for z in (-1, 0, 1):
            if (x, z) != (0, 0):
                b.glass(x, FARM_VILLAGER_Y, z)

    # Collection chest and 3x3 hopper floor feeding into it.
    b.chest(CHEST_POS[0], CHEST_POS[1], CHEST_POS[2], items=[])
    for x in (-1, 0, 1):
        for z in (-1, 0, 1):
            if x == 0 and z == 0:
                facing = "down"
            elif z == -1:
                facing = "south"
            elif z == 1:
                facing = "north"
            elif x == -1:
                facing = "east"
            else:
                facing = "west"
            b.hopper(x, FARM_HOPPER_Y, z, facing=facing, items=[])

    # Glass ceiling above villagers; the 3x3 in the middle stays open.
    for x in range(-7, 8):
        for z in range(-5, 6):
            if abs(x) > 1 or abs(z) > 1:
                b.glass(x, FARM_VILLAGER_Y + 2, z)

    # 3x3 kill pit: signs at PIT_SIGN_Y hold a 3x3 lava blade at FARM_CHANNEL_FLOOR_Y.
    for x in (-1, 0, 1):
        for z in (-1, 0, 1):
            b.sign(x, PIT_SIGN_Y, z, wood="oak")
            b.lava(x, FARM_CHANNEL_FLOOR_Y, z, level=0)

    # Walls around the 3x3 kill pit so lava never touches water and golems cannot step out.
    for z in (-1, 0, 1):
        b.glass(-2, FARM_CHANNEL_FLOOR_Y, z)
        b.glass(2, FARM_CHANNEL_FLOOR_Y, z)
    for x in (-1, 0, 1):
        b.glass(x, PIT_SIGN_Y, -2)
        b.glass(x, PIT_SIGN_Y, 2)

    # Central 3-wide water channel (North and South strips, 8 blocks long each, stopping at the pit).
    for x in (-1, 0, 1):
        for z in range(-9, -1):
            b.block(x, FARM_CHANNEL_FLOOR_Y, z, "stone")
            b.water(x, FARM_WING_FLOOR_Y, z, level=z - (-9))
        for z in range(2, 10):
            b.block(x, FARM_CHANNEL_FLOOR_Y, z, "stone")
            b.water(x, FARM_WING_FLOOR_Y, z, level=9 - z)

    # East and West 8-wide spawning wings pushing golems into the central channel.
    for z in range(-9, 10):
        for x in range(-9, -1):
            b.block(x, FARM_WING_FLOOR_Y, z, "stone")
            b.water(x, FARM_WATER_Y, z, level=x - (-9))
        for x in range(2, 10):
            b.block(x, FARM_WING_FLOOR_Y, z, "stone")
            b.water(x, FARM_WATER_Y, z, level=9 - x)

    # Spawn-proof glass perimeter walls holding water on the 19x19 platform.
    for y in (FARM_WING_FLOOR_Y, FARM_WATER_Y, FARM_TOP_WALL_Y):
        for x in range(-PLATFORM_HALF_X, PLATFORM_HALF_X + 1):
            b.glass(x, y, -PLATFORM_HALF_Z)
            b.glass(x, y, PLATFORM_HALF_Z)
        for z in range(-PLATFORM_HALF_Z, PLATFORM_HALF_Z + 1):
            b.glass(-PLATFORM_HALF_X, y, z)
            b.glass(PLATFORM_HALF_X, y, z)

    return b


def add_trading_hall(farm: CircuitBuilder, depth: int = HALL_DEPTH, beds: bool = True) -> CircuitBuilder:
    """Add 10 villagers in closed stalls, each with its lectern (and bed), `depth` blocks below the farm's villagers."""
    if depth < 4:
        raise ValueError(f"depth must be >= 4 to avoid overlapping the farm floor (got {depth})")
    y = FARM_VILLAGER_Y - int(depth)
    farm.fill_box((-4, y - 1, -3), (4, y - 1, 3), "glass")
    farm.fill_box((-4, y + 2, -3), (4, y + 2, 3), "glass")
    for h in (y, y + 1):
        for x in range(-4, 5):
            farm.glass(x, h, -3)
            farm.glass(x, h, 3)
        for z in range(-2, 3):
            farm.glass(-4, h, z)
            farm.glass(4, h, z)
    for z in range(-2, 3):
        for side in (-1, 1):
            farm.block(side, y, z, "lectern")
            farm.glass(side, y + 1, z)
            links: Dict[str, Any] = {"workstation_pos": [side, y, z], "villager_profession": "librarian", "total_trades": 1}
            if beds:
                farm.bed(2 * side, y, z, color="green", facing="east" if side > 0 else "west")
                links["home_pos"] = [3 * side, y, z]
            farm.villager((2 * side + 0.5, y + (0.5625 if beds else 0.0), z + 0.5), **links)
    return farm


def _normalize_kind(kind: str) -> str:
    clean = kind.strip().lower().replace(" ", "_").replace("-", "_")
    aliases = {
        "bed": "beds",
        "beds": "beds",
        "workstation": "workstations",
        "workstations": "workstations",
        "bell": "bells",
        "bells": "bells",
        "beds_with_villagers": "beds_with_villagers",
        "beds_and_villagers": "beds_with_villagers",
        "villagers_with_beds": "beds_with_villagers",
    }
    if clean not in aliases:
        raise ValueError(
            f"Unknown decoration kind {kind!r}; expected one of: {', '.join(SWEEP_KINDS)}"
        )
    return aliases[clean]


def _normalize_direction(direction: str) -> str:
    clean = direction.strip().lower()
    if clean not in SWEEP_DIRECTIONS:
        raise ValueError(
            f"Unknown direction {direction!r}; expected one of: {', '.join(SWEEP_DIRECTIONS)}"
        )
    return clean


def _lowest_structure_y(farm: CircuitBuilder) -> int:
    if not farm._blocks:
        return FARM_BASE_Y
    return min(pos[1] for pos in farm._blocks)


def add_decoration(
    farm: CircuitBuilder,
    kind: str,
    distance: int,
    direction: str,
    count: int = DEFAULT_DECOR_COUNT,
) -> CircuitBuilder:
    """Add decorative base blocks on a spawnable floor at `distance` in `direction`."""
    norm_kind = _normalize_kind(kind)
    norm_dir = _normalize_direction(direction)
    dist = int(distance)
    cnt = max(1, int(count))

    # Build a 9x9 spawnable stone-brick base pad (larger if many items requested).
    pad_len = max(9, cnt + 4)
    pad_z_half = pad_len // 2

    if norm_dir == "beside":
        # Starts right outside the East farm wall at x = PLATFORM_HALF_X + 1 + dist.
        x0 = PLATFORM_HALF_X + 1 + dist
        x1 = x0 + pad_len - 1
        y_floor = FARM_BASE_Y
        z0 = -pad_z_half
        z1 = pad_z_half
    elif norm_dir == "above":
        # Starts above the 3-block golem headroom over the platform water (y = FARM_WATER_Y + 3).
        x0 = -pad_z_half
        x1 = pad_z_half
        y_floor = FARM_WATER_Y + 3 + dist
        z0 = -pad_z_half
        z1 = pad_z_half
    else:
        # Starts below the lowest existing block (farm or trading hall) with 3 blocks of headroom.
        x0 = -pad_z_half
        x1 = pad_z_half
        y_floor = _lowest_structure_y(farm) - 4 - dist
        z0 = -pad_z_half
        z1 = pad_z_half

    # Solid spawnable floor on which a golem could stand, like a real player base.
    farm.fill_box((x0, y_floor, z0), (x1, y_floor, z1), "stone_bricks")

    item_y = y_floor + 1
    # Place decorative items along one side of the pad so open floor space remains for golems.
    item_x = x0 + 1
    z_start = z0 + 1

    if norm_kind == "beds":
        for i in range(cnt):
            farm.bed(item_x, item_y, z_start + i, color="blue", facing="east")
    elif norm_kind == "workstations":
        for i in range(cnt):
            ws = WORKSTATION_BLOCKS[i % len(WORKSTATION_BLOCKS)]
            farm.block(item_x, item_y, z_start + i, ws)
    elif norm_kind == "bells":
        for i in range(cnt):
            farm.block(item_x, item_y, z_start + i, "bell")
    elif norm_kind == "beds_with_villagers":
        # Place beds beside a glass-walled villager pen; the rest of the stone-brick pad stays open.
        for i in range(cnt):
            farm.bed(item_x, item_y, z_start + i, color="blue", facing="east")
        pen_x = item_x + 3
        # Glass enclosure around the decorative villagers so they cannot wander off the floor.
        for y in (item_y, item_y + 1):
            for x in range(pen_x - 1, pen_x + 2):
                farm.glass(x, y, z_start - 1)
                farm.glass(x, y, z_start + cnt)
            for z in range(z_start, z_start + cnt):
                farm.glass(pen_x - 1, y, z)
                farm.glass(pen_x + 1, y, z)
        for i in range(cnt):
            farm.villager((pen_x + 0.5, float(item_y), z_start + i + 0.5))

    return farm


def _is_on_platform(pos: Sequence[float]) -> bool:
    """Return True if a golem appeared on the farm platform or inside its kill chute."""
    x, y, z = float(pos[0]), float(pos[1]), float(pos[2])
    in_xz = (-PLATFORM_HALF_X <= x <= PLATFORM_HALF_X + 1.0) and (
        -PLATFORM_HALF_Z <= z <= PLATFORM_HALF_Z + 1.0
    )
    in_y = (FARM_HOPPER_Y <= y <= FARM_TOP_WALL_Y + 2.0)
    return in_xz and in_y


def _count_collected_iron(state: Dict[str, Any]) -> Tuple[int, int]:
    """Return (chest_iron, total_iron_in_chest_and_hoppers) from a timeline state."""
    hopper_set = set(_hopper_positions())
    chest_iron = 0
    total_iron = 0
    for inv in state.get("inventories", []):
        raw_pos = inv.get("pos")
        if not raw_pos or len(raw_pos) < 3:
            continue
        pos = (int(raw_pos[0]), int(raw_pos[1]), int(raw_pos[2]))
        if pos != CHEST_POS and pos not in hopper_set:
            continue
        iron_here = 0
        for slot in inv.get("slots", []):
            if str(slot.get("item", "")).lower() == "iron_ingot":
                iron_here += int(slot.get("count", 0))
        total_iron += iron_here
        if pos == CHEST_POS:
            chest_iron += iron_here
    return chest_iron, total_iron


def measure(farm: CircuitBuilder, hours: float, seeds: Sequence[int], engine: RedstoneEngine) -> Dict[str, Any]:
    """Run `farm` once per seed. A seed also decides which villager comes first in the village, as a reload does in the game."""
    circuit, ticks = farm.to_dict(), max(1, round(hours * TICKS_PER_HOUR))
    platform = elsewhere = iron = 0
    working, reasons, regions = 0, Counter(), Counter()
    for seed in seeds:
        with engine.open_timeline(circuit, version="bedrock_1_21", keyframe_interval=ticks + 1000, world_seed=seed) as tl:
            state = tl.step(ticks)
        spots = [p for v in state.get("villages", ()) for p in v["golems_made_at"]]
        on = sum(map(_is_on_platform, spots))
        regions.update(_region(p) for p in spots if not _is_on_platform(p))
        platform, elsewhere, iron = platform + on, elsewhere + len(spots) - on, iron + _count_collected_iron(state)[1]
        villages = [v for v in state.get("villages", ()) if v["claimed"]["bed"]]
        home = max(villages, key=lambda v: v["villagers"], default=None)
        why = [r for r in home["no_golem_because"] if r != "enough golems already"] if home else ["no village"]
        if on and on >= len(spots) - on:
            working += 1
        else:
            reasons[why[0] if why else f"golems appear around y={home['center'][1]}, x={home['center'][0]}"] += 1
    n = hours * len(seeds)
    return {"platform_per_hour": round(platform / n, 1), "elsewhere_per_hour": round(elsewhere / n, 1), "iron_per_hour": round(iron / n, 1),
            "working_seeds": working, "seeds": len(seeds), "why_not": dict(reasons), "elsewhere": dict(regions)}


def _region(pos: Sequence[float]) -> str:
    x, y, _ = pos
    return "beside" if x > PLATFORM_HALF_X + 0.5 else "above" if y > FARM_TOP_WALL_Y + 1.5 else "below" if y < FARM_BASE_Y - 0.5 else "farm"


def verdict(row: Dict[str, Any], base: Dict[str, Any]) -> str:
    if base["working_seeds"] == 0:
        return "no farm"
    if row["working_seeds"] == 0:
        return "breaks"
    if row["working_seeds"] < base["working_seeds"]:
        return "may break"
    if row["platform_per_hour"] < 0.75 * base["platform_per_hour"]:
        return "slower"
    return "no change"


def run_sweep(hours: float, runs: int, depth: Optional[int], count: int, distances: Sequence[int], jobs: int) -> Dict[str, Any]:
    """Farm (and hall, if `depth` is given) without decoration, then every kind, direction and distance.

    Only seeds whose undecorated farm works are used: the question is what breaks a working farm.
    """
    def scene() -> CircuitBuilder:
        return build_farm() if depth is None else add_trading_hall(build_farm(), depth)

    cases = [None, *((k, d, n) for k in SWEEP_KINDS for d in SWEEP_DIRECTIONS for n in distances)]
    engines: "Queue[RedstoneEngine]" = Queue()

    def one(case: Optional[Tuple[str, str, int]], seeds: Sequence[int]) -> Dict[str, Any]:
        farm = scene()
        if case:
            add_decoration(farm, case[0], case[2], case[1], count)
        engine = engines.get()
        try:
            return measure(farm, hours, seeds, engine)
        finally:
            engines.put(engine)

    pool = [RedstoneEngine() for _ in range(jobs)]
    try:
        for e in pool:
            engines.put(e)
        with ThreadPoolExecutor(jobs) as threads:
            tried = [(s, threads.submit(one, None, [s])) for s in range(1, 4 * runs + 1)]
            works = [s for s, r in tried if r.result()["working_seeds"]]
            seeds = works[:runs] or [s for s, _ in tried][:runs]
            base, *rows = threads.map(lambda case: one(case, seeds), cases)
    finally:
        for e in pool:
            e.close()
    table = [{"kind": k, "direction": d, "distance": n, **r, "verdict": verdict(r, base)} for (k, d, n), r in zip(cases[1:], rows)]
    return {"hours": hours, "hall_depth": depth, "decorations": count, "orders_that_work": [len(works), len(tried)], "baseline": base, "rows": table}


def format_table(report: Dict[str, Any]) -> str:
    def line(name: str, r: Dict[str, Any]) -> str:
        why = "; ".join(f"{k} ({n}x)" for k, n in r["why_not"].items())
        return (f"{name:<38} {r['platform_per_hour']:>8} {r['elsewhere_per_hour']:>9} {r['iron_per_hour']:>7} "
                f"{r['working_seeds']:>4}/{r['seeds']:<3} {r.get('verdict', ''):<10} {why}").rstrip()

    hall = "no trading hall" if report["hall_depth"] is None else f"trading hall {report['hall_depth']} blocks below"
    lines = [f"Bedrock iron farm, {hall}, {report['decorations']} decorations, {report['hours']} h a run",
             "Works without decoration in {} of {} villager orders; only those are used below.".format(*report["orders_that_work"]),
             f"{'':<38} {'platform':>8} {'elsewhere':>9} {'iron':>7} {'works':>8} verdict    why not", line("without decoration", report["baseline"])]
    return "\n".join(lines + [line(f"{r['kind']} {r['direction']} {r['distance']}", r) for r in report["rows"]])


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    parser.add_argument("--hours", type=float, default=0.1, help="simulated hours per run")
    parser.add_argument("--seeds", type=int, default=6, help="runs per case")
    parser.add_argument("--depth", type=int, default=None, help="put a trading hall this many blocks below the villagers")
    parser.add_argument("--count", type=int, default=DEFAULT_DECOR_COUNT, help="beds, workstations, bells or villagers to place")
    parser.add_argument("--jobs", type=int, default=6, help="engines that run side by side")
    parser.add_argument("--quick", action="store_true", help="fewer distances, two seeds")
    parser.add_argument("--json", dest="as_json", action="store_true")
    a = parser.parse_args(argv)
    distances, seeds = ((0, 32, 64, 96, 128), 2) if a.quick else (SWEEP_DISTANCES, a.seeds)
    report = run_sweep(a.hours, seeds, a.depth, a.count, distances, a.jobs)
    print(json.dumps(report, indent=2) if a.as_json else format_table(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
