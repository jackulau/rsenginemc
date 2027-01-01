"""Zero-dependency Minecraft Schematic & NBT I/O for RSEngineMC.

Supports full read/write of:
  - Litematica (.litematic) — variable-bit packed LongArray + Regions + TileEntities + Entities
  - Sponge Schematic v2 & v3 (.schem) — varint BlockData + Palette + BlockEntities + Entities
  - Legacy MCEdit Schematic (.schematic) — Alpha/1.12 Blocks + Data + AddBlocks + TileEntities + Entities
  - Bedrock Structure (.mcstructure) — little-endian uncompressed NBT + 2-layer waterlogging + states + BE/Entities
  - Vanilla Minecraft Structure (.nbt) — palette + blocks + NBT + Entities
  - RSEngineMC JSON (.json)
"""

from __future__ import annotations

import gzip
import io
import itertools
import json
import math
import struct
import time
import zipfile
import zlib
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

from .export import DIRECT_MC_BLOCKS, OPPOSITE_DIR, blocks_by_pos, parse_snbt, parse_snbt_prefix, to_minecraft_blockstate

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
    def __init__(self, data: bytes, little_endian: bool = False):
        self.data = data
        self.pos = 0
        self.little_endian = bool(little_endian)
        self._e = "<" if self.little_endian else ">"

    def _read(self, n: int) -> bytes:
        if self.pos + n > len(self.data):
            raise ValueError(f"Unexpected EOF in NBT stream at byte {self.pos}/{len(self.data)}")
        out = self.data[self.pos : self.pos + n]
        self.pos += n
        return out

    def read_byte(self) -> int:
        return struct.unpack(f"{self._e}b", self._read(1))[0]

    def read_ubyte(self) -> int:
        return struct.unpack(f"{self._e}B", self._read(1))[0]

    def read_short(self) -> int:
        return struct.unpack(f"{self._e}h", self._read(2))[0]

    def read_ushort(self) -> int:
        return struct.unpack(f"{self._e}H", self._read(2))[0]

    def read_int(self) -> int:
        return struct.unpack(f"{self._e}i", self._read(4))[0]

    def read_long(self) -> int:
        return struct.unpack(f"{self._e}q", self._read(8))[0]

    def read_float(self) -> float:
        return struct.unpack(f"{self._e}f", self._read(4))[0]

    def read_double(self) -> float:
        return struct.unpack(f"{self._e}d", self._read(8))[0]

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
            return list(struct.unpack(f"{self._e}{n}i", raw)) if n > 0 else []
        if tag_type == TAG_LONG_ARRAY:
            n = self.read_int()
            raw = self._read(n * 8)
            return list(struct.unpack(f"{self._e}{n}q", raw)) if n > 0 else []
        raise ValueError(f"Unsupported NBT tag type: {tag_type}")


def read_nbt_bytes(raw: bytes, little_endian: bool = False) -> Tuple[str, Dict[str, Any]]:
    """Decode raw or gzipped binary NBT (big-endian Java or little-endian Bedrock) into (root_name, root_compound_dict)."""
    if len(raw) >= 2 and raw[0] == 0x1F and raw[1] == 0x8B:
        raw = gzip.decompress(raw)
    reader = _NbtReader(raw, little_endian=little_endian)
    root_type = reader.read_ubyte()
    if root_type != TAG_COMPOUND:
        raise ValueError(f"Expected root TAG_COMPOUND (10), got {root_type}")
    root_name = reader.read_string()
    root_val = reader.read_payload(TAG_COMPOUND)
    return root_name, root_val


# --- Binary NBT Writer ---
class _NbtWriter:
    def __init__(self, little_endian: bool = False):
        self.buf = io.BytesIO()
        self.little_endian = bool(little_endian)
        self._e = "<" if self.little_endian else ">"

    def write_str(self, s: str) -> None:
        enc = s.encode("utf-8")
        self.buf.write(struct.pack(f"{self._e}H", len(enc)))
        self.buf.write(enc)

    def write_payload(self, tag_type: int, value: Any) -> None:
        e = self._e
        buf = self.buf
        if tag_type == TAG_BYTE:
            buf.write(struct.pack(f"{e}b", int(value)))
        elif tag_type == TAG_SHORT:
            buf.write(struct.pack(f"{e}h", int(value)))
        elif tag_type == TAG_INT:
            buf.write(struct.pack(f"{e}i", int(value)))
        elif tag_type == TAG_LONG:
            buf.write(struct.pack(f"{e}q", int(value)))
        elif tag_type == TAG_FLOAT:
            buf.write(struct.pack(f"{e}f", float(value)))
        elif tag_type == TAG_DOUBLE:
            buf.write(struct.pack(f"{e}d", float(value)))
        elif tag_type == TAG_BYTE_ARRAY:
            b = bytes(value)
            buf.write(struct.pack(f"{e}i", len(b)))
            buf.write(b)
        elif tag_type == TAG_STRING:
            self.write_str(str(value))
        elif tag_type == TAG_LIST:
            elem_type, items = value
            buf.write(struct.pack(f"{e}Bi", elem_type, len(items)))
            for it in items:
                if isinstance(it, NbtTag):
                    self.write_payload(it.tag_type, it.value)
                else:
                    self.write_payload(elem_type, it)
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
                buf.write(struct.pack(f"{e}B", tt))
                self.write_str(k)
                self.write_payload(tt, val)
            buf.write(struct.pack(f"{e}B", TAG_END))
        elif tag_type == TAG_INT_ARRAY:
            buf.write(struct.pack(f"{e}i", len(value)))
            if value:
                buf.write(struct.pack(f"{e}{len(value)}i", *value))
        elif tag_type == TAG_LONG_ARRAY:
            buf.write(struct.pack(f"{e}i", len(value)))
            if value:
                buf.write(struct.pack(f"{e}{len(value)}q", *value))
        else:
            raise ValueError(f"Unsupported NBT tag type: {tag_type}")

    def write_root(self, root_name: str, root: Dict[str, Any]) -> bytes:
        self.buf.write(struct.pack(f"{self._e}B", TAG_COMPOUND))
        self.write_str(root_name)
        self.write_payload(TAG_COMPOUND, root)
        return self.buf.getvalue()

    def getvalue(self) -> bytes:
        return self.buf.getvalue()


def _write_str(buf: io.BytesIO, s: str, little_endian: bool = False) -> None:
    enc = s.encode("utf-8")
    buf.write(struct.pack("<H" if little_endian else ">H", len(enc)))
    buf.write(enc)


def _write_payload(buf: io.BytesIO, tag_type: int, value: Any, little_endian: bool = False) -> None:
    w = _NbtWriter(little_endian=little_endian)
    w.buf = buf
    w.write_payload(tag_type, value)


def write_nbt_bytes(
    root_name: str,
    root: Dict[str, Any],
    compress: bool = True,
    little_endian: bool = False,
) -> bytes:
    data = _NbtWriter(little_endian=little_endian).write_root(root_name, root)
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
        if all(props.get(d) == "none" for d in ("north", "east", "south", "west")):
            blk["dot"] = True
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
        has_bk = _bool_prop(props, "has_book", False)
        blk = {"type": "container", "kind": "lectern", "signal": 1 if has_bk else 0}
        if has_bk:
            blk["has_book"] = True
        keep = _pick_props(props, ("facing", "has_book", "powered"))
        if keep:
            blk["props"] = keep
    elif short == "composter":
        blk = {"type": "container", "kind": "composter", "signal": _int_prop(props, "level", 0)}
    elif short == "lava_cauldron":
        blk = {"type": "container", "kind": "cauldron", "_mc_id": "lava_cauldron", "signal": 3}
    elif short == "potion_cauldron":
        lvl = max(1, min(3, _int_prop(props, "level", 1)))
        pot_val = _strip_ns(str(props.get("potion") or "")).lower()
        pc_props: Dict[str, str] = {"level": str(lvl)}
        if pot_val:
            pc_props["potion"] = pot_val
        blk = {
            "type": "container",
            "kind": "cauldron",
            "_mc_id": "potion_cauldron",
            "signal": lvl,
            "level": lvl,
            "props": pc_props,
        }
        if pot_val:
            blk["potion"] = pot_val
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
    # 1.21 Trial Chambers & 1.21.4 Pale Garden blocks
    elif short == "creaking_heart":
        ch_state = str(props.get("creaking_heart_state") or "").strip().lower()
        if ch_state not in ("uprooted", "dormant", "awake"):
            if "active" in props:
                ch_state = "awake" if _bool_prop(props, "active", False) else "dormant"
            else:
                ch_state = "uprooted"
        ch_axis = str(props.get("axis") or "y").strip().lower()
        if ch_axis not in ("x", "y", "z"):
            ch_axis = "y"
        ch_props: Dict[str, str] = {"axis": ch_axis, "creaking_heart_state": ch_state}
        if "natural" in props:
            ch_props["natural"] = "true" if _bool_prop(props, "natural", False) else "false"
        blk = {"type": "creaking_heart", "props": ch_props}
    elif short == "pale_hanging_moss":
        blk = {
            "type": "pale_hanging_moss",
            "props": {"tip": "true" if _bool_prop(props, "tip", False) else "false"},
        }
    elif short in ("open_eyeblossom", "closed_eyeblossom"):
        blk = {"type": short}
    elif short == "resin_clump":
        rc_props = {
            k: ("true" if _bool_prop(props, k, False) else "false")
            for k in ("up", "down", "north", "south", "east", "west")
            if k in props
        }
        blk = {"type": "resin_clump", "props": rc_props} if rc_props else {"type": "resin_clump"}
    elif short == "trial_spawner":
        ts_state = str(props.get("trial_spawner_state") or "waiting_for_players").strip().lower()
        om_s = "true" if _bool_prop(props, "ominous", False) else "false"
        blk = {"type": "trial_spawner", "props": {"ominous": om_s, "trial_spawner_state": ts_state}}
    elif short == "vault":
        v_state = str(props.get("vault_state") or "inactive").strip().lower()
        om_s = "true" if _bool_prop(props, "ominous", False) else "false"
        fac_v = str(props.get("facing") or "north").strip().lower()
        blk = {"type": "vault", "props": {"facing": fac_v, "ominous": om_s, "vault_state": v_state}}
    elif short in ("spawner", "mob_spawner"):
        clean_props = {k: str(v) for k, v in props.items() if k != "waterlogged"}
        blk = {"type": "spawner", "props": clean_props} if clean_props else {"type": "spawner"}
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


_UNSTACKABLE_ITEMS = frozenset({
    "bow", "crossbow", "trident", "mace", "elytra", "shield", "shears", "brush", "spyglass", "flint_and_steel",
    "fishing_rod", "carrot_on_a_stick", "warped_fungus_on_a_stick", "debug_stick", "goat_horn", "saddle", "wolf_armor",
    "minecart", "shulker_box", "bundle", "cake", "totem_of_undying", "potion", "splash_potion", "lingering_potion",
    "enchanted_book", "writable_book", "knowledge_book",
    "mushroom_stew", "rabbit_stew", "beetroot_soup", "suspicious_stew",
    "water_bucket", "lava_bucket", "milk_bucket", "powder_snow_bucket",
    "axolotl_bucket", "tadpole_bucket", "cod_bucket", "salmon_bucket", "pufferfish_bucket", "tropical_fish_bucket",
})
_UNSTACKABLE_SUFFIXES: Tuple[str, ...] = (
    "_sword", "_pickaxe", "_axe", "_shovel", "_hoe", "_helmet", "_chestplate", "_leggings", "_boots", "_horse_armor",
    "_bed", "_boat", "_raft", "_minecart", "_shulker_box", "_bundle", "_banner_pattern",
)
_STACK_16_ITEMS = frozenset({
    "ender_pearl", "snowball", "egg", "blue_egg", "brown_egg", "bucket", "honey_bottle", "armor_stand", "written_book",
})


def _max_stack_for_item(item_id: str) -> int:
    """Vanilla 1.21.4 `max_stack_size` of an item (1, 16 or 64)."""
    s = _strip_ns(item_id).lower()
    if s in _UNSTACKABLE_ITEMS or s.startswith("music_disc_") or s.endswith(_UNSTACKABLE_SUFFIXES):
        return 1
    if s in _STACK_16_ITEMS or s in ("sign", "banner") or s.endswith(("_sign", "_banner")):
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
    if k in ("campfire", "soul_campfire"):
        return 4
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
    "mooshroom", "pillager", "evoker", "vindicator", "cave_spider", "husk", "phantom",
    "wither", "ender_dragon", "ravager", "vex", "piglin_brute", "elder_guardian",
    "zombie_villager", "fox", "turtle", "axolotl", "strider", "wolf", "armadillo",
    "dolphin", "sniffer", "squid", "glow_squid",
    "goat", "ocelot", "pufferfish",
    "parrot", "rabbit",
    "horse", "donkey", "mule", "camel", "tadpole", "wandering_trader",
}

_WAVE18_EFFECT_TICK_FIELDS: Tuple[Tuple[str, str, str], ...] = (
    ("levitation", "levitation_ticks", "LevitationTicks"),
    ("dolphins_grace", "dolphins_grace_ticks", "DolphinsGraceTicks"),
    ("fire_resistance", "fire_resistance_ticks", "FireResistanceTicks"),
    ("water_breathing", "water_breathing_ticks", "WaterBreathingTicks"),
    ("regeneration", "regeneration_ticks", "RegenerationTicks"),
    ("strength", "strength_ticks", "StrengthTicks"),
    ("resistance", "resistance_ticks", "ResistanceTicks"),
    ("invisibility", "invisibility_ticks", "InvisibilityTicks"),
)

_HELMET_MAX_DURABILITY: Dict[str, int] = {
    "leather_helmet": 55,
    "golden_helmet": 77,
    "chainmail_helmet": 165,
    "iron_helmet": 165,
    "turtle_helmet": 275,
    "diamond_helmet": 363,
    "netherite_helmet": 407,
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


_LEGACY_NUMERIC_ITEM_IDS: Dict[int, str] = {
    1: "stone",
    4: "cobblestone",
    5: "oak_planks",
    12: "sand",
    13: "gravel",
    20: "glass",
    46: "tnt",
    50: "torch",
    54: "chest",
    66: "rail",
    76: "redstone_torch",
    89: "glowstone",
    152: "redstone_block",
    154: "hopper",
    260: "apple",
    262: "arrow",
    263: "coal",
    264: "diamond",
    265: "iron_ingot",
    266: "gold_ingot",
    280: "stick",
    287: "string",
    289: "gunpowder",
    318: "flint",
    325: "bucket",
    326: "water_bucket",
    327: "lava_bucket",
    328: "minecart",
    331: "redstone",
    340: "book",
    341: "slime_ball",
    348: "glowstone_dust",
    356: "repeater",
    368: "ender_pearl",
    388: "emerald",
    404: "comparator",
    406: "quartz",
}


def _parse_item_stack_nbt(it: Dict[str, Any], include_slot: bool = True) -> Optional[Dict[str, Any]]:
    """Parse a Minecraft ItemStack NBT compound (Java 1.20.5+, legacy 1.12, or Bedrock Name/Count), preserving nested shulker `contents` and `custom_name`."""
    if not isinstance(it, dict):
        return None
    raw_id = it.get("id")
    if raw_id is None:
        raw_id = it.get("Name")
    if raw_id is None or raw_id == "":
        return None
    if isinstance(raw_id, int) and not isinstance(raw_id, bool):
        item_id = _LEGACY_NUMERIC_ITEM_IDS.get(raw_id, f"legacy_item_{raw_id}")
    else:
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

    # 1. Preserve custom_name (1.20.5+ components["minecraft:custom_name"] or legacy/Bedrock tag.display.Name)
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

    # 2. Preserve nested container contents (1.20.5+ components["minecraft:container"] OR legacy tag.BlockEntityTag.Items OR Bedrock tag.Items)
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
        raw_nested = bet.get("Items") if isinstance(bet, dict) else tag.get("Items")
        if isinstance(raw_nested, list):
            for idx_l, l_entry in enumerate(raw_nested):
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


_LEGACY_ENTITY_ID_MAP: Dict[str, str] = {
    "minecartrideable": "minecart",
    "minecarthopper": "hopper_minecart",
    "minecartchest": "chest_minecart",
    "minecarttnt": "tnt_minecart",
    "minecartfurnace": "furnace_minecart",
    "armorstand": "armor_stand",
    "itemframe": "item_frame",
    "primedtnt": "primed_tnt",
    "fallingsand": "falling_block",
    "endercrystal": "end_crystal",
    "ender_crystal": "end_crystal",
    "thrownenderpearl": "ender_pearl",
    "enderpearl": "ender_pearl",
    "irongolem": "iron_golem",
    "villagergolem": "iron_golem",
    "snowman": "snow_golem",
    "pigzombie": "zombified_piglin",
    "lavaslime": "magma_cube",
    "mushroomcow": "mooshroom",
    "fireworks_rocket": "firework_rocket",
    "wind_charge_projectile": "wind_charge",
    "fishing_hook": "fishing_bobber",
    "xp_bottle": "experience_bottle",
    "thrownexpbottle": "experience_bottle",
    "experience_orb": "xp_orb",
    "xporb": "xp_orb",
    "thrown_trident": "trident",
    "frame": "item_frame",
    "glow_frame": "glow_item_frame",
    "villager_v2": "villager",
    "zombie_villager_v2": "zombie_villager",
    "ozelot": "ocelot",
    "areaeffectcloud": "area_effect_cloud",
    "evocation_fangs": "evoker_fangs",
    "evocationfangs": "evoker_fangs",
    "dragonfireball": "dragon_fireball",
}

_DYE_COLORS_16: Tuple[str, ...] = (
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
)
_DYE_COLOR_TO_INT: Dict[str, int] = {c: i for i, c in enumerate(_DYE_COLORS_16)}

_LEGACY_BANNER_CODE_TO_PATTERN: Dict[str, str] = {
    "b": "base",
    "bs": "stripe_bottom",
    "ts": "stripe_top",
    "ls": "stripe_left",
    "rs": "stripe_right",
    "cs": "stripe_center",
    "ms": "stripe_middle",
    "drs": "stripe_downright",
    "dls": "stripe_downleft",
    "ss": "small_stripes",
    "cr": "cross",
    "sc": "straight_cross",
    "ld": "diagonal_left",
    "rud": "diagonal_right",
    "lud": "diagonal_up_left",
    "rd": "diagonal_up_right",
    "vh": "half_vertical",
    "vhr": "half_vertical_right",
    "hh": "half_horizontal",
    "hhb": "half_horizontal_bottom",
    "bl": "square_bottom_left",
    "br": "square_bottom_right",
    "tl": "square_top_left",
    "tr": "square_top_right",
    "bt": "triangle_bottom",
    "tt": "triangle_top",
    "bts": "triangles_bottom",
    "tts": "triangles_top",
    "mc": "circle",
    "mr": "rhombus",
    "bo": "border",
    "cbo": "curly_border",
    "bri": "bricks",
    "gra": "gradient",
    "gru": "gradient_up",
    "cre": "creeper",
    "sku": "skull",
    "flo": "flower",
    "moj": "mojang",
    "glb": "globe",
    "pig": "piglin",
    "flw": "flow",
    "gus": "guster",
}
_PATTERN_TO_LEGACY_BANNER_CODE: Dict[str, str] = {v: k for k, v in _LEGACY_BANNER_CODE_TO_PATTERN.items()}

_BEACON_EFFECT_ID_TO_NAME: Dict[int, str] = {
    1: "speed",
    3: "haste",
    5: "strength",
    8: "jump_boost",
    10: "regeneration",
    11: "resistance",
}
_BEACON_EFFECT_NAME_TO_ID: Dict[str, int] = {v: k for k, v in _BEACON_EFFECT_ID_TO_NAME.items()}

_ARMOR_STAND_POSE_KEYS: Dict[str, str] = {
    "head": "Head",
    "body": "Body",
    "leftarm": "LeftArm",
    "left_arm": "LeftArm",
    "rightarm": "RightArm",
    "right_arm": "RightArm",
    "leftleg": "LeftLeg",
    "left_leg": "LeftLeg",
    "rightleg": "RightLeg",
    "right_leg": "RightLeg",
}

_FROG_VARIANT_FROM_INT: Dict[int, str] = {0: "temperate", 1: "cold", 2: "warm"}
_FROG_VARIANT_TO_INT: Dict[str, int] = {v: k for k, v in _FROG_VARIANT_FROM_INT.items()}

_AXOLOTL_VARIANT_FROM_INT: Dict[int, str] = {0: "lucy", 1: "wild", 2: "gold", 3: "cyan", 4: "blue"}
_AXOLOTL_VARIANT_TO_INT: Dict[str, int] = {v: k for k, v in _AXOLOTL_VARIANT_FROM_INT.items()}

_PARROT_VARIANT_FROM_INT: Dict[int, str] = {0: "red_blue", 1: "blue", 2: "green", 3: "yellow_blue", 4: "gray"}
_PARROT_VARIANT_TO_INT: Dict[str, int] = {v: k for k, v in _PARROT_VARIANT_FROM_INT.items()}

_RABBIT_VARIANT_FROM_INT: Dict[int, str] = {
    0: "brown",
    1: "white",
    2: "black",
    3: "white_splotched",
    4: "gold",
    5: "salt",
    99: "evil",
}
_RABBIT_VARIANT_TO_INT: Dict[str, int] = {v: k for k, v in _RABBIT_VARIANT_FROM_INT.items()}


def _serialize_environment_nbt(env: Dict[str, Any]) -> Dict[str, Any]:
    """Serialize an RSEngineMC WorldEnvironment dict into a compact NBT compound (lossless across formats)."""
    comp: Dict[str, Any] = {}
    if env.get("time_of_day") is not None:
        comp["time_of_day"] = nbt_int(int(env["time_of_day"]) % 24000)
    for sk in ("weather", "dimension", "biome", "difficulty"):
        if env.get(sk) is not None and str(env[sk]).strip():
            comp[sk] = nbt_str(str(env[sk]).strip().lower())
    if env.get("moon_phase") is not None:
        comp["moon_phase"] = nbt_int(int(env["moon_phase"]) % 8)
    for bk in (
        "witch_hut",
        "pillager_outpost",
        "slime_chunk",
        "nether_fortress",
        "ocean_monument",
        "snowy",
        "movable_block_entities",
        "player_gold_armor",
    ):
        if bk in env and env[bk] is not None:
            comp[bk] = nbt_byte(1 if bool(env[bk]) else 0)
    for ik in ("light_floor_y", "random_tick_speed"):
        if env.get(ik) is not None:
            comp[ik] = nbt_int(int(env[ik]))
    if env.get("world_seed") is not None:
        comp["world_seed"] = nbt_long(int(env["world_seed"]))
    if env.get("minecart_max_speed") is not None:
        comp["minecart_max_speed"] = nbt_double(float(env["minecart_max_speed"]))
    pp = env.get("player_pos")
    if isinstance(pp, (list, tuple)) and len(pp) >= 3:
        comp["player_pos"] = nbt_list(TAG_DOUBLE, [nbt_double(float(pp[0])), nbt_double(float(pp[1])), nbt_double(float(pp[2]))])
    return comp


def _parse_environment_nbt(comp: Dict[str, Any]) -> Dict[str, Any]:
    """Parse an `RSEngineEnvironment` NBT compound back into an RSEngineMC WorldEnvironment dict."""
    env: Dict[str, Any] = {}
    if comp.get("time_of_day") is not None:
        env["time_of_day"] = int(comp["time_of_day"]) % 24000
    for sk in ("weather", "dimension", "biome", "difficulty"):
        if comp.get(sk) is not None and str(comp[sk]).strip():
            env[sk] = str(comp[sk]).strip().lower()
    if comp.get("moon_phase") is not None:
        env["moon_phase"] = int(comp["moon_phase"]) % 8
    for bk in (
        "witch_hut",
        "pillager_outpost",
        "slime_chunk",
        "nether_fortress",
        "ocean_monument",
        "snowy",
        "movable_block_entities",
        "player_gold_armor",
    ):
        if bk in comp and comp[bk] is not None:
            env[bk] = bool(comp[bk])
    for ik in ("light_floor_y", "random_tick_speed", "world_seed"):
        if comp.get(ik) is not None:
            env[ik] = int(comp[ik])
    if comp.get("minecart_max_speed") is not None:
        env["minecart_max_speed"] = float(comp["minecart_max_speed"])
    pp = comp.get("player_pos")
    if isinstance(pp, (list, tuple)) and len(pp) >= 3:
        env["player_pos"] = [float(pp[0]), float(pp[1]), float(pp[2])]
    return env


_EQUID_MOBS = ("horse", "donkey", "camel")
_HORSE_ARMOR_ITEMS = ("leather_horse_armor", "iron_horse_armor", "golden_horse_armor", "diamond_horse_armor")
_EQUID_ATTRIBUTE_FIELDS: Tuple[Tuple[str, str, str], ...] = (
    # (engine field, Java 1.21.4 attribute id, Bedrock attribute id)
    ("max_health", "max_health", "health"),
    ("horse_jump_strength", "jump_strength", "horse.jump_strength"),
    ("horse_speed", "movement_speed", "movement"),
)
_ATTRIBUTE_NAME_TO_FIELD: Dict[str, str] = {
    # Java 1.21.2+, 1.20.5-1.21.1 `generic.*`, legacy `Name` and Bedrock spellings
    "max_health": "max_health",
    "generic.max_health": "max_health",
    "health": "max_health",
    "jump_strength": "horse_jump_strength",
    "generic.jump_strength": "horse_jump_strength",
    "horse.jump_strength": "horse_jump_strength",
    "movement_speed": "horse_speed",
    "generic.movement_speed": "horse_speed",
    "movement": "horse_speed",
}

# Simulation-only counters that vanilla does not save: (mobs, engine field, NBT tag)
_WAVE21_MOB_TICK_TAGS: Tuple[Tuple[Tuple[str, ...], str, str], ...] = (
    (("camel",), "camel_dash_cooldown", "CamelDashCooldown"),
    (("camel",), "camel_pose_ticks", "CamelPoseTicks"),
    (("wandering_trader",), "drink_timer", "DrinkTimer"),
    (("vindicator",), "door_break_ticks", "DoorBreakTicks"),
)
_FISHING_INT_TAGS: Tuple[Tuple[str, str], ...] = (
    ("fishing_lure", "FishingLure"),
    ("fishing_luck", "FishingLuck"),
    ("fishing_wait_ticks", "FishingWaitTicks"),
    ("fishing_hook_ticks", "FishingHookTicks"),
    ("fishing_bite_ticks", "FishingBiteTicks"),
)


def _positive_int(raw: Any) -> int:
    return max(0, int(raw)) if raw is not None else 0


def _equid_chest_slots(ent: Dict[str, Any]) -> List[Dict[str, Any]]:
    """Chest contents of a donkey: engine `mob_inventory.slots`, or the `items` / `inventory` shorthands."""
    inv = ent.get("mob_inventory")
    if isinstance(inv, dict) and isinstance(inv.get("slots"), list):
        return [st for st in inv["slots"] if isinstance(st, dict)]
    return _extract_entity_items(ent)


def _serialize_wave21_mob_nbt(ent: Dict[str, Any], mob_name: str, comp: Dict[str, Any], bedrock: bool = False) -> None:
    """Write horse / donkey / camel / tadpole / wandering_trader / vindicator data into entity compound `comp`."""
    def _item(st: Dict[str, Any], slot: Optional[int] = None) -> Dict[str, Any]:
        ser = _serialize_bedrock_item_nbt if bedrock else _serialize_item_stack_nbt
        return ser(st, slot_num=slot)

    if mob_name in _EQUID_MOBS:
        if ent.get("tamed"):
            comp["IsTamed" if bedrock else "Tame"] = nbt_byte(1)
        if ent.get("saddled"):
            if bedrock:
                comp["Saddled"] = nbt_byte(1)
            else:
                comp["SaddleItem"] = _item({"item": "saddle", "count": 1})
        attrs: List[Dict[str, Any]] = []
        for field, java_id, bedrock_id in _EQUID_ATTRIBUTE_FIELDS:
            if ent.get(field) is None:
                continue
            val = float(ent[field])
            if bedrock:
                attrs.append(
                    {
                        "Name": nbt_str(f"minecraft:{bedrock_id}"),
                        "Base": nbt_float(val),
                        "Current": nbt_float(val),
                        "Max": nbt_float(val),
                    }
                )
            else:
                attrs.append({"id": nbt_str(f"minecraft:{java_id}"), "base": nbt_double(val)})
        if attrs:
            comp["Attributes" if bedrock else "attributes"] = nbt_list(TAG_COMPOUND, attrs)
    if mob_name == "horse":
        if ent.get("horse_variant") is not None:
            hv = int(ent["horse_variant"])
            if bedrock:
                comp["Variant"] = nbt_int(hv & 0xFF)
                comp["MarkVariant"] = nbt_int((hv >> 8) & 0xFF)
            else:
                comp["Variant"] = nbt_int(hv)
        armor = _coerce_hand_item_dict(ent.get("horse_armor"))
        if armor is not None:
            comp["body_armor_item"] = _item(armor)
            comp["body_armor_drop_chance"] = nbt_float(2.0)
    elif mob_name == "donkey":
        chest_slots = _equid_chest_slots(ent)
        if ent.get("has_chest") or chest_slots:
            comp["Chested" if bedrock else "ChestedHorse"] = nbt_byte(1)
            comp["ChestItems" if bedrock else "Items"] = nbt_list(
                TAG_COMPOUND, [_item(st, int(st.get("slot", i))) for i, st in enumerate(chest_slots)]
            )
    elif mob_name == "camel":
        if ent.get("camel_sitting"):
            # Vanilla stores the pose-change game time negated while the camel sits.
            comp["LastPoseTick"] = nbt_long(-1)
    elif mob_name == "tadpole":
        if ent.get("tadpole_age") is not None:
            comp["Age"] = nbt_int(_positive_int(ent["tadpole_age"]))
    elif mob_name == "wandering_trader":
        if ent.get("trader_despawn_ticks") is not None:
            comp["DespawnDelay"] = nbt_int(_positive_int(ent["trader_despawn_ticks"]))
        if ent.get("drinking_item"):
            comp["DrinkingItem"] = nbt_str(f"minecraft:{_strip_ns(str(ent['drinking_item'])).lower()}")
    elif mob_name == "vindicator":
        if ent.get("vindicator_johnny"):
            comp["Johnny"] = nbt_byte(1)
    for mobs, field, tag in _WAVE21_MOB_TICK_TAGS:
        if mob_name in mobs and _positive_int(ent.get(field)) > 0:
            comp[tag] = nbt_int(_positive_int(ent[field]))


def _parse_wave21_mob_nbt(ent_nbt: Dict[str, Any], short: str, ent: Dict[str, Any]) -> None:
    """Inverse of `_serialize_wave21_mob_nbt`; also reads pre-1.20.5, 1.21.5+ `equipment` and Bedrock layouts."""
    equipment = ent_nbt.get("equipment") if isinstance(ent_nbt.get("equipment"), dict) else {}

    def _stack_id(raw: Any) -> str:
        st = _parse_item_stack_nbt(raw, include_slot=False) if isinstance(raw, dict) else None
        return _strip_ns(str(st["item"])).lower() if st else ""

    if short in _EQUID_MOBS:
        if ent_nbt.get("Tame") or ent_nbt.get("IsTamed"):
            ent["tamed"] = True
        if (
            ent_nbt.get("Saddled")
            or ent_nbt.get("Saddle")
            or _stack_id(ent_nbt.get("SaddleItem")) == "saddle"
            or _stack_id(equipment.get("saddle")) == "saddle"
        ):
            ent["saddled"] = True
        for list_key in ("attributes", "Attributes"):
            for at in ent_nbt.get(list_key) or []:
                if not isinstance(at, dict):
                    continue
                field = _ATTRIBUTE_NAME_TO_FIELD.get(_strip_ns(str(at.get("id") or at.get("Name") or "")).lower())
                if field is None:
                    continue
                if field == "max_health" and "Max" in at:
                    ent[field] = float(at["Max"])
                elif "base" in at or "Base" in at:
                    ent[field] = float(at["base"] if "base" in at else at["Base"])
    if short == "horse":
        if "Variant" in ent_nbt:
            hv = int(ent_nbt["Variant"])
            if "MarkVariant" in ent_nbt:
                hv = (hv & 0xFF) | (int(ent_nbt["MarkVariant"]) << 8)
            ent["horse_variant"] = hv
        for raw_armor in (ent_nbt.get("body_armor_item"), equipment.get("body"), ent_nbt.get("ArmorItem")):
            armor_id = _stack_id(raw_armor)
            if armor_id in _HORSE_ARMOR_ITEMS:
                ent["horse_armor"] = armor_id
                break
    elif short == "donkey":
        if ent_nbt.get("ChestedHorse") or ent_nbt.get("Chested"):
            ent["has_chest"] = True
            slots = _parse_nbt_items_list(ent_nbt.get("Items") if "Items" in ent_nbt else ent_nbt.get("ChestItems"))
            if slots:
                ent["mob_inventory"] = {"size": 15, "slots": slots}
    elif short == "camel":
        if int(ent_nbt.get("LastPoseTick", 0)) < 0:
            ent["camel_sitting"] = True
    elif short == "tadpole":
        if "Age" in ent_nbt:
            ent["tadpole_age"] = _positive_int(ent_nbt["Age"])
    elif short == "wandering_trader":
        if "DespawnDelay" in ent_nbt:
            ent["trader_despawn_ticks"] = _positive_int(ent_nbt["DespawnDelay"])
        if ent_nbt.get("DrinkingItem"):
            ent["drinking_item"] = _strip_ns(str(ent_nbt["DrinkingItem"])).lower()
    elif short == "vindicator":
        if ent_nbt.get("Johnny"):
            ent["vindicator_johnny"] = True
    for mobs, field, tag in _WAVE21_MOB_TICK_TAGS:
        if short in mobs and _positive_int(ent_nbt.get(tag)) > 0:
            ent[field] = _positive_int(ent_nbt[tag])


def _serialize_fishing_nbt(ent: Dict[str, Any], comp: Dict[str, Any]) -> None:
    """Write fishing bobber simulation state (vanilla never saves bobbers, so these tags are RSEngineMC-only)."""
    for field, tag in _FISHING_INT_TAGS:
        if _positive_int(ent.get(field)) > 0:
            comp[tag] = nbt_int(_positive_int(ent[field]))
    if ent.get("fishing_open_water"):
        comp["FishingOpenWater"] = nbt_byte(1)


def _parse_fishing_nbt(ent_nbt: Dict[str, Any], ent: Dict[str, Any]) -> None:
    for field, tag in _FISHING_INT_TAGS:
        if _positive_int(ent_nbt.get(tag)) > 0:
            ent[field] = _positive_int(ent_nbt[tag])
    if ent_nbt.get("FishingOpenWater"):
        ent["fishing_open_water"] = True


def _nest_linked_riders(entities: Any) -> List[Dict[str, Any]]:
    """Turn engine `passenger` / `passenger2` entity ids into nested `passengers`, the form NBT needs.

    Ids follow the engine default (`id`, else 1-based list position). Dangling ids, a rider claimed twice,
    and cycles keep their entities at the top level, so no entity is ever lost.
    """
    ents = [e for e in (entities or []) if isinstance(e, dict)]
    by_id: Dict[int, int] = {}
    for idx, ent in enumerate(ents):
        by_id.setdefault(int(ent["id"]) if ent.get("id") is not None else idx + 1, idx)
    riders_of: Dict[int, List[int]] = {}
    vehicle_of: Dict[int, int] = {}
    for idx, ent in enumerate(ents):
        for key in ("passenger", "passenger2"):
            rider = by_id.get(int(ent[key])) if ent.get(key) is not None else None
            if rider is None or rider in vehicle_of:
                continue
            up: Optional[int] = idx
            while up is not None and up != rider:
                up = vehicle_of.get(up)
            if up is None:
                vehicle_of[rider] = idx
                riders_of.setdefault(idx, []).append(rider)
    if not vehicle_of:
        return ents

    def _build(idx: int) -> Dict[str, Any]:
        ent = ents[idx]
        if idx in vehicle_of:
            ent = {k: v for k, v in ent.items() if k != "vehicle"}
        if idx not in riders_of:
            return ent
        out = {k: v for k, v in ent.items() if k not in ("passenger", "passenger2")}
        nested = [p for p in (ent.get("passengers") or []) if isinstance(p, dict)]
        out["passengers"] = nested + [_build(r) for r in riders_of[idx]]
        out["linked_riders"] = True
        return out

    return [_build(i) for i in range(len(ents)) if i not in vehicle_of]


def _link_nested_riders(entities: List[Dict[str, Any]]) -> List[Dict[str, Any]]:
    """Inverse of `_nest_linked_riders` for loaded entities.

    Riders of horses, donkeys and camels (and of any vehicle exported from engine ids) become top-level
    entities linked by id, because the engine only simulates top-level entities. Other vehicles keep
    their nested `passengers`. Ids that are already set are kept.
    """
    def _wants_ids(ent: Dict[str, Any]) -> bool:
        return bool(ent.get("passengers")) and (
            bool(ent.get("linked_riders")) or (ent.get("type") == "mob" and ent.get("mob") in _EQUID_MOBS)
        )

    if not any(_wants_ids(e) for e in entities):
        return entities
    out: List[Dict[str, Any]] = []
    reserved: set = set()

    def _reserve(ents: List[Dict[str, Any]]) -> None:
        for ent in ents:
            if ent.get("id") is not None:
                reserved.add(int(ent["id"]))
            if _wants_ids(ent):
                _reserve(ent["passengers"])

    _reserve(entities)
    free_ids = (i for i in itertools.count(1) if i not in reserved)

    def _add(ent: Dict[str, Any], vehicle: Optional[int] = None) -> int:
        flat = dict(ent)
        if vehicle is not None:
            flat["vehicle"] = vehicle
        out.append(flat)
        flat["id"] = ent_id = int(ent["id"]) if ent.get("id") is not None else next(free_ids)
        if _wants_ids(ent):
            riders = flat.pop("passengers")
            flat.pop("linked_riders", None)
            for key, rider in zip(("passenger", "passenger2"), riders):
                flat[key] = _add(rider, ent_id)
            if len(riders) > 2:
                flat["passengers"] = riders[2:]
        return ent_id

    for ent in entities:
        _add(ent)
    return out


_CAT_VARIANT_FROM_INT: Dict[int, str] = {
    0: "tabby",
    1: "black",
    2: "red",
    3: "siamese",
    4: "british_shorthair",
    5: "calico",
    6: "persian",
    7: "ragdoll",
    8: "white",
    9: "jellie",
    10: "all_black",
}
_CAT_VARIANT_TO_INT: Dict[str, int] = {v: k for k, v in _CAT_VARIANT_FROM_INT.items()}


def _extract_entity_items(ent: Dict[str, Any]) -> List[Dict[str, Any]]:
    """Extract normalized item slot dicts from either `ent['items']` or engine-format `ent['inventory']['slots']`."""
    raw = ent.get("items")
    if isinstance(raw, list) and raw:
        return [st for st in raw if isinstance(st, dict)]
    inv = ent.get("inventory")
    if isinstance(inv, dict) and isinstance(inv.get("slots"), list):
        return [st for st in inv["slots"] if isinstance(st, dict)]
    if isinstance(inv, list) and inv:
        return [st for st in inv if isinstance(st, dict)]
    return []


def _shift_entity_pos_recursive(ent: Dict[str, Any], dx: float, dy: float, dz: float) -> Dict[str, Any]:
    """Return shallow copy of entity with `pos` (and nested `passengers`, `workstation_pos`, `trident_owner_pos`) shifted by `(dx, dy, dz)`."""
    e_copy = dict(ent)
    ep = ent.get("pos")
    if isinstance(ep, (list, tuple)) and len(ep) >= 3:
        e_copy["pos"] = [float(ep[0]) + dx, float(ep[1]) + dy, float(ep[2]) + dz]
    wp = ent.get("workstation_pos")
    if isinstance(wp, (list, tuple)) and len(wp) >= 3:
        e_copy["workstation_pos"] = [
            int(wp[0]) + int(round(dx)),
            int(wp[1]) + int(round(dy)),
            int(wp[2]) + int(round(dz)),
        ]
    op = ent.get("trident_owner_pos")
    if isinstance(op, (list, tuple)) and len(op) >= 3:
        e_copy["trident_owner_pos"] = [float(op[0]) + dx, float(op[1]) + dy, float(op[2]) + dz]
    pax = ent.get("passengers")
    if isinstance(pax, list) and pax:
        e_copy["passengers"] = [
            _shift_entity_pos_recursive(p, dx, dy, dz) for p in pax if isinstance(p, dict)
        ]
    return e_copy


def _coerce_armor_items_4(raw: Any) -> Optional[List[Optional[Dict[str, Any]]]]:
    """Normalize ArmorItems to a 4-element `[feet, legs, chest, head]` list of stack dicts or None."""
    if raw is None:
        return None
    if isinstance(raw, dict):
        slots_d = [
            _coerce_hand_item_dict(raw.get("feet")),
            _coerce_hand_item_dict(raw.get("legs")),
            _coerce_hand_item_dict(raw.get("chest")),
            _coerce_hand_item_dict(raw.get("head")),
        ]
        return slots_d if any(x is not None for x in slots_d) else None
    if isinstance(raw, (list, tuple)):
        out: List[Optional[Dict[str, Any]]] = []
        for idx in range(4):
            val = raw[idx] if idx < len(raw) else None
            out.append(_coerce_hand_item_dict(val))
        return out if any(x is not None for x in out) else None
    return None


def _coerce_hand_items_2(ent: Dict[str, Any]) -> Optional[List[Optional[Dict[str, Any]]]]:
    """Normalize HandItems to a 2-element `[mainhand, offhand]` list of stack dicts or None."""
    raw = ent.get("hand_items")
    if isinstance(raw, (list, tuple)):
        m0 = _coerce_hand_item_dict(raw[0] if len(raw) >= 1 else None)
        m1 = _coerce_hand_item_dict(raw[1] if len(raw) >= 2 else None)
        return [m0, m1] if (m0 is not None or m1 is not None) else None
    if isinstance(raw, dict):
        m0 = _coerce_hand_item_dict(raw.get("mainhand"))
        m1 = _coerce_hand_item_dict(raw.get("offhand"))
        return [m0, m1] if (m0 is not None or m1 is not None) else None
    m0 = _coerce_hand_item_dict(ent.get("held_item"))
    m1 = _coerce_hand_item_dict(ent.get("offhand_item"))
    return [m0, m1] if (m0 is not None or m1 is not None) else None


def _normalize_pose_dict(raw_pose: Any) -> Dict[str, List[float]]:
    """Normalize ArmorStand Pose mapping to canonical Java keys (`Head`, `Body`, `LeftArm`, `RightArm`, `LeftLeg`, `RightLeg`)."""
    out: Dict[str, List[float]] = {}
    if not isinstance(raw_pose, dict):
        return out
    for k, v in raw_pose.items():
        canon = _ARMOR_STAND_POSE_KEYS.get(str(k).strip().lower())
        if canon and isinstance(v, (list, tuple)) and len(v) >= 3:
            out[canon] = [float(v[0]), float(v[1]), float(v[2])]
    return out


def _coerce_hand_item_dict(raw: Any) -> Optional[Dict[str, Any]]:
    """Coerce an item name string or item-stack dict into a normalized stack dict for HandItems/Mainhand export."""
    if isinstance(raw, dict):
        it_id = raw.get("item") or raw.get("id") or raw.get("Name")
        if not it_id:
            return None
        out: Dict[str, Any] = {
            "item": str(it_id),
            "count": max(1, int(raw.get("count", raw.get("Count", 1)))),
        }
        if raw.get("custom_name") is not None:
            out["custom_name"] = raw["custom_name"]
        if raw.get("contents") is not None:
            out["contents"] = raw["contents"]
        return out
    if isinstance(raw, str) and raw.strip():
        return {"item": raw.strip(), "count": 1}
    return None


def _parse_entity_nbt(
    ent_nbt: Dict[str, Any],
    origin_offset: Tuple[float, float, float] = (0.0, 0.0, 0.0),
    default_pos: Optional[List[float]] = None,
) -> Optional[Dict[str, Any]]:
    """Convert a Minecraft Java, Legacy 1.12, or Bedrock entity NBT compound into an RSEngineMC entity dict."""
    if not isinstance(ent_nbt, dict):
        return None
    raw_id = str(ent_nbt.get("id") or ent_nbt.get("Id") or ent_nbt.get("identifier") or "").strip()
    if not raw_id:
        return None
    short = _strip_ns(raw_id).lower()
    short = _LEGACY_ENTITY_ID_MAP.get(short, short)
    pos_raw = ent_nbt.get("Pos")
    ox, oy, oz = origin_offset
    if isinstance(pos_raw, list) and len(pos_raw) >= 3:
        pos = [float(pos_raw[0]) + ox, float(pos_raw[1]) + oy, float(pos_raw[2]) + oz]
    elif default_pos is not None and len(default_pos) >= 3:
        pos = [float(default_pos[0]), float(default_pos[1]), float(default_pos[2])]
    else:
        return None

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
        parsed_it = _parse_item_stack_nbt(item_tag, include_slot=False)
        item_name = parsed_it["item"] if parsed_it else _strip_ns(str(item_tag.get("id", item_tag.get("Name", "stone"))))
        count = int(parsed_it["count"]) if parsed_it else int(item_tag.get("count", item_tag.get("Count", 1)))
        ent = {"type": "item", "pos": pos, "vel": vel, "item": item_name, "count": max(1, count)}
    elif short in ("minecart", "hopper_minecart", "chest_minecart", "tnt_minecart", "furnace_minecart"):
        ent = {"type": short, "pos": pos, "vel": vel}
        if rot is not None:
            yaw = rot[0] % 360.0
            ent["axis"] = "north_south" if (45.0 <= yaw < 135.0 or 225.0 <= yaw < 315.0) else "east_west"
            ent["rotation"] = rot
        items = _parse_nbt_items_list(ent_nbt.get("Items") if "Items" in ent_nbt else ent_nbt.get("ChestItems"))
        if items:
            ent["items"] = items
        if short == "tnt_minecart" and "TNTFuse" in ent_nbt and int(ent_nbt["TNTFuse"]) >= 0:
            ent["fuse"] = int(ent_nbt["TNTFuse"])
        if short == "furnace_minecart" and "Fuel" in ent_nbt:
            ent["fuel"] = int(ent_nbt["Fuel"])
    elif short == "end_crystal":
        ent = {"type": "end_crystal", "pos": pos, "vel": vel}
        if "ShowBottom" in ent_nbt:
            ent["show_bottom"] = bool(ent_nbt["ShowBottom"])
    elif short in ("item_frame", "glow_item_frame"):
        facing_b = int(ent_nbt.get("Facing", 2))
        facing = _ENTITY_FACING_FROM_BYTE.get(facing_b, "north")
        item_tag = ent_nbt.get("Item") if isinstance(ent_nbt.get("Item"), dict) else None
        has_item = bool(item_tag and (item_tag.get("id") or item_tag.get("Name")))
        ent = {
            "type": short,
            "pos": pos,
            "vel": vel,
            "facing": facing,
            "has_item": has_item,
            "rotation": int(ent_nbt.get("ItemRotation", 0)) % 8,
        }
        if has_item and item_tag is not None:
            ent["item"] = _strip_ns(str(item_tag.get("id", item_tag.get("Name", "arrow"))))
    elif short == "armor_stand":
        ent = {"type": "armor_stand", "pos": pos, "vel": vel}
        if rot is not None:
            ent["rotation"] = rot
        # ArmorItems (Java [feet, legs, chest, head]), equipment (Java 1.21.5+), or Armor (Bedrock [head, chest, legs, feet])
        armor_slots: List[Optional[Dict[str, Any]]] = [None, None, None, None]
        raw_armor_j = ent_nbt.get("ArmorItems")
        if isinstance(raw_armor_j, list):
            for idx_a in range(min(4, len(raw_armor_j))):
                if isinstance(raw_armor_j[idx_a], dict):
                    armor_slots[idx_a] = _parse_item_stack_nbt(raw_armor_j[idx_a], include_slot=False)
        elif isinstance(ent_nbt.get("equipment"), dict):
            eq_a = ent_nbt["equipment"]
            for idx_a, eq_k in enumerate(("feet", "legs", "chest", "head")):
                if isinstance(eq_a.get(eq_k), dict):
                    armor_slots[idx_a] = _parse_item_stack_nbt(eq_a[eq_k], include_slot=False)
        elif isinstance(ent_nbt.get("Armor"), list):
            raw_armor_b = ent_nbt["Armor"]
            # Bedrock order: [0]=head, [1]=chest, [2]=legs, [3]=feet -> reverse to Java [feet, legs, chest, head]
            for b_idx, j_idx in ((0, 3), (1, 2), (2, 1), (3, 0)):
                if b_idx < len(raw_armor_b) and isinstance(raw_armor_b[b_idx], dict):
                    armor_slots[j_idx] = _parse_item_stack_nbt(raw_armor_b[b_idx], include_slot=False)
        if any(s is not None for s in armor_slots):
            ent["armor_items"] = armor_slots

        # HandItems (Java [mainhand, offhand]), equipment, or Bedrock Mainhand/Offhand
        hand_slots: List[Optional[Dict[str, Any]]] = [None, None]
        raw_hand_j = ent_nbt.get("HandItems")
        if isinstance(raw_hand_j, list):
            if len(raw_hand_j) >= 1 and isinstance(raw_hand_j[0], dict):
                hand_slots[0] = _parse_item_stack_nbt(raw_hand_j[0], include_slot=False)
            if len(raw_hand_j) >= 2 and isinstance(raw_hand_j[1], dict):
                hand_slots[1] = _parse_item_stack_nbt(raw_hand_j[1], include_slot=False)
        else:
            if isinstance(ent_nbt.get("equipment"), dict):
                eq_h = ent_nbt["equipment"]
                if isinstance(eq_h.get("mainhand"), dict):
                    hand_slots[0] = _parse_item_stack_nbt(eq_h["mainhand"], include_slot=False)
                if isinstance(eq_h.get("offhand"), dict):
                    hand_slots[1] = _parse_item_stack_nbt(eq_h["offhand"], include_slot=False)
            if hand_slots[0] is None and "Mainhand" in ent_nbt:
                mh = ent_nbt["Mainhand"]
                mh_d = mh[0] if isinstance(mh, list) and mh and isinstance(mh[0], dict) else (mh if isinstance(mh, dict) else None)
                if mh_d is not None:
                    hand_slots[0] = _parse_item_stack_nbt(mh_d, include_slot=False)
            if hand_slots[1] is None and "Offhand" in ent_nbt:
                oh = ent_nbt["Offhand"]
                oh_d = oh[0] if isinstance(oh, list) and oh and isinstance(oh[0], dict) else (oh if isinstance(oh, dict) else None)
                if oh_d is not None:
                    hand_slots[1] = _parse_item_stack_nbt(oh_d, include_slot=False)
        if any(s is not None for s in hand_slots):
            ent["hand_items"] = hand_slots

        if ent_nbt.get("ShowArms"):
            ent["show_arms"] = True
        if ent_nbt.get("NoBasePlate"):
            ent["no_base_plate"] = True
        if ent_nbt.get("Small"):
            ent["small"] = True
        if ent_nbt.get("Invisible"):
            ent["invisible"] = True
        if ent_nbt.get("Marker"):
            ent["marker"] = True
        pose_parsed = _normalize_pose_dict(ent_nbt.get("Pose"))
        if pose_parsed:
            ent["pose"] = pose_parsed
    elif short in ("tnt", "primed_tnt"):
        ent = {"type": "primed_tnt", "pos": pos, "vel": vel, "fuse": int(ent_nbt.get("fuse", ent_nbt.get("Fuse", 80)))}
        raw_bs_tnt = ent_nbt.get("block_state") if isinstance(ent_nbt.get("block_state"), dict) else None
        if (
            ent_nbt.get("UnderwaterTnt")
            or ent_nbt.get("underwater_tnt")
            or (raw_bs_tnt is not None and _strip_ns(str(raw_bs_tnt.get("Name") or "")).lower() == "underwater_tnt")
        ):
            ent["underwater_tnt"] = True
    elif short == "falling_block":
        bs = ent_nbt.get("BlockState") if isinstance(ent_nbt.get("BlockState"), dict) else None
        fb = ent_nbt.get("FallingBlock") if isinstance(ent_nbt.get("FallingBlock"), dict) else None
        if bs is not None and bs.get("Name"):
            bname = _strip_ns(str(bs["Name"]))
        elif fb is not None and (fb.get("name") or fb.get("Name")):
            bname = _strip_ns(str(fb.get("name") or fb.get("Name")))
        else:
            bname = "sand"
        ent = {"type": "falling_block", "pos": pos, "vel": vel, "block": bname}
    elif short == "xp_orb":
        ent = {"type": "xp_orb", "pos": pos, "vel": vel}
        raw_xp = ent_nbt.get("Value")
        if raw_xp is None:
            raw_xp = ent_nbt.get("experience value")
        if raw_xp is None:
            raw_xp = ent_nbt.get("value")
        if raw_xp is not None:
            ent["value"] = int(raw_xp)
    elif short in ("potion", "splash_potion", "lingering_potion"):
        item_tag = ent_nbt.get("Item") if isinstance(ent_nbt.get("Item"), dict) else {}
        raw_item_id = _strip_ns(str(item_tag.get("id") or item_tag.get("Name") or "")).lower()
        if short == "lingering_potion" or "lingering" in raw_item_id:
            pot_etype = "lingering_potion"
        else:
            pot_etype = "splash_potion"
        pot_val: Optional[str] = None
        comps_p = item_tag.get("components") if isinstance(item_tag.get("components"), dict) else None
        if comps_p is not None:
            pc = comps_p.get("minecraft:potion_contents") or comps_p.get("potion_contents")
            if isinstance(pc, dict) and pc.get("potion") is not None:
                pot_val = _strip_ns(str(pc["potion"])).lower()
        if pot_val is None and isinstance(item_tag.get("tag"), dict):
            itag = item_tag["tag"]
            if itag.get("Potion") is not None:
                pot_val = _strip_ns(str(itag["Potion"])).lower()
            elif itag.get("potion") is not None:
                pot_val = _strip_ns(str(itag["potion"])).lower()
        if pot_val is None:
            raw_p = ent_nbt.get("Potion") if ent_nbt.get("Potion") is not None else ent_nbt.get("potion")
            if raw_p is not None and str(raw_p).strip():
                pot_val = _strip_ns(str(raw_p)).lower()
        ent = {"type": pot_etype, "pos": pos, "vel": vel}
        if pot_val:
            ent["potion"] = pot_val
        if rot is not None:
            ent["rotation"] = rot
    elif short == "firework_rocket":
        ent = {"type": "firework_rocket", "pos": pos, "vel": vel}
        if "Life" in ent_nbt:
            ent["life"] = int(ent_nbt["Life"])
        if "LifeTime" in ent_nbt:
            ent["lifetime"] = int(ent_nbt["LifeTime"])
        if "ShotAtAngle" in ent_nbt:
            ent["shot_at_angle"] = bool(ent_nbt["ShotAtAngle"])
        fw_item = ent_nbt.get("FireworksItem") if isinstance(ent_nbt.get("FireworksItem"), dict) else (
            ent_nbt.get("Item") if isinstance(ent_nbt.get("Item"), dict) else None
        )
        fd_val: Optional[int] = None
        if isinstance(fw_item, dict):
            fw_comps = fw_item.get("components") if isinstance(fw_item.get("components"), dict) else None
            if fw_comps is not None:
                fw_c = fw_comps.get("minecraft:fireworks") or fw_comps.get("fireworks")
                if isinstance(fw_c, dict) and "flight_duration" in fw_c:
                    fd_val = int(fw_c["flight_duration"])
            if fd_val is None and isinstance(fw_item.get("tag"), dict):
                fw_tag = fw_item["tag"].get("Fireworks")
                if isinstance(fw_tag, dict) and "Flight" in fw_tag:
                    fd_val = int(fw_tag["Flight"])
        if fd_val is None and "Flight" in ent_nbt:
            fd_val = int(ent_nbt["Flight"])
        if fd_val is not None:
            ent["flight_duration"] = fd_val
        if rot is not None:
            ent["rotation"] = rot
    elif short in ("wither_skull", "wither_skull_dangerous"):
        ent = {"type": "wither_skull", "pos": pos, "vel": vel}
        if (
            short == "wither_skull_dangerous"
            or ent_nbt.get("dangerous")
            or ent_nbt.get("charged")
            or ent_nbt.get("Charged")
        ):
            ent["charged"] = True
        if rot is not None:
            ent["rotation"] = rot
    elif short in ("fireball", "large_fireball", "small_fireball"):
        fb_type = "small_fireball" if short == "small_fireball" else "large_fireball"
        ent = {"type": fb_type, "pos": pos, "vel": vel}
        if "ExplosionPower" in ent_nbt:
            ent["explosion_power"] = int(ent_nbt["ExplosionPower"])
        elif "explosion_power" in ent_nbt:
            ent["explosion_power"] = int(ent_nbt["explosion_power"])
        if ent_nbt.get("FireballReflected") or ent_nbt.get("fireball_reflected"):
            ent["fireball_reflected"] = True
        if ("Fire" in ent_nbt and int(ent_nbt["Fire"]) > 0) or bool(ent_nbt.get("on_fire")):
            ent["on_fire"] = True
        if rot is not None:
            ent["rotation"] = rot
    elif short == "dragon_fireball":
        ent = {"type": "dragon_fireball", "pos": pos, "vel": vel}
        if ("Fire" in ent_nbt and int(ent_nbt["Fire"]) > 0) or bool(ent_nbt.get("on_fire")):
            ent["on_fire"] = True
        if rot is not None:
            ent["rotation"] = rot
    elif short == "area_effect_cloud":
        ent = {"type": "area_effect_cloud", "pos": pos, "vel": vel}
        for nbt_k, ent_k in (
            ("Radius", "radius"),
            ("RadiusPerTick", "radius_per_tick"),
            ("RadiusOnUse", "radius_on_use"),
        ):
            if nbt_k in ent_nbt:
                ent[ent_k] = float(ent_nbt[nbt_k])
            elif ent_k in ent_nbt:
                ent[ent_k] = float(ent_nbt[ent_k])
        for nbt_k, ent_k in (
            ("Duration", "duration"),
            ("WaitTime", "wait_time"),
            ("ReapplicationDelay", "reapplication_delay"),
        ):
            if nbt_k in ent_nbt:
                ent[ent_k] = int(ent_nbt[nbt_k])
            elif ent_k in ent_nbt:
                ent[ent_k] = int(ent_nbt[ent_k])
        pc_aec = ent_nbt.get("potion_contents")
        eff_aec: Optional[str] = None
        if isinstance(pc_aec, dict):
            if pc_aec.get("potion") is not None:
                eff_aec = _strip_ns(str(pc_aec["potion"])).lower()
            elif isinstance(pc_aec.get("custom_effects"), list) and pc_aec["custom_effects"]:
                fe = pc_aec["custom_effects"][0]
                if isinstance(fe, dict) and (fe.get("id") or fe.get("effect")):
                    eff_aec = _strip_ns(str(fe.get("id") or fe.get("effect"))).lower()
        if eff_aec is None:
            for pk in ("Potion", "potion", "effect"):
                if ent_nbt.get(pk) is not None and str(ent_nbt[pk]).strip():
                    eff_aec = _strip_ns(str(ent_nbt[pk])).lower()
                    break
        if eff_aec:
            ent["effect"] = eff_aec
        part_raw = ent_nbt.get("Particle") if "Particle" in ent_nbt else ent_nbt.get("particle")
        part_type = ""
        if isinstance(part_raw, dict):
            part_type = _strip_ns(str(part_raw.get("type") or "")).lower()
        elif isinstance(part_raw, str):
            part_type = _strip_ns(part_raw).lower()
        if ent_nbt.get("IsDragonBreath") or ent_nbt.get("is_dragon_breath") or part_type == "dragon_breath":
            ent["is_dragon_breath"] = True
        if rot is not None:
            ent["rotation"] = rot
    elif short == "evoker_fangs":
        ent = {"type": "evoker_fangs", "pos": pos, "vel": vel}
        if "Warmup" in ent_nbt:
            ent["warmup"] = int(ent_nbt["Warmup"])
        elif "warmup" in ent_nbt:
            ent["warmup"] = int(ent_nbt["warmup"])
        if "Life" in ent_nbt:
            ent["life"] = int(ent_nbt["Life"])
        elif "life" in ent_nbt:
            ent["life"] = int(ent_nbt["life"])
        if "OwnerId" in ent_nbt:
            ent["owner_id"] = int(ent_nbt["OwnerId"])
        elif "owner_id" in ent_nbt:
            ent["owner_id"] = int(ent_nbt["owner_id"])
        if rot is not None:
            ent["rotation"] = rot
    elif short == "shulker_bullet":
        ent = {"type": "shulker_bullet", "pos": pos, "vel": vel}
        if "Steps" in ent_nbt:
            ent["steps"] = int(ent_nbt["Steps"])
        elif "steps" in ent_nbt:
            ent["steps"] = int(ent_nbt["steps"])
        if "Dir" in ent_nbt:
            ent["dir"] = int(ent_nbt["Dir"])
        elif "dir" in ent_nbt:
            ent["dir"] = int(ent_nbt["dir"])
        for nbt_k, ent_k in (("TXD", "txd"), ("TYD", "tyd"), ("TZD", "tzd")):
            if nbt_k in ent_nbt:
                ent[ent_k] = float(ent_nbt[nbt_k])
            elif ent_k in ent_nbt:
                ent[ent_k] = float(ent_nbt[ent_k])
        if rot is not None:
            ent["rotation"] = rot
    elif short in ("arrow", "spectral_arrow", "ender_pearl", "wind_charge", "trident", "egg", "snowball", "fishing_bobber", "experience_bottle"):
        is_spec_id = (short == "spectral_arrow")
        norm_proj = "arrow" if is_spec_id else short
        ent = {"type": norm_proj, "pos": pos, "vel": vel}
        if "inGround" in ent_nbt:
            ent["stuck"] = bool(ent_nbt["inGround"])
        fire_on = ("Fire" in ent_nbt and int(ent_nbt["Fire"]) > 0) or bool(ent_nbt.get("arrow_on_fire")) or bool(ent_nbt.get("on_fire"))
        if fire_on:
            if norm_proj == "arrow":
                ent["arrow_on_fire"] = True
            else:
                ent["on_fire"] = True
        if norm_proj == "arrow":
            if is_spec_id or ent_nbt.get("ArrowIsSpectral") or ent_nbt.get("arrow_is_spectral"):
                ent["arrow_is_spectral"] = True
            raw_pierce = ent_nbt.get("PierceLevel")
            if raw_pierce is None:
                raw_pierce = ent_nbt.get("arrow_piercing")
            if raw_pierce is not None and int(raw_pierce) > 0:
                ent["arrow_piercing"] = max(0, min(4, int(raw_pierce)))
            raw_aeff = ent_nbt.get("arrow_effect") or ent_nbt.get("Potion")
            if raw_aeff is None and isinstance(ent_nbt.get("item"), dict):
                ic = ent_nbt["item"].get("components") if isinstance(ent_nbt["item"].get("components"), dict) else {}
                pc = ic.get("minecraft:potion_contents") or ic.get("potion_contents")
                if isinstance(pc, dict):
                    raw_aeff = pc.get("potion")
            if raw_aeff is not None and str(raw_aeff).strip():
                ent["arrow_effect"] = _strip_ns(str(raw_aeff)).lower()
        elif norm_proj == "trident":
            imp_v: Optional[int] = None
            loy_v: Optional[int] = None
            chan_v: bool = bool(ent_nbt.get("TridentChanneling") or ent_nbt.get("trident_channeling") or ent_nbt.get("channeling"))
            if "TridentImpaling" in ent_nbt and int(ent_nbt["TridentImpaling"]) > 0:
                imp_v = int(ent_nbt["TridentImpaling"])
            elif "trident_impaling" in ent_nbt and int(ent_nbt["trident_impaling"]) > 0:
                imp_v = int(ent_nbt["trident_impaling"])
            if "TridentLoyalty" in ent_nbt and int(ent_nbt["TridentLoyalty"]) > 0:
                loy_v = int(ent_nbt["TridentLoyalty"])
            elif "trident_loyalty" in ent_nbt and int(ent_nbt["trident_loyalty"]) > 0:
                loy_v = int(ent_nbt["trident_loyalty"])
            tri_item = ent_nbt.get("item") if isinstance(ent_nbt.get("item"), dict) else (
                ent_nbt.get("Trident") if isinstance(ent_nbt.get("Trident"), dict) else None
            )
            if isinstance(tri_item, dict):
                t_comps = tri_item.get("components") if isinstance(tri_item.get("components"), dict) else {}
                t_ench = t_comps.get("minecraft:enchantments") or t_comps.get("enchantments")
                if isinstance(t_ench, dict):
                    el = t_ench.get("levels") if isinstance(t_ench.get("levels"), dict) else t_ench
                    if isinstance(el, dict):
                        for ek, ev in el.items():
                            ek_s = _strip_ns(str(ek)).lower()
                            if ek_s == "impaling" and imp_v is None and int(ev) > 0:
                                imp_v = int(ev)
                            elif ek_s == "loyalty" and loy_v is None and int(ev) > 0:
                                loy_v = int(ev)
                            elif ek_s == "channeling" and int(ev) > 0:
                                chan_v = True
            if imp_v is not None and imp_v > 0:
                ent["trident_impaling"] = max(0, min(5, imp_v))
            if loy_v is not None and loy_v > 0:
                ent["trident_loyalty"] = max(0, min(3, loy_v))
            if chan_v:
                ent["trident_channeling"] = True
            raw_op = ent_nbt.get("TridentOwnerPos") or ent_nbt.get("trident_owner_pos")
            if isinstance(raw_op, (list, tuple)) and len(raw_op) >= 3:
                ent["trident_owner_pos"] = [float(raw_op[0]) + ox, float(raw_op[1]) + oy, float(raw_op[2]) + oz]
            if ent_nbt.get("TridentReturning") or ent_nbt.get("trident_returning"):
                ent["trident_returning"] = True
            if ent_nbt.get("TridentReturned") or ent_nbt.get("trident_returned"):
                ent["trident_returned"] = True
        elif norm_proj == "fishing_bobber":
            _parse_fishing_nbt(ent_nbt, ent)
        if rot is not None:
            ent["rotation"] = rot
    elif short == "boat" or short.endswith("_boat") or short == "chest_boat" or short.endswith("_chest_boat"):
        is_chest = "chest_boat" in short
        wood = str(ent_nbt.get("Type") or "").strip().lower()
        if not wood:
            wood = short.replace("_chest_boat", "").replace("_boat", "") or "oak"
            if wood in ("boat", "chest"):
                wood = "oak"
        ent = {"type": "chest_boat" if is_chest else "boat", "pos": pos, "vel": vel, "wood": wood}
        items = _parse_nbt_items_list(ent_nbt.get("Items") if "Items" in ent_nbt else ent_nbt.get("ChestItems"))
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
        if short == "snow_golem" and "Pumpkin" in ent_nbt and not bool(ent_nbt["Pumpkin"]):
            ent["sheared"] = True
        if "Age" in ent_nbt and int(ent_nbt["Age"]) < 0:
            ent["baby"] = True
        # HandItems (Java), equipment (Java 1.21.5+), Mainhand/Offhand (Bedrock)
        main_raw: Any = None
        off_raw: Any = None
        hand_items = ent_nbt.get("HandItems")
        if isinstance(hand_items, list):
            if len(hand_items) >= 1 and isinstance(hand_items[0], dict):
                main_raw = hand_items[0]
            if len(hand_items) >= 2 and isinstance(hand_items[1], dict):
                off_raw = hand_items[1]
        if main_raw is None and isinstance(ent_nbt.get("equipment"), dict):
            eq = ent_nbt["equipment"]
            if isinstance(eq.get("mainhand"), dict):
                main_raw = eq["mainhand"]
            if off_raw is None and isinstance(eq.get("offhand"), dict):
                off_raw = eq["offhand"]
        if main_raw is None and "Mainhand" in ent_nbt:
            mh = ent_nbt["Mainhand"]
            if isinstance(mh, list) and mh and isinstance(mh[0], dict):
                main_raw = mh[0]
            elif isinstance(mh, dict):
                main_raw = mh
        if off_raw is None and "Offhand" in ent_nbt:
            oh = ent_nbt["Offhand"]
            if isinstance(oh, list) and oh and isinstance(oh[0], dict):
                off_raw = oh[0]
            elif isinstance(oh, dict):
                off_raw = oh
        if isinstance(main_raw, dict):
            parsed_main = _parse_item_stack_nbt(main_raw, include_slot=False)
            if parsed_main is not None:
                ent["held_item"] = parsed_main
                if short == "allay":
                    ent["allay_held_item"] = parsed_main["item"]
        if isinstance(off_raw, dict):
            parsed_off = _parse_item_stack_nbt(off_raw, include_slot=False)
            if parsed_off is not None:
                ent["offhand_item"] = parsed_off
        mob_inv = _parse_nbt_items_list(ent_nbt.get("Inventory"))
        if mob_inv:
            ent["items"] = mob_inv
        if "Fire" in ent_nbt and int(ent_nbt["Fire"]) > 0:
            ent["on_fire"] = True
        # Armor slots (Java ArmorItems[0..3] = [feet, legs, chest, head], Java 1.21.5 equipment, Bedrock Armor[0..3] = [head, chest, legs, feet])
        mob_armor_4: List[Optional[Dict[str, Any]]] = [None, None, None, None]
        armor_items = ent_nbt.get("ArmorItems")
        if isinstance(armor_items, list):
            for idx_a in range(min(4, len(armor_items))):
                if isinstance(armor_items[idx_a], dict):
                    mob_armor_4[idx_a] = armor_items[idx_a]
        if isinstance(ent_nbt.get("equipment"), dict):
            eq_m = ent_nbt["equipment"]
            for idx_a, eq_k in enumerate(("feet", "legs", "chest", "head")):
                if mob_armor_4[idx_a] is None and isinstance(eq_m.get(eq_k), dict):
                    mob_armor_4[idx_a] = eq_m[eq_k]
        if isinstance(ent_nbt.get("Armor"), list):
            raw_b_arm = ent_nbt["Armor"]
            for b_idx, j_idx in ((0, 3), (1, 2), (2, 1), (3, 0)):
                if mob_armor_4[j_idx] is None and b_idx < len(raw_b_arm) and isinstance(raw_b_arm[b_idx], dict):
                    mob_armor_4[j_idx] = raw_b_arm[b_idx]

        # Feet / boots (slot 0) + Frost Walker enchantment level
        feet_raw = mob_armor_4[0]
        fw_lvl: Optional[int] = None
        if isinstance(feet_raw, dict):
            f_raw_id = feet_raw.get("id") if feet_raw.get("id") is not None else feet_raw.get("Name")
            if f_raw_id is not None and str(f_raw_id).strip():
                ent["boots"] = _strip_ns(str(f_raw_id)).lower()
            f_comps = feet_raw.get("components") if isinstance(feet_raw.get("components"), dict) else {}
            f_ench = f_comps.get("minecraft:enchantments") or f_comps.get("enchantments")
            if isinstance(f_ench, dict):
                e_levels = f_ench.get("levels") if isinstance(f_ench.get("levels"), dict) else f_ench
                if isinstance(e_levels, dict):
                    for ek, ev in e_levels.items():
                        if _strip_ns(str(ek)).lower() == "frost_walker":
                            fw_lvl = max(1, int(ev))
                            break
            if fw_lvl is None and isinstance(feet_raw.get("tag"), dict):
                f_tag = feet_raw["tag"]
                for ench_key in ("Enchantments", "ench"):
                    raw_el = f_tag.get(ench_key)
                    if isinstance(raw_el, list):
                        for e_entry in raw_el:
                            if not isinstance(e_entry, dict):
                                continue
                            eid_v = e_entry.get("id")
                            if (isinstance(eid_v, str) and _strip_ns(eid_v).lower() == "frost_walker") or (
                                isinstance(eid_v, int) and eid_v == 25
                            ):
                                fw_lvl = max(1, int(e_entry.get("lvl", 1)))
                                break
                    if fw_lvl is not None:
                        break
        if "boots" not in ent and ent_nbt.get("boots") is not None and str(ent_nbt["boots"]).strip():
            ent["boots"] = _strip_ns(str(ent_nbt["boots"])).lower()
        if fw_lvl is None:
            raw_fw = ent_nbt.get("FrostWalkerLevel")
            if raw_fw is None:
                raw_fw = ent_nbt.get("frost_walker_level")
            if raw_fw is not None and int(raw_fw) > 0:
                fw_lvl = max(1, int(raw_fw))
        if fw_lvl is not None and fw_lvl > 0:
            ent["frost_walker_level"] = fw_lvl

        # Helmet & helmet_durability (slot 3)
        head_raw = mob_armor_4[3]
        if isinstance(head_raw, dict):
            h_raw_id = head_raw.get("id") if head_raw.get("id") is not None else head_raw.get("Name")
            if h_raw_id is not None and str(h_raw_id).strip():
                h_short = _strip_ns(str(h_raw_id)).lower()
                ent["helmet"] = h_short
                h_comps = head_raw.get("components") if isinstance(head_raw.get("components"), dict) else {}
                h_tag = head_raw.get("tag") if isinstance(head_raw.get("tag"), dict) else {}
                has_dmg = False
                dmg_val = 0
                if "minecraft:damage" in h_comps:
                    dmg_val = int(h_comps["minecraft:damage"])
                    has_dmg = True
                elif "damage" in h_comps:
                    dmg_val = int(h_comps["damage"])
                    has_dmg = True
                elif "Damage" in h_tag:
                    dmg_val = int(h_tag["Damage"])
                    has_dmg = True
                elif "Damage" in head_raw and int(head_raw["Damage"]) > 0:
                    dmg_val = int(head_raw["Damage"])
                    has_dmg = True
                max_d: Optional[int] = None
                if "minecraft:max_damage" in h_comps:
                    max_d = int(h_comps["minecraft:max_damage"])
                elif "max_damage" in h_comps:
                    max_d = int(h_comps["max_damage"])
                elif "MaxDamage" in h_tag:
                    max_d = int(h_tag["MaxDamage"])
                elif h_short in _HELMET_MAX_DURABILITY:
                    max_d = _HELMET_MAX_DURABILITY[h_short]
                if has_dmg and max_d is not None:
                    ent["helmet_durability"] = max(0, max_d - dmg_val)
        if "helmet" not in ent and ent_nbt.get("helmet") is not None and str(ent_nbt["helmet"]).strip():
            ent["helmet"] = _strip_ns(str(ent_nbt["helmet"])).lower()
        if "helmet_durability" not in ent and ent_nbt.get("helmet_durability") is not None:
            ent["helmet_durability"] = max(0, int(ent_nbt["helmet_durability"]))

        # Leather & Gold armor piece counts (Wave 16 Powder Snow freezing, Wave 17 Piglin neutrality)
        leather_cnt = 0
        gold_cnt = 0
        for slot_d in mob_armor_4:
            if isinstance(slot_d, dict):
                s_raw_id = slot_d.get("id") if slot_d.get("id") is not None else slot_d.get("Name")
                if s_raw_id is not None:
                    s_low = _strip_ns(str(s_raw_id)).lower()
                    if s_low.startswith("leather_"):
                        leather_cnt += 1
                    elif s_low.startswith("golden_"):
                        gold_cnt += 1
        raw_lap = ent_nbt.get("LeatherArmorPieces")
        if raw_lap is None:
            raw_lap = ent_nbt.get("leather_armor_pieces")
        if raw_lap is not None and int(raw_lap) > 0:
            ent["leather_armor_pieces"] = max(0, min(4, int(raw_lap)))
        elif leather_cnt > 0:
            ent["leather_armor_pieces"] = leather_cnt
        raw_gap = ent_nbt.get("GoldArmorPieces")
        if raw_gap is None:
            raw_gap = ent_nbt.get("gold_armor_pieces")
        if raw_gap is not None and int(raw_gap) > 0:
            ent["gold_armor_pieces"] = max(0, min(4, int(raw_gap)))
        elif gold_cnt > 0:
            ent["gold_armor_pieces"] = gold_cnt
        # Zombification immunity (Piglin / Piglin Brute / Hoglin)
        if ent_nbt.get("IsImmuneToZombification") or ent_nbt.get("is_immune_to_zombification"):
            ent["is_immune_to_zombification"] = True
        # Active potion effect (Java 1.20.2+ `active_effects`, legacy/Bedrock `ActiveEffects`, or `PotionEffect`)
        # + Wave 18 timed status effects (`levitation_ticks`, `dolphins_grace_ticks`, `fire_resistance_ticks`, `water_breathing_ticks`)
        raw_ae = ent_nbt.get("active_effects")
        if raw_ae is None:
            raw_ae = ent_nbt.get("ActiveEffects")
        eff_id_to_field = {eid: field for eid, field, _tag in _WAVE18_EFFECT_TICK_FIELDS}
        if isinstance(raw_ae, list) and raw_ae:
            first_eff = raw_ae[0]
            if isinstance(first_eff, dict):
                pe_raw = first_eff.get("id") or first_eff.get("Id") or first_eff.get("effect")
                if pe_raw is not None and str(pe_raw).strip() and _strip_ns(str(pe_raw)).lower() != "invisibility":
                    ent["potion_effect"] = _strip_ns(str(pe_raw)).lower()
            for eff_entry in raw_ae:
                if not isinstance(eff_entry, dict):
                    continue
                e_raw = eff_entry.get("id") or eff_entry.get("Id") or eff_entry.get("effect")
                if e_raw is None or not str(e_raw).strip():
                    continue
                e_short = _strip_ns(str(e_raw)).lower()
                if e_short in eff_id_to_field:
                    dur_v = eff_entry.get("duration") if "duration" in eff_entry else eff_entry.get("Duration")
                    if dur_v is not None and int(dur_v) > 0:
                        ent[eff_id_to_field[e_short]] = int(dur_v)
        elif ent_nbt.get("PotionEffect") is not None and str(ent_nbt["PotionEffect"]).strip():
            ent["potion_effect"] = _strip_ns(str(ent_nbt["PotionEffect"])).lower()
        elif ent_nbt.get("potion_effect") is not None and str(ent_nbt["potion_effect"]).strip():
            ent["potion_effect"] = _strip_ns(str(ent_nbt["potion_effect"])).lower()
        for _eid, field_name, nbt_tag_name in _WAVE18_EFFECT_TICK_FIELDS:
            if field_name not in ent:
                raw_tk = ent_nbt.get(nbt_tag_name) if nbt_tag_name in ent_nbt else ent_nbt.get(field_name)
                if raw_tk is not None and int(raw_tk) > 0:
                    ent[field_name] = int(raw_tk)
        # Wave 19 absorption_hp (`AbsorptionAmount`)
        if "AbsorptionAmount" in ent_nbt and float(ent_nbt["AbsorptionAmount"]) > 0.0:
            ent["absorption_hp"] = float(ent_nbt["AbsorptionAmount"])
        elif "absorption_hp" in ent_nbt and float(ent_nbt["absorption_hp"]) > 0.0:
            ent["absorption_hp"] = float(ent_nbt["absorption_hp"])
        # Wave 18 air_lost (drowning / aquatic air supply loss)
        if "AirLost" in ent_nbt and int(ent_nbt["AirLost"]) > 0:
            ent["air_lost"] = int(ent_nbt["AirLost"])
        elif "air_lost" in ent_nbt and int(ent_nbt["air_lost"]) > 0:
            ent["air_lost"] = int(ent_nbt["air_lost"])
        elif "Air" in ent_nbt and int(ent_nbt["Air"]) < 300:
            ent["air_lost"] = max(0, 300 - int(ent_nbt["Air"]))
        # Iron Golem crackiness & Guardian beam ticks
        if ent_nbt.get("Crackiness") is not None and str(ent_nbt["Crackiness"]).strip():
            ent["crackiness"] = str(ent_nbt["Crackiness"]).strip().lower()
        elif ent_nbt.get("crackiness") is not None and str(ent_nbt["crackiness"]).strip():
            ent["crackiness"] = str(ent_nbt["crackiness"]).strip().lower()
        if "GuardianBeamTicks" in ent_nbt and int(ent_nbt["GuardianBeamTicks"]) > 0:
            ent["guardian_beam_ticks"] = int(ent_nbt["GuardianBeamTicks"])
        elif "guardian_beam_ticks" in ent_nbt and int(ent_nbt["guardian_beam_ticks"]) > 0:
            ent["guardian_beam_ticks"] = int(ent_nbt["guardian_beam_ticks"])
        # Wave 20 living mob status / shield ticks
        for nbt_k_w20, ent_k_w20 in (
            ("ShieldRaisedTicks", "shield_raised_ticks"),
            ("ShieldDisabledTicks", "shield_disabled_ticks"),
            ("FatalPoisonTicks", "fatal_poison_ticks"),
            ("HungerTicks", "hunger_ticks"),
            ("MiningFatigueTicks", "mining_fatigue_ticks"),
        ):
            raw_w20 = ent_nbt.get(nbt_k_w20) if nbt_k_w20 in ent_nbt else ent_nbt.get(ent_k_w20)
            if raw_w20 is not None and int(raw_w20) > 0:
                ent[ent_k_w20] = int(raw_w20)
        _parse_wave21_mob_nbt(ent_nbt, short, ent)
        # Mob variant NBT attributes (Creeper, Sheep, Mooshroom, Villager, Copper Golem, Slime/MagmaCube, Frog, Warden, Wither)
        if short == "creeper":
            if ent_nbt.get("powered") or ent_nbt.get("IsPowered"):
                ent["powered"] = True
            if "Fuse" in ent_nbt:
                ent["fuse"] = int(ent_nbt["Fuse"])
            if "ExplosionRadius" in ent_nbt:
                ent["explosion_radius"] = int(ent_nbt["ExplosionRadius"])
            for sw_k in ("CreeperSwell", "creeper_swell", "Swell"):
                if sw_k in ent_nbt and int(ent_nbt[sw_k]) > 0:
                    ent["creeper_swell"] = int(ent_nbt[sw_k])
                    break
            if ent_nbt.get("ignited") or ent_nbt.get("creeper_ignited"):
                ent["creeper_ignited"] = True
        elif short == "goat":
            has_left = True
            has_right = True
            if "HasLeftHorn" in ent_nbt:
                has_left = bool(ent_nbt["HasLeftHorn"])
            elif ent_nbt.get("goat_left_horn_lost"):
                has_left = False
            if "HasRightHorn" in ent_nbt:
                has_right = bool(ent_nbt["HasRightHorn"])
            elif ent_nbt.get("goat_right_horn_lost"):
                has_right = False
            ent["has_left_horn"] = has_left
            ent["has_right_horn"] = has_right
            if not has_left:
                ent["goat_left_horn_lost"] = True
                ent["goat_left_horn"] = False
            if not has_right:
                ent["goat_right_horn_lost"] = True
                ent["goat_right_horn"] = False
            if ent_nbt.get("IsScreamingGoat") or ent_nbt.get("is_screaming_goat") or ent_nbt.get("goat_screaming"):
                ent["is_screaming_goat"] = True
                ent["goat_screaming"] = True
        elif short == "ocelot":
            if ent_nbt.get("Trusting") or ent_nbt.get("trusting"):
                ent["trusting"] = True
        elif short == "pufferfish":
            for pf_k in ("PuffState", "puff_state", "puffer_state"):
                if pf_k in ent_nbt:
                    ps_v = max(0, min(2, int(ent_nbt[pf_k])))
                    ent["puff_state"] = ps_v
                    ent["puffer_state"] = ps_v
                    break
        elif short == "vex":
            for vl_k in ("LifeTicks", "vex_life_ticks"):
                if vl_k in ent_nbt and int(ent_nbt[vl_k]) >= 0:
                    ent["vex_life_ticks"] = int(ent_nbt[vl_k])
                    break
        elif short == "sheep":
            if "Color" in ent_nbt:
                ent["color"] = max(0, min(15, int(ent_nbt["Color"])))
                if ent["color"] > 0:
                    ent["sheep_color"] = ent["color"]
        elif short == "mooshroom":
            if ent_nbt.get("Type") is not None:
                m_var_p = _strip_ns(str(ent_nbt["Type"])).lower()
                ent["variant"] = m_var_p
                if m_var_p == "brown":
                    ent["mooshroom_brown"] = True
            elif "Variant" in ent_nbt:
                is_br = int(ent_nbt["Variant"]) == 1
                ent["variant"] = "brown" if is_br else "red"
                if is_br:
                    ent["mooshroom_brown"] = True
            elif ent_nbt.get("mooshroom_brown"):
                ent["variant"] = "brown"
                ent["mooshroom_brown"] = True
        elif short in ("villager", "zombie_villager"):
            vd = ent_nbt.get("VillagerData")
            if isinstance(vd, dict):
                vd_norm = {
                    "profession": _strip_ns(str(vd.get("profession") or "none")).lower(),
                    "level": int(vd.get("level", 1)),
                    "type": _strip_ns(str(vd.get("type") or "plains")).lower(),
                }
                ent["villager_data"] = vd_norm
                ent["villager_profession"] = vd_norm["profession"]
                if short == "zombie_villager":
                    ent["profession"] = vd_norm["profession"]
            elif ent_nbt.get("villager_profession") is not None and str(ent_nbt["villager_profession"]).strip():
                vp_s = _strip_ns(str(ent_nbt["villager_profession"])).lower()
                ent["villager_profession"] = vp_s
                if short == "zombie_villager":
                    ent["profession"] = vp_s
            if short == "zombie_villager" and "ConversionTime" in ent_nbt and int(ent_nbt["ConversionTime"]) >= 0:
                ent["conversion_time"] = int(ent_nbt["ConversionTime"])
            # Wave 16 Villager workstation_pos (Brain.memories["minecraft:job_site"].value.pos), restocks_today, trade_uses
            ws_raw: Any = None
            brain = ent_nbt.get("Brain")
            if isinstance(brain, dict) and isinstance(brain.get("memories"), dict):
                js = brain["memories"].get("minecraft:job_site") or brain["memories"].get("job_site")
                if isinstance(js, dict):
                    js_val = js.get("value") if isinstance(js.get("value"), dict) else js
                    if isinstance(js_val, dict) and isinstance(js_val.get("pos"), (list, tuple)) and len(js_val["pos"]) >= 3:
                        ws_raw = js_val["pos"]
            if ws_raw is None:
                cand_ws = ent_nbt.get("WorkstationPos") if ent_nbt.get("WorkstationPos") is not None else ent_nbt.get("workstation_pos")
                if isinstance(cand_ws, (list, tuple)) and len(cand_ws) >= 3:
                    ws_raw = cand_ws
            if ws_raw is not None:
                ent["workstation_pos"] = [
                    int(ws_raw[0]) + int(round(ox)),
                    int(ws_raw[1]) + int(round(oy)),
                    int(ws_raw[2]) + int(round(oz)),
                ]
            if "RestocksToday" in ent_nbt:
                ent["restocks_today"] = int(ent_nbt["RestocksToday"])
            elif "restocks_today" in ent_nbt:
                ent["restocks_today"] = int(ent_nbt["restocks_today"])
            tu_val: Optional[int] = None
            offers = ent_nbt.get("Offers")
            if isinstance(offers, dict) and isinstance(offers.get("Recipes"), list) and offers["Recipes"]:
                first_rec = offers["Recipes"][0]
                if isinstance(first_rec, dict) and "uses" in first_rec:
                    tu_val = int(first_rec["uses"])
            if tu_val is None and "TradeUses" in ent_nbt:
                tu_val = int(ent_nbt["TradeUses"])
            elif tu_val is None and "trade_uses" in ent_nbt:
                tu_val = int(ent_nbt["trade_uses"])
            if tu_val is not None:
                ent["trade_uses"] = tu_val
            # Wave 16-17 Villager cured_count (CuredCount / Gossips major_positive)
            cc_val: Optional[int] = None
            if "CuredCount" in ent_nbt and int(ent_nbt["CuredCount"]) > 0:
                cc_val = int(ent_nbt["CuredCount"])
            elif "cured_count" in ent_nbt and int(ent_nbt["cured_count"]) > 0:
                cc_val = int(ent_nbt["cured_count"])
            elif isinstance(ent_nbt.get("Gossips"), list):
                for g_entry in ent_nbt["Gossips"]:
                    if isinstance(g_entry, dict) and str(g_entry.get("Type") or "").strip().lower() == "major_positive":
                        gv = int(g_entry.get("Value", 0))
                        if gv > 0:
                            cc_val = max(1, gv // 20)
                            break
            if cc_val is not None and cc_val > 0:
                ent["cured_count"] = cc_val
        elif short == "copper_golem":
            ox_raw = ent_nbt.get("weather_state")
            if ox_raw is None:
                ox_raw = ent_nbt.get("oxidation")
            if ox_raw is None:
                ox_raw = ent_nbt.get("Oxidation")
            if ox_raw is not None and str(ox_raw).strip():
                ent["oxidation"] = _strip_ns(str(ox_raw)).lower()
        elif short in ("slime", "magma_cube"):
            if "Size" in ent_nbt:
                sz_i = int(ent_nbt["Size"])
                ent["size"] = sz_i
                ent["slime_size"] = sz_i
            elif "slime_size" in ent_nbt:
                sz_i = int(ent_nbt["slime_size"])
                ent["size"] = sz_i
                ent["slime_size"] = sz_i
        elif short == "phantom":
            if "Size" in ent_nbt:
                ent["size"] = int(ent_nbt["Size"])
        elif short == "armadillo":
            arm_st = str(ent_nbt.get("state") or "").strip().lower()
            if arm_st in ("scared", "rolling", "unrolling") or ent_nbt.get("armadillo_rolled") or ent_nbt.get("ArmadilloRolled"):
                ent["armadillo_rolled"] = True
        elif short == "wolf":
            if ent_nbt.get("variant") is not None and str(ent_nbt["variant"]).strip():
                ent["variant"] = _strip_ns(str(ent_nbt["variant"])).lower()
            elif ent_nbt.get("Variant") is not None and str(ent_nbt["Variant"]).strip():
                ent["variant"] = _strip_ns(str(ent_nbt["Variant"])).lower()
        elif short == "axolotl":
            ax_v_int: Optional[int] = None
            ax_v_str: Optional[str] = None
            if ent_nbt.get("axolotl_variant") is not None:
                raw_ax = ent_nbt["axolotl_variant"]
                if isinstance(raw_ax, int) and not isinstance(raw_ax, bool):
                    ax_v_int = max(0, min(4, raw_ax))
                    ax_v_str = _AXOLOTL_VARIANT_FROM_INT.get(ax_v_int, str(ax_v_int))
                else:
                    s_ax = _strip_ns(str(raw_ax)).lower()
                    if s_ax in _AXOLOTL_VARIANT_TO_INT:
                        ax_v_int = _AXOLOTL_VARIANT_TO_INT[s_ax]
                        ax_v_str = s_ax
            if ax_v_int is None and "Variant" in ent_nbt:
                v_raw = ent_nbt["Variant"]
                if isinstance(v_raw, int) and not isinstance(v_raw, bool):
                    ax_v_int = max(0, min(4, v_raw))
                    ax_v_str = _AXOLOTL_VARIANT_FROM_INT.get(ax_v_int, str(ax_v_int))
                else:
                    s_ax = _strip_ns(str(v_raw)).lower()
                    ax_v_str = s_ax
                    if s_ax in _AXOLOTL_VARIANT_TO_INT:
                        ax_v_int = _AXOLOTL_VARIANT_TO_INT[s_ax]
            if ax_v_str is None and ent_nbt.get("variant") is not None and str(ent_nbt["variant"]).strip():
                s_ax = _strip_ns(str(ent_nbt["variant"])).lower()
                ax_v_str = s_ax
                if s_ax in _AXOLOTL_VARIANT_TO_INT:
                    ax_v_int = _AXOLOTL_VARIANT_TO_INT[s_ax]
            if ax_v_str is not None:
                ent["variant"] = ax_v_str
            if ax_v_int is not None:
                ent["axolotl_variant"] = ax_v_int
            if "AxolotlDryTicks" in ent_nbt and int(ent_nbt["AxolotlDryTicks"]) > 0:
                ent["axolotl_dry_ticks"] = int(ent_nbt["AxolotlDryTicks"])
            elif "axolotl_dry_ticks" in ent_nbt and int(ent_nbt["axolotl_dry_ticks"]) > 0:
                ent["axolotl_dry_ticks"] = int(ent_nbt["axolotl_dry_ticks"])
            if "PlayDeadTicks" in ent_nbt and int(ent_nbt["PlayDeadTicks"]) > 0:
                ent["play_dead_ticks"] = int(ent_nbt["PlayDeadTicks"])
            elif "play_dead_ticks" in ent_nbt and int(ent_nbt["play_dead_ticks"]) > 0:
                ent["play_dead_ticks"] = int(ent_nbt["play_dead_ticks"])
        elif short == "allay":
            if ent_nbt.get("AllayDancing") or ent_nbt.get("allay_dancing"):
                ent["allay_dancing"] = True
            raw_adc = ent_nbt.get("DuplicationCooldown") if "DuplicationCooldown" in ent_nbt else ent_nbt.get("allay_duplication_cooldown")
            if raw_adc is not None and int(raw_adc) > 0:
                ent["allay_duplication_cooldown"] = int(raw_adc)
        elif short == "parrot":
            if ent_nbt.get("ParrotTamed") or ent_nbt.get("parrot_tamed") or ent_nbt.get("Tamed") or ent_nbt.get("Owner"):
                ent["parrot_tamed"] = True
            if ent_nbt.get("ParrotDancing") or ent_nbt.get("parrot_dancing"):
                ent["parrot_dancing"] = True
            raw_pmk = ent_nbt.get("ParrotMimicKind") or ent_nbt.get("parrot_mimic_kind")
            if raw_pmk is not None and str(raw_pmk).strip():
                ent["parrot_mimic_kind"] = _strip_ns(str(raw_pmk)).lower()
            if "Variant" in ent_nbt:
                pv_raw = ent_nbt["Variant"]
                if isinstance(pv_raw, int) and not isinstance(pv_raw, bool):
                    ent["variant"] = _PARROT_VARIANT_FROM_INT.get(pv_raw, str(pv_raw))
                else:
                    ent["variant"] = _strip_ns(str(pv_raw)).lower()
            elif ent_nbt.get("variant") is not None and str(ent_nbt["variant"]).strip():
                ent["variant"] = _strip_ns(str(ent_nbt["variant"])).lower()
        elif short == "rabbit":
            raw_rv = None
            for rvk in ("RabbitType", "rabbit_variant", "Variant", "variant"):
                if rvk in ent_nbt and ent_nbt[rvk] is not None:
                    raw_rv = ent_nbt[rvk]
                    break
            if raw_rv is not None:
                if isinstance(raw_rv, int) and not isinstance(raw_rv, bool):
                    rv_i = 99 if raw_rv == 99 else max(0, min(5, raw_rv))
                    ent["rabbit_variant"] = rv_i
                else:
                    rv_s = _strip_ns(str(raw_rv)).lower()
                    if rv_s in _RABBIT_VARIANT_TO_INT:
                        ent["rabbit_variant"] = _RABBIT_VARIANT_TO_INT[rv_s]
                    elif rv_s.isdigit():
                        rv_n = int(rv_s)
                        ent["rabbit_variant"] = 99 if rv_n == 99 else max(0, min(5, rv_n))
            raw_mct = ent_nbt.get("MoreCarrotTicks") if "MoreCarrotTicks" in ent_nbt else ent_nbt.get("rabbit_more_carrot_ticks")
            if raw_mct is not None and int(raw_mct) > 0:
                ent["rabbit_more_carrot_ticks"] = int(raw_mct)
        elif short == "cat":
            if ent_nbt.get("variant") is not None and str(ent_nbt["variant"]).strip():
                ent["variant"] = _strip_ns(str(ent_nbt["variant"])).lower()
            elif "CatType" in ent_nbt:
                ent["variant"] = _CAT_VARIANT_FROM_INT.get(int(ent_nbt["CatType"]), "tabby")
            elif "Variant" in ent_nbt:
                v_raw = ent_nbt["Variant"]
                if isinstance(v_raw, int) and not isinstance(v_raw, bool):
                    ent["variant"] = _CAT_VARIANT_FROM_INT.get(v_raw, "tabby")
                else:
                    ent["variant"] = _strip_ns(str(v_raw)).lower()
        elif short == "fox":
            if ent_nbt.get("Type") is not None and str(ent_nbt["Type"]).strip():
                ent["variant"] = _strip_ns(str(ent_nbt["Type"])).lower()
            elif ent_nbt.get("variant") is not None and str(ent_nbt["variant"]).strip():
                ent["variant"] = _strip_ns(str(ent_nbt["variant"])).lower()
            elif "Variant" in ent_nbt:
                ent["variant"] = "snow" if int(ent_nbt["Variant"]) == 1 else "red"
        elif short == "frog":
            if ent_nbt.get("variant") is not None:
                ent["variant"] = _strip_ns(str(ent_nbt["variant"])).lower()
            elif "Variant" in ent_nbt:
                ent["variant"] = _FROG_VARIANT_FROM_INT.get(int(ent_nbt["Variant"]), "temperate")
            if ent.get("variant") in _FROG_VARIANT_TO_INT:
                ent["frog_variant"] = _FROG_VARIANT_TO_INT[ent["variant"]]
        elif short == "warden":
            if "warden_anger" in ent_nbt:
                ent["warden_anger"] = max(0, min(150, int(ent_nbt["warden_anger"])))
            elif "WardenAnger" in ent_nbt:
                ent["warden_anger"] = max(0, min(150, int(ent_nbt["WardenAnger"])))
            elif "anger" in ent_nbt:
                raw_ang = ent_nbt["anger"]
                if isinstance(raw_ang, dict) and isinstance(raw_ang.get("suspects"), list):
                    max_a = max((int(s.get("anger", 0)) for s in raw_ang["suspects"] if isinstance(s, dict)), default=0)
                    if max_a > 0:
                        ent["warden_anger"] = max(0, min(150, max_a))
                elif isinstance(raw_ang, (int, float)) and not isinstance(raw_ang, bool):
                    ent["warden_anger"] = max(0, min(150, int(raw_ang)))
        elif short == "wither":
            if "Invul" in ent_nbt:
                ent["wither_invuln_ticks"] = max(0, int(ent_nbt["Invul"]))
            elif "wither_invuln_ticks" in ent_nbt:
                ent["wither_invuln_ticks"] = max(0, int(ent_nbt["wither_invuln_ticks"]))
        elif short == "shulker":
            if "Peek" in ent_nbt:
                ent["shulker_peek"] = max(0, min(100, int(ent_nbt["Peek"])))
            elif "ShulkerPeek" in ent_nbt:
                ent["shulker_peek"] = max(0, min(100, int(ent_nbt["ShulkerPeek"])))
            elif "shulker_peek" in ent_nbt:
                ent["shulker_peek"] = max(0, min(100, int(ent_nbt["shulker_peek"])))
        elif short == "strider":
            if ent_nbt.get("Shivering") or ent_nbt.get("IsShivering") or ent_nbt.get("strider_shivering"):
                ent["strider_shivering"] = True
        elif short == "enderman":
            cbs = ent_nbt.get("carriedBlockState")
            if isinstance(cbs, dict) and cbs.get("Name"):
                ent["enderman_held_block"] = _strip_ns(str(cbs["Name"])).lower()
            elif isinstance(ent_nbt.get("carriedBlock"), dict) and (
                ent_nbt["carriedBlock"].get("name") or ent_nbt["carriedBlock"].get("Name")
            ):
                ent["enderman_held_block"] = _strip_ns(
                    str(ent_nbt["carriedBlock"].get("name") or ent_nbt["carriedBlock"].get("Name"))
                ).lower()
            elif ent_nbt.get("enderman_held_block") is not None and str(ent_nbt["enderman_held_block"]).strip():
                ent["enderman_held_block"] = _strip_ns(str(ent_nbt["enderman_held_block"])).lower()
            elif ent_nbt.get("EndermanHeldBlock") is not None and str(ent_nbt["EndermanHeldBlock"]).strip():
                ent["enderman_held_block"] = _strip_ns(str(ent_nbt["EndermanHeldBlock"])).lower()
        elif short == "zombified_piglin":
            raw_zpa = None
            for zpk in ("AngerTime", "Anger", "zombified_piglin_anger", "ZombifiedPiglinAnger"):
                if zpk in ent_nbt:
                    raw_zpa = ent_nbt[zpk]
                    break
            if raw_zpa is not None and int(raw_zpa) > 0:
                ent["zombified_piglin_anger"] = int(raw_zpa)
        if rot is not None:
            ent["rotation"] = rot
    else:
        ent = {"type": short, "pos": pos, "vel": vel}
        if "Fire" in ent_nbt and int(ent_nbt["Fire"]) > 0:
            ent["on_fire"] = True
        if rot is not None:
            ent["rotation"] = rot

    # Common entity NBT metadata across Java & Bedrock
    raw_cname = ent_nbt.get("CustomName")
    if raw_cname is not None and raw_cname != "":
        decoded_cn = _decode_text_component(raw_cname)
        if decoded_cn != "":
            ent["custom_name"] = decoded_cn
            if short == "vindicator" and decoded_cn == "Johnny":
                ent["vindicator_johnny"] = True
    if ent_nbt.get("PersistenceRequired") or ent_nbt.get("Persistent"):
        ent["persistence_required"] = True
    if ent_nbt.get("NoAI"):
        ent["no_ai"] = True
    if ent_nbt.get("Silent"):
        ent["silent"] = True
    if ent_nbt.get("Invulnerable"):
        ent["invulnerable"] = True
    if ent_nbt.get("Glowing"):
        ent["glowing"] = True
    if "GlowingTicks" in ent_nbt and int(ent_nbt["GlowingTicks"]) > 0:
        ent["glowing_ticks"] = int(ent_nbt["GlowingTicks"])
        ent["glowing"] = True
    elif "glowing_ticks" in ent_nbt and int(ent_nbt["glowing_ticks"]) > 0:
        ent["glowing_ticks"] = int(ent_nbt["glowing_ticks"])
        ent["glowing"] = True

    # Recursive Passengers
    raw_pax = ent_nbt.get("Passengers")
    if isinstance(raw_pax, list) and raw_pax:
        parsed_pax: List[Dict[str, Any]] = []
        for p_nbt in raw_pax:
            if isinstance(p_nbt, dict):
                p_ent = _parse_entity_nbt(p_nbt, origin_offset=origin_offset, default_pos=pos)
                if p_ent is not None:
                    parsed_pax.append(p_ent)
        if parsed_pax:
            ent["passengers"] = parsed_pax
            if ent_nbt.get("RSEngineLinkedRiders"):
                ent["linked_riders"] = True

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
    elif etype == "xp_orb":
        mc_id = "minecraft:experience_orb"
    elif etype == "large_fireball":
        mc_id = "minecraft:fireball"
    elif etype == "arrow" and ent.get("arrow_is_spectral"):
        mc_id = "minecraft:spectral_arrow"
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
        if ent.get("item_custom_name") is not None:
            item_st["custom_name"] = ent["item_custom_name"]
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
    elif etype == "armor_stand":
        armor_4 = _coerce_armor_items_4(ent.get("armor_items"))
        if armor_4 is not None:
            comp["ArmorItems"] = nbt_list(
                TAG_COMPOUND,
                [_serialize_item_stack_nbt(st, slot_num=None) if st is not None else {} for st in armor_4],
            )
        hand_2 = _coerce_hand_items_2(ent)
        if hand_2 is not None:
            comp["HandItems"] = nbt_list(
                TAG_COMPOUND,
                [_serialize_item_stack_nbt(st, slot_num=None) if st is not None else {} for st in hand_2],
            )
        if ent.get("show_arms"):
            comp["ShowArms"] = nbt_byte(1)
        if ent.get("no_base_plate"):
            comp["NoBasePlate"] = nbt_byte(1)
        if ent.get("small"):
            comp["Small"] = nbt_byte(1)
        if ent.get("invisible"):
            comp["Invisible"] = nbt_byte(1)
        if ent.get("marker"):
            comp["Marker"] = nbt_byte(1)
        pose_map = _normalize_pose_dict(ent.get("pose"))
        if pose_map:
            comp["Pose"] = {
                pk: nbt_list(TAG_FLOAT, [nbt_float(ang) for ang in angles])
                for pk, angles in pose_map.items()
            }
    elif etype in ("minecart", "hopper_minecart", "chest_minecart", "tnt_minecart", "furnace_minecart", "boat", "chest_boat"):
        items = _extract_entity_items(ent)
        if items:
            nbt_items: List[Dict[str, Any]] = []
            for idx_i, st in enumerate(items):
                nbt_items.append(_serialize_item_stack_nbt(st, slot_num=int(st.get("slot", idx_i))))
            comp["Items"] = nbt_list(TAG_COMPOUND, nbt_items)
        if etype == "tnt_minecart" and ent.get("fuse") is not None:
            comp["TNTFuse"] = nbt_int(int(ent["fuse"]))
        if etype == "furnace_minecart" and ent.get("fuel") is not None:
            comp["Fuel"] = nbt_short(int(ent["fuel"]))
    elif etype == "end_crystal":
        if "show_bottom" in ent:
            comp["ShowBottom"] = nbt_byte(1 if ent["show_bottom"] else 0)
    elif etype == "primed_tnt":
        comp["fuse"] = nbt_short(int(ent.get("fuse", 80)))
        if ent.get("underwater_tnt"):
            comp["UnderwaterTnt"] = nbt_byte(1)
    elif etype == "falling_block":
        bname = str(ent.get("block") or "sand")
        if ":" not in bname:
            bname = f"minecraft:{bname}"
        comp["BlockState"] = {"Name": nbt_str(bname)}
    elif etype == "xp_orb":
        comp["Value"] = nbt_short(int(ent.get("value", 5)))
    elif etype in ("splash_potion", "lingering_potion"):
        pot_name = str(ent.get("potion") or "water").strip().lower()
        if ":" not in pot_name:
            pot_name = f"minecraft:{pot_name}"
        comp["Item"] = {
            "id": nbt_str(f"minecraft:{etype}"),
            "count": nbt_int(1),
            "components": {
                "minecraft:potion_contents": {
                    "potion": nbt_str(pot_name),
                }
            },
        }
    elif etype == "firework_rocket":
        if ent.get("life") is not None:
            comp["Life"] = nbt_int(int(ent["life"]))
        if ent.get("lifetime") is not None:
            comp["LifeTime"] = nbt_int(int(ent["lifetime"]))
        if "shot_at_angle" in ent:
            comp["ShotAtAngle"] = nbt_byte(1 if ent["shot_at_angle"] else 0)
        fd = int(ent.get("flight_duration", 1))
        comp["FireworksItem"] = {
            "id": nbt_str("minecraft:firework_rocket"),
            "count": nbt_int(1),
            "components": {
                "minecraft:fireworks": {
                    "flight_duration": nbt_byte(fd),
                }
            },
        }
    elif etype == "wither_skull":
        if ent.get("charged"):
            comp["dangerous"] = nbt_byte(1)
    elif etype in ("large_fireball", "fireball", "small_fireball"):
        if ent.get("explosion_power") is not None:
            comp["ExplosionPower"] = nbt_byte(max(0, min(127, int(ent["explosion_power"]))))
        if ent.get("fireball_reflected"):
            comp["FireballReflected"] = nbt_byte(1)
        if ent.get("on_fire"):
            fire_raw_fb = ent.get("on_fire")
            comp["Fire"] = nbt_short(100 if fire_raw_fb is True else max(1, int(fire_raw_fb)))
    elif etype == "mob":
        mob_name = _strip_ns(str(ent.get("mob") or "sheep")).lower()
        if ent.get("health") is not None:
            comp["Health"] = nbt_float(float(ent["health"]))
        if ent.get("sheared"):
            if mob_name == "snow_golem":
                comp["Pumpkin"] = nbt_byte(0)
            else:
                comp["Sheared"] = nbt_byte(1)
        elif mob_name == "snow_golem" and "sheared" in ent:
            comp["Pumpkin"] = nbt_byte(1)
        if ent.get("baby") and mob_name != "tadpole":
            comp["Age"] = nbt_int(-24000)
        main_raw = ent.get("held_item")
        if main_raw is None:
            main_raw = ent.get("allay_held_item")
        if main_raw is None and mob_name == "allay":
            main_raw = ent.get("item")
        main_st = _coerce_hand_item_dict(main_raw)
        off_st = _coerce_hand_item_dict(ent.get("offhand_item"))
        if main_st is not None or off_st is not None:
            hand0 = _serialize_item_stack_nbt(main_st, slot_num=None) if main_st is not None else {}
            hand1 = _serialize_item_stack_nbt(off_st, slot_num=None) if off_st is not None else {}
            comp["HandItems"] = nbt_list(TAG_COMPOUND, [hand0, hand1])
        mob_items = _extract_entity_items(ent) if mob_name != "donkey" else []
        if mob_items:
            inv_nbt: List[Dict[str, Any]] = []
            for idx_i, st in enumerate(mob_items):
                inv_nbt.append(_serialize_item_stack_nbt(st, slot_num=int(st.get("slot", idx_i))))
            if inv_nbt:
                comp["Inventory"] = nbt_list(TAG_COMPOUND, inv_nbt)
        fire_raw = ent.get("on_fire")
        if fire_raw:
            fire_ticks = 100 if fire_raw is True else int(fire_raw)
            if fire_ticks > 0:
                comp["Fire"] = nbt_short(fire_ticks)
        # Armor slots (boots -> ArmorItems[0], frost_walker_level -> ArmorItems[0].components, leather/gold_armor_pieces -> ArmorItems[0..3], helmet & durability -> ArmorItems[3])
        armor_j: List[Dict[str, Any]] = [{}, {}, {}, {}]
        has_armor_j = False
        boots_raw = ent.get("boots")
        fw_raw = ent.get("frost_walker_level")
        fw_i = max(0, int(fw_raw)) if fw_raw is not None else 0
        if boots_raw is not None and str(boots_raw).strip():
            b_short = _strip_ns(str(boots_raw)).lower()
            feet_comp: Dict[str, Any] = {"id": nbt_str(f"minecraft:{b_short}"), "count": nbt_int(1)}
            if fw_i > 0:
                feet_comp["components"] = {
                    "minecraft:enchantments": {
                        "levels": {"minecraft:frost_walker": nbt_int(fw_i)}
                    }
                }
            armor_j[0] = feet_comp
            has_armor_j = True
        elif fw_i > 0:
            comp["FrostWalkerLevel"] = nbt_int(fw_i)
        helmet_raw = ent.get("helmet")
        if helmet_raw is not None and str(helmet_raw).strip():
            h_short = _strip_ns(str(helmet_raw)).lower()
            head_comp: Dict[str, Any] = {
                "id": nbt_str(f"minecraft:{h_short}"),
                "count": nbt_int(1),
            }
            if ent.get("helmet_durability") is not None:
                dur = max(0, int(ent["helmet_durability"]))
                max_d = _HELMET_MAX_DURABILITY.get(h_short)
                if max_d is not None and dur <= max_d:
                    head_comp["components"] = {"minecraft:damage": nbt_int(max_d - dur)}
                else:
                    head_comp["components"] = {
                        "minecraft:max_damage": nbt_int(dur),
                        "minecraft:damage": nbt_int(0),
                    }
            armor_j[3] = head_comp
            has_armor_j = True
        lap_raw = ent.get("leather_armor_pieces")
        if lap_raw is not None and int(lap_raw) > 0:
            want_lap = max(0, min(4, int(lap_raw)))
            cur_lap = sum(
                1
                for sl in armor_j
                if sl and _strip_ns(str(sl["id"].value if isinstance(sl.get("id"), NbtTag) else sl.get("id", ""))).lower().startswith("leather_")
            )
            fill_order = (
                (2, "minecraft:leather_chestplate"),
                (1, "minecraft:leather_leggings"),
                (0, "minecraft:leather_boots"),
                (3, "minecraft:leather_helmet"),
            )
            for slot_idx, leather_id in fill_order:
                if cur_lap >= want_lap:
                    break
                if not armor_j[slot_idx]:
                    armor_j[slot_idx] = {"id": nbt_str(leather_id), "count": nbt_int(1)}
                    cur_lap += 1
                    has_armor_j = True
            if cur_lap != want_lap:
                comp["LeatherArmorPieces"] = nbt_int(want_lap)
        gap_raw = ent.get("gold_armor_pieces")
        if gap_raw is not None and int(gap_raw) > 0:
            want_gap = max(0, min(4, int(gap_raw)))
            cur_gap = sum(
                1
                for sl in armor_j
                if sl and _strip_ns(str(sl["id"].value if isinstance(sl.get("id"), NbtTag) else sl.get("id", ""))).lower().startswith("golden_")
            )
            gold_fill_order = (
                (2, "minecraft:golden_chestplate"),
                (1, "minecraft:golden_leggings"),
                (0, "minecraft:golden_boots"),
                (3, "minecraft:golden_helmet"),
            )
            for slot_idx, gold_id in gold_fill_order:
                if cur_gap >= want_gap:
                    break
                if not armor_j[slot_idx]:
                    armor_j[slot_idx] = {"id": nbt_str(gold_id), "count": nbt_int(1)}
                    cur_gap += 1
                    has_armor_j = True
            if cur_gap != want_gap:
                comp["GoldArmorPieces"] = nbt_int(want_gap)
        if has_armor_j:
            comp["ArmorItems"] = nbt_list(TAG_COMPOUND, armor_j)
        if ent.get("is_immune_to_zombification"):
            comp["IsImmuneToZombification"] = nbt_byte(1)
        ae_items_j: List[Dict[str, Any]] = []
        ae_seen_j: Dict[str, int] = {}
        pe_raw = ent.get("potion_effect")
        if isinstance(pe_raw, dict):
            pe_s = _strip_ns(str(pe_raw.get("id") or pe_raw.get("effect") or "")).lower()
            if pe_s:
                ae_seen_j[pe_s] = len(ae_items_j)
                ae_items_j.append(
                    {
                        "id": nbt_str(f"minecraft:{pe_s}"),
                        "amplifier": nbt_byte(int(pe_raw.get("amplifier", 0))),
                        "duration": nbt_int(int(pe_raw.get("duration", 600))),
                    }
                )
        elif pe_raw is not None and str(pe_raw).strip():
            pe_s = _strip_ns(str(pe_raw)).lower()
            ae_seen_j[pe_s] = len(ae_items_j)
            ae_items_j.append(
                {"id": nbt_str(f"minecraft:{pe_s}"), "amplifier": nbt_byte(0), "duration": nbt_int(600)}
            )
        for eff_id, field_name, _nbt_tag in _WAVE18_EFFECT_TICK_FIELDS:
            raw_tk = ent.get(field_name)
            if raw_tk is not None and int(raw_tk) > 0:
                tk_i = int(raw_tk)
                if eff_id in ae_seen_j:
                    ae_items_j[ae_seen_j[eff_id]]["duration"] = nbt_int(tk_i)
                else:
                    ae_seen_j[eff_id] = len(ae_items_j)
                    ae_items_j.append(
                        {"id": nbt_str(f"minecraft:{eff_id}"), "amplifier": nbt_byte(0), "duration": nbt_int(tk_i)}
                    )
        if ae_items_j:
            comp["active_effects"] = nbt_list(TAG_COMPOUND, ae_items_j)
        if ent.get("absorption_hp") is not None and float(ent["absorption_hp"]) > 0.0:
            comp["AbsorptionAmount"] = nbt_float(float(ent["absorption_hp"]))
        if ent.get("air_lost") is not None and int(ent["air_lost"]) > 0:
            al_i = int(ent["air_lost"])
            comp["Air"] = nbt_short(max(-20, 300 - al_i))
            comp["AirLost"] = nbt_int(al_i)
        if ent.get("crackiness") is not None and str(ent["crackiness"]).strip():
            comp["Crackiness"] = nbt_str(str(ent["crackiness"]).strip().lower())
        if ent.get("guardian_beam_ticks") is not None and int(ent["guardian_beam_ticks"]) > 0:
            comp["GuardianBeamTicks"] = nbt_int(max(0, min(255, int(ent["guardian_beam_ticks"]))))
        for ent_k_w20, nbt_k_w20 in (
            ("shield_raised_ticks", "ShieldRaisedTicks"),
            ("shield_disabled_ticks", "ShieldDisabledTicks"),
            ("fatal_poison_ticks", "FatalPoisonTicks"),
            ("hunger_ticks", "HungerTicks"),
            ("mining_fatigue_ticks", "MiningFatigueTicks"),
        ):
            if ent.get(ent_k_w20) is not None and int(ent[ent_k_w20]) > 0:
                comp[nbt_k_w20] = nbt_int(int(ent[ent_k_w20]))
        _serialize_wave21_mob_nbt(ent, mob_name, comp)
        # Mob variant NBT attributes
        if mob_name == "creeper":
            if ent.get("powered") or ent.get("charged"):
                comp["powered"] = nbt_byte(1)
            if ent.get("fuse") is not None:
                comp["Fuse"] = nbt_short(int(ent["fuse"]))
            if ent.get("explosion_radius") is not None:
                comp["ExplosionRadius"] = nbt_byte(int(ent["explosion_radius"]))
            if ent.get("creeper_swell") is not None and int(ent["creeper_swell"]) > 0:
                sw_i = int(ent["creeper_swell"])
                comp["CreeperSwell"] = nbt_int(sw_i)
                comp["Swell"] = nbt_byte(max(0, min(127, sw_i)))
            if ent.get("creeper_ignited"):
                comp["ignited"] = nbt_byte(1)
        elif mob_name == "goat":
            if "has_left_horn" in ent:
                has_l = bool(ent["has_left_horn"])
            elif "goat_left_horn_lost" in ent:
                has_l = not bool(ent["goat_left_horn_lost"])
            else:
                has_l = bool(ent.get("goat_left_horn", True))
            if "has_right_horn" in ent:
                has_r = bool(ent["has_right_horn"])
            elif "goat_right_horn_lost" in ent:
                has_r = not bool(ent["goat_right_horn_lost"])
            else:
                has_r = bool(ent.get("goat_right_horn", True))
            comp["HasLeftHorn"] = nbt_byte(1 if has_l else 0)
            comp["HasRightHorn"] = nbt_byte(1 if has_r else 0)
            if ent.get("is_screaming_goat") or ent.get("goat_screaming"):
                comp["IsScreamingGoat"] = nbt_byte(1)
        elif mob_name == "ocelot":
            if ent.get("trusting"):
                comp["Trusting"] = nbt_byte(1)
        elif mob_name == "pufferfish":
            ps_raw = ent.get("puff_state") if ent.get("puff_state") is not None else ent.get("puffer_state")
            if ps_raw is not None:
                comp["PuffState"] = nbt_int(max(0, min(2, int(ps_raw))))
        elif mob_name == "vex":
            if ent.get("vex_life_ticks") is not None:
                comp["LifeTicks"] = nbt_int(max(0, int(ent["vex_life_ticks"])))
        elif mob_name == "sheep":
            raw_col = ent["color"] if ent.get("color") is not None else ent.get("sheep_color")
            if raw_col is not None:
                col_i = _DYE_COLOR_TO_INT.get(str(raw_col).strip().lower(), 0) if isinstance(raw_col, str) else int(raw_col)
                comp["Color"] = nbt_byte(max(0, min(15, col_i)))
        elif mob_name == "mooshroom":
            m_var = ent.get("variant") or ent.get("mooshroom_type")
            if ent.get("mooshroom_brown") is True:
                m_var = "brown"
            elif m_var is None and "mooshroom_brown" in ent:
                m_var = "brown" if ent["mooshroom_brown"] else "red"
            if m_var is not None and str(m_var).strip():
                comp["Type"] = nbt_str(_strip_ns(str(m_var)).lower())
        elif mob_name in ("villager", "zombie_villager"):
            vd = ent.get("villager_data") if isinstance(ent.get("villager_data"), dict) else None
            if vd is not None or any(k in ent for k in ("profession", "villager_profession", "level", "villager_type")):
                prof = str((vd or {}).get("profession") or ent.get("villager_profession") or ent.get("profession") or "none").strip().lower()
                if ":" not in prof:
                    prof = f"minecraft:{prof}"
                vtype = str((vd or {}).get("type") or ent.get("villager_type") or "plains").strip().lower()
                if ":" not in vtype:
                    vtype = f"minecraft:{vtype}"
                vlvl = int((vd or {}).get("level", ent.get("level", 1)))
                comp["VillagerData"] = {
                    "profession": nbt_str(prof),
                    "level": nbt_int(vlvl),
                    "type": nbt_str(vtype),
                }
            if mob_name == "zombie_villager" and ent.get("conversion_time") is not None:
                comp["ConversionTime"] = nbt_int(int(ent["conversion_time"]))
            ws_pos = ent.get("workstation_pos")
            if isinstance(ws_pos, (list, tuple)) and len(ws_pos) >= 3:
                wx = int(ws_pos[0]) - int(round(ox))
                wy = int(ws_pos[1]) - int(round(oy))
                wz = int(ws_pos[2]) - int(round(oz))
                comp["Brain"] = {
                    "memories": {
                        "minecraft:job_site": {
                            "value": {
                                "dimension": nbt_str("minecraft:overworld"),
                                "pos": nbt_int_array([wx, wy, wz]),
                            }
                        }
                    }
                }
            if ent.get("restocks_today") is not None:
                comp["RestocksToday"] = nbt_int(int(ent["restocks_today"]))
            if ent.get("trade_uses") is not None:
                tu_i = int(ent["trade_uses"])
                comp["Offers"] = {
                    "Recipes": nbt_list(
                        TAG_COMPOUND,
                        [{"uses": nbt_int(tu_i), "maxUses": nbt_int(max(12, tu_i))}],
                    )
                }
            if ent.get("cured_count") is not None and int(ent["cured_count"]) > 0:
                cc_i = int(ent["cured_count"])
                comp["CuredCount"] = nbt_int(cc_i)
                comp["Gossips"] = nbt_list(
                    TAG_COMPOUND,
                    [{"Type": nbt_str("major_positive"), "Value": nbt_int(min(100, cc_i * 20))}],
                )
        elif mob_name == "copper_golem":
            if ent.get("oxidation") is not None and str(ent["oxidation"]).strip():
                comp["weather_state"] = nbt_str(_strip_ns(str(ent["oxidation"])).lower())
        elif mob_name in ("slime", "magma_cube"):
            sz_raw = ent.get("slime_size") if ent.get("slime_size") is not None else ent.get("size")
            if sz_raw is not None:
                comp["Size"] = nbt_int(int(sz_raw))
        elif mob_name == "phantom":
            if ent.get("size") is not None:
                comp["Size"] = nbt_int(int(ent["size"]))
        elif mob_name == "armadillo":
            if ent.get("armadillo_rolled"):
                comp["state"] = nbt_str("scared")
        elif mob_name == "wolf":
            if ent.get("variant") is not None and str(ent["variant"]).strip():
                wv = str(ent["variant"]).strip().lower()
                if ":" not in wv:
                    wv = f"minecraft:{wv}"
                comp["variant"] = nbt_str(wv)
        elif mob_name == "axolotl":
            av_raw = ent.get("axolotl_variant") if ent.get("axolotl_variant") is not None else ent.get("variant")
            if av_raw is not None and str(av_raw).strip():
                if isinstance(av_raw, int) and not isinstance(av_raw, bool):
                    comp["Variant"] = nbt_int(max(0, min(4, av_raw)))
                else:
                    av_s = _strip_ns(str(av_raw)).lower()
                    if av_s in _AXOLOTL_VARIANT_TO_INT:
                        comp["Variant"] = nbt_int(_AXOLOTL_VARIANT_TO_INT[av_s])
                    elif av_s.isdigit():
                        comp["Variant"] = nbt_int(max(0, min(4, int(av_s))))
                    else:
                        comp["variant"] = nbt_str(av_s)
            if ent.get("axolotl_dry_ticks") is not None and int(ent["axolotl_dry_ticks"]) > 0:
                comp["AxolotlDryTicks"] = nbt_int(int(ent["axolotl_dry_ticks"]))
            if ent.get("play_dead_ticks") is not None and int(ent["play_dead_ticks"]) > 0:
                comp["PlayDeadTicks"] = nbt_int(int(ent["play_dead_ticks"]))
        elif mob_name == "allay":
            if ent.get("allay_dancing"):
                comp["AllayDancing"] = nbt_byte(1)
            if ent.get("allay_duplication_cooldown") is not None and int(ent["allay_duplication_cooldown"]) > 0:
                comp["DuplicationCooldown"] = nbt_int(int(ent["allay_duplication_cooldown"]))
        elif mob_name == "parrot":
            if ent.get("parrot_tamed"):
                comp["ParrotTamed"] = nbt_byte(1)
                comp["Tamed"] = nbt_byte(1)
            if ent.get("parrot_dancing"):
                comp["ParrotDancing"] = nbt_byte(1)
            if ent.get("parrot_mimic_kind") is not None and str(ent["parrot_mimic_kind"]).strip():
                comp["ParrotMimicKind"] = nbt_str(_strip_ns(str(ent["parrot_mimic_kind"])).lower())
            if ent.get("variant") is not None and str(ent["variant"]).strip():
                pv_raw = ent["variant"]
                if isinstance(pv_raw, int) and not isinstance(pv_raw, bool):
                    comp["Variant"] = nbt_int(max(0, min(4, pv_raw)))
                else:
                    pv_s = _strip_ns(str(pv_raw)).lower()
                    if pv_s in _PARROT_VARIANT_TO_INT:
                        comp["Variant"] = nbt_int(_PARROT_VARIANT_TO_INT[pv_s])
                    else:
                        comp["variant"] = nbt_str(pv_s)
        elif mob_name == "rabbit":
            rv_raw = ent.get("rabbit_variant") if ent.get("rabbit_variant") is not None else ent.get("variant")
            if rv_raw is not None and str(rv_raw).strip():
                if isinstance(rv_raw, int) and not isinstance(rv_raw, bool):
                    comp["RabbitType"] = nbt_int(99 if rv_raw == 99 else max(0, min(5, rv_raw)))
                else:
                    rv_s = _strip_ns(str(rv_raw)).lower()
                    if rv_s in _RABBIT_VARIANT_TO_INT:
                        comp["RabbitType"] = nbt_int(_RABBIT_VARIANT_TO_INT[rv_s])
                    elif rv_s.isdigit():
                        rv_n = int(rv_s)
                        comp["RabbitType"] = nbt_int(99 if rv_n == 99 else max(0, min(5, rv_n)))
            if ent.get("rabbit_more_carrot_ticks") is not None and int(ent["rabbit_more_carrot_ticks"]) > 0:
                comp["MoreCarrotTicks"] = nbt_int(int(ent["rabbit_more_carrot_ticks"]))
        elif mob_name == "cat":
            if ent.get("variant") is not None and str(ent["variant"]).strip():
                cv = str(ent["variant"]).strip().lower()
                if ":" not in cv:
                    cv = f"minecraft:{cv}"
                comp["variant"] = nbt_str(cv)
        elif mob_name == "fox":
            if ent.get("variant") is not None and str(ent["variant"]).strip():
                comp["Type"] = nbt_str(_strip_ns(str(ent["variant"])).lower())
        elif mob_name == "frog":
            frog_var = ent.get("variant")
            if ent.get("frog_variant") is not None:
                frog_var = _FROG_VARIANT_FROM_INT.get(int(ent["frog_variant"]), "temperate")
            if frog_var is not None and str(frog_var).strip():
                fv = str(frog_var).strip().lower()
                if ":" not in fv:
                    fv = f"minecraft:{fv}"
                comp["variant"] = nbt_str(fv)
        elif mob_name == "warden":
            if ent.get("warden_anger") is not None:
                wa = max(0, min(150, int(ent["warden_anger"])))
                comp["warden_anger"] = nbt_int(wa)
                comp["anger"] = {"suspects": nbt_list(TAG_COMPOUND, [{"anger": nbt_int(wa)}])}
        elif mob_name == "wither":
            if ent.get("wither_invuln_ticks") is not None:
                comp["Invul"] = nbt_int(max(0, int(ent["wither_invuln_ticks"])))
        elif mob_name == "shulker":
            if ent.get("shulker_peek") is not None:
                comp["Peek"] = nbt_byte(max(0, min(100, int(ent["shulker_peek"]))))
        elif mob_name == "strider":
            if ent.get("strider_shivering"):
                comp["Shivering"] = nbt_byte(1)
        elif mob_name == "enderman":
            ehb = ent.get("enderman_held_block")
            if ehb is not None and str(ehb).strip():
                eb_short = _strip_ns(str(ehb)).lower()
                comp["carriedBlockState"] = {"Name": nbt_str(f"minecraft:{eb_short}")}
        elif mob_name == "zombified_piglin":
            if ent.get("zombified_piglin_anger") is not None and int(ent["zombified_piglin_anger"]) > 0:
                comp["AngerTime"] = nbt_int(int(ent["zombified_piglin_anger"]))
    elif etype == "dragon_fireball":
        if ent.get("on_fire"):
            fire_raw_df = ent.get("on_fire")
            comp["Fire"] = nbt_short(100 if fire_raw_df is True else max(1, int(fire_raw_df)))
    elif etype == "area_effect_cloud":
        if ent.get("radius") is not None:
            comp["Radius"] = nbt_float(float(ent["radius"]))
        if ent.get("radius_per_tick") is not None:
            comp["RadiusPerTick"] = nbt_float(float(ent["radius_per_tick"]))
        if ent.get("radius_on_use") is not None:
            comp["RadiusOnUse"] = nbt_float(float(ent["radius_on_use"]))
        if ent.get("duration") is not None:
            comp["Duration"] = nbt_int(int(ent["duration"]))
        if ent.get("wait_time") is not None:
            comp["WaitTime"] = nbt_int(int(ent["wait_time"]))
        if ent.get("reapplication_delay") is not None:
            comp["ReapplicationDelay"] = nbt_int(int(ent["reapplication_delay"]))
        eff_raw = ent.get("effect") or ent.get("potion")
        if eff_raw is None and isinstance(ent.get("potion_contents"), dict):
            eff_raw = ent["potion_contents"].get("potion")
        if eff_raw is not None and str(eff_raw).strip():
            eff_s = _strip_ns(str(eff_raw)).lower()
            eff_mc = f"minecraft:{eff_s}"
            comp["potion_contents"] = {"potion": nbt_str(eff_mc)}
            comp["Potion"] = nbt_str(eff_mc)
        if ent.get("is_dragon_breath"):
            comp["IsDragonBreath"] = nbt_byte(1)
            comp["Particle"] = {"type": nbt_str("minecraft:dragon_breath")}
    elif etype == "evoker_fangs":
        if ent.get("warmup") is not None:
            comp["Warmup"] = nbt_int(int(ent["warmup"]))
        if ent.get("life") is not None:
            comp["Life"] = nbt_int(int(ent["life"]))
        if ent.get("owner_id") is not None:
            comp["OwnerId"] = nbt_int(int(ent["owner_id"]))
    elif etype == "shulker_bullet":
        if ent.get("steps") is not None:
            comp["Steps"] = nbt_int(int(ent["steps"]))
        if ent.get("dir") is not None:
            comp["Dir"] = nbt_int(int(ent["dir"]))
        for ent_k, nbt_k in (("txd", "TXD"), ("tyd", "TYD"), ("tzd", "TZD")):
            if ent.get(ent_k) is not None:
                comp[nbt_k] = nbt_double(float(ent[ent_k]))
    elif etype in ("arrow", "trident", "wind_charge", "fishing_bobber", "ender_pearl", "egg", "snowball", "experience_bottle"):
        if ent.get("stuck"):
            comp["inGround"] = nbt_byte(1)
        if ent.get("arrow_on_fire") or ent.get("on_fire"):
            fire_raw_p = ent.get("arrow_on_fire") if ent.get("arrow_on_fire") is not None else ent.get("on_fire")
            fire_t_p = 100 if fire_raw_p is True else max(1, int(fire_raw_p))
            comp["Fire"] = nbt_short(fire_t_p)
        if etype == "arrow":
            if ent.get("arrow_piercing") is not None and int(ent["arrow_piercing"]) > 0:
                comp["PierceLevel"] = nbt_byte(max(0, min(4, int(ent["arrow_piercing"]))))
            if ent.get("arrow_is_spectral"):
                comp["ArrowIsSpectral"] = nbt_byte(1)
            if ent.get("arrow_effect") is not None and str(ent["arrow_effect"]).strip():
                aeff_s = _strip_ns(str(ent["arrow_effect"])).lower()
                comp["Potion"] = nbt_str(f"minecraft:{aeff_s}")
        elif etype == "trident":
            tri_enchs: Dict[str, Any] = {}
            if ent.get("trident_impaling") is not None and int(ent["trident_impaling"]) > 0:
                ti_v = max(0, min(5, int(ent["trident_impaling"])))
                comp["TridentImpaling"] = nbt_byte(ti_v)
                tri_enchs["minecraft:impaling"] = nbt_int(ti_v)
            if ent.get("trident_loyalty") is not None and int(ent["trident_loyalty"]) > 0:
                tl_v = max(0, min(3, int(ent["trident_loyalty"])))
                comp["TridentLoyalty"] = nbt_byte(tl_v)
                tri_enchs["minecraft:loyalty"] = nbt_int(tl_v)
            if ent.get("trident_channeling") or ent.get("channeling"):
                comp["TridentChanneling"] = nbt_byte(1)
                tri_enchs["minecraft:channeling"] = nbt_int(1)
            if tri_enchs:
                comp["item"] = {
                    "id": nbt_str("minecraft:trident"),
                    "count": nbt_int(1),
                    "components": {"minecraft:enchantments": {"levels": tri_enchs}},
                }
            raw_top = ent.get("trident_owner_pos")
            if isinstance(raw_top, (list, tuple)) and len(raw_top) >= 3:
                comp["TridentOwnerPos"] = nbt_list(
                    TAG_DOUBLE,
                    [nbt_double(float(raw_top[0]) - ox), nbt_double(float(raw_top[1]) - oy), nbt_double(float(raw_top[2]) - oz)],
                )
            if ent.get("trident_returning"):
                comp["TridentReturning"] = nbt_byte(1)
            if ent.get("trident_returned"):
                comp["TridentReturned"] = nbt_byte(1)
        elif etype == "fishing_bobber":
            _serialize_fishing_nbt(ent, comp)

    # Common entity metadata
    cname = ent.get("custom_name")
    if cname is not None and str(cname) != "":
        comp["CustomName"] = nbt_str(json.dumps({"text": str(cname)}))
    if ent.get("persistence_required") or ent.get("persistent"):
        comp["PersistenceRequired"] = nbt_byte(1)
    if ent.get("no_ai"):
        comp["NoAI"] = nbt_byte(1)
    if ent.get("silent"):
        comp["Silent"] = nbt_byte(1)
    if ent.get("invulnerable"):
        comp["Invulnerable"] = nbt_byte(1)
    gt_glow = int(ent.get("glowing_ticks") or 0)
    if ent.get("glowing") or gt_glow > 0:
        comp["Glowing"] = nbt_byte(1)
        if gt_glow > 0:
            comp["GlowingTicks"] = nbt_int(gt_glow)

    # Recursive Passengers
    pax_list = ent.get("passengers")
    if isinstance(pax_list, list) and pax_list:
        pax_nbt: List[Dict[str, Any]] = []
        for pax in pax_list:
            if isinstance(pax, dict):
                pax_in = pax if pax.get("pos") else {**pax, "pos": list(pos_raw)}
                pax_nbt.append(_serialize_entity_nbt(pax_in, offset=offset))
        if pax_nbt:
            comp["Passengers"] = nbt_list(TAG_COMPOUND, pax_nbt)
            if ent.get("linked_riders"):
                comp["RSEngineLinkedRiders"] = nbt_byte(1)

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
    "banner": "minecraft:banner",
    "beacon": "minecraft:beacon",
    "command_block": "minecraft:command_block",
    "repeating_command_block": "minecraft:command_block",
    "chain_command_block": "minecraft:command_block",
    "campfire": "minecraft:campfire",
    "soul_campfire": "minecraft:campfire",
    "spawner": "minecraft:mob_spawner",
    "mob_spawner": "minecraft:mob_spawner",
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
    if s == "banner" or s.endswith("_banner"):
        return "minecraft:banner"
    if s == "command_block" or s.endswith("_command_block"):
        return "minecraft:command_block"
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


def _is_furnace_block(blk: Dict[str, Any]) -> bool:
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw_mc = str(blk.get("_mc_id") or (props.get("_mc_id") if props else None) or "").strip().lower()
    if _strip_ns(raw_mc) in ("furnace", "blast_furnace", "smoker"):
        return True
    t = str(blk.get("type") or "").strip().lower()
    if t in ("furnace", "blast_furnace", "smoker"):
        return True
    return t == "container" and str(blk.get("kind") or "").strip().lower() in ("furnace", "blast_furnace", "smoker")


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


def _is_banner_block(blk: Dict[str, Any]) -> bool:
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw = str(blk.get("_mc_id") or (props.get("_mc_id") if props else None) or blk.get("type") or "").strip().lower()
    s = _strip_ns(raw)
    return s == "banner" or s.endswith("_banner")


def _is_beacon_block(blk: Dict[str, Any]) -> bool:
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw = str(blk.get("_mc_id") or (props.get("_mc_id") if props else None) or blk.get("type") or "").strip().lower()
    return _strip_ns(raw) == "beacon"


def _is_command_block(blk: Dict[str, Any]) -> bool:
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw = str(blk.get("_mc_id") or (props.get("_mc_id") if props else None) or blk.get("type") or "").strip().lower()
    s = _strip_ns(raw)
    return s == "command_block" or s.endswith("_command_block")


def _is_campfire_block(blk: Dict[str, Any]) -> bool:
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw = str(blk.get("_mc_id") or (props.get("_mc_id") if props else None) or blk.get("type") or "").strip().lower()
    s = _strip_ns(raw)
    if s in ("campfire", "soul_campfire"):
        return True
    return s == "container" and str(blk.get("kind") or "").strip().lower() in ("campfire", "soul_campfire")


def _is_spawner_block(blk: Dict[str, Any]) -> bool:
    props = blk.get("props") if isinstance(blk.get("props"), dict) else None
    raw = str(blk.get("_mc_id") or (props.get("_mc_id") if props else None) or blk.get("type") or "").strip().lower()
    return _strip_ns(raw) in ("spawner", "mob_spawner")


def _py_to_nbt_value(val: Any) -> Any:
    """Convert nested plain Python values (dict/list/bool/int/float/str) into typed NbtTag compounds."""
    if isinstance(val, NbtTag):
        return val
    if isinstance(val, dict):
        return {str(k): _py_to_nbt_value(v) for k, v in val.items()}
    if isinstance(val, bool):
        return nbt_byte(1 if val else 0)
    if isinstance(val, int):
        return nbt_int(val)
    if isinstance(val, float):
        return nbt_double(val)
    if isinstance(val, str):
        return nbt_str(val)
    if isinstance(val, (list, tuple)):
        if not val:
            return nbt_list(TAG_END, [])
        if all(isinstance(x, dict) for x in val):
            return nbt_list(TAG_COMPOUND, [_py_to_nbt_value(x) for x in val])
        if all(isinstance(x, str) for x in val):
            return nbt_list(TAG_STRING, [nbt_str(x) for x in val])
        if all(isinstance(x, bool) for x in val):
            return nbt_list(TAG_BYTE, [nbt_byte(1 if x else 0) for x in val])
        if all(isinstance(x, int) and not isinstance(x, bool) for x in val):
            return nbt_list(TAG_INT, [nbt_int(x) for x in val])
        return nbt_list(TAG_DOUBLE, [nbt_double(float(x)) for x in val])
    return nbt_str(str(val))


def _norm_int4_array(raw: Any, default_val: int) -> List[int]:
    vals: List[int] = []
    if isinstance(raw, (list, tuple)):
        for x in raw[:4]:
            try:
                vals.append(int(x))
            except (TypeError, ValueError):
                vals.append(default_val)
    elif isinstance(raw, str) and raw.strip():
        s = raw.strip().strip("[]")
        if s.lower().startswith("i;"):
            s = s[2:]
        for part in s.split(","):
            part = part.strip()
            if part:
                try:
                    vals.append(int(part))
                except ValueError:
                    vals.append(default_val)
    while len(vals) < 4:
        vals.append(default_val)
    return vals[:4]


def _build_campfire_tile_entity_nbt(inv: Optional[Dict[str, Any]], blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    """Build a Minecraft Java 1.21.4 Campfire / Soul Campfire BlockEntity (`Items`, `CookingTimes[4]`, `CookingTotalTimes[4]`)."""
    props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
    items_list: List[Dict[str, Any]] = []
    raw_slots = (inv or {}).get("slots") if isinstance(inv, dict) else None
    if not raw_slots and isinstance(blk.get("campfire_items"), list):
        raw_slots = blk["campfire_items"]
    elif not raw_slots and isinstance(blk.get("items"), list):
        raw_slots = blk["items"]
    for s_idx, st in enumerate(raw_slots or []):
        if st is None:
            continue
        if isinstance(st, str) and st.strip():
            st_d: Dict[str, Any] = {"item": st.strip(), "count": 1, "slot": s_idx}
        elif isinstance(st, dict):
            st_d = st
        else:
            continue
        slot_num = int(st_d.get("slot", s_idx))
        if 0 <= slot_num < 4:
            items_list.append(_serialize_item_stack_nbt(st_d, slot_num=slot_num))
    ct_raw = blk.get("cooking_times", props.get("cooking_times"))
    ctt_raw = blk.get("cooking_total_times", props.get("cooking_total_times"))
    ct_4 = _norm_int4_array(ct_raw, 0)
    ctt_4 = _norm_int4_array(ctt_raw, 600)
    return {
        "id": nbt_str("minecraft:campfire"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
        "Items": nbt_list(TAG_COMPOUND, items_list),
        "CookingTimes": nbt_int_array(ct_4),
        "CookingTotalTimes": nbt_int_array(ctt_4),
    }


def _build_spawner_tile_entity_nbt(blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    """Build a Minecraft Java 1.21.4 Monster Spawner BlockEntity (`SpawnData`, `Delay`, optional rates)."""
    props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
    te: Dict[str, Any] = {
        "id": nbt_str("minecraft:mob_spawner"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
    }
    raw_sd = blk.get("spawn_data") if blk.get("spawn_data") is not None else blk.get("SpawnData")
    raw_mob = blk.get("spawn_mob") or blk.get("mob") or props.get("spawn_mob") or props.get("mob")
    if isinstance(raw_sd, dict):
        if isinstance(raw_sd.get("entity"), dict):
            ent_copy = dict(raw_sd["entity"])
            if ent_copy.get("id") is not None:
                eid = str(ent_copy["id"]).strip().lower()
                ent_copy["id"] = eid if ":" in eid else f"minecraft:{eid}"
            elif raw_mob:
                ms = str(raw_mob).strip().lower()
                ent_copy["id"] = ms if ":" in ms else f"minecraft:{ms}"
            sd_norm = {k: v for k, v in raw_sd.items() if k != "entity"}
            sd_norm["entity"] = ent_copy
            te["SpawnData"] = _py_to_nbt_value(sd_norm)
        elif raw_sd.get("id") is not None:
            ent_copy = dict(raw_sd)
            eid = str(ent_copy["id"]).strip().lower()
            ent_copy["id"] = eid if ":" in eid else f"minecraft:{eid}"
            te["SpawnData"] = {"entity": _py_to_nbt_value(ent_copy)}
        else:
            te["SpawnData"] = _py_to_nbt_value(raw_sd)
    elif raw_mob is not None and str(raw_mob).strip():
        ms = str(raw_mob).strip().lower()
        mob_id = ms if ":" in ms else f"minecraft:{ms}"
        te["SpawnData"] = {"entity": {"id": nbt_str(mob_id)}}

    raw_delay = blk.get("delay")
    if raw_delay is None:
        raw_delay = blk.get("spawner_delay")
    if raw_delay is None:
        raw_delay = blk.get("Delay")
    if raw_delay is None:
        raw_delay = props.get("delay")
    if raw_delay is not None:
        te["Delay"] = nbt_short(int(raw_delay))
    else:
        te["Delay"] = nbt_short(20)

    for py_k, nbt_k in (
        ("spawn_count", "SpawnCount"),
        ("spawn_range", "SpawnRange"),
        ("min_spawn_delay", "MinSpawnDelay"),
        ("max_spawn_delay", "MaxSpawnDelay"),
        ("max_nearby_entities", "MaxNearbyEntities"),
        ("required_player_range", "RequiredPlayerRange"),
    ):
        val = blk.get(py_k)
        if val is None:
            val = blk.get(nbt_k)
        if val is not None:
            te[nbt_k] = nbt_short(int(val))
    return te


def _is_cauldron_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").strip().lower()
    if t in ("cauldron", "water_cauldron", "lava_cauldron", "powder_snow_cauldron", "potion_cauldron"):
        return True
    if t == "container" and str(blk.get("kind") or "").strip().lower() == "cauldron":
        return True
    return False


def _bookshelf_occupied_set(blk: Dict[str, Any], inv: Optional[Dict[str, Any]] = None) -> set:
    """Return occupied slot indices (0..5) for a chiseled_bookshelf from inventory, `occupied_slots`, or blockstate props."""
    if isinstance(inv, dict) and inv.get("slots") is not None:
        return {
            int(st.get("slot", i))
            for i, st in enumerate(inv.get("slots") or [])
            if isinstance(st, dict) and int(st.get("count", 0)) > 0 and 0 <= int(st.get("slot", i)) < 6
        }
    occ: set = set()
    raw_occ = blk.get("occupied_slots")
    if raw_occ is not None:
        if isinstance(raw_occ, int) and not isinstance(raw_occ, bool):
            occ |= {i for i in range(6) if (raw_occ >> i) & 1}
        elif isinstance(raw_occ, (list, tuple, set)):
            occ |= {int(i) for i in raw_occ if 0 <= int(i) < 6}
    props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
    for i in range(6):
        sk = f"slot_{i}_occupied"
        if blk.get(sk) is True or str(blk.get(sk, "")).lower() == "true" or str(props.get(sk, "")).lower() == "true":
            occ.add(i)
    return occ


def _synthesize_bookshelf_inventory(blk: Dict[str, Any], inv: Optional[Dict[str, Any]] = None) -> Optional[Dict[str, Any]]:
    """Ensure every occupied Chiseled Bookshelf slot has a book item stack so Java/WorldEdit/Litematica/Bedrock keep books."""
    existing_slots: List[Dict[str, Any]] = []
    covered: set = set()
    if isinstance(inv, dict) and isinstance(inv.get("slots"), list):
        for i, st in enumerate(inv["slots"]):
            if isinstance(st, dict) and int(st.get("count", 0)) > 0:
                s_idx = int(st.get("slot", i))
                if 0 <= s_idx < 6:
                    existing_slots.append(dict(st, slot=s_idx))
                    covered.add(s_idx)
    occ = set(covered)
    raw_occ = blk.get("occupied_slots")
    if raw_occ is not None:
        if isinstance(raw_occ, int) and not isinstance(raw_occ, bool):
            occ |= {i for i in range(6) if (raw_occ >> i) & 1}
        elif isinstance(raw_occ, (list, tuple, set)):
            occ |= {int(i) for i in raw_occ if 0 <= int(i) < 6}
    props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
    for i in range(6):
        sk = f"slot_{i}_occupied"
        if blk.get(sk) is True or str(blk.get(sk, "")).lower() == "true" or str(props.get(sk, "")).lower() == "true":
            occ.add(i)
    if not occ:
        return inv
    merged_slots = list(existing_slots)
    for i in sorted(occ - covered):
        merged_slots.append({"slot": i, "item": "book", "count": 1, "max_stack": 64})
    merged_slots.sort(key=lambda s: int(s.get("slot", 0)))
    base = dict(inv) if isinstance(inv, dict) else {"size": 6, "is_shulker": False}
    base["size"] = 6
    base["slots"] = merged_slots
    return base


def _lectern_has_book(blk: Dict[str, Any]) -> bool:
    if not _is_lectern_block(blk):
        return False
    if blk.get("has_book") is True:
        return True
    if int(blk.get("signal", 0)) > 0:
        return True
    if blk.get("total_pages") is not None or blk.get("pages") is not None or blk.get("page") is not None:
        return True
    props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
    return str(props.get("has_book", "")).lower() == "true"


def _resolve_lectern_page_and_total(blk: Dict[str, Any]) -> Tuple[int, int]:
    """Resolve exact `(page_index, total_pages)` for a Lectern, preserving custom page counts or falling back to 15 pages."""
    raw_pages = blk.get("total_pages") if blk.get("total_pages") is not None else blk.get("pages")
    raw_page = blk.get("page")
    sig = max(1, min(15, int(blk.get("signal", 1) or 1)))
    if raw_pages is not None:
        total_pages = max(1, int(raw_pages))
        if raw_page is not None:
            page_idx = max(0, min(total_pages - 1, int(raw_page)))
        elif total_pages == 1:
            page_idx = 0
        else:
            page_idx = min(total_pages - 1, max(0, math.ceil(((sig - 1) * (total_pages - 1)) / 14.0)))
        return page_idx, total_pages
    if raw_page is not None:
        page_idx = max(0, int(raw_page))
        total_pages = max(15, page_idx + 1)
        return page_idx, total_pages
    return sig - 1, 15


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
        has_inv = isinstance(inv, dict) and inv.get("slots") is not None
        has_occ_mask = blk.get("occupied_slots") is not None
        has_top_slots = any(f"slot_{i}_occupied" in blk for i in range(6))
        if has_inv or has_occ_mask or has_top_slots:
            nb = dict(blk)
            props = dict(blk.get("props") or {}) if isinstance(blk.get("props"), dict) else {}
            occ = _bookshelf_occupied_set(blk, inv if has_inv else None)
            if blk.get("facing") and "facing" not in props:
                props["facing"] = str(blk["facing"])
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


def _build_banner_tile_entity_nbt(blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    te: Dict[str, Any] = {
        "id": nbt_str("minecraft:banner"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
    }
    raw_pats = blk.get("patterns")
    if isinstance(raw_pats, list):
        pat_list: List[Dict[str, Any]] = []
        for entry in raw_pats:
            if not isinstance(entry, dict):
                continue
            pat_raw = str(entry.get("pattern") or entry.get("Pattern") or "base").strip().lower()
            pat_short = _strip_ns(pat_raw)
            pat_short = _LEGACY_BANNER_CODE_TO_PATTERN.get(pat_short, pat_short)
            pat_id = pat_raw if ":" in pat_raw else f"minecraft:{pat_short}"
            col_raw = entry.get("color", entry.get("Color", "white"))
            if isinstance(col_raw, int) and not isinstance(col_raw, bool):
                col_str = _DYE_COLORS_16[max(0, min(15, col_raw))]
            else:
                col_str = str(col_raw or "white").strip().lower()
            pat_list.append({"pattern": nbt_str(pat_id), "color": nbt_str(col_str)})
        te["patterns"] = nbt_list(TAG_COMPOUND, pat_list)
    if blk.get("custom_name") is not None and str(blk["custom_name"]) != "":
        te["CustomName"] = nbt_str(json.dumps({"text": str(blk["custom_name"])}))
    return te


def _build_beacon_tile_entity_nbt(blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    te: Dict[str, Any] = {
        "id": nbt_str("minecraft:beacon"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
    }
    pri = blk.get("primary_effect")
    if pri is not None and str(pri).strip():
        ps = str(pri).strip().lower()
        te["primary_effect"] = nbt_str(ps if ":" in ps else f"minecraft:{ps}")
    sec = blk.get("secondary_effect")
    if sec is not None and str(sec).strip():
        ss = str(sec).strip().lower()
        te["secondary_effect"] = nbt_str(ss if ":" in ss else f"minecraft:{ss}")
    if blk.get("levels") is not None:
        te["Levels"] = nbt_int(int(blk["levels"]))
    elif blk.get("Levels") is not None:
        te["Levels"] = nbt_int(int(blk["Levels"]))
    return te


def _build_command_block_tile_entity_nbt(blk: Dict[str, Any], rx: int, ry: int, rz: int) -> Dict[str, Any]:
    cmd = blk.get("command") if "command" in blk else blk.get("Command", "")
    auto_v = blk.get("auto", False)
    track_v = blk.get("track_output") if "track_output" in blk else blk.get("TrackOutput", True)
    pow_v = blk.get("powered", False)
    return {
        "id": nbt_str("minecraft:command_block"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
        "Command": nbt_str(str(cmd or "")),
        "auto": nbt_byte(1 if auto_v else 0),
        "TrackOutput": nbt_byte(1 if track_v else 0),
        "powered": nbt_byte(1 if pow_v else 0),
    }


def _build_lectern_tile_entity_nbt(
    signal: int,
    rx: int,
    ry: int,
    rz: int,
    *,
    page: Optional[int] = None,
    pages: Optional[int] = None,
    book_title: Optional[str] = None,
    book_author: Optional[str] = None,
) -> Dict[str, Any]:
    """Build a valid Minecraft Java 1.21.4 Lectern BlockEntity preserving custom `page`/`pages` (or defaulting to 15 pages & Page = signal - 1)."""
    sig = max(1, min(15, int(signal or 1)))
    if pages is not None:
        total_pages = max(1, int(pages))
        if page is not None:
            page_idx = max(0, min(total_pages - 1, int(page)))
        elif total_pages == 1:
            page_idx = 0
        else:
            page_idx = min(total_pages - 1, max(0, math.ceil(((sig - 1) * (total_pages - 1)) / 14.0)))
    elif page is not None:
        page_idx = max(0, int(page))
        total_pages = max(15, page_idx + 1)
    else:
        total_pages = 15
        page_idx = sig - 1
    page_entries = [{"raw": nbt_str(f"Page {i + 1}")} for i in range(total_pages)]
    title_str = str(book_title) if book_title else "Signal"
    author_str = str(book_author) if book_author else "RSEngineMC"
    book_nbt: Dict[str, Any] = {
        "id": nbt_str("minecraft:written_book"),
        "count": nbt_int(1),
        "components": {
            "minecraft:written_book_content": {
                "title": {"raw": nbt_str(title_str)},
                "author": nbt_str(author_str),
                "pages": nbt_list(TAG_COMPOUND, page_entries),
            }
        },
    }
    return {
        "id": nbt_str("minecraft:lectern"),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
        "Book": book_nbt,
        "Page": nbt_int(page_idx),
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
    if _lectern_has_book(blk):
        page_idx, total_pages = _resolve_lectern_page_and_total(blk)
        return _build_lectern_tile_entity_nbt(
            int(blk.get("signal", 1) or 1),
            rx,
            ry,
            rz,
            page=page_idx,
            pages=total_pages,
            book_title=blk.get("book_title"),
            book_author=blk.get("book_author"),
        )
    if _is_sign_block(blk):
        return _build_sign_tile_entity_nbt(blk, rx, ry, rz)
    if _is_jukebox_block(blk):
        return _build_jukebox_tile_entity_nbt(inv, blk, rx, ry, rz)
    if _is_decorated_pot_block(blk):
        return _build_decorated_pot_tile_entity_nbt(inv, blk, rx, ry, rz)
    if _is_beehive_block(blk):
        return _build_beehive_tile_entity_nbt(blk, rx, ry, rz)
    if _is_banner_block(blk):
        return _build_banner_tile_entity_nbt(blk, rx, ry, rz)
    if _is_beacon_block(blk):
        return _build_beacon_tile_entity_nbt(blk, rx, ry, rz)
    if _is_command_block(blk):
        return _build_command_block_tile_entity_nbt(blk, rx, ry, rz)
    if _is_campfire_block(blk):
        return _build_campfire_tile_entity_nbt(inv, blk, rx, ry, rz)
    if _is_spawner_block(blk):
        return _build_spawner_tile_entity_nbt(blk, rx, ry, rz)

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
    elif te_id in ("minecraft:furnace", "minecraft:blast_furnace", "minecraft:smoker") or _is_furnace_block(blk):
        props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        burn_t = blk.get("burn_time", props.get("burn_time"))
        cook_t = blk.get("cook_time", props.get("cook_time"))
        if burn_t is not None:
            te["BurnTime"] = nbt_short(int(burn_t))
        if cook_t is not None:
            te["CookTime"] = nbt_short(int(cook_t))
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

        # 1. Lectern with signal > 0, has_book=true, or explicit page/pages exports lossless Book + Page
        if _is_lectern_block(blk):
            if _lectern_has_book(blk):
                page_idx, total_pages = _resolve_lectern_page_and_total(blk)
                collected.append(
                    (
                        rel,
                        _build_lectern_tile_entity_nbt(
                            int(blk.get("signal", 1) or 1),
                            rx,
                            ry,
                            rz,
                            page=page_idx,
                            pages=total_pages,
                            book_title=blk.get("book_title"),
                            book_author=blk.get("book_author"),
                        ),
                    )
                )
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

        # 5b. Banner with patterns or custom_name
        if _is_banner_block(blk):
            if blk.get("patterns") is not None or blk.get("custom_name") is not None:
                collected.append((rel, _build_banner_tile_entity_nbt(blk, rx, ry, rz)))
            continue

        # 5c. Beacon with primary_effect / secondary_effect / levels
        if _is_beacon_block(blk):
            if (
                blk.get("primary_effect") is not None
                or blk.get("secondary_effect") is not None
                or blk.get("levels") is not None
                or blk.get("Levels") is not None
            ):
                collected.append((rel, _build_beacon_tile_entity_nbt(blk, rx, ry, rz)))
            continue

        # 5d. CommandBlock (Command / auto / TrackOutput / powered)
        if _is_command_block(blk):
            if any(k in blk for k in ("command", "Command", "auto", "track_output", "TrackOutput", "powered")):
                collected.append((rel, _build_command_block_tile_entity_nbt(blk, rx, ry, rz)))
            continue

        # 5e. Campfire / Soul Campfire (Items / CookingTimes[4] / CookingTotalTimes[4])
        if _is_campfire_block(blk):
            props_cf = blk.get("props") if isinstance(blk.get("props"), dict) else {}
            has_cf_meta = (
                blk.get("cooking_times") is not None
                or blk.get("cooking_total_times") is not None
                or props_cf.get("cooking_times") is not None
                or props_cf.get("cooking_total_times") is not None
                or isinstance(blk.get("campfire_items"), list)
                or isinstance(blk.get("items"), list)
            )
            if (inv is not None and inv.get("slots")) or has_cf_meta:
                collected.append((rel, _build_campfire_tile_entity_nbt(inv, blk, rx, ry, rz)))
            continue

        # 5f. Monster Spawner (`SpawnData`, `Delay`, optional rates)
        if _is_spawner_block(blk):
            props_sp = blk.get("props") if isinstance(blk.get("props"), dict) else {}
            has_sp_meta = any(
                k in blk
                for k in (
                    "spawn_mob",
                    "spawn_data",
                    "SpawnData",
                    "mob",
                    "delay",
                    "spawner_delay",
                    "Delay",
                    "spawn_count",
                    "spawn_range",
                    "min_spawn_delay",
                    "max_spawn_delay",
                    "max_nearby_entities",
                    "required_player_range",
                )
            ) or any(k in props_sp for k in ("spawn_mob", "mob", "delay"))
            if has_sp_meta:
                collected.append((rel, _build_spawner_tile_entity_nbt(blk, rx, ry, rz)))
            continue

        # 5g. Potion Cauldron metadata (Bedrock/Wave 19 lossless Potion + FillLevel)
        if _is_cauldron_block(blk):
            props_pc = blk.get("props") if isinstance(blk.get("props"), dict) else {}
            pot_val = blk.get("potion") or props_pc.get("potion")
            if pot_val is not None and str(pot_val).strip():
                pot_short = _strip_ns(str(pot_val)).lower()
                lvl_pc = max(1, min(3, int(blk.get("level", blk.get("signal", props_pc.get("level", 1))) or 1)))
                collected.append(
                    (
                        rel,
                        {
                            "id": nbt_str("minecraft:cauldron"),
                            "x": nbt_int(rx),
                            "y": nbt_int(ry),
                            "z": nbt_int(rz),
                            "Potion": nbt_str(f"minecraft:{pot_short}"),
                            "FillLevel": nbt_int(lvl_pc),
                        },
                    )
                )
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

        # 7. Chiseled Bookshelf (Items / occupied_slots placeholder books / last_interacted_slot)
        if _is_chiseled_bookshelf_block(blk):
            props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
            has_last = blk.get("last_interacted_slot") is not None or props.get("last_interacted_slot") is not None
            eff_inv = _synthesize_bookshelf_inventory(blk, inv)
            if (eff_inv is not None and eff_inv.get("slots")) or has_last:
                collected.append((rel, _build_tile_entity_nbt(eff_inv, blk, rx, ry, rz)))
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

        # 8b. Furnace / Blast Furnace / Smoker (Items / BurnTime / CookTime)
        if _is_furnace_block(blk):
            props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
            has_fmeta = (
                blk.get("burn_time") is not None
                or blk.get("cook_time") is not None
                or props.get("burn_time") is not None
                or props.get("cook_time") is not None
            )
            eff_inv = inv
            if eff_inv is None or not (eff_inv.get("slots")):
                synth = _synthesize_shorthand_inventory(blk)
                if synth is not None:
                    eff_inv = {**(eff_inv or {}), **synth}
            if (eff_inv is not None and eff_inv.get("slots")) or has_fmeta:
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
    # 1. Lectern page -> comparator signal (1..15) + lossless page/pages/title/author preservation
    if _is_lectern_block(blk):
        page = int(te.get("Page", 0))
        book = te.get("Book")
        if isinstance(book, dict):
            # Support 1.20.5+ components written_book_content / writable_book_content AND legacy tag.pages
            pages_list = None
            book_title = ""
            book_author = ""
            comps = book.get("components")
            if isinstance(comps, dict):
                wbc = comps.get("minecraft:written_book_content") or comps.get("written_book_content")
                if isinstance(wbc, dict):
                    if isinstance(wbc.get("pages"), list):
                        pages_list = wbc["pages"]
                    if wbc.get("title") is not None:
                        book_title = _decode_text_component(wbc.get("title"))
                    if wbc.get("author") is not None:
                        book_author = str(wbc.get("author"))
                if pages_list is None:
                    wrc = comps.get("minecraft:writable_book_content") or comps.get("writable_book_content")
                    if isinstance(wrc, dict) and isinstance(wrc.get("pages"), list):
                        pages_list = wrc["pages"]
            if isinstance(book.get("tag"), dict):
                btag = book["tag"]
                if pages_list is None and isinstance(btag.get("pages"), list):
                    pages_list = btag["pages"]
                if not book_title and btag.get("title") is not None:
                    book_title = _decode_text_component(btag.get("title"))
                if not book_author and btag.get("author") is not None:
                    book_author = str(btag.get("author"))
            blk["page"] = page
            blk["has_book"] = True
            if pages_list is not None:
                total_pages = max(1, len(pages_list))
                blk["pages"] = total_pages
                blk["total_pages"] = total_pages
                if total_pages > 1:
                    sig = int(math.floor((page / float(total_pages - 1)) * 14.0)) + 1
                    blk["signal"] = max(1, min(15, sig))
                else:
                    blk["signal"] = 15
            else:
                blk["signal"] = max(1, min(15, page + 1))
            if book_title:
                blk["book_title"] = book_title
            if book_author:
                blk["book_author"] = book_author
            props_l = blk.setdefault("props", {})
            props_l["has_book"] = "true"
        else:
            blk["signal"] = 0
            blk["has_book"] = False
        return None

    # 1b. Potion Cauldron BlockEntity metadata (Potion / FillLevel)
    if _is_cauldron_block(blk):
        pot_raw = te.get("Potion") if te.get("Potion") is not None else te.get("potion")
        if pot_raw is not None and str(pot_raw).strip():
            pot_s = _strip_ns(str(pot_raw)).lower()
            blk["potion"] = pot_s
            blk["_mc_id"] = "potion_cauldron"
            lvl_raw = te.get("FillLevel") if "FillLevel" in te else te.get("level")
            if lvl_raw is not None:
                lvl_i = max(1, min(3, int(lvl_raw)))
                blk["level"] = lvl_i
                blk["signal"] = lvl_i
            props_pc = blk.setdefault("props", {})
            props_pc["potion"] = pot_s
            if "level" in blk:
                props_pc["level"] = str(blk["level"])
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

    # 5b. Banner (1.21+ `patterns` OR legacy/Bedrock `Patterns`)
    if _is_banner_block(blk):
        raw_pats = te.get("patterns") if isinstance(te.get("patterns"), list) else te.get("Patterns")
        if isinstance(raw_pats, list):
            norm_pats: List[Dict[str, str]] = []
            for p_entry in raw_pats:
                if not isinstance(p_entry, dict):
                    continue
                if "pattern" in p_entry:
                    p_name = _strip_ns(str(p_entry["pattern"])).lower()
                    p_name = _LEGACY_BANNER_CODE_TO_PATTERN.get(p_name, p_name)
                elif "Pattern" in p_entry:
                    raw_code = _strip_ns(str(p_entry["Pattern"])).lower()
                    p_name = _LEGACY_BANNER_CODE_TO_PATTERN.get(raw_code, raw_code)
                else:
                    continue
                if "color" in p_entry:
                    c_raw = p_entry["color"]
                    c_name = _DYE_COLORS_16[max(0, min(15, int(c_raw)))] if isinstance(c_raw, int) else str(c_raw).strip().lower()
                elif "Color" in p_entry:
                    c_raw = p_entry["Color"]
                    c_name = _DYE_COLORS_16[max(0, min(15, int(c_raw)))] if isinstance(c_raw, int) else str(c_raw).strip().lower()
                else:
                    c_name = "white"
                norm_pats.append({"pattern": p_name, "color": c_name})
            blk["patterns"] = norm_pats
        raw_bcn = te.get("CustomName")
        if raw_bcn is not None and raw_bcn != "":
            dec_bcn = _decode_text_component(raw_bcn)
            if dec_bcn:
                blk["custom_name"] = dec_bcn
        return None

    # 5c. Beacon (`primary_effect`, `secondary_effect`, `Levels` + legacy `Primary`/`Secondary`)
    if _is_beacon_block(blk):
        pri_raw = te.get("primary_effect")
        if pri_raw is not None and str(pri_raw).strip():
            blk["primary_effect"] = _strip_ns(str(pri_raw)).lower()
        elif "Primary" in te or "primary" in te:
            pid = int(te.get("Primary", te.get("primary", -1)))
            if pid in _BEACON_EFFECT_ID_TO_NAME:
                blk["primary_effect"] = _BEACON_EFFECT_ID_TO_NAME[pid]
        sec_raw = te.get("secondary_effect")
        if sec_raw is not None and str(sec_raw).strip():
            blk["secondary_effect"] = _strip_ns(str(sec_raw)).lower()
        elif "Secondary" in te or "secondary" in te:
            sid = int(te.get("Secondary", te.get("secondary", -1)))
            if sid in _BEACON_EFFECT_ID_TO_NAME:
                blk["secondary_effect"] = _BEACON_EFFECT_ID_TO_NAME[sid]
        if "Levels" in te:
            blk["levels"] = int(te["Levels"])
        elif "levels" in te:
            blk["levels"] = int(te["levels"])
        return None

    # 5d. CommandBlock (`Command`, `auto`, `TrackOutput`, `powered`)
    if _is_command_block(blk):
        if "Command" in te:
            blk["command"] = str(te["Command"])
        if "auto" in te:
            blk["auto"] = bool(te["auto"])
        if "TrackOutput" in te:
            blk["track_output"] = bool(te["TrackOutput"])
        if "powered" in te:
            blk["powered"] = bool(te["powered"])
        return None

    # 5e. Monster Spawner (`SpawnData`, `Delay`, optional rates)
    if _is_spawner_block(blk):
        sd = te.get("SpawnData")
        if isinstance(sd, dict):
            ent_d = sd.get("entity") if isinstance(sd.get("entity"), dict) else sd
            if isinstance(ent_d, dict) and ent_d.get("id"):
                raw_eid = str(ent_d["id"]).strip().lower()
                mob_short = _strip_ns(raw_eid)
                blk["spawn_mob"] = mob_short
                norm_ent_d = dict(ent_d)
                norm_ent_d["id"] = raw_eid if ":" in raw_eid else f"minecraft:{mob_short}"
                if isinstance(sd.get("entity"), dict):
                    norm_sd = {k: v for k, v in sd.items() if k != "entity"}
                    norm_sd["entity"] = norm_ent_d
                    blk["spawn_data"] = norm_sd
                else:
                    blk["spawn_data"] = {"entity": norm_ent_d}
            else:
                blk["spawn_data"] = dict(sd)
        elif te.get("EntityId") or te.get("EntityIdentifier"):
            raw_eid = str(te.get("EntityId") or te.get("EntityIdentifier")).strip().lower()
            mob_short = _strip_ns(raw_eid)
            blk["spawn_mob"] = mob_short
            blk["spawn_data"] = {"entity": {"id": f"minecraft:{mob_short}"}}
        if "Delay" in te:
            blk["delay"] = int(te["Delay"])
        for py_k, nbt_k in (
            ("spawn_count", "SpawnCount"),
            ("spawn_range", "SpawnRange"),
            ("min_spawn_delay", "MinSpawnDelay"),
            ("max_spawn_delay", "MaxSpawnDelay"),
            ("max_nearby_entities", "MaxNearbyEntities"),
            ("required_player_range", "RequiredPlayerRange"),
        ):
            if nbt_k in te:
                blk[py_k] = int(te[nbt_k])
        return None

    # 5f. Campfire / Soul Campfire (`CookingTimes` IntArray[4], `CookingTotalTimes` IntArray[4], `Items`)
    if _is_campfire_block(blk):
        if "CookingTimes" in te:
            blk["cooking_times"] = _norm_int4_array(te.get("CookingTimes"), 0)
        if "CookingTotalTimes" in te:
            blk["cooking_total_times"] = _norm_int4_array(te.get("CookingTotalTimes"), 600)

    # 6. Brewing Stand metadata (BrewTime + Fuel)
    is_brewing = _is_brewing_stand_block(blk)
    if is_brewing:
        if "BrewTime" in te:
            blk["brew_time"] = int(te["BrewTime"])
        if "Fuel" in te:
            blk["fuel"] = int(te["Fuel"])

    # 6b. Furnace / Blast Furnace / Smoker metadata (BurnTime + CookTime)
    if _is_furnace_block(blk):
        if "BurnTime" in te:
            blk["burn_time"] = int(te["BurnTime"])
        elif "lit_time_remaining" in te:
            blk["burn_time"] = int(te["lit_time_remaining"])
        if "CookTime" in te:
            blk["cook_time"] = int(te["CookTime"])
        elif "cooking_time_spent" in te:
            blk["cook_time"] = int(te["cooking_time_spent"])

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
        blk["occupied_slots"] = sum(1 << i for i in occ_s if 0 <= i < 6)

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
    """Load any Litematica `.litematic` file into an RSEngineMC circuit dictionary.

    Handles positive and negative `Size` regions (normalizing blocks, TileEntities, and Entities
    so none shift out of bounds) as well as entity-only / 0-block schematics safely.
    """
    p = Path(path)
    _, root = read_nbt_bytes(p.read_bytes())
    meta = root.get("Metadata", {}) if isinstance(root.get("Metadata"), dict) else {}
    name = str(meta.get("Name") or p.stem)
    regions = root.get("Regions", {})
    if not isinstance(regions, dict) or not regions:
        raise ValueError(f"No Regions found in Litematica file: {p}")

    block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    inventories_by_pos: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    waterlogged_set: set = set()
    entities: List[Dict[str, Any]] = []
    pending_block_ticks_raw: List[Dict[str, Any]] = []
    pending_fluid_ticks_raw: List[Dict[str, Any]] = []
    seen_block_ticks: set = set()
    seen_fluid_ticks: set = set()
    region_origins: List[Tuple[int, int, int]] = []
    region_meta: List[Tuple[str, int, int, int, int, int, int]] = []

    for reg_name, reg in regions.items():
        if not isinstance(reg, dict):
            continue
        pos_nbt = reg.get("Position", {"x": 0, "y": 0, "z": 0})
        size_nbt = reg.get("Size", {"x": 0, "y": 0, "z": 0})
        px, py, pz = int(pos_nbt.get("x", 0)), int(pos_nbt.get("y", 0)), int(pos_nbt.get("z", 0))
        sx, sy, sz = int(size_nbt.get("x", 0)), int(size_nbt.get("y", 0)), int(size_nbt.get("z", 0))
        ax, ay, az = abs(sx), abs(sy), abs(sz)

        # Handle Litematica negative region sizes cleanly: min-corner of the region in schematic space
        ox = px + (sx + 1 if sx < 0 else 0)
        oy = py + (sy + 1 if sy < 0 else 0)
        oz = pz + (sz + 1 if sz < 0 else 0)
        region_origins.append((ox, oy, oz))
        region_meta.append((str(reg_name), ox, oy, oz, ax, ay, az))

        palette = reg.get("BlockStatePalette", [])
        if ax > 0 and ay > 0 and az > 0 and palette:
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
                                inventories_by_pos.pop((wx, wy, wz), None)
                                if blk.get("waterlogged") is True:
                                    waterlogged_set.add((wx, wy, wz))
                                else:
                                    waterlogged_set.discard((wx, wy, wz))

        def _in_reg_block(cx: int, cy: int, cz: int) -> bool:
            if ax == 0 or ay == 0 or az == 0:
                return True
            return (ox <= cx < ox + ax) and (oy <= cy < oy + ay) and (oz <= cz < oz + az)

        def _resolve_te_pos(raw_tx: int, raw_ty: int, raw_tz: int) -> Tuple[int, int, int]:
            # Support min-corner-relative [0..ax-1], Position-relative (negative coords when Size<0), and world-absolute TEs
            candidates = [
                (ox + raw_tx, oy + raw_ty, oz + raw_tz),
                (px + raw_tx, py + raw_ty, pz + raw_tz),
                (raw_tx, raw_ty, raw_tz),
            ]
            # Prefer in-bounds candidate that matches a known block in block_map
            for cx, cy, cz in candidates:
                if _in_reg_block(cx, cy, cz) and (cx, cy, cz) in block_map:
                    return (cx, cy, cz)
            # Fall back to first candidate inside region bounds
            for cx, cy, cz in candidates:
                if _in_reg_block(cx, cy, cz):
                    return (cx, cy, cz)
            return candidates[0]

        def _resolve_entity_offset(raw_pos: Any) -> Tuple[float, float, float]:
            if not isinstance(raw_pos, (list, tuple)) or len(raw_pos) < 3:
                return (float(ox), float(oy), float(oz))
            if ax == 0 or ay == 0 or az == 0:
                return (float(ox), float(oy), float(oz))
            ex, ey, ez = float(raw_pos[0]), float(raw_pos[1]), float(raw_pos[2])
            for off_x, off_y, off_z in (
                (float(ox), float(oy), float(oz)),
                (float(px), float(py), float(pz)),
                (float(px + (1 if sx < 0 else 0)), float(py + (1 if sy < 0 else 0)), float(pz + (1 if sz < 0 else 0))),
                (0.0, 0.0, 0.0),
            ):
                wx, wy, wz = ex + off_x, ey + off_y, ez + off_z
                if (
                    (ox - 0.5 <= wx <= ox + ax + 0.5)
                    and (oy - 0.5 <= wy <= oy + ay + 0.5)
                    and (oz - 0.5 <= wz <= oz + az + 0.5)
                ):
                    return (off_x, off_y, off_z)
            return (float(ox), float(oy), float(oz))

        # Parse TileEntities (inventories, lectern pages, signs, banners, beacons, command_blocks, etc.)
        # Deduplicate overlapping regions by world (tx, ty, tz) so later regions cleanly replace earlier ones
        for te in reg.get("TileEntities", []) or []:
            if not isinstance(te, dict):
                continue
            tx, ty, tz = _resolve_te_pos(int(te.get("x", 0)), int(te.get("y", 0)), int(te.get("z", 0)))
            blk = block_map.get((tx, ty, tz))
            if blk is not None:
                inv = _extract_inventory_from_nbt(te, blk)
                if inv is not None:
                    inventories_by_pos[(tx, ty, tz)] = {"pos": [tx, ty, tz], **inv}
                else:
                    inventories_by_pos.pop((tx, ty, tz), None)

        # Parse Entities (minecarts, items, item_frames, armor_stands, mobs, etc.)
        for ent_nbt in reg.get("Entities", []) or []:
            if not isinstance(ent_nbt, dict):
                continue
            ent_off = _resolve_entity_offset(ent_nbt.get("Pos"))
            parsed_ent = _parse_entity_nbt(ent_nbt, origin_offset=ent_off)
            if parsed_ent is not None:
                entities.append(parsed_ent)

        # Parse PendingBlockTicks & PendingFluidTicks (world-offset normalized by region origin, deduplicated)
        for pt in reg.get("PendingBlockTicks", []) or []:
            if not isinstance(pt, dict):
                continue
            tx, ty, tz = _resolve_te_pos(int(pt.get("x", 0)), int(pt.get("y", 0)), int(pt.get("z", 0)))
            raw_blk = str(pt.get("Block") or pt.get("block") or pt.get("i") or "").strip()
            blk_name = raw_blk[10:] if raw_blk.startswith("minecraft:") else raw_blk
            t_val = int(pt.get("Time", pt.get("time", 0)))
            p_val = int(pt.get("Priority", pt.get("priority", 0)))
            st_val = int(pt.get("SubTick", pt.get("sub_tick", 0)))
            dedup_key = ((tx, ty, tz), t_val, p_val, blk_name)
            if dedup_key not in seen_block_ticks:
                seen_block_ticks.add(dedup_key)
                pending_block_ticks_raw.append(
                    {
                        "block": blk_name,
                        "pos": [tx, ty, tz],
                        "time": t_val,
                        "priority": p_val,
                        "sub_tick": st_val,
                    }
                )

        for pt in reg.get("PendingFluidTicks", []) or []:
            if not isinstance(pt, dict):
                continue
            tx, ty, tz = _resolve_te_pos(int(pt.get("x", 0)), int(pt.get("y", 0)), int(pt.get("z", 0)))
            raw_fl = str(pt.get("Fluid") or pt.get("fluid") or pt.get("i") or "").strip()
            fl_name = raw_fl[10:] if raw_fl.startswith("minecraft:") else raw_fl
            t_val = int(pt.get("Time", pt.get("time", 0)))
            p_val = int(pt.get("Priority", pt.get("priority", 0)))
            st_val = int(pt.get("SubTick", pt.get("sub_tick", 0)))
            dedup_key = ((tx, ty, tz), t_val, p_val, fl_name)
            if dedup_key not in seen_fluid_ticks:
                seen_fluid_ticks.add(dedup_key)
                pending_fluid_ticks_raw.append(
                    {
                        "fluid": fl_name,
                        "pos": [tx, ty, tz],
                        "time": t_val,
                        "priority": p_val,
                        "sub_tick": st_val,
                    }
                )

    # Normalize coordinates so min=(0, 0, 0) (handles entity-only / 0-block schematics safely)
    if block_map:
        min_x = min(k[0] for k in block_map)
        min_y = min(k[1] for k in block_map)
        min_z = min(k[2] for k in block_map)
    elif region_origins:
        min_x = min(r[0] for r in region_origins)
        min_y = min(r[1] for r in region_origins)
        min_z = min(r[2] for r in region_origins)
    elif entities:
        min_x = math.floor(min(float(e["pos"][0]) for e in entities))
        min_y = math.floor(min(float(e["pos"][1]) for e in entities))
        min_z = math.floor(min(float(e["pos"][2]) for e in entities))
    else:
        min_x = min_y = min_z = 0

    blocks: List[Dict[str, Any]] = []
    for (x, y, z), blk in sorted(block_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
        b = dict(blk)
        b["pos"] = [x - min_x, y - min_y, z - min_z]
        blocks.append(b)
    norm_invs = []
    for (ix, iy, iz), inv in sorted(inventories_by_pos.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
        norm_invs.append({**inv, "pos": [ix - min_x, iy - min_y, iz - min_z]})
    norm_wl = sorted([x - min_x, y - min_y, z - min_z] for (x, y, z) in waterlogged_set)
    norm_ents: List[Dict[str, Any]] = [
        _shift_entity_pos_recursive(ent, -float(min_x), -float(min_y), -float(min_z))
        for ent in _link_nested_riders(entities)
    ]
    norm_block_ticks: List[Dict[str, Any]] = [
        {
            **pt,
            "pos": [int(pt["pos"][0]) - min_x, int(pt["pos"][1]) - min_y, int(pt["pos"][2]) - min_z],
        }
        for pt in pending_block_ticks_raw
    ]
    norm_fluid_ticks: List[Dict[str, Any]] = [
        {
            **pt,
            "pos": [int(pt["pos"][0]) - min_x, int(pt["pos"][1]) - min_y, int(pt["pos"][2]) - min_z],
        }
        for pt in pending_fluid_ticks_raw
    ]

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
    if norm_block_ticks:
        out["pending_block_ticks"] = norm_block_ticks
    if norm_fluid_ticks:
        out["pending_fluid_ticks"] = norm_fluid_ticks
    if region_origins:
        reg_min = [
            min(r[0] for r in region_origins),
            min(r[1] for r in region_origins),
            min(r[2] for r in region_origins),
        ]
        if any(v != 0 for v in reg_min):
            out["we_offset"] = reg_min
    if len(region_meta) > 1:
        out["regions"] = [
            {
                "name": r_name,
                "origin": [rox - min_x, roy - min_y, roz - min_z],
                "size": [rax, ray, raz],
            }
            for (r_name, rox, roy, roz, rax, ray, raz) in region_meta
        ]
    if isinstance(meta.get("RSEngineEnvironment"), dict):
        env_parsed = _parse_environment_nbt(meta["RSEngineEnvironment"])
        if env_parsed:
            out["environment"] = env_parsed
    return out


def _pack_single_litematic_region(
    circuit: Dict[str, Any],
    abs_blocks: Dict[Tuple[int, int, int], Dict[str, Any]],
    abs_invs: Dict[Tuple[int, int, int], Dict[str, Any]],
    abs_wl: set,
    region_entities: List[Dict[str, Any]],
    ox: int,
    oy: int,
    oz: int,
    sx: int,
    sy: int,
    sz: int,
    rel_pos: Tuple[int, int, int],
) -> Tuple[Dict[str, Any], int]:
    """Pack one Litematica region compound and return `(region_nbt, non_air_count)`."""
    pos_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    inv_by_rel: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    wl_rel: set = set()
    for (bx, by, bz), blk in abs_blocks.items():
        if ox <= bx < ox + sx and oy <= by < oy + sy and oz <= bz < oz + sz:
            rel = (bx - ox, by - oy, bz - oz)
            pos_map[rel] = blk
            if (bx, by, bz) in abs_invs:
                inv_by_rel[rel] = abs_invs[(bx, by, bz)]
            if (bx, by, bz) in abs_wl:
                wl_rel.add(rel)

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
                    state_str = to_minecraft_blockstate(eff_blk, waterlogged=((x, y, z) in wl_rel), by_pos=abs_blocks)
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

    sub_invs = [
        {**inv, "pos": [ox + rel[0], oy + rel[1], oz + rel[2]]}
        for rel, inv in inv_by_rel.items()
    ]
    sub_circuit = {**circuit, "inventories": sub_invs}
    tile_entities: List[Dict[str, Any]] = [
        te_comp for _, te_comp in _collect_block_entities_nbt(sub_circuit, pos_map, ox, oy, oz)
    ]

    nbt_entities: List[Dict[str, Any]] = [
        _serialize_entity_nbt(ent, offset=(float(ox), float(oy), float(oz)))
        for ent in region_entities
        if isinstance(ent, dict)
    ]

    def _pack_pending_ticks(raw_list: Any, id_key: str, nbt_id_key: str) -> List[Dict[str, Any]]:
        packed: List[Dict[str, Any]] = []
        seen_t: set = set()
        for pt in raw_list or []:
            if not isinstance(pt, dict):
                continue
            pos_raw = pt.get("pos")
            if isinstance(pos_raw, (list, tuple)) and len(pos_raw) >= 3:
                tx, ty, tz = int(pos_raw[0]), int(pos_raw[1]), int(pos_raw[2])
            elif all(k in pt for k in ("x", "y", "z")):
                tx, ty, tz = int(pt["x"]), int(pt["y"]), int(pt["z"])
            else:
                continue
            if not (ox <= tx < ox + sx and oy <= ty < oy + sy and oz <= tz < oz + sz):
                continue
            lx, ly, lz = tx - ox, ty - oy, tz - oz
            raw_id = str(pt.get(id_key) or pt.get(nbt_id_key) or pt.get("i") or "").strip()
            mc_id_t = raw_id if (":" in raw_id or not raw_id) else f"minecraft:{raw_id}"
            t_val = int(pt.get("time", pt.get("Time", 0)))
            p_val = int(pt.get("priority", pt.get("Priority", 0)))
            st_val = int(pt.get("sub_tick", pt.get("SubTick", 0)))
            dkey = ((lx, ly, lz), t_val, p_val, mc_id_t)
            if dkey in seen_t:
                continue
            seen_t.add(dkey)
            packed.append(
                {
                    nbt_id_key: nbt_str(mc_id_t),
                    "Priority": nbt_int(p_val),
                    "SubTick": nbt_long(st_val),
                    "Time": nbt_int(t_val),
                    "x": nbt_int(lx),
                    "y": nbt_int(ly),
                    "z": nbt_int(lz),
                }
            )
        return packed

    nbt_block_ticks = _pack_pending_ticks(circuit.get("pending_block_ticks"), "block", "Block")
    nbt_fluid_ticks = _pack_pending_ticks(circuit.get("pending_fluid_ticks"), "fluid", "Fluid")

    reg_nbt: Dict[str, Any] = {
        "Position": {"x": nbt_int(rel_pos[0]), "y": nbt_int(rel_pos[1]), "z": nbt_int(rel_pos[2])},
        "Size": {"x": nbt_int(sx), "y": nbt_int(sy), "z": nbt_int(sz)},
        "BlockStatePalette": nbt_list(TAG_COMPOUND, palette_entries),
        "BlockStates": nbt_long_array(packed_longs),
        "TileEntities": nbt_list(TAG_COMPOUND, tile_entities),
        "Entities": nbt_list(TAG_COMPOUND, nbt_entities),
        "PendingBlockTicks": nbt_list(TAG_COMPOUND, nbt_block_ticks),
        "PendingFluidTicks": nbt_list(TAG_COMPOUND, nbt_fluid_ticks),
    }
    return reg_nbt, total_non_air


def export_litematic(
    circuit: Dict[str, Any],
    out_path: str | Path,
    regions: Optional[Any] = None,
    we_offset: Optional[Tuple[int, int, int]] = None,
) -> Path:
    """Export an RSEngineMC circuit to a valid Litematica `.litematic` file (Minecraft Java 1.21.4).

    Supports single-region AND multi-region export via:
      - `regions=[{name, origin, size}]` or `[{name, min, max}]` (slicing `circuit`)
      - `regions={"RegionA": sub_circuit_or_builder, "RegionB": ...}` or `{"RegionA": {"circuit": ..., "position": [x,y,z]}}`
      - or automatically when `circuit["regions"]` has > 1 regions.
    Persists `we_offset` cleanly via `Regions[name].Position`.
    Writes authentic `RegionCount`, `EnclosingSize`, `TotalBlocks`, and `TotalVolume`.
    """
    if hasattr(circuit, "to_dict") and callable(circuit.to_dict):
        circuit = circuit.to_dict()
    elif circuit is None:
        circuit = {}

    if we_offset is not None:
        base_off = (int(we_offset[0]), int(we_offset[1]), int(we_offset[2]))
    elif isinstance(circuit.get("we_offset"), (list, tuple)) and len(circuit["we_offset"]) >= 3:
        raw_wo = circuit["we_offset"]
        base_off = (int(raw_wo[0]), int(raw_wo[1]), int(raw_wo[2]))
    else:
        base_off = (0, 0, 0)

    def _index_circuit_for_litematic(c_obj: Dict[str, Any]) -> Tuple[
        Dict[Tuple[int, int, int], Dict[str, Any]],
        Dict[Tuple[int, int, int], Dict[str, Any]],
        set,
        List[Dict[str, Any]],
    ]:
        c_blocks = c_obj.get("blocks", []) or []
        c_abs_blocks: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
        for b in c_blocks:
            bp = b.get("pos")
            if bp and len(bp) >= 3:
                c_abs_blocks[(int(bp[0]), int(bp[1]), int(bp[2]))] = b
        c_abs_invs: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
        for inv in c_obj.get("inventories", []) or []:
            ip = inv.get("pos")
            if ip and len(ip) >= 3:
                c_abs_invs[(int(ip[0]), int(ip[1]), int(ip[2]))] = inv
        c_abs_wl: set = {
            (int(p[0]), int(p[1]), int(p[2]))
            for p in (c_obj.get("waterlogged") or [])
            if p and len(p) >= 3
        }
        for coord, blk in c_abs_blocks.items():
            if blk.get("waterlogged") is True or (
                isinstance(blk.get("props"), dict) and str(blk["props"].get("waterlogged", "")).lower() == "true"
            ):
                c_abs_wl.add(coord)
        c_ents: List[Dict[str, Any]] = _nest_linked_riders(c_obj.get("entities"))
        return c_abs_blocks, c_abs_invs, c_abs_wl, c_ents

    abs_blocks, abs_invs, abs_wl, all_entities = _index_circuit_for_litematic(circuit)
    cname = str(circuit.get("name", "rsenginemc_circuit"))

    # Handle dict `regions` mapping name -> sub-circuit / CircuitBuilder / {"circuit": ..., "position": ...}
    dict_subcircuits: Optional[List[Tuple[str, Dict[str, Any], Optional[Tuple[int, int, int]]]]] = None
    eff_regions: Optional[List[Dict[str, Any]]] = None
    if isinstance(regions, dict) and len(regions) > 0:
        has_subcircuit_val = any(
            (hasattr(v, "to_dict") and callable(v.to_dict))
            or (isinstance(v, dict) and ("blocks" in v or "circuit" in v))
            for v in regions.values()
        )
        if has_subcircuit_val:
            dict_subcircuits = []
            for rname_k, rval in regions.items():
                if hasattr(rval, "to_dict") and callable(rval.to_dict):
                    sub_c = rval.to_dict()
                    rpos_opt = None
                elif isinstance(rval, dict) and "circuit" in rval:
                    raw_sc = rval["circuit"]
                    sub_c = raw_sc.to_dict() if hasattr(raw_sc, "to_dict") and callable(raw_sc.to_dict) else dict(raw_sc or {})
                    raw_rp = rval.get("position") or rval.get("origin") or rval.get("offset")
                    rpos_opt = (int(raw_rp[0]), int(raw_rp[1]), int(raw_rp[2])) if isinstance(raw_rp, (list, tuple)) and len(raw_rp) >= 3 else None
                elif isinstance(rval, dict):
                    sub_c = dict(rval)
                    rpos_opt = None
                else:
                    continue
                dict_subcircuits.append((str(rname_k), sub_c, rpos_opt))
        else:
            eff_regions = [{"name": str(k), **v} for k, v in regions.items() if isinstance(v, dict)]
    elif isinstance(regions, (list, tuple)) and len(regions) > 0:
        eff_regions = list(regions)
    elif isinstance(circuit.get("regions"), list) and len(circuit["regions"]) >= 1:
        eff_regions = list(circuit["regions"])

    now_ms = int(time.time() * 1000)
    regions_nbt: Dict[str, Any] = {}

    if dict_subcircuits:
        total_non_air = 0
        total_volume = 0
        reg_bounds: List[Tuple[int, int, int, int, int, int]] = []
        for rname, sub_c, rpos_opt in dict_subcircuits:
            s_blocks, s_invs, s_wl, s_ents = _index_circuit_for_litematic(sub_c)
            if s_blocks:
                smin_x = min(p[0] for p in s_blocks)
                smax_x = max(p[0] for p in s_blocks)
                smin_y = min(p[1] for p in s_blocks)
                smax_y = max(p[1] for p in s_blocks)
                smin_z = min(p[2] for p in s_blocks)
                smax_z = max(p[2] for p in s_blocks)
            else:
                smin_x = smax_x = smin_y = smax_y = smin_z = smax_z = 0
            rsx = max(1, smax_x - smin_x + 1)
            rsy = max(1, smax_y - smin_y + 1)
            rsz = max(1, smax_z - smin_z + 1)
            if rpos_opt is not None:
                rel_pos = (base_off[0] + rpos_opt[0], base_off[1] + rpos_opt[1], base_off[2] + rpos_opt[2])
            elif isinstance(sub_c.get("we_offset"), (list, tuple)) and len(sub_c["we_offset"]) >= 3:
                swo = sub_c["we_offset"]
                rel_pos = (base_off[0] + int(swo[0]), base_off[1] + int(swo[1]), base_off[2] + int(swo[2]))
            else:
                rel_pos = (base_off[0] + smin_x, base_off[1] + smin_y, base_off[2] + smin_z)
            reg_nbt, r_blocks = _pack_single_litematic_region(
                sub_c,
                s_blocks,
                s_invs,
                s_wl,
                s_ents,
                smin_x,
                smin_y,
                smin_z,
                rsx,
                rsy,
                rsz,
                rel_pos,
            )
            regions_nbt[rname] = reg_nbt
            total_non_air += r_blocks
            total_volume += rsx * rsy * rsz
            reg_bounds.append((rel_pos[0], rel_pos[1], rel_pos[2], rel_pos[0] + rsx - 1, rel_pos[1] + rsy - 1, rel_pos[2] + rsz - 1))
        enc_min_x = min(b[0] for b in reg_bounds)
        enc_min_y = min(b[1] for b in reg_bounds)
        enc_min_z = min(b[2] for b in reg_bounds)
        enc_max_x = max(b[3] for b in reg_bounds)
        enc_max_y = max(b[4] for b in reg_bounds)
        enc_max_z = max(b[5] for b in reg_bounds)
        enc_sx = max(1, enc_max_x - enc_min_x + 1)
        enc_sy = max(1, enc_max_y - enc_min_y + 1)
        enc_sz = max(1, enc_max_z - enc_min_z + 1)
        region_count = len(dict_subcircuits)
    else:
        if eff_regions:
            parsed_specs: List[Tuple[str, int, int, int, int, int, int]] = []
            used_names: set = set()
            for r_idx, rspec in enumerate(eff_regions):
                if not isinstance(rspec, dict):
                    continue
                rname = str(rspec.get("name") or f"Region_{r_idx + 1}")
                base_rname = rname
                suffix_i = 2
                while rname in used_names:
                    rname = f"{base_rname}_{suffix_i}"
                    suffix_i += 1
                used_names.add(rname)

                if "min" in rspec and "max" in rspec:
                    p0, p1 = rspec["min"], rspec["max"]
                    ox, oy, oz = min(int(p0[0]), int(p1[0])), min(int(p0[1]), int(p1[1])), min(int(p0[2]), int(p1[2]))
                    rsx = abs(int(p1[0]) - int(p0[0])) + 1
                    rsy = abs(int(p1[1]) - int(p0[1])) + 1
                    rsz = abs(int(p1[2]) - int(p0[2])) + 1
                else:
                    orig = rspec.get("origin") or rspec.get("position") or [0, 0, 0]
                    sz_r = rspec.get("size") or [1, 1, 1]
                    ox, oy, oz = int(orig[0]), int(orig[1]), int(orig[2])
                    rsx, rsy, rsz = max(1, abs(int(sz_r[0]))), max(1, abs(int(sz_r[1]))), max(1, abs(int(sz_r[2])))
                parsed_specs.append((rname, ox, oy, oz, rsx, rsy, rsz))

            if not parsed_specs:
                eff_regions = None

        if eff_regions:
            enc_min_x = min(s[1] for s in parsed_specs)
            enc_min_y = min(s[2] for s in parsed_specs)
            enc_min_z = min(s[3] for s in parsed_specs)
            enc_max_x = max(s[1] + s[4] - 1 for s in parsed_specs)
            enc_max_y = max(s[2] + s[5] - 1 for s in parsed_specs)
            enc_max_z = max(s[3] + s[6] - 1 for s in parsed_specs)
            enc_sx = max(1, enc_max_x - enc_min_x + 1)
            enc_sy = max(1, enc_max_y - enc_min_y + 1)
            enc_sz = max(1, enc_max_z - enc_min_z + 1)

            # Assign each entity once to its containing region (or region 0 fallback)
            reg_ent_buckets: List[List[Dict[str, Any]]] = [[] for _ in parsed_specs]
            for ent in all_entities:
                ep = ent.get("pos") or [0.5, 0.0, 0.5]
                ex, ey, ez = float(ep[0]), float(ep[1]), float(ep[2])
                placed = False
                for r_i, (_rn, rox, roy, roz, rsx, rsy, rsz) in enumerate(parsed_specs):
                    if rox <= ex <= rox + rsx and roy <= ey <= roy + rsy and roz <= ez <= roz + rsz:
                        reg_ent_buckets[r_i].append(ent)
                        placed = True
                        break
                if not placed:
                    reg_ent_buckets[0].append(ent)

            total_non_air = 0
            total_volume = 0
            for r_i, (rname, rox, roy, roz, rsx, rsy, rsz) in enumerate(parsed_specs):
                reg_nbt, r_blocks = _pack_single_litematic_region(
                    circuit,
                    abs_blocks,
                    abs_invs,
                    abs_wl,
                    reg_ent_buckets[r_i],
                    rox,
                    roy,
                    roz,
                    rsx,
                    rsy,
                    rsz,
                    (base_off[0] + rox - enc_min_x, base_off[1] + roy - enc_min_y, base_off[2] + roz - enc_min_z),
                )
                regions_nbt[rname] = reg_nbt
                total_non_air += r_blocks
                total_volume += rsx * rsy * rsz
            region_count = len(parsed_specs)
        else:
            if not abs_blocks:
                min_x = max_x = min_y = max_y = min_z = max_z = 0
            else:
                xs = [p[0] for p in abs_blocks]
                ys = [p[1] for p in abs_blocks]
                zs = [p[2] for p in abs_blocks]
                min_x, max_x = min(xs), max(xs)
                min_y, max_y = min(ys), max(ys)
                min_z, max_z = min(zs), max(zs)
            enc_sx = max_x - min_x + 1
            enc_sy = max_y - min_y + 1
            enc_sz = max_z - min_z + 1
            reg_nbt, total_non_air = _pack_single_litematic_region(
                circuit,
                abs_blocks,
                abs_invs,
                abs_wl,
                all_entities,
                min_x,
                min_y,
                min_z,
                enc_sx,
                enc_sy,
                enc_sz,
                base_off,
            )
            regions_nbt[cname] = reg_nbt
            total_volume = enc_sx * enc_sy * enc_sz
            region_count = 1

    meta_root: Dict[str, Any] = {
        "Author": nbt_str("RSEngineMC"),
        "Description": nbt_str("Exported by RSEngineMC"),
        "EnclosingSize": {"x": nbt_int(enc_sx), "y": nbt_int(enc_sy), "z": nbt_int(enc_sz)},
        "Name": nbt_str(cname),
        "RegionCount": nbt_int(region_count),
        "TimeCreated": nbt_long(now_ms),
        "TimeModified": nbt_long(now_ms),
        "TotalBlocks": nbt_int(total_non_air),
        "TotalVolume": nbt_int(total_volume),
    }
    if isinstance(circuit.get("environment"), dict) and circuit["environment"]:
        meta_root["RSEngineEnvironment"] = _serialize_environment_nbt(circuit["environment"])

    root: Dict[str, Any] = {
        "MinecraftDataVersion": nbt_int(4189),  # Minecraft Java 1.21.4
        "Version": nbt_int(7),
        "SubVersion": nbt_int(1),
        "Metadata": meta_root,
        "Regions": regions_nbt,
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
    """Load a Sponge Schematic v2 or v3 `.schem` file (auto-delegates legacy Alpha/1.12 `.schematic` files)."""
    p = Path(path)
    _, root = read_nbt_bytes(p.read_bytes())
    if _is_legacy_schematic_root(root):
        return _parse_legacy_schematic_root(root, name=p.stem)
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
        raw_block_ticks = bsec.get("BlockTicks", root.get("BlockTicks", [])) or []
        raw_fluid_ticks = bsec.get("FluidTicks", root.get("FluidTicks", [])) or []
    else:
        palette_dict = root.get("Palette", {})
        block_data = bytes(root.get("BlockData", b""))
        block_entities = root.get("BlockEntities", root.get("TileEntities", []))
        raw_block_ticks = root.get("BlockTicks", []) or []
        raw_fluid_ticks = root.get("FluidTicks", []) or []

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
    entities = _link_nested_riders(entities)

    # Parse Sponge v3 Blocks.BlockTicks / Blocks.FluidTicks (if present)
    pending_block_ticks: List[Dict[str, Any]] = []
    seen_bt: set = set()
    for pt in raw_block_ticks:
        if not isinstance(pt, dict):
            continue
        p_pos = pt.get("Pos")
        if isinstance(p_pos, (list, tuple)) and len(p_pos) >= 3:
            tx, ty, tz = int(p_pos[0]), int(p_pos[1]), int(p_pos[2])
        else:
            tx, ty, tz = int(pt.get("x", 0)), int(pt.get("y", 0)), int(pt.get("z", 0))
        raw_id = str(pt.get("Id") or pt.get("Block") or pt.get("block") or pt.get("i") or "").strip()
        blk_nm = raw_id[10:] if raw_id.startswith("minecraft:") else raw_id
        t_val = int(pt.get("Ticks", pt.get("Time", pt.get("time", pt.get("delay", 0)))))
        p_val = int(pt.get("Priority", pt.get("priority", 0)))
        st_val = int(pt.get("SubTick", pt.get("sub_tick", 0)))
        dkey = ((tx, ty, tz), t_val, p_val, blk_nm)
        if dkey not in seen_bt:
            seen_bt.add(dkey)
            pending_block_ticks.append(
                {"block": blk_nm, "pos": [tx, ty, tz], "time": t_val, "priority": p_val, "sub_tick": st_val}
            )

    pending_fluid_ticks: List[Dict[str, Any]] = []
    seen_ft: set = set()
    for pt in raw_fluid_ticks:
        if not isinstance(pt, dict):
            continue
        p_pos = pt.get("Pos")
        if isinstance(p_pos, (list, tuple)) and len(p_pos) >= 3:
            tx, ty, tz = int(p_pos[0]), int(p_pos[1]), int(p_pos[2])
        else:
            tx, ty, tz = int(pt.get("x", 0)), int(pt.get("y", 0)), int(pt.get("z", 0))
        raw_id = str(pt.get("Id") or pt.get("Fluid") or pt.get("fluid") or pt.get("i") or "").strip()
        fl_nm = raw_id[10:] if raw_id.startswith("minecraft:") else raw_id
        t_val = int(pt.get("Ticks", pt.get("Time", pt.get("time", pt.get("delay", 0)))))
        p_val = int(pt.get("Priority", pt.get("priority", 0)))
        st_val = int(pt.get("SubTick", pt.get("sub_tick", 0)))
        dkey = ((tx, ty, tz), t_val, p_val, fl_nm)
        if dkey not in seen_ft:
            seen_ft.add(dkey)
            pending_fluid_ticks.append(
                {"fluid": fl_nm, "pos": [tx, ty, tz], "time": t_val, "priority": p_val, "sub_tick": st_val}
            )

    # Parse Sponge v3 Biomes.{Palette,Data} (and v2 BiomePalette/BiomeData)
    biomes_out: Optional[Dict[str, Any]] = None
    raw_biomes_v3 = root.get("Biomes") if isinstance(root.get("Biomes"), dict) else None
    if raw_biomes_v3 is not None and isinstance(raw_biomes_v3.get("Palette"), dict):
        bpal_raw = raw_biomes_v3.get("Palette") or {}
        bdata_raw = bytes(raw_biomes_v3.get("Data") or b"")
        b_id_to_name = {int(pid): str(bn) for bn, pid in bpal_raw.items()}
        ordered_bpal = [b_id_to_name.get(i, "minecraft:plains") for i in range(max(b_id_to_name.keys(), default=-1) + 1)]
        b_ids = _decode_varints(bdata_raw, total) if bdata_raw else []
        b_counts: Dict[str, int] = {}
        for pid_b in b_ids:
            bn = b_id_to_name.get(pid_b, "minecraft:plains")
            b_counts[bn] = b_counts.get(bn, 0) + 1
        biomes_out = {
            "palette": ordered_bpal,
            "data": b_ids,
            "size": [width, height, length],
            "unique": sorted(b_id_to_name.values()),
            "counts": dict(sorted(b_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
        }
    elif isinstance(root.get("BiomePalette"), dict) and root.get("BiomeData") is not None:
        bpal_raw = root.get("BiomePalette") or {}
        bdata_raw = bytes(root.get("BiomeData") or b"")
        b_id_to_name = {int(pid): str(bn) for bn, pid in bpal_raw.items()}
        ordered_bpal = [b_id_to_name.get(i, "minecraft:plains") for i in range(max(b_id_to_name.keys(), default=-1) + 1)]
        b_ids = _decode_varints(bdata_raw, width * length) if bdata_raw else []
        b_counts = {}
        for pid_b in b_ids:
            bn = b_id_to_name.get(pid_b, "minecraft:plains")
            b_counts[bn] = b_counts.get(bn, 0) + 1
        biomes_out = {
            "palette": ordered_bpal,
            "data": b_ids,
            "size": [width, 1, length],
            "unique": sorted(b_id_to_name.values()),
            "counts": dict(sorted(b_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
        }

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
    if has_nonzero_offset:
        out["we_offset"] = [int(raw_offset[0]), int(raw_offset[1]), int(raw_offset[2])]
    if pending_block_ticks:
        out["pending_block_ticks"] = pending_block_ticks
    if pending_fluid_ticks:
        out["pending_fluid_ticks"] = pending_fluid_ticks
    if biomes_out is not None:
        out["biomes"] = biomes_out
    if isinstance(meta.get("RSEngineEnvironment"), dict):
        env_parsed = _parse_environment_nbt(meta["RSEngineEnvironment"])
        if env_parsed:
            out["environment"] = env_parsed
    return out


def _parse_structure_nbt_root(root: Dict[str, Any], name: str = "structure") -> Dict[str, Any]:
    """Convert a decoded vanilla Minecraft Structure `.nbt` root compound into an RSEngineMC circuit dict."""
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
    entities = _link_nested_riders(entities)

    inputs, outputs = _auto_detect_ports(blocks)
    out: Dict[str, Any] = {"name": str(name), "blocks": blocks, "inputs": inputs, "outputs": outputs}
    if inventories:
        out["inventories"] = inventories
    if waterlogged_set:
        out["waterlogged"] = sorted([x, y, z] for (x, y, z) in waterlogged_set)
    if entities:
        out["entities"] = entities
    if isinstance(root.get("RSEngineEnvironment"), dict):
        env_parsed = _parse_environment_nbt(root["RSEngineEnvironment"])
        if env_parsed:
            out["environment"] = env_parsed
    return out


# --- Vanilla Minecraft Structure (.nbt) Reader & Writer ---
def load_structure_nbt(path: str | Path) -> Dict[str, Any]:
    """Load a vanilla Minecraft Structure `.nbt` file into an RSEngineMC circuit."""
    p = Path(path)
    _, root = read_nbt_bytes(p.read_bytes())
    return _parse_structure_nbt_root(root, name=p.stem)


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
    for b in blocks:
        bp = b.get("pos")
        if bp and len(bp) >= 3:
            if b.get("waterlogged") is True or (
                isinstance(b.get("props"), dict) and str(b["props"].get("waterlogged", "")).lower() == "true"
            ):
                wl_set.add((int(bp[0]), int(bp[1]), int(bp[2])))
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

    by_pos = blocks_by_pos(blocks)
    palette_index: Dict[str, int] = {}
    palette_entries: List[Dict[str, Any]] = []
    nbt_blocks: List[Dict[str, Any]] = []

    for blk in sorted(blocks, key=lambda b: (int(b["pos"][1]), int(b["pos"][2]), int(b["pos"][0]))):
        bx, by, bz = int(blk["pos"][0]), int(blk["pos"][1]), int(blk["pos"][2])
        rx, ry, rz = bx - min_x, by - min_y, bz - min_z
        eff_blk = _sync_blockstate_for_export(blk, inv_by_rel.get((rx, ry, rz)))
        state_str = to_minecraft_blockstate(eff_blk, waterlogged=((bx, by, bz) in wl_set), by_pos=by_pos)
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
    for ent in _nest_linked_riders(circuit.get("entities")):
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
    if isinstance(circuit.get("environment"), dict) and circuit["environment"]:
        root["RSEngineEnvironment"] = _serialize_environment_nbt(circuit["environment"])
    path = Path(out_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(write_nbt_bytes("", root, compress=True))
    return path


export_structure_nbt = save_structure_nbt


# --- Legacy MCEdit Schematic (.schematic, Alpha / 1.12 numeric IDs + Data + AddBlocks) ---
_LEGACY_COLORS: Tuple[str, ...] = (
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
)
_LEGACY_PLANKS: Tuple[str, ...] = ("oak", "spruce", "birch", "jungle", "acacia", "dark_oak")
_LEGACY_RAIL_SHAPES: Tuple[str, ...] = (
    "north_south", "east_west",
    "ascending_east", "ascending_west", "ascending_north", "ascending_south",
    "south_east", "south_west", "north_west", "north_east",
)
_LEGACY_DIODE_FACING: Tuple[str, ...] = ("south", "west", "north", "east")
_LEGACY_PISTON_FACING: Tuple[str, ...] = ("down", "up", "north", "south", "west", "east")
_LEGACY_TORCH_FACING: Dict[int, str] = {1: "east", 2: "west", 3: "south", 4: "north"}
_LEGACY_STAIR_FACING: Tuple[str, ...] = ("east", "west", "south", "north")
_LEGACY_CHEST_FACING: Dict[int, str] = {2: "north", 3: "south", 4: "west", 5: "east"}
_LEGACY_TRAPDOOR_FACING: Tuple[str, ...] = ("north", "south", "west", "east")
_LEGACY_DOOR_FACING: Tuple[str, ...] = ("east", "south", "west", "north")
_LEGACY_DOOR_TYPES: Dict[int, str] = {
    64: "oak_door",
    71: "iron_door",
    193: "spruce_door",
    194: "birch_door",
    195: "jungle_door",
    196: "acacia_door",
    197: "dark_oak_door",
}
_LEGACY_GATE_TYPES: Dict[int, str] = {
    107: "oak_fence_gate",
    183: "spruce_fence_gate",
    184: "birch_fence_gate",
    185: "jungle_fence_gate",
    186: "dark_oak_fence_gate",
    187: "acacia_fence_gate",
}


def _is_legacy_schematic_root(root: Dict[str, Any]) -> bool:
    """Return True if an NBT root compound is a legacy Alpha/1.12 MCEdit `.schematic`."""
    return (
        isinstance(root, dict)
        and isinstance(root.get("Blocks"), (bytes, bytearray))
        and isinstance(root.get("Data"), (bytes, bytearray))
        and "Palette" not in root
    )


def _legacy_id_to_block(bid: int, data: int) -> Optional[Dict[str, Any]]:
    """Convert Minecraft 1.12 numeric block ID (8-bit or 12-bit via AddBlocks) + 4-bit Data into modern 1.21 block dict."""
    d = int(data) & 0x0F
    if bid == 0:
        return None
    if bid == 1:
        variants = ("stone", "granite", "polished_granite", "diorite", "polished_diorite", "andesite", "polished_andesite")
        return from_minecraft_blockstate(variants[d % 7])
    if bid == 2:
        return from_minecraft_blockstate("grass_block")
    if bid == 3:
        return from_minecraft_blockstate("podzol" if d == 2 else ("coarse_dirt" if d == 1 else "dirt"))
    if bid == 4:
        return from_minecraft_blockstate("cobblestone")
    if bid == 5:
        return from_minecraft_blockstate(f"{_LEGACY_PLANKS[d % 6]}_planks")
    if bid == 7:
        return from_minecraft_blockstate("bedrock")
    if bid in (8, 9):
        return from_minecraft_blockstate("water", {"level": str(d & 7)})
    if bid in (10, 11):
        return from_minecraft_blockstate("lava", {"level": str(d & 7)})
    if bid == 12:
        return from_minecraft_blockstate("red_sand" if d == 1 else "sand")
    if bid == 13:
        return from_minecraft_blockstate("gravel")
    if bid == 17:
        return from_minecraft_blockstate(f"{_LEGACY_PLANKS[d & 3]}_log", {"axis": ("y", "x", "z", "y")[(d >> 2) & 3]})
    if bid == 18:
        return from_minecraft_blockstate(f"{_LEGACY_PLANKS[d & 3]}_leaves")
    if bid == 19:
        return from_minecraft_blockstate("wet_sponge" if (d & 1) else "sponge")
    if bid == 20:
        return from_minecraft_blockstate("glass")
    if bid == 22:
        return from_minecraft_blockstate("lapis_block")
    if bid == 23:
        return from_minecraft_blockstate("dispenser", {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "north", "triggered": str((d & 8) != 0).lower()})
    if bid == 24:
        return from_minecraft_blockstate("sandstone")
    if bid == 25:
        return from_minecraft_blockstate("note_block")
    if bid == 26:
        return from_minecraft_blockstate("red_bed", {"facing": _LEGACY_DIODE_FACING[d & 3], "part": "head" if (d & 8) else "foot"})
    if bid == 27:
        return from_minecraft_blockstate("powered_rail", {"shape": _LEGACY_RAIL_SHAPES[d & 7] if (d & 7) < 6 else "north_south", "powered": str((d & 8) != 0).lower()})
    if bid == 28:
        return from_minecraft_blockstate("detector_rail", {"shape": _LEGACY_RAIL_SHAPES[d & 7] if (d & 7) < 6 else "north_south", "powered": str((d & 8) != 0).lower()})
    if bid == 29:
        return from_minecraft_blockstate("sticky_piston", {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "north", "extended": str((d & 8) != 0).lower()})
    if bid == 30:
        return from_minecraft_blockstate("cobweb")
    if bid == 33:
        return from_minecraft_blockstate("piston", {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "north", "extended": str((d & 8) != 0).lower()})
    if bid == 34:
        return from_minecraft_blockstate("piston_head", {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "north", "type": "sticky" if (d & 8) else "normal"})
    if bid == 35:
        return from_minecraft_blockstate(f"{_LEGACY_COLORS[d]}_wool")
    if bid == 41:
        return from_minecraft_blockstate("gold_block")
    if bid == 42:
        return from_minecraft_blockstate("iron_block")
    if bid == 43:
        return from_minecraft_blockstate("smooth_stone_slab", {"type": "double"})
    if bid == 44:
        slabs = ("smooth_stone_slab", "sandstone_slab", "oak_slab", "cobblestone_slab", "brick_slab", "stone_brick_slab", "nether_brick_slab", "quartz_slab")
        return from_minecraft_blockstate(slabs[d & 7], {"type": "top" if (d & 8) else "bottom"})
    if bid == 45:
        return from_minecraft_blockstate("bricks")
    if bid == 46:
        return from_minecraft_blockstate("tnt")
    if bid == 47:
        return from_minecraft_blockstate("bookshelf")
    if bid == 48:
        return from_minecraft_blockstate("mossy_cobblestone")
    if bid == 49:
        return from_minecraft_blockstate("obsidian")
    if bid == 50:
        if d == 5 or d == 0:
            return from_minecraft_blockstate("torch")
        return from_minecraft_blockstate("wall_torch", {"facing": _LEGACY_TORCH_FACING.get(d, "east")})
    if bid == 51:
        return from_minecraft_blockstate("fire", {"age": str(d)})
    if bid == 52:
        return from_minecraft_blockstate("spawner")
    if bid == 53:
        return from_minecraft_blockstate("oak_stairs", {"facing": _LEGACY_STAIR_FACING[d & 3], "half": "top" if (d & 4) else "bottom"})
    if bid == 54:
        return from_minecraft_blockstate("chest", {"facing": _LEGACY_CHEST_FACING.get(d, "north")})
    if bid == 55:
        return from_minecraft_blockstate("redstone_wire", {"power": str(d)})
    if bid == 57:
        return from_minecraft_blockstate("diamond_block")
    if bid == 58:
        return from_minecraft_blockstate("crafting_table")
    if bid == 59:
        return from_minecraft_blockstate("wheat", {"age": str(d & 7)})
    if bid == 60:
        return from_minecraft_blockstate("farmland", {"moisture": str(d & 7)})
    if bid in (61, 62):
        return from_minecraft_blockstate("furnace", {"facing": _LEGACY_CHEST_FACING.get(d, "north"), "lit": "true" if bid == 62 else "false"})
    if bid == 63:
        return from_minecraft_blockstate("oak_sign", {"rotation": str(d)})
    if bid in _LEGACY_DOOR_TYPES:
        dn = _LEGACY_DOOR_TYPES[bid]
        if d & 8:
            return from_minecraft_blockstate(dn, {"half": "upper", "hinge": "right" if (d & 1) else "left", "powered": "true" if (d & 2) else "false"})
        return from_minecraft_blockstate(dn, {"half": "lower", "facing": _LEGACY_DOOR_FACING[d & 3], "open": "true" if (d & 4) else "false"})
    if bid == 65:
        return from_minecraft_blockstate("ladder", {"facing": _LEGACY_CHEST_FACING.get(d, "north")})
    if bid == 66:
        return from_minecraft_blockstate("rail", {"shape": _LEGACY_RAIL_SHAPES[d] if d < len(_LEGACY_RAIL_SHAPES) else "north_south"})
    if bid == 67:
        return from_minecraft_blockstate("cobblestone_stairs", {"facing": _LEGACY_STAIR_FACING[d & 3], "half": "top" if (d & 4) else "bottom"})
    if bid == 68:
        return from_minecraft_blockstate("oak_wall_sign", {"facing": _LEGACY_CHEST_FACING.get(d, "north")})
    if bid == 69:
        m = d & 7
        pw = "true" if (d & 8) else "false"
        if m in (5, 6):
            return from_minecraft_blockstate("lever", {"face": "floor", "powered": pw})
        if m in (0, 7):
            return from_minecraft_blockstate("lever", {"face": "ceiling", "powered": pw})
        return from_minecraft_blockstate("lever", {"face": "wall", "facing": _LEGACY_TORCH_FACING.get(m, "east"), "powered": pw})
    if bid == 70:
        return from_minecraft_blockstate("stone_pressure_plate", {"powered": "true" if d > 0 else "false"})
    if bid == 72:
        return from_minecraft_blockstate("oak_pressure_plate", {"powered": "true" if d > 0 else "false"})
    if bid in (73, 74):
        blk_ore = from_minecraft_blockstate("redstone_ore", {"lit": "true" if bid == 74 else "false"})
        if blk_ore is not None and bid == 74:
            blk_ore["lit"] = True
        return blk_ore
    if bid in (75, 76):
        lit = "true" if bid == 76 else "false"
        if d in (5, 0):
            return from_minecraft_blockstate("redstone_torch", {"lit": lit})
        return from_minecraft_blockstate("redstone_wall_torch", {"facing": _LEGACY_TORCH_FACING.get(d, "east"), "lit": lit})
    if bid in (77, 143):
        m = d & 7
        pw = "true" if (d & 8) else "false"
        nm = "stone_button" if bid == 77 else "oak_button"
        if m == 5:
            return from_minecraft_blockstate(nm, {"face": "floor", "powered": pw})
        if m == 0:
            return from_minecraft_blockstate(nm, {"face": "ceiling", "powered": pw})
        return from_minecraft_blockstate(nm, {"face": "wall", "facing": _LEGACY_TORCH_FACING.get(m, "east"), "powered": pw})
    if bid == 79:
        return from_minecraft_blockstate("ice")
    if bid == 80:
        return from_minecraft_blockstate("snow_block")
    if bid == 81:
        return from_minecraft_blockstate("cactus", {"age": str(d)})
    if bid == 83:
        return from_minecraft_blockstate("sugar_cane", {"age": str(d)})
    if bid == 84:
        return from_minecraft_blockstate("jukebox", {"has_record": "true" if d > 0 else "false"})
    if bid == 85:
        return from_minecraft_blockstate("oak_fence")
    if bid == 87:
        return from_minecraft_blockstate("netherrack")
    if bid == 88:
        return from_minecraft_blockstate("soul_sand")
    if bid == 89:
        return from_minecraft_blockstate("glowstone")
    if bid == 90:
        return from_minecraft_blockstate("nether_portal", {"axis": "z" if d == 2 else "x"})
    if bid in (93, 94):
        return from_minecraft_blockstate(
            "repeater",
            {"facing": _LEGACY_DIODE_FACING[d & 3], "delay": str(((d >> 2) & 3) + 1), "powered": "true" if bid == 94 else "false"},
        )
    if bid == 95:
        return from_minecraft_blockstate(f"{_LEGACY_COLORS[d]}_stained_glass")
    if bid in (96, 167):
        td_name = "iron_trapdoor" if bid == 167 else "oak_trapdoor"
        return from_minecraft_blockstate(
            td_name,
            {"facing": _LEGACY_TRAPDOOR_FACING[d & 3], "open": "true" if (d & 4) else "false", "half": "top" if (d & 8) else "bottom"},
        )
    if bid == 98:
        return from_minecraft_blockstate(("stone_bricks", "mossy_stone_bricks", "cracked_stone_bricks", "chiseled_stone_bricks")[d & 3])
    if bid == 101:
        return from_minecraft_blockstate("iron_bars")
    if bid == 102:
        return from_minecraft_blockstate("glass_pane")
    if bid in _LEGACY_GATE_TYPES:
        return from_minecraft_blockstate(_LEGACY_GATE_TYPES[bid], {"facing": _LEGACY_DIODE_FACING[d & 3], "open": "true" if (d & 4) else "false"})
    if bid == 108:
        return from_minecraft_blockstate("brick_stairs", {"facing": _LEGACY_STAIR_FACING[d & 3], "half": "top" if (d & 4) else "bottom"})
    if bid == 109:
        return from_minecraft_blockstate("stone_brick_stairs", {"facing": _LEGACY_STAIR_FACING[d & 3], "half": "top" if (d & 4) else "bottom"})
    if bid == 112:
        return from_minecraft_blockstate("nether_bricks")
    if bid == 115:
        return from_minecraft_blockstate("nether_wart", {"age": str(d & 3)})
    if bid == 116:
        return from_minecraft_blockstate("enchanting_table")
    if bid == 117:
        return from_minecraft_blockstate(
            "brewing_stand",
            {"has_bottle_0": "true" if (d & 1) else "false", "has_bottle_1": "true" if (d & 2) else "false", "has_bottle_2": "true" if (d & 4) else "false"},
        )
    if bid == 118:
        lvl = d & 3
        return from_minecraft_blockstate("water_cauldron" if lvl > 0 else "cauldron", {"level": str(lvl)} if lvl > 0 else {})
    if bid == 121:
        return from_minecraft_blockstate("end_stone")
    if bid in (123, 124):
        return from_minecraft_blockstate("redstone_lamp", {"lit": "true" if bid == 124 else "false"})
    if bid == 125:
        return from_minecraft_blockstate(f"{_LEGACY_PLANKS[d % 6]}_slab", {"type": "double"})
    if bid == 126:
        wood_s = _LEGACY_PLANKS[d & 7] if (d & 7) < len(_LEGACY_PLANKS) else "oak"
        return from_minecraft_blockstate(f"{wood_s}_slab", {"type": "top" if (d & 8) else "bottom"})
    if bid == 130:
        return from_minecraft_blockstate("ender_chest", {"facing": _LEGACY_CHEST_FACING.get(d, "north")})
    if bid == 131:
        return from_minecraft_blockstate("tripwire_hook", {"facing": _LEGACY_DIODE_FACING[d & 3], "attached": "true" if (d & 4) else "false", "powered": "true" if (d & 8) else "false"})
    if bid == 132:
        return from_minecraft_blockstate("tripwire", {"powered": "true" if (d & 1) else "false", "attached": "true" if (d & 4) else "false"})
    if bid == 133:
        return from_minecraft_blockstate("emerald_block")
    if bid in (137, 210, 211):
        cb_nm = {137: "command_block", 210: "repeating_command_block", 211: "chain_command_block"}[bid]
        return from_minecraft_blockstate(
            cb_nm,
            {
                "facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "north",
                "conditional": "true" if (d & 8) else "false",
            },
        )
    if bid == 138:
        return from_minecraft_blockstate("beacon")
    if bid == 141:
        return from_minecraft_blockstate("carrots", {"age": str(d & 7)})
    if bid == 142:
        return from_minecraft_blockstate("potatoes", {"age": str(d & 7)})
    if bid == 145:
        return from_minecraft_blockstate("anvil", {"facing": _LEGACY_DIODE_FACING[d & 3]})
    if bid == 146:
        return from_minecraft_blockstate("trapped_chest", {"facing": _LEGACY_CHEST_FACING.get(d, "north")})
    if bid == 147:
        return from_minecraft_blockstate("light_weighted_pressure_plate", {"power": str(d)})
    if bid == 148:
        return from_minecraft_blockstate("heavy_weighted_pressure_plate", {"power": str(d)})
    if bid in (149, 150):
        return from_minecraft_blockstate(
            "comparator",
            {"facing": _LEGACY_DIODE_FACING[d & 3], "mode": "subtract" if (d & 4) else "compare", "powered": "true" if (bid == 150 or (d & 8)) else "false"},
        )
    if bid == 151:
        return from_minecraft_blockstate("daylight_detector", {"inverted": "false", "power": str(d)})
    if bid == 152:
        return from_minecraft_blockstate("redstone_block")
    if bid == 154:
        return from_minecraft_blockstate("hopper", {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "down", "enabled": "true" if (d & 8) == 0 else "false"})
    if bid == 155:
        return from_minecraft_blockstate("quartz_block")
    if bid == 157:
        return from_minecraft_blockstate("activator_rail", {"shape": _LEGACY_RAIL_SHAPES[d & 7] if (d & 7) < 6 else "north_south", "powered": "true" if (d & 8) else "false"})
    if bid == 158:
        return from_minecraft_blockstate("dropper", {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "north", "triggered": "true" if (d & 8) else "false"})
    if bid == 159:
        return from_minecraft_blockstate(f"{_LEGACY_COLORS[d]}_terracotta")
    if bid == 160:
        return from_minecraft_blockstate(f"{_LEGACY_COLORS[d]}_stained_glass_pane")
    if bid == 162:
        wood2 = "dark_oak" if (d & 1) else "acacia"
        return from_minecraft_blockstate(f"{wood2}_log", {"axis": ("y", "x", "z", "y")[(d >> 2) & 3]})
    if bid == 165:
        return from_minecraft_blockstate("slime_block")
    if bid == 168:
        return from_minecraft_blockstate("prismarine")
    if bid == 169:
        return from_minecraft_blockstate("sea_lantern")
    if bid == 170:
        return from_minecraft_blockstate("hay_block")
    if bid == 171:
        return from_minecraft_blockstate(f"{_LEGACY_COLORS[d]}_carpet")
    if bid == 172:
        return from_minecraft_blockstate("terracotta")
    if bid == 173:
        return from_minecraft_blockstate("coal_block")
    if bid == 174:
        return from_minecraft_blockstate("packed_ice")
    if bid == 178:
        return from_minecraft_blockstate("daylight_detector", {"inverted": "true", "power": str(d)})
    if bid == 198:
        return from_minecraft_blockstate("end_rod", {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "up"})
    if bid == 199:
        return from_minecraft_blockstate("chorus_plant")
    if bid == 200:
        return from_minecraft_blockstate("chorus_flower", {"age": str(min(5, d))})
    if bid == 206:
        return from_minecraft_blockstate("end_stone_bricks")
    if bid == 207:
        return from_minecraft_blockstate("beetroots", {"age": str(d & 3)})
    if bid == 212:
        return from_minecraft_blockstate("frosted_ice", {"age": str(d & 3)})
    if bid == 213:
        return from_minecraft_blockstate("magma_block")
    if bid == 216:
        return from_minecraft_blockstate("bone_block", {"axis": ("y", "x", "z", "y")[(d >> 2) & 3]})
    if bid == 218:
        return from_minecraft_blockstate("observer", {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "north", "powered": "true" if (d & 8) else "false"})
    if 219 <= bid <= 234:
        return from_minecraft_blockstate(
            f"{_LEGACY_COLORS[bid - 219]}_shulker_box",
            {"facing": _LEGACY_PISTON_FACING[d & 7] if (d & 7) < 6 else "up"},
        )
    if 235 <= bid <= 250:
        return from_minecraft_blockstate(f"{_LEGACY_COLORS[bid - 235]}_glazed_terracotta", {"facing": _LEGACY_DIODE_FACING[d & 3]})
    if bid == 251:
        return from_minecraft_blockstate(f"{_LEGACY_COLORS[d]}_concrete")
    if bid == 252:
        return from_minecraft_blockstate(f"{_LEGACY_COLORS[d]}_concrete_powder")
    if bid > 255:
        # Extended 12-bit AddBlocks ID preserved cleanly in props for lossless visibility
        return {"type": "stone", "props": {"legacy_id": str(bid), "legacy_data": str(d)}}
    return from_minecraft_blockstate("stone")


def _parse_legacy_schematic_root(root: Dict[str, Any], name: str = "imported") -> Dict[str, Any]:
    width = int(root.get("Width", 0))
    height = int(root.get("Height", 0))
    length = int(root.get("Length", 0))
    if width <= 0 or height <= 0 or length <= 0:
        raise ValueError(f"Invalid legacy schematic dimensions ({width}x{height}x{length})")

    raw_blocks = bytes(root.get("Blocks") or b"")
    raw_data = bytes(root.get("Data") or b"")
    raw_add = bytes(root["AddBlocks"]) if isinstance(root.get("AddBlocks"), (bytes, bytearray)) else None

    block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    idx = 0
    for y in range(height):
        for z in range(length):
            for x in range(width):
                bid = raw_blocks[idx] if idx < len(raw_blocks) else 0
                if raw_add is not None and (idx >> 1) < len(raw_add):
                    b_add = raw_add[idx >> 1]
                    nibble = (b_add & 0x0F) if (idx & 1) == 0 else ((b_add >> 4) & 0x0F)
                    bid |= nibble << 8
                dat = raw_data[idx] if idx < len(raw_data) else 0
                idx += 1
                tpl = _legacy_id_to_block(bid, dat)
                if tpl is not None:
                    blk = dict(tpl)
                    if isinstance(blk.get("props"), dict):
                        blk["props"] = dict(blk["props"])
                    blk["pos"] = [x, y, z]
                    block_map[(x, y, z)] = blk

    inventories: List[Dict[str, Any]] = []
    for te in root.get("TileEntities", []) or []:
        if not isinstance(te, dict):
            continue
        tx, ty, tz = int(te.get("x", 0)), int(te.get("y", 0)), int(te.get("z", 0))
        blk = block_map.get((tx, ty, tz))
        if blk is not None:
            inv = _extract_inventory_from_nbt(te, blk)
            if inv is not None:
                inventories.append({"pos": [tx, ty, tz], **inv})

    we_origin = (
        float(root.get("WEOriginX", 0)),
        float(root.get("WEOriginY", 0)),
        float(root.get("WEOriginZ", 0)),
    )
    has_we_origin = any(k in root for k in ("WEOriginX", "WEOriginY", "WEOriginZ"))

    def _in_bounds(px: float, py: float, pz: float) -> bool:
        return (-1.0 <= px <= float(width) + 1.0) and (-1.0 <= py <= float(height) + 1.0) and (-1.0 <= pz <= float(length) + 1.0)

    entities: List[Dict[str, Any]] = []
    for raw_ent in root.get("Entities", []) or []:
        if not isinstance(raw_ent, dict):
            continue
        ent_off = (0.0, 0.0, 0.0)
        ep = raw_ent.get("Pos")
        if has_we_origin and isinstance(ep, (list, tuple)) and len(ep) >= 3:
            epx, epy, epz = float(ep[0]), float(ep[1]), float(ep[2])
            if not _in_bounds(epx, epy, epz) and _in_bounds(epx - we_origin[0], epy - we_origin[1], epz - we_origin[2]):
                ent_off = (-we_origin[0], -we_origin[1], -we_origin[2])
        parsed_ent = _parse_entity_nbt(raw_ent, origin_offset=ent_off)
        if parsed_ent is not None:
            entities.append(parsed_ent)
    entities = _link_nested_riders(entities)

    blocks = [blk for _, blk in sorted(block_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0]))]
    inputs, outputs = _auto_detect_ports(blocks)
    out: Dict[str, Any] = {
        "name": str(name),
        "blocks": blocks,
        "inputs": inputs,
        "outputs": outputs,
    }
    if inventories:
        out["inventories"] = inventories
    if entities:
        out["entities"] = entities
    if any(k in root for k in ("WEOffsetX", "WEOffsetY", "WEOffsetZ")):
        out["we_offset"] = [
            int(root.get("WEOffsetX", 0)),
            int(root.get("WEOffsetY", 0)),
            int(root.get("WEOffsetZ", 0)),
        ]
    return out


def load_legacy_schematic(path: str | Path) -> Dict[str, Any]:
    """Load a legacy MCEdit/WorldEdit Alpha/1.12 `.schematic` file (`Blocks` + `Data` + optional `AddBlocks`, `TileEntities`, `Entities`, `WEOffsetX/Y/Z`)."""
    p = Path(path)
    _, root = read_nbt_bytes(p.read_bytes())
    if not _is_legacy_schematic_root(root):
        raise ValueError(f"File is not a legacy MCEdit .schematic (missing Blocks/Data byte arrays): {p}")
    return _parse_legacy_schematic_root(root, name=p.stem)


# --- Bedrock Edition Structure (.mcstructure, Little-Endian Uncompressed NBT) ---
_BEDROCK_BLOCK_VERSION = 18163713  # Bedrock 1.21.x state schema version
_BEDROCK_FACING_FROM_INT: Dict[int, str] = {0: "down", 1: "up", 2: "north", 3: "south", 4: "west", 5: "east"}
_BEDROCK_FACING_TO_INT: Dict[str, int] = {v: k for k, v in _BEDROCK_FACING_FROM_INT.items()}
_BEDROCK_DIR_FROM_INT: Dict[int, str] = {0: "south", 1: "west", 2: "north", 3: "east"}
_BEDROCK_DIR_TO_INT: Dict[str, int] = {v: k for k, v in _BEDROCK_DIR_FROM_INT.items()}
_BEDROCK_WEIRDO_FROM_INT: Dict[int, str] = {0: "east", 1: "west", 2: "south", 3: "north"}
_BEDROCK_WEIRDO_TO_INT: Dict[str, int] = {v: k for k, v in _BEDROCK_WEIRDO_FROM_INT.items()}
_BEDROCK_RAIL_SHAPE_TO_INT: Dict[str, int] = {s: i for i, s in enumerate(_LEGACY_RAIL_SHAPES)}

_BEDROCK_TE_ID_FROM_JAVA: Dict[str, str] = {
    "minecraft:chest": "Chest",
    "minecraft:trapped_chest": "Chest",
    "minecraft:barrel": "Barrel",
    "minecraft:hopper": "Hopper",
    "minecraft:dropper": "Dropper",
    "minecraft:dispenser": "Dispenser",
    "minecraft:furnace": "Furnace",
    "minecraft:blast_furnace": "BlastFurnace",
    "minecraft:smoker": "Smoker",
    "minecraft:shulker_box": "ShulkerBox",
    "minecraft:sign": "Sign",
    "minecraft:hanging_sign": "HangingSign",
    "minecraft:crafter": "Crafter",
    "minecraft:lectern": "Lectern",
    "minecraft:brewing_stand": "BrewingStand",
    "minecraft:chiseled_bookshelf": "ChiseledBookshelf",
    "minecraft:jukebox": "Jukebox",
    "minecraft:decorated_pot": "DecoratedPot",
    "minecraft:beehive": "Beehive",
    "minecraft:banner": "Banner",
    "minecraft:beacon": "Beacon",
    "minecraft:command_block": "CommandBlock",
    "minecraft:copper_chest": "CopperChest",
    "minecraft:shelf": "Shelf",
    "minecraft:trial_spawner": "TrialSpawner",
    "minecraft:vault": "Vault",
    "minecraft:campfire": "Campfire",
    "minecraft:mob_spawner": "MobSpawner",
}

_BEDROCK_TRIAL_SPAWNER_STATES: Tuple[str, ...] = (
    "inactive",
    "waiting_for_players",
    "active",
    "waiting_for_reward_ejection",
    "ejecting_reward",
    "cooldown",
)
_BEDROCK_TRIAL_SPAWNER_STATE_TO_INT: Dict[str, int] = {s: i for i, s in enumerate(_BEDROCK_TRIAL_SPAWNER_STATES)}
_BEDROCK_MULTIFACE_FACES: Tuple[str, ...] = ("down", "up", "south", "west", "north", "east")
_BEDROCK_SHELF_CHAIN_FROM_INT: Dict[int, str] = {0: "unconnected", 1: "right", 2: "center", 3: "left"}
_BEDROCK_SHELF_CHAIN_TO_INT: Dict[str, int] = {v: k for k, v in _BEDROCK_SHELF_CHAIN_FROM_INT.items()}
_BEDROCK_TURTLE_EGG_COUNT_FROM_STR: Dict[str, str] = {
    "one_egg": "1",
    "two_egg": "2",
    "three_egg": "3",
    "four_egg": "4",
}
_BEDROCK_TURTLE_EGG_COUNT_TO_STR: Dict[str, str] = {v: k for k, v in _BEDROCK_TURTLE_EGG_COUNT_FROM_STR.items()}
_BEDROCK_CRACKED_STATE_FROM_STR: Dict[str, str] = {
    "no_cracks": "0",
    "cracked": "1",
    "max_cracked": "2",
}
_BEDROCK_CRACKED_STATE_TO_STR: Dict[str, str] = {v: k for k, v in _BEDROCK_CRACKED_STATE_FROM_STR.items()}
_BEDROCK_BELL_ATTACH_FROM_STR: Dict[str, str] = {
    "standing": "floor",
    "hanging": "ceiling",
    "side": "single_wall",
    "multiple": "double_wall",
}
_BEDROCK_BELL_ATTACH_TO_STR: Dict[str, str] = {v: k for k, v in _BEDROCK_BELL_ATTACH_FROM_STR.items()}
_BEDROCK_ANVIL_DAMAGE_TO_JAVA: Dict[str, str] = {
    "undamaged": "anvil",
    "slightly_damaged": "chipped_anvil",
    "very_damaged": "damaged_anvil",
    "broken": "damaged_anvil",
}
_JAVA_ANVIL_TO_BEDROCK_DAMAGE: Dict[str, str] = {
    "anvil": "undamaged",
    "chipped_anvil": "slightly_damaged",
    "damaged_anvil": "very_damaged",
}


def _bedrock_bool(val: Any, default: bool = False) -> bool:
    if val is None:
        return default
    if isinstance(val, bool):
        return val
    if isinstance(val, (int, float)):
        return val != 0
    return str(val).strip().lower() in ("true", "1", "yes")


def _bedrock_cardinal(states: Dict[str, Any], default: str = "north", weirdo: bool = False) -> str:
    cd = states.get("minecraft:cardinal_direction")
    if isinstance(cd, str) and cd.lower() in ("north", "south", "east", "west"):
        return cd.lower()
    if weirdo and "weirdo_direction" in states:
        return _BEDROCK_WEIRDO_FROM_INT.get(int(states["weirdo_direction"]) & 3, default)
    if "direction" in states:
        table = _BEDROCK_WEIRDO_FROM_INT if weirdo else _BEDROCK_DIR_FROM_INT
        return table.get(int(states["direction"]) & 3, default)
    if "facing_direction" in states:
        f = _BEDROCK_FACING_FROM_INT.get(int(states["facing_direction"]), default)
        return f if f in ("north", "south", "east", "west") else default
    return default


def _bedrock_facing6(states: Dict[str, Any], default: str = "north") -> str:
    mfd = states.get("minecraft:facing_direction")
    if isinstance(mfd, str) and mfd.lower() in ("down", "up", "north", "south", "west", "east"):
        return mfd.lower()
    if "facing_direction" in states:
        return _BEDROCK_FACING_FROM_INT.get(int(states["facing_direction"]), default)
    return default


def _from_bedrock_blockstate(name: str, states: Optional[Dict[str, Any]] = None) -> Optional[Dict[str, Any]]:
    """Convert a Bedrock `.mcstructure` block_palette entry (`name` + `states`) to an RSEngineMC block dict."""
    states = states or {}
    short = _strip_ns(str(name)).lower()
    if short in ("air", "structure_void"):
        return None

    # Redstone dust
    if short == "redstone_wire":
        return {"type": "dust", "power": max(0, min(15, int(states.get("redstone_signal", 0))))}
    # Redstone torch
    if short in ("redstone_torch", "unlit_redstone_torch"):
        lit = short == "redstone_torch"
        tfd = str(states.get("torch_facing_direction", "top")).lower()
        if tfd in ("top", "unknown", ""):
            return {"type": "torch", "attached": "down", "lit": lit}
        return {"type": "torch", "attached": OPPOSITE_DIR.get(tfd, "west"), "lit": lit}
    # Repeater
    if short in ("unpowered_repeater", "powered_repeater", "repeater"):
        mc_facing = _bedrock_cardinal(states, default="west")
        delay = max(1, min(4, int(states.get("repeater_delay", 0)) + 1))
        powered = (short == "powered_repeater") or _bedrock_bool(states.get("powered_bit"), False)
        return {
            "type": "repeater",
            "facing": OPPOSITE_DIR.get(mc_facing, "east"),
            "delay": delay,
            "powered": powered,
            "locked": _bedrock_bool(states.get("locked"), False),
        }
    # Comparator
    if short in ("unpowered_comparator", "powered_comparator", "comparator"):
        mc_facing = _bedrock_cardinal(states, default="west")
        mode = "subtract" if _bedrock_bool(states.get("output_subtract_bit"), False) else "compare"
        powered = (short == "powered_comparator") or _bedrock_bool(states.get("output_lit_bit"), False)
        return {
            "type": "comparator",
            "facing": OPPOSITE_DIR.get(mc_facing, "east"),
            "mode": mode,
            "output": 15 if powered else 0,
        }
    # Observer
    if short == "observer":
        return {
            "type": "observer",
            "facing": _bedrock_facing6(states, default="west"),
            "powered": _bedrock_bool(states.get("powered_bit"), False),
        }
    # Pistons
    if short in ("piston", "sticky_piston"):
        return {
            "type": short,
            "facing": _bedrock_facing6(states, default="east"),
            "extended": _bedrock_bool(states.get("extended"), False),
        }
    if short in ("piston_arm_collision", "sticky_piston_arm_collision", "pistonarmcollision", "stickypistonarmcollision"):
        return {
            "type": "piston_head",
            "facing": _bedrock_facing6(states, default="east"),
            "sticky": "sticky" in short,
        }
    # Lamps & Copper Bulbs
    if short in ("redstone_lamp", "lit_redstone_lamp"):
        return {"type": "lamp", "lit": short == "lit_redstone_lamp"}
    if short == "copper_bulb" or short.endswith("_copper_bulb"):
        blk_cb: Dict[str, Any] = {
            "type": "copper_bulb",
            "lit": _bedrock_bool(states.get("lit"), False),
            "powered": _bedrock_bool(states.get("powered_bit"), False),
        }
        if short != "copper_bulb":
            blk_cb["_mc_id"] = short
            blk_cb["props"] = {"_mc_id": short}
        return blk_cb
    # Lever
    if short == "lever":
        ld = str(states.get("lever_direction", "up_north_south")).lower()
        powered = _bedrock_bool(states.get("open_bit"), False)
        if ld.startswith("up_"):
            return {"type": "lever", "attached": "down", "powered": powered, "props": {"face": "floor", "facing": "east" if "east" in ld else "north"}}
        if ld.startswith("down_"):
            return {"type": "lever", "attached": "up", "powered": powered, "props": {"face": "ceiling", "facing": "east" if "east" in ld else "north"}}
        att = OPPOSITE_DIR.get(ld, "west")
        return {"type": "lever", "attached": att, "powered": powered, "props": {"face": "wall", "facing": ld if ld in ("north", "south", "east", "west") else "east"}}
    # Buttons
    if short == "wooden_button" or short.endswith("_button"):
        java_name = "oak_button" if short == "wooden_button" else short
        f6 = _bedrock_facing6(states, default="up")
        pw = "true" if _bedrock_bool(states.get("button_pressed_bit"), False) else "false"
        if f6 == "up":
            return from_minecraft_blockstate(java_name, {"face": "floor", "facing": "north", "powered": pw})
        if f6 == "down":
            return from_minecraft_blockstate(java_name, {"face": "ceiling", "facing": "north", "powered": pw})
        return from_minecraft_blockstate(java_name, {"face": "wall", "facing": f6, "powered": pw})
    # Trapdoors
    if short == "trapdoor" or short.endswith("_trapdoor"):
        java_td = "oak_trapdoor" if short == "trapdoor" else short
        return from_minecraft_blockstate(
            java_td,
            {
                "facing": _bedrock_cardinal(states, default="north", weirdo=True),
                "open": "true" if _bedrock_bool(states.get("open_bit"), False) else "false",
                "half": "top" if _bedrock_bool(states.get("upside_down_bit"), False) else "bottom",
            },
        )
    # Doors
    if short == "wooden_door" or short.endswith("_door"):
        java_door = "oak_door" if short == "wooden_door" else short
        return from_minecraft_blockstate(
            java_door,
            {
                "facing": _bedrock_cardinal(states, default="north"),
                "open": "true" if _bedrock_bool(states.get("open_bit"), False) else "false",
                "half": "upper" if _bedrock_bool(states.get("upper_block_bit"), False) else "lower",
                "hinge": "right" if _bedrock_bool(states.get("door_hinge_bit"), False) else "left",
            },
        )
    # Fence gates
    if short == "fence_gate" or short.endswith("_fence_gate"):
        java_fg = "oak_fence_gate" if short == "fence_gate" else short
        return from_minecraft_blockstate(
            java_fg,
            {
                "facing": _bedrock_cardinal(states, default="north"),
                "open": "true" if _bedrock_bool(states.get("open_bit"), False) else "false",
                "in_wall": "true" if _bedrock_bool(states.get("in_wall_bit"), False) else "false",
            },
        )
    # Stairs
    if short.endswith("_stairs"):
        return from_minecraft_blockstate(
            short,
            {
                "facing": _bedrock_cardinal(states, default="north", weirdo=True),
                "half": "top" if _bedrock_bool(states.get("upside_down_bit"), False) else "bottom",
            },
        )
    # Slabs
    if short.endswith("_slab"):
        vh = str(states.get("minecraft:vertical_half", "")).lower()
        if vh in ("top", "bottom"):
            stype = vh
        elif _bedrock_bool(states.get("top_slot_bit"), False):
            stype = "top"
        else:
            stype = "bottom"
        return from_minecraft_blockstate(short, {"type": stype})
    # Hopper / Dropper / Dispenser
    if short == "hopper":
        return {
            "type": "hopper",
            "facing": _bedrock_facing6(states, default="down"),
            "locked": _bedrock_bool(states.get("toggle_bit"), False),
            "items": 0,
            "cooldown": 0,
        }
    if short in ("dropper", "dispenser"):
        blk_dd: Dict[str, Any] = {
            "type": short,
            "facing": _bedrock_facing6(states, default="east"),
            "triggered": _bedrock_bool(states.get("triggered_bit"), False),
        }
        if short == "dropper":
            blk_dd["items"] = 0
        return blk_dd
    # Containers
    if short == "barrel":
        return from_minecraft_blockstate(
            "barrel",
            {"facing": _bedrock_facing6(states, default="up"), "open": "true" if _bedrock_bool(states.get("open_bit"), False) else "false"},
        )
    if short in ("chest", "trapped_chest"):
        return from_minecraft_blockstate(short, {"facing": _bedrock_cardinal(states, default="north"), "type": "single"})
    if short in ("furnace", "lit_furnace", "blast_furnace", "lit_blast_furnace", "smoker", "lit_smoker"):
        is_lit = short.startswith("lit_")
        base_f = short[4:] if is_lit else short
        return from_minecraft_blockstate(base_f, {"facing": _bedrock_cardinal(states, default="north"), "lit": "true" if is_lit else "false"})
    if short == "lectern":
        return from_minecraft_blockstate(
            "lectern",
            {"facing": _bedrock_cardinal(states, default="north"), "powered": "true" if _bedrock_bool(states.get("powered_bit"), False) else "false"},
        )
    if short == "composter":
        return from_minecraft_blockstate("composter", {"level": str(int(states.get("composter_fill_level", 0)))})
    if short == "cauldron":
        fl = int(states.get("fill_level", 0))
        liq = str(states.get("cauldron_liquid", "water")).lower()
        if fl <= 0:
            return from_minecraft_blockstate("cauldron")
        if liq == "lava":
            return from_minecraft_blockstate("lava_cauldron")
        if liq == "powder_snow":
            return from_minecraft_blockstate("powder_snow_cauldron", {"level": str(max(1, min(3, (fl + 1) // 2)))})
        return from_minecraft_blockstate("water_cauldron", {"level": str(max(1, min(3, (fl + 1) // 2)))})
    if short == "crafter":
        return from_minecraft_blockstate(
            "crafter",
            {
                "orientation": str(states.get("orientation", "north_up")),
                "triggered": "true" if _bedrock_bool(states.get("triggered_bit"), False) else "false",
                "crafting": "true" if _bedrock_bool(states.get("crafting"), False) else "false",
            },
        )
    if short == "undyed_shulker_box":
        return from_minecraft_blockstate("shulker_box")
    if short == "shulker_box" or short.endswith("_shulker_box"):
        col = states.get("color")
        if short == "shulker_box" and isinstance(col, str) and col:
            return from_minecraft_blockstate(f"{col.lower()}_shulker_box")
        return from_minecraft_blockstate(short)
    # Rails
    if short in ("rail", "golden_rail", "powered_rail", "activator_rail", "detector_rail"):
        j_rail = "powered_rail" if short == "golden_rail" else short
        rd = int(states.get("rail_direction", 0))
        shape = _LEGACY_RAIL_SHAPES[rd] if 0 <= rd < len(_LEGACY_RAIL_SHAPES) else "north_south"
        pw = "true" if _bedrock_bool(states.get("rail_data_bit"), False) else "false"
        return from_minecraft_blockstate(j_rail, {"shape": shape, "powered": pw})
    # Pressure plates
    if short == "wooden_pressure_plate" or short.endswith("_pressure_plate"):
        j_pp = "oak_pressure_plate" if short == "wooden_pressure_plate" else short
        rs = int(states.get("redstone_signal", 0))
        if j_pp in ("light_weighted_pressure_plate", "heavy_weighted_pressure_plate"):
            return from_minecraft_blockstate(j_pp, {"power": str(rs)})
        return from_minecraft_blockstate(j_pp, {"powered": "true" if rs > 0 else "false"})
    # Daylight detector / Sculk / Target
    if short in ("daylight_detector", "daylight_detector_inverted"):
        return from_minecraft_blockstate(
            "daylight_detector",
            {"inverted": "true" if short.endswith("_inverted") else "false", "power": str(int(states.get("redstone_signal", 0)))},
        )
    if short in ("sculk_sensor", "calibrated_sculk_sensor"):
        p_ss = 15 if _bedrock_bool(states.get("powered_bit"), False) else int(states.get("redstone_signal", 0))
        sprops: Dict[str, str] = {"power": str(p_ss)}
        if short == "calibrated_sculk_sensor":
            sprops["facing"] = _bedrock_cardinal(states, default="north")
        return from_minecraft_blockstate(short, sprops)
    if short == "target":
        return from_minecraft_blockstate("target", {"power": str(int(states.get("redstone_signal", 0)))})
    # Fluids & special blocks
    if short in ("water", "flowing_water"):
        return {"type": "water", "level": int(states.get("liquid_depth", 0))}
    if short in ("lava", "flowing_lava"):
        return {"type": "lava", "level": int(states.get("liquid_depth", 0))}
    if short == "bubble_column":
        return {"type": "bubble_column", "upward": not _bedrock_bool(states.get("drag_down"), False)}
    if short == "slime":
        return {"type": "slime"}
    if short in ("standing_sign", "wall_sign"):
        j_sign = "oak_wall_sign" if short == "wall_sign" else "oak_sign"
        if short == "wall_sign":
            return from_minecraft_blockstate(j_sign, {"facing": _bedrock_facing6(states, default="north")})
        return from_minecraft_blockstate(j_sign, {"rotation": str(int(states.get("ground_sign_direction", 0)) % 16)})
    # Chiseled Bookshelf (Bedrock uses `books_stored` 0..63 bitmask + `direction` 0..3)
    if short == "chiseled_bookshelf":
        mask = max(0, min(63, int(states.get("books_stored", 0))))
        bprops_bs: Dict[str, str] = {"facing": _bedrock_cardinal(states, default="north")}
        for i in range(6):
            bprops_bs[f"slot_{i}_occupied"] = "true" if ((mask >> i) & 1) else "false"
        blk_bs = from_minecraft_blockstate("chiseled_bookshelf", bprops_bs)
        if blk_bs is not None:
            blk_bs["occupied_slots"] = mask
        return blk_bs
    # Lightning Rod & oxidized/waxed variants (Bedrock uses `facing_direction` 0..5 + `powered_bit`)
    if short == "lightning_rod" or short.endswith("_lightning_rod"):
        fac_lr = _bedrock_facing6(states, default="up")
        pw_lr = "true" if _bedrock_bool(states.get("powered_bit"), False) else "false"
        return from_minecraft_blockstate(short, {"facing": fac_lr, "powered": pw_lr})
    # Sponge & Wet Sponge (Bedrock uses `sponge[sponge_type=dry|wet]` or `wet_sponge`)
    if short == "sponge":
        stype_sp = str(states.get("sponge_type", "dry")).strip().lower()
        return from_minecraft_blockstate("wet_sponge" if stype_sp == "wet" else "sponge")
    if short == "wet_sponge":
        return from_minecraft_blockstate("wet_sponge")
    # Redstone Ore & Deepslate Redstone Ore (Bedrock splits lit variants into `lit_*_redstone_ore`)
    if short in ("redstone_ore", "lit_redstone_ore", "deepslate_redstone_ore", "lit_deepslate_redstone_ore"):
        is_lit_ore = short.startswith("lit_")
        base_ore = short[4:] if is_lit_ore else short
        blk_ore = from_minecraft_blockstate(base_ore, {"lit": "true" if is_lit_ore else "false"})
        if blk_ore is not None and is_lit_ore:
            blk_ore["lit"] = True
        return blk_ore
    # Command Blocks (Bedrock uses `facing_direction` + `conditional_bit`)
    if short in ("command_block", "repeating_command_block", "chain_command_block"):
        return from_minecraft_blockstate(
            short,
            {
                "facing": _bedrock_facing6(states, default="north"),
                "conditional": "true" if _bedrock_bool(states.get("conditional_bit"), False) else "false",
            },
        )
    # 1.21 Trial Spawner & Vault
    if short == "trial_spawner":
        raw_ts = states.get("trial_spawner_state", 1)
        if isinstance(raw_ts, int) and not isinstance(raw_ts, bool):
            ts_str = _BEDROCK_TRIAL_SPAWNER_STATES[raw_ts] if 0 <= raw_ts < len(_BEDROCK_TRIAL_SPAWNER_STATES) else "waiting_for_players"
        else:
            ts_str = str(raw_ts or "waiting_for_players").strip().lower()
        om_s = "true" if _bedrock_bool(states.get("ominous"), False) else "false"
        return from_minecraft_blockstate("trial_spawner", {"trial_spawner_state": ts_str, "ominous": om_s})
    if short == "vault":
        v_str = str(states.get("vault_state") or "inactive").strip().lower()
        om_s = "true" if _bedrock_bool(states.get("ominous"), False) else "false"
        fac_v = _bedrock_cardinal(states, default="north")
        return from_minecraft_blockstate("vault", {"facing": fac_v, "ominous": om_s, "vault_state": v_str})
    # 1.21.4 Pale Garden blocks
    if short == "creaking_heart":
        ax = str(states.get("pillar_axis") or states.get("axis") or "y").strip().lower()
        ch_st = str(states.get("creaking_heart_state") or "").strip().lower()
        if ch_st not in ("uprooted", "dormant", "awake"):
            ch_st = "awake" if _bedrock_bool(states.get("active"), False) else "uprooted"
        ch_p: Dict[str, str] = {"axis": ax if ax in ("x", "y", "z") else "y", "creaking_heart_state": ch_st}
        if "natural" in states:
            ch_p["natural"] = "true" if _bedrock_bool(states.get("natural"), False) else "false"
        return from_minecraft_blockstate("creaking_heart", ch_p)
    if short == "pale_hanging_moss":
        return from_minecraft_blockstate("pale_hanging_moss", {"tip": "true" if _bedrock_bool(states.get("tip"), False) else "false"})
    if short in ("open_eyeblossom", "closed_eyeblossom"):
        return from_minecraft_blockstate(short)
    if short == "resin_clump":
        bits = int(states.get("multi_face_direction_bits", 0))
        rc_p: Dict[str, str] = {}
        for b_i, fname in enumerate(_BEDROCK_MULTIFACE_FACES):
            if (bits >> b_i) & 1:
                rc_p[fname] = "true"
        return from_minecraft_blockstate("resin_clump", rc_p)
    # Copper Chest & Shelf (1.21.9-26.1 Copper Age)
    if short == "copper_chest" or short.endswith("_copper_chest"):
        return from_minecraft_blockstate(short, {"facing": _bedrock_cardinal(states, default="north"), "type": "single"})
    if short == "shelf" or short.endswith("_shelf"):
        sh_p: Dict[str, str] = {"facing": _bedrock_cardinal(states, default="north")}
        if "powered_bit" in states:
            sh_p["powered"] = "true" if _bedrock_bool(states.get("powered_bit"), False) else "false"
        if "powered_shelf_type" in states:
            sh_p["side_chain"] = _BEDROCK_SHELF_CHAIN_FROM_INT.get(int(states["powered_shelf_type"]), "unconnected")
        elif "side_chain" in states:
            sh_p["side_chain"] = str(states["side_chain"]).strip().lower()
        return from_minecraft_blockstate(short, sh_p)
    # Brewing Stand, Decorated Pot & Beehive / Bee Nest
    if short == "brewing_stand":
        return from_minecraft_blockstate(
            "brewing_stand",
            {
                "has_bottle_0": "true" if _bedrock_bool(states.get("brewing_stand_slot_a_bit"), False) else "false",
                "has_bottle_1": "true" if _bedrock_bool(states.get("brewing_stand_slot_b_bit"), False) else "false",
                "has_bottle_2": "true" if _bedrock_bool(states.get("brewing_stand_slot_c_bit"), False) else "false",
            },
        )
    if short == "decorated_pot":
        return from_minecraft_blockstate("decorated_pot", {"facing": _bedrock_cardinal(states, default="north")})
    if short in ("beehive", "bee_nest"):
        bh_p: Dict[str, str] = {"facing": _bedrock_cardinal(states, default="north")}
        if "honey_level" in states:
            bh_p["honey_level"] = str(max(0, min(5, int(states["honey_level"]))))
        blk_bh = from_minecraft_blockstate(short, bh_p)
        if blk_bh is not None and "honey_level" in states:
            blk_bh["honey_level"] = max(0, min(5, int(states["honey_level"])))
        return blk_bh
    # Wave 15 Bedrock Blockstate Parity: fire/soul_fire, portal, scaffolding, anvil, turtle_egg, bell, campfire, respawn_anchor, chorus_flower, sea_pickle, enchanting_table
    if short == "fire":
        return from_minecraft_blockstate("fire", {"age": str(max(0, min(15, int(states.get("age", 0)))))})
    if short == "soul_fire":
        return from_minecraft_blockstate("soul_fire")
    if short in ("portal", "nether_portal"):
        p_ax = str(states.get("portal_axis") or states.get("axis") or "x").strip().lower()
        return from_minecraft_blockstate("nether_portal", {"axis": "z" if p_ax == "z" else "x"})
    if short == "scaffolding":
        stab = max(0, min(7, int(states.get("stability", states.get("distance", 0)))))
        btm = _bedrock_bool(states.get("stability_check", states.get("bottom")), False)
        return from_minecraft_blockstate("scaffolding", {"distance": str(stab), "bottom": "true" if btm else "false"})
    if short in ("anvil", "chipped_anvil", "damaged_anvil"):
        if short == "anvil":
            dmg_s = str(states.get("damage") or "undamaged").strip().lower()
            java_anvil = _BEDROCK_ANVIL_DAMAGE_TO_JAVA.get(dmg_s, "anvil")
        else:
            java_anvil = short
        return from_minecraft_blockstate(java_anvil, {"facing": _bedrock_cardinal(states, default="north")})
    if short == "turtle_egg":
        ec_raw = str(states.get("turtle_egg_count") or "").strip().lower()
        eggs_s = _BEDROCK_TURTLE_EGG_COUNT_FROM_STR.get(ec_raw, str(max(1, min(4, int(states.get("eggs", 1))))))
        cs_raw = str(states.get("cracked_state") or "").strip().lower()
        hatch_s = _BEDROCK_CRACKED_STATE_FROM_STR.get(cs_raw, str(max(0, min(2, int(states.get("hatch", 0))))))
        return from_minecraft_blockstate("turtle_egg", {"eggs": eggs_s, "hatch": hatch_s})
    if short == "bell":
        att_raw = str(states.get("attachment") or "standing").strip().lower()
        att_j = _BEDROCK_BELL_ATTACH_FROM_STR.get(att_raw, att_raw if att_raw in ("floor", "ceiling", "single_wall", "double_wall") else "floor")
        fac_b = _bedrock_cardinal(states, default="north")
        pw_b = "true" if _bedrock_bool(states.get("toggle_bit", states.get("powered")), False) else "false"
        return from_minecraft_blockstate("bell", {"attachment": att_j, "facing": fac_b, "powered": pw_b})
    if short in ("campfire", "soul_campfire"):
        fac_cf = _bedrock_cardinal(states, default="north")
        if "extinguished" in states:
            lit_cf = not _bedrock_bool(states.get("extinguished"), False)
        else:
            lit_cf = _bedrock_bool(states.get("lit"), True)
        return from_minecraft_blockstate(short, {"facing": fac_cf, "lit": "true" if lit_cf else "false"})
    if short == "respawn_anchor":
        chg = max(0, min(4, int(states.get("respawn_anchor_charge", states.get("charges", 0)))))
        return from_minecraft_blockstate("respawn_anchor", {"charges": str(chg)})
    if short == "chorus_flower":
        age_cf = max(0, min(5, int(states.get("age", 0))))
        return from_minecraft_blockstate("chorus_flower", {"age": str(age_cf)})
    if short == "sea_pickle":
        if "cluster_count" in states:
            pk = max(1, min(4, int(states["cluster_count"]) + 1))
        else:
            pk = max(1, min(4, int(states.get("pickles", 1))))
        sp_props: Dict[str, str] = {"pickles": str(pk)}
        if "dead_bit" in states:
            sp_props["waterlogged"] = "false" if _bedrock_bool(states.get("dead_bit"), False) else "true"
        elif "waterlogged" in states:
            sp_props["waterlogged"] = "true" if _bedrock_bool(states.get("waterlogged"), False) else "false"
        return from_minecraft_blockstate("sea_pickle", sp_props)
    if short in ("enchanting_table", "enchantment_table"):
        return from_minecraft_blockstate("enchanting_table")

    # Generic fallback: convert states cleanly to strings
    clean_props: Dict[str, str] = {}
    for k, v in states.items():
        if k == "minecraft:cardinal_direction":
            clean_props["facing"] = str(v)
        elif k == "minecraft:facing_direction":
            clean_props["facing"] = str(v)
        elif k == "facing_direction":
            clean_props["facing"] = _BEDROCK_FACING_FROM_INT.get(int(v), "north")
        else:
            clean_props[str(k)] = "true" if v is True else ("false" if v is False else str(v))
    return from_minecraft_blockstate(short, clean_props)


def _to_bedrock_blockstate(blk: Dict[str, Any], waterlogged: bool = False) -> Tuple[str, Dict[str, Any]]:
    """Convert an RSEngineMC block dict into a Bedrock `.mcstructure` `(name, states_nbt)` pair."""
    state_str = to_minecraft_blockstate(blk, waterlogged=False)
    bname, props = parse_blockstate_string(state_str)
    short = _strip_ns(bname).lower()
    is_wl = bool(
        waterlogged
        or blk.get("waterlogged") is True
        or (isinstance(blk.get("props"), dict) and str(blk["props"].get("waterlogged", "")).lower() == "true")
    )

    if short == "redstone_wire":
        return "minecraft:redstone_wire", {"redstone_signal": nbt_int(_int_prop(props, "power", 0))}
    if short == "redstone_torch":
        lit = _bool_prop(props, "lit", True)
        return ("minecraft:redstone_torch" if lit else "minecraft:unlit_redstone_torch"), {"torch_facing_direction": nbt_str("top")}
    if short == "redstone_wall_torch":
        lit = _bool_prop(props, "lit", True)
        fac = props.get("facing", "east")
        return ("minecraft:redstone_torch" if lit else "minecraft:unlit_redstone_torch"), {"torch_facing_direction": nbt_str(fac)}
    if short == "repeater":
        pw = _bool_prop(props, "powered", False)
        delay = max(1, min(4, _int_prop(props, "delay", 1)))
        fac = props.get("facing", "west")
        return (
            ("minecraft:powered_repeater" if pw else "minecraft:unpowered_repeater"),
            {
                "minecraft:cardinal_direction": nbt_str(fac),
                "repeater_delay": nbt_int(delay - 1),
            },
        )
    if short == "comparator":
        pw = _bool_prop(props, "powered", False)
        sub = props.get("mode", "compare") == "subtract"
        fac = props.get("facing", "west")
        return (
            ("minecraft:powered_comparator" if pw else "minecraft:unpowered_comparator"),
            {
                "minecraft:cardinal_direction": nbt_str(fac),
                "output_subtract_bit": nbt_byte(1 if sub else 0),
                "output_lit_bit": nbt_byte(1 if pw else 0),
            },
        )
    if short == "observer":
        fac = props.get("facing", "west")
        pw = _bool_prop(props, "powered", False)
        return (
            "minecraft:observer",
            {
                "minecraft:facing_direction": nbt_str(fac),
                "powered_bit": nbt_byte(1 if pw else 0),
            },
        )
    if short in ("piston", "sticky_piston"):
        fac = props.get("facing", "east")
        return f"minecraft:{short}", {"facing_direction": nbt_int(_BEDROCK_FACING_TO_INT.get(fac, 5))}
    if short == "piston_head":
        fac = props.get("facing", "east")
        is_sticky = props.get("type", "normal") == "sticky"
        nm = "minecraft:sticky_piston_arm_collision" if is_sticky else "minecraft:piston_arm_collision"
        return nm, {"facing_direction": nbt_int(_BEDROCK_FACING_TO_INT.get(fac, 5))}
    if short == "redstone_lamp":
        return ("minecraft:lit_redstone_lamp" if _bool_prop(props, "lit", False) else "minecraft:redstone_lamp"), {}
    if short == "copper_bulb" or short.endswith("_copper_bulb"):
        return f"minecraft:{short}", {
            "lit": nbt_byte(1 if _bool_prop(props, "lit", False) else 0),
            "powered_bit": nbt_byte(1 if _bool_prop(props, "powered", False) else 0),
        }
    if short == "lever":
        face = props.get("face", "floor")
        fac = props.get("facing", "north")
        pw = _bool_prop(props, "powered", False)
        if face == "floor":
            ld = "up_east_west" if fac in ("east", "west") else "up_north_south"
        elif face == "ceiling":
            ld = "down_east_west" if fac in ("east", "west") else "down_north_south"
        else:
            ld = fac if fac in ("north", "south", "east", "west") else "east"
        return "minecraft:lever", {"lever_direction": nbt_str(ld), "open_bit": nbt_byte(1 if pw else 0)}
    if short.endswith("_button"):
        b_id = "wooden_button" if short == "oak_button" else short
        face = props.get("face", "floor")
        fac = props.get("facing", "north")
        f_int = 1 if face == "floor" else (0 if face == "ceiling" else _BEDROCK_FACING_TO_INT.get(fac, 2))
        return f"minecraft:{b_id}", {
            "facing_direction": nbt_int(f_int),
            "button_pressed_bit": nbt_byte(1 if _bool_prop(props, "powered", False) else 0),
        }
    if short.endswith("_trapdoor"):
        b_id = "trapdoor" if short == "oak_trapdoor" else short
        fac = props.get("facing", "north")
        return f"minecraft:{b_id}", {
            "direction": nbt_int(_BEDROCK_WEIRDO_TO_INT.get(fac, 3)),
            "open_bit": nbt_byte(1 if _bool_prop(props, "open", False) else 0),
            "upside_down_bit": nbt_byte(1 if props.get("half") == "top" else 0),
        }
    if short.endswith("_door"):
        b_id = "wooden_door" if short == "oak_door" else short
        fac = props.get("facing", "north")
        return f"minecraft:{b_id}", {
            "minecraft:cardinal_direction": nbt_str(fac),
            "open_bit": nbt_byte(1 if _bool_prop(props, "open", False) else 0),
            "upper_block_bit": nbt_byte(1 if props.get("half") == "upper" else 0),
            "door_hinge_bit": nbt_byte(1 if props.get("hinge") == "right" else 0),
        }
    if short.endswith("_fence_gate"):
        b_id = "fence_gate" if short == "oak_fence_gate" else short
        fac = props.get("facing", "north")
        return f"minecraft:{b_id}", {
            "minecraft:cardinal_direction": nbt_str(fac),
            "open_bit": nbt_byte(1 if _bool_prop(props, "open", False) else 0),
            "in_wall_bit": nbt_byte(1 if _bool_prop(props, "in_wall", False) else 0),
        }
    if short.endswith("_stairs"):
        fac = props.get("facing", "north")
        return f"minecraft:{short}", {
            "weirdo_direction": nbt_int(_BEDROCK_WEIRDO_TO_INT.get(fac, 3)),
            "upside_down_bit": nbt_byte(1 if props.get("half") == "top" else 0),
        }
    if short.endswith("_slab"):
        vh = "top" if props.get("type") == "top" else "bottom"
        return f"minecraft:{short}", {"minecraft:vertical_half": nbt_str(vh)}
    if short == "hopper":
        fac = props.get("facing", "down")
        locked = not _bool_prop(props, "enabled", True)
        return "minecraft:hopper", {
            "facing_direction": nbt_int(_BEDROCK_FACING_TO_INT.get(fac, 0)),
            "toggle_bit": nbt_byte(1 if locked else 0),
        }
    if short in ("dropper", "dispenser"):
        fac = props.get("facing", "east")
        return f"minecraft:{short}", {
            "facing_direction": nbt_int(_BEDROCK_FACING_TO_INT.get(fac, 5)),
            "triggered_bit": nbt_byte(1 if _bool_prop(props, "triggered", False) else 0),
        }
    if short == "barrel":
        fac = props.get("facing", "up")
        return "minecraft:barrel", {
            "facing_direction": nbt_int(_BEDROCK_FACING_TO_INT.get(fac, 1)),
            "open_bit": nbt_byte(1 if _bool_prop(props, "open", False) else 0),
        }
    if short in ("chest", "trapped_chest"):
        return f"minecraft:{short}", {"minecraft:cardinal_direction": nbt_str(props.get("facing", "north"))}
    if short in ("furnace", "blast_furnace", "smoker"):
        is_lit = _bool_prop(props, "lit", False)
        nm = f"minecraft:lit_{short}" if is_lit else f"minecraft:{short}"
        return nm, {"minecraft:cardinal_direction": nbt_str(props.get("facing", "north"))}
    if short == "lectern":
        return "minecraft:lectern", {
            "minecraft:cardinal_direction": nbt_str(props.get("facing", "north")),
            "powered_bit": nbt_byte(1 if _bool_prop(props, "powered", False) else 0),
        }
    if short == "composter":
        return "minecraft:composter", {"composter_fill_level": nbt_int(_int_prop(props, "level", 0))}
    if short in ("cauldron", "water_cauldron", "lava_cauldron", "powder_snow_cauldron"):
        if short == "lava_cauldron":
            return "minecraft:cauldron", {"fill_level": nbt_int(6), "cauldron_liquid": nbt_str("lava")}
        if short == "cauldron":
            return "minecraft:cauldron", {"fill_level": nbt_int(0), "cauldron_liquid": nbt_str("water")}
        lvl = _int_prop(props, "level", 1)
        liq = "powder_snow" if short == "powder_snow_cauldron" else "water"
        return "minecraft:cauldron", {"fill_level": nbt_int(min(6, lvl * 2)), "cauldron_liquid": nbt_str(liq)}
    if short == "crafter":
        return "minecraft:crafter", {
            "orientation": nbt_str(props.get("orientation", "north_up")),
            "triggered_bit": nbt_byte(1 if _bool_prop(props, "triggered", False) else 0),
            "crafting": nbt_byte(1 if _bool_prop(props, "crafting", False) else 0),
        }
    if short == "shulker_box":
        return "minecraft:undyed_shulker_box", {}
    if short in ("rail", "powered_rail", "activator_rail", "detector_rail"):
        b_id = "golden_rail" if short == "powered_rail" else short
        rd = _BEDROCK_RAIL_SHAPE_TO_INT.get(props.get("shape", "north_south"), 0)
        st_r: Dict[str, Any] = {"rail_direction": nbt_int(rd)}
        if short != "rail":
            st_r["rail_data_bit"] = nbt_byte(1 if _bool_prop(props, "powered", False) else 0)
        return f"minecraft:{b_id}", st_r
    if short.endswith("_pressure_plate"):
        b_id = "wooden_pressure_plate" if short == "oak_pressure_plate" else short
        if short in ("light_weighted_pressure_plate", "heavy_weighted_pressure_plate"):
            rs = _int_prop(props, "power", 0)
        else:
            rs = 15 if _bool_prop(props, "powered", False) else 0
        return f"minecraft:{b_id}", {"redstone_signal": nbt_int(rs)}
    if short == "daylight_detector":
        inv = _bool_prop(props, "inverted", False)
        return (
            "minecraft:daylight_detector_inverted" if inv else "minecraft:daylight_detector",
            {"redstone_signal": nbt_int(_int_prop(props, "power", 0))},
        )
    if short in ("sculk_sensor", "calibrated_sculk_sensor"):
        st_s: Dict[str, Any] = {"powered_bit": nbt_byte(1 if _int_prop(props, "power", 0) > 0 else 0)}
        if short == "calibrated_sculk_sensor":
            st_s["minecraft:cardinal_direction"] = nbt_str(props.get("facing", "north"))
        return f"minecraft:{short}", st_s
    if short == "target":
        return "minecraft:target", {"redstone_signal": nbt_int(_int_prop(props, "power", 0))}
    if short == "water":
        return "minecraft:water", {"liquid_depth": nbt_int(_int_prop(props, "level", 0))}
    if short == "lava":
        return "minecraft:lava", {"liquid_depth": nbt_int(_int_prop(props, "level", 0))}
    if short == "bubble_column":
        return "minecraft:bubble_column", {"drag_down": nbt_byte(1 if _bool_prop(props, "drag", False) else 0)}
    if short == "slime_block":
        return "minecraft:slime", {}
    if short == "oak_sign":
        return "minecraft:standing_sign", {"ground_sign_direction": nbt_int(_int_prop(props, "rotation", 0) % 16)}
    if short == "oak_wall_sign":
        fac = props.get("facing", "north")
        return "minecraft:wall_sign", {"facing_direction": nbt_int(_BEDROCK_FACING_TO_INT.get(fac, 2))}
    if short == "chiseled_bookshelf":
        fac = props.get("facing", "north")
        mask = 0
        for i in range(6):
            if _bool_prop(props, f"slot_{i}_occupied", False):
                mask |= (1 << i)
        if mask == 0 and blk.get("occupied_slots") is not None:
            raw_m = blk["occupied_slots"]
            if isinstance(raw_m, int) and not isinstance(raw_m, bool):
                mask = max(0, min(63, raw_m))
            elif isinstance(raw_m, (list, tuple, set)):
                for s_i in raw_m:
                    if 0 <= int(s_i) < 6:
                        mask |= (1 << int(s_i))
        return "minecraft:chiseled_bookshelf", {
            "books_stored": nbt_int(mask),
            "direction": nbt_int(_BEDROCK_DIR_TO_INT.get(fac, 2)),
        }
    if short == "lightning_rod" or short.endswith("_lightning_rod"):
        fac = props.get("facing", "up")
        pw = _bool_prop(props, "powered", False)
        return f"minecraft:{short}", {
            "facing_direction": nbt_int(_BEDROCK_FACING_TO_INT.get(fac, 1)),
            "powered_bit": nbt_byte(1 if pw else 0),
        }
    if short == "sponge":
        return "minecraft:sponge", {"sponge_type": nbt_str("dry")}
    if short == "wet_sponge":
        return "minecraft:sponge", {"sponge_type": nbt_str("wet")}
    if short in ("redstone_ore", "deepslate_redstone_ore"):
        is_lit_ore = _bool_prop(props, "lit", False)
        nm_ore = f"minecraft:lit_{short}" if is_lit_ore else f"minecraft:{short}"
        return nm_ore, {}
    if short == "jukebox":
        return "minecraft:jukebox", {}
    if short in ("command_block", "repeating_command_block", "chain_command_block"):
        fac_cb = props.get("facing", "north")
        cond_cb = _bool_prop(props, "conditional", False)
        return f"minecraft:{short}", {
            "facing_direction": nbt_int(_BEDROCK_FACING_TO_INT.get(fac_cb, 2)),
            "conditional_bit": nbt_byte(1 if cond_cb else 0),
        }
    if short == "trial_spawner":
        ts_st = str(props.get("trial_spawner_state", "waiting_for_players")).strip().lower()
        return "minecraft:trial_spawner", {
            "trial_spawner_state": nbt_int(_BEDROCK_TRIAL_SPAWNER_STATE_TO_INT.get(ts_st, 1)),
            "ominous": nbt_byte(1 if _bool_prop(props, "ominous", False) else 0),
        }
    if short == "vault":
        return "minecraft:vault", {
            "minecraft:cardinal_direction": nbt_str(props.get("facing", "north")),
            "vault_state": nbt_str(str(props.get("vault_state", "inactive")).strip().lower()),
            "ominous": nbt_byte(1 if _bool_prop(props, "ominous", False) else 0),
        }
    if short == "creaking_heart":
        ch_st = str(props.get("creaking_heart_state", "uprooted")).strip().lower()
        ch_out: Dict[str, Any] = {
            "pillar_axis": nbt_str(str(props.get("axis", "y")).strip().lower()),
            "creaking_heart_state": nbt_str(ch_st if ch_st in ("uprooted", "dormant", "awake") else "uprooted"),
        }
        if "natural" in props:
            ch_out["natural"] = nbt_byte(1 if _bool_prop(props, "natural", False) else 0)
        return "minecraft:creaking_heart", ch_out
    if short == "pale_hanging_moss":
        return "minecraft:pale_hanging_moss", {"tip": nbt_byte(1 if _bool_prop(props, "tip", False) else 0)}
    if short in ("open_eyeblossom", "closed_eyeblossom"):
        return f"minecraft:{short}", {}
    if short == "resin_clump":
        bits = 0
        for b_i, fname in enumerate(_BEDROCK_MULTIFACE_FACES):
            if _bool_prop(props, fname, False):
                bits |= 1 << b_i
        return "minecraft:resin_clump", {"multi_face_direction_bits": nbt_int(bits)}
    if short == "copper_chest" or short.endswith("_copper_chest"):
        return f"minecraft:{short}", {"minecraft:cardinal_direction": nbt_str(props.get("facing", "north"))}
    if short == "shelf" or short.endswith("_shelf"):
        st_sh: Dict[str, Any] = {"minecraft:cardinal_direction": nbt_str(props.get("facing", "north"))}
        if "powered" in props:
            st_sh["powered_bit"] = nbt_byte(1 if _bool_prop(props, "powered", False) else 0)
        if "side_chain" in props:
            st_sh["powered_shelf_type"] = nbt_int(
                _BEDROCK_SHELF_CHAIN_TO_INT.get(str(props["side_chain"]).strip().lower(), 0)
            )
        return f"minecraft:{short}", st_sh
    if short == "brewing_stand":
        return "minecraft:brewing_stand", {
            "brewing_stand_slot_a_bit": nbt_byte(1 if _bool_prop(props, "has_bottle_0", False) else 0),
            "brewing_stand_slot_b_bit": nbt_byte(1 if _bool_prop(props, "has_bottle_1", False) else 0),
            "brewing_stand_slot_c_bit": nbt_byte(1 if _bool_prop(props, "has_bottle_2", False) else 0),
        }
    if short == "decorated_pot":
        return "minecraft:decorated_pot", {
            "direction": nbt_int(_BEDROCK_DIR_TO_INT.get(props.get("facing", "north"), 2))
        }
    if short in ("beehive", "bee_nest"):
        hl = max(0, min(5, _int_prop(props, "honey_level", int(blk.get("honey_level", 0) or 0))))
        return f"minecraft:{short}", {
            "direction": nbt_int(_BEDROCK_DIR_TO_INT.get(props.get("facing", "north"), 2)),
            "honey_level": nbt_int(hl),
        }
    # Wave 15 Bedrock Blockstate Parity
    if short == "fire":
        return "minecraft:fire", {"age": nbt_int(max(0, min(15, _int_prop(props, "age", 0))))}
    if short == "soul_fire":
        return "minecraft:soul_fire", {"age": nbt_int(0)}
    if short == "nether_portal":
        ax_np = str(props.get("axis", "x")).strip().lower()
        return "minecraft:portal", {"portal_axis": nbt_str("z" if ax_np == "z" else "x")}
    if short == "scaffolding":
        dist = max(0, min(7, _int_prop(props, "distance", 0)))
        btm = _bool_prop(props, "bottom", False)
        return "minecraft:scaffolding", {
            "stability": nbt_int(dist),
            "stability_check": nbt_byte(1 if btm else 0),
        }
    if short in ("anvil", "chipped_anvil", "damaged_anvil"):
        fac_anv = str(props.get("facing", "north")).strip().lower()
        return "minecraft:anvil", {
            "damage": nbt_str(_JAVA_ANVIL_TO_BEDROCK_DAMAGE.get(short, "undamaged")),
            "minecraft:cardinal_direction": nbt_str(fac_anv if fac_anv in ("north", "south", "east", "west") else "north"),
        }
    if short == "turtle_egg":
        eggs_i = max(1, min(4, _int_prop(props, "eggs", 1)))
        hatch_i = max(0, min(2, _int_prop(props, "hatch", 0)))
        return "minecraft:turtle_egg", {
            "turtle_egg_count": nbt_str(_BEDROCK_TURTLE_EGG_COUNT_TO_STR.get(str(eggs_i), "one_egg")),
            "cracked_state": nbt_str(_BEDROCK_CRACKED_STATE_TO_STR.get(str(hatch_i), "no_cracks")),
        }
    if short == "bell":
        att_j = str(props.get("attachment", "floor")).strip().lower()
        fac_bl = str(props.get("facing", "north")).strip().lower()
        pw_bl = _bool_prop(props, "powered", False)
        return "minecraft:bell", {
            "attachment": nbt_str(_BEDROCK_BELL_ATTACH_TO_STR.get(att_j, "standing")),
            "direction": nbt_int(_BEDROCK_DIR_TO_INT.get(fac_bl, 2)),
            "toggle_bit": nbt_byte(1 if pw_bl else 0),
        }
    if short in ("campfire", "soul_campfire"):
        fac_cf = str(props.get("facing", "north")).strip().lower()
        lit_cf = _bool_prop(props, "lit", True)
        return f"minecraft:{short}", {
            "minecraft:cardinal_direction": nbt_str(fac_cf if fac_cf in ("north", "south", "east", "west") else "north"),
            "extinguished": nbt_byte(0 if lit_cf else 1),
        }
    if short == "respawn_anchor":
        chg = max(0, min(4, _int_prop(props, "charges", 0)))
        return "minecraft:respawn_anchor", {"respawn_anchor_charge": nbt_int(chg)}
    if short == "chorus_flower":
        age_cf = max(0, min(5, _int_prop(props, "age", 0)))
        return "minecraft:chorus_flower", {"age": nbt_int(age_cf)}
    if short == "sea_pickle":
        pk = max(1, min(4, _int_prop(props, "pickles", 1)))
        return "minecraft:sea_pickle", {
            "cluster_count": nbt_int(pk - 1),
            "dead_bit": nbt_byte(0 if is_wl else 1),
        }
    if short == "enchanting_table":
        return "minecraft:enchanting_table", {}

    # Generic state preservation
    out_states: Dict[str, Any] = {}
    for k, v in sorted(props.items()):
        if k == "waterlogged":
            continue
        if v in ("true", "false"):
            out_states[k] = nbt_byte(1 if v == "true" else 0)
        else:
            try:
                out_states[k] = nbt_int(int(v))
            except ValueError:
                out_states[k] = nbt_str(str(v))
    return f"minecraft:{short}", out_states


def _serialize_bedrock_item_nbt(st: Dict[str, Any], slot_num: Optional[int] = None) -> Dict[str, Any]:
    item_name = str(st.get("item") or "stone")
    if ":" not in item_name:
        item_name = f"minecraft:{item_name}"
    comp: Dict[str, Any] = {
        "Name": nbt_str(item_name),
        "Count": nbt_byte(max(1, min(64, int(st.get("count", 1))))),
        "Damage": nbt_short(0),
    }
    if slot_num is not None:
        comp["Slot"] = nbt_byte(int(slot_num))
    tag: Dict[str, Any] = {}
    if st.get("custom_name") is not None and str(st["custom_name"]) != "":
        tag["display"] = {"Name": nbt_str(str(st["custom_name"]))}
    raw_contents = st.get("contents")
    nested_slots = raw_contents if isinstance(raw_contents, list) else (
        raw_contents.get("slots") if isinstance(raw_contents, dict) else None
    )
    if isinstance(nested_slots, list) and nested_slots:
        sub_items = [
            _serialize_bedrock_item_nbt(nst, slot_num=int(nst.get("slot", i)))
            for i, nst in enumerate(nested_slots)
            if isinstance(nst, dict)
        ]
        if sub_items:
            tag["Items"] = nbt_list(TAG_COMPOUND, sub_items)
    if tag:
        comp["tag"] = tag
    return comp


def _build_bedrock_be_nbt(
    inv: Optional[Dict[str, Any]],
    blk: Dict[str, Any],
    rx: int,
    ry: int,
    rz: int,
) -> Dict[str, Any]:
    java_te_id = _tile_entity_id_for_block(blk)
    be_id = _BEDROCK_TE_ID_FROM_JAVA.get(java_te_id, "Chest")
    be: Dict[str, Any] = {
        "id": nbt_str(be_id),
        "x": nbt_int(rx),
        "y": nbt_int(ry),
        "z": nbt_int(rz),
    }
    if _is_sign_block(blk):
        raw_st = blk.get("sign_text")
        if isinstance(raw_st, dict):
            front_l = list(raw_st.get("front") or [])
            back_l = list(raw_st.get("back") or [])
            waxed = bool(raw_st.get("waxed", raw_st.get("is_waxed", False)))
        elif isinstance(raw_st, (list, tuple)):
            front_l, back_l, waxed = [str(x) for x in raw_st], [], False
        else:
            front_l, back_l, waxed = str(raw_st or "").splitlines(), [], False
        front_txt = "\n".join((front_l + ["", "", "", ""])[:4]).rstrip("\n")
        back_txt = "\n".join((back_l + ["", "", "", ""])[:4]).rstrip("\n")
        be["FrontText"] = {"Text": nbt_str(front_txt)}
        if back_txt:
            be["BackText"] = {"Text": nbt_str(back_txt)}
        be["IsWaxed"] = nbt_byte(1 if waxed else 0)
        return be
    if _lectern_has_book(blk):
        page_idx, total_pages = _resolve_lectern_page_and_total(blk)
        be["hasBook"] = nbt_byte(1)
        be["page"] = nbt_int(page_idx)
        be["totalPages"] = nbt_int(total_pages)
        book_entry: Dict[str, Any] = {
            "Name": nbt_str("minecraft:written_book"),
            "Count": nbt_byte(1),
            "Damage": nbt_short(0),
        }
        btag: Dict[str, Any] = {}
        if blk.get("book_title"):
            btag["title"] = nbt_str(str(blk["book_title"]))
        if blk.get("book_author"):
            btag["author"] = nbt_str(str(blk["book_author"]))
        if btag:
            book_entry["tag"] = btag
        be["book"] = book_entry
        return be
    if _is_jukebox_block(blk):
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
            be["RecordItem"] = _serialize_bedrock_item_nbt(rec, slot_num=None)
        if blk.get("ticks_since_song_started") is not None:
            be["ticks_since_song_started"] = nbt_long(int(blk["ticks_since_song_started"]))
        return be
    if _is_banner_block(blk):
        raw_pats = blk.get("patterns")
        if isinstance(raw_pats, list):
            b_pats: List[Dict[str, Any]] = []
            for p_entry in raw_pats:
                if not isinstance(p_entry, dict):
                    continue
                p_name = _strip_ns(str(p_entry.get("pattern") or p_entry.get("Pattern") or "base")).lower()
                p_name = _LEGACY_BANNER_CODE_TO_PATTERN.get(p_name, p_name)
                p_code = _PATTERN_TO_LEGACY_BANNER_CODE.get(p_name, p_name)
                c_raw = p_entry.get("color", p_entry.get("Color", "white"))
                if isinstance(c_raw, int) and not isinstance(c_raw, bool):
                    j_col = max(0, min(15, c_raw))
                else:
                    j_col = _DYE_COLOR_TO_INT.get(str(c_raw or "white").strip().lower(), 0)
                # Bedrock Banner Color uses 15 - java_dye_index (0=black..15=white)
                b_pats.append({"Pattern": nbt_str(p_code), "Color": nbt_int(15 - j_col)})
            be["Patterns"] = nbt_list(TAG_COMPOUND, b_pats)
        if blk.get("custom_name") is not None and str(blk["custom_name"]) != "":
            be["CustomName"] = nbt_str(str(blk["custom_name"]))
        return be
    if _is_beacon_block(blk):
        pri = blk.get("primary_effect")
        if pri is not None and str(pri).strip():
            ps = _strip_ns(str(pri).strip().lower())
            be["primary"] = nbt_int(_BEACON_EFFECT_NAME_TO_ID.get(ps, 0))
            be["primary_effect"] = nbt_str(f"minecraft:{ps}")
        sec = blk.get("secondary_effect")
        if sec is not None and str(sec).strip():
            ss = _strip_ns(str(sec).strip().lower())
            be["secondary"] = nbt_int(_BEACON_EFFECT_NAME_TO_ID.get(ss, 0))
            be["secondary_effect"] = nbt_str(f"minecraft:{ss}")
        if blk.get("levels") is not None or blk.get("Levels") is not None:
            be["Levels"] = nbt_int(int(blk.get("levels", blk.get("Levels", 0))))
        return be
    if _is_command_block(blk):
        cmd = blk.get("command") if "command" in blk else blk.get("Command", "")
        auto_v = blk.get("auto", False)
        track_v = blk.get("track_output") if "track_output" in blk else blk.get("TrackOutput", True)
        pow_v = blk.get("powered", False)
        be["Command"] = nbt_str(str(cmd or ""))
        be["auto"] = nbt_byte(1 if auto_v else 0)
        be["TrackOutput"] = nbt_byte(1 if track_v else 0)
        be["powered"] = nbt_byte(1 if pow_v else 0)
        return be
    if _is_decorated_pot_block(blk):
        sherds = blk.get("sherds")
        if isinstance(sherds, (list, tuple)) and sherds:
            norm_sh = [s if ":" in str(s) else f"minecraft:{str(s)}" for s in list(sherds)[:4]]
            while len(norm_sh) < 4:
                norm_sh.append("minecraft:brick")
            be["sherds"] = nbt_list(TAG_STRING, [nbt_str(s) for s in norm_sh])
        item_st = None
        if isinstance(inv, dict) and inv.get("slots"):
            item_st = inv["slots"][0]
        elif isinstance(blk.get("item"), dict):
            item_st = blk["item"]
        if isinstance(item_st, dict) and item_st.get("item"):
            be["item"] = _serialize_bedrock_item_nbt(item_st, slot_num=None)
        return be
    if _is_beehive_block(blk):
        raw_bees = blk.get("bees")
        occ_list: List[Dict[str, Any]] = []
        if isinstance(raw_bees, int) and not isinstance(raw_bees, bool):
            for _ in range(max(0, min(3, raw_bees))):
                occ_list.append(
                    {
                        "ActorIdentifier": nbt_str("minecraft:bee<>"),
                        "SaveData": {"identifier": nbt_str("minecraft:bee")},
                        "TicksLeftToStay": nbt_int(600),
                        "MinOccupationTicks": nbt_int(600),
                    }
                )
        elif isinstance(raw_bees, list):
            for b_ent in raw_bees:
                if not isinstance(b_ent, dict):
                    continue
                ed_raw = b_ent.get("entity_data") if isinstance(b_ent.get("entity_data"), dict) else {}
                aid = str(ed_raw.get("id") or "minecraft:bee")
                min_t = int(b_ent.get("min_ticks_in_hive", 600))
                in_t = int(b_ent.get("ticks_in_hive", 0))
                left_t = max(0, min_t - in_t)
                save_data: Dict[str, Any] = {"identifier": nbt_str(aid)}
                if ed_raw.get("HasNectar") is not None:
                    save_data["HasNectar"] = nbt_byte(1 if ed_raw["HasNectar"] else 0)
                occ_list.append(
                    {
                        "ActorIdentifier": nbt_str(f"{aid}<>" if "<" not in aid else aid),
                        "SaveData": save_data,
                        "TicksLeftToStay": nbt_int(left_t),
                        "MinOccupationTicks": nbt_int(min_t),
                    }
                )
        be["Occupants"] = nbt_list(TAG_COMPOUND, occ_list)
        return be

    items_list: List[Dict[str, Any]] = []
    for s_idx, st in enumerate((inv or {}).get("slots", []) or []):
        if isinstance(st, dict):
            items_list.append(_serialize_bedrock_item_nbt(st, slot_num=int(st.get("slot", s_idx))))
    be["Items"] = nbt_list(TAG_COMPOUND, items_list)
    if _is_crafter_block(blk):
        disabled = _extract_disabled_slots(inv, blk)
        if disabled:
            be["disabled_slots"] = nbt_int_array(disabled)
    elif _is_brewing_stand_block(blk):
        props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        brew_t = int(blk.get("brew_time", props.get("brew_time", 0)) or 0)
        fuel_v = int(blk.get("fuel", props.get("fuel", 0)) or 0)
        be["CookTime"] = nbt_short(brew_t)
        be["FuelAmount"] = nbt_short(fuel_v)
        be["FuelTotal"] = nbt_short(20)
    elif _is_furnace_block(blk):
        props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        burn_t = blk.get("burn_time", props.get("burn_time"))
        cook_t = blk.get("cook_time", props.get("cook_time"))
        if burn_t is not None:
            be["BurnTime"] = nbt_short(int(burn_t))
        if cook_t is not None:
            be["CookTime"] = nbt_short(int(cook_t))
    elif _is_chiseled_bookshelf_block(blk):
        props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        last_s = blk.get("last_interacted_slot", props.get("last_interacted_slot", -1))
        be["LastInteractedSlot"] = nbt_int(int(last_s if last_s is not None else -1))
    return be


def _normalize_bedrock_be_for_extract(be_data: Dict[str, Any], blk: Dict[str, Any]) -> Dict[str, Any]:
    """Adapt a Bedrock `block_entity_data` compound so `_extract_inventory_from_nbt` extracts items, sign text, and lectern pages cleanly."""
    te = dict(be_data)
    if _is_sign_block(blk):
        if isinstance(be_data.get("FrontText"), dict):
            f_lines = str(be_data["FrontText"].get("Text", "")).split("\n")
            te["front_text"] = {"messages": (f_lines + ["", "", "", ""])[:4]}
        elif "Text" in be_data and "front_text" not in be_data:
            f_lines = str(be_data.get("Text", "")).split("\n")
            te["front_text"] = {"messages": (f_lines + ["", "", "", ""])[:4]}
        if isinstance(be_data.get("BackText"), dict):
            b_lines = str(be_data["BackText"].get("Text", "")).split("\n")
            te["back_text"] = {"messages": (b_lines + ["", "", "", ""])[:4]}
        if "IsWaxed" in be_data:
            te["is_waxed"] = bool(be_data["IsWaxed"])
    elif _is_lectern_block(blk) and ("page" in be_data or "hasBook" in be_data or "book" in be_data):
        if be_data.get("hasBook") or isinstance(be_data.get("book"), dict):
            total_pages = max(1, int(be_data.get("totalPages", 15)))
            te["Page"] = int(be_data.get("page", 0))
            wbc: Dict[str, Any] = {"pages": [{"raw": f"p{i}"} for i in range(total_pages)]}
            raw_book = be_data.get("book")
            if isinstance(raw_book, dict) and isinstance(raw_book.get("tag"), dict):
                if raw_book["tag"].get("title") is not None:
                    wbc["title"] = {"raw": str(raw_book["tag"]["title"])}
                if raw_book["tag"].get("author") is not None:
                    wbc["author"] = str(raw_book["tag"]["author"])
            te["Book"] = {
                "id": "minecraft:written_book",
                "components": {"minecraft:written_book_content": wbc},
            }
    elif _is_jukebox_block(blk):
        if "RecordItem" not in te and isinstance(be_data.get("recordItem"), dict):
            te["RecordItem"] = be_data["recordItem"]
    elif _is_banner_block(blk):
        if isinstance(be_data.get("Patterns"), list) and "patterns" not in be_data:
            conv_pats: List[Dict[str, Any]] = []
            for p_entry in be_data["Patterns"]:
                if not isinstance(p_entry, dict):
                    continue
                p_code = _strip_ns(str(p_entry.get("Pattern") or p_entry.get("pattern") or "")).lower()
                p_name = _LEGACY_BANNER_CODE_TO_PATTERN.get(p_code, p_code)
                c_raw = p_entry.get("Color", p_entry.get("color", 15))
                if isinstance(c_raw, int) and not isinstance(c_raw, bool):
                    j_col = max(0, min(15, 15 - c_raw))
                    c_name = _DYE_COLORS_16[j_col]
                else:
                    c_name = str(c_raw or "white").strip().lower()
                conv_pats.append({"pattern": p_name, "color": c_name})
            te["patterns"] = conv_pats
    elif _is_brewing_stand_block(blk):
        if "BrewTime" not in te and "CookTime" in be_data:
            te["BrewTime"] = int(be_data["CookTime"])
        if "Fuel" not in te and "FuelAmount" in be_data:
            te["Fuel"] = int(be_data["FuelAmount"])
    elif _is_beehive_block(blk):
        if "bees" not in te and "Bees" not in te and isinstance(be_data.get("Occupants"), list):
            norm_occ: List[Dict[str, Any]] = []
            for occ in be_data["Occupants"]:
                if not isinstance(occ, dict):
                    continue
                sd = occ.get("SaveData") if isinstance(occ.get("SaveData"), dict) else {}
                raw_aid = str(sd.get("identifier") or occ.get("ActorIdentifier") or "minecraft:bee")
                if "<" in raw_aid:
                    raw_aid = raw_aid.split("<", 1)[0]
                ed_out: Dict[str, Any] = {"id": raw_aid}
                if "HasNectar" in sd:
                    ed_out["HasNectar"] = bool(sd["HasNectar"])
                left_t = int(occ.get("TicksLeftToStay", 600))
                min_t = int(occ.get("MinOccupationTicks", max(600, left_t)))
                ticks_in = max(0, min_t - left_t)
                norm_occ.append(
                    {
                        "entity_data": ed_out,
                        "min_ticks_in_hive": min_t,
                        "ticks_in_hive": ticks_in,
                    }
                )
            te["bees"] = norm_occ
    elif _is_chiseled_bookshelf_block(blk):
        if "last_interacted_slot" not in te and "LastInteractedSlot" in be_data:
            te["last_interacted_slot"] = int(be_data["LastInteractedSlot"])
    return te


def _serialize_bedrock_entity_nbt(ent: Dict[str, Any], offset: Tuple[float, float, float] = (0.0, 0.0, 0.0)) -> Dict[str, Any]:
    etype = _strip_ns(str(ent.get("type") or "armor_stand")).lower()
    pos_raw = ent.get("pos") or [0.5, 0.0, 0.5]
    vel_raw = ent.get("vel") or [0.0, 0.0, 0.0]
    ox, oy, oz = offset
    px, py, pz = float(pos_raw[0]) - ox, float(pos_raw[1]) - oy, float(pos_raw[2]) - oz
    vx, vy, vz = float(vel_raw[0]), float(vel_raw[1]), float(vel_raw[2])

    ident = f"minecraft:{etype}"
    if etype == "mob":
        ident = f"minecraft:{_strip_ns(str(ent.get('mob') or 'sheep')).lower()}"
    elif etype == "primed_tnt":
        ident = "minecraft:tnt"
    elif etype == "end_crystal":
        ident = "minecraft:ender_crystal"
    elif etype == "xp_orb":
        ident = "minecraft:xp_orb"
    elif etype == "wind_charge":
        ident = "minecraft:wind_charge_projectile"
    elif etype == "trident":
        ident = "minecraft:thrown_trident"
    elif etype == "firework_rocket":
        ident = "minecraft:fireworks_rocket"
    elif etype == "fishing_bobber":
        ident = "minecraft:fishing_hook"
    elif etype == "experience_bottle":
        ident = "minecraft:xp_bottle"
    elif etype == "wither_skull":
        ident = "minecraft:wither_skull_dangerous" if ent.get("charged") else "minecraft:wither_skull"
    elif etype == "large_fireball":
        ident = "minecraft:fireball"

    rot_raw = ent.get("rotation")
    if isinstance(rot_raw, (list, tuple)) and len(rot_raw) >= 2:
        yaw, pitch = float(rot_raw[0]), float(rot_raw[1])
    elif etype.endswith("minecart") and ent.get("axis") == "north_south":
        yaw, pitch = 90.0, 0.0
    else:
        yaw, pitch = 0.0, 0.0

    comp: Dict[str, Any] = {
        "identifier": nbt_str(ident),
        "Pos": nbt_list(TAG_FLOAT, [nbt_float(px), nbt_float(py), nbt_float(pz)]),
        "Motion": nbt_list(TAG_FLOAT, [nbt_float(vx), nbt_float(vy), nbt_float(vz)]),
        "Rotation": nbt_list(TAG_FLOAT, [nbt_float(yaw), nbt_float(pitch)]),
    }
    if etype == "item":
        comp["Item"] = _serialize_bedrock_item_nbt(
            {"item": str(ent.get("item") or "stone"), "count": max(1, int(ent.get("count", 1)))},
            slot_num=None,
        )
    elif etype == "armor_stand":
        empty_b_item = {"Name": nbt_str(""), "Count": nbt_byte(0), "Damage": nbt_short(0)}
        armor_4 = _coerce_armor_items_4(ent.get("armor_items"))
        if armor_4 is not None:
            # Bedrock Armor order is [head, chest, legs, feet] (reverse of Java [feet, legs, chest, head])
            comp["Armor"] = nbt_list(
                TAG_COMPOUND,
                [
                    _serialize_bedrock_item_nbt(armor_4[j_idx], slot_num=None) if armor_4[j_idx] is not None else dict(empty_b_item)
                    for j_idx in (3, 2, 1, 0)
                ],
            )
        hand_2 = _coerce_hand_items_2(ent)
        if hand_2 is not None:
            if hand_2[0] is not None:
                comp["Mainhand"] = nbt_list(TAG_COMPOUND, [_serialize_bedrock_item_nbt(hand_2[0], slot_num=None)])
            if hand_2[1] is not None:
                comp["Offhand"] = nbt_list(TAG_COMPOUND, [_serialize_bedrock_item_nbt(hand_2[1], slot_num=None)])
        if ent.get("show_arms"):
            comp["ShowArms"] = nbt_byte(1)
        if ent.get("no_base_plate"):
            comp["NoBasePlate"] = nbt_byte(1)
        if ent.get("small"):
            comp["Small"] = nbt_byte(1)
        if ent.get("invisible"):
            comp["Invisible"] = nbt_byte(1)
        if ent.get("marker"):
            comp["Marker"] = nbt_byte(1)
        pose_map = _normalize_pose_dict(ent.get("pose"))
        if pose_map:
            comp["Pose"] = {
                pk: nbt_list(TAG_FLOAT, [nbt_float(ang) for ang in angles])
                for pk, angles in pose_map.items()
            }
    elif etype in ("minecart", "hopper_minecart", "chest_minecart", "tnt_minecart", "furnace_minecart", "boat", "chest_boat"):
        items = _extract_entity_items(ent)
        if items:
            comp["ChestItems"] = nbt_list(
                TAG_COMPOUND,
                [_serialize_bedrock_item_nbt(st, slot_num=int(st.get("slot", i))) for i, st in enumerate(items)],
            )
        if etype == "tnt_minecart" and ent.get("fuse") is not None:
            comp["TNTFuse"] = nbt_int(int(ent["fuse"]))
        if etype == "furnace_minecart" and ent.get("fuel") is not None:
            comp["Fuel"] = nbt_short(int(ent["fuel"]))
    elif etype == "primed_tnt":
        comp["Fuse"] = nbt_byte(min(127, max(0, int(ent.get("fuse", 80)))))
        if ent.get("underwater_tnt"):
            comp["UnderwaterTnt"] = nbt_byte(1)
    elif etype == "falling_block":
        bname = str(ent.get("block") or "sand")
        if ":" not in bname:
            bname = f"minecraft:{bname}"
        comp["FallingBlock"] = {
            "name": nbt_str(bname),
            "states": {},
            "version": nbt_int(_BEDROCK_BLOCK_VERSION),
        }
    elif etype in ("item_frame", "glow_item_frame"):
        facing = str(ent.get("facing") or "north").lower()
        comp["Facing"] = nbt_byte(_ENTITY_FACING_TO_BYTE.get(facing, 2))
        rot_idx = int(rot_raw) % 8 if isinstance(rot_raw, int) else 0
        comp["ItemRotation"] = nbt_byte(rot_idx)
        if ent.get("has_item", True):
            comp["Item"] = _serialize_bedrock_item_nbt(
                {"item": str(ent.get("item") or "arrow"), "count": 1},
                slot_num=None,
            )
    elif etype == "xp_orb":
        xp_v = int(ent.get("value", 5))
        comp["experience value"] = nbt_int(xp_v)
        comp["Value"] = nbt_short(xp_v)
    elif etype in ("splash_potion", "lingering_potion"):
        pot_name = str(ent.get("potion") or "water").strip().lower()
        if ":" not in pot_name:
            pot_name = f"minecraft:{pot_name}"
        comp["Potion"] = nbt_str(pot_name)
        comp["Item"] = {
            "Name": nbt_str(f"minecraft:{etype}"),
            "Count": nbt_byte(1),
            "Damage": nbt_short(0),
            "tag": {"Potion": nbt_str(pot_name)},
        }
    elif etype == "firework_rocket":
        if ent.get("life") is not None:
            comp["Life"] = nbt_int(int(ent["life"]))
        if ent.get("lifetime") is not None:
            comp["LifeTime"] = nbt_int(int(ent["lifetime"]))
        if "shot_at_angle" in ent:
            comp["ShotAtAngle"] = nbt_byte(1 if ent["shot_at_angle"] else 0)
        fd = int(ent.get("flight_duration", 1))
        comp["Item"] = {
            "Name": nbt_str("minecraft:firework_rocket"),
            "Count": nbt_byte(1),
            "Damage": nbt_short(0),
            "tag": {"Fireworks": {"Flight": nbt_byte(fd)}},
        }
    elif etype == "wither_skull":
        if ent.get("charged"):
            comp["dangerous"] = nbt_byte(1)
    elif etype in ("large_fireball", "fireball", "small_fireball"):
        if ent.get("explosion_power") is not None:
            comp["ExplosionPower"] = nbt_byte(max(0, min(127, int(ent["explosion_power"]))))
        if ent.get("fireball_reflected"):
            comp["FireballReflected"] = nbt_byte(1)
        if ent.get("on_fire"):
            fire_raw_fb = ent.get("on_fire")
            comp["Fire"] = nbt_short(100 if fire_raw_fb is True else max(1, int(fire_raw_fb)))
    elif etype == "dragon_fireball":
        if ent.get("on_fire"):
            fire_raw_df = ent.get("on_fire")
            comp["Fire"] = nbt_short(100 if fire_raw_df is True else max(1, int(fire_raw_df)))
    elif etype == "area_effect_cloud":
        if ent.get("radius") is not None:
            comp["Radius"] = nbt_float(float(ent["radius"]))
        if ent.get("radius_per_tick") is not None:
            comp["RadiusPerTick"] = nbt_float(float(ent["radius_per_tick"]))
        if ent.get("radius_on_use") is not None:
            comp["RadiusOnUse"] = nbt_float(float(ent["radius_on_use"]))
        if ent.get("duration") is not None:
            comp["Duration"] = nbt_int(int(ent["duration"]))
        if ent.get("wait_time") is not None:
            comp["WaitTime"] = nbt_int(int(ent["wait_time"]))
        if ent.get("reapplication_delay") is not None:
            comp["ReapplicationDelay"] = nbt_int(int(ent["reapplication_delay"]))
        eff_raw = ent.get("effect") or ent.get("potion")
        if eff_raw is None and isinstance(ent.get("potion_contents"), dict):
            eff_raw = ent["potion_contents"].get("potion")
        if eff_raw is not None and str(eff_raw).strip():
            eff_s = _strip_ns(str(eff_raw)).lower()
            eff_mc = f"minecraft:{eff_s}"
            comp["potion_contents"] = {"potion": nbt_str(eff_mc)}
            comp["Potion"] = nbt_str(eff_mc)
        if ent.get("is_dragon_breath"):
            comp["IsDragonBreath"] = nbt_byte(1)
            comp["Particle"] = {"type": nbt_str("minecraft:dragon_breath")}
    elif etype == "evoker_fangs":
        if ent.get("warmup") is not None:
            comp["Warmup"] = nbt_int(int(ent["warmup"]))
        if ent.get("life") is not None:
            comp["Life"] = nbt_int(int(ent["life"]))
        if ent.get("owner_id") is not None:
            comp["OwnerId"] = nbt_int(int(ent["owner_id"]))
    elif etype == "shulker_bullet":
        if ent.get("steps") is not None:
            comp["Steps"] = nbt_int(int(ent["steps"]))
        if ent.get("dir") is not None:
            comp["Dir"] = nbt_int(int(ent["dir"]))
        for ent_k, nbt_k in (("txd", "TXD"), ("tyd", "TYD"), ("tzd", "TZD")):
            if ent.get(ent_k) is not None:
                comp[nbt_k] = nbt_double(float(ent[ent_k]))
    elif etype in ("arrow", "trident", "wind_charge", "fishing_bobber", "ender_pearl", "egg", "snowball", "experience_bottle"):
        if ent.get("stuck"):
            comp["inGround"] = nbt_byte(1)
        if ent.get("arrow_on_fire") or ent.get("on_fire"):
            fire_raw_bp = ent.get("arrow_on_fire") if ent.get("arrow_on_fire") is not None else ent.get("on_fire")
            fire_t_bp = 100 if fire_raw_bp is True else max(1, int(fire_raw_bp))
            comp["Fire"] = nbt_short(fire_t_bp)
        if etype == "arrow":
            if ent.get("arrow_piercing") is not None and int(ent["arrow_piercing"]) > 0:
                comp["PierceLevel"] = nbt_byte(max(0, min(4, int(ent["arrow_piercing"]))))
            if ent.get("arrow_is_spectral"):
                comp["ArrowIsSpectral"] = nbt_byte(1)
            if ent.get("arrow_effect") is not None and str(ent["arrow_effect"]).strip():
                comp["Potion"] = nbt_str(f"minecraft:{_strip_ns(str(ent['arrow_effect'])).lower()}")
        elif etype == "trident":
            if ent.get("trident_impaling") is not None and int(ent["trident_impaling"]) > 0:
                comp["TridentImpaling"] = nbt_byte(max(0, min(5, int(ent["trident_impaling"]))))
            if ent.get("trident_loyalty") is not None and int(ent["trident_loyalty"]) > 0:
                comp["TridentLoyalty"] = nbt_byte(max(0, min(3, int(ent["trident_loyalty"]))))
            if ent.get("trident_channeling") or ent.get("channeling"):
                comp["TridentChanneling"] = nbt_byte(1)
            raw_top_b = ent.get("trident_owner_pos")
            if isinstance(raw_top_b, (list, tuple)) and len(raw_top_b) >= 3:
                comp["TridentOwnerPos"] = nbt_list(
                    TAG_FLOAT,
                    [nbt_float(float(raw_top_b[0]) - ox), nbt_float(float(raw_top_b[1]) - oy), nbt_float(float(raw_top_b[2]) - oz)],
                )
            if ent.get("trident_returning"):
                comp["TridentReturning"] = nbt_byte(1)
            if ent.get("trident_returned"):
                comp["TridentReturned"] = nbt_byte(1)
        elif etype == "fishing_bobber":
            _serialize_fishing_nbt(ent, comp)
    elif etype == "mob":
        mob_name = _strip_ns(str(ent.get("mob") or "sheep")).lower()
        if ent.get("health") is not None:
            comp["Health"] = nbt_float(float(ent["health"]))
        if ent.get("sheared"):
            comp["Sheared"] = nbt_byte(1)
            if mob_name == "snow_golem":
                comp["Pumpkin"] = nbt_byte(0)
        elif mob_name == "snow_golem" and "sheared" in ent:
            comp["Pumpkin"] = nbt_byte(1)
        if ent.get("baby") and mob_name != "tadpole":
            comp["Age"] = nbt_int(-24000)
        main_raw = ent.get("held_item")
        if main_raw is None:
            main_raw = ent.get("allay_held_item")
        if main_raw is None and mob_name == "allay":
            main_raw = ent.get("item")
        main_st = _coerce_hand_item_dict(main_raw)
        off_st = _coerce_hand_item_dict(ent.get("offhand_item"))
        if main_st is not None:
            comp["Mainhand"] = nbt_list(TAG_COMPOUND, [_serialize_bedrock_item_nbt(main_st, slot_num=None)])
        if off_st is not None:
            comp["Offhand"] = nbt_list(TAG_COMPOUND, [_serialize_bedrock_item_nbt(off_st, slot_num=None)])
        mob_items = _extract_entity_items(ent) if mob_name != "donkey" else []
        if mob_items:
            inv_nbt_b = [
                _serialize_bedrock_item_nbt(st, slot_num=int(st.get("slot", i)))
                for i, st in enumerate(mob_items)
            ]
            if inv_nbt_b:
                comp["Inventory"] = nbt_list(TAG_COMPOUND, inv_nbt_b)
        fire_raw = ent.get("on_fire")
        if fire_raw:
            fire_ticks = 100 if fire_raw is True else int(fire_raw)
            if fire_ticks > 0:
                comp["Fire"] = nbt_short(fire_ticks)
        # Armor slots -> Bedrock Armor[0..3] = [head, chest, legs, feet]
        empty_b_arm = {"Name": nbt_str(""), "Count": nbt_byte(0), "Damage": nbt_short(0)}
        armor_b: List[Optional[Dict[str, Any]]] = [None, None, None, None]  # [head, chest, legs, feet]
        boots_raw_b = ent.get("boots")
        fw_raw_b = ent.get("frost_walker_level")
        fw_i_b = max(0, int(fw_raw_b)) if fw_raw_b is not None else 0
        if boots_raw_b is not None and str(boots_raw_b).strip():
            b_short_b = _strip_ns(str(boots_raw_b)).lower()
            feet_b: Dict[str, Any] = {
                "Name": nbt_str(f"minecraft:{b_short_b}"),
                "Count": nbt_byte(1),
                "Damage": nbt_short(0),
            }
            if fw_i_b > 0:
                feet_b["tag"] = {
                    "ench": nbt_list(TAG_COMPOUND, [{"id": nbt_short(25), "lvl": nbt_short(fw_i_b)}])
                }
            armor_b[3] = feet_b
        elif fw_i_b > 0:
            comp["FrostWalkerLevel"] = nbt_int(fw_i_b)
        helmet_raw = ent.get("helmet")
        if helmet_raw is not None and str(helmet_raw).strip():
            h_short = _strip_ns(str(helmet_raw)).lower()
            head_b: Dict[str, Any] = {
                "Name": nbt_str(f"minecraft:{h_short}"),
                "Count": nbt_byte(1),
                "Damage": nbt_short(0),
            }
            if ent.get("helmet_durability") is not None:
                dur = max(0, int(ent["helmet_durability"]))
                max_d = _HELMET_MAX_DURABILITY.get(h_short)
                if max_d is not None and dur <= max_d:
                    dmg = max_d - dur
                    head_b["Damage"] = nbt_short(min(32767, dmg))
                    head_b["tag"] = {"Damage": nbt_int(dmg)}
                else:
                    head_b["tag"] = {"Damage": nbt_int(0), "MaxDamage": nbt_int(dur)}
            armor_b[0] = head_b
        lap_raw_b = ent.get("leather_armor_pieces")
        if lap_raw_b is not None and int(lap_raw_b) > 0:
            want_lap_b = max(0, min(4, int(lap_raw_b)))
            cur_lap_b = sum(
                1
                for sl in armor_b
                if sl is not None and _strip_ns(str(sl["Name"].value if isinstance(sl.get("Name"), NbtTag) else sl.get("Name", ""))).lower().startswith("leather_")
            )
            fill_order_b = (
                (1, "minecraft:leather_chestplate"),
                (2, "minecraft:leather_leggings"),
                (3, "minecraft:leather_boots"),
                (0, "minecraft:leather_helmet"),
            )
            for b_idx, leather_id in fill_order_b:
                if cur_lap_b >= want_lap_b:
                    break
                if armor_b[b_idx] is None:
                    armor_b[b_idx] = {
                        "Name": nbt_str(leather_id),
                        "Count": nbt_byte(1),
                        "Damage": nbt_short(0),
                    }
                    cur_lap_b += 1
            if cur_lap_b != want_lap_b:
                comp["LeatherArmorPieces"] = nbt_int(want_lap_b)
        gap_raw_b = ent.get("gold_armor_pieces")
        if gap_raw_b is not None and int(gap_raw_b) > 0:
            want_gap_b = max(0, min(4, int(gap_raw_b)))
            cur_gap_b = sum(
                1
                for sl in armor_b
                if sl is not None and _strip_ns(str(sl["Name"].value if isinstance(sl.get("Name"), NbtTag) else sl.get("Name", ""))).lower().startswith("golden_")
            )
            gold_fill_order_b = (
                (1, "minecraft:golden_chestplate"),
                (2, "minecraft:golden_leggings"),
                (3, "minecraft:golden_boots"),
                (0, "minecraft:golden_helmet"),
            )
            for b_idx, gold_id in gold_fill_order_b:
                if cur_gap_b >= want_gap_b:
                    break
                if armor_b[b_idx] is None:
                    armor_b[b_idx] = {
                        "Name": nbt_str(gold_id),
                        "Count": nbt_byte(1),
                        "Damage": nbt_short(0),
                    }
                    cur_gap_b += 1
            if cur_gap_b != want_gap_b:
                comp["GoldArmorPieces"] = nbt_int(want_gap_b)
        if any(sl is not None for sl in armor_b):
            comp["Armor"] = nbt_list(
                TAG_COMPOUND,
                [sl if sl is not None else dict(empty_b_arm) for sl in armor_b],
            )
        if ent.get("is_immune_to_zombification"):
            comp["IsImmuneToZombification"] = nbt_byte(1)
        ae_items_b: List[Dict[str, Any]] = []
        ae_seen_b: Dict[str, int] = {}
        pe_raw = ent.get("potion_effect")
        if isinstance(pe_raw, dict):
            pe_s = _strip_ns(str(pe_raw.get("id") or pe_raw.get("effect") or "")).lower()
            if pe_s:
                ae_seen_b[pe_s] = len(ae_items_b)
                ae_items_b.append(
                    {
                        "id": nbt_str(f"minecraft:{pe_s}"),
                        "amplifier": nbt_byte(int(pe_raw.get("amplifier", 0))),
                        "duration": nbt_int(int(pe_raw.get("duration", 600))),
                    }
                )
        elif pe_raw is not None and str(pe_raw).strip():
            pe_s = _strip_ns(str(pe_raw)).lower()
            ae_seen_b[pe_s] = len(ae_items_b)
            ae_items_b.append(
                {"id": nbt_str(f"minecraft:{pe_s}"), "amplifier": nbt_byte(0), "duration": nbt_int(600)}
            )
        for eff_id, field_name, _nbt_tag in _WAVE18_EFFECT_TICK_FIELDS:
            raw_tk = ent.get(field_name)
            if raw_tk is not None and int(raw_tk) > 0:
                tk_i = int(raw_tk)
                if eff_id in ae_seen_b:
                    ae_items_b[ae_seen_b[eff_id]]["duration"] = nbt_int(tk_i)
                else:
                    ae_seen_b[eff_id] = len(ae_items_b)
                    ae_items_b.append(
                        {"id": nbt_str(f"minecraft:{eff_id}"), "amplifier": nbt_byte(0), "duration": nbt_int(tk_i)}
                    )
        if ae_items_b:
            comp["ActiveEffects"] = nbt_list(TAG_COMPOUND, ae_items_b)
        if ent.get("absorption_hp") is not None and float(ent["absorption_hp"]) > 0.0:
            comp["AbsorptionAmount"] = nbt_float(float(ent["absorption_hp"]))
        if ent.get("air_lost") is not None and int(ent["air_lost"]) > 0:
            al_i = int(ent["air_lost"])
            comp["Air"] = nbt_short(max(-20, 300 - al_i))
            comp["AirLost"] = nbt_int(al_i)
        if ent.get("crackiness") is not None and str(ent["crackiness"]).strip():
            comp["Crackiness"] = nbt_str(str(ent["crackiness"]).strip().lower())
        if ent.get("guardian_beam_ticks") is not None and int(ent["guardian_beam_ticks"]) > 0:
            comp["GuardianBeamTicks"] = nbt_int(max(0, min(255, int(ent["guardian_beam_ticks"]))))
        for ent_k_w20, nbt_k_w20 in (
            ("shield_raised_ticks", "ShieldRaisedTicks"),
            ("shield_disabled_ticks", "ShieldDisabledTicks"),
            ("fatal_poison_ticks", "FatalPoisonTicks"),
            ("hunger_ticks", "HungerTicks"),
            ("mining_fatigue_ticks", "MiningFatigueTicks"),
        ):
            if ent.get(ent_k_w20) is not None and int(ent[ent_k_w20]) > 0:
                comp[nbt_k_w20] = nbt_int(int(ent[ent_k_w20]))
        _serialize_wave21_mob_nbt(ent, mob_name, comp, bedrock=True)
        # Mob variant NBT attributes
        if mob_name == "creeper":
            if ent.get("powered") or ent.get("charged"):
                comp["IsPowered"] = nbt_byte(1)
                comp["powered"] = nbt_byte(1)
            if ent.get("fuse") is not None:
                comp["Fuse"] = nbt_short(int(ent["fuse"]))
            if ent.get("explosion_radius") is not None:
                comp["ExplosionRadius"] = nbt_byte(int(ent["explosion_radius"]))
            if ent.get("creeper_swell") is not None and int(ent["creeper_swell"]) > 0:
                sw_i = int(ent["creeper_swell"])
                comp["CreeperSwell"] = nbt_int(sw_i)
                comp["Swell"] = nbt_byte(max(0, min(127, sw_i)))
            if ent.get("creeper_ignited"):
                comp["ignited"] = nbt_byte(1)
        elif mob_name == "goat":
            has_l = bool(ent["has_left_horn"]) if "has_left_horn" in ent else (bool(ent.get("goat_left_horn", True)) and not ent.get("goat_left_horn_lost"))
            has_r = bool(ent["has_right_horn"]) if "has_right_horn" in ent else (bool(ent.get("goat_right_horn", True)) and not ent.get("goat_right_horn_lost"))
            comp["HasLeftHorn"] = nbt_byte(1 if has_l else 0)
            comp["HasRightHorn"] = nbt_byte(1 if has_r else 0)
            if ent.get("is_screaming_goat") or ent.get("goat_screaming"):
                comp["IsScreamingGoat"] = nbt_byte(1)
        elif mob_name == "ocelot":
            if ent.get("trusting"):
                comp["Trusting"] = nbt_byte(1)
        elif mob_name == "pufferfish":
            ps_raw = ent.get("puff_state") if ent.get("puff_state") is not None else ent.get("puffer_state")
            if ps_raw is not None:
                comp["PuffState"] = nbt_int(max(0, min(2, int(ps_raw))))
        elif mob_name == "vex":
            if ent.get("vex_life_ticks") is not None:
                comp["LifeTicks"] = nbt_int(max(0, int(ent["vex_life_ticks"])))
        elif mob_name == "sheep":
            raw_col = ent["color"] if ent.get("color") is not None else ent.get("sheep_color")
            if raw_col is not None:
                col_i = _DYE_COLOR_TO_INT.get(str(raw_col).strip().lower(), 0) if isinstance(raw_col, str) else int(raw_col)
                comp["Color"] = nbt_byte(max(0, min(15, col_i)))
        elif mob_name == "mooshroom":
            m_var = ent.get("variant") or ent.get("mooshroom_type")
            if ent.get("mooshroom_brown") is True:
                m_var = "brown"
            elif m_var is None and "mooshroom_brown" in ent:
                m_var = "brown" if ent["mooshroom_brown"] else "red"
            if m_var is not None and str(m_var).strip():
                ms = _strip_ns(str(m_var)).lower()
                comp["Variant"] = nbt_int(1 if ms == "brown" else 0)
                comp["Type"] = nbt_str(ms)
        elif mob_name in ("villager", "zombie_villager"):
            vd = ent.get("villager_data") if isinstance(ent.get("villager_data"), dict) else None
            if vd is not None or any(k in ent for k in ("profession", "villager_profession", "level", "villager_type")):
                prof = str((vd or {}).get("profession") or ent.get("villager_profession") or ent.get("profession") or "none").strip().lower()
                if ":" not in prof:
                    prof = f"minecraft:{prof}"
                vtype = str((vd or {}).get("type") or ent.get("villager_type") or "plains").strip().lower()
                if ":" not in vtype:
                    vtype = f"minecraft:{vtype}"
                vlvl = int((vd or {}).get("level", ent.get("level", 1)))
                comp["VillagerData"] = {
                    "profession": nbt_str(prof),
                    "level": nbt_int(vlvl),
                    "type": nbt_str(vtype),
                }
            if mob_name == "zombie_villager" and ent.get("conversion_time") is not None:
                comp["ConversionTime"] = nbt_int(int(ent["conversion_time"]))
            ws_pos = ent.get("workstation_pos")
            if isinstance(ws_pos, (list, tuple)) and len(ws_pos) >= 3:
                wx = int(ws_pos[0]) - int(round(ox))
                wy = int(ws_pos[1]) - int(round(oy))
                wz = int(ws_pos[2]) - int(round(oz))
                comp["Brain"] = {
                    "memories": {
                        "minecraft:job_site": {
                            "value": {
                                "dimension": nbt_str("minecraft:overworld"),
                                "pos": nbt_int_array([wx, wy, wz]),
                            }
                        }
                    }
                }
            if ent.get("restocks_today") is not None:
                comp["RestocksToday"] = nbt_int(int(ent["restocks_today"]))
            if ent.get("trade_uses") is not None:
                tu_i = int(ent["trade_uses"])
                comp["Offers"] = {
                    "Recipes": nbt_list(
                        TAG_COMPOUND,
                        [{"uses": nbt_int(tu_i), "maxUses": nbt_int(max(12, tu_i))}],
                    )
                }
            if ent.get("cured_count") is not None and int(ent["cured_count"]) > 0:
                cc_i = int(ent["cured_count"])
                comp["CuredCount"] = nbt_int(cc_i)
                comp["Gossips"] = nbt_list(
                    TAG_COMPOUND,
                    [{"Type": nbt_str("major_positive"), "Value": nbt_int(min(100, cc_i * 20))}],
                )
        elif mob_name == "copper_golem":
            if ent.get("oxidation") is not None and str(ent["oxidation"]).strip():
                comp["oxidation"] = nbt_str(_strip_ns(str(ent["oxidation"])).lower())
        elif mob_name in ("slime", "magma_cube"):
            sz_raw_b = ent.get("slime_size") if ent.get("slime_size") is not None else ent.get("size")
            if sz_raw_b is not None:
                comp["Size"] = nbt_int(int(sz_raw_b))
        elif mob_name == "phantom":
            if ent.get("size") is not None:
                comp["Size"] = nbt_int(int(ent["size"]))
        elif mob_name == "armadillo":
            if ent.get("armadillo_rolled"):
                comp["state"] = nbt_str("scared")
        elif mob_name == "wolf":
            if ent.get("variant") is not None and str(ent["variant"]).strip():
                wv = _strip_ns(str(ent["variant"])).lower()
                comp["variant"] = nbt_str(f"minecraft:{wv}")
        elif mob_name == "axolotl":
            av_raw_b = ent.get("axolotl_variant") if ent.get("axolotl_variant") is not None else ent.get("variant")
            if av_raw_b is not None and str(av_raw_b).strip():
                if isinstance(av_raw_b, int) and not isinstance(av_raw_b, bool):
                    av_i_b = max(0, min(4, av_raw_b))
                    comp["Variant"] = nbt_int(av_i_b)
                    comp["variant"] = nbt_str(_AXOLOTL_VARIANT_FROM_INT.get(av_i_b, str(av_i_b)))
                else:
                    av_s = _strip_ns(str(av_raw_b)).lower()
                    if av_s in _AXOLOTL_VARIANT_TO_INT:
                        comp["Variant"] = nbt_int(_AXOLOTL_VARIANT_TO_INT[av_s])
                    elif av_s.isdigit():
                        comp["Variant"] = nbt_int(max(0, min(4, int(av_s))))
                    comp["variant"] = nbt_str(av_s)
            if ent.get("axolotl_dry_ticks") is not None and int(ent["axolotl_dry_ticks"]) > 0:
                comp["AxolotlDryTicks"] = nbt_int(int(ent["axolotl_dry_ticks"]))
            if ent.get("play_dead_ticks") is not None and int(ent["play_dead_ticks"]) > 0:
                comp["PlayDeadTicks"] = nbt_int(int(ent["play_dead_ticks"]))
        elif mob_name == "allay":
            if ent.get("allay_dancing"):
                comp["AllayDancing"] = nbt_byte(1)
            if ent.get("allay_duplication_cooldown") is not None and int(ent["allay_duplication_cooldown"]) > 0:
                comp["DuplicationCooldown"] = nbt_int(int(ent["allay_duplication_cooldown"]))
        elif mob_name == "parrot":
            if ent.get("parrot_tamed"):
                comp["ParrotTamed"] = nbt_byte(1)
                comp["Tamed"] = nbt_byte(1)
            if ent.get("parrot_dancing"):
                comp["ParrotDancing"] = nbt_byte(1)
            if ent.get("parrot_mimic_kind") is not None and str(ent["parrot_mimic_kind"]).strip():
                comp["ParrotMimicKind"] = nbt_str(_strip_ns(str(ent["parrot_mimic_kind"])).lower())
            if ent.get("variant") is not None and str(ent["variant"]).strip():
                pv_raw_b = ent["variant"]
                if isinstance(pv_raw_b, int) and not isinstance(pv_raw_b, bool):
                    comp["Variant"] = nbt_int(max(0, min(4, pv_raw_b)))
                else:
                    pv_s_b = _strip_ns(str(pv_raw_b)).lower()
                    if pv_s_b in _PARROT_VARIANT_TO_INT:
                        comp["Variant"] = nbt_int(_PARROT_VARIANT_TO_INT[pv_s_b])
                    comp["variant"] = nbt_str(pv_s_b)
        elif mob_name == "rabbit":
            rv_raw_b = ent.get("rabbit_variant") if ent.get("rabbit_variant") is not None else ent.get("variant")
            if rv_raw_b is not None and str(rv_raw_b).strip():
                if isinstance(rv_raw_b, int) and not isinstance(rv_raw_b, bool):
                    comp["RabbitType"] = nbt_int(99 if rv_raw_b == 99 else max(0, min(5, rv_raw_b)))
                else:
                    rv_s_b = _strip_ns(str(rv_raw_b)).lower()
                    if rv_s_b in _RABBIT_VARIANT_TO_INT:
                        comp["RabbitType"] = nbt_int(_RABBIT_VARIANT_TO_INT[rv_s_b])
                    elif rv_s_b.isdigit():
                        rv_nb = int(rv_s_b)
                        comp["RabbitType"] = nbt_int(99 if rv_nb == 99 else max(0, min(5, rv_nb)))
            if ent.get("rabbit_more_carrot_ticks") is not None and int(ent["rabbit_more_carrot_ticks"]) > 0:
                comp["MoreCarrotTicks"] = nbt_int(int(ent["rabbit_more_carrot_ticks"]))
        elif mob_name == "cat":
            if ent.get("variant") is not None and str(ent["variant"]).strip():
                cv = _strip_ns(str(ent["variant"])).lower()
                if cv in _CAT_VARIANT_TO_INT:
                    comp["Variant"] = nbt_int(_CAT_VARIANT_TO_INT[cv])
                comp["variant"] = nbt_str(f"minecraft:{cv}")
        elif mob_name == "fox":
            if ent.get("variant") is not None and str(ent["variant"]).strip():
                fv_s = _strip_ns(str(ent["variant"])).lower()
                comp["Variant"] = nbt_int(1 if fv_s == "snow" else 0)
                comp["Type"] = nbt_str(fv_s)
        elif mob_name == "frog":
            frog_var = ent.get("variant")
            if ent.get("frog_variant") is not None:
                frog_var = _FROG_VARIANT_FROM_INT.get(int(ent["frog_variant"]), "temperate")
            if frog_var is not None and str(frog_var).strip():
                fv = _strip_ns(str(frog_var)).lower()
                comp["Variant"] = nbt_int(_FROG_VARIANT_TO_INT.get(fv, 0))
                comp["variant"] = nbt_str(f"minecraft:{fv}")
        elif mob_name == "warden":
            if ent.get("warden_anger") is not None:
                wa = max(0, min(150, int(ent["warden_anger"])))
                comp["warden_anger"] = nbt_int(wa)
                comp["anger"] = {"suspects": nbt_list(TAG_COMPOUND, [{"anger": nbt_int(wa)}])}
        elif mob_name == "wither":
            if ent.get("wither_invuln_ticks") is not None:
                comp["Invul"] = nbt_int(max(0, int(ent["wither_invuln_ticks"])))
        elif mob_name == "shulker":
            if ent.get("shulker_peek") is not None:
                comp["Peek"] = nbt_byte(max(0, min(100, int(ent["shulker_peek"]))))
        elif mob_name == "strider":
            if ent.get("strider_shivering"):
                comp["Shivering"] = nbt_byte(1)
        elif mob_name == "enderman":
            ehb = ent.get("enderman_held_block")
            if ehb is not None and str(ehb).strip():
                eb_short = _strip_ns(str(ehb)).lower()
                comp["carriedBlockState"] = {"Name": nbt_str(f"minecraft:{eb_short}")}
                comp["enderman_held_block"] = nbt_str(eb_short)
        elif mob_name == "zombified_piglin":
            if ent.get("zombified_piglin_anger") is not None and int(ent["zombified_piglin_anger"]) > 0:
                comp["AngerTime"] = nbt_int(int(ent["zombified_piglin_anger"]))
    elif etype == "end_crystal" and "show_bottom" in ent:
        comp["ShowBottom"] = nbt_byte(1 if ent["show_bottom"] else 0)

    # Common entity metadata
    cname = ent.get("custom_name")
    if cname is not None and str(cname) != "":
        comp["CustomName"] = nbt_str(str(cname))
    if ent.get("persistence_required") or ent.get("persistent"):
        comp["Persistent"] = nbt_byte(1)
    if ent.get("no_ai"):
        comp["NoAI"] = nbt_byte(1)
    if ent.get("silent"):
        comp["Silent"] = nbt_byte(1)
    if ent.get("invulnerable"):
        comp["Invulnerable"] = nbt_byte(1)
    gt_glow = int(ent.get("glowing_ticks") or 0)
    if ent.get("glowing") or gt_glow > 0:
        comp["Glowing"] = nbt_byte(1)
        if gt_glow > 0:
            comp["GlowingTicks"] = nbt_int(gt_glow)

    # Recursive Passengers
    pax_list = ent.get("passengers")
    if isinstance(pax_list, list) and pax_list:
        pax_nbt: List[Dict[str, Any]] = []
        for pax in pax_list:
            if isinstance(pax, dict):
                pax_in = pax if pax.get("pos") else {**pax, "pos": list(pos_raw)}
                pax_nbt.append(_serialize_bedrock_entity_nbt(pax_in, offset=offset))
        if pax_nbt:
            comp["Passengers"] = nbt_list(TAG_COMPOUND, pax_nbt)
            if ent.get("linked_riders"):
                comp["RSEngineLinkedRiders"] = nbt_byte(1)

    return comp


def save_mcstructure(circuit: Dict[str, Any], out_path: str | Path) -> Path:
    """Export an RSEngineMC circuit to a Bedrock Edition `.mcstructure` file (little-endian uncompressed NBT, 2-layer waterlogging)."""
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

    pos_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {
        (int(b["pos"][0]) - min_x, int(b["pos"][1]) - min_y, int(b["pos"][2]) - min_z): b
        for b in blocks
    }
    inv_by_rel: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for inv in circuit.get("inventories", []) or []:
        ip = inv.get("pos")
        if ip and len(ip) >= 3:
            inv_by_rel[(int(ip[0]) - min_x, int(ip[1]) - min_y, int(ip[2]) - min_z)] = inv

    wl_rel: set = {
        (int(p[0]) - min_x, int(p[1]) - min_y, int(p[2]) - min_z)
        for p in (circuit.get("waterlogged") or [])
        if p and len(p) >= 3
    }
    for rel, blk in pos_map.items():
        if blk.get("waterlogged") is True or (
            isinstance(blk.get("props"), dict) and str(blk["props"].get("waterlogged", "")).lower() == "true"
        ):
            wl_rel.add(rel)

    palette_index: Dict[str, int] = {}
    palette_entries: List[Dict[str, Any]] = []

    def _get_or_add_palette(b_name: str, b_states: Dict[str, Any]) -> int:
        key_items = tuple((k, v.tag_type if isinstance(v, NbtTag) else None, v.value if isinstance(v, NbtTag) else v) for k, v in sorted(b_states.items()))
        key = f"{b_name}|{key_items!r}"
        pid = palette_index.get(key)
        if pid is None:
            pid = len(palette_entries)
            palette_index[key] = pid
            palette_entries.append(
                {
                    "name": nbt_str(b_name),
                    "states": b_states,
                    "version": nbt_int(_BEDROCK_BLOCK_VERSION),
                }
            )
        return pid

    water_pid: Optional[int] = None
    if wl_rel:
        water_pid = _get_or_add_palette("minecraft:water", {"liquid_depth": nbt_int(0)})

    # Bedrock `.mcstructure` flat indexing: X outer, Y middle, Z inner (`idx = (x * H + y) * L + z`)
    layer0: List[NbtTag] = []
    layer1: List[NbtTag] = []
    for x in range(sx):
        for y in range(sy):
            for z in range(sz):
                rel = (x, y, z)
                blk = pos_map.get(rel)
                if blk is None or str(blk.get("type") or "") == "air":
                    layer0.append(nbt_int(-1))
                    layer1.append(nbt_int(-1))
                else:
                    eff_blk = _sync_blockstate_for_export(blk, inv_by_rel.get(rel))
                    b_name, b_states = _to_bedrock_blockstate(eff_blk, waterlogged=(rel in wl_rel))
                    layer0.append(nbt_int(_get_or_add_palette(b_name, b_states)))
                    if rel in wl_rel and water_pid is not None:
                        layer1.append(nbt_int(water_pid))
                    else:
                        layer1.append(nbt_int(-1))

    # BlockEntities -> `structure.palette.default.block_position_data[str(flat_idx)].block_entity_data`
    block_position_data: Dict[str, Any] = {}
    be_rels = _collect_block_entities_nbt(circuit, pos_map, min_x, min_y, min_z)
    for (rx, ry, rz), _java_te in be_rels:
        if 0 <= rx < sx and 0 <= ry < sy and 0 <= rz < sz:
            flat_idx = (rx * sy + ry) * sz + rz
            blk = pos_map.get((rx, ry, rz), {})
            eff_inv = inv_by_rel.get((rx, ry, rz))
            if _is_chiseled_bookshelf_block(blk):
                eff_inv = _synthesize_bookshelf_inventory(blk, eff_inv)
            elif eff_inv is None or not eff_inv.get("slots"):
                synth = _synthesize_shorthand_inventory(blk)
                if synth is not None:
                    eff_inv = {**(eff_inv or {}), **synth}
            block_position_data[str(flat_idx)] = {
                "block_entity_data": _build_bedrock_be_nbt(eff_inv, blk, rx, ry, rz),
            }

    # Entities -> `structure.entities`
    nbt_entities: List[Dict[str, Any]] = [
        _serialize_bedrock_entity_nbt(ent, offset=(float(min_x), float(min_y), float(min_z)))
        for ent in _nest_linked_riders(circuit.get("entities"))
    ]

    raw_swo = circuit.get("we_offset")
    if isinstance(raw_swo, (list, tuple)) and len(raw_swo) >= 3:
        swo_list = [nbt_int(int(raw_swo[0])), nbt_int(int(raw_swo[1])), nbt_int(int(raw_swo[2]))]
    else:
        swo_list = [nbt_int(0), nbt_int(0), nbt_int(0)]

    root: Dict[str, Any] = {
        "format_version": nbt_int(1),
        "size": nbt_list(TAG_INT, [nbt_int(sx), nbt_int(sy), nbt_int(sz)]),
        "structure_world_origin": nbt_list(TAG_INT, swo_list),
        "structure": {
            "block_indices": nbt_list(
                TAG_LIST,
                [
                    nbt_list(TAG_INT, layer0),
                    nbt_list(TAG_INT, layer1),
                ],
            ),
            "entities": nbt_list(TAG_COMPOUND, nbt_entities),
            "palette": {
                "default": {
                    "block_palette": nbt_list(TAG_COMPOUND, palette_entries),
                    "block_position_data": block_position_data,
                }
            },
        },
    }
    if isinstance(circuit.get("environment"), dict) and circuit["environment"]:
        root["RSEngineEnvironment"] = _serialize_environment_nbt(circuit["environment"])

    path = Path(out_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(write_nbt_bytes("", root, compress=False, little_endian=True))
    return path


export_mcstructure = save_mcstructure


def load_mcstructure(path: str | Path) -> Dict[str, Any]:
    """Load a Bedrock Edition `.mcstructure` file (little-endian uncompressed NBT) into an RSEngineMC circuit."""
    p = Path(path)
    _, root = read_nbt_bytes(p.read_bytes(), little_endian=True)
    if not isinstance(root.get("structure"), dict):
        raise ValueError(f"Invalid Bedrock .mcstructure file (missing 'structure' compound): {p}")

    sz_raw = root.get("size") or [0, 0, 0]
    if len(sz_raw) < 3:
        raise ValueError(f"Invalid Bedrock .mcstructure size: {sz_raw}")
    sx, sy, sz = int(sz_raw[0]), int(sz_raw[1]), int(sz_raw[2])
    if sx <= 0 or sy <= 0 or sz <= 0:
        raise ValueError(f"Invalid Bedrock .mcstructure dimensions ({sx}x{sy}x{sz}) in {p}")

    world_origin_raw = root.get("structure_world_origin") or [0, 0, 0]
    wox = float(world_origin_raw[0]) if len(world_origin_raw) >= 1 else 0.0
    woy = float(world_origin_raw[1]) if len(world_origin_raw) >= 2 else 0.0
    woz = float(world_origin_raw[2]) if len(world_origin_raw) >= 3 else 0.0
    has_world_origin = (wox != 0.0 or woy != 0.0 or woz != 0.0)

    structure = root["structure"]
    block_indices = structure.get("block_indices") or []
    layer0 = block_indices[0] if len(block_indices) >= 1 and isinstance(block_indices[0], list) else []
    layer1 = block_indices[1] if len(block_indices) >= 2 and isinstance(block_indices[1], list) else []

    palette_root = structure.get("palette") if isinstance(structure.get("palette"), dict) else {}
    pal_default = palette_root.get("default") if isinstance(palette_root.get("default"), dict) else {}
    raw_palette = pal_default.get("block_palette") or []

    conv_palette: List[Optional[Dict[str, Any]]] = []
    palette_is_water: List[bool] = []
    for entry in raw_palette:
        if not isinstance(entry, dict):
            conv_palette.append(None)
            palette_is_water.append(False)
            continue
        bname = str(entry.get("name") or "minecraft:air")
        bstates = entry.get("states") if isinstance(entry.get("states"), dict) else {}
        short_n = _strip_ns(bname).lower()
        palette_is_water.append(short_n in ("water", "flowing_water"))
        conv_palette.append(_from_bedrock_blockstate(bname, bstates))

    block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    waterlogged_set: set = set()
    idx = 0
    for x in range(sx):
        for y in range(sy):
            for z in range(sz):
                pid0 = int(layer0[idx]) if idx < len(layer0) else -1
                pid1 = int(layer1[idx]) if idx < len(layer1) else -1
                idx += 1
                is_l1_water = 0 <= pid1 < len(palette_is_water) and palette_is_water[pid1]
                if 0 <= pid0 < len(conv_palette) and conv_palette[pid0] is not None:
                    tpl = conv_palette[pid0]
                    assert tpl is not None
                    blk = dict(tpl)
                    if isinstance(blk.get("props"), dict):
                        blk["props"] = dict(blk["props"])
                    blk["pos"] = [x, y, z]
                    if is_l1_water:
                        blk["waterlogged"] = True
                        waterlogged_set.add((x, y, z))
                    block_map[(x, y, z)] = blk
                elif is_l1_water and 0 <= pid1 < len(conv_palette) and conv_palette[pid1] is not None:
                    wblk = dict(conv_palette[pid1])  # type: ignore[arg-type]
                    wblk["pos"] = [x, y, z]
                    block_map[(x, y, z)] = wblk

    # Parse `block_position_data` (Bedrock containers & signs)
    inventories: List[Dict[str, Any]] = []
    bpd = pal_default.get("block_position_data") if isinstance(pal_default.get("block_position_data"), dict) else {}
    for k_idx, entry in bpd.items():
        if not isinstance(entry, dict):
            continue
        be_data = entry.get("block_entity_data") if isinstance(entry.get("block_entity_data"), dict) else entry
        if not isinstance(be_data, dict):
            continue
        try:
            fi = int(k_idx)
            bx = fi // (sy * sz)
            rem = fi % (sy * sz)
            by = rem // sz
            bz = rem % sz
        except (TypeError, ValueError):
            bx, by, bz = int(be_data.get("x", 0)), int(be_data.get("y", 0)), int(be_data.get("z", 0))
        blk = block_map.get((bx, by, bz))
        if blk is not None:
            norm_be = _normalize_bedrock_be_for_extract(be_data, blk)
            inv = _extract_inventory_from_nbt(norm_be, blk)
            if inv is not None:
                inventories.append({"pos": [bx, by, bz], **inv})

    # Parse `structure.entities`
    def _in_struct_bounds(px: float, py: float, pz: float) -> bool:
        return (-1.0 <= px <= float(sx) + 1.0) and (-1.0 <= py <= float(sy) + 1.0) and (-1.0 <= pz <= float(sz) + 1.0)

    entities: List[Dict[str, Any]] = []
    for raw_ent in structure.get("entities", []) or []:
        if not isinstance(raw_ent, dict):
            continue
        ent_off = (0.0, 0.0, 0.0)
        ep = raw_ent.get("Pos")
        if has_world_origin and isinstance(ep, (list, tuple)) and len(ep) >= 3:
            epx, epy, epz = float(ep[0]), float(ep[1]), float(ep[2])
            if not _in_struct_bounds(epx, epy, epz) and _in_struct_bounds(epx - wox, epy - woy, epz - woz):
                ent_off = (-wox, -woy, -woz)
        parsed_ent = _parse_entity_nbt(raw_ent, origin_offset=ent_off)
        if parsed_ent is not None:
            entities.append(parsed_ent)
    entities = _link_nested_riders(entities)

    blocks = [blk for _, blk in sorted(block_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0]))]
    inputs, outputs = _auto_detect_ports(blocks)
    out: Dict[str, Any] = {
        "name": p.stem,
        "blocks": blocks,
        "inputs": inputs,
        "outputs": outputs,
    }
    if inventories:
        out["inventories"] = inventories
    if waterlogged_set:
        out["waterlogged"] = sorted([x, y, z] for (x, y, z) in waterlogged_set)
    if entities:
        out["entities"] = entities
    if has_world_origin:
        out["we_offset"] = [int(world_origin_raw[0]), int(world_origin_raw[1]), int(world_origin_raw[2])]
    if isinstance(root.get("RSEngineEnvironment"), dict):
        env_parsed = _parse_environment_nbt(root["RSEngineEnvironment"])
        if env_parsed:
            out["environment"] = env_parsed
    return out


# --- Bidirectional Minecraft `.mcfunction` Parser (`setblock`, `fill`, `summon`, SNBT) ---
_MCFUNC_MAX_FILL_VOLUME = 250_000


def _mcfunc_skip_ws(line: str, idx: int) -> int:
    n = len(line)
    while idx < n and line[idx] in " \t":
        idx += 1
    return idx


def _mcfunc_read_token(line: str, idx: int) -> Tuple[str, int]:
    idx = _mcfunc_skip_ws(line, idx)
    start = idx
    n = len(line)
    while idx < n and line[idx] not in " \t":
        idx += 1
    return line[start:idx], idx


def _mcfunc_parse_coord(tok: str, as_float: bool = False) -> Tuple[Any, bool]:
    s = tok.strip()
    if not s:
        raise ValueError("Empty coordinate token in .mcfunction")
    is_rel = s[0] in ("~", "^")
    num_str = s[1:] if is_rel else s
    val = 0.0 if not num_str else float(num_str)
    if as_float:
        return val, is_rel
    return int(math.floor(val)), is_rel


def _mcfunc_parse_block_spec(
    line: str, idx: int
) -> Tuple[str, Dict[str, str], Optional[Dict[str, Any]], int]:
    """Parse `<block_id>[prop=val,...][{snbt}]` starting at `idx`, preserving spaces inside SNBT."""
    idx = _mcfunc_skip_ws(line, idx)
    n = len(line)
    start = idx
    while idx < n and line[idx] not in " \t[{":
        idx += 1
    block_id = line[start:idx]
    if not block_id:
        raise ValueError(f"Expected block ID at pos {idx} in {line!r}")

    props: Dict[str, str] = {}
    if idx < n and line[idx] == "[":
        close_br = line.find("]", idx + 1)
        if close_br < 0:
            raise ValueError(f"Unterminated blockstate '[' in {line!r}")
        inner = line[idx + 1 : close_br]
        for pair in inner.split(","):
            if "=" in pair:
                pk, pv = pair.split("=", 1)
                props[pk.strip()] = pv.strip()
        idx = close_br + 1

    snbt_dict: Optional[Dict[str, Any]] = None
    if idx < n and line[idx] == "{":
        parsed_nbt, idx = parse_snbt_prefix(line, idx)
        if isinstance(parsed_nbt, dict):
            snbt_dict = parsed_nbt
    return block_id, props, snbt_dict, idx


def _mcfunc_block_matches_filter(
    existing_blk: Optional[Dict[str, Any]],
    filter_id: str,
    filter_props: Dict[str, str],
) -> bool:
    f_short = _strip_ns(filter_id).lower()
    if f_short in ("air", "cave_air", "void_air"):
        return existing_blk is None
    if existing_blk is None:
        return False
    state_str = to_minecraft_blockstate(existing_blk, waterlogged=bool(existing_blk.get("waterlogged")))
    e_name, e_props = parse_blockstate_string(state_str)
    if _strip_ns(e_name).lower() != f_short:
        return False
    for pk, pv in filter_props.items():
        if e_props.get(pk) != pv:
            return False
    return True


def _parse_mcfunction_with_stats(text: str, name: str = "mcfunction") -> Tuple[Dict[str, Any], Dict[str, int]]:
    """Parse `.mcfunction` commands (`setblock`, `fill`, `summon` + SNBT) and return `(circuit_dict, stats)`."""
    block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    inv_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    waterlogged_set: set = set()
    entities: List[Dict[str, Any]] = []
    parsed_env: Optional[Dict[str, Any]] = None
    stats = {
        "setblock": 0,
        "fill": 0,
        "summon": 0,
        "data_merge": 0,
        "clone": 0,
        "kill": 0,
        "comments": 0,
        "ignored": 0,
        "total_commands": 0,
    }

    def _place_block(
        pos: Tuple[int, int, int],
        tpl: Optional[Dict[str, Any]],
        snbt_dict: Optional[Dict[str, Any]],
    ) -> None:
        if tpl is None:
            block_map.pop(pos, None)
            inv_map.pop(pos, None)
            waterlogged_set.discard(pos)
            return
        blk = dict(tpl)
        if isinstance(blk.get("props"), dict):
            blk["props"] = dict(blk["props"])
        blk["pos"] = [pos[0], pos[1], pos[2]]
        block_map[pos] = blk
        if blk.get("waterlogged") is True:
            waterlogged_set.add(pos)
        else:
            waterlogged_set.discard(pos)
        inv_map.pop(pos, None)
        if isinstance(snbt_dict, dict):
            inv = _extract_inventory_from_nbt(snbt_dict, blk)
            if inv is not None:
                inv_map[pos] = {"pos": [pos[0], pos[1], pos[2]], **inv}

    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        if line.startswith("#"):
            stats["comments"] += 1
            if line.lower().startswith("# rsforge:environment "):
                raw_env_json = line[len("# rsforge:environment ") :].strip()
                if raw_env_json:
                    try:
                        env_obj = json.loads(raw_env_json)
                        if isinstance(env_obj, dict) and env_obj:
                            parsed_env = env_obj
                    except Exception:
                        pass
            continue
        if line.startswith("/"):
            line = line[1:].lstrip()
            if not line:
                continue

        verb, idx = _mcfunc_read_token(line, 0)
        verb_low = verb.lower()
        exec_ox = exec_oy = exec_oz = 0.0
        if verb_low == "execute":
            # Support `execute positioned ~x ~y ~z [positioned ...] run <setblock|fill|summon|data ...>`
            found_run = False
            while idx < len(line):
                sub, idx = _mcfunc_read_token(line, idx)
                sub_low = sub.lower()
                if not sub_low:
                    break
                if sub_low == "run":
                    verb, idx = _mcfunc_read_token(line, idx)
                    verb_low = verb.lower()
                    found_run = True
                    break
                if sub_low == "positioned":
                    ptx, idx = _mcfunc_read_token(line, idx)
                    pty, idx = _mcfunc_read_token(line, idx)
                    ptz, idx = _mcfunc_read_token(line, idx)
                    if not (ptx and pty and ptz):
                        break
                    px_v, px_rel = _mcfunc_parse_coord(ptx, as_float=True)
                    py_v, py_rel = _mcfunc_parse_coord(pty, as_float=True)
                    pz_v, pz_rel = _mcfunc_parse_coord(ptz, as_float=True)
                    exec_ox = (exec_ox + float(px_v)) if px_rel else float(px_v)
                    exec_oy = (exec_oy + float(py_v)) if py_rel else float(py_v)
                    exec_oz = (exec_oz + float(pz_v)) if pz_rel else float(pz_v)
                elif sub_low == "align":
                    axes_tok, idx = _mcfunc_read_token(line, idx)
                    if "x" in axes_tok:
                        exec_ox = float(math.floor(exec_ox))
                    if "y" in axes_tok:
                        exec_oy = float(math.floor(exec_oy))
                    if "z" in axes_tok:
                        exec_oz = float(math.floor(exec_oz))
                else:
                    # Unknown execute sub-clause: stop trying to parse this line
                    break
            if not found_run:
                stats["ignored"] += 1
                continue

        if verb_low == "setblock":
            stats["setblock"] += 1
            stats["total_commands"] += 1
            tx, idx = _mcfunc_read_token(line, idx)
            ty, idx = _mcfunc_read_token(line, idx)
            tz, idx = _mcfunc_read_token(line, idx)
            xv, x_rel = _mcfunc_parse_coord(tx, as_float=True)
            yv, y_rel = _mcfunc_parse_coord(ty, as_float=True)
            zv, z_rel = _mcfunc_parse_coord(tz, as_float=True)
            x = int(math.floor((exec_ox + float(xv)) if x_rel else float(xv)))
            y = int(math.floor((exec_oy + float(yv)) if y_rel else float(yv)))
            z = int(math.floor((exec_oz + float(zv)) if z_rel else float(zv)))
            block_id, bprops, snbt_dict, idx = _mcfunc_parse_block_spec(line, idx)
            mode_tok, idx = _mcfunc_read_token(line, idx)
            mode = mode_tok.lower() if mode_tok else "replace"
            pos = (x, y, z)
            if mode == "keep" and pos in block_map:
                continue
            tpl = from_minecraft_blockstate(block_id, bprops)
            _place_block(pos, tpl, snbt_dict)

        elif verb_low == "fill":
            stats["fill"] += 1
            stats["total_commands"] += 1
            tx1, idx = _mcfunc_read_token(line, idx)
            ty1, idx = _mcfunc_read_token(line, idx)
            tz1, idx = _mcfunc_read_token(line, idx)
            tx2, idx = _mcfunc_read_token(line, idx)
            ty2, idx = _mcfunc_read_token(line, idx)
            tz2, idx = _mcfunc_read_token(line, idx)
            axv, ax_rel = _mcfunc_parse_coord(tx1, as_float=True)
            ayv, ay_rel = _mcfunc_parse_coord(ty1, as_float=True)
            azv, az_rel = _mcfunc_parse_coord(tz1, as_float=True)
            bxv, bx_rel = _mcfunc_parse_coord(tx2, as_float=True)
            byv, by_rel = _mcfunc_parse_coord(ty2, as_float=True)
            bzv, bz_rel = _mcfunc_parse_coord(tz2, as_float=True)
            ax = int(math.floor((exec_ox + float(axv)) if ax_rel else float(axv)))
            ay = int(math.floor((exec_oy + float(ayv)) if ay_rel else float(ayv)))
            az = int(math.floor((exec_oz + float(azv)) if az_rel else float(azv)))
            bx = int(math.floor((exec_ox + float(bxv)) if bx_rel else float(bxv)))
            by = int(math.floor((exec_oy + float(byv)) if by_rel else float(byv)))
            bz = int(math.floor((exec_oz + float(bzv)) if bz_rel else float(bzv)))
            x0, x1 = min(ax, bx), max(ax, bx)
            y0, y1 = min(ay, by), max(ay, by)
            z0, z1 = min(az, bz), max(az, bz)
            vol = (x1 - x0 + 1) * (y1 - y0 + 1) * (z1 - z0 + 1)
            if vol > _MCFUNC_MAX_FILL_VOLUME:
                raise ValueError(
                    f"fill volume {vol} exceeds safety limit of {_MCFUNC_MAX_FILL_VOLUME} blocks: {line!r}"
                )
            block_id, bprops, snbt_dict, idx = _mcfunc_parse_block_spec(line, idx)
            mode_tok, idx = _mcfunc_read_token(line, idx)
            mode = mode_tok.lower() if mode_tok else "replace"
            filter_id: Optional[str] = None
            filter_props: Dict[str, str] = {}
            if mode == "replace":
                idx_after = _mcfunc_skip_ws(line, idx)
                if idx_after < len(line):
                    filter_id, filter_props, _, idx = _mcfunc_parse_block_spec(line, idx_after)

            tpl = from_minecraft_blockstate(block_id, bprops)
            # Fast path for full-box air clear (e.g. header `fill ~0 ~0 ~0 ~W ~H ~L minecraft:air`)
            if tpl is None and mode in ("replace", "destroy") and filter_id is None:
                if block_map:
                    to_del = [
                        p
                        for p in block_map.keys()
                        if (x0 <= p[0] <= x1) and (y0 <= p[1] <= y1) and (z0 <= p[2] <= z1)
                    ]
                    for p in to_del:
                        _place_block(p, None, None)
                continue

            for fy in range(y0, y1 + 1):
                for fz in range(z0, z1 + 1):
                    for fx in range(x0, x1 + 1):
                        pos = (fx, fy, fz)
                        if mode == "keep":
                            if pos in block_map:
                                continue
                            _place_block(pos, tpl, snbt_dict)
                        elif mode == "outline":
                            is_shell = (fx in (x0, x1)) or (fy in (y0, y1)) or (fz in (z0, z1))
                            if is_shell:
                                _place_block(pos, tpl, snbt_dict)
                        elif mode == "hollow":
                            is_shell = (fx in (x0, x1)) or (fy in (y0, y1)) or (fz in (z0, z1))
                            if is_shell:
                                _place_block(pos, tpl, snbt_dict)
                            else:
                                _place_block(pos, None, None)
                        elif mode == "replace" and filter_id is not None:
                            if _mcfunc_block_matches_filter(block_map.get(pos), filter_id, filter_props):
                                _place_block(pos, tpl, snbt_dict)
                        else:
                            _place_block(pos, tpl, snbt_dict)

        elif verb_low == "summon":
            stats["summon"] += 1
            stats["total_commands"] += 1
            ent_id, idx = _mcfunc_read_token(line, idx)
            if not ent_id:
                continue
            idx = _mcfunc_skip_ws(line, idx)
            ex, ey, ez = exec_ox, exec_oy, exec_oz
            ent_snbt: Dict[str, Any] = {}
            if idx < len(line):
                if line[idx] == "{":
                    parsed_e, idx = parse_snbt_prefix(line, idx)
                    if isinstance(parsed_e, dict):
                        ent_snbt = parsed_e
                else:
                    tx, idx = _mcfunc_read_token(line, idx)
                    ty, idx = _mcfunc_read_token(line, idx)
                    tz, idx = _mcfunc_read_token(line, idx)
                    ex_v, ex_rel = _mcfunc_parse_coord(tx, as_float=True)
                    ey_v, ey_rel = _mcfunc_parse_coord(ty, as_float=True)
                    ez_v, ez_rel = _mcfunc_parse_coord(tz, as_float=True)
                    ex = (exec_ox + float(ex_v)) if ex_rel else float(ex_v)
                    ey = (exec_oy + float(ey_v)) if ey_rel else float(ey_v)
                    ez = (exec_oz + float(ez_v)) if ez_rel else float(ez_v)
                    idx = _mcfunc_skip_ws(line, idx)
                    if idx < len(line) and line[idx] == "{":
                        parsed_e, idx = parse_snbt_prefix(line, idx)
                        if isinstance(parsed_e, dict):
                            ent_snbt = parsed_e
            ent_nbt = dict(ent_snbt)
            ent_nbt["id"] = ent_id
            ent_nbt["Pos"] = [ex, ey, ez]
            parsed_ent = _parse_entity_nbt(ent_nbt)
            if parsed_ent is not None:
                entities.append(parsed_ent)
        elif verb_low == "data":
            sub1, idx = _mcfunc_read_token(line, idx)
            sub2, idx = _mcfunc_read_token(line, idx)
            if sub1.lower() == "merge" and sub2.lower() == "block":
                stats["data_merge"] += 1
                stats["total_commands"] += 1
                tx, idx = _mcfunc_read_token(line, idx)
                ty, idx = _mcfunc_read_token(line, idx)
                tz, idx = _mcfunc_read_token(line, idx)
                xv, x_rel = _mcfunc_parse_coord(tx, as_float=True)
                yv, y_rel = _mcfunc_parse_coord(ty, as_float=True)
                zv, z_rel = _mcfunc_parse_coord(tz, as_float=True)
                x = int(math.floor((exec_ox + float(xv)) if x_rel else float(xv)))
                y = int(math.floor((exec_oy + float(yv)) if y_rel else float(yv)))
                z = int(math.floor((exec_oz + float(zv)) if z_rel else float(zv)))
                idx = _mcfunc_skip_ws(line, idx)
                if idx < len(line) and line[idx] == "{":
                    parsed_nbt, idx = parse_snbt_prefix(line, idx)
                    if isinstance(parsed_nbt, dict):
                        pos = (x, y, z)
                        blk = block_map.get(pos)
                        if blk is not None:
                            inv = _extract_inventory_from_nbt(parsed_nbt, blk)
                            if inv is not None:
                                inv_map[pos] = {"pos": [pos[0], pos[1], pos[2]], **inv}
                            elif "Items" in parsed_nbt and isinstance(parsed_nbt["Items"], list) and not parsed_nbt["Items"]:
                                inv_map.pop(pos, None)
            else:
                stats["ignored"] += 1
        elif verb_low == "clone":
            stats["clone"] += 1
            stats["total_commands"] += 1
            tx1, idx = _mcfunc_read_token(line, idx)
            ty1, idx = _mcfunc_read_token(line, idx)
            tz1, idx = _mcfunc_read_token(line, idx)
            tx2, idx = _mcfunc_read_token(line, idx)
            ty2, idx = _mcfunc_read_token(line, idx)
            tz2, idx = _mcfunc_read_token(line, idx)
            tdx, idx = _mcfunc_read_token(line, idx)
            tdy, idx = _mcfunc_read_token(line, idx)
            tdz, idx = _mcfunc_read_token(line, idx)
            if not (tx1 and ty1 and tz1 and tx2 and ty2 and tz2 and tdx and tdy and tdz):
                continue
            axv, ax_rel = _mcfunc_parse_coord(tx1, as_float=True)
            ayv, ay_rel = _mcfunc_parse_coord(ty1, as_float=True)
            azv, az_rel = _mcfunc_parse_coord(tz1, as_float=True)
            bxv, bx_rel = _mcfunc_parse_coord(tx2, as_float=True)
            byv, by_rel = _mcfunc_parse_coord(ty2, as_float=True)
            bzv, bz_rel = _mcfunc_parse_coord(tz2, as_float=True)
            dxv, dx_rel = _mcfunc_parse_coord(tdx, as_float=True)
            dyv, dy_rel = _mcfunc_parse_coord(tdy, as_float=True)
            dzv, dz_rel = _mcfunc_parse_coord(tdz, as_float=True)
            ax = int(math.floor((exec_ox + float(axv)) if ax_rel else float(axv)))
            ay = int(math.floor((exec_oy + float(ayv)) if ay_rel else float(ayv)))
            az = int(math.floor((exec_oz + float(azv)) if az_rel else float(azv)))
            bx = int(math.floor((exec_ox + float(bxv)) if bx_rel else float(bxv)))
            by = int(math.floor((exec_oy + float(byv)) if by_rel else float(byv)))
            bz = int(math.floor((exec_oz + float(bzv)) if bz_rel else float(bzv)))
            dst_x = int(math.floor((exec_ox + float(dxv)) if dx_rel else float(dxv)))
            dst_y = int(math.floor((exec_oy + float(dyv)) if dy_rel else float(dyv)))
            dst_z = int(math.floor((exec_oz + float(dzv)) if dz_rel else float(dzv)))
            sx0, sx1 = min(ax, bx), max(ax, bx)
            sy0, sy1 = min(ay, by), max(ay, by)
            sz0, sz1 = min(az, bz), max(az, bz)
            vol = (sx1 - sx0 + 1) * (sy1 - sy0 + 1) * (sz1 - sz0 + 1)
            if vol > _MCFUNC_MAX_FILL_VOLUME:
                raise ValueError(
                    f"clone volume {vol} exceeds safety limit of {_MCFUNC_MAX_FILL_VOLUME} blocks: {line!r}"
                )
            mask_tok, idx = _mcfunc_read_token(line, idx)
            mask_mode = mask_tok.lower() if mask_tok else "replace"
            filter_id_c: Optional[str] = None
            filter_props_c: Dict[str, str] = {}
            if mask_mode == "filtered":
                idx_after = _mcfunc_skip_ws(line, idx)
                if idx_after < len(line):
                    filter_id_c, filter_props_c, _, idx = _mcfunc_parse_block_spec(line, idx_after)
            clone_mode_tok, idx = _mcfunc_read_token(line, idx)
            clone_mode = clone_mode_tok.lower() if clone_mode_tok else "normal"

            # Snapshot source region before modifying so overlapping clones match vanilla Minecraft
            snapshot: List[Tuple[Tuple[int, int, int], Tuple[int, int, int], Optional[Dict[str, Any]], Optional[Dict[str, Any]], bool]] = []
            for sy in range(sy0, sy1 + 1):
                for sz in range(sz0, sz1 + 1):
                    for sx in range(sx0, sx1 + 1):
                        src_p = (sx, sy, sz)
                        dst_p = (dst_x + (sx - sx0), dst_y + (sy - sy0), dst_z + (sz - sz0))
                        src_b = block_map.get(src_p)
                        src_iv = inv_map.get(src_p)
                        src_wl = src_p in waterlogged_set
                        b_copy: Optional[Dict[str, Any]] = None
                        if src_b is not None:
                            b_copy = json.loads(json.dumps(src_b))
                        iv_copy: Optional[Dict[str, Any]] = None
                        if src_iv is not None:
                            iv_copy = json.loads(json.dumps(src_iv))
                        snapshot.append((src_p, dst_p, b_copy, iv_copy, src_wl))

            copied_dsts: set = set()
            if clone_mode == "move":
                for src_p, _dst_p, b_copy, _iv_copy, _src_wl in snapshot:
                    if mask_mode == "masked" and b_copy is None:
                        continue
                    if mask_mode == "filtered" and filter_id_c is not None:
                        if not _mcfunc_block_matches_filter(b_copy, filter_id_c, filter_props_c):
                            continue
                    _place_block(src_p, None, None)

            for _src_p, dst_p, b_copy, iv_copy, src_wl in snapshot:
                if mask_mode == "masked" and b_copy is None:
                    continue
                if mask_mode == "filtered" and filter_id_c is not None:
                    if not _mcfunc_block_matches_filter(b_copy, filter_id_c, filter_props_c):
                        continue
                copied_dsts.add(dst_p)
                if b_copy is None:
                    _place_block(dst_p, None, None)
                else:
                    b_copy["pos"] = [dst_p[0], dst_p[1], dst_p[2]]
                    block_map[dst_p] = b_copy
                    if src_wl:
                        waterlogged_set.add(dst_p)
                    else:
                        waterlogged_set.discard(dst_p)
                    if iv_copy is not None:
                        iv_copy["pos"] = [dst_p[0], dst_p[1], dst_p[2]]
                        inv_map[dst_p] = iv_copy
                    else:
                        inv_map.pop(dst_p, None)

        elif verb_low == "kill":
            stats["kill"] += 1
            stats["total_commands"] += 1
            sel_tok, idx = _mcfunc_read_token(line, idx)
            if sel_tok.startswith("@e"):
                sel_args: Dict[str, str] = {}
                if "[" in sel_tok and "]" in sel_tok:
                    inner_s = sel_tok[sel_tok.index("[") + 1 : sel_tok.rindex("]")]
                    for pair in inner_s.split(","):
                        if "=" in pair:
                            sk, sv = pair.split("=", 1)
                            sel_args[sk.strip().lower()] = sv.strip()
                want_type = sel_args.get("type")
                if want_type:
                    want_type = want_type.strip().lower()
                    if ":" not in want_type:
                        want_type = f"minecraft:{want_type}"
                tx_k = float(sel_args["x"]) if "x" in sel_args else exec_ox
                ty_k = float(sel_args["y"]) if "y" in sel_args else exec_oy
                tz_k = float(sel_args["z"]) if "z" in sel_args else exec_oz
                max_dist: Optional[float] = None
                if "distance" in sel_args:
                    ds = sel_args["distance"]
                    if ".." in ds:
                        hi_s = ds.split("..", 1)[1].strip()
                        if hi_s:
                            max_dist = float(hi_s)
                    elif ds:
                        max_dist = float(ds)
                lim_k = int(sel_args["limit"]) if "limit" in sel_args else None
                removed_cnt = 0
                kept_entities: List[Dict[str, Any]] = []
                for e_item in entities:
                    if lim_k is not None and removed_cnt >= lim_k:
                        kept_entities.append(e_item)
                        continue
                    e_comp = _serialize_entity_nbt(e_item, offset=(0.0, 0.0, 0.0))
                    eid_tag = e_comp.get("id")
                    e_mc_id = str(eid_tag.value if isinstance(eid_tag, NbtTag) else eid_tag or "").lower()
                    type_ok = (want_type is None) or (e_mc_id == want_type)
                    ep = e_item.get("pos") or [0.5, 0.0, 0.5]
                    dist_ok = True
                    if max_dist is not None:
                        d_val = math.sqrt(
                            (float(ep[0]) - tx_k) ** 2
                            + (float(ep[1]) - ty_k) ** 2
                            + (float(ep[2]) - tz_k) ** 2
                        )
                        dist_ok = d_val <= max_dist + 1e-6
                    if type_ok and dist_ok:
                        removed_cnt += 1
                    else:
                        kept_entities.append(e_item)
                entities = kept_entities
        else:
            stats["ignored"] += 1

    # Normalize min-corner to (0, 0, 0)
    if block_map:
        min_x = min(p[0] for p in block_map)
        min_y = min(p[1] for p in block_map)
        min_z = min(p[2] for p in block_map)
    elif entities:
        min_x = math.floor(min(float(e["pos"][0]) for e in entities))
        min_y = math.floor(min(float(e["pos"][1]) for e in entities))
        min_z = math.floor(min(float(e["pos"][2]) for e in entities))
    else:
        min_x = min_y = min_z = 0

    blocks: List[Dict[str, Any]] = []
    for (x, y, z), blk in sorted(block_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
        b = dict(blk)
        b["pos"] = [x - min_x, y - min_y, z - min_z]
        blocks.append(b)
    norm_invs: List[Dict[str, Any]] = []
    for (x, y, z), inv in sorted(inv_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
        norm_invs.append({**inv, "pos": [x - min_x, y - min_y, z - min_z]})
    norm_wl = sorted([x - min_x, y - min_y, z - min_z] for (x, y, z) in waterlogged_set)
    norm_ents: List[Dict[str, Any]] = [
        _shift_entity_pos_recursive(ent, -float(min_x), -float(min_y), -float(min_z))
        for ent in _link_nested_riders(entities)
    ]

    inputs, outputs = _auto_detect_ports(blocks)
    out: Dict[str, Any] = {
        "name": str(name or "mcfunction"),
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
    if parsed_env:
        out["environment"] = parsed_env
    stats["min_origin"] = [int(min_x), int(min_y), int(min_z)]
    if (int(min_x), int(min_y), int(min_z)) != (0, 0, 0):
        out["we_offset"] = [int(min_x), int(min_y), int(min_z)]
    return out, stats


def parse_mcfunction(text: str, name: str = "mcfunction") -> Dict[str, Any]:
    """Parse Minecraft `.mcfunction` command text (`setblock`, `fill`, `summon`, SNBT) into an RSEngineMC circuit dict."""
    circuit, _ = _parse_mcfunction_with_stats(text, name=name)
    return circuit


def _load_datapack_with_meta(
    path: str | Path,
    *,
    prefer_structure: bool = True,
) -> Tuple[Dict[str, Any], Dict[str, Any]]:
    """Internal helper loading a Minecraft Datapack `.zip` and returning `(circuit, datapack_meta)`."""
    p = Path(path)
    if not p.exists():
        raise FileNotFoundError(f"Datapack file not found: {p}")

    pack_format: Optional[int] = None
    pack_desc: str = ""
    namespaces: set = set()
    structure_entries: List[str] = []
    function_entries: List[str] = []
    tag_entries: List[str] = []

    with zipfile.ZipFile(p, "r") as zf:
        names = sorted(n for n in zf.namelist() if not n.endswith("/"))
        if "pack.mcmeta" in names:
            try:
                mcmeta = json.loads(zf.read("pack.mcmeta").decode("utf-8"))
                pack_obj = mcmeta.get("pack") if isinstance(mcmeta, dict) else None
                if isinstance(pack_obj, dict):
                    if pack_obj.get("pack_format") is not None:
                        pack_format = int(pack_obj["pack_format"])
                    if pack_obj.get("description") is not None:
                        pack_desc = str(pack_obj["description"])
            except Exception:
                pass

        for entry in names:
            parts = entry.split("/")
            if len(parts) >= 4 and parts[0] == "data":
                ns = parts[1]
                kind = parts[2]
                if ns != "minecraft":
                    namespaces.add(ns)
                if kind in ("structure", "structures") and entry.lower().endswith(".nbt"):
                    structure_entries.append(entry)
                elif kind in ("function", "functions") and entry.lower().endswith(".mcfunction"):
                    function_entries.append(entry)
                elif kind == "tags":
                    tag_entries.append(entry)

        source_kind = "empty"
        circuit: Dict[str, Any]
        if prefer_structure and structure_entries:
            chosen = structure_entries[0]
            struct_stem = Path(chosen).stem
            _, sroot = read_nbt_bytes(zf.read(chosen))
            circuit = _parse_structure_nbt_root(sroot, name=struct_stem)
            source_kind = "structure_nbt"
        else:
            # Prefer part_*.mcfunction in sorted order (auto-split builds), else build.mcfunction, else non-clear/reset functions
            part_files = sorted(
                fn for fn in function_entries if Path(fn).name.lower().startswith("part_")
            )
            build_files = sorted(
                fn for fn in function_entries if Path(fn).name.lower() == "build.mcfunction"
            )
            if part_files:
                chosen_funcs = part_files
            elif build_files:
                chosen_funcs = build_files
            else:
                chosen_funcs = [
                    fn
                    for fn in sorted(function_entries)
                    if Path(fn).name.lower() not in ("clear.mcfunction", "reset_inputs.mcfunction")
                ]
            if not chosen_funcs and structure_entries:
                chosen = structure_entries[0]
                _, sroot = read_nbt_bytes(zf.read(chosen))
                circuit = _parse_structure_nbt_root(sroot, name=Path(chosen).stem)
                source_kind = "structure_nbt"
            elif chosen_funcs:
                combined_chunks = [zf.read(fn).decode("utf-8", errors="replace") for fn in chosen_funcs]
                circuit = parse_mcfunction("\n".join(combined_chunks), name=p.stem)
                source_kind = "mcfunction"
            else:
                raise ValueError(
                    f"Datapack '{p.name}' contains no data/*/structure/*.nbt or data/*/function/*.mcfunction entries."
                )

    meta = {
        "pack_format": pack_format,
        "description": pack_desc,
        "namespaces": sorted(namespaces),
        "structures": structure_entries,
        "functions": function_entries,
        "tags": tag_entries,
        "files": names,
        "source": source_kind,
    }
    return circuit, meta


def load_datapack(path: str | Path, *, prefer_structure: bool = True) -> Dict[str, Any]:
    """Load a Minecraft Java 1.21+ Datapack `.zip` into an RSEngineMC circuit dict.

    Reads `data/*/structure/*.nbt` (preferred, lossless) or concatenates
    `data/*/function/{part_*,build}.mcfunction` when no structure `.nbt` is present
    (or when `prefer_structure=False`).
    """
    circuit, _meta = _load_datapack_with_meta(path, prefer_structure=prefer_structure)
    return circuit


def _read_mca_chunk_nbt(mca_path: Path, cx: int, cz: int) -> Optional[Dict[str, Any]]:
    """Read and decompress a single chunk `(cx, cz)` from an Anvil `.mca` region file."""
    if not mca_path.exists() or not mca_path.is_file():
        return None
    lx = cx & 31
    lz = cz & 31
    header_offset = 4 * (lx + lz * 32)
    with mca_path.open("rb") as fh:
        fh.seek(header_offset)
        loc_bytes = fh.read(4)
        if len(loc_bytes) < 4:
            return None
        sector_offset = (loc_bytes[0] << 16) | (loc_bytes[1] << 8) | loc_bytes[2]
        sector_count = loc_bytes[3]
        if sector_offset == 0 or sector_count == 0:
            return None
        fh.seek(sector_offset * 4096)
        hdr = fh.read(5)
        if len(hdr) < 5:
            return None
        payload_len = struct.unpack(">I", hdr[:4])[0]
        comp_type = hdr[4]
        if payload_len <= 1:
            return None
        compressed = fh.read(payload_len - 1)
    if comp_type == 1:
        raw_nbt = gzip.decompress(compressed)
    elif comp_type == 2:
        raw_nbt = zlib.decompress(compressed)
    elif comp_type == 3:
        raw_nbt = compressed
    else:
        raise ValueError(f"Unsupported Anvil chunk compression type {comp_type} in {mca_path.name} ({cx},{cz})")
    _, root = read_nbt_bytes(raw_nbt, little_endian=False)
    return root


def _normalize_region_bounds(bounds: Any) -> Tuple[int, int, int, int, int, int]:
    if isinstance(bounds, dict) and "min" in bounds and "max" in bounds:
        p0, p1 = bounds["min"], bounds["max"]
        x0, y0, z0 = int(p0[0]), int(p0[1]), int(p0[2])
        x1, y1, z1 = int(p1[0]), int(p1[1]), int(p1[2])
    elif isinstance(bounds, (list, tuple)) and len(bounds) == 2 and isinstance(bounds[0], (list, tuple)):
        p0, p1 = bounds[0], bounds[1]
        x0, y0, z0 = int(p0[0]), int(p0[1]), int(p0[2])
        x1, y1, z1 = int(p1[0]), int(p1[1]), int(p1[2])
    elif isinstance(bounds, (list, tuple)) and len(bounds) == 6:
        x0, y0, z0, x1, y1, z1 = (int(v) for v in bounds)
    else:
        raise ValueError(
            "bounds must be ((x0,y0,z0), (x1,y1,z1)), [x0,y0,z0,x1,y1,z1], or {'min': [...], 'max': [...]}."
        )
    return min(x0, x1), min(y0, y1), min(z0, z1), max(x0, x1), max(y0, y1), max(z0, z1)


def extract_region_mca(
    world_or_region_dir: str | Path,
    bounds: Any,
    *,
    include_entities: bool = True,
    normalize_origin: bool = True,
    name: Optional[str] = None,
) -> Dict[str, Any]:
    """Pure-stdlib Java 1.18–1.21.4 Anvil `.mca` region extractor.

    Parses `region/r.<rx>.<rz>.mca` 4 KiB sector headers + zlib/gzip chunk NBT
    (`sections[].block_states.{palette,data}` bit-packed longs + `block_entities`)
    and optional `entities/r.<rx>.<rz>.mca` inside inclusive `[x0,y0,z0]..[x1,y1,z1]`
    into a standard RSEngineMC circuit dict.
    """
    base_p = Path(world_or_region_dir)
    if not base_p.exists():
        raise FileNotFoundError(f"World or region path not found: {base_p}")

    single_mca: Optional[Path] = None
    if base_p.is_file() and base_p.suffix.lower() == ".mca":
        single_mca = base_p
        region_dir = base_p.parent
        entities_dir = region_dir.parent / "entities" if region_dir.name.lower() == "region" else region_dir / "entities"
    elif (base_p / "region").is_dir():
        region_dir = base_p / "region"
        entities_dir = base_p / "entities"
    else:
        region_dir = base_p
        entities_dir = base_p.parent / "entities" if base_p.name.lower() == "region" else base_p / "entities"

    min_x, min_y, min_z, max_x, max_y, max_z = _normalize_region_bounds(bounds)
    ox, oy, oz = (min_x, min_y, min_z) if normalize_origin else (0, 0, 0)

    min_cx, max_cx = min_x >> 4, max_x >> 4
    min_cz, max_cz = min_z >> 4, max_z >> 4

    blocks_by_pos: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    inventories: List[Dict[str, Any]] = []
    waterlogged_set: set = set()
    entities: List[Dict[str, Any]] = []
    seen_ent_keys: set = set()
    chunks_read = 0
    data_version: Optional[int] = None

    def _add_entity_if_in_bounds(ent_nbt: Any) -> None:
        if not isinstance(ent_nbt, dict):
            return
        pos_raw = ent_nbt.get("Pos")
        if not isinstance(pos_raw, list) or len(pos_raw) < 3:
            return
        ex, ey, ez = float(pos_raw[0]), float(pos_raw[1]), float(pos_raw[2])
        if not (min_x <= ex <= max_x + 1.0 and min_y <= ey <= max_y + 1.0 and min_z <= ez <= max_z + 1.0):
            return
        uuid_raw = ent_nbt.get("UUID")
        if isinstance(uuid_raw, (list, tuple)) and len(uuid_raw) == 4:
            dedup_key: Any = ("uuid", tuple(int(v) for v in uuid_raw))
        else:
            dedup_key = ("pos", str(ent_nbt.get("id") or ""), round(ex, 4), round(ey, 4), round(ez, 4))
        if dedup_key in seen_ent_keys:
            return
        parsed = _parse_entity_nbt(ent_nbt, origin_offset=(-float(ox), -float(oy), -float(oz)))
        if parsed is not None:
            seen_ent_keys.add(dedup_key)
            entities.append(parsed)

    for cz in range(min_cz, max_cz + 1):
        for cx in range(min_cx, max_cx + 1):
            rx, rz = cx >> 5, cz >> 5
            mca_file = single_mca if single_mca is not None else (region_dir / f"r.{rx}.{rz}.mca")
            chunk = _read_mca_chunk_nbt(mca_file, cx, cz)
            if chunk is None:
                continue
            chunks_read += 1
            if data_version is None and chunk.get("DataVersion") is not None:
                data_version = int(chunk["DataVersion"])

            level = chunk.get("Level") if isinstance(chunk.get("Level"), dict) else chunk
            sections = chunk.get("sections")
            if not isinstance(sections, list):
                sections = level.get("Sections") if isinstance(level.get("Sections"), list) else []

            chunk_wx0 = cx * 16
            chunk_wz0 = cz * 16
            lx_lo = max(0, min_x - chunk_wx0)
            lx_hi = min(15, max_x - chunk_wx0)
            lz_lo = max(0, min_z - chunk_wz0)
            lz_hi = min(15, max_z - chunk_wz0)

            for sec in sections:
                if not isinstance(sec, dict) or "Y" not in sec:
                    continue
                sy = int(sec["Y"])
                sec_wy0 = sy * 16
                sec_wy1 = sec_wy0 + 15
                if sec_wy1 < min_y or sec_wy0 > max_y:
                    continue

                bs_obj = sec.get("block_states") if isinstance(sec.get("block_states"), dict) else None
                if bs_obj is not None:
                    raw_pal = bs_obj.get("palette") or []
                    raw_data = bs_obj.get("data") or []
                else:
                    raw_pal = sec.get("Palette") or []
                    raw_data = sec.get("BlockStates") or []

                if not isinstance(raw_pal, list) or not raw_pal:
                    continue

                conv_pal: List[Optional[Dict[str, Any]]] = []
                for pe in raw_pal:
                    if not isinstance(pe, dict):
                        conv_pal.append(None)
                        continue
                    bname = str(pe.get("Name", "minecraft:air"))
                    bprops = {str(k): str(v) for k, v in (pe.get("Properties") or {}).items()}
                    conv_pal.append(from_minecraft_blockstate(bname, bprops))

                ly_lo = max(0, min_y - sec_wy0)
                ly_hi = min(15, max_y - sec_wy0)

                if len(conv_pal) == 1 or not raw_data:
                    sole = conv_pal[0]
                    if sole is None:
                        continue
                    for ly in range(ly_lo, ly_hi + 1):
                        wy = sec_wy0 + ly
                        for lz in range(lz_lo, lz_hi + 1):
                            wz = chunk_wz0 + lz
                            for lx in range(lx_lo, lx_hi + 1):
                                wx = chunk_wx0 + lx
                                rel = (wx - ox, wy - oy, wz - oz)
                                blk = dict(sole)
                                if isinstance(blk.get("props"), dict):
                                    blk["props"] = dict(blk["props"])
                                blk["pos"] = [rel[0], rel[1], rel[2]]
                                blocks_by_pos[rel] = blk
                                if blk.get("waterlogged") is True:
                                    waterlogged_set.add(rel)
                    continue

                bits = max(4, (len(conv_pal) - 1).bit_length())
                vals_per_long = 64 // bits
                mask = (1 << bits) - 1
                expected_unspanned = (4096 + vals_per_long - 1) // vals_per_long
                use_spanned = len(raw_data) < expected_unspanned

                for ly in range(ly_lo, ly_hi + 1):
                    wy = sec_wy0 + ly
                    y_base = ly << 8
                    for lz in range(lz_lo, lz_hi + 1):
                        wz = chunk_wz0 + lz
                        yz_base = y_base | (lz << 4)
                        for lx in range(lx_lo, lx_hi + 1):
                            b_idx = yz_base | lx
                            if not use_spanned:
                                l_idx = b_idx // vals_per_long
                                bit_off = (b_idx % vals_per_long) * bits
                                if l_idx >= len(raw_data):
                                    continue
                                pid = ((int(raw_data[l_idx]) & 0xFFFFFFFFFFFFFFFF) >> bit_off) & mask
                            else:
                                bit_pos = b_idx * bits
                                l_idx = bit_pos >> 6
                                bit_off = bit_pos & 63
                                if l_idx >= len(raw_data):
                                    continue
                                lo = (int(raw_data[l_idx]) & 0xFFFFFFFFFFFFFFFF) >> bit_off
                                if bit_off + bits > 64 and l_idx + 1 < len(raw_data):
                                    hi = (int(raw_data[l_idx + 1]) & 0xFFFFFFFFFFFFFFFF) << (64 - bit_off)
                                    pid = (lo | hi) & mask
                                else:
                                    pid = lo & mask
                            if pid < 0 or pid >= len(conv_pal):
                                continue
                            tpl = conv_pal[pid]
                            if tpl is None:
                                continue
                            wx = chunk_wx0 + lx
                            rel = (wx - ox, wy - oy, wz - oz)
                            blk = dict(tpl)
                            if isinstance(blk.get("props"), dict):
                                blk["props"] = dict(blk["props"])
                            blk["pos"] = [rel[0], rel[1], rel[2]]
                            blocks_by_pos[rel] = blk
                            if blk.get("waterlogged") is True:
                                waterlogged_set.add(rel)

            # Block entities inside bounds
            raw_bes = chunk.get("block_entities")
            if not isinstance(raw_bes, list):
                raw_bes = level.get("TileEntities") if isinstance(level.get("TileEntities"), list) else []
            for te in raw_bes:
                if not isinstance(te, dict) or not all(k in te for k in ("x", "y", "z")):
                    continue
                bx, by, bz = int(te["x"]), int(te["y"]), int(te["z"])
                if not (min_x <= bx <= max_x and min_y <= by <= max_y and min_z <= bz <= max_z):
                    continue
                rel = (bx - ox, by - oy, bz - oz)
                blk = blocks_by_pos.get(rel)
                if blk is None:
                    continue
                inv = _extract_inventory_from_nbt(te, blk)
                if inv is not None:
                    inventories.append({"pos": [rel[0], rel[1], rel[2]], **inv})

            # Entities from chunk NBT (if embedded) and/or entities/r.<rx>.<rz>.mca (1.17+)
            if include_entities:
                for ek in ("entities", "Entities"):
                    raw_c_ents = chunk.get(ek) if isinstance(chunk.get(ek), list) else (
                        level.get(ek) if isinstance(level.get(ek), list) else None
                    )
                    if isinstance(raw_c_ents, list):
                        for ent_nbt in raw_c_ents:
                            _add_entity_if_in_bounds(ent_nbt)
                if entities_dir.is_dir():
                    ent_mca = entities_dir / f"r.{rx}.{rz}.mca"
                    ent_chunk = _read_mca_chunk_nbt(ent_mca, cx, cz)
                    if isinstance(ent_chunk, dict):
                        for ek in ("Entities", "entities"):
                            if isinstance(ent_chunk.get(ek), list):
                                for ent_nbt in ent_chunk[ek]:
                                    _add_entity_if_in_bounds(ent_nbt)

    blocks = [blocks_by_pos[k] for k in sorted(blocks_by_pos.keys(), key=lambda p: (p[1], p[2], p[0]))]
    inputs, outputs = _auto_detect_ports(blocks)
    circ_name = str(name or f"region_{min_x}_{min_y}_{min_z}_{max_x}_{max_y}_{max_z}")
    out: Dict[str, Any] = {
        "name": circ_name,
        "version": "java_1_21_4",
        "blocks": blocks,
        "inputs": inputs,
        "outputs": outputs,
        "region_bounds": {"min": [min_x, min_y, min_z], "max": [max_x, max_y, max_z]},
        "chunks_read": chunks_read,
    }
    if data_version is not None:
        out["data_version"] = data_version
    if normalize_origin and (min_x != 0 or min_y != 0 or min_z != 0):
        out["we_offset"] = [min_x, min_y, min_z]
    if inventories:
        out["inventories"] = inventories
    if waterlogged_set:
        out["waterlogged"] = sorted([x, y, z] for (x, y, z) in waterlogged_set)
    if entities:
        out["entities"] = _link_nested_riders(entities)
    return out


def _parse_mca_filename_coords(mca_path: Path) -> Tuple[int, int]:
    """Parse `(rx, rz)` region coordinates from an Anvil filename `r.<rx>.<rz>.mca`."""
    parts = mca_path.stem.split(".")
    if len(parts) == 3 and parts[0].lower() == "r":
        try:
            return int(parts[1]), int(parts[2])
        except ValueError:
            pass
    return 0, 0


def _pack_anvil_block_states(indices: List[int], palette_len: int) -> List[int]:
    """Pack 4096 section blockstate palette indices into Java 1.16–1.21.4 unspanned 64-bit signed longs."""
    bits = max(4, (max(1, palette_len) - 1).bit_length())
    vals_per_long = 64 // bits
    n_longs = (len(indices) + vals_per_long - 1) // vals_per_long
    mask = (1 << bits) - 1
    ulong_arr = [0] * n_longs
    for b_idx, pid in enumerate(indices):
        l_idx = b_idx // vals_per_long
        bit_off = (b_idx % vals_per_long) * bits
        ulong_arr[l_idx] |= (int(pid) & mask) << bit_off
    return [v - (1 << 64) if v >= (1 << 63) else v for v in ulong_arr]


def _unpack_anvil_section_states(sec: Dict[str, Any]) -> Tuple[List[Dict[str, Any]], List[int]]:
    """Unpack an existing Anvil section's `block_states.{palette,data}` into `(raw_palette, 4096_indices)`."""
    bs_obj = sec.get("block_states") if isinstance(sec.get("block_states"), dict) else None
    if bs_obj is not None:
        raw_pal = list(bs_obj.get("palette") or [])
        raw_data = list(bs_obj.get("data") or [])
    else:
        raw_pal = list(sec.get("Palette") or [])
        raw_data = list(sec.get("BlockStates") or [])
    if not raw_pal:
        return [{"Name": "minecraft:air"}], [0] * 4096
    if len(raw_pal) == 1 or not raw_data:
        return raw_pal, [0] * 4096
    bits = max(4, (len(raw_pal) - 1).bit_length())
    vals_per_long = 64 // bits
    mask = (1 << bits) - 1
    expected_unspanned = (4096 + vals_per_long - 1) // vals_per_long
    use_spanned = len(raw_data) < expected_unspanned
    out_ids = [0] * 4096
    for b_idx in range(4096):
        if not use_spanned:
            l_idx = b_idx // vals_per_long
            bit_off = (b_idx % vals_per_long) * bits
            if l_idx < len(raw_data):
                out_ids[b_idx] = ((int(raw_data[l_idx]) & 0xFFFFFFFFFFFFFFFF) >> bit_off) & mask
        else:
            bit_pos = b_idx * bits
            l_idx = bit_pos >> 6
            bit_off = bit_pos & 63
            if l_idx < len(raw_data):
                lo = (int(raw_data[l_idx]) & 0xFFFFFFFFFFFFFFFF) >> bit_off
                if bit_off + bits > 64 and l_idx + 1 < len(raw_data):
                    hi = (int(raw_data[l_idx + 1]) & 0xFFFFFFFFFFFFFFFF) << (64 - bit_off)
                    out_ids[b_idx] = (lo | hi) & mask
                else:
                    out_ids[b_idx] = lo & mask
    return raw_pal, out_ids


def _palette_entry_to_state_str(pe: Dict[str, Any]) -> str:
    bname = str(pe.get("Name", "minecraft:air"))
    bprops = pe.get("Properties")
    if isinstance(bprops, dict) and bprops:
        props_s = ",".join(f"{k}={v}" for k, v in sorted((str(k), str(v)) for k, v in bprops.items()))
        return f"{bname}[{props_s}]"
    return bname


def _state_str_to_palette_nbt(state_str: str) -> Dict[str, Any]:
    bname, bprops = parse_blockstate_string(state_str)
    entry: Dict[str, Any] = {"Name": nbt_str(bname)}
    if bprops:
        entry["Properties"] = {k: nbt_str(v) for k, v in sorted(bprops.items())}
    return entry


def _read_all_mca_raw_chunks(mca_path: Path) -> Dict[Tuple[int, int], Tuple[bytes, int]]:
    """Read all populated raw uncompressed chunk NBT bytes and timestamps from an `.mca` file."""
    chunks: Dict[Tuple[int, int], Tuple[bytes, int]] = {}
    if not mca_path.exists() or not mca_path.is_file():
        return chunks
    raw = mca_path.read_bytes()
    if len(raw) < 8192:
        return chunks
    for slot in range(1024):
        off_i = slot * 4
        sector_offset = (raw[off_i] << 16) | (raw[off_i + 1] << 8) | raw[off_i + 2]
        sector_count = raw[off_i + 3]
        if sector_offset == 0 or sector_count == 0:
            continue
        byte_off = sector_offset * 4096
        if byte_off + 5 > len(raw):
            continue
        payload_len = struct.unpack(">I", raw[byte_off : byte_off + 4])[0]
        comp_type = raw[byte_off + 4]
        if payload_len <= 1 or byte_off + 4 + payload_len > len(raw):
            continue
        compressed = raw[byte_off + 5 : byte_off + 4 + payload_len]
        if comp_type == 1:
            raw_nbt = gzip.decompress(compressed)
        elif comp_type == 2:
            raw_nbt = zlib.decompress(compressed)
        elif comp_type == 3:
            raw_nbt = compressed
        else:
            continue
        ts = struct.unpack(">I", raw[4096 + off_i : 4096 + off_i + 4])[0]
        chunks[(slot & 31, slot >> 5)] = (raw_nbt, ts)
    return chunks


def _write_mca_raw_chunks(mca_path: Path, chunks_by_local: Dict[Tuple[int, int], Tuple[bytes, int]]) -> Path:
    """Write a valid 4 KiB-aligned Anvil `.mca` region file with zlib-compressed chunk payloads."""
    loc_table = bytearray(4096)
    ts_table = bytearray(4096)
    body_parts: List[bytes] = []
    cur_sector = 2  # Sectors 0 & 1 are location and timestamp headers

    for (lx, lz) in sorted(chunks_by_local.keys(), key=lambda p: (p[1], p[0])):
        raw_nbt, ts = chunks_by_local[(lx, lz)]
        compressed = zlib.compress(raw_nbt)
        chunk_frame = struct.pack(">IB", len(compressed) + 1, 2) + compressed
        sector_count = (len(chunk_frame) + 4095) // 4096
        if sector_count > 255:
            raise ValueError(f"Chunk ({lx},{lz}) exceeds 255-sector Anvil limit ({sector_count} sectors)")
        padded = chunk_frame + b"\x00" * (sector_count * 4096 - len(chunk_frame))
        slot_off = 4 * ((lx & 31) + (lz & 31) * 32)
        loc_table[slot_off] = (cur_sector >> 16) & 0xFF
        loc_table[slot_off + 1] = (cur_sector >> 8) & 0xFF
        loc_table[slot_off + 2] = cur_sector & 0xFF
        loc_table[slot_off + 3] = sector_count & 0xFF
        struct.pack_into(">I", ts_table, slot_off, int(ts) & 0xFFFFFFFF)
        body_parts.append(padded)
        cur_sector += sector_count

    mca_path.parent.mkdir(parents=True, exist_ok=True)
    mca_path.write_bytes(bytes(loc_table) + bytes(ts_table) + b"".join(body_parts))
    return mca_path


def _py_nbt_dict_to_typed(obj: Any) -> Any:
    """Recursively wrap decoded Python NBT structures (from `read_nbt_bytes`) into typed `NbtTag` values."""
    if isinstance(obj, NbtTag):
        return obj
    if isinstance(obj, dict):
        return {str(k): _py_nbt_dict_to_typed(v) for k, v in obj.items()}
    return _py_to_nbt_value(obj)


def _build_anvil_chunk_nbt(
    cx: int,
    cz: int,
    chunk_blocks: Dict[Tuple[int, int, int], Dict[str, Any]],
    chunk_invs: Dict[Tuple[int, int, int], Dict[str, Any]],
    chunk_wl: set,
    chunk_entities: List[Dict[str, Any]],
    origin: Tuple[int, int, int],
    data_version: int = 4189,
    existing_chunk: Optional[Dict[str, Any]] = None,
    by_pos: Optional[Dict[Tuple[int, int, int], Dict[str, Any]]] = None,
) -> Tuple[Dict[str, Any], int]:
    """Build a valid Java 1.21.4 Anvil chunk compound NBT, optionally merging onto `existing_chunk`."""
    ox, oy, oz = origin
    chunk_wx0 = cx * 16
    chunk_wz0 = cz * 16

    # Group incoming circuit blocks by section Y (`wy >> 4`)
    new_by_sy: Dict[int, Dict[Tuple[int, int, int], Dict[str, Any]]] = {}
    for (wx, wy, wz), blk in chunk_blocks.items():
        new_by_sy.setdefault(wy >> 4, {})[(wx, wy, wz)] = blk

    existing_secs_by_sy: Dict[int, Dict[str, Any]] = {}
    if isinstance(existing_chunk, dict):
        raw_secs = existing_chunk.get("sections")
        if not isinstance(raw_secs, list) and isinstance(existing_chunk.get("Level"), dict):
            raw_secs = existing_chunk["Level"].get("Sections")
        for sec in raw_secs or []:
            if isinstance(sec, dict) and "Y" in sec:
                existing_secs_by_sy[int(sec["Y"])] = sec

    all_sys = sorted(set(existing_secs_by_sy.keys()) | set(new_by_sy.keys()))
    if not all_sys:
        all_sys = [oy >> 4]

    sections_nbt: List[Dict[str, Any]] = []
    for sy in all_sys:
        sec_wy0 = sy * 16
        incoming = new_by_sy.get(sy)
        ex_sec = existing_secs_by_sy.get(sy)

        if incoming is None and ex_sec is not None:
            # Preserve untouched existing section verbatim
            raw_pal_e, ids_e = _unpack_anvil_section_states(ex_sec)
            pal_nbt_e = [_state_str_to_palette_nbt(_palette_entry_to_state_str(pe)) for pe in raw_pal_e]
            bs_nbt_e: Dict[str, Any] = {"palette": nbt_list(TAG_COMPOUND, pal_nbt_e)}
            if len(pal_nbt_e) > 1:
                bs_nbt_e["data"] = nbt_long_array(_pack_anvil_block_states(ids_e, len(pal_nbt_e)))
            sec_out_e: Dict[str, Any] = {
                "Y": nbt_byte(sy),
                "block_states": bs_nbt_e,
                "biomes": (
                    _py_nbt_dict_to_typed(ex_sec["biomes"])
                    if isinstance(ex_sec.get("biomes"), dict)
                    else {"palette": nbt_list(TAG_STRING, [nbt_str("minecraft:plains")])}
                ),
            }
            sections_nbt.append(sec_out_e)
            continue

        # Start from existing section state strings if merging, else all air
        if ex_sec is not None:
            raw_pal_e, ids_e = _unpack_anvil_section_states(ex_sec)
            pal_strs_e = [_palette_entry_to_state_str(pe) for pe in raw_pal_e]
            voxel_states = [
                pal_strs_e[pid] if 0 <= pid < len(pal_strs_e) else "minecraft:air" for pid in ids_e
            ]
        else:
            voxel_states = ["minecraft:air"] * 4096

        for (wx, wy, wz), blk in (incoming or {}).items():
            lx = wx - chunk_wx0
            ly = wy - sec_wy0
            lz = wz - chunk_wz0
            if 0 <= lx < 16 and 0 <= ly < 16 and 0 <= lz < 16:
                eff_blk = _sync_blockstate_for_export(blk, chunk_invs.get((wx, wy, wz)))
                voxel_states[(ly << 8) | (lz << 4) | lx] = to_minecraft_blockstate(
                    eff_blk, waterlogged=((wx, wy, wz) in chunk_wl), by_pos=by_pos
                )

        palette_index: Dict[str, int] = {}
        palette_entries: List[Dict[str, Any]] = []
        indices: List[int] = []
        for st_str in voxel_states:
            pid = palette_index.get(st_str)
            if pid is None:
                pid = len(palette_entries)
                palette_index[st_str] = pid
                palette_entries.append(_state_str_to_palette_nbt(st_str))
            indices.append(pid)

        bs_nbt: Dict[str, Any] = {"palette": nbt_list(TAG_COMPOUND, palette_entries)}
        if len(palette_entries) > 1:
            bs_nbt["data"] = nbt_long_array(_pack_anvil_block_states(indices, len(palette_entries)))
        biomes_nbt = (
            _py_nbt_dict_to_typed(ex_sec["biomes"])
            if isinstance(ex_sec, dict) and isinstance(ex_sec.get("biomes"), dict)
            else {"palette": nbt_list(TAG_STRING, [nbt_str("minecraft:plains")])}
        )
        sections_nbt.append(
            {
                "Y": nbt_byte(sy),
                "block_states": bs_nbt,
                "biomes": biomes_nbt,
            }
        )

    # Collect BlockEntities at world coordinates (x=wx, y=wy, z=wz)
    world_invs_list = [
        {**inv, "pos": [wx, wy, wz]} for (wx, wy, wz), inv in chunk_invs.items()
    ]
    sub_circ = {"inventories": world_invs_list}
    collected_bes = _collect_block_entities_nbt(sub_circ, chunk_blocks, 0, 0, 0)
    new_be_by_pos: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for (bx, by, bz), te_comp in collected_bes:
        new_be_by_pos[(bx, by, bz)] = te_comp

    block_entities_nbt: List[Dict[str, Any]] = []
    if isinstance(existing_chunk, dict):
        raw_ex_bes = existing_chunk.get("block_entities")
        if not isinstance(raw_ex_bes, list) and isinstance(existing_chunk.get("Level"), dict):
            raw_ex_bes = existing_chunk["Level"].get("TileEntities")
        for ex_te in raw_ex_bes or []:
            if not isinstance(ex_te, dict) or not all(k in ex_te for k in ("x", "y", "z")):
                continue
            pos_k = (int(ex_te["x"]), int(ex_te["y"]), int(ex_te["z"]))
            if pos_k not in chunk_blocks and pos_k not in new_be_by_pos:
                block_entities_nbt.append(_py_nbt_dict_to_typed(ex_te))
    for _pos_k, te_comp in sorted(new_be_by_pos.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
        block_entities_nbt.append(te_comp)

    # Entities at world coordinates (existing preserved if merging + new circuit entities)
    entities_nbt: List[Dict[str, Any]] = []
    if isinstance(existing_chunk, dict):
        for ek in ("entities", "Entities"):
            raw_ex_ents = existing_chunk.get(ek)
            if isinstance(raw_ex_ents, list):
                for ex_e in raw_ex_ents:
                    if isinstance(ex_e, dict):
                        entities_nbt.append(_py_nbt_dict_to_typed(ex_e))
                break
    for ent in chunk_entities:
        entities_nbt.append(_serialize_entity_nbt(ent, offset=(-float(ox), -float(oy), -float(oz))))

    eff_dv = (
        int(existing_chunk["DataVersion"])
        if isinstance(existing_chunk, dict) and existing_chunk.get("DataVersion") is not None
        else int(data_version)
    )
    chunk_root: Dict[str, Any] = {
        "DataVersion": nbt_int(eff_dv),
        "xPos": nbt_int(cx),
        "yPos": nbt_int(min(all_sys)),
        "zPos": nbt_int(cz),
        "Status": nbt_str(str(existing_chunk.get("Status") or "minecraft:full") if isinstance(existing_chunk, dict) else "minecraft:full"),
        "LastUpdate": nbt_long(int(existing_chunk.get("LastUpdate", 0)) if isinstance(existing_chunk, dict) else 0),
        "InhabitedTime": nbt_long(int(existing_chunk.get("InhabitedTime", 0)) if isinstance(existing_chunk, dict) else 0),
        "sections": nbt_list(TAG_COMPOUND, sections_nbt),
        "block_entities": nbt_list(TAG_COMPOUND, block_entities_nbt),
        "entities": nbt_list(TAG_COMPOUND, entities_nbt),
        "block_ticks": nbt_list(TAG_COMPOUND, []),
        "fluid_ticks": nbt_list(TAG_COMPOUND, []),
    }
    return chunk_root, len(block_entities_nbt)


def inspect_region_mca(path: str | Path) -> Dict[str, Any]:
    """Fast pure-stdlib Anvil `.mca` region inspector.

    Parses the 4 KiB sector/timestamp headers and chunk NBT metadata to report populated
    chunks `(cx, cz)`, `DataVersion`, Y-section ranges, and block-entity/entity counts.
    """
    t0 = time.perf_counter()
    p = Path(path)
    if not p.exists():
        raise FileNotFoundError(f"Region path not found: {p}")

    mca_files: List[Path] = []
    entities_dir: Optional[Path] = None
    if p.is_file():
        mca_files = [p]
        parent = p.parent
        cand_ent = parent.parent / "entities" if parent.name.lower() == "region" else parent / "entities"
        if cand_ent.is_dir():
            entities_dir = cand_ent
    elif (p / "region").is_dir():
        mca_files = sorted((p / "region").glob("r.*.*.mca"))
        if (p / "entities").is_dir():
            entities_dir = p / "entities"
    else:
        mca_files = sorted(p.glob("*.mca"))
        cand_ent = p.parent / "entities" if p.name.lower() == "region" else p / "entities"
        if cand_ent.is_dir():
            entities_dir = cand_ent

    chunks_summary: List[Dict[str, Any]] = []
    populated_chunks: List[List[int]] = []
    total_bytes = 0
    total_be = 0
    total_ent = 0
    global_dv: Optional[int] = None
    all_sy_min: List[int] = []
    all_sy_max: List[int] = []

    for mca_file in mca_files:
        raw = mca_file.read_bytes()
        total_bytes += len(raw)
        if len(raw) < 8192:
            continue
        rx, rz = _parse_mca_filename_coords(mca_file)
        ent_mca = (entities_dir / mca_file.name) if entities_dir is not None else None
        has_ent_mca = ent_mca is not None and ent_mca.is_file()

        for slot in range(1024):
            off_i = slot * 4
            sector_offset = (raw[off_i] << 16) | (raw[off_i + 1] << 8) | raw[off_i + 2]
            sector_count = raw[off_i + 3]
            if sector_offset == 0 or sector_count == 0:
                continue
            byte_off = sector_offset * 4096
            if byte_off + 5 > len(raw):
                continue
            payload_len = struct.unpack(">I", raw[byte_off : byte_off + 4])[0]
            comp_type = raw[byte_off + 4]
            if payload_len <= 1 or byte_off + 4 + payload_len > len(raw):
                continue
            compressed = raw[byte_off + 5 : byte_off + 4 + payload_len]
            if comp_type == 1:
                raw_nbt = gzip.decompress(compressed)
            elif comp_type == 2:
                raw_nbt = zlib.decompress(compressed)
            elif comp_type == 3:
                raw_nbt = compressed
            else:
                continue
            _, chunk = read_nbt_bytes(raw_nbt, little_endian=False)
            ts = struct.unpack(">I", raw[4096 + off_i : 4096 + off_i + 4])[0]
            lx, lz = slot & 31, slot >> 5
            level = chunk.get("Level") if isinstance(chunk.get("Level"), dict) else chunk
            cx = int(chunk.get("xPos", level.get("xPos", rx * 32 + lx)))
            cz = int(chunk.get("zPos", level.get("zPos", rz * 32 + lz)))
            dv = int(chunk["DataVersion"]) if chunk.get("DataVersion") is not None else None
            if global_dv is None and dv is not None:
                global_dv = dv

            secs = chunk.get("sections")
            if not isinstance(secs, list):
                secs = level.get("Sections") if isinstance(level.get("Sections"), list) else []
            sec_ys = [int(s["Y"]) for s in secs if isinstance(s, dict) and "Y" in s]
            sy_range = [min(sec_ys), max(sec_ys)] if sec_ys else None
            y_block_range = [sy_range[0] * 16, sy_range[1] * 16 + 15] if sy_range is not None else None
            if sy_range is not None:
                all_sy_min.append(sy_range[0])
                all_sy_max.append(sy_range[1])

            raw_bes = chunk.get("block_entities")
            if not isinstance(raw_bes, list):
                raw_bes = level.get("TileEntities") if isinstance(level.get("TileEntities"), list) else []
            be_cnt = len(raw_bes)

            ent_cnt = 0
            for ek in ("entities", "Entities"):
                raw_ce = chunk.get(ek) if isinstance(chunk.get(ek), list) else (
                    level.get(ek) if isinstance(level.get(ek), list) else None
                )
                if isinstance(raw_ce, list):
                    ent_cnt += len(raw_ce)
                    break
            if has_ent_mca and ent_mca is not None:
                ent_chunk = _read_mca_chunk_nbt(ent_mca, cx, cz)
                if isinstance(ent_chunk, dict):
                    for ek in ("Entities", "entities"):
                        if isinstance(ent_chunk.get(ek), list):
                            ent_cnt += len(ent_chunk[ek])
                            break

            total_be += be_cnt
            total_ent += ent_cnt
            populated_chunks.append([cx, cz])
            chunks_summary.append(
                {
                    "cx": cx,
                    "cz": cz,
                    "file": mca_file.name,
                    "data_version": dv,
                    "y_section_range": sy_range,
                    "y_block_range": y_block_range,
                    "section_count": len(sec_ys),
                    "block_entity_count": be_cnt,
                    "entity_count": ent_cnt,
                    "timestamp": ts,
                    "sector_offset": sector_offset,
                    "sector_count": sector_count,
                    "compressed_bytes": len(compressed),
                }
            )

    populated_chunks.sort()
    chunks_summary.sort(key=lambda c: (c["cx"], c["cz"]))
    global_sy_range = [min(all_sy_min), max(all_sy_max)] if all_sy_min else None
    global_y_range = [global_sy_range[0] * 16, global_sy_range[1] * 16 + 15] if global_sy_range is not None else None
    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    return {
        "path": str(p.resolve()),
        "format": "anvil_mca",
        "file_bytes": total_bytes,
        "region_files": [f.name for f in mca_files],
        "chunk_count": len(chunks_summary),
        "populated_chunks": populated_chunks,
        "chunks": chunks_summary,
        "data_version": global_dv,
        "DataVersion": global_dv,
        "y_section_range": global_sy_range,
        "y_block_range": global_y_range,
        "block_entity_count": total_be,
        "entity_count": total_ent,
        "elapsed_ms": round(elapsed_ms, 3),
    }


def _group_circuit_into_world_chunks(
    circuit: Dict[str, Any],
    origin: Tuple[int, int, int],
) -> Tuple[
    Dict[Tuple[int, int], Dict[Tuple[int, int, int], Dict[str, Any]]],
    Dict[Tuple[int, int], Dict[Tuple[int, int, int], Dict[str, Any]]],
    Dict[Tuple[int, int], set],
    Dict[Tuple[int, int], List[Dict[str, Any]]],
    Tuple[int, int, int, int, int, int],
]:
    """Shift a circuit by `origin=(ox,oy,oz)` and partition blocks/inventories/waterlogged/entities by chunk `(cx, cz)`."""
    if hasattr(circuit, "to_dict") and callable(circuit.to_dict):
        circuit = circuit.to_dict()
    ox, oy, oz = int(origin[0]), int(origin[1]), int(origin[2])

    blocks_by_chunk: Dict[Tuple[int, int], Dict[Tuple[int, int, int], Dict[str, Any]]] = {}
    invs_by_chunk: Dict[Tuple[int, int], Dict[Tuple[int, int, int], Dict[str, Any]]] = {}
    wl_by_chunk: Dict[Tuple[int, int], set] = {}
    ents_by_chunk: Dict[Tuple[int, int], List[Dict[str, Any]]] = {}

    world_coords: List[Tuple[int, int, int]] = []
    for b in circuit.get("blocks") or []:
        bp = b.get("pos") if isinstance(b, dict) else None
        if not bp or len(bp) < 3:
            continue
        wx, wy, wz = int(bp[0]) + ox, int(bp[1]) + oy, int(bp[2]) + oz
        ck = (wx >> 4, wz >> 4)
        blocks_by_chunk.setdefault(ck, {})[(wx, wy, wz)] = b
        world_coords.append((wx, wy, wz))
        if b.get("waterlogged") is True or (
            isinstance(b.get("props"), dict) and str(b["props"].get("waterlogged", "")).lower() == "true"
        ):
            wl_by_chunk.setdefault(ck, set()).add((wx, wy, wz))

    for wp in circuit.get("waterlogged") or []:
        if wp and len(wp) >= 3:
            wx, wy, wz = int(wp[0]) + ox, int(wp[1]) + oy, int(wp[2]) + oz
            wl_by_chunk.setdefault((wx >> 4, wz >> 4), set()).add((wx, wy, wz))

    for inv in circuit.get("inventories") or []:
        ip = inv.get("pos") if isinstance(inv, dict) else None
        if ip and len(ip) >= 3:
            wx, wy, wz = int(ip[0]) + ox, int(ip[1]) + oy, int(ip[2]) + oz
            invs_by_chunk.setdefault((wx >> 4, wz >> 4), {})[(wx, wy, wz)] = inv

    for ent in _nest_linked_riders(circuit.get("entities")):
        ep = ent.get("pos") or [0.5, 0.0, 0.5]
        wx = math.floor(float(ep[0]) + ox)
        wy = math.floor(float(ep[1]) + oy)
        wz = math.floor(float(ep[2]) + oz)
        ck = (wx >> 4, wz >> 4)
        ents_by_chunk.setdefault(ck, []).append(ent)
        world_coords.append((wx, wy, wz))

    if world_coords:
        min_x = min(p[0] for p in world_coords)
        min_y = min(p[1] for p in world_coords)
        min_z = min(p[2] for p in world_coords)
        max_x = max(p[0] for p in world_coords)
        max_y = max(p[1] for p in world_coords)
        max_z = max(p[2] for p in world_coords)
    else:
        min_x = max_x = ox
        min_y = max_y = oy
        min_z = max_z = oz

    return blocks_by_chunk, invs_by_chunk, wl_by_chunk, ents_by_chunk, (min_x, min_y, min_z, max_x, max_y, max_z)


def write_region_mca(
    circuit: Dict[str, Any],
    path: str | Path,
    origin: Tuple[int, int, int] = (0, 64, 0),
    data_version: int = 4189,
) -> Path:
    """Write an RSEngineMC circuit to a valid Java 1.21.4 Anvil `.mca` region file.

    Encodes `sections[].block_states.{palette,data}` as bit-packed 64-bit long arrays,
    `block_entities`, and `entities`, compressed with `zlib` into 4 KiB-aligned sectors.
    """
    orig = (int(origin[0]), int(origin[1]), int(origin[2]))
    blocks_by_chunk, invs_by_chunk, wl_by_chunk, ents_by_chunk, _bounds = _group_circuit_into_world_chunks(
        circuit, orig
    )
    all_chunks = sorted(
        set(blocks_by_chunk.keys()) | set(invs_by_chunk.keys()) | set(ents_by_chunk.keys())
    )
    if not all_chunks:
        all_chunks = [(orig[0] >> 4, orig[2] >> 4)]

    by_pos = blocks_by_pos(circuit.get("blocks") or [])
    now_ts = int(time.time())
    chunks_by_local: Dict[Tuple[int, int], Tuple[bytes, int]] = {}
    for cx, cz in all_chunks:
        chunk_nbt, _be_cnt = _build_anvil_chunk_nbt(
            cx,
            cz,
            blocks_by_chunk.get((cx, cz), {}),
            invs_by_chunk.get((cx, cz), {}),
            wl_by_chunk.get((cx, cz), set()),
            ents_by_chunk.get((cx, cz), []),
            orig,
            data_version=int(data_version),
            existing_chunk=None,
            by_pos=by_pos,
        )
        raw_nbt = write_nbt_bytes("", chunk_nbt, compress=False)
        chunks_by_local[(cx & 31, cz & 31)] = (raw_nbt, now_ts)

    return _write_mca_raw_chunks(Path(path), chunks_by_local)


def inject_region_mca(
    circuit: Dict[str, Any],
    world_or_region_dir: str | Path,
    origin: Tuple[int, int, int] = (0, 64, 0),
    preserve_existing: bool = True,
    data_version: int = 4189,
) -> Dict[str, Any]:
    """Inject an RSEngineMC circuit into a Minecraft world directory, `region/` directory, or single `.mca` file.

    When `preserve_existing=True` (default), existing unmodified chunks and blocks outside
    the injected circuit footprint are preserved losslessly.
    """
    orig = (int(origin[0]), int(origin[1]), int(origin[2]))
    base_p = Path(world_or_region_dir)
    single_mca: Optional[Path] = None
    if base_p.suffix.lower() == ".mca":
        single_mca = base_p
        region_dir = base_p.parent
    elif (base_p / "region").is_dir() or (base_p / "level.dat").exists():
        region_dir = base_p / "region"
    elif base_p.name.lower() == "region" or (base_p.is_dir() and any(base_p.glob("r.*.*.mca"))):
        region_dir = base_p
    else:
        region_dir = base_p / "region"

    blocks_by_chunk, invs_by_chunk, wl_by_chunk, ents_by_chunk, bounds = _group_circuit_into_world_chunks(
        circuit, orig
    )
    all_chunks = sorted(
        set(blocks_by_chunk.keys()) | set(invs_by_chunk.keys()) | set(ents_by_chunk.keys())
    )
    if not all_chunks:
        all_chunks = [(orig[0] >> 4, orig[2] >> 4)]

    # Group chunks by target `.mca` file
    by_mca_file: Dict[Path, List[Tuple[int, int]]] = {}
    for cx, cz in all_chunks:
        if single_mca is not None:
            target_f = single_mca
        else:
            target_f = region_dir / f"r.{cx >> 5}.{cz >> 5}.mca"
        by_mca_file.setdefault(target_f, []).append((cx, cz))

    by_pos = blocks_by_pos(circuit.get("blocks") or [])
    now_ts = int(time.time())
    written_files: List[str] = []
    written_chunks: List[List[int]] = []
    total_be = 0

    for target_f, chunk_list in sorted(by_mca_file.items()):
        chunks_by_local: Dict[Tuple[int, int], Tuple[bytes, int]] = (
            _read_all_mca_raw_chunks(target_f) if target_f.exists() else {}
        )
        for cx, cz in chunk_list:
            lkey = (cx & 31, cz & 31)
            existing_chunk: Optional[Dict[str, Any]] = None
            if preserve_existing and lkey in chunks_by_local:
                _, existing_chunk = read_nbt_bytes(chunks_by_local[lkey][0], little_endian=False)
            chunk_nbt, be_cnt = _build_anvil_chunk_nbt(
                cx,
                cz,
                blocks_by_chunk.get((cx, cz), {}),
                invs_by_chunk.get((cx, cz), {}),
                wl_by_chunk.get((cx, cz), set()),
                ents_by_chunk.get((cx, cz), []),
                orig,
                data_version=int(data_version),
                existing_chunk=existing_chunk,
                by_pos=by_pos,
            )
            total_be += be_cnt
            raw_nbt = write_nbt_bytes("", chunk_nbt, compress=False)
            chunks_by_local[lkey] = (raw_nbt, now_ts)
            written_chunks.append([cx, cz])

        _write_mca_raw_chunks(target_f, chunks_by_local)
        written_files.append(str(target_f.resolve()))

    total_blocks = sum(len(v) for v in blocks_by_chunk.values())
    total_ents = sum(len(v) for v in ents_by_chunk.values())
    return {
        "region_dir": str(region_dir.resolve()),
        "files_written": written_files,
        "chunks_written": sorted(written_chunks),
        "bounds": {"min": [bounds[0], bounds[1], bounds[2]], "max": [bounds[3], bounds[4], bounds[5]]},
        "origin": [orig[0], orig[1], orig[2]],
        "block_count": total_blocks,
        "block_entity_count": total_be,
        "entity_count": total_ents,
        "preserve_existing": bool(preserve_existing),
        "data_version": int(data_version),
    }


def load_mcfunction(path: str | Path) -> Dict[str, Any]:
    """Load a `.mcfunction` file into an RSEngineMC circuit dictionary."""
    p = Path(path)
    return parse_mcfunction(p.read_text(encoding="utf-8"), name=p.stem)


def _looks_like_mcfunction(raw: bytes) -> bool:
    if not raw or raw[:2] == b"\x1f\x8b":
        return False
    try:
        head = raw[:4096].decode("utf-8")
    except UnicodeDecodeError:
        return False
    for line in head.splitlines():
        s = line.strip()
        if not s or s.startswith("#"):
            continue
        if s.startswith("/"):
            s = s[1:].lstrip()
        verb = s.split(None, 1)[0].lower() if s else ""
        if verb in ("setblock", "fill", "summon", "clone") or s.lower().startswith("data merge block "):
            return True
        if verb == "execute" and " run " in s.lower():
            return True
    return False


def _read_nbt_auto_endian(raw: bytes, prefer_little: bool = False) -> Tuple[str, Dict[str, Any], bool]:
    """Read binary NBT automatically handling big-endian Java and little-endian Bedrock `.mcstructure`."""
    order = (True, False) if prefer_little else (False, True)
    last_err: Optional[Exception] = None
    for is_le in order:
        try:
            rname, root = read_nbt_bytes(raw, little_endian=is_le)
            return rname, root, is_le
        except Exception as exc:
            last_err = exc
    assert last_err is not None
    raise last_err


def inspect_schematic(path: str | Path) -> Dict[str, Any]:
    """Fast header/bounds/palette/TileEntity/Entity summary for `.litematic`, `.schem`, `.schematic`, `.mcstructure`, `.nbt`, `.mcfunction`, or `.json`."""
    p = Path(path)
    if not p.exists():
        raise FileNotFoundError(f"Schematic file not found: {p}")
    raw = p.read_bytes()
    file_bytes = len(raw)
    ext = p.suffix.lower()

    # Helper for unified tile-entity extraction on decoded circuit dicts (.mcfunction, .json)
    def _extract_dict_tile_entities(c_data: Dict[str, Any]) -> Tuple[int, Dict[str, int]]:
        c_blocks = c_data.get("blocks") or []
        pos_map_d: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
        for blk_d in c_blocks:
            if isinstance(blk_d, dict) and blk_d.get("pos") and len(blk_d["pos"]) >= 3:
                pos_map_d[(int(blk_d["pos"][0]), int(blk_d["pos"][1]), int(blk_d["pos"][2]))] = blk_d
        te_counts_d: Dict[str, int] = {}
        collected_d = _collect_block_entities_nbt(c_data, pos_map_d, 0, 0, 0)
        for _rel, te_comp in collected_d:
            raw_tid = te_comp.get("id")
            tid_s = str(raw_tid.value if isinstance(raw_tid, NbtTag) else (raw_tid or "unknown"))
            te_counts_d[tid_s] = te_counts_d.get(tid_s, 0) + 1
        return len(collected_d), dict(sorted(te_counts_d.items(), key=lambda kv: (-kv[1], kv[0])))

    # Anvil `.mca` region file
    if ext == ".mca":
        return inspect_region_mca(p)

    # Minecraft Datapack `.zip`
    if ext == ".zip" or raw[:4] == b"PK\x03\x04":
        data, dp_meta = _load_datapack_with_meta(p, prefer_structure=True)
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
        te_count, te_map = _extract_dict_tile_entities(data)
        raw_dp_off = data.get("we_offset")
        dp_we_off = (
            [int(raw_dp_off[0]), int(raw_dp_off[1]), int(raw_dp_off[2])]
            if isinstance(raw_dp_off, (list, tuple)) and len(raw_dp_off) >= 3
            else [0, 0, 0]
        )
        return {
            "path": str(p.resolve()),
            "file_bytes": file_bytes,
            "format": "datapack",
            "name": str(data.get("name") or p.stem),
            "pack_format": dp_meta["pack_format"],
            "description": dp_meta["description"],
            "namespaces": dp_meta["namespaces"],
            "structures": dp_meta["structures"],
            "functions": dp_meta["functions"],
            "tags": dp_meta["tags"],
            "files": dp_meta["files"],
            "source": dp_meta["source"],
            "size": size,
            "bounds": {"min": min_b, "max": max_b},
            "volume": size[0] * size[1] * size[2],
            "block_count": len(blocks),
            "palette_size": len(palette_counts),
            "palette": dict(sorted(palette_counts.items(), key=lambda kv: (-kv[1], kv[0]))[:64]),
            "tile_entity_count": te_count,
            "tile_entities": te_map,
            "entity_count": len(data.get("entities") or []),
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "waterlogged_count": len(data.get("waterlogged") or []),
            "we_offset": dp_we_off,
            "pending_block_ticks": len(data.get("pending_block_ticks") or []),
            "pending_fluid_ticks": len(data.get("pending_fluid_ticks") or []),
            "ports": {
                "inputs": [pt.get("name") for pt in (data.get("inputs") or []) if isinstance(pt, dict)],
                "outputs": [pt.get("name") for pt in (data.get("outputs") or []) if isinstance(pt, dict)],
            },
        }

    # `.mcfunction` command format
    if ext == ".mcfunction" or (ext not in (".json", ".litematic", ".schem", ".schematic", ".mcstructure", ".nbt", ".zip") and _looks_like_mcfunction(raw)):
        data, cmd_stats = _parse_mcfunction_with_stats(raw.decode("utf-8"), name=p.stem)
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
        te_count, te_map = _extract_dict_tile_entities(data)
        raw_mcf_off = data.get("we_offset")
        if isinstance(raw_mcf_off, (list, tuple)) and len(raw_mcf_off) >= 3:
            mcf_we_off = [int(raw_mcf_off[0]), int(raw_mcf_off[1]), int(raw_mcf_off[2])]
        else:
            mo = cmd_stats.get("min_origin")
            mcf_we_off = [int(mo[0]), int(mo[1]), int(mo[2])] if isinstance(mo, list) and len(mo) >= 3 else [0, 0, 0]
        cmd_stats_clean = {k: v for k, v in cmd_stats.items() if k != "min_origin"}
        return {
            "path": str(p.resolve()),
            "file_bytes": file_bytes,
            "format": "mcfunction",
            "name": str(data.get("name") or p.stem),
            "size": size,
            "bounds": {"min": min_b, "max": max_b},
            "volume": size[0] * size[1] * size[2],
            "block_count": len(blocks),
            "palette_size": len(palette_counts),
            "palette": dict(sorted(palette_counts.items(), key=lambda kv: (-kv[1], kv[0]))[:64]),
            "tile_entity_count": te_count,
            "tile_entities": te_map,
            "entity_count": len(data.get("entities") or []),
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "waterlogged_count": len(data.get("waterlogged") or []),
            "we_offset": mcf_we_off,
            "pending_block_ticks": len(data.get("pending_block_ticks") or []),
            "pending_fluid_ticks": len(data.get("pending_fluid_ticks") or []),
            "commands": cmd_stats_clean,
            "ports": {
                "inputs": [pt.get("name") for pt in (data.get("inputs") or []) if isinstance(pt, dict)],
                "outputs": [pt.get("name") for pt in (data.get("outputs") or []) if isinstance(pt, dict)],
            },
        }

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
        te_count, te_map = _extract_dict_tile_entities(data)
        raw_j_off = data.get("we_offset")
        j_we_off = (
            [int(raw_j_off[0]), int(raw_j_off[1]), int(raw_j_off[2])]
            if isinstance(raw_j_off, (list, tuple)) and len(raw_j_off) >= 3
            else [0, 0, 0]
        )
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
            "tile_entity_count": te_count,
            "tile_entities": te_map,
            "entity_count": len(data.get("entities") or []),
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "waterlogged_count": len(data.get("waterlogged") or []),
            "we_offset": j_we_off,
            "pending_block_ticks": len(data.get("pending_block_ticks") or []),
            "pending_fluid_ticks": len(data.get("pending_fluid_ticks") or []),
            "ports": {
                "inputs": [pt.get("name") for pt in (data.get("inputs") or []) if isinstance(pt, dict)],
                "outputs": [pt.get("name") for pt in (data.get("outputs") or []) if isinstance(pt, dict)],
            },
        }

    # Binary NBT formats (.mcstructure little-endian OR .litematic/.schem/.schematic/.nbt big-endian)
    _, root, _is_le = _read_nbt_auto_endian(raw, prefer_little=(ext == ".mcstructure"))

    # 0. Bedrock Structure (.mcstructure)
    if "structure" in root and isinstance(root["structure"], dict):
        sz_raw = root.get("size") or [0, 0, 0]
        sx, sy, sz = (int(sz_raw[0]), int(sz_raw[1]), int(sz_raw[2])) if len(sz_raw) >= 3 else (0, 0, 0)
        st_obj = root["structure"]
        b_indices = st_obj.get("block_indices") or []
        l0 = b_indices[0] if len(b_indices) >= 1 and isinstance(b_indices[0], list) else []
        l1 = b_indices[1] if len(b_indices) >= 2 and isinstance(b_indices[1], list) else []
        pal_def = (st_obj.get("palette") or {}).get("default") if isinstance(st_obj.get("palette"), dict) else {}
        pal_def = pal_def if isinstance(pal_def, dict) else {}
        b_pal = pal_def.get("block_palette") or []
        pal_names = [str(pe.get("name", "minecraft:air")) for pe in b_pal if isinstance(pe, dict)]
        air_pids = {i for i, nm in enumerate(pal_names) if _strip_ns(nm).lower() in ("air", "structure_void")}
        water_pids = {i for i, nm in enumerate(pal_names) if _strip_ns(nm).lower() in ("water", "flowing_water")}
        non_air = sum(1 for pid in l0 if int(pid) >= 0 and int(pid) not in air_pids)
        wl_cnt = sum(
            1
            for i_l, pid1 in enumerate(l1)
            if int(pid1) in water_pids and i_l < len(l0) and int(l0[i_l]) >= 0 and int(l0[i_l]) not in air_pids
        )
        pal_clean = sorted({nm for nm in pal_names if _strip_ns(nm).lower() not in ("air", "structure_void")})
        bpd = pal_def.get("block_position_data") if isinstance(pal_def.get("block_position_data"), dict) else {}
        te_counts: Dict[str, int] = {}
        bed_pbt = 0
        for entry in bpd.values():
            if isinstance(entry, dict):
                bed = entry.get("block_entity_data") if isinstance(entry.get("block_entity_data"), dict) else entry
                tid = str(bed.get("id") or "unknown")
                te_counts[tid] = te_counts.get(tid, 0) + 1
                if isinstance(entry.get("tick_queue_data"), list):
                    bed_pbt += len(entry["tick_queue_data"])
        raw_ents = st_obj.get("entities") or []
        ent_counts = {}
        for e in raw_ents:
            if isinstance(e, dict):
                eid = str(e.get("identifier") or e.get("id") or "unknown")
                ent_counts[eid] = ent_counts.get(eid, 0) + 1
        swo_raw = root.get("structure_world_origin")
        bed_we_off = (
            [int(swo_raw[0]), int(swo_raw[1]), int(swo_raw[2])]
            if isinstance(swo_raw, (list, tuple)) and len(swo_raw) >= 3
            else [0, 0, 0]
        )
        return {
            "path": str(p.resolve()),
            "file_bytes": file_bytes,
            "format": "mcstructure",
            "format_version": int(root.get("format_version", 1)),
            "name": p.stem,
            "size": [sx, sy, sz],
            "bounds": {"min": [0, 0, 0], "max": [max(0, sx - 1), max(0, sy - 1), max(0, sz - 1)]},
            "volume": sx * sy * sz,
            "block_count": non_air,
            "waterlogged_count": wl_cnt,
            "palette_size": len(pal_clean),
            "palette": pal_clean[:64],
            "tile_entity_count": len(bpd),
            "tile_entities": dict(sorted(te_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "entity_count": len(raw_ents),
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "we_offset": bed_we_off,
            "pending_block_ticks": bed_pbt,
            "pending_fluid_ticks": 0,
        }

    # 1. Litematica (.litematic)
    if "Regions" in root and isinstance(root["Regions"], dict):
        meta = root.get("Metadata") if isinstance(root.get("Metadata"), dict) else {}
        enc = meta.get("EnclosingSize") if isinstance(meta.get("EnclosingSize"), dict) else {}
        sx, sy, sz = abs(int(enc.get("x", 0))), abs(int(enc.get("y", 0))), abs(int(enc.get("z", 0)))
        palette_names: set = set()
        te_counts = {}
        ent_counts = {}
        te_total = 0
        ent_total = 0
        pending_block_ticks_total = 0
        pending_fluid_ticks_total = 0
        region_summaries: List[Dict[str, Any]] = []
        region_names: List[str] = []
        region_min_origins: List[Tuple[int, int, int]] = []
        for rname, reg in root["Regions"].items():
            if not isinstance(reg, dict):
                continue
            region_names.append(str(rname))
            rpos = reg.get("Position") if isinstance(reg.get("Position"), dict) else {}
            rsize = reg.get("Size") if isinstance(reg.get("Size"), dict) else {}
            rpx, rpy, rpz = int(rpos.get("x", 0)), int(rpos.get("y", 0)), int(rpos.get("z", 0))
            ssx, ssy, ssz = int(rsize.get("x", 0)), int(rsize.get("y", 0)), int(rsize.get("z", 0))
            rsx, rsy, rsz = abs(ssx), abs(ssy), abs(ssz)
            rox = rpx + (ssx + 1 if ssx < 0 else 0)
            roy = rpy + (ssy + 1 if ssy < 0 else 0)
            roz = rpz + (ssz + 1 if ssz < 0 else 0)
            region_min_origins.append((rox, roy, roz))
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
            pbt = len(reg.get("PendingBlockTicks") or [])
            pft = len(reg.get("PendingFluidTicks") or [])
            pending_block_ticks_total += pbt
            pending_fluid_ticks_total += pft
            region_summaries.append(
                {
                    "name": str(rname),
                    "position": [rpx, rpy, rpz],
                    "size": [rsx, rsy, rsz],
                    "palette_size": len(rpal),
                    "tile_entities": len(rtes),
                    "entities": len(rents),
                    "pending_block_ticks": pbt,
                    "pending_fluid_ticks": pft,
                }
            )
            if sx == 0 and sy == 0 and sz == 0:
                sx, sy, sz = rsx, rsy, rsz
        lite_we_off = (
            [
                min(r[0] for r in region_min_origins),
                min(r[1] for r in region_min_origins),
                min(r[2] for r in region_min_origins),
            ]
            if region_min_origins
            else [0, 0, 0]
        )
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
            "region_names": region_names,
            "regions": region_summaries,
            "we_offset": lite_we_off,
            "pending_block_ticks": pending_block_ticks_total,
            "pending_fluid_ticks": pending_fluid_ticks_total,
            "palette_size": len(palette_names),
            "palette": sorted(palette_names)[:64],
            "tile_entity_count": te_total,
            "tile_entities": dict(sorted(te_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "entity_count": ent_total,
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
        }

    # 2. Legacy MCEdit Schematic (.schematic)
    if _is_legacy_schematic_root(root):
        width = int(root.get("Width", 0))
        height = int(root.get("Height", 0))
        length = int(root.get("Length", 0))
        raw_blocks = bytes(root.get("Blocks") or b"")
        raw_data = bytes(root.get("Data") or b"")
        raw_add = bytes(root["AddBlocks"]) if isinstance(root.get("AddBlocks"), (bytes, bytearray)) else None
        total_vol = width * height * length
        pal_set: set = set()
        non_air = 0
        for idx_b in range(min(total_vol, len(raw_blocks))):
            bid = raw_blocks[idx_b]
            if raw_add is not None and (idx_b >> 1) < len(raw_add):
                b_add = raw_add[idx_b >> 1]
                nibble = (b_add & 0x0F) if (idx_b & 1) == 0 else ((b_add >> 4) & 0x0F)
                bid |= nibble << 8
            if bid != 0:
                non_air += 1
                dat = raw_data[idx_b] if idx_b < len(raw_data) else 0
                conv = _legacy_id_to_block(bid, dat)
                if conv is not None:
                    pal_set.add(str(conv.get("_mc_id") or conv.get("kind") or conv.get("type")))
        raw_tes = root.get("TileEntities") or []
        te_counts = {}
        for te in raw_tes:
            if isinstance(te, dict):
                tid = str(te.get("id") or "unknown")
                te_counts[tid] = te_counts.get(tid, 0) + 1
        raw_ents = root.get("Entities") or []
        ent_counts = {}
        for e in raw_ents:
            if isinstance(e, dict):
                eid = str(e.get("id") or "unknown")
                ent_counts[eid] = ent_counts.get(eid, 0) + 1
        out_leg: Dict[str, Any] = {
            "path": str(p.resolve()),
            "file_bytes": file_bytes,
            "format": "legacy_schematic",
            "name": p.stem,
            "materials": str(root.get("Materials") or "Alpha"),
            "has_add_blocks": raw_add is not None,
            "size": [width, height, length],
            "bounds": {"min": [0, 0, 0], "max": [max(0, width - 1), max(0, height - 1), max(0, length - 1)]},
            "volume": total_vol,
            "block_count": non_air,
            "palette_size": len(pal_set),
            "palette": sorted(pal_set)[:64],
            "tile_entity_count": len(raw_tes),
            "tile_entities": dict(sorted(te_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "entity_count": len(raw_ents),
            "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
            "we_offset": [
                int(root.get("WEOffsetX", 0)),
                int(root.get("WEOffsetY", 0)),
                int(root.get("WEOffsetZ", 0)),
            ],
            "pending_block_ticks": len(root.get("TileTicks") or []),
            "pending_fluid_ticks": 0,
        }
        return out_leg

    # 3. Vanilla Structure (.nbt)
    if "palette" in root and "blocks" in root:
        sz_raw = root.get("size") or [0, 0, 0]
        sx, sy, sz = (int(sz_raw[0]), int(sz_raw[1]), int(sz_raw[2])) if len(sz_raw) >= 3 else (0, 0, 0)
        pal_raw = root.get("palette") or []
        pal_names_n: List[str] = []
        for pe in pal_raw:
            if isinstance(pe, dict) and pe.get("Name"):
                pal_names_n.append(str(pe["Name"]))
        raw_blocks = root.get("blocks") or []
        pal_counts: Dict[str, int] = {}
        te_counts = {}
        te_total = 0
        for b in raw_blocks:
            if not isinstance(b, dict):
                continue
            st = int(b.get("state", 0))
            if 0 <= st < len(pal_names_n):
                bn = pal_names_n[st]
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
        nbt_off_raw = root.get("Offset")
        nbt_we_off = (
            [int(nbt_off_raw[0]), int(nbt_off_raw[1]), int(nbt_off_raw[2])]
            if isinstance(nbt_off_raw, (list, tuple)) and len(nbt_off_raw) >= 3
            else [0, 0, 0]
        )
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
            "we_offset": nbt_we_off,
            "pending_block_ticks": 0,
            "pending_fluid_ticks": 0,
        }

    # 4. Sponge Schematic v2 / v3 (.schem)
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
        raw_bt = bsec.get("BlockTicks", sroot.get("BlockTicks", [])) or []
        raw_ft = bsec.get("FluidTicks", sroot.get("FluidTicks", [])) or []
    else:
        pal_dict = sroot.get("Palette", {})
        block_data = bytes(sroot.get("BlockData", b""))
        raw_bes = sroot.get("BlockEntities", sroot.get("TileEntities", []))
        raw_bt = sroot.get("BlockTicks", []) or []
        raw_ft = sroot.get("FluidTicks", []) or []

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
    raw_off = sroot.get("Offset")
    schem_we_off = (
        [int(raw_off[0]), int(raw_off[1]), int(raw_off[2])]
        if isinstance(raw_off, (list, tuple)) and len(raw_off) >= 3
        else [0, 0, 0]
    )
    # Parse Sponge v3 Biomes.{Palette,Data} or v2 BiomePalette summary
    biome_pal_names: List[str] = []
    if isinstance(sroot.get("Biomes"), dict) and isinstance(sroot["Biomes"].get("Palette"), dict):
        biome_pal_names = sorted(str(k) for k in sroot["Biomes"]["Palette"].keys())
    elif isinstance(sroot.get("BiomePalette"), dict):
        biome_pal_names = sorted(str(k) for k in sroot["BiomePalette"].keys())

    out_schem: Dict[str, Any] = {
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
        "has_biomes": bool(biome_pal_names),
        "biome_palette_size": len(biome_pal_names),
        "biome_palette": biome_pal_names[:64],
        "tile_entity_count": len(raw_bes or []),
        "tile_entities": dict(sorted(te_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
        "entity_count": len(raw_ents),
        "entities": dict(sorted(ent_counts.items(), key=lambda kv: (-kv[1], kv[0]))),
        "we_offset": schem_we_off,
        "pending_block_ticks": len(raw_bt),
        "pending_fluid_ticks": len(raw_ft),
    }
    return out_schem


def load_any_schematic(path: str | Path) -> Dict[str, Any]:
    """Auto-detect and load `.litematic`, `.schem`, `.schematic` (legacy 1.12), `.mcstructure` (Bedrock), `.nbt`, `.mcfunction`, `.zip` (datapack), or `.json` circuit files."""
    p = Path(path)
    ext = p.suffix.lower()
    if ext == ".zip":
        return load_datapack(p)
    if ext == ".litematic":
        return load_litematic(p)
    if ext == ".mcstructure":
        return load_mcstructure(p)
    if ext in (".schem", ".schematic"):
        _, root = read_nbt_bytes(p.read_bytes())
        if _is_legacy_schematic_root(root):
            return _parse_legacy_schematic_root(root, name=p.stem)
        return load_schem(p)
    if ext == ".nbt":
        return load_structure_nbt(p)
    if ext == ".mcfunction":
        return load_mcfunction(p)
    if ext == ".json":
        return json.loads(p.read_text(encoding="utf-8"))
    # Fallback sniff: ZIP datapack vs JSON vs .mcfunction vs big-endian NBT vs little-endian Bedrock NBT
    raw = p.read_bytes()
    if raw[:4] == b"PK\x03\x04":
        return load_datapack(p)
    if raw.lstrip().startswith(b"{"):
        return json.loads(raw.decode("utf-8"))
    if _looks_like_mcfunction(raw):
        return parse_mcfunction(raw.decode("utf-8"), name=p.stem)
    _, root, _is_le = _read_nbt_auto_endian(raw, prefer_little=False)
    if "structure" in root and isinstance(root["structure"], dict):
        return load_mcstructure(p)
    if "Regions" in root:
        return load_litematic(p)
    if _is_legacy_schematic_root(root):
        return _parse_legacy_schematic_root(root, name=p.stem)
    if "palette" in root and "blocks" in root:
        return load_structure_nbt(p)
    return load_schem(p)
