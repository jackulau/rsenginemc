"""Real Minecraft Java 1.21.4 Exporters: .mcfunction commands & Sponge Schematic v2/v3 (.schem gzipped NBT)."""

from __future__ import annotations
import base64
import gzip
import io
import json
import re
import struct
import tempfile
import zipfile
import zlib
from pathlib import Path
from typing import Any, Dict, Iterable, List, Optional, Tuple, Union
from urllib.parse import parse_qs, urlencode, urlparse

OPPOSITE_DIR = {
    "north": "south",
    "south": "north",
    "east": "west",
    "west": "east",
    "up": "down",
    "down": "up",
}

WOOL_COLORS = [
    "minecraft:smooth_stone",
    "minecraft:white_wool",
    "minecraft:orange_wool",
    "minecraft:magenta_wool",
    "minecraft:light_blue_wool",
    "minecraft:yellow_wool",
    "minecraft:lime_wool",
    "minecraft:pink_wool",
    "minecraft:gray_wool",
    "minecraft:light_gray_wool",
    "minecraft:cyan_wool",
    "minecraft:purple_wool",
    "minecraft:blue_wool",
    "minecraft:brown_wool",
    "minecraft:green_wool",
    "minecraft:red_wool",
    "minecraft:black_wool",
]

DEPENDENT_TYPES = {
    "dust",
    "torch",
    "repeater",
    "comparator",
    "lever",
    "button",
    "rail",
    "oak_pressure_plate",
    "stone_pressure_plate",
    "light_weighted_pressure_plate",
    "heavy_weighted_pressure_plate",
    "tripwire",
}

DIRECT_MC_BLOCKS = {
    "stone", "smooth_stone", "cobblestone", "deepslate", "dirt", "grass_block",
    "oak_planks", "oak_log", "bricks", "sandstone", "quartz_block",
    "iron_block", "gold_block", "diamond_block", "netherite_block",
    "amethyst_block", "hay_block", "bedrock", "crying_obsidian",
    "ice", "packed_ice", "blue_ice", "soul_sand", "magma_block",
    "sea_lantern", "tinted_glass", "sand", "red_sand", "gravel", "anvil", "tnt",
    "sponge", "wet_sponge",
}


_NON_BLOCKSTATE_PROPS = frozenset(
    {
        "waterlogged",
        "disabled_slots",
        "last_interacted_slot",
        "record",
        "brew_time",
        "fuel",
        "burn_time",
        "cook_time",
        "sherds",
        "bees",
        "ticks_since_song_started",
        "patterns",
        "primary_effect",
        "secondary_effect",
        "levels",
        "command",
        "auto",
        "track_output",
    }
)
_DECORATED_POT_META_PROPS = frozenset({"signal", "count", "max_stack"})


def _merge_mc_state(
    mc_id: str,
    props: Dict[str, str],
    extra_props: Any = None,
    waterlogged: bool = False,
    allow_waterlogged: bool = False,
) -> str:
    merged: Dict[str, str] = {}
    if isinstance(extra_props, dict):
        for k, v in extra_props.items():
            ks = str(k)
            if ks.startswith("_") or ks in _NON_BLOCKSTATE_PROPS:
                continue
            if mc_id == "decorated_pot" and ks in _DECORATED_POT_META_PROPS:
                continue
            merged[ks] = str(v)
    for k, v in props.items():
        ks = str(k)
        if not ks.startswith("_"):
            merged[ks] = str(v)
    if allow_waterlogged and waterlogged:
        merged["waterlogged"] = "true"
    if merged:
        pairs = ",".join(f"{k}={merged[k]}" for k in sorted(merged.keys()))
        return f"minecraft:{mc_id}[{pairs}]"
    return f"minecraft:{mc_id}"


def _clean_mc_id(raw: Any, default: str) -> str:
    if isinstance(raw, str) and raw.strip():
        s = raw.strip().lower()
        return s.split(":", 1)[1] if ":" in s else s
    return default


def _get_mc_id(blk: Dict[str, Any]) -> Optional[str]:
    raw = blk.get("_mc_id")
    if isinstance(raw, str) and raw.strip():
        return raw
    props = blk.get("props")
    if isinstance(props, dict):
        p_id = props.get("_mc_id")
        if isinstance(p_id, str) and p_id.strip():
            return p_id
    return None


# --- Which way redstone dust points ---
# A paste does not always work the shape out again, and dust written without sides arrives as a dot, which powers nothing
# next to it. So every export writes the sides, by the rules of RedStoneWireBlock (Java 1.16 and later).
# The same tables and rules are in studio/nbt.js.

HORIZONTAL = (("north", 0, -1), ("east", 1, 0), ("south", 0, 1), ("west", -1, 0))
DUST_SOURCES = {
    "dust", "torch", "lever", "button", "redstone_block", "target", "comparator", "daylight_detector",
    "lectern", "sculk_sensor", "calibrated_sculk_sensor", "lightning_rod", "trapped_chest",
    "tripwire_hook", "jukebox",
}
NOT_CONDUCTIVE = {
    "air", "water", "lava", "bubble_column", "fire", "soul_fire", "dust", "torch", "repeater",
    "comparator", "lever", "button", "rail", "tripwire", "tripwire_hook", "trapdoor", "glass",
    "tinted_glass", "top_slab", "slab", "glowstone", "sea_lantern", "redstone_block", "observer",
    "piston", "sticky_piston", "piston_head", "moving_piston", "tnt", "copper_bulb", "honey",
    "honey_block", "hopper", "chest", "trapped_chest", "ender_chest", "lectern", "cauldron",
    "composter", "shulker_box", "daylight_detector", "sculk_sensor", "calibrated_sculk_sensor",
    "sculk_shrieker", "farmland", "dirt_path", "ladder", "ice", "frosted_ice", "beacon", "spawner",
    "lightning_rod", "end_rod", "cactus", "bamboo", "sugar_cane", "kelp", "seagrass", "cobweb", "snow",
    "bell", "cake", "grindstone", "stonecutter", "brewing_stand", "enchanting_table", "conduit",
    "scaffolding", "chain", "iron_bars", "pointed_dripstone", "nether_portal",
}
NOT_CONDUCTIVE_NAME = re.compile(
    r"(_glass|_pane|_slab|_stairs|_fence|_fence_gate|_wall|_leaves|_carpet|_door|_trapdoor|_torch|_rail|_sign|_button|_plate|_pressure_plate|candle|lantern|anvil|_bed|_banner|_skull|_head|_coral|_coral_fan|_sapling|campfire|flower|_bulb|_grate|shulker_box|_cauldron|_crop|_stem|_roots|_vines|_egg|_amethyst_bud)$"
)
STURDY_TOP = {
    "glass", "tinted_glass", "top_slab", "slab", "glowstone", "sea_lantern", "redstone_block",
    "observer", "tnt", "copper_bulb", "hopper", "ice", "frosted_ice", "beacon", "spawner",
    "shulker_box",
}


def _kind_of(b: Optional[Dict[str, Any]]) -> str:
    if not b:
        return "air"
    t = b.get("type") or "air"
    return (b.get("kind") or "barrel") if t == "container" else t


def _is_conductive(b: Optional[Dict[str, Any]]) -> bool:
    t = _kind_of(b)
    return t not in NOT_CONDUCTIVE and not NOT_CONDUCTIVE_NAME.search(t)


def _carries_dust(b: Optional[Dict[str, Any]]) -> bool:
    t = _kind_of(b)
    if t in ("piston", "sticky_piston"):
        return not b.get("extended") or b.get("facing") == "down"
    if t != "top_slab" and t.endswith(("_slab", "_stairs")):
        props = b.get("props") or {}
        return props.get("type") in ("top", "double") or props.get("half") == "top"
    return _is_conductive(b) or t in STURDY_TOP or t.endswith(("_glass", "_leaves", "_bulb", "_grate", "shulker_box"))


def _full_side(b: Dict[str, Any], side: str) -> bool:
    """Dust climbs a full side of a block. Next to a slab, a hopper or the open side of stairs it only points there."""
    t = _kind_of(b)
    props = b.get("props") or {}
    if t.endswith("_stairs"):
        return props.get("facing") == side
    return not (t in ("slab", "hopper") or (t.endswith("_slab") and props.get("type") != "double"))


def _dust_reaches(b: Optional[Dict[str, Any]], direction: str) -> bool:
    t = _kind_of(b)
    if t == "repeater":
        return b.get("facing") in (direction, OPPOSITE_DIR[direction])
    if t == "observer":
        return (b.get("facing") or "west") == direction
    if t == "rail":
        return b.get("kind") == "detector"
    return t in DUST_SOURCES or t.endswith(("pressure_plate", "_button"))


def dust_sides(blk: Dict[str, Any], by_pos: Dict[Tuple[int, int, int], Dict[str, Any]]) -> str:
    """`east=side,north=none,...` for one piece of dust. `by_pos` holds the whole circuit, by the positions in `pos`."""
    x, y, z = (int(v) for v in blk["pos"][:3])
    above_open = not _is_conductive(by_pos.get((x, y + 1, z)))
    side: Dict[str, str] = {}
    for d, dx, dz in HORIZONTAL:
        b = by_pos.get((x + dx, y, z + dz))
        if above_open and _carries_dust(b) and _kind_of(by_pos.get((x + dx, y + 1, z + dz))) == "dust":
            side[d] = "up" if _full_side(b, OPPOSITE_DIR[d]) else "side"
        elif _dust_reaches(b, d) or (
            not _is_conductive(b) and _kind_of(by_pos.get((x + dx, y - 1, z + dz))) == "dust"
        ):
            side[d] = "side"
        else:
            side[d] = "none"
    used = [d for d in side if side[d] != "none"]
    if not used and not blk.get("dot"):
        side = dict.fromkeys(side, "side")  # nothing around: a cross
    elif len(used) == 1:
        side[OPPOSITE_DIR[used[0]]] = "side"  # one neighbour: a line
    return ",".join(f"{d}={side[d]}" for d in ("east", "north", "south", "west"))


def blocks_by_pos(blocks: Iterable[Dict[str, Any]]) -> Dict[Tuple[int, int, int], Dict[str, Any]]:
    return {(int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2])): b for b in blocks if b.get("pos")}


def to_minecraft_blockstate(
    blk: Dict[str, Any],
    waterlogged: bool = False,
    by_pos: Optional[Dict[Tuple[int, int, int], Dict[str, Any]]] = None,
) -> str:
    """Convert an rsforge block dict into exact Minecraft Java 1.21 blockstate syntax."""
    t = blk.get("type", "air")
    extra_props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    is_wl = (
        bool(waterlogged)
        or bool(blk.get("waterlogged"))
        or (extra_props is not None and str(extra_props.get("waterlogged", "")).lower() == "true")
    )
    if t == "air":
        return "minecraft:air"
    if t == "solid":
        col = int(blk.get("color", 0))
        return WOOL_COLORS[col % len(WOOL_COLORS)]
    if t in DIRECT_MC_BLOCKS or t.endswith("_wool") or t.endswith("_concrete") or t.endswith("_concrete_powder"):
        return _merge_mc_state(t, {}, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=False)
    if t in ("redstone_ore", "deepslate_redstone_ore"):
        mc_id = _clean_mc_id(_get_mc_id(blk), t)
        if "lit" in blk:
            lit_v = "true" if (blk["lit"] is True or str(blk["lit"]).lower() == "true") else "false"
        elif extra_props and "lit" in extra_props:
            lit_v = "true" if str(extra_props["lit"]).lower() == "true" else "false"
        else:
            lit_v = "false"
        return _merge_mc_state(mc_id, {"lit": lit_v}, extra_props=extra_props, waterlogged=False, allow_waterlogged=False)
    if t == "lightning_rod" or t.endswith("_lightning_rod"):
        mc_id = _clean_mc_id(_get_mc_id(blk), t)
        facing = str(blk.get("facing") or (extra_props or {}).get("facing") or "up").lower()
        if "powered" in blk:
            pw_v = "true" if (blk["powered"] is True or str(blk["powered"]).lower() == "true") else "false"
        elif extra_props and "powered" in extra_props:
            pw_v = "true" if str(extra_props["powered"]).lower() == "true" else "false"
        else:
            pw_v = "false"
        return _merge_mc_state(
            mc_id,
            {"facing": facing, "powered": pw_v},
            extra_props=extra_props,
            waterlogged=is_wl,
            allow_waterlogged=True,
        )
    if t in ("water", "lava"):
        return f"minecraft:{t}[level={int(blk.get('level', 0))}]"
    if t == "bubble_column":
        drag = "false" if blk.get("upward", True) else "true"
        return f"minecraft:bubble_column[drag={drag}]"
    if t in ("oak_pressure_plate", "stone_pressure_plate"):
        mc_id = _clean_mc_id(_get_mc_id(blk), t)
        pw = "true" if int(blk.get("power", 0)) > 0 else "false"
        return _merge_mc_state(mc_id, {"powered": pw}, extra_props=extra_props)
    if t in ("light_weighted_pressure_plate", "heavy_weighted_pressure_plate"):
        return f"minecraft:{t}[power={int(blk.get('power', 0))}]"
    if t == "tripwire":
        pw = "true" if blk.get("triggered", False) else "false"
        return _merge_mc_state("tripwire", {"powered": pw}, extra_props=extra_props)
    if t in ("sculk_sensor", "calibrated_sculk_sensor"):
        p = int(blk.get("power", 0))
        phase = "active" if p > 0 else "inactive"
        p_map = {"power": str(p), "sculk_sensor_phase": phase}
        if t == "calibrated_sculk_sensor":
            p_map["facing"] = str(blk.get("facing", "north"))
        return _merge_mc_state(t, p_map, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
    if t == "daylight_detector":
        inv = "true" if blk.get("inverted", False) else "false"
        return f"minecraft:daylight_detector[inverted={inv},power={int(blk.get('power', 0))}]"
    if t == "dispenser":
        facing = blk.get("facing", "east")
        trig = "true" if blk.get("triggered", False) else "false"
        return f"minecraft:dispenser[facing={facing},triggered={trig}]"
    if t in ("iron_door", "oak_door"):
        mc_id = _clean_mc_id(_get_mc_id(blk), t)
        op = "true" if blk.get("open", False) else "false"
        base_p = {"facing": "north", "half": "lower", "open": op, "powered": op}
        if extra_props:
            for k in ("facing", "half", "hinge", "powered"):
                if k in extra_props:
                    base_p[k] = str(extra_props[k])
        return _merge_mc_state(mc_id, base_p, extra_props=extra_props)
    if t == "oak_fence_gate":
        mc_id = _clean_mc_id(_get_mc_id(blk), t)
        op = "true" if blk.get("open", False) else "false"
        base_p = {"facing": "north", "open": op, "powered": op}
        if extra_props:
            for k in ("facing", "in_wall", "powered"):
                if k in extra_props:
                    base_p[k] = str(extra_props[k])
        return _merge_mc_state(mc_id, base_p, extra_props=extra_props)
    if t == "lava_cauldron":
        return "minecraft:lava_cauldron"
    if t == "powder_snow_cauldron":
        lvl = max(0, min(3, int(blk.get("level", blk.get("signal", (extra_props or {}).get("level", 1))))))
        return "minecraft:cauldron" if lvl == 0 else f"minecraft:powder_snow_cauldron[level={lvl}]"
    if t == "water_cauldron":
        lvl = max(0, min(3, int(blk.get("level", blk.get("signal", (extra_props or {}).get("level", 1))))))
        return "minecraft:cauldron" if lvl == 0 else f"minecraft:water_cauldron[level={lvl}]"
    if t in (
        "barrel",
        "chest",
        "trapped_chest",
        "copper_chest",
        "furnace",
        "blast_furnace",
        "smoker",
        "lectern",
        "composter",
        "cauldron",
        "crafter",
        "shulker_box",
        "shelf",
    ):
        blk = dict(blk, kind=t)
        t = "container"
    if t == "glass":
        return "minecraft:glass"
    if t == "top_slab":
        mc_id = _clean_mc_id(_get_mc_id(blk), "smooth_stone_slab")
        slab_type = str(extra_props.get("type", "top")) if extra_props else "top"
        return _merge_mc_state(mc_id, {"type": slab_type}, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
    if t == "glowstone":
        return "minecraft:glowstone"
    if t == "target":
        return f"minecraft:target[power={int(blk.get('power', 0))}]"
    if t == "redstone_block":
        return "minecraft:redstone_block"
    if t == "obsidian":
        return "minecraft:obsidian"
    if t == "glazed_terracotta":
        mc_id = _clean_mc_id(_get_mc_id(blk), "cyan_glazed_terracotta")
        return _merge_mc_state(mc_id, {}, extra_props=extra_props)
    if t == "slime":
        return "minecraft:slime_block"
    if t == "honey":
        return "minecraft:honey_block"
    if t == "dust":
        p = int(blk.get("power", 0))
        sides = dust_sides(blk, by_pos) + "," if by_pos is not None and "pos" in blk else ""
        return f"minecraft:redstone_wire[{sides}power={p}]"
    if t == "torch":
        att = blk.get("attached", "down")
        lit = "true" if blk.get("lit", True) else "false"
        if att == "down":
            return f"minecraft:redstone_torch[lit={lit}]"
        # Vanilla Java: wall torch `facing` points AWAY from attached wall!
        facing = OPPOSITE_DIR.get(att, "east")
        return f"minecraft:redstone_wall_torch[facing={facing},lit={lit}]"
    if t == "repeater":
        # Vanilla Java quirk: Repeater `facing` points TOWARD REAR (opposite of signal output)!
        out_dir = blk.get("facing", "east")
        mc_facing = OPPOSITE_DIR.get(out_dir, "west")
        delay = int(blk.get("delay", 1))
        powered = "true" if blk.get("powered", False) else "false"
        locked = "true" if blk.get("locked", False) else "false"
        return f"minecraft:repeater[delay={delay},facing={mc_facing},locked={locked},powered={powered}]"
    if t == "comparator":
        out_dir = blk.get("facing", "east")
        mc_facing = OPPOSITE_DIR.get(out_dir, "west")
        mode = blk.get("mode", "compare")
        powered = "true" if int(blk.get("output", 0)) > 0 else "false"
        return f"minecraft:comparator[facing={mc_facing},mode={mode},powered={powered}]"
    if t == "observer":
        facing = blk.get("facing", "west")
        powered = "true" if blk.get("powered", False) else "false"
        return f"minecraft:observer[facing={facing},powered={powered}]"
    if t in ("piston", "sticky_piston"):
        facing = blk.get("facing", "east")
        ext = "true" if blk.get("extended", False) else "false"
        name = "minecraft:sticky_piston" if t == "sticky_piston" else "minecraft:piston"
        return f"{name}[extended={ext},facing={facing}]"
    if t == "piston_head":
        facing = blk.get("facing", "east")
        kind = "sticky" if blk.get("sticky", False) else "normal"
        return f"minecraft:piston_head[facing={facing},type={kind}]"
    if t == "lamp":
        lit = "true" if blk.get("lit", False) else "false"
        return f"minecraft:redstone_lamp[lit={lit}]"
    if t == "copper_bulb":
        mc_id = _clean_mc_id(_get_mc_id(blk), "copper_bulb")
        lit = "true" if blk.get("lit", False) else "false"
        powered = "true" if blk.get("powered", False) else "false"
        return f"minecraft:{mc_id}[lit={lit},powered={powered}]"
    if t == "lever":
        att = blk.get("attached", "down")
        powered = "true" if blk.get("powered", False) else "false"
        horiz_facing = str(blk.get("facing") or (extra_props or {}).get("facing") or "north").lower()
        if horiz_facing not in ("north", "south", "east", "west"):
            horiz_facing = "north"
        if att == "down":
            return f"minecraft:lever[face=floor,facing={horiz_facing},powered={powered}]"
        if att == "up":
            return f"minecraft:lever[face=ceiling,facing={horiz_facing},powered={powered}]"
        facing = OPPOSITE_DIR.get(att, "east")
        return f"minecraft:lever[face=wall,facing={facing},powered={powered}]"
    if t == "button":
        att = blk.get("attached", "down")
        powered = "true" if blk.get("powered", False) else "false"
        default_mat = "oak_button" if blk.get("wood", False) else "stone_button"
        mc_id = _clean_mc_id(_get_mc_id(blk), default_mat)
        horiz_facing = str(blk.get("facing") or (extra_props or {}).get("facing") or "north").lower()
        if horiz_facing not in ("north", "south", "east", "west"):
            horiz_facing = "north"
        if att == "down":
            return f"minecraft:{mc_id}[face=floor,facing={horiz_facing},powered={powered}]"
        if att == "up":
            return f"minecraft:{mc_id}[face=ceiling,facing={horiz_facing},powered={powered}]"
        facing = OPPOSITE_DIR.get(att, "east")
        return f"minecraft:{mc_id}[face=wall,facing={facing},powered={powered}]"
    if t == "container":
        ck = str(blk.get("kind", "barrel"))
        raw_mc = _get_mc_id(blk)
        if ck == "lectern":
            sig = int(blk.get("signal", 0))
            has_pages = (
                blk.get("total_pages") is not None
                or blk.get("pages") is not None
                or blk.get("page") is not None
            )
            has_book = (
                "true"
                if (
                    blk.get("has_book") is True
                    or sig > 0
                    or has_pages
                    or str((extra_props or {}).get("has_book", "")).lower() == "true"
                )
                else "false"
            )
            p_map = {
                "facing": str((extra_props or {}).get("facing", blk.get("facing", "north"))),
                "has_book": has_book,
                "powered": str((extra_props or {}).get("powered", "false")),
            }
            return _merge_mc_state(_clean_mc_id(raw_mc, "lectern"), p_map, extra_props=extra_props)
        if ck in ("chest", "trapped_chest") or _clean_mc_id(raw_mc, "") == "trapped_chest":
            mc_id = _clean_mc_id(raw_mc, "trapped_chest" if ck == "trapped_chest" else "chest")
            p_map = {
                "facing": str((extra_props or {}).get("facing", "north")),
                "type": str((extra_props or {}).get("type", "single")),
            }
            return _merge_mc_state(mc_id, p_map, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
        if ck == "copper_chest" or ck.endswith("_copper_chest"):
            mc_id = _clean_mc_id(raw_mc, ck)
            p_map = {
                "facing": str((extra_props or {}).get("facing", "north")),
                "type": str((extra_props or {}).get("type", "single")),
            }
            return _merge_mc_state(mc_id, p_map, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
        if ck in ("furnace", "blast_furnace", "smoker"):
            mc_id = _clean_mc_id(raw_mc, ck)
            p_map = {
                "facing": str((extra_props or {}).get("facing", "north")),
                "lit": str((extra_props or {}).get("lit", "false")),
            }
            return _merge_mc_state(mc_id, p_map, extra_props=extra_props)
        if ck == "composter":
            lvl = min(8, int(blk.get("signal", 0)))
            return f"minecraft:composter[level={lvl}]"
        if ck == "cauldron":
            mc_id = _clean_mc_id(raw_mc, "")
            contents = str(blk.get("contents") or "").strip().lower()
            pot_raw = blk.get("potion") or (extra_props or {}).get("potion")
            pot_s = str(pot_raw).strip().lower() if pot_raw is not None else ""
            if pot_s.startswith("minecraft:"):
                pot_s = pot_s[10:]
            if mc_id == "lava_cauldron" or contents == "lava":
                return "minecraft:lava_cauldron"
            lvl = max(0, min(3, int(blk.get("level", blk.get("signal", (extra_props or {}).get("level", 0))) or 0)))
            if mc_id == "potion_cauldron" or contents == "potion" or pot_s:
                eff_lvl = max(1, min(3, lvl if lvl > 0 else 1))
                if pot_s:
                    return f"minecraft:potion_cauldron[level={eff_lvl},potion={pot_s}]"
                return f"minecraft:potion_cauldron[level={eff_lvl}]"
            if lvl == 0:
                return "minecraft:cauldron"
            if mc_id == "powder_snow_cauldron" or contents == "powder_snow":
                return f"minecraft:powder_snow_cauldron[level={lvl}]"
            return f"minecraft:water_cauldron[level={lvl}]"
        if ck == "crafter":
            p_map = {
                "orientation": str((extra_props or {}).get("orientation", "north_up")),
                "triggered": str((extra_props or {}).get("triggered", "false")),
            }
            return _merge_mc_state(_clean_mc_id(raw_mc, "crafter"), p_map, extra_props=extra_props)
        if ck == "shulker_box" or ck.endswith("_shulker_box"):
            color = str(blk.get("color") or "").strip().lower()
            default_id = f"{color}_shulker_box" if color else ck
            mc_id = _clean_mc_id(raw_mc, default_id)
            p_map = {"facing": str((extra_props or {}).get("facing", "up"))}
            return _merge_mc_state(mc_id, p_map, extra_props=extra_props)
        if ck == "shelf" or ck.endswith("_shelf"):
            mc_id = _clean_mc_id(raw_mc, "oak_shelf" if ck == "shelf" else ck)
            p_map = {"facing": str((extra_props or {}).get("facing", "north"))}
            return _merge_mc_state(mc_id, p_map, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
        p_map = {
            "facing": str((extra_props or {}).get("facing", "up")),
            "open": str((extra_props or {}).get("open", "false")),
        }
        return _merge_mc_state(_clean_mc_id(raw_mc, "barrel"), p_map, extra_props=extra_props)
    if t == "hopper":
        facing = blk.get("facing", "down")
        enabled = "false" if blk.get("locked", False) else "true"
        return f"minecraft:hopper[enabled={enabled},facing={facing}]"
    if t == "dropper":
        facing = blk.get("facing", "east")
        trig = "true" if blk.get("triggered", False) else "false"
        return f"minecraft:dropper[facing={facing},triggered={trig}]"
    if t == "note_block":
        note = int(blk.get("note", 0))
        powered = "true" if blk.get("powered", False) else "false"
        return _merge_mc_state("note_block", {"note": str(note), "powered": powered}, extra_props=extra_props)
    if t == "rail":
        rk = blk.get("kind", "powered")
        axis = str(blk.get("axis", "east_west"))
        powered = "true" if blk.get("powered", False) else "false"
        if rk == "normal":
            return _merge_mc_state("rail", {"shape": axis}, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
        mc_id = {
            "powered": "powered_rail",
            "activator": "activator_rail",
            "detector": "detector_rail",
        }.get(rk, "powered_rail")
        return _merge_mc_state(
            mc_id,
            {"powered": powered, "shape": axis},
            extra_props=extra_props,
            waterlogged=is_wl,
            allow_waterlogged=True,
        )
    if t == "trapdoor":
        mc_id = _clean_mc_id(_get_mc_id(blk), "iron_trapdoor")
        op = "true" if blk.get("open", False) else "false"
        base_p = {"facing": "north", "half": "bottom", "open": op, "powered": op}
        if extra_props:
            for k in ("facing", "half", "powered"):
                if k in extra_props:
                    base_p[k] = str(extra_props[k])
        return _merge_mc_state(mc_id, base_p, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
    if t == "beacon" or t == "banner" or t.endswith("_banner") or t in ("command_block", "repeating_command_block", "chain_command_block"):
        mc_id = _clean_mc_id(_get_mc_id(blk), t)
        return _merge_mc_state(mc_id, {}, extra_props=extra_props, waterlogged=False, allow_waterlogged=False)
    if t == "creaking_heart":
        raw_state = blk.get("creaking_heart_state")
        if raw_state is None and extra_props:
            raw_state = extra_props.get("creaking_heart_state")
        if raw_state is None and extra_props and "active" in extra_props:
            raw_state = "awake" if str(extra_props["active"]).lower() == "true" else "dormant"
        ch_state = str(raw_state or "uprooted").strip().lower()
        if ch_state not in ("uprooted", "dormant", "awake"):
            ch_state = "uprooted"
        ch_axis = str(blk.get("axis") or (extra_props or {}).get("axis") or "y").strip().lower()
        if ch_axis not in ("x", "y", "z"):
            ch_axis = "y"
        return _merge_mc_state(
            "creaking_heart",
            {"axis": ch_axis, "creaking_heart_state": ch_state},
            extra_props=extra_props,
            waterlogged=False,
            allow_waterlogged=False,
        )
    if t == "pale_hanging_moss":
        if "tip" in blk:
            tip_v = "true" if (blk["tip"] is True or str(blk["tip"]).lower() == "true") else "false"
        elif extra_props and "tip" in extra_props:
            tip_v = "true" if str(extra_props["tip"]).lower() == "true" else "false"
        else:
            tip_v = "false"
        return _merge_mc_state(
            "pale_hanging_moss",
            {"tip": tip_v},
            extra_props=extra_props,
            waterlogged=False,
            allow_waterlogged=False,
        )
    if t in ("open_eyeblossom", "closed_eyeblossom"):
        return f"minecraft:{t}"
    if t == "resin_clump":
        return _merge_mc_state("resin_clump", {}, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
    if t == "trial_spawner":
        ts_state = str(
            blk.get("trial_spawner_state")
            or (extra_props or {}).get("trial_spawner_state")
            or "waiting_for_players"
        ).strip().lower()
        if "ominous" in blk:
            om_v = "true" if (blk["ominous"] is True or str(blk["ominous"]).lower() == "true") else "false"
        elif extra_props and "ominous" in extra_props:
            om_v = "true" if str(extra_props["ominous"]).lower() == "true" else "false"
        else:
            om_v = "false"
        return _merge_mc_state(
            "trial_spawner",
            {"ominous": om_v, "trial_spawner_state": ts_state},
            extra_props=extra_props,
            waterlogged=False,
            allow_waterlogged=False,
        )
    if t == "vault":
        v_state = str(blk.get("vault_state") or (extra_props or {}).get("vault_state") or "inactive").strip().lower()
        fac = str(blk.get("facing") or (extra_props or {}).get("facing") or "north").strip().lower()
        if "ominous" in blk:
            om_v = "true" if (blk["ominous"] is True or str(blk["ominous"]).lower() == "true") else "false"
        elif extra_props and "ominous" in extra_props:
            om_v = "true" if str(extra_props["ominous"]).lower() == "true" else "false"
        else:
            om_v = "false"
        return _merge_mc_state(
            "vault",
            {"facing": fac, "ominous": om_v, "vault_state": v_state},
            extra_props=extra_props,
            waterlogged=False,
            allow_waterlogged=False,
        )
    if t == "potion_cauldron":
        lvl = max(1, min(3, int(blk.get("level", blk.get("signal", (extra_props or {}).get("level", 1))) or 1)))
        pot_raw = blk.get("potion") or (extra_props or {}).get("potion")
        pot_s = str(pot_raw).strip().lower() if pot_raw is not None else ""
        if pot_s.startswith("minecraft:"):
            pot_s = pot_s[10:]
        if pot_s:
            return f"minecraft:potion_cauldron[level={lvl},potion={pot_s}]"
        return f"minecraft:potion_cauldron[level={lvl}]"
    if t == "chiseled_bookshelf":
        clean_bs_props = {
            k: v for k, v in (extra_props or {}).items() if str(k) != "last_interacted_slot"
        }
        p_map_bs: Dict[str, str] = {
            "facing": str(clean_bs_props.get("facing", blk.get("facing", "north"))),
        }
        for i_bs in range(6):
            sk = f"slot_{i_bs}_occupied"
            if sk in blk:
                v_bs = blk[sk]
                p_map_bs[sk] = "true" if (v_bs is True or str(v_bs).lower() == "true") else "false"
            elif sk in clean_bs_props:
                p_map_bs[sk] = "true" if str(clean_bs_props[sk]).lower() == "true" else "false"
            else:
                p_map_bs[sk] = "false"
        return _merge_mc_state("chiseled_bookshelf", p_map_bs, extra_props=clean_bs_props)
    if t == "mob_spawner":
        return _merge_mc_state("spawner", {}, extra_props=extra_props, waterlogged=False, allow_waterlogged=False)
    # Universal Minecraft 1.21.4 block preservation (all 1,097+ blocks + blockstate props + waterlogged)
    if isinstance(t, str) and t and all(ch.isalnum() or ch == "_" for ch in t):
        mc_id = _clean_mc_id(_get_mc_id(blk), t)
        return _merge_mc_state(mc_id, {}, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
    return "minecraft:stone"


_SNBT_SIMPLE_KEY_RE = re.compile(r"^[A-Za-z0-9_+.-]+$")


def _snbt_key(k: str) -> str:
    return k if _SNBT_SIMPLE_KEY_RE.match(k) else json.dumps(k)


def _nbt_to_snbt(val: Any) -> str:
    """Serialize typed NbtTag / dict NBT structures to valid Minecraft Java 1.21.4 SNBT."""
    from .schematics import (
        NbtTag,
        TAG_BYTE,
        TAG_BYTE_ARRAY,
        TAG_COMPOUND,
        TAG_DOUBLE,
        TAG_FLOAT,
        TAG_INT,
        TAG_INT_ARRAY,
        TAG_LIST,
        TAG_LONG,
        TAG_LONG_ARRAY,
        TAG_SHORT,
        TAG_STRING,
    )

    if isinstance(val, NbtTag):
        tt, v = val.tag_type, val.value
        if tt == TAG_BYTE:
            return f"{int(v)}b"
        if tt == TAG_SHORT:
            return f"{int(v)}s"
        if tt == TAG_INT:
            return str(int(v))
        if tt == TAG_LONG:
            return f"{int(v)}L"
        if tt == TAG_FLOAT:
            return f"{float(v):g}f"
        if tt == TAG_DOUBLE:
            return f"{float(v):g}d"
        if tt == TAG_STRING:
            return json.dumps(str(v))
        if tt == TAG_BYTE_ARRAY:
            return "[B;" + ",".join(f"{int(b)}b" for b in bytes(v)) + "]"
        if tt == TAG_INT_ARRAY:
            return "[I;" + ",".join(str(int(x)) for x in v) + "]"
        if tt == TAG_LONG_ARRAY:
            return "[L;" + ",".join(f"{int(x)}L" for x in v) + "]"
        if tt == TAG_LIST:
            _, items = v
            return "[" + ",".join(_nbt_to_snbt(it) for it in items) + "]"
        if tt == TAG_COMPOUND:
            return "{" + ",".join(f"{_snbt_key(str(k))}:{_nbt_to_snbt(vv)}" for k, vv in v.items()) + "}"
    if isinstance(val, dict):
        return "{" + ",".join(f"{_snbt_key(str(k))}:{_nbt_to_snbt(vv)}" for k, vv in val.items()) + "}"
    if isinstance(val, bool):
        return "1b" if val else "0b"
    if isinstance(val, int):
        return str(val)
    if isinstance(val, float):
        return f"{val:g}d"
    if isinstance(val, str):
        return json.dumps(val)
    if isinstance(val, (list, tuple)):
        return "[" + ",".join(_nbt_to_snbt(it) for it in val) + "]"
    return json.dumps(str(val))


_SNBT_INT_RE = re.compile(r"^[+-]?\d+(?:[bBsSlLiI])?$")
_SNBT_FLOAT_RE = re.compile(
    r"^[+-]?(?:(?:\d+\.\d*|\.\d+)(?:[eE][+-]?\d+)?|\d+[eE][+-]?\d+)[fFdD]?$|^[+-]?\d+[fFdD]$"
)
_SNBT_ARRAY_PREFIX_RE = re.compile(r"^([BILbil])\s*;")


class _SnbtParser:
    """Pure-Python recursive-descent parser for Minecraft Java SNBT (1.13..1.21.5+)."""

    __slots__ = ("text", "pos", "n")

    def __init__(self, text: str, pos: int = 0) -> None:
        self.text = text
        self.pos = pos
        self.n = len(text)

    def _skip_ws(self) -> None:
        t = self.text
        p = self.pos
        n = self.n
        while p < n and t[p] in " \t\r\n":
            p += 1
        self.pos = p

    def _peek(self) -> str:
        return self.text[self.pos] if self.pos < self.n else ""

    def parse_value(self) -> Any:
        self._skip_ws()
        if self.pos >= self.n:
            raise ValueError(f"Unexpected end of SNBT input at pos {self.pos}")
        ch = self.text[self.pos]
        if ch == "{":
            return self._parse_compound()
        if ch == "[":
            return self._parse_list_or_array()
        if ch in ('"', "'"):
            return self._parse_quoted_string()
        return self._parse_unquoted_scalar()

    def _parse_compound(self) -> Dict[str, Any]:
        assert self.text[self.pos] == "{"
        self.pos += 1
        out: Dict[str, Any] = {}
        self._skip_ws()
        if self._peek() == "}":
            self.pos += 1
            return out
        while self.pos < self.n:
            self._skip_ws()
            if self._peek() == "}":
                self.pos += 1
                return out
            key = self._parse_key()
            self._skip_ws()
            if self._peek() != ":":
                raise ValueError(f"Expected ':' after SNBT key {key!r} at pos {self.pos}")
            self.pos += 1
            val = self.parse_value()
            out[key] = val
            self._skip_ws()
            nxt = self._peek()
            if nxt == ",":
                self.pos += 1
                self._skip_ws()
                if self._peek() == "}":
                    self.pos += 1
                    return out
            elif nxt == "}":
                self.pos += 1
                return out
            else:
                raise ValueError(f"Expected ',' or '}}' in SNBT compound at pos {self.pos}, got {nxt!r}")
        raise ValueError("Unterminated SNBT compound (missing '}')")

    def _parse_key(self) -> str:
        self._skip_ws()
        ch = self._peek()
        if ch in ('"', "'"):
            return self._parse_quoted_string()
        start = self.pos
        t = self.text
        n = self.n
        while self.pos < n and t[self.pos] not in " \t\r\n:,{}[]":
            self.pos += 1
        if self.pos == start:
            raise ValueError(f"Empty SNBT compound key at pos {self.pos}")
        return t[start : self.pos]

    def _parse_list_or_array(self) -> List[Any]:
        assert self.text[self.pos] == "["
        self.pos += 1
        self._skip_ws()
        if self._peek() == "]":
            self.pos += 1
            return []
        # Check typed arrays: [B; ...], [I; ...], [L; ...]
        m = _SNBT_ARRAY_PREFIX_RE.match(self.text[self.pos : self.pos + 8])
        if m:
            self.pos += m.end()
            self._skip_ws()
            if self._peek() == "]":
                self.pos += 1
                return []
        items: List[Any] = []
        while self.pos < self.n:
            self._skip_ws()
            if self._peek() == "]":
                self.pos += 1
                return items
            items.append(self.parse_value())
            self._skip_ws()
            nxt = self._peek()
            if nxt == ",":
                self.pos += 1
                self._skip_ws()
                if self._peek() == "]":
                    self.pos += 1
                    return items
            elif nxt == "]":
                self.pos += 1
                return items
            else:
                raise ValueError(f"Expected ',' or ']' in SNBT list at pos {self.pos}, got {nxt!r}")
        raise ValueError("Unterminated SNBT list (missing ']')")

    def _parse_quoted_string(self) -> str:
        quote = self.text[self.pos]
        self.pos += 1
        chars: List[str] = []
        t = self.text
        n = self.n
        while self.pos < n:
            ch = t[self.pos]
            self.pos += 1
            if ch == quote:
                return "".join(chars)
            if ch == "\\":
                if self.pos >= n:
                    raise ValueError("Unterminated escape sequence in SNBT string")
                esc = t[self.pos]
                self.pos += 1
                if esc == "n":
                    chars.append("\n")
                elif esc == "r":
                    chars.append("\r")
                elif esc == "t":
                    chars.append("\t")
                elif esc == "b":
                    chars.append("\b")
                elif esc == "f":
                    chars.append("\f")
                elif esc in ('"', "'", "\\", "/"):
                    chars.append(esc)
                elif esc == "u" and self.pos + 4 <= n:
                    hex_str = t[self.pos : self.pos + 4]
                    try:
                        chars.append(chr(int(hex_str, 16)))
                        self.pos += 4
                    except ValueError:
                        chars.append("u")
                else:
                    chars.append(esc)
            else:
                chars.append(ch)
        raise ValueError(f"Unterminated SNBT string (missing {quote!r})")

    def _parse_unquoted_scalar(self) -> Any:
        start = self.pos
        t = self.text
        n = self.n
        while self.pos < n and t[self.pos] not in " \t\r\n,{}[]":
            self.pos += 1
        tok = t[start : self.pos]
        if not tok:
            raise ValueError(f"Unexpected token {self._peek()!r} in SNBT at pos {self.pos}")
        if tok == "true":
            return True
        if tok == "false":
            return False
        if _SNBT_INT_RE.match(tok):
            raw_num = tok[:-1] if tok[-1] in "bBsSlLiI" else tok
            return int(raw_num)
        if _SNBT_FLOAT_RE.match(tok):
            raw_flt = tok[:-1] if tok[-1] in "fFdD" else tok
            return float(raw_flt)
        return tok


def parse_snbt_prefix(text: str, pos: int = 0) -> Tuple[Any, int]:
    """Parse one SNBT value starting at `pos` in `text`, returning `(value, end_pos)`."""
    parser = _SnbtParser(text, pos=pos)
    val = parser.parse_value()
    return val, parser.pos


def parse_snbt(text: str) -> Any:
    """Parse a Minecraft Java SNBT string into Python dict/list/int/float/bool/str values.

    Supports compounds `{k: v}`, lists `[...]`, typed arrays `[B; ...]`, `[I; ...]`, `[L; ...]`,
    typed numeric scalars (`12b`, `3s`, `42`, `100L`, `1.5f`, `2.5d`), booleans (`true`/`false`),
    single/double-quoted strings with escapes, unquoted strings, and nested NBT components.
    """
    if not isinstance(text, str):
        raise TypeError(f"parse_snbt expects str, got {type(text).__name__}")
    parser = _SnbtParser(text, pos=0)
    val = parser.parse_value()
    parser._skip_ws()
    if parser.pos != parser.n:
        raise ValueError(
            f"Unexpected trailing SNBT content at pos {parser.pos}: {text[parser.pos : parser.pos + 24]!r}"
        )
    return val


def _greedy_fill_boxes(
    state_grid: Dict[Tuple[int, int, int], str],
) -> List[Tuple[Tuple[int, int, int], Tuple[int, int, int], str]]:
    """Greedy 3D box-merging (1D/2D/3D RLE) of identical NBT-free structural blocks into minimal fill/setblock regions."""
    consumed: set = set()
    boxes: List[Tuple[Tuple[int, int, int], Tuple[int, int, int], str]] = []
    for pos in sorted(state_grid.keys(), key=lambda p: (p[1], p[2], p[0])):
        if pos in consumed:
            continue
        x0, y0, z0 = pos
        st = state_grid[pos]
        # 1. Expand along +X
        x1 = x0
        while (x1 + 1, y0, z0) not in consumed and state_grid.get((x1 + 1, y0, z0)) == st:
            x1 += 1
        # 2. Expand along +Z
        z1 = z0
        while all(
            (x, y0, z1 + 1) not in consumed and state_grid.get((x, y0, z1 + 1)) == st
            for x in range(x0, x1 + 1)
        ):
            z1 += 1
        # 3. Expand along +Y
        y1 = y0
        while all(
            (x, y1 + 1, z) not in consumed and state_grid.get((x, y1 + 1, z)) == st
            for z in range(z0, z1 + 1)
            for x in range(x0, x1 + 1)
        ):
            y1 += 1
        for y in range(y0, y1 + 1):
            for z in range(z0, z1 + 1):
                for x in range(x0, x1 + 1):
                    consumed.add((x, y, z))
        boxes.append(((x0, y0, z0), (x1, y1, z1), st))
    return boxes


def _split_fill_box(
    x0: int,
    y0: int,
    z0: int,
    x1: int,
    y1: int,
    z1: int,
    max_vol: int = 32768,
) -> List[Tuple[Tuple[int, int, int], Tuple[int, int, int]]]:
    """Split a 3D cuboid into axis-aligned sub-boxes each with volume <= `max_vol` (vanilla `/fill` limit: 32,768)."""
    ax0, ax1 = (x0, x1) if x0 <= x1 else (x1, x0)
    ay0, ay1 = (y0, y1) if y0 <= y1 else (y1, y0)
    az0, az1 = (z0, z1) if z0 <= z1 else (z1, z0)
    limit = max(1, int(max_vol))
    out: List[Tuple[Tuple[int, int, int], Tuple[int, int, int]]] = []
    stack: List[Tuple[int, int, int, int, int, int]] = [(ax0, ay0, az0, ax1, ay1, az1)]
    while stack:
        bx0, by0, bz0, bx1, by1, bz1 = stack.pop()
        dx = bx1 - bx0 + 1
        dy = by1 - by0 + 1
        dz = bz1 - bz0 + 1
        if dx * dy * dz <= limit:
            out.append(((bx0, by0, bz0), (bx1, by1, bz1)))
            continue
        # Split along the longest axis in half (push high half first so low half emits first)
        if dx >= dy and dx >= dz and dx > 1:
            mid = bx0 + (dx // 2) - 1
            stack.append((mid + 1, by0, bz0, bx1, by1, bz1))
            stack.append((bx0, by0, bz0, mid, by1, bz1))
        elif dz >= dy and dz > 1:
            mid = bz0 + (dz // 2) - 1
            stack.append((bx0, by0, mid + 1, bx1, by1, bz1))
            stack.append((bx0, by0, bz0, bx1, by1, mid))
        elif dy > 1:
            mid = by0 + (dy // 2) - 1
            stack.append((bx0, mid + 1, bz0, bx1, by1, bz1))
            stack.append((bx0, by0, bz0, bx1, mid, bz1))
        else:
            out.append(((bx0, by0, bz0), (bx1, by1, bz1)))
    return out


def split_mcfunction(
    text: str,
    max_commands_per_file: int = 60000,
) -> List[str]:
    """Split a `.mcfunction` script into parts of at most `max_commands_per_file` commands each.

    Keeps each part safely under Minecraft's `maxCommandChainLength=65536` limit while preserving
    leading header comments on part 0 and tagging each chunk with `# Part i/N`.
    """
    cap = int(max_commands_per_file)
    if cap <= 0:
        raise ValueError(f"max_commands_per_file must be > 0, got {max_commands_per_file}")
    header_comments: List[str] = []
    cmd_lines: List[str] = []
    seen_cmd = False
    for raw_ln in str(text or "").splitlines():
        s = raw_ln.strip()
        if not s:
            continue
        if s.startswith("#"):
            if not seen_cmd:
                header_comments.append(raw_ln)
            continue
        seen_cmd = True
        cmd_lines.append(raw_ln)

    if len(cmd_lines) <= cap:
        out_lines = list(header_comments) + list(cmd_lines)
        return [("\n".join(out_lines) + "\n") if out_lines else "# Empty mcfunction\n"]

    parts: List[str] = []
    total_parts = (len(cmd_lines) + cap - 1) // cap
    for idx in range(total_parts):
        chunk = cmd_lines[idx * cap : (idx + 1) * cap]
        part_lines: List[str] = []
        if idx == 0 and header_comments:
            part_lines.extend(header_comments)
        part_lines.append(f"# Part {idx + 1}/{total_parts} ({len(chunk)} commands)")
        part_lines.extend(chunk)
        parts.append("\n".join(part_lines) + "\n")
    return parts


def export_mcfunction(
    circuit: Dict[str, Any],
    origin: Tuple[int, int, int] = (0, 0, 0),
    include_nbt: bool = False,
    compress_fill: bool = False,
    data_merge: bool = False,
    absolute: bool = False,
    positioned_origin: Optional[Tuple[int, int, int]] = None,
    clear_area: bool = True,
    max_commands_per_file: Optional[int] = None,
) -> Union[str, List[str]]:
    """Export circuit as Minecraft Java 1.21.4 .mcfunction commands (structural blocks placed first!).

    When `include_nbt=True`, appends BlockEntity SNBT (`{Items:[...]}`, Lectern `Book`/`Page`,
    Crafter `disabled_slots`, signs, jukeboxes, bookshelves) to `setblock` commands and emits
    `summon` commands for entities.
    When `data_merge=True` (with `include_nbt=True`), emits clean `setblock`/`fill` geometry
    first, followed by separate `data merge block ~x ~y ~z {...}` commands for BlockEntities.
    When `compress_fill=True`, merges identical NBT-free structural blocks in pass 1 into greedy
    1D/3D `fill` regions to dramatically reduce command count on large builds.
    When `absolute=True`, emits integer `x y z` coordinates instead of relative `~x ~y ~z`.
    When `positioned_origin=(px, py, pz)` is provided, prefixes commands with `execute positioned px py pz run `.
    When `clear_area=False`, skips the initial air-clearing `/fill` commands.
    """
    blocks = circuit.get("blocks", [])
    if not blocks:
        empty_txt = f"# RSEngineMC empty circuit '{circuit.get('name', 'unnamed')}'\n"
        if max_commands_per_file is not None:
            return split_mcfunction(empty_txt, max_commands_per_file=int(max_commands_per_file))
        return empty_txt

    xs = [int(b["pos"][0]) for b in blocks]
    ys = [int(b["pos"][1]) for b in blocks]
    zs = [int(b["pos"][2]) for b in blocks]
    min_x, max_x = min(xs), max(xs)
    min_y, max_y = min(ys), max(ys)
    min_z, max_z = min(zs), max(zs)

    ox, oy, oz = int(origin[0]), int(origin[1]), int(origin[2])
    use_abs = bool(absolute)
    if positioned_origin is not None:
        cmd_prefix = (
            f"execute positioned {int(positioned_origin[0])} "
            f"{int(positioned_origin[1])} {int(positioned_origin[2])} run "
        )
    else:
        cmd_prefix = ""

    def _ci(v: int) -> str:
        return str(v) if use_abs else f"~{v}"

    def _cf(v: float) -> str:
        return f"{v:g}" if use_abs else f"~{v:g}"

    lines = [
        f"# RSEngineMC export: {circuit.get('name', 'unnamed')}",
        f"# Size: {max_x - min_x + 1}x{max_y - min_y + 1}x{max_z - min_z + 1} ({len(blocks)} blocks)",
    ]
    if isinstance(circuit.get("environment"), dict) and circuit["environment"]:
        lines.append(
            "# rsforge:environment "
            + json.dumps(circuit["environment"], separators=(",", ":"), sort_keys=True)
        )
    if clear_area:
        for (cx0, cy0, cz0), (cx1, cy1, cz1) in _split_fill_box(
            ox, oy, oz, ox + max_x - min_x, oy + max_y - min_y, oz + max_z - min_z
        ):
            lines.append(
                f"{cmd_prefix}fill {_ci(cx0)} {_ci(cy0)} {_ci(cz0)} {_ci(cx1)} {_ci(cy1)} {_ci(cz1)} minecraft:air"
            )

    by_pos = blocks_by_pos(blocks)
    # Pass 1: Structural / independent blocks
    pass1 = [b for b in blocks if b.get("type") not in DEPENDENT_TYPES]
    # Pass 2: Attached components (dust, torches, diodes, levers, rails)
    pass2 = [b for b in blocks if b.get("type") in DEPENDENT_TYPES]

    wl_set = {
        (int(p[0]), int(p[1]), int(p[2]))
        for p in (circuit.get("waterlogged") or [])
        if p and len(p) >= 3
    }
    for b in blocks:
        bp = b.get("pos")
        if bp and len(bp) >= 3:
            if b.get("waterlogged") is True or (
                isinstance(b.get("props"), dict) and str(b["props"].get("waterlogged", "")).lower() == "true"
            ):
                wl_set.add((int(bp[0]), int(bp[1]), int(bp[2])))

    be_by_rel: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    inv_by_rel: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for inv in circuit.get("inventories", []) or []:
        ip = inv.get("pos")
        if ip and len(ip) >= 3:
            inv_by_rel[(int(ip[0]) - min_x, int(ip[1]) - min_y, int(ip[2]) - min_z)] = inv

    from .schematics import _sync_blockstate_for_export

    if include_nbt:
        from .schematics import _collect_block_entities_nbt

        pos_map = {
            (int(b["pos"][0]) - min_x, int(b["pos"][1]) - min_y, int(b["pos"][2]) - min_z): b
            for b in blocks
        }
        for rel_pos, te_comp in _collect_block_entities_nbt(circuit, pos_map, min_x, min_y, min_z):
            be_by_rel[rel_pos] = te_comp

    emit_inline_nbt = bool(include_nbt) and not bool(data_merge)

    def _emit_setblock(b: Dict[str, Any]) -> None:
        x, y, z = int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2])
        rx_rel, ry_rel, rz_rel = x - min_x, y - min_y, z - min_z
        rx, ry, rz = ox + rx_rel, oy + ry_rel, oz + rz_rel
        eff_b = _sync_blockstate_for_export(b, inv_by_rel.get((rx_rel, ry_rel, rz_rel)))
        state = to_minecraft_blockstate(eff_b, waterlogged=((x, y, z) in wl_set), by_pos=by_pos)
        snbt_suffix = ""
        if emit_inline_nbt and (rx_rel, ry_rel, rz_rel) in be_by_rel:
            te_body = {
                k: v
                for k, v in be_by_rel[(rx_rel, ry_rel, rz_rel)].items()
                if k not in ("id", "Id", "x", "y", "z", "Pos")
            }
            if te_body:
                snbt_suffix = _nbt_to_snbt(te_body)
        lines.append(f"{cmd_prefix}setblock {_ci(rx)} {_ci(ry)} {_ci(rz)} {state}{snbt_suffix}")

    if compress_fill:
        mergeable: Dict[Tuple[int, int, int], str] = {}
        nbt_pass1: List[Dict[str, Any]] = []
        for b in sorted(pass1, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
            x, y, z = int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2])
            rel = (x - min_x, y - min_y, z - min_z)
            has_nbt = emit_inline_nbt and rel in be_by_rel and any(
                k not in ("id", "Id", "x", "y", "z", "Pos") for k in be_by_rel[rel]
            )
            if has_nbt:
                nbt_pass1.append(b)
            else:
                eff_b = _sync_blockstate_for_export(b, inv_by_rel.get(rel))
                mergeable[rel] = to_minecraft_blockstate(eff_b, waterlogged=((x, y, z) in wl_set), by_pos=by_pos)
        for (x0, y0, z0), (x1, y1, z1), st in _greedy_fill_boxes(mergeable):
            for (sx0, sy0, sz0), (sx1, sy1, sz1) in _split_fill_box(x0, y0, z0, x1, y1, z1):
                if sx0 == sx1 and sy0 == sy1 and sz0 == sz1:
                    lines.append(f"{cmd_prefix}setblock {_ci(ox + sx0)} {_ci(oy + sy0)} {_ci(oz + sz0)} {st}")
                else:
                    lines.append(
                        f"{cmd_prefix}fill {_ci(ox + sx0)} {_ci(oy + sy0)} {_ci(oz + sz0)} "
                        f"{_ci(ox + sx1)} {_ci(oy + sy1)} {_ci(oz + sz1)} {st}"
                    )
        for b in nbt_pass1:
            _emit_setblock(b)
        for b in sorted(pass2, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
            _emit_setblock(b)
    else:
        for grp in (pass1, pass2):
            for b in sorted(grp, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
                _emit_setblock(b)

    if include_nbt and data_merge and be_by_rel:
        for (rx_rel, ry_rel, rz_rel), te_comp in sorted(be_by_rel.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
            te_body = {
                k: v
                for k, v in te_comp.items()
                if k not in ("id", "Id", "x", "y", "z", "Pos")
            }
            if te_body:
                lines.append(
                    f"{cmd_prefix}data merge block {_ci(ox + rx_rel)} {_ci(oy + ry_rel)} {_ci(oz + rz_rel)} {_nbt_to_snbt(te_body)}"
                )

    if include_nbt and circuit.get("entities"):
        from .schematics import NbtTag, _nest_linked_riders, _serialize_entity_nbt

        # Positions inside the summon NBT are absolute, so they include every origin known at export time.
        px, py, pz = (int(v) for v in positioned_origin) if positioned_origin is not None and not absolute else (0, 0, 0)
        ent_offset = (float(min_x - ox - px), float(min_y - oy - py), float(min_z - oz - pz))
        for ent in _nest_linked_riders(circuit.get("entities")):
            ent_comp = _serialize_entity_nbt(ent, offset=ent_offset)
            id_tag = ent_comp.get("id")
            mc_ent_id = str(id_tag.value if isinstance(id_tag, NbtTag) else id_tag or "minecraft:armor_stand")
            pos_raw = ent.get("pos") or [min_x + 0.5, float(min_y), min_z + 0.5]
            ex = ox + (float(pos_raw[0]) - min_x)
            ey = oy + (float(pos_raw[1]) - min_y)
            ez = oz + (float(pos_raw[2]) - min_z)
            ent_body = {k: v for k, v in ent_comp.items() if k not in ("id", "Id", "Pos")}
            snbt_ent = f" {_nbt_to_snbt(ent_body)}" if ent_body else ""
            lines.append(f"{cmd_prefix}summon {mc_ent_id} {_cf(ex)} {_cf(ey)} {_cf(ez)}{snbt_ent}")

    full_text = "\n".join(lines) + "\n"
    if max_commands_per_file is not None:
        return split_mcfunction(full_text, max_commands_per_file=int(max_commands_per_file))
    return full_text


def _sanitize_datapack_id(raw: Any, fallback: str) -> str:
    s = re.sub(r"[^a-z0-9_.-]+", "_", str(raw or "").strip().lower()).strip("_.-")
    return s or fallback


_DATAPACK_PACK_FORMAT_MAP: Dict[str, int] = {
    "1.21": 48,
    "1.21.0": 48,
    "1.21.1": 48,
    "1.21.2": 57,
    "1.21.3": 57,
    "1.21.4": 61,
    "1.21.5": 71,
    "1.21.6": 80,
    "1.21.7": 81,
    "1.21.8": 81,
    "1.21.9": 88,
    "1.21.10": 88,
    "1.21.11": 94,
    "26.1": 94,
}


def resolve_datapack_pack_format(mc_version: str = "1.21.4") -> int:
    """Map a Minecraft Java version string (e.g. '1.21', '1.21.2', '1.21.4', '1.21.5', 'java_1_21_4') to its exact pack_format."""
    raw = str(mc_version or "1.21.4").strip().lower()
    if raw.isdigit():
        return int(raw)
    norm = raw.replace("-", ".").replace("_", ".")
    if norm.startswith("java."):
        norm = norm[5:]
    if norm.startswith("v") and len(norm) > 1 and norm[1].isdigit():
        norm = norm[1:]
    if norm in _DATAPACK_PACK_FORMAT_MAP:
        return _DATAPACK_PACK_FORMAT_MAP[norm]
    raise ValueError(
        f"Unsupported datapack mc_version '{mc_version}'. "
        f"Supported versions: {', '.join(sorted(_DATAPACK_PACK_FORMAT_MAP.keys()))}."
    )


def export_datapack(
    circuit: Any,
    out_zip_path: str | Path,
    namespace: str = "rsforge",
    origin: Tuple[int, int, int] = (0, 0, 0),
    include_nbt: bool = True,
    compress_fill: bool = True,
    clear_area: bool = True,
    max_commands_per_file: int = 60000,
    structure_name: Optional[str] = None,
    mc_version: str = "1.21.4",
    load_tag: bool = False,
) -> Path:
    """Build a drop-in Minecraft Java 1.21+ Datapack `.zip` (pure stdlib `zipfile`).

    Contents:
      - `pack.mcmeta` (`pack_format` mapped from `mc_version`: 48 for 1.21, 57 for 1.21.2, 61 for 1.21.4, 71 for 1.21.5)
      - `data/<ns>/function/build.mcfunction` (auto-splitting into `part_00.mcfunction`,
        `part_01.mcfunction`, ... whenever commands exceed `max_commands_per_file=60000`
        to stay safely under vanilla `maxCommandChainLength=65536`)
      - `data/<ns>/function/clear.mcfunction` (chunked <= 32,768 air-clear `/fill` commands)
      - `data/<ns>/function/reset_inputs.mcfunction` (resets all circuit input ports to 0/OFF)
      - `data/<ns>/structure/<name>.nbt` (lossless Java 1.21+ Structure `.nbt`)
      - Optional `data/minecraft/tags/function/load.json` when `load_tag=True`
    """
    from .schematics import save_structure_nbt

    pack_format = resolve_datapack_pack_format(mc_version)
    c_dict = circuit.to_dict() if hasattr(circuit, "to_dict") and callable(circuit.to_dict) else dict(circuit or {})
    ns = _sanitize_datapack_id(namespace, "rsforge")
    raw_name = structure_name if structure_name is not None else c_dict.get("name", "circuit")
    struct_name = _sanitize_datapack_id(raw_name, "circuit")
    ox, oy, oz = int(origin[0]), int(origin[1]), int(origin[2])
    cap = int(max_commands_per_file)
    if cap <= 0:
        raise ValueError(f"max_commands_per_file must be > 0, got {max_commands_per_file}")

    blocks = list(c_dict.get("blocks") or [])
    if blocks:
        xs = [int(b["pos"][0]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
        ys = [int(b["pos"][1]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
        zs = [int(b["pos"][2]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        min_z, max_z = min(zs), max(zs)
    else:
        min_x = max_x = min_y = max_y = min_z = max_z = 0

    full_build_mcf = export_mcfunction(
        c_dict,
        origin=(ox, oy, oz),
        include_nbt=bool(include_nbt),
        compress_fill=bool(compress_fill),
        clear_area=bool(clear_area),
    )
    assert isinstance(full_build_mcf, str)
    parts = split_mcfunction(full_build_mcf, max_commands_per_file=cap)

    # Clear area script
    clear_lines: List[str] = [
        f"# RSEngineMC Datapack clear script for '{c_dict.get('name', struct_name)}'",
        f"# Clears {max_x - min_x + 1}x{max_y - min_y + 1}x{max_z - min_z + 1} volume at ~{ox} ~{oy} ~{oz}",
    ]
    if blocks:
        for (cx0, cy0, cz0), (cx1, cy1, cz1) in _split_fill_box(
            ox, oy, oz, ox + max_x - min_x, oy + max_y - min_y, oz + max_z - min_z
        ):
            clear_lines.append(f"fill ~{cx0} ~{cy0} ~{cz0} ~{cx1} ~{cy1} ~{cz1} minecraft:air")
    clear_mcf = "\n".join(clear_lines) + "\n"

    # Reset inputs script
    pos_to_blk = {
        (int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2])): b
        for b in blocks
        if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3
    }
    reset_lines: List[str] = [
        f"# RSEngineMC Datapack input reset for '{c_dict.get('name', struct_name)}'",
    ]
    in_ports = [p for p in (c_dict.get("inputs") or []) if isinstance(p, dict) and p.get("pos") and len(p["pos"]) >= 3]
    if not in_ports:
        reset_lines.append("# No input ports defined in circuit")
    else:
        for p in in_ports:
            px, py, pz = int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2])
            rx, ry, rz = ox + (px - min_x), oy + (py - min_y), oz + (pz - min_z)
            orig_blk = pos_to_blk.get((px, py, pz))
            if orig_blk is not None:
                off_blk = dict(orig_blk)
                if isinstance(off_blk.get("props"), dict):
                    off_blk["props"] = dict(off_blk["props"])
                bt = str(off_blk.get("type") or "").lower()
                if bt in ("lever", "button"):
                    off_blk["powered"] = False
                elif bt == "dust":
                    off_blk["power"] = 0
                elif bt == "container" and str(off_blk.get("kind") or "").lower() == "lectern":
                    off_blk["signal"] = 0
                    off_blk.pop("page", None)
                elif bt == "container" and str(off_blk.get("kind") or "").lower() == "composter":
                    off_blk["signal"] = 0
                state = to_minecraft_blockstate(off_blk, by_pos=pos_to_blk)
                reset_lines.append(f"setblock ~{rx} ~{ry} ~{rz} {state}")
            else:
                reset_lines.append(
                    f"setblock ~{rx} ~{ry} ~{rz} minecraft:lever[face=floor,facing=north,powered=false]"
                )
    reset_mcf = "\n".join(reset_lines) + "\n"

    # Build Structure .nbt bytes via stdlib temp file
    with tempfile.TemporaryDirectory() as _td:
        nbt_tmp = Path(_td) / f"{struct_name}.nbt"
        save_structure_nbt(c_dict, nbt_tmp)
        nbt_bytes = nbt_tmp.read_bytes()

    pack_mcmeta = json.dumps(
        {
            "pack": {
                "pack_format": pack_format,
                "description": f"RSEngineMC Datapack: {c_dict.get('name', struct_name)} ({len(blocks)} blocks)",
            }
        },
        indent=2,
    ) + "\n"

    out_path = Path(out_zip_path)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("pack.mcmeta", pack_mcmeta.encode("utf-8"))
        if len(parts) == 1:
            zf.writestr(f"data/{ns}/function/build.mcfunction", parts[0].encode("utf-8"))
        else:
            dispatch_lines = [
                f"# RSEngineMC auto-split build dispatcher for '{c_dict.get('name', struct_name)}'",
                f"# Split into {len(parts)} parts (<= {cap} commands/file, safely under maxCommandChainLength=65536)",
            ]
            for idx, part_txt in enumerate(parts):
                part_stem = f"part_{idx:02d}"
                zf.writestr(f"data/{ns}/function/{part_stem}.mcfunction", part_txt.encode("utf-8"))
                dispatch_lines.append(f"function {ns}:{part_stem}")
            zf.writestr(f"data/{ns}/function/build.mcfunction", ("\n".join(dispatch_lines) + "\n").encode("utf-8"))
        zf.writestr(f"data/{ns}/function/clear.mcfunction", clear_mcf.encode("utf-8"))
        zf.writestr(f"data/{ns}/function/reset_inputs.mcfunction", reset_mcf.encode("utf-8"))
        zf.writestr(f"data/{ns}/structure/{struct_name}.nbt", nbt_bytes)
        if load_tag:
            load_tag_json = json.dumps({"values": [f"{ns}:build"]}, indent=2) + "\n"
            zf.writestr("data/minecraft/tags/function/load.json", load_tag_json.encode("utf-8"))

    return out_path


# --- Pure-Python Sponge Schematic v2 & v3 (.schem) Gzipped NBT Writer ---

TAG_END = 0
TAG_BYTE = 1
TAG_SHORT = 2
TAG_INT = 3
TAG_BYTE_ARRAY = 7
TAG_STRING = 8
TAG_COMPOUND = 10
TAG_INT_ARRAY = 11


def _write_str(buf: io.BytesIO, s: str) -> None:
    enc = s.encode("utf-8")
    buf.write(struct.pack(">H", len(enc)))
    buf.write(enc)


def _write_tag_header(buf: io.BytesIO, tag_type: int, name: str) -> None:
    buf.write(struct.pack(">B", tag_type))
    _write_str(buf, name)


def _encode_varint(val: int) -> bytes:
    out = bytearray()
    while True:
        b = val & 0x7F
        val >>= 7
        if val:
            out.append(b | 0x80)
        else:
            out.append(b)
            break
    return bytes(out)


def export_sponge_schem(
    circuit: Dict[str, Any],
    out_path: str | Path,
    version: int = 2,
    we_offset: Optional[Tuple[int, int, int]] = None,
    biomes: Optional[Any] = None,
) -> Path:
    """Write a valid Sponge Schematic v2 or v3 (.schem) gzipped NBT file (Minecraft Java 1.21.4, DataVersion 4189).

    Includes full BlockEntities (inventories, lecterns, crafters, furnaces, shulkers, hoppers,
    droppers, dispensers, barrels, chests, shorthand `items`), Entities, and Sponge v3
    `Biomes.{Palette,Data}` round-trip support.
    """
    ver = int(version)
    if ver not in (2, 3):
        raise ValueError(f"Unsupported Sponge schematic version {version}; expected 2 or 3.")

    from .schematics import (
        TAG_COMPOUND as _TAG_COMPOUND,
        _collect_block_entities_nbt,
        _nest_linked_riders,
        _serialize_entity_nbt,
        _sync_blockstate_for_export,
        nbt_byte_array,
        nbt_int,
        nbt_int_array,
        nbt_list,
        nbt_short,
        nbt_str,
        write_nbt_bytes,
    )

    blocks = circuit.get("blocks", [])
    if not blocks:
        min_x = max_x = min_y = max_y = min_z = max_z = 0
    else:
        xs = [int(b["pos"][0]) for b in blocks]
        ys = [int(b["pos"][1]) for b in blocks]
        zs = [int(b["pos"][2]) for b in blocks]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        min_z, max_z = min(zs), max(zs)

    width = max_x - min_x + 1
    height = max_y - min_y + 1
    length = max_z - min_z + 1

    pos_map = {
        (int(b["pos"][0]) - min_x, int(b["pos"][1]) - min_y, int(b["pos"][2]) - min_z): b
        for b in blocks
    }
    inv_by_rel: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for inv in circuit.get("inventories", []) or []:
        ip = inv.get("pos")
        if ip and len(ip) >= 3:
            inv_by_rel[(int(ip[0]) - min_x, int(ip[1]) - min_y, int(ip[2]) - min_z)] = inv
    wl_rel = {
        (int(p[0]) - min_x, int(p[1]) - min_y, int(p[2]) - min_z)
        for p in (circuit.get("waterlogged") or [])
        if p and len(p) >= 3
    }
    for rel, blk in pos_map.items():
        if blk.get("waterlogged") is True or (
            isinstance(blk.get("props"), dict) and str(blk["props"].get("waterlogged", "")).lower() == "true"
        ):
            wl_rel.add(rel)

    by_pos = blocks_by_pos(blocks)
    palette: Dict[str, int] = {"minecraft:air": 0}
    block_data = bytearray()

    # Sponge Schematic v2 & v3 order: index = (y * length + z) * width + x
    for y in range(height):
        for z in range(length):
            for x in range(width):
                blk = pos_map.get((x, y, z))
                if blk:
                    eff_blk = _sync_blockstate_for_export(blk, inv_by_rel.get((x, y, z)))
                    state = to_minecraft_blockstate(eff_blk, waterlogged=((x, y, z) in wl_rel), by_pos=by_pos)
                else:
                    state = "minecraft:air"
                if state not in palette:
                    palette[state] = len(palette)
                block_data.extend(_encode_varint(palette[state]))

    palette_nbt = {state_str: nbt_int(pid) for state_str, pid in palette.items()}
    collected_bes = _collect_block_entities_nbt(circuit, pos_map, min_x, min_y, min_z)

    schem_block_entities: List[Dict[str, Any]] = []
    for (rx, ry, rz), te_comp in collected_bes:
        te_id_tag = te_comp["id"]
        inner_fields = {k: v for k, v in te_comp.items() if k not in ("id", "x", "y", "z")}
        if ver == 2:
            be_entry: Dict[str, Any] = {
                "Id": te_id_tag,
                "id": te_id_tag,
                "Pos": nbt_int_array([rx, ry, rz]),
                **inner_fields,
            }
        else:
            be_entry = {
                "Id": te_id_tag,
                "Pos": nbt_int_array([rx, ry, rz]),
                "Data": {"id": te_id_tag, **inner_fields},
            }
        schem_block_entities.append(be_entry)

    schem_entities: List[Dict[str, Any]] = []
    for ent in _nest_linked_riders(circuit.get("entities")):
        ent_comp = _serialize_entity_nbt(ent, offset=(float(min_x), float(min_y), float(min_z)))
        if ver == 2:
            schem_entities.append({"Id": ent_comp["id"], **ent_comp})
        else:
            schem_entities.append(
                {
                    "Id": ent_comp["id"],
                    "Pos": ent_comp["Pos"],
                    "Data": ent_comp,
                }
            )

    meta_nbt: Dict[str, Any] = {
        "Name": nbt_str(str(circuit.get("name", "redstoneforge"))),
        "Author": nbt_str("RSEngineMC"),
    }
    if isinstance(circuit.get("environment"), dict) and circuit["environment"]:
        from .schematics import _serialize_environment_nbt

        meta_nbt["RSEngineEnvironment"] = _serialize_environment_nbt(circuit["environment"])

    if we_offset is not None:
        schem_offset = [int(we_offset[0]), int(we_offset[1]), int(we_offset[2])]
    elif isinstance(circuit.get("we_offset"), (list, tuple)) and len(circuit["we_offset"]) >= 3:
        raw_off = circuit["we_offset"]
        schem_offset = [int(raw_off[0]), int(raw_off[1]), int(raw_off[2])]
    else:
        schem_offset = [0, 0, 0]

    if ver == 2:
        root_v2: Dict[str, Any] = {
            "Version": nbt_int(2),
            "DataVersion": nbt_int(4189),
            "Width": nbt_short(width),
            "Height": nbt_short(height),
            "Length": nbt_short(length),
            "Offset": nbt_int_array(schem_offset),
            "PaletteMax": nbt_int(len(palette)),
            "Palette": palette_nbt,
            "BlockData": nbt_byte_array(bytes(block_data)),
            "BlockEntities": nbt_list(_TAG_COMPOUND, schem_block_entities),
            "Entities": nbt_list(_TAG_COMPOUND, schem_entities),
            "Metadata": meta_nbt,
        }
        payload = write_nbt_bytes("Schematic", root_v2, compress=True)
    else:
        v3_blocks_sec: Dict[str, Any] = {
            "Palette": palette_nbt,
            "Data": nbt_byte_array(bytes(block_data)),
            "BlockEntities": nbt_list(_TAG_COMPOUND, schem_block_entities),
        }
        raw_bt = circuit.get("pending_block_ticks") or []
        if raw_bt:
            bt_nbt: List[Dict[str, Any]] = []
            seen_bt: set = set()
            for pt in raw_bt:
                if not isinstance(pt, dict):
                    continue
                p_pos = pt.get("pos")
                if not isinstance(p_pos, (list, tuple)) or len(p_pos) < 3:
                    continue
                rx, ry, rz = int(p_pos[0]) - min_x, int(p_pos[1]) - min_y, int(p_pos[2]) - min_z
                blk_id = str(pt.get("block") or pt.get("id") or "stone").strip()
                if ":" not in blk_id:
                    blk_id = f"minecraft:{blk_id}"
                t_val = int(pt.get("time", pt.get("delay", 1)))
                p_val = int(pt.get("priority", 0))
                dkey = ((rx, ry, rz), t_val, p_val, blk_id)
                if dkey in seen_bt:
                    continue
                seen_bt.add(dkey)
                entry_bt: Dict[str, Any] = {
                    "Pos": nbt_int_array([rx, ry, rz]),
                    "Id": nbt_str(blk_id),
                    "Ticks": nbt_int(t_val),
                    "Priority": nbt_int(p_val),
                }
                if "sub_tick" in pt:
                    entry_bt["SubTick"] = nbt_int(int(pt["sub_tick"]))
                bt_nbt.append(entry_bt)
            if bt_nbt:
                v3_blocks_sec["BlockTicks"] = nbt_list(_TAG_COMPOUND, bt_nbt)
        raw_ft = circuit.get("pending_fluid_ticks") or []
        if raw_ft:
            ft_nbt: List[Dict[str, Any]] = []
            seen_ft: set = set()
            for pt in raw_ft:
                if not isinstance(pt, dict):
                    continue
                p_pos = pt.get("pos")
                if not isinstance(p_pos, (list, tuple)) or len(p_pos) < 3:
                    continue
                rx, ry, rz = int(p_pos[0]) - min_x, int(p_pos[1]) - min_y, int(p_pos[2]) - min_z
                fl_id = str(pt.get("fluid") or pt.get("id") or "water").strip()
                if ":" not in fl_id:
                    fl_id = f"minecraft:{fl_id}"
                t_val = int(pt.get("time", pt.get("delay", 1)))
                p_val = int(pt.get("priority", 0))
                dkey = ((rx, ry, rz), t_val, p_val, fl_id)
                if dkey in seen_ft:
                    continue
                seen_ft.add(dkey)
                entry_ft: Dict[str, Any] = {
                    "Pos": nbt_int_array([rx, ry, rz]),
                    "Id": nbt_str(fl_id),
                    "Ticks": nbt_int(t_val),
                    "Priority": nbt_int(p_val),
                }
                if "sub_tick" in pt:
                    entry_ft["SubTick"] = nbt_int(int(pt["sub_tick"]))
                ft_nbt.append(entry_ft)
            if ft_nbt:
                v3_blocks_sec["FluidTicks"] = nbt_list(_TAG_COMPOUND, ft_nbt)
        schem_v3: Dict[str, Any] = {
            "Version": nbt_int(3),
            "DataVersion": nbt_int(4189),
            "Width": nbt_short(width),
            "Height": nbt_short(height),
            "Length": nbt_short(length),
            "Offset": nbt_int_array(schem_offset),
            "Blocks": v3_blocks_sec,
            "Entities": nbt_list(_TAG_COMPOUND, schem_entities),
            "Metadata": meta_nbt,
        }
        # Sponge v3 Biomes.{Palette,Data} encoding (index = (y * length + z) * width + x)
        eff_biomes = biomes if biomes is not None else circuit.get("biomes")
        if eff_biomes is None and isinstance(circuit.get("environment"), dict) and circuit["environment"].get("biome"):
            eff_biomes = str(circuit["environment"]["biome"])
        if eff_biomes is not None:
            def _norm_biome_id(raw_b: Any) -> str:
                s = str(raw_b or "minecraft:plains").strip().lower()
                if not s:
                    return "minecraft:plains"
                return s if ":" in s else f"minecraft:{s}"

            total_vol = width * height * length
            b_palette: Dict[str, int] = {}
            b_data = bytearray()

            def _b_pid(b_name: str) -> int:
                nm = _norm_biome_id(b_name)
                pid = b_palette.get(nm)
                if pid is None:
                    pid = len(b_palette)
                    b_palette[nm] = pid
                return pid

            if isinstance(eff_biomes, str):
                pid0 = _b_pid(eff_biomes)
                enc0 = _encode_varint(pid0)
                for _ in range(total_vol):
                    b_data.extend(enc0)
            elif isinstance(eff_biomes, (list, tuple)):
                default_b = _norm_biome_id(eff_biomes[0]) if eff_biomes else "minecraft:plains"
                for idx_v in range(total_vol):
                    b_nm = eff_biomes[idx_v] if idx_v < len(eff_biomes) else default_b
                    b_data.extend(_encode_varint(_b_pid(b_nm)))
            elif isinstance(eff_biomes, dict) and "palette" in eff_biomes and "data" in eff_biomes:
                raw_pal = eff_biomes["palette"]
                raw_dat = eff_biomes["data"]
                id_to_name: Dict[int, str] = {}
                if isinstance(raw_pal, dict):
                    for k_nm, v_id in raw_pal.items():
                        id_to_name[int(v_id)] = _norm_biome_id(k_nm)
                elif isinstance(raw_pal, (list, tuple)):
                    for i_p, k_nm in enumerate(raw_pal):
                        id_to_name[i_p] = _norm_biome_id(k_nm)
                # Preserve exact palette ID ordering
                for pid_k in sorted(id_to_name.keys()):
                    b_palette[id_to_name[pid_k]] = pid_k
                if not b_palette:
                    b_palette["minecraft:plains"] = 0
                default_pid = min(b_palette.values())
                if isinstance(raw_dat, (bytes, bytearray)):
                    from .schematics import _decode_varints as _dec_vi
                    dat_ids = _dec_vi(bytes(raw_dat), total_vol)
                else:
                    dat_ids = [int(v) for v in (raw_dat or [])]
                # Support 2D width*length biome arrays by repeating across Y
                if len(dat_ids) == width * length and height > 1:
                    expanded_ids: List[int] = []
                    for _y in range(height):
                        expanded_ids.extend(dat_ids)
                    dat_ids = expanded_ids
                for idx_v in range(total_vol):
                    pid_v = dat_ids[idx_v] if idx_v < len(dat_ids) else default_pid
                    b_data.extend(_encode_varint(pid_v))
            elif isinstance(eff_biomes, dict):
                default_b = _norm_biome_id(eff_biomes.get("default", "minecraft:plains"))
                overrides = eff_biomes.get("overrides") if isinstance(eff_biomes.get("overrides"), dict) else eff_biomes
                coord_map: Dict[Tuple[int, int, int], str] = {}
                for k_c, v_b in overrides.items():
                    if k_c in ("default", "overrides"):
                        continue
                    if isinstance(k_c, (list, tuple)) and len(k_c) >= 3:
                        coord_map[(int(k_c[0]) - min_x, int(k_c[1]) - min_y, int(k_c[2]) - min_z)] = _norm_biome_id(v_b)
                    elif isinstance(k_c, str) and "," in k_c:
                        parts_c = [p.strip() for p in k_c.split(",")]
                        if len(parts_c) == 3:
                            try:
                                coord_map[(int(parts_c[0]) - min_x, int(parts_c[1]) - min_y, int(parts_c[2]) - min_z)] = _norm_biome_id(v_b)
                            except ValueError:
                                pass
                for y in range(height):
                    for z in range(length):
                        for x in range(width):
                            b_nm = coord_map.get((x, y, z), default_b)
                            b_data.extend(_encode_varint(_b_pid(b_nm)))
            if b_palette:
                schem_v3["Biomes"] = {
                    "Palette": {bn: nbt_int(pid) for bn, pid in b_palette.items()},
                    "Data": nbt_byte_array(bytes(b_data)),
                }
        payload = write_nbt_bytes("", {"Schematic": schem_v3}, compress=True)

    path = Path(out_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(payload)
    return path


# --- Shareable Studio Permalink URL Encoder / Decoder (100% compatible with studio/app.js) ---

DEFAULT_STUDIO_URL = "https://jackulau.github.io/rsenginemc/"


def studio_url(
    circuit: Any = None,
    version: Optional[str] = None,
    base_url: str = DEFAULT_STUDIO_URL,
    template: Optional[str] = None,
    seed: Optional[int] = None,
    bookmarks: Optional[List[Dict[str, Any]]] = None,
) -> str:
    """Encode a circuit (or built-in template name) into a shareable RSEngineMC 3D Studio permalink.

    Produces:
      - `<base_url>?tpl=<name>&v=<ver>[&seed=<int>&bookmarks=<json>]` when `template` is passed
      - `<base_url>#c=<b64url>` using RFC 1951 raw deflate (`wbits=-15`) + unpadded URL-safe base64,
        100% compatible with `studio/app.js` `decompressCircuitFromHash()`!
    """
    base = str(base_url or DEFAULT_STUDIO_URL)
    norm_bookmarks: Optional[List[Dict[str, Any]]] = None
    if bookmarks:
        norm_bookmarks = []
        for bm in bookmarks:
            if isinstance(bm, dict) and "gt" in bm:
                entry_bm: Dict[str, Any] = {"gt": int(bm["gt"]), "label": str(bm.get("label", ""))}
                if bm.get("color"):
                    entry_bm["color"] = str(bm["color"])
                norm_bookmarks.append(entry_bm)
        if not norm_bookmarks:
            norm_bookmarks = None

    if template is not None or isinstance(circuit, str):
        tpl_name = str(template if template is not None else circuit).strip()
        if not tpl_name:
            raise ValueError("studio_url() requires a non-empty template name or circuit dict.")
        ver = str(version or "java_1_21_4")
        q_params: Dict[str, str] = {"tpl": tpl_name, "v": ver}
        if seed is not None:
            q_params["seed"] = str(int(seed))
        if norm_bookmarks is not None:
            q_params["bookmarks"] = json.dumps(norm_bookmarks, separators=(",", ":"), ensure_ascii=False)
        qs = urlencode(q_params)
        sep = "&" if "?" in base else "?"
        return f"{base}{sep}{qs}"

    if hasattr(circuit, "to_dict") and callable(circuit.to_dict):
        circ_dict = circuit.to_dict()
    elif isinstance(circuit, dict):
        circ_dict = circuit
    else:
        raise TypeError(f"studio_url() expects a circuit dict, CircuitBuilder, or template name string; got {type(circuit).__name__}")

    eff_ver = str(version or circ_dict.get("version") or "java_1_21_4")
    payload_obj: Dict[str, Any] = {"v": eff_ver, "c": circ_dict}
    if seed is not None:
        payload_obj["seed"] = int(seed)
    if norm_bookmarks is not None:
        payload_obj["bookmarks"] = norm_bookmarks
    raw_json = json.dumps(payload_obj, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    comp = zlib.compressobj(9, zlib.DEFLATED, -15)
    compressed = comp.compress(raw_json) + comp.flush()
    b64 = base64.urlsafe_b64encode(compressed).decode("ascii").rstrip("=")
    return f"{base}#c={b64}"


def decode_studio_url(url: str) -> Dict[str, Any]:
    """Decode an RSEngineMC Studio permalink (`#c=<b64url>` or `?tpl=<name>&v=<ver>`) back to its circuit/template payload."""
    parsed = urlparse(str(url).strip())
    frag = parsed.fragment or ""
    if frag.startswith("c="):
        token = frag[2:]
        if token.startswith("j:"):
            b64_part = token[2:]
            pad = "=" * ((4 - (len(b64_part) % 4)) % 4)
            raw = base64.urlsafe_b64decode(b64_part + pad)
        else:
            pad = "=" * ((4 - (len(token) % 4)) % 4)
            compressed = base64.urlsafe_b64decode(token + pad)
            raw = zlib.decompress(compressed, -15)
        decoded = json.loads(raw.decode("utf-8"))
        if isinstance(decoded, dict) and "c" in decoded and isinstance(decoded["c"], dict):
            seed_val = int(decoded["seed"]) if decoded.get("seed") is not None else None
            bm_val = decoded.get("bookmarks") if isinstance(decoded.get("bookmarks"), list) else []
            return {
                "mode": "inline",
                "version": decoded.get("v") or decoded["c"].get("version"),
                "circuit": decoded["c"],
                "template": None,
                "seed": seed_val,
                "bookmarks": bm_val,
            }
        return {
            "mode": "inline",
            "version": decoded.get("version") if isinstance(decoded, dict) else None,
            "circuit": decoded,
            "template": None,
            "seed": None,
            "bookmarks": [],
        }
    qs = parse_qs(parsed.query)
    tpl = qs.get("tpl", [None])[0]
    ver = qs.get("v", [None])[0]
    if tpl is not None:
        raw_seed = qs.get("seed", [None])[0]
        seed_val = int(raw_seed) if raw_seed is not None and str(raw_seed).strip() != "" else None
        raw_bm = qs.get("bookmarks", [None])[0]
        bm_val: List[Dict[str, Any]] = []
        if raw_bm:
            try:
                parsed_bm = json.loads(raw_bm)
                if isinstance(parsed_bm, list):
                    bm_val = parsed_bm
            except Exception:
                bm_val = []
        return {
            "mode": "template",
            "version": ver,
            "circuit": None,
            "template": tpl,
            "seed": seed_val,
            "bookmarks": bm_val,
        }
    raise ValueError(f"Not a valid RSEngineMC Studio share URL (missing '#c=' or '?tpl='): {url}")


def diff_mcfunction_patch(
    circuit_a: Any,
    circuit_b: Any,
    origin: Tuple[int, int, int] = (0, 0, 0),
    include_nbt: bool = True,
    data_merge: bool = False,
    include_entities: bool = False,
    compress_fill: bool = False,
    remove_entities: bool = False,
) -> str:
    """Emit minimal `.mcfunction` commands transforming `circuit_a` into `circuit_b` with post-patch dust sides."""
    from .dsl import diff_mcfunction_patch as _dsl_diff_mcfunction_patch

    return _dsl_diff_mcfunction_patch(
        circuit_a,
        circuit_b,
        origin=origin,
        include_nbt=include_nbt,
        data_merge=data_merge,
        include_entities=include_entities,
        compress_fill=compress_fill,
        remove_entities=remove_entities,
    )


def export_html_report(circuit: Any, path: str | Path, **kwargs: Any) -> Path:
    """Export a standalone self-contained offline HTML engineering report to `path`."""
    from .visualizer import render_html_report

    c_dict = circuit.to_dict() if hasattr(circuit, "to_dict") and callable(circuit.to_dict) else dict(circuit)
    html_text = render_html_report(c_dict, **kwargs)
    out = Path(path)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(html_text, encoding="utf-8")
    return out


def export_circuit(circuit: Any, fmt: str, out_path: str | Path, **kwargs: Any) -> Path:
    """Unified exporter supporting litematic, schem/schem_v2/schem_v3, mcstructure, nbt, mcfunction, datapack/zip, vcd, svg, html, report/html_report, and json."""
    c_dict = circuit.to_dict() if hasattr(circuit, "to_dict") and callable(circuit.to_dict) else dict(circuit)
    fmt_low = str(fmt or "").strip().lower()
    out = Path(out_path)
    out.parent.mkdir(parents=True, exist_ok=True)

    if fmt_low in ("report", "html_report"):
        return export_html_report(c_dict, out, **kwargs)
    if fmt_low == "litematic":
        from .schematics import export_litematic

        return export_litematic(c_dict, out, regions=kwargs.get("regions"), we_offset=kwargs.get("we_offset"))
    if fmt_low in ("schem", "schem_v2", "schem_v3"):
        sver = 2 if fmt_low == "schem_v2" else (3 if fmt_low == "schem_v3" else int(kwargs.get("version", 3)))
        return export_sponge_schem(
            c_dict,
            out,
            version=sver,
            we_offset=kwargs.get("we_offset"),
            biomes=kwargs.get("biomes"),
        )
    if fmt_low in ("mca", "region", "anvil"):
        from .schematics import write_region_mca

        return write_region_mca(
            c_dict,
            out,
            origin=tuple(kwargs.get("origin", (0, 64, 0))),
            data_version=int(kwargs.get("data_version", 4189)),
        )
    if fmt_low in ("mcstructure", "bedrock"):
        from .schematics import save_mcstructure

        return save_mcstructure(c_dict, out)
    if fmt_low in ("nbt", "structure_nbt"):
        from .schematics import save_structure_nbt

        return save_structure_nbt(c_dict, out)
    if fmt_low == "mcfunction":
        pos_orig = kwargs.get("positioned_origin")
        text = export_mcfunction(
            c_dict,
            origin=tuple(kwargs.get("origin", (0, 0, 0))),
            include_nbt=bool(kwargs.get("include_nbt", True)),
            compress_fill=bool(kwargs.get("compress_fill", False)),
            data_merge=bool(kwargs.get("data_merge", False)),
            absolute=bool(kwargs.get("absolute", False)),
            positioned_origin=tuple(pos_orig) if pos_orig is not None else None,
            clear_area=bool(kwargs.get("clear_area", True)),
        )
        out.write_text(text, encoding="utf-8")
        return out
    if fmt_low == "svg":
        from .visualizer import render_isometric_svg

        out.write_text(render_isometric_svg(c_dict), encoding="utf-8")
        return out
    if fmt_low == "html":
        from .visualizer import render_html_viewer

        out.write_text(
            render_html_viewer(
                c_dict,
                frames=kwargs.get("frames"),
                verification=kwargs.get("verification"),
                optimization=kwargs.get("optimization"),
                title=kwargs.get("title"),
            ),
            encoding="utf-8",
        )
        return out
    if fmt_low in ("datapack", "zip"):
        return export_datapack(
            c_dict,
            out,
            namespace=str(kwargs.get("namespace", "rsforge")),
            origin=tuple(kwargs.get("origin", (0, 0, 0))),
            include_nbt=bool(kwargs.get("include_nbt", True)),
            compress_fill=bool(kwargs.get("compress_fill", True)),
            clear_area=bool(kwargs.get("clear_area", True)),
            max_commands_per_file=int(kwargs.get("max_commands_per_file", 60000)),
            structure_name=kwargs.get("structure_name"),
            mc_version=str(kwargs.get("mc_version", "1.21.4")),
            load_tag=bool(kwargs.get("load_tag", False)),
        )
    if fmt_low == "vcd":
        from .dsl import export_vcd

        wf = kwargs.get("waveform")
        if wf is None:
            if isinstance(c_dict.get("channels"), dict):
                wf = c_dict
            else:
                eng_arg = kwargs.get("engine")
                sim_ticks = int(kwargs.get("ticks", 20))
                sim_actions = kwargs.get("actions")
                sim_version = kwargs.get("version") or c_dict.get("version")
                sim_ports = kwargs.get("ports")
                sim_seed = kwargs.get("world_seed")
                if eng_arg is not None:
                    from .mcp_server import RedstoneMcpServer

                    srv_tmp = RedstoneMcpServer(mode="code", engine=eng_arg)
                    try:
                        wf = srv_tmp._rs_api.timeline.waveform(
                            c_dict,
                            ticks=sim_ticks,
                            actions=sim_actions,
                            ports=sim_ports,
                            include_subticks=False,
                            version=sim_version,
                            world_seed=sim_seed,
                        )
                    finally:
                        srv_tmp.close()
                else:
                    from .client import RedstoneEngine, default_binary_path

                    if default_binary_path().exists():
                        with RedstoneEngine() as _eng:
                            from .mcp_server import RedstoneMcpServer

                            srv_tmp = RedstoneMcpServer(mode="code", engine=_eng)
                            try:
                                wf = srv_tmp._rs_api.timeline.waveform(
                                    c_dict,
                                    ticks=sim_ticks,
                                    actions=sim_actions,
                                    ports=sim_ports,
                                    include_subticks=False,
                                    version=sim_version,
                                    world_seed=sim_seed,
                                )
                            finally:
                                srv_tmp.close()
                    else:
                        # Pure-offline fallback waveform from circuit port definitions
                        ch_map: Dict[str, List[int]] = {}
                        analog_chs: List[str] = []
                        for plist in (c_dict.get("inputs") or [], c_dict.get("outputs") or []):
                            for pt in plist:
                                if isinstance(pt, dict) and pt.get("name"):
                                    pname = str(pt["name"])
                                    ch_map.setdefault(pname, [0] * (sim_ticks + 1))
                                    if str(pt.get("kind") or "") == "analog" and pname not in analog_chs:
                                        analog_chs.append(pname)
                        wf = {
                            "circuit": str(c_dict.get("name") or "rsforge_circuit"),
                            "ticks": sim_ticks,
                            "gt_range": [0, sim_ticks],
                            "channels": ch_map,
                            "analog_channels": analog_chs,
                        }
        export_vcd(wf, output_path=out, timescale=str(kwargs.get("timescale", "50ms")))
        return out
    if fmt_low == "json":
        out.write_text(json.dumps(c_dict, indent=2), encoding="utf-8")
        return out
    raise ValueError(
        f"Unsupported export format '{fmt}'. Expected one of: litematic, schem, schem_v2, schem_v3, "
        "mcstructure, nbt, mcfunction, datapack, zip, vcd, svg, html, report, html_report, json."
    )
