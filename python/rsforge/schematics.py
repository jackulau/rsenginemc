"""Zero-dependency Minecraft Schematic & NBT I/O for RSEngineMC.

Supports full read/write of:
  - Litematica (.litematic) — variable-bit packed LongArray + Regions + TileEntities
  - Sponge Schematic v2 & v3 (.schem) — varint BlockData + Palette + BlockEntities
  - Vanilla Minecraft Structure (.nbt) — palette + blocks + NBT
  - RSEngineMC JSON (.json)
"""

from __future__ import annotations

import gzip
import io
import json
import math
import struct
import time
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

from .export import DIRECT_MC_BLOCKS, OPPOSITE_DIR, to_minecraft_blockstate

# --- NBT Tag Constants ---
TAG_END = 0
TAG_BYTE = 1
TAG_SHORT = 2
TAG_INT = 3
TAG_LONG = 4
TAG_FLOAT = 5
TAG_DOUBLE = 6
TAG_BYTE_ARRAY = 7
TAG_STRING = 8
TAG_LIST = 9
TAG_COMPOUND = 10
TAG_INT_ARRAY = 11
TAG_LONG_ARRAY = 12


# --- Typed NBT Wrappers (used by NBT writer for exact tag fidelity) ---
class NbtTag:
    __slots__ = ("tag_type", "value")

    def __init__(self, tag_type: int, value: Any):
        self.tag_type = tag_type
        self.value = value


def nbt_byte(v: int) -> NbtTag:
    return NbtTag(TAG_BYTE, int(v))


def nbt_short(v: int) -> NbtTag:
    return NbtTag(TAG_SHORT, int(v))


def nbt_int(v: int) -> NbtTag:
    return NbtTag(TAG_INT, int(v))


def nbt_long(v: int) -> NbtTag:
    return NbtTag(TAG_LONG, int(v))


def nbt_float(v: float) -> NbtTag:
    return NbtTag(TAG_FLOAT, float(v))


def nbt_double(v: float) -> NbtTag:
    return NbtTag(TAG_DOUBLE, float(v))


def nbt_str(v: str) -> NbtTag:
    return NbtTag(TAG_STRING, str(v))


def nbt_list(elem_type: int, items: List[Any]) -> NbtTag:
    return NbtTag(TAG_LIST, (elem_type, items))


def nbt_long_array(items: List[int]) -> NbtTag:
    return NbtTag(TAG_LONG_ARRAY, items)


def nbt_int_array(items: List[int]) -> NbtTag:
    return NbtTag(TAG_INT_ARRAY, items)


def nbt_byte_array(data: bytes) -> NbtTag:
    return NbtTag(TAG_BYTE_ARRAY, data)


# --- Binary NBT Reader ---
class _NbtReader:
    def __init__(self, data: bytes):
        self.data = data
        self.pos = 0

    def _read(self, n: int) -> bytes:
        if self.pos + n > len(self.data):
            raise ValueError(f"Unexpected EOF in NBT stream at byte {self.pos}/{len(self.data)}")
        out = self.data[self.pos : self.pos + n]
        self.pos += n
        return out

    def read_byte(self) -> int:
        return struct.unpack(">b", self._read(1))[0]

    def read_ubyte(self) -> int:
        return struct.unpack(">B", self._read(1))[0]

    def read_short(self) -> int:
        return struct.unpack(">h", self._read(2))[0]

    def read_ushort(self) -> int:
        return struct.unpack(">H", self._read(2))[0]

    def read_int(self) -> int:
        return struct.unpack(">i", self._read(4))[0]

    def read_long(self) -> int:
        return struct.unpack(">q", self._read(8))[0]

    def read_float(self) -> float:
        return struct.unpack(">f", self._read(4))[0]

    def read_double(self) -> float:
        return struct.unpack(">d", self._read(8))[0]

    def read_string(self) -> str:
        n = self.read_ushort()
        return self._read(n).decode("utf-8", errors="replace")

    def read_payload(self, tag_type: int) -> Any:
        if tag_type == TAG_BYTE:
            return self.read_byte()
        if tag_type == TAG_SHORT:
            return self.read_short()
        if tag_type == TAG_INT:
            return self.read_int()
        if tag_type == TAG_LONG:
            return self.read_long()
        if tag_type == TAG_FLOAT:
            return self.read_float()
        if tag_type == TAG_DOUBLE:
            return self.read_double()
        if tag_type == TAG_BYTE_ARRAY:
            n = self.read_int()
            return self._read(n)
        if tag_type == TAG_STRING:
            return self.read_string()
        if tag_type == TAG_LIST:
            elem_type = self.read_ubyte()
            n = self.read_int()
            if n <= 0:
                return []
            return [self.read_payload(elem_type) for _ in range(n)]
        if tag_type == TAG_COMPOUND:
            out: Dict[str, Any] = {}
            while True:
                t = self.read_ubyte()
                if t == TAG_END:
                    break
                name = self.read_string()
                out[name] = self.read_payload(t)
            return out
        if tag_type == TAG_INT_ARRAY:
            n = self.read_int()
            raw = self._read(n * 4)
            return list(struct.unpack(f">{n}i", raw)) if n > 0 else []
        if tag_type == TAG_LONG_ARRAY:
            n = self.read_int()
            raw = self._read(n * 8)
            return list(struct.unpack(f">{n}q", raw)) if n > 0 else []
        raise ValueError(f"Unsupported NBT tag type: {tag_type}")


def read_nbt_bytes(raw: bytes) -> Tuple[str, Dict[str, Any]]:
    """Decode raw or gzipped binary NBT into (root_name, root_compound_dict)."""
    if len(raw) >= 2 and raw[0] == 0x1F and raw[1] == 0x8B:
        raw = gzip.decompress(raw)
    reader = _NbtReader(raw)
    root_type = reader.read_ubyte()
    if root_type != TAG_COMPOUND:
        raise ValueError(f"Expected root TAG_COMPOUND (10), got {root_type}")
    root_name = reader.read_string()
    root_val = reader.read_payload(TAG_COMPOUND)
    return root_name, root_val


# --- Binary NBT Writer ---
def _write_str(buf: io.BytesIO, s: str) -> None:
    enc = s.encode("utf-8")
    buf.write(struct.pack(">H", len(enc)))
    buf.write(enc)


def _write_payload(buf: io.BytesIO, tag_type: int, value: Any) -> None:
    if tag_type == TAG_BYTE:
        buf.write(struct.pack(">b", int(value)))
    elif tag_type == TAG_SHORT:
        buf.write(struct.pack(">h", int(value)))
    elif tag_type == TAG_INT:
        buf.write(struct.pack(">i", int(value)))
    elif tag_type == TAG_LONG:
        buf.write(struct.pack(">q", int(value)))
    elif tag_type == TAG_FLOAT:
        buf.write(struct.pack(">f", float(value)))
    elif tag_type == TAG_DOUBLE:
        buf.write(struct.pack(">d", float(value)))
    elif tag_type == TAG_BYTE_ARRAY:
        b = bytes(value)
        buf.write(struct.pack(">i", len(b)))
        buf.write(b)
    elif tag_type == TAG_STRING:
        _write_str(buf, str(value))
    elif tag_type == TAG_LIST:
        elem_type, items = value
        buf.write(struct.pack(">Bi", elem_type, len(items)))
        for it in items:
            if isinstance(it, NbtTag):
                _write_payload(buf, it.tag_type, it.value)
            else:
                _write_payload(buf, elem_type, it)
    elif tag_type == TAG_COMPOUND:
        for k, v in value.items():
            if isinstance(v, NbtTag):
                tt, val = v.tag_type, v.value
            elif isinstance(v, dict):
                tt, val = TAG_COMPOUND, v
            elif isinstance(v, str):
                tt, val = TAG_STRING, v
            elif isinstance(v, bool):
                tt, val = TAG_BYTE, 1 if v else 0
            elif isinstance(v, int):
                tt, val = TAG_INT, v
            elif isinstance(v, float):
                tt, val = TAG_DOUBLE, v
            else:
                raise TypeError(f"Unsupported NBT value for key '{k}': {type(v)}")
            buf.write(struct.pack(">B", tt))
            _write_str(buf, k)
            _write_payload(buf, tt, val)
        buf.write(struct.pack(">B", TAG_END))
    elif tag_type == TAG_INT_ARRAY:
        buf.write(struct.pack(">i", len(value)))
        if value:
            buf.write(struct.pack(f">{len(value)}i", *value))
    elif tag_type == TAG_LONG_ARRAY:
        buf.write(struct.pack(">i", len(value)))
        if value:
            buf.write(struct.pack(f">{len(value)}q", *value))
    else:
        raise ValueError(f"Unsupported NBT tag type: {tag_type}")


def write_nbt_bytes(root_name: str, root: Dict[str, Any], compress: bool = True) -> bytes:
    buf = io.BytesIO()
    buf.write(struct.pack(">B", TAG_COMPOUND))
    _write_str(buf, root_name)
    _write_payload(buf, TAG_COMPOUND, root)
    data = buf.getvalue()
    return gzip.compress(data) if compress else data


# --- Blockstate Parsing & Mapping ---
def parse_blockstate_string(state_str: str) -> Tuple[str, Dict[str, str]]:
    """Parse 'minecraft:repeater[delay=2,facing=west]' -> ('minecraft:repeater', {'delay': '2', 'facing': 'west'})."""
    s = state_str.strip()
    if "[" in s and s.endswith("]"):
        name, prop_str = s.split("[", 1)
        props: Dict[str, str] = {}
        inner = prop_str[:-1].strip()
        if inner:
            for pair in inner.split(","):
                if "=" in pair:
                    k, v = pair.split("=", 1)
                    props[k.strip()] = v.strip()
        return name.strip(), props
    return s, {}


def _strip_ns(name: str) -> str:
    return name.split(":", 1)[1] if ":" in name else name


def _bool_prop(props: Dict[str, str], key: str, default: bool = False) -> bool:
    v = props.get(key)
    if v is None:
        return default
    return str(v).lower() == "true"


def _int_prop(props: Dict[str, str], key: str, default: int = 0) -> int:
    v = props.get(key)
    if v is None:
        return default
    try:
        return int(v)
    except ValueError:
        return default


_VALID_RAIL_SHAPES = {
    "north_south",
    "east_west",
    "north_east",
    "north_west",
    "south_east",
    "south_west",
    "ascending_east",
    "ascending_west",
    "ascending_north",
    "ascending_south",
}


def _pick_props(props: Dict[str, str], keys: Tuple[str, ...]) -> Dict[str, str]:
    out: Dict[str, str] = {}
    for k in keys:
        if k in props and props[k] != "":
            out[k] = str(props[k])
    return out


def from_minecraft_blockstate(name: str, props: Optional[Dict[str, str]] = None) -> Optional[Dict[str, Any]]:
    """Convert a Minecraft Java blockstate (name + properties) to an RSEngineMC block dict, or None for air.

    Preserves relevant blockstate `props`, distinct block variants (`trapped_chest`, `blast_furnace`,
    `smoker`, dyed `*_shulker_box`, wood trapdoors/doors/gates, ascending/curved rail shapes),
    and sets `"waterlogged": True` when `props["waterlogged"] == "true"`.
    """
    props = props or {}
    short = _strip_ns(name).lower()
    if short in ("air", "cave_air", "void_air", "structure_void"):
        return None

    is_waterlogged = _bool_prop(props, "waterlogged", False)
    blk: Dict[str, Any]

    # Redstone Dust
    if short == "redstone_wire":
        blk = {"type": "dust", "power": _int_prop(props, "power", 0)}
    # Torches
    elif short == "redstone_torch":
        blk = {"type": "torch", "attached": "down", "lit": _bool_prop(props, "lit", True)}
    elif short == "redstone_wall_torch":
        mc_facing = props.get("facing", "east")
        blk = {
            "type": "torch",
            "attached": OPPOSITE_DIR.get(mc_facing, "west"),
            "lit": _bool_prop(props, "lit", True),
        }
    # Repeater & Comparator (Vanilla Java `facing` points TOWARD REAR -> invert for signal output!)
    elif short == "repeater":
        mc_facing = props.get("facing", "west")
        blk = {
            "type": "repeater",
            "facing": OPPOSITE_DIR.get(mc_facing, "east"),
            "delay": max(1, min(4, _int_prop(props, "delay", 1))),
            "powered": _bool_prop(props, "powered", False),
            "locked": _bool_prop(props, "locked", False),
        }
    elif short == "comparator":
        mc_facing = props.get("facing", "west")
        mode = props.get("mode", "compare")
        if mode not in ("compare", "subtract"):
            mode = "compare"
        out = 15 if _bool_prop(props, "powered", False) else 0
        blk = {
            "type": "comparator",
            "facing": OPPOSITE_DIR.get(mc_facing, "east"),
            "mode": mode,
            "output": out,
        }
    # Observer
    elif short == "observer":
        blk = {
            "type": "observer",
            "facing": props.get("facing", "west"),
            "powered": _bool_prop(props, "powered", False),
        }
    # Pistons
    elif short in ("piston", "sticky_piston"):
        blk = {
            "type": short,
            "facing": props.get("facing", "east"),
            "extended": _bool_prop(props, "extended", False),
        }
    elif short == "piston_head":
        blk = {
            "type": "piston_head",
            "facing": props.get("facing", "east"),
            "sticky": props.get("type", "normal") == "sticky",
        }
    # Lamps & Copper Bulbs
    elif short == "redstone_lamp":
        blk = {"type": "lamp", "lit": _bool_prop(props, "lit", False)}
    elif short.endswith("copper_bulb"):
        blk = {
            "type": "copper_bulb",
            "lit": _bool_prop(props, "lit", False),
            "powered": _bool_prop(props, "powered", False),
        }
        if short != "copper_bulb":
            blk["_mc_id"] = short
    # Levers & Buttons
    elif short == "lever":
        face = props.get("face", "floor")
        if face == "floor":
            att = "down"
        elif face == "ceiling":
            att = "up"
        else:
            att = OPPOSITE_DIR.get(props.get("facing", "east"), "west")
        blk = {"type": "lever", "attached": att, "powered": _bool_prop(props, "powered", False)}
        keep = _pick_props(props, ("face", "facing"))
        if keep:
            blk["props"] = keep
    elif short.endswith("_button"):
        face = props.get("face", "floor")
        if face == "floor":
            att = "down"
        elif face == "ceiling":
            att = "up"
        else:
            att = OPPOSITE_DIR.get(props.get("facing", "east"), "west")
        is_wood = short not in ("stone_button", "polished_blackstone_button")
        blk = {
            "type": "button",
            "attached": att,
            "wood": is_wood,
            "powered": _bool_prop(props, "powered", False),
        }
        if short not in ("oak_button", "stone_button"):
            blk["_mc_id"] = short
        keep = _pick_props(props, ("face", "facing"))
        if keep:
            blk["props"] = keep
    # Storage & Containers (keep trapped_chest, blast_furnace, smoker & dyed *_shulker_box distinct!)
    elif short == "hopper":
        blk = {
            "type": "hopper",
            "facing": props.get("facing", "down"),
            "locked": not _bool_prop(props, "enabled", True),
            "items": 0,
            "cooldown": 0,
        }
    elif short == "dropper":
        blk = {
            "type": "dropper",
            "facing": props.get("facing", "east"),
            "triggered": _bool_prop(props, "triggered", False),
            "items": 0,
        }
    elif short == "dispenser":
        blk = {
            "type": "dispenser",
            "facing": props.get("facing", "east"),
            "triggered": _bool_prop(props, "triggered", False),
        }
    elif short == "shulker_box" or short.endswith("_shulker_box"):
        blk = {"type": "container", "kind": "shulker_box", "signal": 0}
        if short != "shulker_box":
            blk["color"] = short[: -len("_shulker_box")]
            blk["_mc_id"] = short
        keep = _pick_props(props, ("facing",))
        if keep:
            blk["props"] = keep
    elif short == "barrel":
        blk = {"type": "container", "kind": "barrel", "signal": 0}
        keep = _pick_props(props, ("facing", "open"))
        if keep:
            blk["props"] = keep
    elif short == "trapped_chest":
        blk = {"type": "container", "kind": "trapped_chest", "_mc_id": "trapped_chest", "signal": 0}
        keep = _pick_props(props, ("facing", "type"))
        if keep:
            blk["props"] = keep
    elif short == "chest":
        blk = {"type": "container", "kind": "chest", "signal": 0}
        keep = _pick_props(props, ("facing", "type"))
        if keep:
            blk["props"] = keep
    elif short == "copper_chest" or short.endswith("_copper_chest"):
        blk = {"type": "container", "kind": "copper_chest", "signal": 0}
        if short != "copper_chest":
            blk["_mc_id"] = short
        keep = _pick_props(props, ("facing", "type"))
        if keep:
            blk["props"] = keep
    elif short == "shelf" or short.endswith("_shelf"):
        blk = {"type": "container", "kind": "shelf", "signal": 0}
        if short != "shelf":
            blk["_mc_id"] = short
        keep = _pick_props(props, ("facing", "powered", "side_chain"))
        if keep:
            blk["props"] = keep
    elif short in ("furnace", "blast_furnace", "smoker"):
        blk = {"type": "container", "kind": "furnace", "signal": 0}
        if short != "furnace":
            blk["_mc_id"] = short
        keep = _pick_props(props, ("facing", "lit"))
        if keep:
            blk["props"] = keep
    elif short == "lectern":
        blk = {"type": "container", "kind": "lectern", "signal": 1 if _bool_prop(props, "has_book", False) else 0}
        keep = _pick_props(props, ("facing", "has_book", "powered"))
        if keep:
            blk["props"] = keep
    elif short == "composter":
        blk = {"type": "container", "kind": "composter", "signal": _int_prop(props, "level", 0)}
    elif short == "lava_cauldron":
        blk = {"type": "container", "kind": "cauldron", "_mc_id": "lava_cauldron", "signal": 3}
    elif short == "powder_snow_cauldron":
        lvl = max(1, min(3, _int_prop(props, "level", 1)))
        blk = {
            "type": "container",
            "kind": "cauldron",
            "_mc_id": "powder_snow_cauldron",
            "signal": lvl,
            "props": {"level": str(lvl)},
        }
    elif short == "water_cauldron":
        lvl = max(1, min(3, _int_prop(props, "level", 1)))
        blk = {
            "type": "container",
            "kind": "cauldron",
            "_mc_id": "water_cauldron",
            "signal": lvl,
            "props": {"level": str(lvl)},
        }
    elif short == "cauldron":
        blk = {"type": "container", "kind": "cauldron", "signal": 0}
    elif short == "crafter":
        blk = {"type": "container", "kind": "crafter", "signal": 0}
        keep = _pick_props(props, ("orientation", "crafting", "triggered"))
        if keep:
            blk["props"] = keep
    # Special Conductors / Movers / Transparent Blocks
    elif short == "redstone_block":
        blk = {"type": "redstone_block"}
    elif short == "target":
        blk = {"type": "target", "power": _int_prop(props, "power", 0)}
    elif short == "slime_block":
        blk = {"type": "slime"}
    elif short == "honey_block":
        blk = {"type": "honey"}
    elif short == "obsidian":
        blk = {"type": "obsidian"}
    elif short == "glowstone":
        blk = {"type": "glowstone"}
    elif short == "glass":
        blk = {"type": "glass"}
    # Mechanical / Misc Redstone
    elif short == "note_block":
        blk = {
            "type": "note_block",
            "note": _int_prop(props, "note", 0),
            "powered": _bool_prop(props, "powered", False),
        }
        keep = _pick_props(props, ("instrument",))
        if keep:
            blk["props"] = keep
    elif short in ("powered_rail", "activator_rail", "detector_rail", "rail"):
        rk = {
            "powered_rail": "powered",
            "activator_rail": "activator",
            "detector_rail": "detector",
        }.get(short, "normal")
        raw_shape = str(props.get("shape", "east_west")).lower()
        axis = raw_shape if raw_shape in _VALID_RAIL_SHAPES else "east_west"
        blk = {"type": "rail", "kind": rk, "axis": axis, "powered": _bool_prop(props, "powered", False)}
    elif short.endswith("_trapdoor"):
        blk = {"type": "trapdoor", "open": _bool_prop(props, "open", False), "_mc_id": short}
        keep = _pick_props(props, ("facing", "half", "powered"))
        if keep:
            blk["props"] = keep
    elif short == "iron_door":
        blk = {"type": "iron_door", "open": _bool_prop(props, "open", False), "_mc_id": short}
        keep = _pick_props(props, ("facing", "half", "hinge", "powered"))
        if keep:
            blk["props"] = keep
    elif short.endswith("_door"):
        blk = {"type": "oak_door", "open": _bool_prop(props, "open", False), "_mc_id": short}
        keep = _pick_props(props, ("facing", "half", "hinge", "powered"))
        if keep:
            blk["props"] = keep
    elif short.endswith("_fence_gate"):
        blk = {"type": "oak_fence_gate", "open": _bool_prop(props, "open", False), "_mc_id": short}
        keep = _pick_props(props, ("facing", "in_wall", "powered"))
        if keep:
            blk["props"] = keep
    elif short in ("oak_pressure_plate", "stone_pressure_plate") or short.endswith("_pressure_plate"):
        if short in ("light_weighted_pressure_plate", "heavy_weighted_pressure_plate"):
            blk = {"type": short, "power": _int_prop(props, "power", 0)}
        else:
            kind = "stone_pressure_plate" if "stone" in short else "oak_pressure_plate"
            blk = {"type": kind, "power": 15 if _bool_prop(props, "powered", False) else 0}
            if short != kind:
                blk["_mc_id"] = short
    elif short == "tripwire":
        blk = {"type": "tripwire", "triggered": _bool_prop(props, "powered", False)}
        keep = _pick_props(props, ("attached", "disarmed", "north", "south", "east", "west"))
        if keep:
            blk["props"] = keep
    elif short == "sculk_sensor":
        blk = {"type": "sculk_sensor", "power": _int_prop(props, "power", 0)}
    elif short == "calibrated_sculk_sensor":
        blk = {
            "type": "calibrated_sculk_sensor",
            "facing": props.get("facing", "north"),
            "power": _int_prop(props, "power", 0),
        }
    elif short == "daylight_detector":
        blk = {
            "type": "daylight_detector",
            "inverted": _bool_prop(props, "inverted", False),
            "power": _int_prop(props, "power", 0),
        }
    # Fluids & Physics
    elif short in ("water", "lava"):
        blk = {"type": short, "level": _int_prop(props, "level", 0)}
    elif short == "bubble_column":
        blk = {"type": "bubble_column", "upward": not _bool_prop(props, "drag", False)}
    # Universal lossless preservation for ALL 1,097+ Minecraft 1.21.4 blocks!
    elif short and all(ch.isalnum() or ch == "_" for ch in short):
        clean_props = {k: str(v) for k, v in props.items() if k != "waterlogged"}
        blk = {"type": short, "props": clean_props} if clean_props else {"type": short}
    else:
        blk = {"type": "smooth_stone"}

    mc_id_val = blk.get("_mc_id")
    if isinstance(mc_id_val, str) and mc_id_val and blk.get("kind") != mc_id_val:
        blk.setdefault("props", {})["_mc_id"] = mc_id_val

    if is_waterlogged:
        blk["waterlogged"] = True
    return blk


def _max_stack_for_item(item_id: str) -> int:
    s = _strip_ns(item_id).lower()
    if (
        s.endswith("_bed")
        or s.startswith("music_disc_")
        or s in ("enchanted_book", "written_book", "cake", "flint_and_steel", "shears", "spyglass", "brush", "mace", "powder_snow_bucket")
        or any(
            k in s
            for k in (
                "sword", "pickaxe", "axe", "shovel", "hoe", "bow", "crossbow", "trident",
                "helmet", "chestplate", "leggings", "boots", "elytra", "shield",
                "minecart", "boat", "shulker_box", "potion", "totem", "saddle",
                "water_bucket", "lava_bucket", "milk_bucket",
            )
        )
    ):
        return 1
    if any(k in s for k in ("ender_pearl", "snowball", "egg", "bucket", "sign", "banner", "honey_bottle", "armor_stand", "writable_book")):
        return 16
    return 64


def _default_slots_for_block(blk: Dict[str, Any]) -> int:
    t = str(blk.get("type") or "").strip().lower()
    k = str(blk.get("kind") or "barrel").strip().lower() if t == "container" else t
    if k == "hopper":
        return 5
    if k in ("dropper", "dispenser", "crafter"):
        return 9
    if k in ("furnace", "blast_furnace", "smoker", "shelf") or k.endswith("_shelf"):
        return 3
    if k == "brewing_stand":
        return 5
    if k == "chiseled_bookshelf":
        return 6
    if k in ("lectern", "jukebox", "decorated_pot"):
        return 1
    return 27


_ENTITY_FACING_FROM_BYTE = {
    0: "down",
    1: "up",
    2: "north",
    3: "south",
    4: "west",
    5: "east",
}
_ENTITY_FACING_TO_BYTE = {v: k for k, v in _ENTITY_FACING_FROM_BYTE.items()}

_KNOWN_MOB_IDS = {
    "sheep", "chicken", "cow", "pig", "iron_golem", "villager", "zombie", "skeleton",
    "wither_skeleton", "creeper", "spider", "witch", "piglin", "enderman", "allay",
    "copper_golem", "blaze", "slime", "magma_cube", "shulker", "cat", "snow_golem",
    "zombified_piglin", "stray", "bee", "endermite", "frog", "guardian", "breeze",
    "silverfish", "hoglin", "zoglin", "drowned", "warden", "bogged", "creaking", "ghast",
}


def _decode_text_component(raw: Any) -> str:
    """Decode a Minecraft JSON/NBT text component (string, JSON string, or compound) into plain text."""
    if raw is None:
        return ""
    if isinstance(raw, dict):
        parts: List[str] = []
        if "text" in raw:
            parts.append(str(raw["text"]))
        elif "raw" in raw:
            parts.append(_decode_text_component(raw["raw"]))
        if isinstance(raw.get("extra"), list):
            for ex in raw["extra"]:
                parts.append(_decode_text_component(ex))
        return "".join(parts)
    if isinstance(raw, list):
        return "".join(_decode_text_component(x) for x in raw)
    s = str(raw)
    st = s.strip()
    if (st.startswith("{") and st.endswith("}")) or (st.startswith('"') and st.endswith('"')) or (st.startswith("[") and st.endswith("]")):
        try:
            parsed = json.loads(st)
            if isinstance(parsed, str):
                return parsed
            if isinstance(parsed, (dict, list)):
                return _decode_text_component(parsed)
        except Exception:
            pass
    return s


def _parse_item_stack_nbt(it: Dict[str, Any], include_slot: bool = True) -> Optional[Dict[str, Any]]:
    """Parse a Minecraft ItemStack NBT compound, preserving 1.20.5+ & legacy nested shulker `contents` and `custom_name`."""
    if not isinstance(it, dict):
        return None
    raw_id = it.get("id")
    if not raw_id:
        return None
    item_id = _strip_ns(str(raw_id))
    count = int(it.get("count", it.get("Count", 1)))
    if count <= 0:
        return None
    ms = _max_stack_for_item(item_id)
    entry: Dict[str, Any] = {
        "item": item_id,
        "count": min(count, ms),
        "max_stack": ms,
    }
    if include_slot and "Slot" in it:
        entry["slot"] = int(it["Slot"])

    comps = it.get("components") if isinstance(it.get("components"), dict) else None
    tag = it.get("tag") if isinstance(it.get("tag"), dict) else None

    # 1. Preserve custom_name (1.20.5+ components["minecraft:custom_name"] or legacy tag.display.Name)
    raw_cname = None
    if comps is not None:
        raw_cname = comps.get("minecraft:custom_name")
        if raw_cname is None:
            raw_cname = comps.get("custom_name")
    if raw_cname is None and tag is not None and isinstance(tag.get("display"), dict):
        raw_cname = tag["display"].get("Name")
    if raw_cname is not None:
        decoded_name = _decode_text_component(raw_cname)
        if decoded_name != "":
            entry["custom_name"] = decoded_name

    # 2. Preserve nested container contents (1.20.5+ components["minecraft:container"] OR legacy tag.BlockEntityTag.Items)
    nested_contents: List[Dict[str, Any]] = []
    if comps is not None:
        mc_cont = comps.get("minecraft:container")
        if mc_cont is None:
            mc_cont = comps.get("container")
        if isinstance(mc_cont, list):
            for idx_c, c_entry in enumerate(mc_cont):
                if not isinstance(c_entry, dict):
                    continue
                c_slot = int(c_entry.get("slot", idx_c))
                c_item_raw = c_entry.get("item")
                if isinstance(c_item_raw, dict):
                    parsed_sub = _parse_item_stack_nbt(c_item_raw, include_slot=False)
                    if parsed_sub is not None:
                        parsed_sub["slot"] = c_slot
                        nested_contents.append(parsed_sub)
    if not nested_contents and tag is not None:
        bet = tag.get("BlockEntityTag")
        if isinstance(bet, dict) and isinstance(bet.get("Items"), list):
            for idx_l, l_entry in enumerate(bet["Items"]):
                if not isinstance(l_entry, dict):
                    continue
                parsed_sub = _parse_item_stack_nbt(l_entry, include_slot=True)
                if parsed_sub is not None:
                    if "slot" not in parsed_sub:
                        parsed_sub["slot"] = idx_l
                    nested_contents.append(parsed_sub)
    if nested_contents:
        entry["contents"] = nested_contents
    return entry


def _serialize_item_stack_nbt(st: Dict[str, Any], slot_num: Optional[int] = None) -> Dict[str, Any]:
    """Serialize an RSEngineMC slot/item dict to a Minecraft Java 1.21.4 ItemStack NBT compound."""
    item_name = str(st.get("item") or "stone")
    if ":" not in item_name:
        item_name = f"minecraft:{item_name}"
    comp: Dict[str, Any] = {
        "id": nbt_str(item_name),
        "count": nbt_int(max(1, int(st.get("count", 1)))),
    }
    if slot_num is not None:
        comp["Slot"] = nbt_byte(int(slot_num))

    components: Dict[str, Any] = {}
    if st.get("custom_name") is not None and str(st["custom_name"]) != "":
        components["minecraft:custom_name"] = nbt_str(json.dumps(str(st["custom_name"])))

    raw_contents = st.get("contents")
    nested_slots: Optional[List[Any]] = None
    if isinstance(raw_contents, list):
        nested_slots = raw_contents
    elif isinstance(raw_contents, dict) and isinstance(raw_contents.get("slots"), list):
        nested_slots = raw_contents["slots"]

    if nested_slots:
        cont_entries: List[Dict[str, Any]] = []
        for n_idx, nst in enumerate(nested_slots):
            if not isinstance(nst, dict):
                continue
            nslot = int(nst.get("slot", n_idx))
            n_item = _serialize_item_stack_nbt(nst, slot_num=None)
            cont_entries.append({"slot": nbt_int(nslot), "item": n_item})
        if cont_entries:
            components["minecraft:container"] = nbt_list(TAG_COMPOUND, cont_entries)

    if components:
        comp["components"] = components
    return comp


def _parse_nbt_items_list(items_nbt: Any) -> List[Dict[str, Any]]:
    out: List[Dict[str, Any]] = []
    if not isinstance(items_nbt, list):
        return out
    for it in items_nbt:
        parsed = _parse_item_stack_nbt(it, include_slot=True)
        if parsed is not None:
            out.append(parsed)
    return out


def _parse_entity_nbt(ent_nbt: Dict[str, Any], origin_offset: Tuple[float, float, float] = (0.0, 0.0, 0.0)) -> Optional[Dict[str, Any]]:
    """Convert a Minecraft Java entity NBT compound into an RSEngineMC entity dict."""
    if not isinstance(ent_nbt, dict):
        return None
    raw_id = str(ent_nbt.get("id") or ent_nbt.get("Id") or "").strip()
    if not raw_id:
        return None
    short = _strip_ns(raw_id).lower()
    pos_raw = ent_nbt.get("Pos")
    if not isinstance(pos_raw, list) or len(pos_raw) < 3:
        return None
    ox, oy, oz = origin_offset
    pos = [float(pos_raw[0]) + ox, float(pos_raw[1]) + oy, float(pos_raw[2]) + oz]

    mot_raw = ent_nbt.get("Motion")
    vel = (
        [float(mot_raw[0]), float(mot_raw[1]), float(mot_raw[2])]
        if isinstance(mot_raw, list) and len(mot_raw) >= 3
        else [0.0, 0.0, 0.0]
    )
    rot_raw = ent_nbt.get("Rotation")
    rot = (
        [float(rot_raw[0]), float(rot_raw[1])]
        if isinstance(rot_raw, list) and len(rot_raw) >= 2
        else None
    )

    ent: Dict[str, Any]
    if short == "item":
        item_tag = ent_nbt.get("Item") if isinstance(ent_nbt.get("Item"), dict) else {}
        item_name = _strip_ns(str(item_tag.get("id", "stone")))
        count = int(item_tag.get("count", item_tag.get("Count", 1)))
        ent = {"type": "item", "pos": pos, "vel": vel, "item": item_name, "count": max(1, count)}
    elif short in ("minecart", "hopper_minecart", "chest_minecart", "tnt_minecart"):
        ent = {"type": short, "pos": pos, "vel": vel}
        if rot is not None:
            yaw = rot[0] % 360.0
            ent["axis"] = "north_south" if (45.0 <= yaw < 135.0 or 225.0 <= yaw < 315.0) else "east_west"
            ent["rotation"] = rot
        items = _parse_nbt_items_list(ent_nbt.get("Items"))
        if items:
            ent["items"] = items
        if short == "tnt_minecart" and "TNTFuse" in ent_nbt and int(ent_nbt["TNTFuse"]) >= 0:
            ent["fuse"] = int(ent_nbt["TNTFuse"])
    elif short in ("item_frame", "glow_item_frame"):
        facing_b = int(ent_nbt.get("Facing", 2))
        facing = _ENTITY_FACING_FROM_BYTE.get(facing_b, "north")
        item_tag = ent_nbt.get("Item") if isinstance(ent_nbt.get("Item"), dict) else None
        has_item = bool(item_tag and item_tag.get("id"))
        ent = {
            "type": short,
            "pos": pos,
            "vel": vel,
            "facing": facing,
            "has_item": has_item,
            "rotation": int(ent_nbt.get("ItemRotation", 0)) % 8,
        }
        if has_item and item_tag is not None:
            ent["item"] = _strip_ns(str(item_tag.get("id", "arrow")))
    elif short == "armor_stand":
        ent = {"type": "armor_stand", "pos": pos, "vel": vel}
        if rot is not None:
            ent["rotation"] = rot
    elif short in ("tnt", "primed_tnt"):
        ent = {"type": "primed_tnt", "pos": pos, "vel": vel, "fuse": int(ent_nbt.get("fuse", ent_nbt.get("Fuse", 80)))}
    elif short == "falling_block":
        bs = ent_nbt.get("BlockState") if isinstance(ent_nbt.get("BlockState"), dict) else {}
        bname = _strip_ns(str(bs.get("Name", "sand")))
        ent = {"type": "falling_block", "pos": pos, "vel": vel, "block": bname}
    elif short in ("arrow", "ender_pearl", "wind_charge", "trident", "egg", "snowball"):
        ent = {"type": short, "pos": pos, "vel": vel}
        if "inGround" in ent_nbt:
            ent["stuck"] = bool(ent_nbt["inGround"])
    elif short == "boat" or short.endswith("_boat") or short == "chest_boat" or short.endswith("_chest_boat"):
        is_chest = "chest_boat" in short
        wood = str(ent_nbt.get("Type") or "").strip().lower()
        if not wood:
            wood = short.replace("_chest_boat", "").replace("_boat", "") or "oak"
            if wood in ("boat", "chest"):
                wood = "oak"
        ent = {"type": "chest_boat" if is_chest else "boat", "pos": pos, "vel": vel, "wood": wood}
        items = _parse_nbt_items_list(ent_nbt.get("Items"))
        if items:
            ent["items"] = items
        if rot is not None:
            ent["rotation"] = rot
    elif short in _KNOWN_MOB_IDS:
        ent = {"type": "mob", "mob": short, "pos": pos, "vel": vel}
        if "Health" in ent_nbt:
            ent["health"] = float(ent_nbt["Health"])
        if ent_nbt.get("Sheared"):
            ent["sheared"] = True
        if "Age" in ent_nbt and int(ent_nbt["Age"]) < 0:
            ent["baby"] = True
        if rot is not None:
            ent["rotation"] = rot
    else:
        ent = {"type": short, "pos": pos, "vel": vel}
        if rot is not None:
            ent["rotation"] = rot
    return ent


def _serialize_entity_nbt(ent: Dict[str, Any], offset: Tuple[float, float, float] = (0.0, 0.0, 0.0)) -> Dict[str, Any]:
    """Serialize an RSEngineMC entity dict to a Minecraft Java 1.21.4 NBT compound."""
    etype = _strip_ns(str(ent.get("type") or "armor_stand")).lower()
    pos_raw = ent.get("pos") or [0.5, 0.0, 0.5]
    vel_raw = ent.get("vel") or [0.0, 0.0, 0.0]
    ox, oy, oz = offset
    px, py, pz = float(pos_raw[0]) - ox, float(pos_raw[1]) - oy, float(pos_raw[2]) - oz
    vx, vy, vz = float(vel_raw[0]), float(vel_raw[1]), float(vel_raw[2])

    mc_id = f"minecraft:{etype}"
    if etype == "mob":
        mob_name = _strip_ns(str(ent.get("mob") or "sheep")).lower()
        mc_id = f"minecraft:{mob_name}"
    elif etype == "primed_tnt":
        mc_id = "minecraft:tnt"
    elif etype in ("boat", "chest_boat"):
        wood = str(ent.get("wood") or "oak").lower()
        mc_id = f"minecraft:{wood}_{etype}"

    rot_raw = ent.get("rotation")
    if isinstance(rot_raw, (list, tuple)) and len(rot_raw) >= 2:
        yaw, pitch = float(rot_raw[0]), float(rot_raw[1])
    elif etype.endswith("minecart") and ent.get("axis") == "north_south":
        yaw, pitch = 90.0, 0.0
    else:
        yaw, pitch = 0.0, 0.0

    comp: Dict[str, Any] = {
        "id": nbt_str(mc_id),
        "Pos": nbt_list(TAG_DOUBLE, [nbt_double(px), nbt_double(py), nbt_double(pz)]),
        "Motion": nbt_list(TAG_DOUBLE, [nbt_double(vx), nbt_double(vy), nbt_double(vz)]),
        "Rotation": nbt_list(TAG_FLOAT, [nbt_float(yaw), nbt_float(pitch)]),
    }

    if etype == "item":
        item_st: Dict[str, Any] = {
            "item": str(ent.get("item") or "stone"),
            "count": max(1, int(ent.get("count", 1))),
        }
        if ent.get("custom_name") is not None:
            item_st["custom_name"] = ent["custom_name"]
        if ent.get("contents") is not None:
            item_st["contents"] = ent["contents"]
        comp["Item"] = _serialize_item_stack_nbt(item_st, slot_num=None)
    elif etype in ("item_frame", "glow_item_frame"):
        facing = str(ent.get("facing") or "north").lower()
        comp["Facing"] = nbt_byte(_ENTITY_FACING_TO_BYTE.get(facing, 2))
        rot_idx = int(rot_raw) % 8 if isinstance(rot_raw, int) else 0
        comp["ItemRotation"] = nbt_byte(rot_idx)
        if ent.get("has_item", True):
            item_name = str(ent.get("item") or "arrow")
            if ":" not in item_name:
                item_name = f"minecraft:{item_name}"
            comp["Item"] = {"id": nbt_str(item_name), "count": nbt_int(1)}
    elif etype in ("minecart", "hopper_minecart", "chest_minecart", "tnt_minecart", "boat", "chest_boat"):
        items = ent.get("items") or []
        if isinstance(items, list) and items:
            nbt_items: List[Dict[str, Any]] = []
            for idx_i, st in enumerate(items):
                if not isinstance(st, dict):
                    continue
                nbt_items.append(_serialize_item_stack_nbt(st, slot_num=int(st.get("slot", idx_i))))
            comp["Items"] = nbt_list(TAG_COMPOUND, nbt_items)
        if etype == "tnt_minecart" and ent.get("fuse") is not None:
            comp["TNTFuse"] = nbt_int(int(ent["fuse"]))
    elif etype == "primed_tnt":
        comp["fuse"] = nbt_short(int(ent.get("fuse", 80)))
    elif etype == "falling_block":
        bname = str(ent.get("block") or "sand")
        if ":" not in bname:
            bname = f"minecraft:{bname}"
        comp["BlockState"] = {"Name": nbt_str(bname)}
    elif etype == "mob":
        if ent.get("health") is not None:
            comp["Health"] = nbt_float(float(ent["health"]))
        if ent.get("sheared"):
            comp["Sheared"] = nbt_byte(1)
        if ent.get("baby"):
            comp["Age"] = nbt_int(-24000)
    elif etype in ("arrow", "trident") and ent.get("stuck"):
        comp["inGround"] = nbt_byte(1)
    return comp


_DIRECT_TILE_ENTITY_IDS: Dict[str, str] = {
    "chest": "minecraft:chest",
    "trapped_chest": "minecraft:trapped_chest",
    "furnace": "minecraft:furnace",
    "blast_furnace": "minecraft:blast_furnace",
    "smoker": "minecraft:smoker",
    "crafter": "minecraft:crafter",
    "shulker_box": "minecraft:shulker_box",
    "shelf": "minecraft:shelf",
    "copper_chest": "minecraft:copper_chest",
    "hopper": "minecraft:hopper",
    "dropper": "minecraft:dropper",
    "dispenser": "minecraft:dispenser",
    "barrel": "minecraft:barrel",
    "lectern": "minecraft:lectern",
    "chiseled_bookshelf": "minecraft:chiseled_bookshelf",
    "jukebox": "minecraft:jukebox",
    "decorated_pot": "minecraft:decorated_pot",
    "beehive": "minecraft:beehive",
    "bee_nest": "minecraft:beehive",
    "brewing_stand": "minecraft:brewing_stand",
}


def _resolve_te_name(raw: Any) -> Optional[str]:
    if not isinstance(raw, str) or not raw.strip():
        return None
    s = _strip_ns(raw.strip().lower())
    if s == "shulker_box" or s.endswith("_shulker_box"):
        return "minecraft:shulker_box"
    if s == "shelf" or s.endswith("_shelf"):
        return "minecraft:shelf"
    if s == "copper_chest" or s.endswith("_copper_chest"):
        return "minecraft:copper_chest"
    if s == "hanging_sign" or s.endswith("_hanging_sign"):
        return "minecraft:hanging_sign"
    if s == "sign" or s.endswith("_sign"):
        return "minecraft:sign"
    return _DIRECT_TILE_ENTITY_IDS.get(s)


def _tile_entity_id_for_block(blk: Dict[str, Any]) -> str:
    """Resolve exact vanilla Minecraft Java 1.21.4 BlockEntity ID for any block dict."""
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw_mc = blk.get("_mc_id") or (props.get("_mc_id") if props else None)
    resolved_mc = _resolve_te_name(raw_mc)
    if resolved_mc is not None:
        return resolved_mc
    if isinstance(raw_mc, str) and raw_mc.strip():
        return f"minecraft:{_strip_ns(raw_mc.strip().lower())}"

    t = str(blk.get("type") or "").strip().lower()
    if t == "container":
        ck = str(blk.get("kind") or "barrel").strip().lower()
        resolved_ck = _resolve_te_name(ck)
        if resolved_ck is not None:
            return resolved_ck
        return f"minecraft:{ck}"

    resolved_t = _resolve_te_name(t)
    if resolved_t is not None:
        return resolved_t
    return "minecraft:barrel"


def _parse_disabled_slots_value(raw: Any) -> List[int]:
    """Decode Crafter disabled slots from int bitmask, list/set/tuple of 0..8 ints, or comma string."""
    if raw is None or isinstance(raw, bool):
        return []
    if isinstance(raw, int):
        return [i for i in range(9) if (raw >> i) & 1]
    if isinstance(raw, (list, tuple, set, frozenset)):
        out: set = set()
        for v in raw:
            try:
                iv = int(v)
                if 0 <= iv < 9:
                    out.add(iv)
            except (TypeError, ValueError):
                pass
        return sorted(out)
    if isinstance(raw, str):
        s = raw.strip().strip("[]")
        if not s:
            return []
        if s.isdigit():
            val = int(s)
            if 0 <= val < 9 and "," not in raw:
                return [val]
            return [i for i in range(9) if (val >> i) & 1]
        out_s: set = set()
        for part in s.split(","):
            part = part.strip()
            if part:
                try:
                    iv = int(part)
                    if 0 <= iv < 9:
                        out_s.add(iv)
                except ValueError:
                    pass
        return sorted(out_s)
    return []


def _extract_disabled_slots(inv: Optional[Dict[str, Any]], blk: Dict[str, Any]) -> List[int]:
    slots_set: set = set()
    if isinstance(inv, dict) and inv.get("locked_slots"):
        slots_set.update(_parse_disabled_slots_value(inv.get("locked_slots")))
    if blk.get("locked_slots"):
        slots_set.update(_parse_disabled_slots_value(blk.get("locked_slots")))
    props = blk.get("props")
    if isinstance(props, dict) and props.get("disabled_slots") is not None:
        slots_set.update(_parse_disabled_slots_value(props.get("disabled_slots")))
    return sorted(slots_set)


def _is_lectern_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").strip().lower()
    if t == "lectern":
        return True
    return t == "container" and str(blk.get("kind") or "").strip().lower() == "lectern"


def _is_crafter_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").strip().lower()
    if t == "crafter":
        return True
    return t == "container" and str(blk.get("kind") or "").strip().lower() == "crafter"


def _is_brewing_stand_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").strip().lower()
    if t == "brewing_stand":
        return True
    return t == "container" and str(blk.get("kind") or "").strip().lower() == "brewing_stand"


def _is_chiseled_bookshelf_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").strip().lower()
    if t == "chiseled_bookshelf":
        return True
    return t == "container" and str(blk.get("kind") or "").strip().lower() == "chiseled_bookshelf"


def _is_jukebox_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").strip().lower()
    if t == "jukebox":
        return True
    return t == "container" and str(blk.get("kind") or "").strip().lower() == "jukebox"


def _is_decorated_pot_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").strip().lower()
    if t == "decorated_pot":
        return True
    return t == "container" and str(blk.get("kind") or "").strip().lower() == "decorated_pot"


def _is_beehive_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").strip().lower()
    if t in ("beehive", "bee_nest"):
        return True
    return t == "container" and str(blk.get("kind") or "").strip().lower() in ("beehive", "bee_nest")


def _is_sign_block(blk: Dict[str, Any]) -> bool:
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw = str(blk.get("_mc_id") or (props.get("_mc_id") if props else None) or blk.get("type") or "").strip().lower()
    s = _strip_ns(raw)
    return s == "sign" or s.endswith("_sign")


def _is_hanging_sign_block(blk: Dict[str, Any]) -> bool:
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw = str(blk.get("_mc_id") or (props.get("_mc_id") if props else None) or blk.get("type") or "").strip().lower()
    s = _strip_ns(raw)
    return s == "hanging_sign" or s.endswith("_hanging_sign")


def _sync_blockstate_for_export(blk: Dict[str, Any], inv: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
    """Return block copy with auto-synced blockstate props from inventory/BlockEntity metadata (brewing stand bottles, bookshelf slots, jukebox record, beehive honey_level)."""
    if _is_brewing_stand_block(blk):
        if isinstance(inv, dict) and inv.get("slots") is not None:
            nb = dict(blk)
            props = dict(blk.get("props") or {}) if isinstance(blk.get("props"), dict) else {}
            occ = {int(st.get("slot", i)) for i, st in enumerate(inv.get("slots") or []) if isinstance(st, dict) and int(st.get("count", 0)) > 0}
            for i in range(3):
                props[f"has_bottle_{i}"] = "true" if i in occ else "false"
            nb["props"] = props
            return nb
        return blk
    if _is_chiseled_bookshelf_block(blk):
        if isinstance(inv, dict) and inv.get("slots") is not None:
            nb = dict(blk)
            props = dict(blk.get("props") or {}) if isinstance(blk.get("props"), dict) else {}
            occ = {int(st.get("slot", i)) for i, st in enumerate(inv.get("slots") or []) if isinstance(st, dict) and int(st.get("count", 0)) > 0}
            for i in range(6):
                props[f"slot_{i}_occupied"] = "true" if i in occ else "false"
            nb["props"] = props
            return nb
        return blk
    if _is_jukebox_block(blk):
        has_rec = bool(blk.get("record_item")) or bool((blk.get("props") or {}).get("record")) or bool(inv and inv.get("slots"))
        if has_rec:
            nb = dict(blk)
            props = dict(blk.get("props") or {}) if isinstance(blk.get("props"), dict) else {}
            props["has_record"] = "true"
            nb["props"] = props
            return nb
        return blk
    if _is_beehive_block(blk) and blk.get("honey_level") is not None:
        nb = dict(blk)
        props = dict(blk.get("props") or {}) if isinstance(blk.get("props"), dict) else {}
        props["honey_level"] = str(max(0, min(5, int(blk["honey_level"]))))
        nb["props"] = props
        return nb
    return blk


def _build_sign_tile_entity_nbt(blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    """Build a Minecraft Java 1.20+/1.21.4 Sign or Hanging Sign BlockEntity NBT compound."""
    te_id = "minecraft:hanging_sign" if _is_hanging_sign_block(blk) else "minecraft:sign"
    raw_st = blk.get("sign_text")

    def _norm4(v: Any) -> List[str]:
        if v is None:
            return ["", "", "", ""]
        if isinstance(v, str):
            parts = v.splitlines()
        elif isinstance(v, (list, tuple)):
            parts = [str(p) for p in v]
        else:
            parts = [str(v)]
        return (parts + ["", "", "", ""])[:4]

    front_color = "black"
    back_color = "black"
    front_glow = False
    back_glow = False
    waxed = False
    if isinstance(raw_st, dict):
        front_lines = _norm4(raw_st.get("front"))
        back_lines = _norm4(raw_st.get("back"))
        waxed = bool(raw_st.get("waxed", raw_st.get("is_waxed", False)))
        front_color = str(raw_st.get("front_color") or raw_st.get("color") or "black")
        back_color = str(raw_st.get("back_color") or "black")
        front_glow = bool(raw_st.get("front_glow", raw_st.get("glow", False)))
        back_glow = bool(raw_st.get("back_glow", False))
    else:
        front_lines = _norm4(raw_st)
        back_lines = ["", "", "", ""]

    return {
        "id": nbt_str(te_id),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
        "is_waxed": nbt_byte(1 if waxed else 0),
        "front_text": {
            "color": nbt_str(front_color),
            "has_glowing_text": nbt_byte(1 if front_glow else 0),
            "messages": nbt_list(TAG_STRING, [nbt_str(json.dumps(line)) for line in front_lines]),
        },
        "back_text": {
            "color": nbt_str(back_color),
            "has_glowing_text": nbt_byte(1 if back_glow else 0),
            "messages": nbt_list(TAG_STRING, [nbt_str(json.dumps(line)) for line in back_lines]),
        },
    }


def _build_jukebox_tile_entity_nbt(inv: Optional[Dict[str, Any]], blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    te: Dict[str, Any] = {
        "id": nbt_str("minecraft:jukebox"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
    }
    rec = blk.get("record_item")
    if not isinstance(rec, dict):
        if isinstance(inv, dict) and inv.get("slots"):
            rec = inv["slots"][0]
        elif isinstance(blk.get("props"), dict) and blk["props"].get("record"):
            rec_id = str(blk["props"]["record"])
            if not rec_id.startswith("music_disc_") and ":" not in rec_id:
                rec_id = f"music_disc_{rec_id}"
            rec = {"item": rec_id, "count": 1}
    if isinstance(rec, dict) and rec.get("item"):
        te["RecordItem"] = _serialize_item_stack_nbt(rec, slot_num=None)
    if blk.get("ticks_since_song_started") is not None:
        te["ticks_since_song_started"] = nbt_long(int(blk["ticks_since_song_started"]))
    return te


def _build_decorated_pot_tile_entity_nbt(inv: Optional[Dict[str, Any]], blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    te: Dict[str, Any] = {
        "id": nbt_str("minecraft:decorated_pot"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
    }
    sherds = blk.get("sherds")
    if isinstance(sherds, (list, tuple)) and sherds:
        norm_sh = [s if ":" in str(s) else f"minecraft:{str(s)}" for s in list(sherds)[:4]]
        while len(norm_sh) < 4:
            norm_sh.append("minecraft:brick")
        te["sherds"] = nbt_list(TAG_STRING, [nbt_str(s) for s in norm_sh])
    item_st = None
    if isinstance(inv, dict) and inv.get("slots"):
        item_st = inv["slots"][0]
    elif isinstance(blk.get("item"), dict):
        item_st = blk["item"]
    if isinstance(item_st, dict) and item_st.get("item"):
        te["item"] = _serialize_item_stack_nbt(item_st, slot_num=None)
    return te


def _build_beehive_tile_entity_nbt(blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    te: Dict[str, Any] = {
        "id": nbt_str("minecraft:beehive"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
    }
    raw_bees = blk.get("bees")
    bees_nbt: List[Dict[str, Any]] = []
    if isinstance(raw_bees, int) and not isinstance(raw_bees, bool):
        for _ in range(max(0, min(3, raw_bees))):
            bees_nbt.append(
                {
                    "entity_data": {"id": nbt_str("minecraft:bee")},
                    "min_ticks_in_hive": nbt_int(600),
                    "ticks_in_hive": nbt_int(0),
                }
            )
    elif isinstance(raw_bees, list):
        for b_ent in raw_bees:
            if not isinstance(b_ent, dict):
                continue
            ed_raw = b_ent.get("entity_data") if isinstance(b_ent.get("entity_data"), dict) else {}
            ed: Dict[str, Any] = {"id": nbt_str(str(ed_raw.get("id") or "minecraft:bee"))}
            if ed_raw.get("HasNectar") is not None:
                ed["HasNectar"] = nbt_byte(1 if ed_raw["HasNectar"] else 0)
            bees_nbt.append(
                {
                    "entity_data": ed,
                    "min_ticks_in_hive": nbt_int(int(b_ent.get("min_ticks_in_hive", 600))),
                    "ticks_in_hive": nbt_int(int(b_ent.get("ticks_in_hive", 0))),
                }
            )
    te["bees"] = nbt_list(TAG_COMPOUND, bees_nbt)
    return te


def _build_lectern_tile_entity_nbt(signal: int, rx: int, ry: int, rz: int) -> Dict[str, Any]:
    """Build a valid Minecraft Java 1.21.4 Lectern BlockEntity with a 15-page written book & Page = signal - 1."""
    sig = max(1, min(15, int(signal)))
    pages = [{"raw": nbt_str(f"Page {i + 1}")} for i in range(15)]
    book_nbt: Dict[str, Any] = {
        "id": nbt_str("minecraft:written_book"),
        "count": nbt_int(1),
        "components": {
            "minecraft:written_book_content": {
                "title": {"raw": nbt_str("Signal")},
                "author": nbt_str("RSEngineMC"),
                "pages": nbt_list(TAG_COMPOUND, pages),
            }
        },
    }
    return {
        "id": nbt_str("minecraft:lectern"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
        "Book": book_nbt,
        "Page": nbt_int(sig - 1),
    }


def _synthesize_shorthand_inventory(blk: Dict[str, Any]) -> Optional[Dict[str, Any]]:
    """Synthesize slot entries when a container block has shorthand `blk['items'] = N > 0` without explicit inventory."""
    raw_items = blk.get("items")
    if not isinstance(raw_items, (int, float)) or isinstance(raw_items, bool):
        return None
    total = int(raw_items)
    if total <= 0:
        return None
    t = str(blk.get("type") or "").strip().lower()
    ck = str(blk.get("kind") or "").strip().lower() if t == "container" else t
    if ck in ("lectern", "composter", "cauldron", "water_cauldron", "lava_cauldron", "powder_snow_cauldron"):
        return None
    if t != "container" and _resolve_te_name(t) is None:
        return None
    n_slots = _default_slots_for_block(blk)
    item_id = "stone"
    if t == "dispenser":
        payload = str(blk.get("payload") or "items").strip().lower()
        payload_map = {
            "water": "water_bucket",
            "water_bucket": "water_bucket",
            "lava": "lava_bucket",
            "lava_bucket": "lava_bucket",
            "tnt": "tnt",
            "arrow": "arrow",
            "arrows": "arrow",
            "shears": "shears",
            "bone_meal": "bone_meal",
            "fire_charge": "fire_charge",
            "wind_charge": "wind_charge",
        }
        item_id = payload_map.get(payload, "stone")
    ms = _max_stack_for_item(item_id)
    rem = min(total, n_slots * ms)
    slots: List[Dict[str, Any]] = []
    slot_idx = 0
    while rem > 0 and slot_idx < n_slots:
        take = min(rem, ms)
        slots.append({"slot": slot_idx, "item": item_id, "count": take, "max_stack": ms})
        rem -= take
        slot_idx += 1
    if not slots:
        return None
    return {
        "size": n_slots,
        "is_shulker": (ck == "shulker_box" or ck.endswith("_shulker_box")),
        "slots": slots,
    }


def _build_tile_entity_nbt(inv: Optional[Dict[str, Any]], blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    if _is_lectern_block(blk) and int(blk.get("signal", 0)) > 0:
        return _build_lectern_tile_entity_nbt(int(blk["signal"]), rx, ry, rz)
    if _is_sign_block(blk):
        return _build_sign_tile_entity_nbt(blk, rx, ry, rz)
    if _is_jukebox_block(blk):
        return _build_jukebox_tile_entity_nbt(inv, blk, rx, ry, rz)
    if _is_decorated_pot_block(blk):
        return _build_decorated_pot_tile_entity_nbt(inv, blk, rx, ry, rz)
    if _is_beehive_block(blk):
        return _build_beehive_tile_entity_nbt(blk, rx, ry, rz)

    te_id = _tile_entity_id_for_block(blk)
    items_list: List[Dict[str, Any]] = []
    for s_idx, st in enumerate((inv or {}).get("slots", []) or []):
        if st is None:
            continue
        slot_num = int(st.get("slot", s_idx))
        items_list.append(_serialize_item_stack_nbt(st, slot_num=slot_num))
    te: Dict[str, Any] = {
        "id": nbt_str(te_id),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
        "Items": nbt_list(TAG_COMPOUND, items_list),
    }
    if te_id == "minecraft:crafter" or _is_crafter_block(blk):
        disabled = _extract_disabled_slots(inv, blk)
        if disabled:
            te["disabled_slots"] = nbt_int_array(disabled)
    elif te_id == "minecraft:brewing_stand" or _is_brewing_stand_block(blk):
        props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        brew_t = blk.get("brew_time", props.get("brew_time", 0))
        fuel_v = blk.get("fuel", props.get("fuel", 0))
        te["BrewTime"] = nbt_short(int(brew_t or 0))
        te["Fuel"] = nbt_byte(int(fuel_v or 0))
    elif te_id == "minecraft:chiseled_bookshelf" or _is_chiseled_bookshelf_block(blk):
        props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        last_s = blk.get("last_interacted_slot", props.get("last_interacted_slot", -1))
        te["last_interacted_slot"] = nbt_int(int(last_s if last_s is not None else -1))
    return te


def _collect_block_entities_nbt(
    circuit: Dict[str, Any],
    pos_map: Dict[Tuple[int, int, int], Dict[str, Any]],
    min_x: int,
    min_y: int,
    min_z: int,
) -> List[Tuple[Tuple[int, int, int], Dict[str, Any]]]:
    """Collect all BlockEntity NBT compounds (inventories, Lectern, Crafter, Brewing Stand, Sign, Jukebox, Decorated Pot, Beehive, Chiseled Bookshelf, shorthand items)."""
    inv_by_rel: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for inv in circuit.get("inventories", []) or []:
        ip = inv.get("pos")
        if ip and len(ip) >= 3:
            rel = (int(ip[0]) - min_x, int(ip[1]) - min_y, int(ip[2]) - min_z)
            inv_by_rel[rel] = inv

    all_rel_coords = sorted(set(inv_by_rel.keys()) | set(pos_map.keys()), key=lambda p: (p[1], p[2], p[0]))
    collected: List[Tuple[Tuple[int, int, int], Dict[str, Any]]] = []
    for rel in all_rel_coords:
        rx, ry, rz = rel
        blk = pos_map.get(rel, {})
        inv = inv_by_rel.get(rel)

        # 1. Lectern with signal > 0 always exports a 15-page Book + Page = signal - 1
        if _is_lectern_block(blk):
            sig = int(blk.get("signal", 0))
            if sig > 0:
                collected.append((rel, _build_lectern_tile_entity_nbt(sig, rx, ry, rz)))
            continue

        # 2. Signs & Hanging Signs with text
        if _is_sign_block(blk):
            if blk.get("sign_text") is not None:
                collected.append((rel, _build_sign_tile_entity_nbt(blk, rx, ry, rz)))
            continue

        # 3. Jukebox with RecordItem
        if _is_jukebox_block(blk):
            props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
            if blk.get("record_item") or props.get("record") or (inv is not None and inv.get("slots")):
                collected.append((rel, _build_jukebox_tile_entity_nbt(inv, blk, rx, ry, rz)))
            continue

        # 4. Decorated Pot with item or sherds
        if _is_decorated_pot_block(blk):
            if blk.get("sherds") or blk.get("item") or (inv is not None and inv.get("slots")):
                collected.append((rel, _build_decorated_pot_tile_entity_nbt(inv, blk, rx, ry, rz)))
            continue

        # 5. Beehive / Bee Nest with bees
        if _is_beehive_block(blk):
            if blk.get("bees") is not None:
                collected.append((rel, _build_beehive_tile_entity_nbt(blk, rx, ry, rz)))
            continue

        # 6. Brewing Stand (Items / BrewTime / Fuel)
        if _is_brewing_stand_block(blk):
            props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
            has_meta = (
                blk.get("brew_time") is not None
                or blk.get("fuel") is not None
                or props.get("brew_time") is not None
                or props.get("fuel") is not None
            )
            eff_inv = inv
            if eff_inv is None or not (eff_inv.get("slots")):
                synth = _synthesize_shorthand_inventory(blk)
                if synth is not None:
                    eff_inv = {**(eff_inv or {}), **synth}
            if (eff_inv is not None and eff_inv.get("slots")) or has_meta:
                collected.append((rel, _build_tile_entity_nbt(eff_inv, blk, rx, ry, rz)))
            continue

        # 7. Chiseled Bookshelf (Items / last_interacted_slot)
        if _is_chiseled_bookshelf_block(blk):
            props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
            has_last = blk.get("last_interacted_slot") is not None or props.get("last_interacted_slot") is not None
            if (inv is not None and inv.get("slots")) or has_last:
                collected.append((rel, _build_tile_entity_nbt(inv, blk, rx, ry, rz)))
            continue

        # 8. Crafter with explicit inventory, disabled_slots, or shorthand items
        if _is_crafter_block(blk):
            disabled = _extract_disabled_slots(inv, blk)
            eff_inv = inv
            if eff_inv is None or not (eff_inv.get("slots")):
                synth = _synthesize_shorthand_inventory(blk)
                if synth is not None:
                    eff_inv = {**(eff_inv or {}), **synth}
            if (eff_inv is not None and eff_inv.get("slots")) or disabled:
                collected.append((rel, _build_tile_entity_nbt(eff_inv, blk, rx, ry, rz)))
            continue

        # 9. Explicit inventory entry
        if inv is not None:
            eff_inv = inv
            if not (eff_inv.get("slots")):
                synth = _synthesize_shorthand_inventory(blk)
                if synth is not None:
                    eff_inv = {**eff_inv, **synth}
            if eff_inv.get("slots"):
                collected.append((rel, _build_tile_entity_nbt(eff_inv, blk, rx, ry, rz)))
            continue

        # 10. Shorthand `blk["items"] = N > 0` without explicit inventory entry
        synth = _synthesize_shorthand_inventory(blk)
        if synth is not None:
            collected.append((rel, _build_tile_entity_nbt(synth, blk, rx, ry, rz)))

    return collected


def _extract_inventory_from_nbt(te: Dict[str, Any], blk: Dict[str, Any]) -> Optional[Dict[str, Any]]:
    """Extract RSEngineMC inventory dict & BlockEntity metadata (Lectern, Sign, Jukebox, Decorated Pot, Beehive, Brewing Stand, Chiseled Bookshelf, Crafter, nested Shulker Box contents)."""
    # 1. Lectern page -> comparator signal (1..15)
    if _is_lectern_block(blk):
        page = int(te.get("Page", 0))
        book = te.get("Book")
        if isinstance(book, dict):
            # Support both 1.20.5+ components written_book_content and legacy tag.pages
            pages_list = None
            comps = book.get("components")
            if isinstance(comps, dict):
                wbc = comps.get("minecraft:written_book_content")
                if isinstance(wbc, dict) and isinstance(wbc.get("pages"), list):
                    pages_list = wbc["pages"]
            if pages_list is None and isinstance(book.get("tag"), dict) and isinstance(book["tag"].get("pages"), list):
                pages_list = book["tag"]["pages"]
            if pages_list is not None and len(pages_list) > 1:
                sig = int(math.floor((page / float(len(pages_list) - 1)) * 14.0)) + 1
                blk["signal"] = max(1, min(15, sig))
            elif pages_list is not None and len(pages_list) == 1:
                blk["signal"] = 15
            else:
                blk["signal"] = max(1, min(15, page + 1))
            if isinstance(blk.get("props"), dict):
                blk["props"]["has_book"] = "true"
        else:
            blk["signal"] = 0
        return None

    # 2. Signs & Hanging Signs (1.20+ front_text/back_text AND legacy Text1..4)
    if _is_sign_block(blk):
        front_lines = ["", "", "", ""]
        back_lines = ["", "", "", ""]
        sign_out: Dict[str, Any] = {}
        ft = te.get("front_text")
        if isinstance(ft, dict) and isinstance(ft.get("messages"), list):
            front_lines = [_decode_text_component(m) for m in ft["messages"][:4]]
            while len(front_lines) < 4:
                front_lines.append("")
            if ft.get("color") and str(ft["color"]) != "black":
                sign_out["front_color"] = str(ft["color"])
            if ft.get("has_glowing_text"):
                sign_out["front_glow"] = True
        elif any(k in te for k in ("Text1", "Text2", "Text3", "Text4")):
            front_lines = [_decode_text_component(te.get(f"Text{i}", "")) for i in range(1, 5)]

        bt_nbt = te.get("back_text")
        if isinstance(bt_nbt, dict) and isinstance(bt_nbt.get("messages"), list):
            back_lines = [_decode_text_component(m) for m in bt_nbt["messages"][:4]]
            while len(back_lines) < 4:
                back_lines.append("")
            if bt_nbt.get("color") and str(bt_nbt["color"]) != "black":
                sign_out["back_color"] = str(bt_nbt["color"])
            if bt_nbt.get("has_glowing_text"):
                sign_out["back_glow"] = True

        sign_out["front"] = front_lines
        if any(line != "" for line in back_lines):
            sign_out["back"] = back_lines
        if te.get("is_waxed"):
            sign_out["waxed"] = True
        blk["sign_text"] = sign_out
        return None

    # 3. Jukebox (RecordItem + ticks_since_song_started)
    if _is_jukebox_block(blk):
        rec_raw = te.get("RecordItem")
        if isinstance(rec_raw, dict):
            parsed_rec = _parse_item_stack_nbt(rec_raw, include_slot=False)
            if parsed_rec is not None:
                blk["record_item"] = parsed_rec
                props = blk.setdefault("props", {})
                props["has_record"] = "true"
                props["record"] = parsed_rec["item"]
        if "ticks_since_song_started" in te:
            blk["ticks_since_song_started"] = int(te["ticks_since_song_started"])
        return None

    # 4. Decorated Pot (item + sherds)
    if _is_decorated_pot_block(blk):
        if isinstance(te.get("sherds"), list):
            blk["sherds"] = [_strip_ns(str(s)) for s in te["sherds"]]
        raw_item = te.get("item")
        if isinstance(raw_item, dict):
            parsed_it = _parse_item_stack_nbt(raw_item, include_slot=False)
            if parsed_it is not None:
                parsed_it["slot"] = 0
                blk["items"] = parsed_it["count"]
                props = blk.setdefault("props", {})
                props["count"] = str(parsed_it["count"])
                props["max_stack"] = str(parsed_it["max_stack"])
                return {"size": 1, "is_shulker": False, "slots": [parsed_it]}
        return None

    # 5. Beehive / Bee Nest (1.20.5+ bees or legacy Bees + honey_level)
    if _is_beehive_block(blk):
        raw_bees = te.get("bees") if isinstance(te.get("bees"), list) else te.get("Bees")
        if isinstance(raw_bees, list):
            norm_bees: List[Dict[str, Any]] = []
            for be_item in raw_bees:
                if not isinstance(be_item, dict):
                    continue
                ed = be_item.get("entity_data") if isinstance(be_item.get("entity_data"), dict) else be_item.get("EntityData")
                norm_ed: Dict[str, Any] = {}
                if isinstance(ed, dict):
                    norm_ed["id"] = str(ed.get("id") or "minecraft:bee")
                    if "HasNectar" in ed:
                        norm_ed["HasNectar"] = bool(ed["HasNectar"])
                else:
                    norm_ed["id"] = "minecraft:bee"
                norm_bees.append(
                    {
                        "entity_data": norm_ed,
                        "min_ticks_in_hive": int(be_item.get("min_ticks_in_hive", be_item.get("MinOccupationTicks", 600))),
                        "ticks_in_hive": int(be_item.get("ticks_in_hive", be_item.get("TicksInHive", 0))),
                    }
                )
            blk["bees"] = norm_bees
        if isinstance(blk.get("props"), dict) and "honey_level" in blk["props"]:
            try:
                blk["honey_level"] = int(blk["props"]["honey_level"])
            except ValueError:
                pass
        return None

    # 6. Brewing Stand metadata (BrewTime + Fuel)
    is_brewing = _is_brewing_stand_block(blk)
    if is_brewing:
        if "BrewTime" in te:
            blk["brew_time"] = int(te["BrewTime"])
        if "Fuel" in te:
            blk["fuel"] = int(te["Fuel"])

    # 7. Chiseled Bookshelf metadata (last_interacted_slot)
    is_bookshelf = _is_chiseled_bookshelf_block(blk)
    if is_bookshelf and "last_interacted_slot" in te:
        blk["last_interacted_slot"] = int(te["last_interacted_slot"])

    # 8. Crafter disabled_slots (IntArray 0..8 -> blk["locked_slots"] + inventory bitmask)
    is_crafter = _is_crafter_block(blk)
    disabled_slots: List[int] = []
    locked_mask = 0
    if is_crafter and "disabled_slots" in te:
        disabled_slots = _parse_disabled_slots_value(te.get("disabled_slots"))
        if disabled_slots:
            blk["locked_slots"] = list(disabled_slots)
            locked_mask = sum(1 << s for s in disabled_slots)

    items_nbt = te.get("Items")
    n_slots = _default_slots_for_block(blk)
    slots: List[Dict[str, Any]] = []
    total_items = 0
    if isinstance(items_nbt, list):
        for it in items_nbt:
            if not isinstance(it, dict):
                continue
            slot = int(it.get("Slot", 0))
            if 0 <= slot < n_slots:
                parsed = _parse_item_stack_nbt(it, include_slot=False)
                if parsed is not None:
                    parsed["slot"] = slot
                    slots.append(parsed)
                    total_items += int(parsed["count"])

    # Auto-sync Brewing Stand has_bottle_0..2 & Chiseled Bookshelf slot_0..5_occupied from parsed Items!
    if is_brewing and isinstance(items_nbt, list):
        occ_b = {int(s["slot"]) for s in slots if int(s.get("count", 0)) > 0}
        props_b = blk.setdefault("props", {})
        for i in range(3):
            props_b[f"has_bottle_{i}"] = "true" if i in occ_b else "false"
    elif is_bookshelf and isinstance(items_nbt, list):
        occ_s = {int(s["slot"]) for s in slots if int(s.get("count", 0)) > 0}
        props_s = blk.setdefault("props", {})
        for i in range(6):
            props_s[f"slot_{i}_occupied"] = "true" if i in occ_s else "false"

    if total_items == 0 and locked_mask == 0:
        return None
    if total_items > 0:
        btype = str(blk.get("type") or "")
        if btype in ("hopper", "dropper", "dispenser", "container", "brewing_stand", "chiseled_bookshelf"):
            blk["items"] = total_items
    ck = str(blk.get("kind") or "") if blk.get("type") == "container" else str(blk.get("type") or "")
    is_shulker = ck == "shulker_box" or ck.endswith("_shulker_box")
    inv_out: Dict[str, Any] = {"size": n_slots, "is_shulker": is_shulker, "slots": slots}
    if locked_mask > 0:
        inv_out["locked_slots"] = locked_mask
    return inv_out


def _auto_detect_ports(blocks: List[Dict[str, Any]]) -> Tuple[List[Dict[str, Any]], List[Dict[str, Any]]]:
    """Auto-infer input/output ports for imported schematics that don't carry port metadata."""
    inputs: List[Dict[str, Any]] = []
    outputs: List[Dict[str, Any]] = []
    in_idx = 0
    out_idx = 0
    for b in sorted(blocks, key=lambda x: (x["pos"][0], x["pos"][1], x["pos"][2])):
        t = b.get("type", "")
        if t in ("lever", "button"):
            name = chr(ord("A") + in_idx) if in_idx < 26 else f"IN{in_idx}"
            inputs.append({"name": name, "pos": list(b["pos"]), "kind": "digital"})
            in_idx += 1
        elif t in ("lamp", "copper_bulb"):
            name = "Y" if out_idx == 0 else f"Y{out_idx}"
            outputs.append({"name": name, "pos": list(b["pos"]), "kind": "digital"})
            out_idx += 1
    return inputs, outputs


# --- Litematica (.litematic) Reader & Writer ---
def _unpack_litematica_states(longs: List[int], total_blocks: int, bits: int) -> List[int]:
    """Unpack Litematica tightly-packed variable-bit LongArray into palette indices."""
    mask = (1 << bits) - 1
    u64 = [v & 0xFFFFFFFFFFFFFFFF for v in longs]
    out: List[int] = []
    n_longs = len(u64)
    for idx in range(total_blocks):
        start_bit = idx * bits
        start_long = start_bit >> 6
        bit_off = start_bit & 63
        if start_long >= n_longs:
            out.append(0)
            continue
        val = (u64[start_long] >> bit_off) & mask
        if bit_off + bits > 64 and (start_long + 1) < n_longs:
            high_bits = u64[start_long + 1] << (64 - bit_off)
            val = (val | high_bits) & mask
        out.append(int(val))
    return out


def _pack_litematica_states(indices: List[int], bits: int) -> List[int]:
    """Pack palette indices into Litematica tightly-packed 64-bit signed LongArray."""
    total_bits = len(indices) * bits
    n_longs = max(1, (total_bits + 63) // 64)
    u64 = [0] * n_longs
    mask = (1 << bits) - 1
    for idx, val in enumerate(indices):
        v = val & mask
        start_bit = idx * bits
        start_long = start_bit >> 6
        bit_off = start_bit & 63
        u64[start_long] |= (v << bit_off) & 0xFFFFFFFFFFFFFFFF
        if bit_off + bits > 64:
            u64[start_long + 1] |= v >> (64 - bit_off)
    # Convert unsigned 64-bit ints to signed 64-bit ints for TAG_LONG_ARRAY
    return [v - (1 << 64) if v >= (1 << 63) else v for v in u64]


def load_litematic(path: str | Path) -> Dict[str, Any]:
    """Load any Litematica `.litematic` file into an RSEngineMC circuit dictionary."""
    p = Path(path)
    _, root = read_nbt_bytes(p.read_bytes())
    meta = root.get("Metadata", {}) if isinstance(root.get("Metadata"), dict) else {}
    name = str(meta.get("Name") or p.stem)
    regions = root.get("Regions", {})
    if not isinstance(regions, dict) or not regions:
        raise ValueError(f"No Regions found in Litematica file: {p}")

    block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    inventories: List[Dict[str, Any]] = []
    waterlogged_set: set = set()
    entities: List[Dict[str, Any]] = []

    for _reg_name, reg in regions.items():
        if not isinstance(reg, dict):
            continue
        pos_nbt = reg.get("Position", {"x": 0, "y": 0, "z": 0})
        size_nbt = reg.get("Size", {"x": 0, "y": 0, "z": 0})
        px, py, pz = int(pos_nbt.get("x", 0)), int(pos_nbt.get("y", 0)), int(pos_nbt.get("z", 0))
        sx, sy, sz = int(size_nbt.get("x", 0)), int(size_nbt.get("y", 0)), int(size_nbt.get("z", 0))
        ax, ay, az = abs(sx), abs(sy), abs(sz)
        if ax == 0 or ay == 0 or az == 0:
            continue
        # Handle Litematica negative region sizes cleanly
        ox = px + (sx + 1 if sx < 0 else 0)
        oy = py + (sy + 1 if sy < 0 else 0)
        oz = pz + (sz + 1 if sz < 0 else 0)

        palette = reg.get("BlockStatePalette", [])
        if not palette:
            continue
        bits = max(2, (len(palette) - 1).bit_length())
        total = ax * ay * az
        longs = reg.get("BlockStates", [])
        indices = _unpack_litematica_states(longs, total, bits)

        # Pre-convert palette entries
        conv_palette: List[Optional[Dict[str, Any]]] = []
        for entry in palette:
            if not isinstance(entry, dict):
                conv_palette.append(None)
                continue
            bname = str(entry.get("Name", "minecraft:air"))
            bprops = {str(k): str(v) for k, v in (entry.get("Properties") or {}).items()}
            conv_palette.append(from_minecraft_blockstate(bname, bprops))

        idx = 0
        for y in range(ay):
            for z in range(az):
                for x in range(ax):
                    pid = indices[idx]
                    idx += 1
                    if 0 <= pid < len(conv_palette):
                        tpl = conv_palette[pid]
                        if tpl is not None:
                            wx, wy, wz = ox + x, oy + y, oz + z
                            blk = dict(tpl)
                            if isinstance(blk.get("props"), dict):
                                blk["props"] = dict(blk["props"])
                            blk["pos"] = [wx, wy, wz]
                            block_map[(wx, wy, wz)] = blk
                            if blk.get("waterlogged") is True:
                                waterlogged_set.add((wx, wy, wz))

        # Parse TileEntities (inventories, lectern pages, etc.)
        for te in reg.get("TileEntities", []) or []:
            if not isinstance(te, dict):
                continue
            tx = ox + int(te.get("x", 0))
            ty = oy + int(te.get("y", 0))
            tz = oz + int(te.get("z", 0))
            blk = block_map.get((tx, ty, tz))
            if blk is not None:
                inv = _extract_inventory_from_nbt(te, blk)
                if inv is not None:
                    inventories.append({"pos": [tx, ty, tz], **inv})

        # Parse Entities (minecarts, items, item_frames, armor_stands, mobs, etc.)
        for ent_nbt in reg.get("Entities", []) or []:
            parsed_ent = _parse_entity_nbt(ent_nbt, origin_offset=(float(ox), float(oy), float(oz)))
            if parsed_ent is not None:
                entities.append(parsed_ent)

    # Normalize coordinates so min=(0, 0, 0)
    if block_map:
        min_x = min(k[0] for k in block_map)
        min_y = min(k[1] for k in block_map)
        min_z = min(k[2] for k in block_map)
    else:
        min_x = min_y = min_z = 0

    blocks: List[Dict[str, Any]] = []
    for (x, y, z), blk in sorted(block_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
        b = dict(blk)
        b["pos"] = [x - min_x, y - min_y, z - min_z]
        blocks.append(b)
    norm_invs = []
    for inv in inventories:
        ix, iy, iz = inv["pos"]
        norm_invs.append({**inv, "pos": [ix - min_x, iy - min_y, iz - min_z]})
    norm_wl = sorted([x - min_x, y - min_y, z - min_z] for (x, y, z) in waterlogged_set)
    norm_ents: List[Dict[str, Any]] = []
    for ent in entities:
        ep = ent["pos"]
        e_copy = dict(ent)
        e_copy["pos"] = [ep[0] - min_x, ep[1] - min_y, ep[2] - min_z]
        norm_ents.append(e_copy)

    inputs, outputs = _auto_detect_ports(blocks)
    out: Dict[str, Any] = {
        "name": name,
        "blocks": blocks,
        "inputs": inputs,
        "outputs": outputs,
    }
    if norm_invs:
        out["inventories"] = norm_invs
    if norm_wl:
        out["waterlogged"] = norm_wl
    if norm_ents:
        out["entities"] = norm_ents
    return out


def export_litematic(circuit: Dict[str, Any], out_path: str | Path) -> Path:
    """Export an RSEngineMC circuit to a valid Litematica `.litematic` file (Minecraft Java 1.21.4)."""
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

    sx = max_x - min_x + 1
    sy = max_y - min_y + 1
    sz = max_z - min_z + 1

    pos_map = {(b["pos"][0] - min_x, b["pos"][1] - min_y, b["pos"][2] - min_z): b for b in blocks}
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

    palette_index: Dict[str, int] = {"minecraft:air": 0}
    palette_entries: List[Dict[str, Any]] = [{"Name": nbt_str("minecraft:air")}]
    indices: List[int] = []
    total_non_air = 0

    for y in range(sy):
        for z in range(sz):
            for x in range(sx):
                blk = pos_map.get((x, y, z))
                if blk:
                    eff_blk = _sync_blockstate_for_export(blk, inv_by_rel.get((x, y, z)))
                    state_str = to_minecraft_blockstate(eff_blk, waterlogged=((x, y, z) in wl_rel))
                else:
                    state_str = "minecraft:air"
                if state_str != "minecraft:air":
                    total_non_air += 1
                pid = palette_index.get(state_str)
                if pid is None:
                    pid = len(palette_entries)
                    palette_index[state_str] = pid
                    bname, bprops = parse_blockstate_string(state_str)
                    entry: Dict[str, Any] = {"Name": nbt_str(bname)}
                    if bprops:
                        entry["Properties"] = {k: nbt_str(v) for k, v in sorted(bprops.items())}
                    palette_entries.append(entry)
                indices.append(pid)

    bits = max(2, (len(palette_entries) - 1).bit_length())
    packed_longs = _pack_litematica_states(indices, bits)

    # Convert RSEngineMC inventories, Lectern Books/Pages, Crafter disabled_slots & shorthand items to TileEntities
    tile_entities: List[Dict[str, Any]] = [
        te_comp for _, te_comp in _collect_block_entities_nbt(circuit, pos_map, min_x, min_y, min_z)
    ]

    # Convert RSEngineMC entities to Litematica Entities NBT
    nbt_entities: List[Dict[str, Any]] = [
        _serialize_entity_nbt(ent, offset=(float(min_x), float(min_y), float(min_z)))
        for ent in (circuit.get("entities") or [])
        if isinstance(ent, dict)
    ]

    now_ms = int(time.time() * 1000)
    cname = str(circuit.get("name", "rsenginemc_circuit"))
    root: Dict[str, Any] = {
        "MinecraftDataVersion": nbt_int(4189),  # Minecraft Java 1.21.4
        "Version": nbt_int(7),
        "SubVersion": nbt_int(1),
        "Metadata": {
            "Author": nbt_str("RSEngineMC"),
            "Description": nbt_str("Exported by RSEngineMC"),
            "EnclosingSize": {"x": nbt_int(sx), "y": nbt_int(sy), "z": nbt_int(sz)},
            "Name": nbt_str(cname),
            "RegionCount": nbt_int(1),
            "TimeCreated": nbt_long(now_ms),
            "TimeModified": nbt_long(now_ms),
            "TotalBlocks": nbt_int(total_non_air),
            "TotalVolume": nbt_int(sx * sy * sz),
        },
        "Regions": {
            cname: {
                "Position": {"x": nbt_int(0), "y": nbt_int(0), "z": nbt_int(0)},
                "Size": {"x": nbt_int(sx), "y": nbt_int(sy), "z": nbt_int(sz)},
                "BlockStatePalette": nbt_list(TAG_COMPOUND, palette_entries),
                "BlockStates": nbt_long_array(packed_longs),
                "TileEntities": nbt_list(TAG_COMPOUND, tile_entities),
                "Entities": nbt_list(TAG_COMPOUND, nbt_entities),
                "PendingBlockTicks": nbt_list(TAG_COMPOUND, []),
                "PendingFluidTicks": nbt_list(TAG_COMPOUND, []),
            }
        },
    }

    path = Path(out_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(write_nbt_bytes("", root, compress=True))
    return path


save_litematic = export_litematic


# --- Sponge Schematic v2 & v3 (.schem) Reader ---
def _decode_varints(data: bytes, expected: int) -> List[int]:
    out: List[int] = []
    i = 0
    n = len(data)
    while i < n and len(out) < expected:
        val = 0
        shift = 0
        while i < n:
            b = data[i]
            i += 1
            val |= (b & 0x7F) << shift
            if not (b & 0x80):
                break
            shift += 7
        out.append(val)
    return out


def load_schem(path: str | Path) -> Dict[str, Any]:
    """Load a Sponge Schematic v2 or v3 `.schem` file into an RSEngineMC circuit."""
    p = Path(path)
    _, root = read_nbt_bytes(p.read_bytes())
    # Sponge v3 nests under "Schematic" sometimes
    if "Schematic" in root and isinstance(root["Schematic"], dict):
        root = root["Schematic"]

    width = int(root.get("Width", 0))
    height = int(root.get("Height", 0))
    length = int(root.get("Length", 0))
    if width <= 0 or height <= 0 or length <= 0:
        raise ValueError(f"Invalid schematic dimensions ({width}x{height}x{length}) in {p}")

    # Support both v2 (root Palette/BlockData) and v3 (Blocks.Palette/Blocks.Data)
    if "Blocks" in root and isinstance(root["Blocks"], dict):
        bsec = root["Blocks"]
        palette_dict = bsec.get("Palette", {})
        block_data = bytes(bsec.get("Data", b""))
        block_entities = bsec.get("BlockEntities", [])
    else:
        palette_dict = root.get("Palette", {})
        block_data = bytes(root.get("BlockData", b""))
        block_entities = root.get("BlockEntities", root.get("TileEntities", []))

    inv_palette: Dict[int, Optional[Dict[str, Any]]] = {}
    for state_str, pid in palette_dict.items():
        bname, bprops = parse_blockstate_string(str(state_str))
        inv_palette[int(pid)] = from_minecraft_blockstate(bname, bprops)

    total = width * height * length
    ids = _decode_varints(block_data, total)
    block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    waterlogged_set: set = set()
    idx = 0
    for y in range(height):
        for z in range(length):
            for x in range(width):
                if idx < len(ids):
                    tpl = inv_palette.get(ids[idx])
                    if tpl is not None:
                        blk = dict(tpl)
                        if isinstance(blk.get("props"), dict):
                            blk["props"] = dict(blk["props"])
                        blk["pos"] = [x, y, z]
                        block_map[(x, y, z)] = blk
                        if blk.get("waterlogged") is True:
                            waterlogged_set.add((x, y, z))
                idx += 1

    inventories: List[Dict[str, Any]] = []
    for be in block_entities or []:
        if not isinstance(be, dict):
            continue
        pos = be.get("Pos")
        if isinstance(pos, list) and len(pos) == 3:
            bx, by, bz = int(pos[0]), int(pos[1]), int(pos[2])
        else:
            bx, by, bz = int(be.get("x", 0)), int(be.get("y", 0)), int(be.get("z", 0))
        data_nbt = be.get("Data", be) if isinstance(be.get("Data"), dict) else be
        blk = block_map.get((bx, by, bz))
        if blk is not None:
            inv = _extract_inventory_from_nbt(data_nbt, blk)
            if inv is not None:
                inventories.append({"pos": [bx, by, bz], **inv})

    # Parse Entities cleanly (supports both Sponge v2 root Entities and v3 Schematic.Entities with Data compound)
    # Normalize Sponge v2/v3 root `Offset` if entity coordinates are offset-relative/world-relative outside [0..W, 0..H, 0..L]!
    raw_offset = root.get("Offset")
    if isinstance(raw_offset, (list, tuple)) and len(raw_offset) >= 3:
        off_x, off_y, off_z = float(raw_offset[0]), float(raw_offset[1]), float(raw_offset[2])
    else:
        off_x = off_y = off_z = 0.0
    has_nonzero_offset = (off_x != 0.0 or off_y != 0.0 or off_z != 0.0)

    def _in_schem_bounds(px: float, py: float, pz: float) -> bool:
        return (-1.0 <= px <= float(width) + 1.0) and (-1.0 <= py <= float(height) + 1.0) and (-1.0 <= pz <= float(length) + 1.0)

    entities: List[Dict[str, Any]] = []
    for raw_ent in root.get("Entities", []) or []:
        if not isinstance(raw_ent, dict):
            continue
        if isinstance(raw_ent.get("Data"), dict):
            ent_nbt = dict(raw_ent["Data"])
        else:
            ent_nbt = dict(raw_ent)
        if "id" not in ent_nbt and "Id" in raw_ent:
            ent_nbt["id"] = raw_ent["Id"]
        if "id" not in ent_nbt and "Id" in ent_nbt:
            ent_nbt["id"] = ent_nbt["Id"]
        if "Pos" not in ent_nbt and "Pos" in raw_ent:
            ent_nbt["Pos"] = raw_ent["Pos"]
        ent_origin = (0.0, 0.0, 0.0)
        if has_nonzero_offset and isinstance(ent_nbt.get("Pos"), (list, tuple)) and len(ent_nbt["Pos"]) >= 3:
            epx, epy, epz = float(ent_nbt["Pos"][0]), float(ent_nbt["Pos"][1]), float(ent_nbt["Pos"][2])
            if not _in_schem_bounds(epx, epy, epz) and _in_schem_bounds(epx - off_x, epy - off_y, epz - off_z):
                ent_origin = (-off_x, -off_y, -off_z)
        parsed_ent = _parse_entity_nbt(ent_nbt, origin_offset=ent_origin)
        if parsed_ent is not None:
            entities.append(parsed_ent)

    meta = root.get("Metadata", {}) if isinstance(root.get("Metadata"), dict) else {}
    name = str(meta.get("Name") or p.stem)
    blocks = [blk for _, blk in sorted(block_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0]))]
    inputs, outputs = _auto_detect_ports(blocks)
    out: Dict[str, Any] = {"name": name, "blocks": blocks, "inputs": inputs, "outputs": outputs}
    if inventories:
        out["inventories"] = inventories
    if waterlogged_set:
        out["waterlogged"] = sorted([x, y, z] for (x, y, z) in waterlogged_set)
    if entities:
        out["entities"] = entities
    return out


# --- Vanilla Minecraft Structure (.nbt) Reader & Writer ---
def load_structure_nbt(path: str | Path) -> Dict[str, Any]:
    """Load a vanilla Minecraft Structure `.nbt` file into an RSEngineMC circuit."""
    p = Path(path)
    _, root = read_nbt_bytes(p.read_bytes())
    palette = root.get("palette", [])
    raw_blocks = root.get("blocks", [])
    conv_palette: List[Optional[Dict[str, Any]]] = []
    for entry in palette:
        if not isinstance(entry, dict):
            conv_palette.append(None)
            continue
        bname = str(entry.get("Name", "minecraft:air"))
        bprops = {str(k): str(v) for k, v in (entry.get("Properties") or {}).items()}
        conv_palette.append(from_minecraft_blockstate(bname, bprops))

    blocks: List[Dict[str, Any]] = []
    inventories: List[Dict[str, Any]] = []
    waterlogged_set: set = set()
    for b in raw_blocks:
        if not isinstance(b, dict):
            continue
        pos = b.get("pos", [0, 0, 0])
        st = int(b.get("state", 0))
        if 0 <= st < len(conv_palette) and conv_palette[st] is not None:
            blk = dict(conv_palette[st])  # type: ignore[arg-type]
            if isinstance(blk.get("props"), dict):
                blk["props"] = dict(blk["props"])
            bx, by, bz = int(pos[0]), int(pos[1]), int(pos[2])
            blk["pos"] = [bx, by, bz]
            blocks.append(blk)
            if blk.get("waterlogged") is True:
                waterlogged_set.add((bx, by, bz))
            if isinstance(b.get("nbt"), dict):
                inv = _extract_inventory_from_nbt(b["nbt"], blk)
                if inv is not None:
                    inventories.append({"pos": list(blk["pos"]), **inv})

    entities: List[Dict[str, Any]] = []
    for raw_ent in root.get("entities", []) or []:
        if not isinstance(raw_ent, dict):
            continue
        nbt_body = dict(raw_ent.get("nbt") or {}) if isinstance(raw_ent.get("nbt"), dict) else dict(raw_ent)
        if "Pos" not in nbt_body and isinstance(raw_ent.get("pos"), list) and len(raw_ent["pos"]) >= 3:
            nbt_body["Pos"] = list(raw_ent["pos"])
        parsed_ent = _parse_entity_nbt(nbt_body)
        if parsed_ent is not None:
            entities.append(parsed_ent)

    inputs, outputs = _auto_detect_ports(blocks)
    out: Dict[str, Any] = {"name": p.stem, "blocks": blocks, "inputs": inputs, "outputs": outputs}
    if inventories:
        out["inventories"] = inventories
    if waterlogged_set:
        out["waterlogged"] = sorted([x, y, z] for (x, y, z) in waterlogged_set)
    if entities:
        out["entities"] = entities
    return out


def save_structure_nbt(circuit: Dict[str, Any], out_path: str | Path) -> Path:
    """Export an RSEngineMC circuit to a vanilla Minecraft Java 1.21.4 Structure `.nbt` file."""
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

    sx = max_x - min_x + 1
    sy = max_y - min_y + 1
    sz = max_z - min_z + 1

    wl_set = {
        (int(p[0]), int(p[1]), int(p[2]))
        for p in (circuit.get("waterlogged") or [])
        if p and len(p) >= 3
    }
    pos_map = {
        (int(b["pos"][0]) - min_x, int(b["pos"][1]) - min_y, int(b["pos"][2]) - min_z): b
        for b in blocks
    }
    inv_by_rel: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for inv in circuit.get("inventories", []) or []:
        ip = inv.get("pos")
        if ip and len(ip) >= 3:
            inv_by_rel[(int(ip[0]) - min_x, int(ip[1]) - min_y, int(ip[2]) - min_z)] = inv
    te_by_rel: Dict[Tuple[int, int, int], Dict[str, Any]] = {
        rel: te_comp for rel, te_comp in _collect_block_entities_nbt(circuit, pos_map, min_x, min_y, min_z)
    }

    palette_index: Dict[str, int] = {}
    palette_entries: List[Dict[str, Any]] = []
    nbt_blocks: List[Dict[str, Any]] = []

    for blk in sorted(blocks, key=lambda b: (int(b["pos"][1]), int(b["pos"][2]), int(b["pos"][0]))):
        bx, by, bz = int(blk["pos"][0]), int(blk["pos"][1]), int(blk["pos"][2])
        rx, ry, rz = bx - min_x, by - min_y, bz - min_z
        eff_blk = _sync_blockstate_for_export(blk, inv_by_rel.get((rx, ry, rz)))
        state_str = to_minecraft_blockstate(eff_blk, waterlogged=((bx, by, bz) in wl_set))
        if state_str == "minecraft:air":
            continue
        pid = palette_index.get(state_str)
        if pid is None:
            pid = len(palette_entries)
            palette_index[state_str] = pid
            bname, bprops = parse_blockstate_string(state_str)
            p_entry: Dict[str, Any] = {"Name": nbt_str(bname)}
            if bprops:
                p_entry["Properties"] = {k: nbt_str(v) for k, v in sorted(bprops.items())}
            palette_entries.append(p_entry)
        b_entry: Dict[str, Any] = {
            "pos": nbt_list(TAG_INT, [nbt_int(rx), nbt_int(ry), nbt_int(rz)]),
            "state": nbt_int(pid),
        }
        te_comp = te_by_rel.get((rx, ry, rz))
        if te_comp is not None:
            b_entry["nbt"] = te_comp
        nbt_blocks.append(b_entry)

    nbt_entities: List[Dict[str, Any]] = []
    for ent in circuit.get("entities", []) or []:
        if not isinstance(ent, dict):
            continue
        ent_comp = _serialize_entity_nbt(ent, offset=(float(min_x), float(min_y), float(min_z)))
        pos_raw = ent.get("pos") or [min_x + 0.5, float(min_y), min_z + 0.5]
        ex, ey, ez = float(pos_raw[0]) - min_x, float(pos_raw[1]) - min_y, float(pos_raw[2]) - min_z
        nbt_entities.append(
            {
                "pos": nbt_list(TAG_DOUBLE, [nbt_double(ex), nbt_double(ey), nbt_double(ez)]),
                "blockPos": nbt_list(TAG_INT, [nbt_int(math.floor(ex)), nbt_int(math.floor(ey)), nbt_int(math.floor(ez))]),
                "nbt": ent_comp,
            }
        )

    root: Dict[str, Any] = {
        "DataVersion": nbt_int(4189),  # Minecraft Java 1.21.4
        "size": nbt_list(TAG_INT, [nbt_int(sx), nbt_int(sy), nbt_int(sz)]),
        "palette": nbt_list(TAG_COMPOUND, palette_entries),
        "blocks": nbt_list(TAG_COMPOUND, nbt_blocks),
        "entities": nbt_list(TAG_COMPOUND, nbt_entities),
    }
    path = Path(out_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(write_nbt_bytes("", root, compress=True))
    return path


export_structure_nbt = save_structure_nbt


def inspect_schematic(path: str | Path) -> Dict[str, Any]:
    """Fast header/bounds/palette/TileEntity/Entity summary for `.litematic`, `.schem`, `.nbt`, or `.json` without dumping raw blocks."""
    p = Path(path)
    if not p.exists():
        raise FileNotFoundError(f"Schematic file not found: {p}")
    raw = p.read_bytes()
    file_bytes = len(raw)
    ext = p.suffix.lower()

    # JSON format
    if ext == ".json" or raw.lstrip().startswith(b"{"):
        data = json.loads(raw.decode("utf-8"))
        blocks = data.get("blocks") or []
        palette_counts: Dict[str, int] = {}
        if blocks:
            xs = [int(b["pos"][0]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
            ys = [int(b["pos"][1]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
            zs = [int(b["pos"][2]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
            min_b = [min(xs), min(ys), min(zs)] if xs else [0, 0, 0]
            max_b = [max(xs), max(ys), max(zs)] if xs else [0, 0, 0]
            size = [max_b[0] - min_b[0] + 1, max_b[1] - min_b[1] + 1, max_b[2] - min_b[2] + 1] if xs else [0, 0, 0]
        else:
            min_b, max_b, size = [0, 0, 0], [0, 0, 0], [0, 0, 0]
        for b in blocks:
            bt = str(b.get("_mc_id") or (b.get("kind") if b.get("type") == "container" else b.get("type")) or "unknown")
            palette_counts[bt] = palette_counts.get(bt, 0) + 1
        ent_counts: Dict[str, int] = {}
        for e in data.get("entities") or []:
            if isinstance(e, dict):
                ek = str(e.get("mob") if e.get("type") == "mob" else e.get("type") or "unknown")
                ent_counts[ek] = ent_counts.get(ek, 0) + 1
        return {
            "path": str(p.resolve()),
            "file_bytes": file_bytes,
            "format": "json",
            "name": str(data.get("name") or p.stem),
            "version": data.get("version"),
            "size": size,
            "bounds": {"min": min_b, "max": max_b},
            "volume": size[0] * size[1] * size[2],
            "block_count": len(blocks),
            "palette_size": len(palette_counts),
            "palette": dict(sorted(palette_counts.items(), key=lambda kv: (-kv[1], kv[0]))[:64]),
            "tile_entity_count": len(data.get("inventories") or []),
            "tile_entities": {},
            "entity_count": len(data.get("entities") or []),
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "waterlogged_count": len(data.get("waterlogged") or []),
            "ports": {
                "inputs": [pt.get("name") for pt in (data.get("inputs") or []) if isinstance(pt, dict)],
                "outputs": [pt.get("name") for pt in (data.get("outputs") or []) if isinstance(pt, dict)],
            },
        }

    # Binary NBT formats (.litematic, .schem, .nbt)
    _, root = read_nbt_bytes(raw)

    # 1. Litematica (.litematic)
    if "Regions" in root and isinstance(root["Regions"], dict):
        meta = root.get("Metadata") if isinstance(root.get("Metadata"), dict) else {}
        enc = meta.get("EnclosingSize") if isinstance(meta.get("EnclosingSize"), dict) else {}
        sx, sy, sz = int(enc.get("x", 0)), int(enc.get("y", 0)), int(enc.get("z", 0))
        palette_names: set = set()
        te_counts: Dict[str, int] = {}
        ent_counts = {}
        te_total = 0
        ent_total = 0
        region_summaries: List[Dict[str, Any]] = []
        for rname, reg in root["Regions"].items():
            if not isinstance(reg, dict):
                continue
            rsize = reg.get("Size") if isinstance(reg.get("Size"), dict) else {}
            rsx, rsy, rsz = abs(int(rsize.get("x", 0))), abs(int(rsize.get("y", 0))), abs(int(rsize.get("z", 0)))
            rpal = reg.get("BlockStatePalette") or []
            for entry in rpal:
                if isinstance(entry, dict) and entry.get("Name"):
                    bname = str(entry["Name"])
                    if _strip_ns(bname) not in ("air", "cave_air", "void_air"):
                        palette_names.add(bname)
            rtes = reg.get("TileEntities") or []
            for te in rtes:
                if isinstance(te, dict):
                    te_total += 1
                    tid = str(te.get("id") or te.get("Id") or "unknown")
                    te_counts[tid] = te_counts.get(tid, 0) + 1
            rents = reg.get("Entities") or []
            for ent in rents:
                if isinstance(ent, dict):
                    ent_total += 1
                    eid = str(ent.get("id") or ent.get("Id") or "unknown")
                    ent_counts[eid] = ent_counts.get(eid, 0) + 1
            region_summaries.append(
                {
                    "name": str(rname),
                    "size": [rsx, rsy, rsz],
                    "palette_size": len(rpal),
                    "tile_entities": len(rtes),
                    "entities": len(rents),
                }
            )
            if sx == 0 and sy == 0 and sz == 0:
                sx, sy, sz = rsx, rsy, rsz
        return {
            "path": str(p.resolve()),
            "file_bytes": file_bytes,
            "format": "litematic",
            "name": str(meta.get("Name") or p.stem),
            "author": str(meta.get("Author") or ""),
            "schematic_version": int(root.get("Version", 0)),
            "data_version": int(root.get("MinecraftDataVersion", 0)),
            "size": [sx, sy, sz],
            "bounds": {"min": [0, 0, 0], "max": [max(0, sx - 1), max(0, sy - 1), max(0, sz - 1)]},
            "volume": int(meta.get("TotalVolume", sx * sy * sz)),
            "block_count": int(meta.get("TotalBlocks", 0)),
            "region_count": len(region_summaries),
            "regions": region_summaries,
            "palette_size": len(palette_names),
            "palette": sorted(palette_names)[:64],
            "tile_entity_count": te_total,
            "tile_entities": dict(sorted(te_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "entity_count": ent_total,
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
        }

    # 2. Vanilla Structure (.nbt)
    if "palette" in root and "blocks" in root:
        sz_raw = root.get("size") or [0, 0, 0]
        sx, sy, sz = (int(sz_raw[0]), int(sz_raw[1]), int(sz_raw[2])) if len(sz_raw) >= 3 else (0, 0, 0)
        pal_raw = root.get("palette") or []
        pal_names: List[str] = []
        for pe in pal_raw:
            if isinstance(pe, dict) and pe.get("Name"):
                pal_names.append(str(pe["Name"]))
        raw_blocks = root.get("blocks") or []
        pal_counts: Dict[str, int] = {}
        te_counts = {}
        te_total = 0
        for b in raw_blocks:
            if not isinstance(b, dict):
                continue
            st = int(b.get("state", 0))
            if 0 <= st < len(pal_names):
                bn = pal_names[st]
                if _strip_ns(bn) not in ("air", "cave_air", "void_air"):
                    pal_counts[bn] = pal_counts.get(bn, 0) + 1
            if isinstance(b.get("nbt"), dict):
                te_total += 1
                tid = str(b["nbt"].get("id") or "unknown")
                te_counts[tid] = te_counts.get(tid, 0) + 1
        ent_counts = {}
        raw_ents = root.get("entities") or []
        for e in raw_ents:
            if isinstance(e, dict):
                enbt = e.get("nbt") if isinstance(e.get("nbt"), dict) else e
                eid = str(enbt.get("id") or "unknown")
                ent_counts[eid] = ent_counts.get(eid, 0) + 1
        return {
            "path": str(p.resolve()),
            "file_bytes": file_bytes,
            "format": "structure_nbt",
            "name": p.stem,
            "data_version": int(root.get("DataVersion", 0)),
            "size": [sx, sy, sz],
            "bounds": {"min": [0, 0, 0], "max": [max(0, sx - 1), max(0, sy - 1), max(0, sz - 1)]},
            "volume": sx * sy * sz,
            "block_count": sum(pal_counts.values()),
            "palette_size": len(pal_counts),
            "palette": dict(sorted(pal_counts.items(), key=lambda kv: (-kv[1], kv[0]))[:64]),
            "tile_entity_count": te_total,
            "tile_entities": dict(sorted(te_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "entity_count": len(raw_ents),
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
        }

    # 3. Sponge Schematic v2 / v3 (.schem)
    sroot = root["Schematic"] if ("Schematic" in root and isinstance(root["Schematic"], dict)) else root
    sver = int(sroot.get("Version", 3 if "Blocks" in sroot else 2))
    width = int(sroot.get("Width", 0))
    height = int(sroot.get("Height", 0))
    length = int(sroot.get("Length", 0))
    if "Blocks" in sroot and isinstance(sroot["Blocks"], dict):
        bsec = sroot["Blocks"]
        pal_dict = bsec.get("Palette", {})
        block_data = bytes(bsec.get("Data", b""))
        raw_bes = bsec.get("BlockEntities", [])
    else:
        pal_dict = sroot.get("Palette", {})
        block_data = bytes(sroot.get("BlockData", b""))
        raw_bes = sroot.get("BlockEntities", sroot.get("TileEntities", []))

    air_ids = {
        int(pid)
        for st, pid in pal_dict.items()
        if _strip_ns(parse_blockstate_string(str(st))[0]) in ("air", "cave_air", "void_air")
    }
    total_vol = width * height * length
    non_air_count = 0
    if total_vol > 0 and block_data:
        ids = _decode_varints(block_data, total_vol)
        non_air_count = sum(1 for pid in ids if pid not in air_ids)

    pal_clean = sorted(
        {
            parse_blockstate_string(str(st))[0]
            for st in pal_dict.keys()
            if _strip_ns(parse_blockstate_string(str(st))[0]) not in ("air", "cave_air", "void_air")
        }
    )
    te_counts = {}
    for be in raw_bes or []:
        if isinstance(be, dict):
            data_sub = be.get("Data") if isinstance(be.get("Data"), dict) else {}
            tid = str(be.get("Id") or be.get("id") or data_sub.get("id") or "unknown")
            te_counts[tid] = te_counts.get(tid, 0) + 1
    ent_counts = {}
    raw_ents = sroot.get("Entities") or []
    for e in raw_ents:
        if isinstance(e, dict):
            data_sub = e.get("Data") if isinstance(e.get("Data"), dict) else {}
            eid = str(e.get("Id") or e.get("id") or data_sub.get("id") or "unknown")
            ent_counts[eid] = ent_counts.get(eid, 0) + 1
    meta = sroot.get("Metadata") if isinstance(sroot.get("Metadata"), dict) else {}
    return {
        "path": str(p.resolve()),
        "file_bytes": file_bytes,
        "format": f"schem_v{sver}",
        "name": str(meta.get("Name") or p.stem),
        "author": str(meta.get("Author") or ""),
        "schematic_version": sver,
        "data_version": int(sroot.get("DataVersion", 0)),
        "size": [width, height, length],
        "bounds": {"min": [0, 0, 0], "max": [max(0, width - 1), max(0, height - 1), max(0, length - 1)]},
        "volume": total_vol,
        "block_count": non_air_count,
        "palette_size": len(pal_clean),
        "palette": pal_clean[:64],
        "tile_entity_count": len(raw_bes or []),
        "tile_entities": dict(sorted(te_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
        "entity_count": len(raw_ents),
        "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
    }


def load_any_schematic(path: str | Path) -> Dict[str, Any]:
    """Auto-detect and load `.litematic`, `.schem`, `.nbt`, or `.json` circuit files."""
    p = Path(path)
    ext = p.suffix.lower()
    if ext == ".litematic":
        return load_litematic(p)
    if ext in (".schem", ".schematic"):
        return load_schem(p)
    if ext == ".nbt":
        return load_structure_nbt(p)
    if ext == ".json":
        return json.loads(p.read_text(encoding="utf-8"))
    # Fallback sniff: JSON vs NBT
    raw = p.read_bytes()
    if raw.lstrip().startswith(b"{"):
        return json.loads(raw.decode("utf-8"))
    _, root = read_nbt_bytes(raw)
    if "Regions" in root:
        return load_litematic(p)
    if "palette" in root and "blocks" in root:
        return load_structure_nbt(p)
    return load_schem(p)
