"""Real Minecraft Java 1.21 Exporters: .mcfunction commands & Sponge Schematic v2 (.schem gzipped NBT)."""

from __future__ import annotations
import gzip
import io
import struct
from pathlib import Path
from typing import Any, Dict, List, Tuple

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
}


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
            if ks != "waterlogged":
                merged[ks] = str(v)
    for k, v in props.items():
        merged[str(k)] = str(v)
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


def to_minecraft_blockstate(blk: Dict[str, Any], waterlogged: bool = False) -> str:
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
    if t in ("water", "lava"):
        return f"minecraft:{t}[level={int(blk.get('level', 0))}]"
    if t == "bubble_column":
        drag = "false" if blk.get("upward", True) else "true"
        return f"minecraft:bubble_column[drag={drag}]"
    if t in ("oak_pressure_plate", "stone_pressure_plate"):
        mc_id = _clean_mc_id(blk.get("_mc_id"), t)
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
        mc_id = _clean_mc_id(blk.get("_mc_id"), t)
        op = "true" if blk.get("open", False) else "false"
        base_p = {"facing": "north", "half": "lower", "open": op, "powered": op}
        if extra_props:
            for k in ("facing", "half", "hinge", "powered"):
                if k in extra_props:
                    base_p[k] = str(extra_props[k])
        return _merge_mc_state(mc_id, base_p, extra_props=extra_props)
    if t == "oak_fence_gate":
        mc_id = _clean_mc_id(blk.get("_mc_id"), t)
        op = "true" if blk.get("open", False) else "false"
        base_p = {"facing": "north", "open": op, "powered": op}
        if extra_props:
            for k in ("facing", "in_wall", "powered"):
                if k in extra_props:
                    base_p[k] = str(extra_props[k])
        return _merge_mc_state(mc_id, base_p, extra_props=extra_props)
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
        blk = dict(blk, kind=t, _mc_id=blk.get("_mc_id") or t)
        t = "container"
    if t == "glass":
        return "minecraft:glass"
    if t == "top_slab":
        mc_id = _clean_mc_id(blk.get("_mc_id"), "smooth_stone_slab")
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
        mc_id = _clean_mc_id(blk.get("_mc_id"), "cyan_glazed_terracotta")
        return _merge_mc_state(mc_id, {}, extra_props=extra_props)
    if t == "slime":
        return "minecraft:slime_block"
    if t == "honey":
        return "minecraft:honey_block"
    if t == "dust":
        p = int(blk.get("power", 0))
        return f"minecraft:redstone_wire[power={p}]"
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
        mc_id = _clean_mc_id(blk.get("_mc_id"), "copper_bulb")
        lit = "true" if blk.get("lit", False) else "false"
        powered = "true" if blk.get("powered", False) else "false"
        return f"minecraft:{mc_id}[lit={lit},powered={powered}]"
    if t == "lever":
        att = blk.get("attached", "down")
        powered = "true" if blk.get("powered", False) else "false"
        if att == "down":
            return f"minecraft:lever[face=floor,facing=north,powered={powered}]"
        if att == "up":
            return f"minecraft:lever[face=ceiling,facing=north,powered={powered}]"
        facing = OPPOSITE_DIR.get(att, "east")
        return f"minecraft:lever[face=wall,facing={facing},powered={powered}]"
    if t == "button":
        att = blk.get("attached", "down")
        powered = "true" if blk.get("powered", False) else "false"
        default_mat = "oak_button" if blk.get("wood", False) else "stone_button"
        mc_id = _clean_mc_id(blk.get("_mc_id"), default_mat)
        if att == "down":
            return f"minecraft:{mc_id}[face=floor,facing=north,powered={powered}]"
        if att == "up":
            return f"minecraft:{mc_id}[face=ceiling,facing=north,powered={powered}]"
        facing = OPPOSITE_DIR.get(att, "east")
        return f"minecraft:{mc_id}[face=wall,facing={facing},powered={powered}]"
    if t == "container":
        ck = str(blk.get("kind", "barrel"))
        raw_mc = blk.get("_mc_id")
        if ck == "lectern":
            p_map = {
                "facing": str((extra_props or {}).get("facing", "north")),
                "has_book": str((extra_props or {}).get("has_book", "true" if int(blk.get("signal", 1)) > 0 else "false")),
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
            lvl = min(3, int(blk.get("signal", 0)))
            return "minecraft:cauldron" if lvl == 0 else f"minecraft:water_cauldron[level={lvl}]"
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
        mc_id = _clean_mc_id(blk.get("_mc_id"), "iron_trapdoor")
        op = "true" if blk.get("open", False) else "false"
        base_p = {"facing": "north", "half": "bottom", "open": op, "powered": op}
        if extra_props:
            for k in ("facing", "half", "powered"):
                if k in extra_props:
                    base_p[k] = str(extra_props[k])
        return _merge_mc_state(mc_id, base_p, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
    # Universal Minecraft 1.21.4 block preservation (all 1,097+ blocks + blockstate props + waterlogged)
    if isinstance(t, str) and t and all(ch.isalnum() or ch == "_" for ch in t):
        return _merge_mc_state(t, {}, extra_props=extra_props, waterlogged=is_wl, allow_waterlogged=True)
    return "minecraft:stone"


def export_mcfunction(circuit: Dict[str, Any], origin: Tuple[int, int, int] = (0, 0, 0)) -> str:
    """Export circuit as Minecraft Java 1.21 .mcfunction commands (structural blocks placed first!)."""
    blocks = circuit.get("blocks", [])
    if not blocks:
        return f"# RedstoneForge empty circuit '{circuit.get('name', 'unnamed')}'\n"

    xs = [b["pos"][0] for b in blocks]
    ys = [b["pos"][1] for b in blocks]
    zs = [b["pos"][2] for b in blocks]
    min_x, max_x = min(xs), max(xs)
    min_y, max_y = min(ys), max(ys)
    min_z, max_z = min(zs), max(zs)

    ox, oy, oz = origin
    lines = [
        f"# RedstoneForge export: {circuit.get('name', 'unnamed')}",
        f"# Size: {max_x - min_x + 1}x{max_y - min_y + 1}x{max_z - min_z + 1} ({len(blocks)} blocks)",
        f"fill ~{ox} ~{oy} ~{oz} ~{ox + max_x - min_x} ~{oy + max_y - min_y} ~{oz + max_z - min_z} minecraft:air",
    ]

    # Pass 1: Structural / independent blocks
    pass1 = [b for b in blocks if b.get("type") not in DEPENDENT_TYPES]
    # Pass 2: Attached components (dust, torches, diodes, levers, rails)
    pass2 = [b for b in blocks if b.get("type") in DEPENDENT_TYPES]

    wl_set = {
        (int(p[0]), int(p[1]), int(p[2]))
        for p in (circuit.get("waterlogged") or [])
        if p and len(p) >= 3
    }
    for grp in (pass1, pass2):
        for b in sorted(grp, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
            x, y, z = b["pos"]
            rx = ox + (x - min_x)
            ry = oy + (y - min_y)
            rz = oz + (z - min_z)
            state = to_minecraft_blockstate(b, waterlogged=((int(x), int(y), int(z)) in wl_set))
            lines.append(f"setblock ~{rx} ~{ry} ~{rz} {state}")

    return "\n".join(lines) + "\n"


# --- Pure-Python Sponge Schematic v2 (.schem) Gzipped NBT Writer ---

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


def export_sponge_schem(circuit: Dict[str, Any], out_path: str | Path) -> Path:
    """Write a valid Sponge Schematic v2 (.schem) gzipped NBT file compatible with WorldEdit / Litematica."""
    blocks = circuit.get("blocks", [])
    if not blocks:
        min_x = max_x = min_y = max_y = min_z = max_z = 0
    else:
        xs = [b["pos"][0] for b in blocks]
        ys = [b["pos"][1] for b in blocks]
        zs = [b["pos"][2] for b in blocks]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        min_z, max_z = min(zs), max(zs)

    width = max_x - min_x + 1
    height = max_y - min_y + 1
    length = max_z - min_z + 1

    pos_map = {(b["pos"][0] - min_x, b["pos"][1] - min_y, b["pos"][2] - min_z): b for b in blocks}
    wl_rel = {
        (int(p[0]) - min_x, int(p[1]) - min_y, int(p[2]) - min_z)
        for p in (circuit.get("waterlogged") or [])
        if p and len(p) >= 3
    }

    palette: Dict[str, int] = {"minecraft:air": 0}
    block_data = bytearray()

    # Sponge Schematic v2 order: index = (y * length + z) * width + x
    for y in range(height):
        for z in range(length):
            for x in range(width):
                blk = pos_map.get((x, y, z))
                state = to_minecraft_blockstate(blk, waterlogged=((x, y, z) in wl_rel)) if blk else "minecraft:air"
                if state not in palette:
                    palette[state] = len(palette)
                block_data.extend(_encode_varint(palette[state]))

    buf = io.BytesIO()
    # Root Compound "Schematic"
    _write_tag_header(buf, TAG_COMPOUND, "Schematic")

    # Version = 2, DataVersion = 3953 (Minecraft 1.21.1)
    _write_tag_header(buf, TAG_INT, "Version")
    buf.write(struct.pack(">i", 2))
    _write_tag_header(buf, TAG_INT, "DataVersion")
    buf.write(struct.pack(">i", 3953))

    # Dimensions
    _write_tag_header(buf, TAG_SHORT, "Width")
    buf.write(struct.pack(">h", width))
    _write_tag_header(buf, TAG_SHORT, "Height")
    buf.write(struct.pack(">h", height))
    _write_tag_header(buf, TAG_SHORT, "Length")
    buf.write(struct.pack(">h", length))

    # Offset
    _write_tag_header(buf, TAG_INT_ARRAY, "Offset")
    buf.write(struct.pack(">i", 3))
    buf.write(struct.pack(">iii", min_x, min_y, min_z))

    # PaletteMax & Palette
    _write_tag_header(buf, TAG_INT, "PaletteMax")
    buf.write(struct.pack(">i", len(palette)))
    _write_tag_header(buf, TAG_COMPOUND, "Palette")
    for state_str, pid in palette.items():
        _write_tag_header(buf, TAG_INT, state_str)
        buf.write(struct.pack(">i", pid))
    buf.write(struct.pack(">B", TAG_END))

    # BlockData
    _write_tag_header(buf, TAG_BYTE_ARRAY, "BlockData")
    buf.write(struct.pack(">i", len(block_data)))
    buf.write(block_data)

    # Metadata
    _write_tag_header(buf, TAG_COMPOUND, "Metadata")
    _write_tag_header(buf, TAG_STRING, "Name")
    _write_str(buf, str(circuit.get("name", "redstoneforge")))
    _write_tag_header(buf, TAG_STRING, "Author")
    _write_str(buf, "RedstoneForge")
    buf.write(struct.pack(">B", TAG_END))

    # End root compound
    buf.write(struct.pack(">B", TAG_END))

    path = Path(out_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(gzip.compress(buf.getvalue()))
    return path
