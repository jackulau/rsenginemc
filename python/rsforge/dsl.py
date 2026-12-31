"""Fluent 3D Redstone Circuit Builder DSL for AI agents and engineers."""

from __future__ import annotations
import copy
import re
from typing import Dict, List, Optional, Sequence, Set, Tuple, Any

Pos = Tuple[int, int, int]

VALID_DIRS_6 = ("north", "south", "east", "west", "up", "down")
VALID_DIRS_4 = ("north", "south", "east", "west")
VALID_HOPPER_DIRS = ("down", "north", "south", "east", "west")
_ROT_CW = {
    "north": "east",
    "east": "south",
    "south": "west",
    "west": "north",
    "up": "up",
    "down": "down",
}
_BLOCK_ID_RE = re.compile(r"^[a-z0-9_]+(?::[a-z0-9_]+)?$")


def _validate_dir(value: str, allowed: Tuple[str, ...], field: str = "facing") -> str:
    d = str(value).strip().lower()
    if d not in allowed:
        raise ValueError(f"Invalid {field} '{value}'. Expected one of: {', '.join(allowed)}.")
    return d


def _validate_block_type(mc_type: str) -> str:
    s = str(mc_type or "").strip().lower()
    if s.startswith("minecraft:"):
        s = s.split(":", 1)[1]
    if not s or not _BLOCK_ID_RE.match(s):
        raise ValueError(f"Invalid block type '{mc_type}'. Expected a valid snake_case Minecraft block id.")
    return s


def _parse_locked_slots_mask(locked_slots: Any) -> int:
    if locked_slots is None or isinstance(locked_slots, bool):
        return 0
    if isinstance(locked_slots, int):
        return int(locked_slots)
    if isinstance(locked_slots, (list, tuple, set, frozenset)):
        mask = 0
        for s in locked_slots:
            idx = int(s)
            if 0 <= idx < 9:
                mask |= 1 << idx
        return mask
    return int(locked_slots)


def _normalize_mirror_axes(mirror: Optional[str]) -> Set[str]:
    if mirror is None:
        return set()
    s = str(mirror).strip().lower()
    if not s or s == "none":
        return set()
    axes: Set[str] = set()
    for ch in s:
        if ch in ("x", "y", "z"):
            axes.add(ch)
        elif ch not in ("_", ",", " ", "-"):
            raise ValueError(f"Invalid mirror axis '{mirror}'. Expected None or a combination of 'x', 'y', 'z'.")
    return axes


def _xform_dir(d: str, turns: int, mirror_axes: Set[str]) -> str:
    s = str(d).strip().lower()
    if s not in _ROT_CW:
        return d
    for _ in range(turns):
        s = _ROT_CW[s]
    if "x" in mirror_axes:
        if s == "east":
            s = "west"
        elif s == "west":
            s = "east"
    if "z" in mirror_axes:
        if s == "north":
            s = "south"
        elif s == "south":
            s = "north"
    if "y" in mirror_axes:
        if s == "up":
            s = "down"
        elif s == "down":
            s = "up"
    return s


def _xform_axis_or_rail(ax: str, turns: int, mirror_axes: Set[str]) -> str:
    s = str(ax).strip().lower()
    if s in ("x", "y", "z"):
        if turns in (1, 3):
            if s == "x":
                return "z"
            if s == "z":
                return "x"
        return s
    if s in ("east_west", "north_south"):
        if turns in (1, 3):
            return "north_south" if s == "east_west" else "east_west"
        return s
    if s.startswith("ascending_"):
        tail = s[len("ascending_") :]
        return f"ascending_{_xform_dir(tail, turns, mirror_axes)}"
    if "_" in s:
        p1, p2 = s.split("_", 1)
        if p1 in VALID_DIRS_4 and p2 in VALID_DIRS_4:
            t1 = _xform_dir(p1, turns, mirror_axes)
            t2 = _xform_dir(p2, turns, mirror_axes)
            if {t1, t2} == {"north", "south"}:
                return "north_south"
            if {t1, t2} == {"east", "west"}:
                return "east_west"
            ns = t1 if t1 in ("north", "south") else t2
            ew = t1 if t1 in ("east", "west") else t2
            return f"{ns}_{ew}"
    return ax


def _xform_block_pos(pos: Sequence[int], turns: int, mirror_axes: Set[str], translate: Tuple[int, int, int]) -> List[int]:
    x, y, z = int(pos[0]), int(pos[1]), int(pos[2])
    for _ in range(turns):
        x, z = -z, x
    if "x" in mirror_axes:
        x = -x
    if "y" in mirror_axes:
        y = -y
    if "z" in mirror_axes:
        z = -z
    return [x + translate[0], y + translate[1], z + translate[2]]


def _xform_entity_pos(pos: Sequence[float], turns: int, mirror_axes: Set[str], translate: Tuple[int, int, int]) -> List[float]:
    ex, ey, ez = float(pos[0]), float(pos[1]), float(pos[2])
    for _ in range(turns):
        ex, ez = 1.0 - ez, ex
    if "x" in mirror_axes:
        ex = 1.0 - ex
    if "y" in mirror_axes:
        ey = 1.0 - ey
    if "z" in mirror_axes:
        ez = 1.0 - ez
    return [round(ex + translate[0], 6), round(ey + translate[1], 6), round(ez + translate[2], 6)]


def _xform_entity_vel(vel: Sequence[float], turns: int, mirror_axes: Set[str]) -> List[float]:
    vx, vy, vz = float(vel[0]), float(vel[1]), float(vel[2])
    for _ in range(turns):
        vx, vz = -vz, vx
    if "x" in mirror_axes:
        vx = -vx
    if "y" in mirror_axes:
        vy = -vy
    if "z" in mirror_axes:
        vz = -vz
    return [round(vx, 6), round(vy, 6), round(vz, 6)]


def _xform_block_dict(blk: Dict[str, Any], turns: int, mirror_axes: Set[str]) -> Dict[str, Any]:
    nb = copy.deepcopy(blk)
    if "facing" in nb and isinstance(nb["facing"], str):
        nb["facing"] = _xform_dir(nb["facing"], turns, mirror_axes)
    if "attached" in nb and isinstance(nb["attached"], str):
        nb["attached"] = _xform_dir(nb["attached"], turns, mirror_axes)
    if "axis" in nb and isinstance(nb["axis"], str):
        nb["axis"] = _xform_axis_or_rail(nb["axis"], turns, mirror_axes)

    props = nb.get("props")
    if isinstance(props, dict):
        new_props: Dict[str, Any] = {}
        horiz_parity_flip = ("x" in mirror_axes) ^ ("z" in mirror_axes)
        for k, v in props.items():
            ks = str(k)
            if ks in VALID_DIRS_6:
                new_props[_xform_dir(ks, turns, mirror_axes)] = v
            elif ks == "facing" and isinstance(v, str):
                new_props["facing"] = _xform_dir(v, turns, mirror_axes)
            elif ks == "axis" and isinstance(v, str):
                new_props["axis"] = _xform_axis_or_rail(v, turns, mirror_axes)
            elif ks == "shape" and isinstance(v, str):
                new_props["shape"] = _xform_axis_or_rail(v, turns, mirror_axes)
            elif ks == "orientation" and isinstance(v, str) and "_" in v:
                d1, d2 = v.split("_", 1)
                new_props["orientation"] = f"{_xform_dir(d1, turns, mirror_axes)}_{_xform_dir(d2, turns, mirror_axes)}"
            elif ks == "hinge" and horiz_parity_flip and v in ("left", "right"):
                new_props["hinge"] = "right" if v == "left" else "left"
            elif ks == "type" and horiz_parity_flip and v in ("left", "right"):
                new_props["type"] = "right" if v == "left" else "left"
            elif ks == "type" and "y" in mirror_axes and v in ("top", "bottom"):
                new_props["type"] = "bottom" if v == "top" else "top"
            elif ks == "half" and "y" in mirror_axes:
                swap_half = {"top": "bottom", "bottom": "top", "upper": "lower", "lower": "upper"}
                new_props["half"] = swap_half.get(str(v), v)
            elif ks == "face" and "y" in mirror_axes:
                swap_face = {"floor": "ceiling", "ceiling": "floor"}
                new_props["face"] = swap_face.get(str(v), v)
            else:
                new_props[ks] = v
        nb["props"] = new_props
    return nb


def transform_circuit_dict(
    circuit: Dict[str, Any],
    rotate_y: int = 0,
    mirror: Optional[str] = None,
    translate: Tuple[int, int, int] = (0, 0, 0),
    crop_bounds: Optional[Any] = None,
) -> Dict[str, Any]:
    """Apply exact 3D geometric transforms (rotate_y, mirror, translate, crop_bounds) to a circuit dict."""
    deg = int(rotate_y)
    if deg % 90 != 0:
        raise ValueError(f"Invalid rotate_y={rotate_y}: must be a multiple of 90 degrees (0, 90, 180, 270).")
    turns = (deg // 90) % 4
    mirror_axes = _normalize_mirror_axes(mirror)
    tx, ty, tz = int(translate[0]), int(translate[1]), int(translate[2])
    t_vec = (tx, ty, tz)

    cmin: Optional[Tuple[int, int, int]] = None
    cmax: Optional[Tuple[int, int, int]] = None
    if crop_bounds is not None:
        if isinstance(crop_bounds, dict) and "min" in crop_bounds and "max" in crop_bounds:
            p0, p1 = crop_bounds["min"], crop_bounds["max"]
        else:
            p0, p1 = crop_bounds[0], crop_bounds[1]
        cmin = (min(int(p0[0]), int(p1[0])), min(int(p0[1]), int(p1[1])), min(int(p0[2]), int(p1[2])))
        cmax = (max(int(p0[0]), int(p1[0])), max(int(p0[1]), int(p1[1])), max(int(p0[2]), int(p1[2])))

    def _in_crop_block(pos: Sequence[int]) -> bool:
        if cmin is None or cmax is None:
            return True
        return cmin[0] <= pos[0] <= cmax[0] and cmin[1] <= pos[1] <= cmax[1] and cmin[2] <= pos[2] <= cmax[2]

    def _in_crop_entity(pos: Sequence[float]) -> bool:
        if cmin is None or cmax is None:
            return True
        return (
            cmin[0] <= pos[0] <= cmax[0] + 1.0
            and cmin[1] <= pos[1] <= cmax[1] + 1.0
            and cmin[2] <= pos[2] <= cmax[2] + 1.0
        )

    out = copy.deepcopy(circuit)

    # Blocks
    new_blocks: List[Dict[str, Any]] = []
    for b in circuit.get("blocks") or []:
        pos = b.get("pos")
        if not pos or len(pos) < 3:
            continue
        npos = _xform_block_pos(pos, turns, mirror_axes, t_vec)
        if not _in_crop_block(npos):
            continue
        nb = _xform_block_dict(b, turns, mirror_axes)
        nb["pos"] = npos
        new_blocks.append(nb)
    new_blocks.sort(key=lambda item: (item["pos"][0], item["pos"][1], item["pos"][2]))
    out["blocks"] = new_blocks

    # Ports
    for port_key in ("inputs", "outputs"):
        new_ports: List[Dict[str, Any]] = []
        for p in circuit.get(port_key) or []:
            np = copy.deepcopy(p)
            pos = p.get("pos")
            if pos and len(pos) >= 3:
                npos = _xform_block_pos(pos, turns, mirror_axes, t_vec)
                if not _in_crop_block(npos):
                    continue
                np["pos"] = npos
            new_ports.append(np)
        out[port_key] = new_ports

    # Inventories
    if "inventories" in circuit:
        new_invs: List[Dict[str, Any]] = []
        for inv in circuit.get("inventories") or []:
            ninv = copy.deepcopy(inv)
            pos = inv.get("pos")
            if pos and len(pos) >= 3:
                npos = _xform_block_pos(pos, turns, mirror_axes, t_vec)
                if not _in_crop_block(npos):
                    continue
                ninv["pos"] = npos
            new_invs.append(ninv)
        if new_invs:
            out["inventories"] = new_invs
        else:
            out.pop("inventories", None)

    # Waterlogged coordinates
    if "waterlogged" in circuit:
        new_wl: List[List[int]] = []
        seen_wl: Set[Pos] = set()
        for wp in circuit.get("waterlogged") or []:
            if wp and len(wp) >= 3:
                npos = _xform_block_pos(wp, turns, mirror_axes, t_vec)
                if not _in_crop_block(npos):
                    continue
                pt = (npos[0], npos[1], npos[2])
                if pt not in seen_wl:
                    seen_wl.add(pt)
                    new_wl.append(npos)
        new_wl.sort()
        if new_wl:
            out["waterlogged"] = new_wl
        else:
            out.pop("waterlogged", None)

    # Entities
    if "entities" in circuit:
        new_ents: List[Dict[str, Any]] = []
        for ent in circuit.get("entities") or []:
            if not isinstance(ent, dict):
                continue
            ne = copy.deepcopy(ent)
            if isinstance(ent.get("pos"), (list, tuple)) and len(ent["pos"]) >= 3:
                npos_e = _xform_entity_pos(ent["pos"], turns, mirror_axes, t_vec)
                if not _in_crop_entity(npos_e):
                    continue
                ne["pos"] = npos_e
            if isinstance(ent.get("vel"), (list, tuple)) and len(ent["vel"]) >= 3:
                ne["vel"] = _xform_entity_vel(ent["vel"], turns, mirror_axes)
            if isinstance(ent.get("facing"), str):
                ne["facing"] = _xform_dir(ent["facing"], turns, mirror_axes)
            if isinstance(ent.get("axis"), str):
                ne["axis"] = _xform_axis_or_rail(ent["axis"], turns, mirror_axes)
            rot = ent.get("rotation")
            if isinstance(rot, (list, tuple)) and len(rot) >= 2:
                yaw, pitch = float(rot[0]), float(rot[1])
                yaw = (yaw + 90.0 * turns) % 360.0
                if "x" in mirror_axes:
                    yaw = (-yaw) % 360.0
                if "z" in mirror_axes:
                    yaw = (180.0 - yaw) % 360.0
                ne["rotation"] = [round(yaw, 4), round(pitch, 4)]
            new_ents.append(ne)
        if new_ents:
            out["entities"] = new_ents
        else:
            out.pop("entities", None)

    return out


def patch_circuit_blocks(
    circuit: Dict[str, Any],
    edits: Sequence[Dict[str, Any]],
) -> Tuple[Dict[str, Any], Dict[str, List[Dict[str, Any]]]]:
    """Incrementally patch/delete blocks on a circuit dict and return (updated_circuit, diff)."""
    before_b = CircuitBuilder.from_dict(circuit)
    before_map: Dict[Pos, Dict[str, Any]] = {pos: copy.deepcopy(blk) for pos, blk in before_b._blocks.items()}
    before_wl: Set[Pos] = set(before_b._waterlogged)

    after_b = CircuitBuilder.from_dict(circuit)
    after_b.patch_blocks(edits)
    updated = after_b.build()

    after_map: Dict[Pos, Dict[str, Any]] = {pos: copy.deepcopy(blk) for pos, blk in after_b._blocks.items()}
    after_wl: Set[Pos] = set(after_b._waterlogged)

    def _with_wl(pos: Pos, blk: Optional[Dict[str, Any]], wl_set: Set[Pos]) -> Optional[Dict[str, Any]]:
        if blk is None:
            return None
        d = dict(blk)
        if pos in wl_set:
            d["waterlogged"] = True
        return d

    added: List[Dict[str, Any]] = []
    modified: List[Dict[str, Any]] = []
    removed: List[Dict[str, Any]] = []
    for pos in sorted(set(before_map.keys()) | set(after_map.keys())):
        b_sig = _with_wl(pos, before_map.get(pos), before_wl)
        a_sig = _with_wl(pos, after_map.get(pos), after_wl)
        if b_sig is None and a_sig is not None:
            added.append({"pos": [pos[0], pos[1], pos[2]], "block": a_sig})
        elif a_sig is None and b_sig is not None:
            removed.append({"pos": [pos[0], pos[1], pos[2]], "block": b_sig})
        elif b_sig != a_sig and b_sig is not None and a_sig is not None:
            modified.append({"pos": [pos[0], pos[1], pos[2]], "before": b_sig, "after": a_sig})

    return updated, {"added": added, "modified": modified, "removed": removed}


class CircuitBuilder:
    """Ergonomic 3D voxel & physics builder supporting all Minecraft versions & real blocks."""

    def __init__(self, name: str = "circuit", version: str = "java_1_21_4", world_time: int = 6000):
        self.name = name
        self.version = version
        self.world_time = int(world_time)
        self._environment: Optional[Dict[str, Any]] = None
        self._blocks: Dict[Pos, Dict[str, Any]] = {}
        self._entities: List[Dict[str, Any]] = []
        self._inventories: Dict[Pos, Dict[str, Any]] = {}
        self._waterlogged: Set[Pos] = set()
        self._inputs: List[Dict[str, Any]] = []
        self._outputs: List[Dict[str, Any]] = []

    @classmethod
    def from_dict(cls, data: Dict[str, Any]) -> "CircuitBuilder":
        b = cls(
            data.get("name", "circuit"),
            version=data.get("version", "java_1_21_4"),
            world_time=int(data["world_time"]) if data.get("world_time") is not None else 6000,
        )
        if isinstance(data.get("environment"), dict):
            b._environment = dict(data["environment"])
        for entry in data.get("blocks", []):
            pos = (int(entry["pos"][0]), int(entry["pos"][1]), int(entry["pos"][2]))
            blk = {k: copy.deepcopy(v) for k, v in entry.items() if k != "pos"}
            is_wl = bool(blk.pop("waterlogged", False))
            if isinstance(blk.get("props"), dict):
                if str(blk["props"].get("waterlogged", "")).lower() == "true":
                    is_wl = True
            if is_wl:
                b._waterlogged.add(pos)
            b._blocks[pos] = blk
        for inv in data.get("inventories", []):
            pos = (int(inv["pos"][0]), int(inv["pos"][1]), int(inv["pos"][2]))
            b._inventories[pos] = {k: copy.deepcopy(v) for k, v in inv.items() if k != "pos"}
        for wp in data.get("waterlogged", []):
            if wp and len(wp) >= 3:
                b._waterlogged.add((int(wp[0]), int(wp[1]), int(wp[2])))
        b._entities = [copy.deepcopy(e) for e in data.get("entities", [])]
        b._inputs = [copy.deepcopy(p) for p in data.get("inputs", [])]
        b._outputs = [copy.deepcopy(p) for p in data.get("outputs", [])]
        return b

    def set_environment(
        self,
        time_of_day: int = 6000,
        weather: str = "clear",
        dimension: str = "overworld",
        player_pos: Optional[Tuple[float, float, float]] = None,
        slime_chunk: bool = False,
        nether_fortress: bool = False,
        ocean_monument: bool = False,
        light_floor_y: Optional[int] = None,
        random_tick_speed: int = 3,
        minecart_max_speed: Optional[float] = None,
        movable_block_entities: Optional[bool] = None,
    ) -> "CircuitBuilder":
        """Configure world environment (time, weather, dimension, player sphere, biome/monument flags, randomTickSpeed, minecartMaxSpeed, movableBlockEntities)."""
        tod = int(time_of_day) % 24000
        self.world_time = tod
        env: Dict[str, Any] = {
            "time_of_day": tod,
            "weather": str(weather),
            "dimension": str(dimension),
            "slime_chunk": bool(slime_chunk),
            "nether_fortress": bool(nether_fortress),
            "ocean_monument": bool(ocean_monument),
            "random_tick_speed": int(random_tick_speed),
        }
        if player_pos is not None:
            env["player_pos"] = [float(player_pos[0]), float(player_pos[1]), float(player_pos[2])]
        if light_floor_y is not None:
            env["light_floor_y"] = int(light_floor_y)
        if minecart_max_speed is not None:
            env["minecart_max_speed"] = float(minecart_max_speed)
        if movable_block_entities is not None:
            env["movable_block_entities"] = bool(movable_block_entities)
        self._environment = env
        return self

    def block(self, x: int, y: int, z: int, mc_type: str, **props: Any) -> "CircuitBuilder":
        """Place any actual Minecraft block by name (e.g. 'stone', 'cobblestone', 'blue_ice', 'white_wool', 'tnt', 'water', 'sand')."""
        clean_type = _validate_block_type(mc_type)
        blk: Dict[str, Any] = {"type": clean_type}
        blk.update(props)
        return self.set(x, y, z, blk)

    def fill_box(self, p0: Pos, p1: Pos, mc_type: str, **props: Any) -> "CircuitBuilder":
        """Fill an inclusive 3D cuboid from p0=(x0,y0,z0) to p1=(x1,y1,z1) with any Minecraft block."""
        x0, y0, z0 = int(p0[0]), int(p0[1]), int(p0[2])
        x1, y1, z1 = int(p1[0]), int(p1[1]), int(p1[2])
        for x in range(min(x0, x1), max(x0, x1) + 1):
            for y in range(min(y0, y1), max(y0, y1) + 1):
                for z in range(min(z0, z1), max(z0, z1) + 1):
                    self.block(x, y, z, mc_type, **props)
        return self

    def add_entity(self, entity_type: str, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        ent: Dict[str, Any] = {"type": entity_type, "pos": list(pos), "vel": list(vel)}
        ent.update(props)
        self._entities.append(ent)
        return self

    def set(self, x: int, y: int, z: int, block: Dict[str, Any]) -> "CircuitBuilder":
        pos = (int(x), int(y), int(z))
        btype = block.get("type")
        if btype == "air":
            self._blocks.pop(pos, None)
            self._waterlogged.discard(pos)
            self._inventories.pop(pos, None)
        else:
            nb = dict(block)
            if "waterlogged" in nb:
                is_wl = bool(nb.pop("waterlogged"))
                if is_wl:
                    self._waterlogged.add(pos)
                else:
                    self._waterlogged.discard(pos)
            if isinstance(nb.get("props"), dict):
                nb["props"] = dict(nb["props"])
                if str(nb["props"].get("waterlogged", "")).lower() == "true":
                    self._waterlogged.add(pos)
            self._blocks[pos] = nb
        return self

    def air(self, x: int, y: int, z: int) -> "CircuitBuilder":
        pos = (int(x), int(y), int(z))
        self._blocks.pop(pos, None)
        self._waterlogged.discard(pos)
        self._inventories.pop(pos, None)
        return self

    def patch_blocks(self, edits: Sequence[Dict[str, Any]]) -> "CircuitBuilder":
        """Incrementally apply block edits (`{'pos': [x,y,z], 'type': ...}` or `'type': 'air'`/`'delete': True`)."""
        for ed in edits or []:
            if not isinstance(ed, dict) or "pos" not in ed:
                raise ValueError(f"Each edit must be a dict with 'pos': [x, y, z]; got {ed!r}")
            x, y, z = int(ed["pos"][0]), int(ed["pos"][1]), int(ed["pos"][2])
            if ed.get("delete") or ed.get("remove") or ed.get("type") == "air":
                self.air(x, y, z)
            else:
                blk = {k: copy.deepcopy(v) for k, v in ed.items() if k not in ("pos", "delete", "remove")}
                if "type" not in blk:
                    existing = self._blocks.get((x, y, z))
                    if existing is None:
                        raise ValueError(f"Edit at {[x, y, z]} missing required 'type' for new block.")
                    merged = copy.deepcopy(existing)
                    merged.update(blk)
                    blk = merged
                self.set(x, y, z, blk)
        return self

    def _load_transformed(self, transformed: Dict[str, Any]) -> "CircuitBuilder":
        rebuilt = CircuitBuilder.from_dict(transformed)
        self._blocks = rebuilt._blocks
        self._entities = rebuilt._entities
        self._inventories = rebuilt._inventories
        self._waterlogged = rebuilt._waterlogged
        self._inputs = rebuilt._inputs
        self._outputs = rebuilt._outputs
        return self

    def translate(self, dx: int, dy: int, dz: int) -> "CircuitBuilder":
        """Shift all blocks, ports, inventories, waterlogged coords, and entities by (dx, dy, dz)."""
        return self._load_transformed(transform_circuit_dict(self.build(), translate=(int(dx), int(dy), int(dz))))

    def rotate_y(self, degrees: int = 90) -> "CircuitBuilder":
        """Rotate circuit clockwise around +Y by a multiple of 90 degrees (updating coords, facings, axes, ports, inventories & entities)."""
        return self._load_transformed(transform_circuit_dict(self.build(), rotate_y=int(degrees)))

    def mirror(self, axis: str = "x") -> "CircuitBuilder":
        """Mirror circuit across the given axis ('x', 'y', 'z', or combinations like 'xz')."""
        return self._load_transformed(transform_circuit_dict(self.build(), mirror=axis))

    def waterlog(self, x: int, y: int, z: int, waterlogged: bool = True) -> "CircuitBuilder":
        """Mark or unmark a block coordinate (x, y, z) as waterlogged."""
        pos = (int(x), int(y), int(z))
        if waterlogged:
            self._waterlogged.add(pos)
        else:
            self._waterlogged.discard(pos)
        return self

    def _ensure_floor_support(self, x: int, y: int, z: int) -> None:
        below = (int(x), int(y) - 1, int(z))
        if below not in self._blocks:
            self._blocks[below] = {"type": "solid"}

    def floor(self, x0: int, z0: int, x1: int, z1: int, y: int = 0, color: int = 0) -> "CircuitBuilder":
        for x in range(min(x0, x1), max(x0, x1) + 1):
            for z in range(min(z0, z1), max(z0, z1) + 1):
                blk = {"type": "solid"}
                if color:
                    blk["color"] = color
                self._blocks[(x, y, z)] = blk
        return self

    def solid(self, x: int, y: int, z: int, color: int = 0) -> "CircuitBuilder":
        blk: Dict[str, Any] = {"type": "solid"}
        if color:
            blk["color"] = color
        return self.set(x, y, z, blk)

    def glass(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "glass"})

    def top_slab(self, x: int, y: int, z: int, waterlogged: bool = False) -> "CircuitBuilder":
        self.set(x, y, z, {"type": "top_slab"})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def glowstone(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "glowstone"})

    def target(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "target"})

    def redstone_block(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "redstone_block"})

    def obsidian(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "obsidian"})

    def glazed_terracotta(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "glazed_terracotta"})

    def slime_block(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "slime"})

    def slime(
        self,
        x_or_pos: Any,
        y: Optional[int] = None,
        z: Optional[int] = None,
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        """Place a Slime Block via `slime(x, y, z)` OR spawn a Slime mob via `slime((x, y, z))`."""
        if y is None and z is None and isinstance(x_or_pos, (tuple, list)):
            return self.mob("slime", (float(x_or_pos[0]), float(x_or_pos[1]), float(x_or_pos[2])), vel=vel, **props)
        if y is None or z is None:
            raise TypeError("slime() expects either a (x, y, z) pos tuple for a Slime mob or 3 int coords (x, y, z) for a Slime block")
        return self.set(int(x_or_pos), int(y), int(z), {"type": "slime"})

    def honey(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "honey"})

    def dust(self, x: int, y: int, z: int, dot: bool = False, auto_support: bool = True) -> "CircuitBuilder":
        if auto_support:
            self._ensure_floor_support(x, y, z)
        blk: Dict[str, Any] = {"type": "dust"}
        if dot:
            blk["dot"] = True
        return self.set(x, y, z, blk)

    def wire_line(self, p0: Pos, p1: Pos, auto_support: bool = True) -> "CircuitBuilder":
        """Lay an L-shaped Manhattan dust wire from p0 to p1 on the same Y plane (or stepping Y)."""
        x, y, z = p0
        tx, ty, tz = p1
        self.dust(x, y, z, auto_support=auto_support)
        while x != tx:
            x += 1 if tx > x else -1
            self.dust(x, y, z, auto_support=auto_support)
        while z != tz:
            z += 1 if tz > z else -1
            self.dust(x, y, z, auto_support=auto_support)
        while y != ty:
            y += 1 if ty > y else -1
            self.dust(x, y, z, auto_support=auto_support)
        return self

    def torch(self, x: int, y: int, z: int, attached: str = "down", lit: bool = True) -> "CircuitBuilder":
        att = _validate_dir(attached, VALID_DIRS_6, field="attached")
        return self.set(x, y, z, {"type": "torch", "attached": att, "lit": lit})

    def repeater(self, x: int, y: int, z: int, facing: str = "east", delay: int = 1, auto_support: bool = True) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        if auto_support:
            self._ensure_floor_support(x, y, z)
        return self.set(x, y, z, {"type": "repeater", "facing": fac, "delay": int(delay)})

    def comparator(self, x: int, y: int, z: int, facing: str = "east", mode: str = "compare", auto_support: bool = True) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        m = str(mode).strip().lower()
        if m not in ("compare", "subtract"):
            raise ValueError(f"Invalid comparator mode '{mode}'. Expected 'compare' or 'subtract'.")
        if auto_support:
            self._ensure_floor_support(x, y, z)
        return self.set(x, y, z, {"type": "comparator", "facing": fac, "mode": m})

    def observer(self, x: int, y: int, z: int, facing: str = "west", powered: bool = False) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        return self.set(x, y, z, {"type": "observer", "facing": fac, "powered": powered})

    def piston(self, x: int, y: int, z: int, facing: str = "east", sticky: bool = False) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        return self.set(x, y, z, {"type": "sticky_piston" if sticky else "piston", "facing": fac})

    def sticky_piston(self, x: int, y: int, z: int, facing: str = "east") -> "CircuitBuilder":
        return self.piston(x, y, z, facing=facing, sticky=True)

    def lamp(self, x: int, y: int, z: int, lit: bool = False) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "lamp", "lit": lit})

    def copper_bulb(self, x: int, y: int, z: int, lit: bool = False) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "copper_bulb", "lit": lit})

    def note_block(self, x: int, y: int, z: int, note: int = 0) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "note_block", "note": int(note)})

    def trapdoor(
        self,
        x: int,
        y: int,
        z: int,
        open: bool = False,
        waterlogged: bool = False,
        facing: Optional[str] = None,
        half: Optional[str] = None,
        wood: Optional[Any] = None,
        kind: Optional[str] = None,
    ) -> "CircuitBuilder":
        blk: Dict[str, Any] = {"type": "trapdoor", "open": bool(open)}
        props: Dict[str, str] = {}
        if facing is not None:
            props["facing"] = _validate_dir(facing, VALID_DIRS_4, field="facing")
        if half is not None:
            h = str(half).strip().lower()
            if h not in ("top", "bottom"):
                raise ValueError(f"Invalid trapdoor half '{half}'. Expected 'top' or 'bottom'.")
            props["half"] = h
        if props:
            blk["props"] = props
        if kind is not None:
            k = _validate_block_type(str(kind))
            blk["_mc_id"] = k if k.endswith("_trapdoor") else f"{k}_trapdoor"
        elif wood is not None:
            if isinstance(wood, bool):
                blk["_mc_id"] = "oak_trapdoor" if wood else "iron_trapdoor"
            else:
                w = _validate_block_type(str(wood))
                blk["_mc_id"] = w if w.endswith("_trapdoor") else f"{w}_trapdoor"
        self.set(x, y, z, blk)
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def hopper(self, x: int, y: int, z: int, facing: str = "down", items: Any = 0) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_HOPPER_DIRS, field="facing")
        if isinstance(items, (int, float)) and not isinstance(items, bool):
            return self.set(x, y, z, {"type": "hopper", "facing": fac, "items": int(items)})
        slots, total = self._normalize_slots(items, size=5)
        self.set(x, y, z, {"type": "hopper", "facing": fac, "items": total})
        self._inventories[(int(x), int(y), int(z))] = {"size": 5, "locked_slots": 0, "slots": slots}
        return self

    def dropper(self, x: int, y: int, z: int, facing: str = "east", items: Any = 0) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        if isinstance(items, (int, float)) and not isinstance(items, bool):
            return self.set(x, y, z, {"type": "dropper", "facing": fac, "items": int(items)})
        slots, total = self._normalize_slots(items, size=9)
        self.set(x, y, z, {"type": "dropper", "facing": fac, "items": total})
        self._inventories[(int(x), int(y), int(z))] = {"size": 9, "locked_slots": 0, "slots": slots}
        return self

    def barrel(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "up",
        items: Any = None,
        open: bool = False,
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        if items is None or (isinstance(items, (int, float)) and not isinstance(items, bool)):
            total = int(items) if items is not None else 0
            return self.set(
                x,
                y,
                z,
                {
                    "type": "container",
                    "kind": "barrel",
                    "signal": 0,
                    "items": total,
                    "props": {"facing": fac, "open": "true" if open else "false"},
                },
            )
        slots, total = self._normalize_slots(items, size=27)
        self.set(
            x,
            y,
            z,
            {
                "type": "container",
                "kind": "barrel",
                "signal": 0,
                "items": total,
                "props": {"facing": fac, "open": "true" if open else "false"},
            },
        )
        self._inventories[(int(x), int(y), int(z))] = {"size": 27, "locked_slots": 0, "slots": slots}
        return self

    def furnace(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        items: Any = None,
        lit: bool = False,
        kind: str = "furnace",
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        fk = str(kind).strip().lower()
        if fk not in ("furnace", "blast_furnace", "smoker"):
            raise ValueError(f"Invalid furnace kind '{kind}'. Expected 'furnace', 'blast_furnace', or 'smoker'.")
        is_int_items = items is None or (isinstance(items, (int, float)) and not isinstance(items, bool))
        if is_int_items:
            total = int(items) if items is not None else 0
            slots: List[Dict[str, Any]] = []
        else:
            slots, total = self._normalize_slots(items, size=3)
        blk: Dict[str, Any] = {
            "type": "container",
            "kind": "furnace",
            "signal": 0,
            "items": total,
            "props": {"facing": fac, "lit": "true" if lit else "false"},
        }
        if fk != "furnace":
            blk["_mc_id"] = fk
        self.set(x, y, z, blk)
        if not is_int_items:
            self._inventories[(int(x), int(y), int(z))] = {"size": 3, "locked_slots": 0, "slots": slots}
        return self

    def blast_furnace(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        items: Any = None,
        lit: bool = False,
    ) -> "CircuitBuilder":
        return self.furnace(x, y, z, facing=facing, items=items, lit=lit, kind="blast_furnace")

    def smoker(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        items: Any = None,
        lit: bool = False,
    ) -> "CircuitBuilder":
        return self.furnace(x, y, z, facing=facing, items=items, lit=lit, kind="smoker")

    def shulker_box(
        self,
        x: int,
        y: int,
        z: int,
        color: Optional[str] = None,
        facing: str = "up",
        items: Any = None,
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        is_int_items = items is None or (isinstance(items, (int, float)) and not isinstance(items, bool))
        if is_int_items:
            total = int(items) if items is not None else 0
            slots: List[Dict[str, Any]] = []
        else:
            slots, total = self._normalize_slots(items, size=27)
        blk: Dict[str, Any] = {
            "type": "container",
            "kind": "shulker_box",
            "signal": 0,
            "items": total,
            "props": {"facing": fac},
        }
        if color is not None and str(color).strip():
            col = _validate_block_type(str(color))
            if col.endswith("_shulker_box"):
                col = col[: -len("_shulker_box")]
            blk["color"] = col
            blk["_mc_id"] = f"{col}_shulker_box"
        self.set(x, y, z, blk)
        if not is_int_items:
            self._inventories[(int(x), int(y), int(z))] = {
                "size": 27,
                "locked_slots": 0,
                "is_shulker": True,
                "slots": slots,
            }
        return self

    def lectern(
        self,
        x: int,
        y: int,
        z: int,
        signal: int = 0,
        facing: str = "north",
        has_book: Optional[bool] = None,
        powered: bool = False,
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        sig = max(0, min(15, int(signal)))
        book = (sig > 0) if has_book is None else bool(has_book)
        if book and sig == 0:
            sig = 1
        return self.set(
            x,
            y,
            z,
            {
                "type": "container",
                "kind": "lectern",
                "signal": sig,
                "items": 0,
                "props": {
                    "facing": fac,
                    "has_book": "true" if book else "false",
                    "powered": "true" if powered else "false",
                },
            },
        )

    def composter(self, x: int, y: int, z: int, level: int = 0) -> "CircuitBuilder":
        lvl = max(0, min(8, int(level)))
        return self.set(x, y, z, {"type": "container", "kind": "composter", "signal": lvl, "items": 0})

    def cauldron(
        self,
        x: int,
        y: int,
        z: int,
        level: int = 0,
        contents: str = "water",
    ) -> "CircuitBuilder":
        c = str(contents).strip().lower()
        if c == "lava":
            return self.set(
                x,
                y,
                z,
                {"type": "container", "kind": "cauldron", "_mc_id": "lava_cauldron", "signal": 3, "items": 0},
            )
        lvl = max(0, min(3, int(level)))
        if c == "empty" or lvl == 0:
            return self.set(x, y, z, {"type": "container", "kind": "cauldron", "signal": 0, "items": 0})
        if c == "powder_snow":
            return self.set(
                x,
                y,
                z,
                {
                    "type": "container",
                    "kind": "cauldron",
                    "_mc_id": "powder_snow_cauldron",
                    "signal": lvl,
                    "items": 0,
                    "props": {"level": str(lvl)},
                },
            )
        if c == "water":
            return self.set(
                x,
                y,
                z,
                {
                    "type": "container",
                    "kind": "cauldron",
                    "_mc_id": "water_cauldron",
                    "signal": lvl,
                    "items": 0,
                    "props": {"level": str(lvl)},
                },
            )
        raise ValueError(f"Invalid cauldron contents '{contents}'. Expected 'water', 'lava', 'powder_snow', or 'empty'.")

    def stairs(
        self,
        x: int,
        y: int,
        z: int,
        material: str = "oak",
        facing: str = "north",
        half: str = "bottom",
        shape: str = "straight",
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        h = str(half).strip().lower()
        if h not in ("bottom", "top"):
            raise ValueError(f"Invalid stairs half '{half}'. Expected 'bottom' or 'top'.")
        mat = _validate_block_type(material)
        mc_id = mat if mat.endswith("_stairs") else f"{mat}_stairs"
        self.set(x, y, z, {"type": mc_id, "props": {"facing": fac, "half": h, "shape": str(shape)}})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def slab(
        self,
        x: int,
        y: int,
        z: int,
        material: str = "smooth_stone",
        half: str = "bottom",
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        h = str(half).strip().lower()
        if h not in ("bottom", "top", "double"):
            raise ValueError(f"Invalid slab half '{half}'. Expected 'bottom', 'top', or 'double'.")
        mat = _validate_block_type(material)
        mc_id = mat if mat.endswith("_slab") else f"{mat}_slab"
        self.set(x, y, z, {"type": mc_id, "props": {"type": h}})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def wall(
        self,
        x: int,
        y: int,
        z: int,
        material: str = "cobblestone",
        up: bool = True,
        waterlogged: bool = False,
        **sides: str,
    ) -> "CircuitBuilder":
        mat = _validate_block_type(material)
        mc_id = mat if mat.endswith("_wall") else f"{mat}_wall"
        props: Dict[str, str] = {"up": "true" if up else "false"}
        for side_k, side_v in sides.items():
            sk = _validate_dir(side_k, VALID_DIRS_4, field="wall side")
            props[sk] = str(side_v).strip().lower()
        self.set(x, y, z, {"type": mc_id, "props": props})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def fence(
        self,
        x: int,
        y: int,
        z: int,
        material: str = "oak",
        waterlogged: bool = False,
        **sides: Any,
    ) -> "CircuitBuilder":
        mat = _validate_block_type(material)
        mc_id = mat if mat.endswith("_fence") else f"{mat}_fence"
        props: Dict[str, str] = {}
        for side_k, side_v in sides.items():
            sk = _validate_dir(side_k, VALID_DIRS_4, field="fence side")
            props[sk] = "true" if (side_v is True or str(side_v).lower() == "true") else "false"
        blk: Dict[str, Any] = {"type": mc_id}
        if props:
            blk["props"] = props
        self.set(x, y, z, blk)
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def door(
        self,
        x: int,
        y: int,
        z: int,
        material: str = "oak",
        facing: str = "north",
        half: str = "lower",
        open: bool = False,
        hinge: str = "left",
        powered: bool = False,
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        h = str(half).strip().lower()
        if h not in ("lower", "upper"):
            raise ValueError(f"Invalid door half '{half}'. Expected 'lower' or 'upper'.")
        hg = str(hinge).strip().lower()
        if hg not in ("left", "right"):
            raise ValueError(f"Invalid door hinge '{hinge}'. Expected 'left' or 'right'.")
        mat = _validate_block_type(material)
        mc_id = mat if mat.endswith("_door") else f"{mat}_door"
        btype = "iron_door" if mc_id == "iron_door" else "oak_door"
        return self.set(
            x,
            y,
            z,
            {
                "type": btype,
                "_mc_id": mc_id,
                "open": bool(open),
                "props": {
                    "facing": fac,
                    "half": h,
                    "hinge": hg,
                    "powered": "true" if powered else "false",
                },
            },
        )

    def fence_gate(
        self,
        x: int,
        y: int,
        z: int,
        material: str = "oak",
        facing: str = "north",
        open: bool = False,
        in_wall: bool = False,
        powered: bool = False,
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        mat = _validate_block_type(material)
        mc_id = mat if mat.endswith("_fence_gate") else f"{mat}_fence_gate"
        return self.set(
            x,
            y,
            z,
            {
                "type": "oak_fence_gate",
                "_mc_id": mc_id,
                "open": bool(open),
                "props": {
                    "facing": fac,
                    "in_wall": "true" if in_wall else "false",
                    "powered": "true" if powered else "false",
                },
            },
        )

    def scaffolding(
        self,
        x: int,
        y: int,
        z: int,
        distance: int = 0,
        bottom: bool = False,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        dist = max(0, min(7, int(distance)))
        self.set(
            x,
            y,
            z,
            {
                "type": "scaffolding",
                "props": {"distance": str(dist), "bottom": "true" if bottom else "false"},
            },
        )
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def item_frame(
        self,
        x_or_pos: Any,
        y: Optional[float] = None,
        z: Optional[float] = None,
        facing: str = "north",
        item: str = "arrow",
        rotation: int = 0,
        glow: bool = False,
        has_item: bool = True,
    ) -> "CircuitBuilder":
        """Add an Item Frame or Glow Item Frame entity via `item_frame((x,y,z), ...)` or `item_frame(x, y, z, ...)`."""
        if isinstance(x_or_pos, (tuple, list)):
            pos = (float(x_or_pos[0]), float(x_or_pos[1]), float(x_or_pos[2]))
        elif y is not None and z is not None:
            fx = float(x_or_pos) + 0.5 if isinstance(x_or_pos, int) else float(x_or_pos)
            fy = float(y) + 0.5 if isinstance(y, int) else float(y)
            fz = float(z) + 0.5 if isinstance(z, int) else float(z)
            pos = (fx, fy, fz)
        else:
            raise TypeError("item_frame() expects either a (x, y, z) pos tuple or 3 coords (x, y, z).")
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        etype = "glow_item_frame" if glow else "item_frame"
        props: Dict[str, Any] = {
            "facing": fac,
            "has_item": bool(has_item),
            "rotation": int(rotation) % 8,
        }
        if has_item:
            props["item"] = str(item)
        return self.add_entity(etype, pos, **props)

    def end_rod(self, x: int, y: int, z: int, facing: str = "up") -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        return self.set(x, y, z, {"type": "end_rod", "props": {"facing": fac}})

    def lightning_rod(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "up",
        powered: bool = False,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        self.set(
            x,
            y,
            z,
            {"type": "lightning_rod", "props": {"facing": fac, "powered": "true" if powered else "false"}},
        )
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def container(
        self,
        x: int,
        y: int,
        z: int,
        kind: str = "lectern",
        signal: int = 0,
        items: int = 0,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        self.set(x, y, z, {"type": "container", "kind": kind, "signal": int(signal), "items": int(items)})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def chest(
        self,
        x_or_pos: Any,
        y: Optional[int] = None,
        z: Optional[int] = None,
        items: Optional[Any] = None,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place a 27-slot Chest via `chest(x, y, z, ...)` or `chest((x, y, z), ...)`."""
        if isinstance(x_or_pos, (tuple, list)):
            x, iy, iz = int(x_or_pos[0]), int(x_or_pos[1]), int(x_or_pos[2])
            if y is not None and items is None:
                items = y
        elif y is not None and z is not None:
            x, iy, iz = int(x_or_pos), int(y), int(z)
        else:
            raise TypeError("chest() expects either (x, y, z) ints or a (x, y, z) pos tuple")
        slots, total = self._normalize_slots(items, size=27)
        self.container(x, iy, iz, kind="chest", signal=0, items=total, waterlogged=waterlogged)
        if items is not None:
            self._inventories[(x, iy, iz)] = {"size": 27, "locked_slots": 0, "slots": slots}
        return self

    def rail(
        self,
        x: int,
        y: int,
        z: int,
        kind: str = "powered",
        axis: str = "east_west",
        auto_support: bool = True,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        if auto_support:
            self._ensure_floor_support(x, y, z)
        self.set(x, y, z, {"type": "rail", "kind": kind, "axis": axis})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def lever(self, x: int, y: int, z: int, attached: str = "down", powered: bool = False, auto_support: bool = True, facing: Optional[str] = None) -> "CircuitBuilder":
        att = _validate_dir(attached, VALID_DIRS_6, field="attached")
        if auto_support and att == "down":
            self._ensure_floor_support(x, y, z)
        blk: Dict[str, Any] = {"type": "lever", "attached": att, "powered": powered}
        if facing is not None:
            blk["props"] = {"facing": _validate_dir(facing, VALID_DIRS_4, field="facing")}
        return self.set(x, y, z, blk)

    def button(self, x: int, y: int, z: int, attached: str = "down", wood: bool = False, auto_support: bool = True, facing: Optional[str] = None) -> "CircuitBuilder":
        att = _validate_dir(attached, VALID_DIRS_6, field="attached")
        if auto_support and att == "down":
            self._ensure_floor_support(x, y, z)
        blk: Dict[str, Any] = {"type": "button", "attached": att, "wood": wood}
        if facing is not None:
            blk["props"] = {"facing": _validate_dir(facing, VALID_DIRS_4, field="facing")}
        return self.set(x, y, z, blk)

    # --- Port Helpers ---

    def input_lever(self, name: str, x: int, y: int, z: int, attached: str = "down", auto_support: bool = True) -> "CircuitBuilder":
        self.lever(x, y, z, attached=attached, powered=False, auto_support=auto_support)
        self._inputs.append({"name": name, "pos": [x, y, z], "kind": "digital"})
        return self

    def input_analog(self, name: str, x: int, y: int, z: int, kind: str = "lectern") -> "CircuitBuilder":
        self.container(x, y, z, kind=kind, signal=0)
        self._inputs.append({"name": name, "pos": [x, y, z], "kind": "analog"})
        return self

    def input_port(self, name: str, x: int, y: int, z: int, kind: str = "digital") -> "CircuitBuilder":
        self._inputs.append({"name": name, "pos": [x, y, z], "kind": kind})
        return self

    def output_lamp(self, name: str, x: int, y: int, z: int) -> "CircuitBuilder":
        self.lamp(x, y, z, lit=False)
        self._outputs.append({"name": name, "pos": [x, y, z], "kind": "digital"})
        return self

    def output_dust(self, name: str, x: int, y: int, z: int, analog: bool = False, auto_support: bool = True) -> "CircuitBuilder":
        self.dust(x, y, z, auto_support=auto_support)
        self._outputs.append({"name": name, "pos": [x, y, z], "kind": "analog" if analog else "digital"})
        return self

    def output_port(self, name: str, x: int, y: int, z: int, kind: str = "digital") -> "CircuitBuilder":
        self._outputs.append({"name": name, "pos": [x, y, z], "kind": kind})
        return self

    def tnt(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.block(x, y, z, "tnt")

    def water(self, x: int, y: int, z: int, level: int = 0) -> "CircuitBuilder":
        return self.block(x, y, z, "water", level=int(level))

    def lava(self, x: int, y: int, z: int, level: int = 0) -> "CircuitBuilder":
        return self.block(x, y, z, "lava", level=int(level))

    def sand(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.block(x, y, z, "sand")

    def gravel(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.block(x, y, z, "gravel")

    def wool(self, x: int, y: int, z: int, color: str = "white") -> "CircuitBuilder":
        return self.block(x, y, z, f"{color}_wool")

    def blue_ice(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.block(x, y, z, "blue_ice")

    def soul_sand(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.block(x, y, z, "soul_sand")

    def magma_block(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.block(x, y, z, "magma_block")

    def sculk_sensor(
        self,
        x: int,
        y: int,
        z: int,
        calibrated: bool = False,
        facing: str = "north",
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        self.block(
            x,
            y,
            z,
            "calibrated_sculk_sensor" if calibrated else "sculk_sensor",
            calibrated=calibrated,
            facing=facing,
        )
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def dispenser(self, x: int, y: int, z: int, facing: str = "east", payload: str = "items", items: Any = 16) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        if isinstance(items, (int, float)) and not isinstance(items, bool):
            return self.block(x, y, z, "dispenser", facing=fac, payload=payload, items=int(items))
        slots, total = self._normalize_slots(items, size=9)
        self.block(x, y, z, "dispenser", facing=fac, payload=payload, items=total)
        self._inventories[(int(x), int(y), int(z))] = {"size": 9, "locked_slots": 0, "slots": slots}
        return self

    def pressure_plate(self, x: int, y: int, z: int, kind: str = "oak_pressure_plate", auto_support: bool = True) -> "CircuitBuilder":
        if auto_support:
            self._ensure_floor_support(x, y, z)
        return self.block(x, y, z, kind)

    def daylight_detector(self, x: int, y: int, z: int, inverted: bool = False) -> "CircuitBuilder":
        return self.block(x, y, z, "daylight_detector", inverted=inverted)

    @staticmethod
    def _normalize_slots(items: Optional[Any], size: int) -> Tuple[List[Dict[str, Any]], int]:
        slots: List[Dict[str, Any]] = []
        total = 0
        if not items:
            return slots, total
        if isinstance(items, dict):
            for idx, val in sorted(items.items()):
                slot_idx = int(idx)
                if slot_idx < 0 or slot_idx >= size or val is None:
                    continue
                if isinstance(val, str):
                    it, cnt, ms = val, 1, None
                elif isinstance(val, dict):
                    it = str(val.get("item", "stone"))
                    cnt = int(val.get("count", 1))
                    ms = int(val["max_stack"]) if val.get("max_stack") is not None else None
                else:
                    it, cnt = str(val[0]), int(val[1])
                    ms = int(val[2]) if len(val) > 2 and val[2] is not None else None
                slot_obj_d: Dict[str, Any] = {"slot": slot_idx, "item": it, "count": cnt}
                if ms is not None:
                    slot_obj_d["max_stack"] = ms
                slots.append(slot_obj_d)
                total += cnt
            return slots, total
        for i, entry in enumerate(items):
            if entry is None:
                continue
            if isinstance(entry, dict):
                slot_idx = int(entry.get("slot", i))
                if slot_idx < 0 or slot_idx >= size:
                    continue
                it = str(entry.get("item", "stone"))
                cnt = int(entry.get("count", 1))
                slot_obj: Dict[str, Any] = {"slot": slot_idx, "item": it, "count": cnt}
                if "max_stack" in entry and entry["max_stack"] is not None:
                    slot_obj["max_stack"] = int(entry["max_stack"])
                slots.append(slot_obj)
                total += cnt
            elif isinstance(entry, str):
                if i < size:
                    slots.append({"slot": i, "item": entry, "count": 1})
                    total += 1
            else:
                if i < size:
                    it, cnt = str(entry[0]), int(entry[1])
                    slot_obj_t: Dict[str, Any] = {"slot": i, "item": it, "count": cnt}
                    if len(entry) > 2 and entry[2] is not None:
                        slot_obj_t["max_stack"] = int(entry[2])
                    slots.append(slot_obj_t)
                    total += cnt
        return slots, total

    def crafter(self, x: int, y: int, z: int, locked_slots: Any = 0) -> "CircuitBuilder":
        mask = _parse_locked_slots_mask(locked_slots)
        self.container(x, y, z, kind="crafter", signal=0, items=0)
        self._inventories[(int(x), int(y), int(z))] = {"size": 9, "locked_slots": mask, "slots": []}
        return self

    def shelf(self, pos: Pos, items: Optional[Any] = None) -> "CircuitBuilder":
        """Place a Java 1.21.9–26.1 3-slot Shelf (3-bit binary comparator 0..7) at pos=(x,y,z)."""
        x, y, z = int(pos[0]), int(pos[1]), int(pos[2])
        slots, total = self._normalize_slots(items, size=3)
        self.container(x, y, z, kind="shelf", signal=0, items=total)
        self._inventories[(x, y, z)] = {"size": 3, "locked_slots": 0, "slots": slots}
        return self

    def copper_chest(self, pos: Pos, items: Optional[Any] = None, waterlogged: bool = False) -> "CircuitBuilder":
        """Place a Java 1.21.9–26.1 27-slot Copper Chest (sorted by Copper Golems) at pos=(x,y,z)."""
        x, y, z = int(pos[0]), int(pos[1]), int(pos[2])
        slots, total = self._normalize_slots(items, size=27)
        self.container(x, y, z, kind="copper_chest", signal=0, items=total, waterlogged=waterlogged)
        self._inventories[(x, y, z)] = {"size": 27, "locked_slots": 0, "slots": slots}
        return self

    def set_inventory(
        self,
        x: int,
        y: int,
        z: int,
        items: Any,
        size: Optional[int] = None,
        locked_slots: Optional[int] = None,
        is_shulker: bool = False,
    ) -> "CircuitBuilder":
        """Assign a slot-accurate inventory (dense tuples or sparse slot dicts) to a container/hopper/dropper/dispenser/crafter/shelf/copper_chest at (x,y,z)."""
        pos = (int(x), int(y), int(z))
        existing = self._inventories.get(pos)
        if size is None:
            if existing is not None and "size" in existing:
                resolved_size = int(existing["size"])
            else:
                blk = self._blocks.get(pos) or {}
                btype = str(blk.get("type", ""))
                bkind = str(blk.get("kind", ""))
                if btype == "hopper":
                    resolved_size = 5
                elif btype in ("dropper", "dispenser"):
                    resolved_size = 9
                elif btype == "container":
                    if bkind == "crafter":
                        resolved_size = 9
                    elif bkind in ("shelf", "furnace", "blast_furnace", "smoker"):
                        resolved_size = 3
                    elif bkind == "brewing_stand":
                        resolved_size = 5
                    elif bkind == "chiseled_bookshelf":
                        resolved_size = 6
                    elif bkind == "lectern":
                        resolved_size = 1
                    else:
                        resolved_size = 27
                else:
                    resolved_size = 27
            # Auto-expand if sparse items reference a higher slot index
            if isinstance(items, dict) and items:
                max_idx = max(int(k) for k in items.keys())
                if max_idx >= resolved_size:
                    resolved_size = max_idx + 1
            elif isinstance(items, (list, tuple)):
                for i, entry in enumerate(items):
                    if isinstance(entry, dict) and "slot" in entry:
                        sidx = int(entry["slot"])
                        if sidx >= resolved_size:
                            resolved_size = sidx + 1
                    elif entry is not None and i >= resolved_size:
                        resolved_size = i + 1
        else:
            resolved_size = int(size)

        if locked_slots is None:
            resolved_locked = int(existing.get("locked_slots", 0)) if existing is not None else 0
        else:
            resolved_locked = _parse_locked_slots_mask(locked_slots)

        slots, _total = self._normalize_slots(items, size=resolved_size)
        inv_obj: Dict[str, Any] = {
            "size": resolved_size,
            "locked_slots": resolved_locked,
            "slots": slots,
        }
        if is_shulker:
            inv_obj["is_shulker"] = True
        self._inventories[pos] = inv_obj
        return self

    def mob(self, mob_type: str, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        """Add any of 33 living Minecraft mob entities (sheep, iron_golem, chicken, zombie, drowned, skeleton, stray, wither_skeleton, creeper, spider, cow, pig, villager, witch, piglin, zombified_piglin, enderman, endermite, allay, copper_golem, blaze, slime, magma_cube, shulker, cat, snow_golem, bee, frog, guardian, breeze, silverfish, hoglin, warden)."""
        return self.add_entity("mob", pos, vel=vel, mob=mob_type, **props)

    def minecart(
        self,
        variant: str,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        axis: str = "east_west",
        items: Optional[List[Dict[str, Any]]] = None,
        **props: Any,
    ) -> "CircuitBuilder":
        """Add a Minecart entity (variant: 'minecart', 'hopper_minecart', 'chest_minecart', 'tnt_minecart')."""
        extra: Dict[str, Any] = {"axis": axis}
        if items:
            extra["items"] = items
        extra.update(props)
        return self.add_entity(variant, pos, vel=vel, **extra)

    def armor_stand(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        return self.add_entity("armor_stand", pos, vel=vel, **props)

    def boat(
        self,
        pos: Tuple[float, float, float],
        wood: str = "oak",
        chest: bool = False,
        items: Optional[List[Dict[str, Any]]] = None,
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        """Add a Boat or Chest Boat entity."""
        extra: Dict[str, Any] = {"wood": wood}
        if items:
            extra["items"] = items
        extra.update(props)
        kind = "chest_boat" if (chest or items) else "boat"
        return self.add_entity(kind, pos, vel=vel, **extra)

    def trident(self, pos: Tuple[float, float, float], stuck: bool = True) -> "CircuitBuilder":
        return self.add_entity("trident", pos, stuck=stuck)

    def ender_pearl(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), stuck: bool = False) -> "CircuitBuilder":
        """Add a thrown Ender Pearl projectile (loads a 3x3 chunk ticket in Java 1.21.2+)."""
        return self.add_entity("ender_pearl", pos, vel=vel, stuck=stuck)

    def wind_charge(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), stuck: bool = False) -> "CircuitBuilder":
        """Add a 1.21+ Wind Charge projectile (wirelessly toggles Copper Bulbs, Trapdoors, Doors, Fence Gates, Buttons, Levers)."""
        return self.add_entity("wind_charge", pos, vel=vel, stuck=stuck)

    def copper_golem(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        """Add a Java 1.21.9–26.1 Copper Golem (sorts items from Copper Chests into Shelves/Chests)."""
        return self.mob("copper_golem", pos, vel=vel, **props)

    def allay(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        """Add an Allay mob (collects dropped items & delivers to Note Blocks)."""
        return self.mob("allay", pos, vel=vel, **props)

    def spider(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("spider", pos, vel=vel, **props)

    def blaze(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("blaze", pos, vel=vel, **props)

    def wither_skeleton(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("wither_skeleton", pos, vel=vel, **props)

    def slime_mob(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("slime", pos, vel=vel, **props)

    def build(self) -> Dict[str, Any]:
        blocks_list = []
        for pos in sorted(self._blocks.keys()):
            entry = dict(self._blocks[pos])
            entry["pos"] = list(pos)
            blocks_list.append(entry)
        out: Dict[str, Any] = {
            "name": self.name,
            "version": self.version,
            "world_time": self.world_time,
            "blocks": blocks_list,
            "inputs": list(self._inputs),
            "outputs": list(self._outputs),
        }
        if self._environment is not None:
            out["environment"] = dict(self._environment)
        if self._entities:
            out["entities"] = list(self._entities)
        if self._inventories:
            invs = []
            for pos in sorted(self._inventories.keys()):
                io = dict(self._inventories[pos])
                io["pos"] = list(pos)
                invs.append(io)
            out["inventories"] = invs
        if self._waterlogged:
            out["waterlogged"] = [list(p) for p in sorted(self._waterlogged)]
        return out

    def to_dict(self) -> Dict[str, Any]:
        """Serialize the circuit (including optional `environment`, `entities`, and `inventories`) to a JSON-ready dict."""
        return self.build()
