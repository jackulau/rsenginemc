"""Fluent 3D Redstone Circuit Builder DSL for AI agents and engineers."""

from __future__ import annotations
import copy
import fnmatch
import itertools
import math
import re
from collections import deque
from pathlib import Path
from typing import Callable, Dict, List, Optional, Sequence, Set, Tuple, Any, Union

from .entity_fields import ENTITY_FIELDS

Pos = Tuple[int, int, int]

VALID_DIRS_6 = ("north", "south", "east", "west", "up", "down")
VALID_DIRS_4 = ("north", "south", "east", "west")
VALID_HOPPER_DIRS = ("down", "north", "south", "east", "west")
_CW_OFFSET = {
    "north": (1, 0),
    "south": (-1, 0),
    "east": (0, 1),
    "west": (0, -1),
}
_FACING_OFFSET = {
    "north": (0, -1),
    "south": (0, 1),
    "east": (1, 0),
    "west": (-1, 0),
}
_ROT_CW = {
    "north": "east",
    "east": "south",
    "south": "west",
    "west": "north",
    "up": "up",
    "down": "down",
}
_BLOCK_ID_RE = re.compile(r"^[a-z0-9_]+(?::[a-z0-9_]+)?$")


def _set_mc_id(blk: Dict[str, Any], mc_id: str) -> None:
    """Write exact Minecraft block ID to both top-level `_mc_id` and `props._mc_id` for Python + Studio parity."""
    blk["_mc_id"] = mc_id
    props = blk.get("props")
    if not isinstance(props, dict):
        props = {}
        blk["props"] = props
    props["_mc_id"] = mc_id


def _sync_mc_id_fields(blk: Dict[str, Any]) -> None:
    """Keep top-level `_mc_id` and `props._mc_id` synchronized when either is set."""
    top_id = blk.get("_mc_id")
    props = blk.get("props")
    prop_id = props.get("_mc_id") if isinstance(props, dict) else None
    if isinstance(top_id, str) and top_id.strip():
        if not isinstance(props, dict):
            props = {}
            blk["props"] = props
        props.setdefault("_mc_id", top_id)
    elif isinstance(prop_id, str) and prop_id.strip():
        blk["_mc_id"] = prop_id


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

    # Optional unified `ports` structure (list or dict of port lists)
    if "ports" in circuit:
        raw_ports = circuit.get("ports")
        if isinstance(raw_ports, list):
            new_p_list: List[Dict[str, Any]] = []
            for p in raw_ports:
                if not isinstance(p, dict):
                    continue
                np = copy.deepcopy(p)
                pos = p.get("pos")
                if pos and len(pos) >= 3:
                    npos = _xform_block_pos(pos, turns, mirror_axes, t_vec)
                    if not _in_crop_block(npos):
                        continue
                    np["pos"] = npos
                new_p_list.append(np)
            out["ports"] = new_p_list
        elif isinstance(raw_ports, dict):
            new_p_dict: Dict[str, Any] = {}
            for pk, pv in raw_ports.items():
                if isinstance(pv, list):
                    sub_list: List[Any] = []
                    for p in pv:
                        if isinstance(p, dict):
                            np = copy.deepcopy(p)
                            pos = p.get("pos")
                            if pos and len(pos) >= 3:
                                npos = _xform_block_pos(pos, turns, mirror_axes, t_vec)
                                if not _in_crop_block(npos):
                                    continue
                                np["pos"] = npos
                            sub_list.append(np)
                        else:
                            sub_list.append(copy.deepcopy(p))
                    new_p_dict[pk] = sub_list
                elif isinstance(pv, dict) and pv.get("pos") and len(pv["pos"]) >= 3:
                    npos = _xform_block_pos(pv["pos"], turns, mirror_axes, t_vec)
                    if _in_crop_block(npos):
                        np = copy.deepcopy(pv)
                        np["pos"] = npos
                        new_p_dict[pk] = np
                else:
                    new_p_dict[pk] = copy.deepcopy(pv)
            out["ports"] = new_p_dict

    # Inventories & optional block_entities
    for be_key in ("inventories", "block_entities"):
        if be_key in circuit:
            new_bes: List[Dict[str, Any]] = []
            for inv in circuit.get(be_key) or []:
                if not isinstance(inv, dict):
                    continue
                ninv = copy.deepcopy(inv)
                pos = inv.get("pos")
                if pos and len(pos) >= 3:
                    npos = _xform_block_pos(pos, turns, mirror_axes, t_vec)
                    if not _in_crop_block(npos):
                        continue
                    ninv["pos"] = npos
                elif all(k in inv for k in ("x", "y", "z")):
                    npos = _xform_block_pos((int(inv["x"]), int(inv["y"]), int(inv["z"])), turns, mirror_axes, t_vec)
                    if not _in_crop_block(npos):
                        continue
                    ninv["x"], ninv["y"], ninv["z"] = npos[0], npos[1], npos[2]
                new_bes.append(ninv)
            if new_bes:
                out[be_key] = new_bes
            else:
                out.pop(be_key, None)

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

    # Pending Block & Fluid Ticks (.litematic scheduled ticks)
    for tick_key, id_field in (("pending_block_ticks", "block"), ("pending_fluid_ticks", "fluid")):
        if tick_key in circuit:
            new_ticks: List[Dict[str, Any]] = []
            seen_ticks: Set[Tuple[Pos, int, int, str]] = set()
            for pt in circuit.get(tick_key) or []:
                if not isinstance(pt, dict):
                    continue
                pos = pt.get("pos")
                if pos and len(pos) >= 3:
                    npos = _xform_block_pos(pos, turns, mirror_axes, t_vec)
                elif all(k in pt for k in ("x", "y", "z")):
                    npos = _xform_block_pos((int(pt["x"]), int(pt["y"]), int(pt["z"])), turns, mirror_axes, t_vec)
                else:
                    continue
                if not _in_crop_block(npos):
                    continue
                npt = copy.deepcopy(pt)
                npt["pos"] = npos
                if "x" in npt and "y" in npt and "z" in npt:
                    npt["x"], npt["y"], npt["z"] = npos[0], npos[1], npos[2]
                t_val = int(npt.get("time", npt.get("Time", npt.get("delay", 0))))
                p_val = int(npt.get("priority", npt.get("Priority", 0)))
                id_val = str(npt.get(id_field) or npt.get(id_field.capitalize()) or "")
                dkey = ((npos[0], npos[1], npos[2]), t_val, p_val, id_val)
                if dkey not in seen_ticks:
                    seen_ticks.add(dkey)
                    new_ticks.append(npt)
            if new_ticks:
                out[tick_key] = new_ticks
            else:
                out.pop(tick_key, None)

    # Entities
    from .schematics import _map_entity_positions

    def _xform_entity_rec(ent: Dict[str, Any], enforce_crop: bool = True) -> Optional[Dict[str, Any]]:
        ne = copy.deepcopy(ent)
        if isinstance(ent.get("pos"), (list, tuple)) and len(ent["pos"]) >= 3:
            npos_e = _xform_entity_pos(ent["pos"], turns, mirror_axes, t_vec)
            if enforce_crop and not _in_crop_entity(npos_e):
                return None
            ne["pos"] = npos_e
        if isinstance(ent.get("vel"), (list, tuple)) and len(ent["vel"]) >= 3:
            ne["vel"] = _xform_entity_vel(ent["vel"], turns, mirror_axes)
        if isinstance(ent.get("facing"), str):
            ne["facing"] = _xform_dir(ent["facing"], turns, mirror_axes)
        if isinstance(ent.get("axis"), str):
            ne["axis"] = _xform_axis_or_rail(ent["axis"], turns, mirror_axes)
        ne.update(
            _map_entity_positions(
                ent,
                lambda p: _xform_block_pos(p, turns, mirror_axes, t_vec),
                lambda p: _xform_entity_pos(p, turns, mirror_axes, t_vec),
            )
        )
        rot = ent.get("rotation")
        if isinstance(rot, (list, tuple)) and len(rot) >= 2:
            yaw, pitch = float(rot[0]), float(rot[1])
            yaw = (yaw + 90.0 * turns) % 360.0
            if "x" in mirror_axes:
                yaw = (-yaw) % 360.0
            if "z" in mirror_axes:
                yaw = (180.0 - yaw) % 360.0
            ne["rotation"] = [round(yaw, 4), round(pitch, 4)]
        if isinstance(ent.get("passengers"), list) and ent["passengers"]:
            new_pax: List[Dict[str, Any]] = []
            for pax in ent["passengers"]:
                if isinstance(pax, dict):
                    xp = _xform_entity_rec(pax, enforce_crop=False)
                    if xp is not None:
                        new_pax.append(xp)
            ne["passengers"] = new_pax
        return ne

    if "entities" in circuit:
        new_ents: List[Dict[str, Any]] = []
        for ent in circuit.get("entities") or []:
            if not isinstance(ent, dict):
                continue
            ne = _xform_entity_rec(ent, enforce_crop=True)
            if ne is not None:
                new_ents.append(ne)
        if new_ents:
            out["entities"] = new_ents
        else:
            out.pop("entities", None)

    # Multi-subregion Litematica metadata (`regions`: [{name, origin, size}])
    if isinstance(circuit.get("regions"), list):
        new_regions: List[Dict[str, Any]] = []
        for reg in circuit["regions"]:
            if not isinstance(reg, dict):
                continue
            if "min" in reg and "max" in reg:
                rp0, rp1 = reg["min"], reg["max"]
                rx0, ry0, rz0 = min(int(rp0[0]), int(rp1[0])), min(int(rp0[1]), int(rp1[1])), min(int(rp0[2]), int(rp1[2]))
                rx1, ry1, rz1 = max(int(rp0[0]), int(rp1[0])), max(int(rp0[1]), int(rp1[1])), max(int(rp0[2]), int(rp1[2]))
            else:
                rorig = reg.get("origin") or reg.get("position")
                rsize = reg.get("size")
                if not (isinstance(rorig, (list, tuple)) and len(rorig) >= 3 and isinstance(rsize, (list, tuple)) and len(rsize) >= 3):
                    new_regions.append(copy.deepcopy(reg))
                    continue
                rx0, ry0, rz0 = int(rorig[0]), int(rorig[1]), int(rorig[2])
                rsx, rsy, rsz = max(1, abs(int(rsize[0]))), max(1, abs(int(rsize[1]))), max(1, abs(int(rsize[2])))
                rx1, ry1, rz1 = rx0 + rsx - 1, ry0 + rsy - 1, rz0 + rsz - 1

            tp0 = _xform_block_pos((rx0, ry0, rz0), turns, mirror_axes, t_vec)
            tp1 = _xform_block_pos((rx1, ry1, rz1), turns, mirror_axes, t_vec)
            nx0, ny0, nz0 = min(tp0[0], tp1[0]), min(tp0[1], tp1[1]), min(tp0[2], tp1[2])
            nx1, ny1, nz1 = max(tp0[0], tp1[0]), max(tp0[1], tp1[1]), max(tp0[2], tp1[2])

            if cmin is not None and cmax is not None:
                nx0 = max(nx0, cmin[0])
                ny0 = max(ny0, cmin[1])
                nz0 = max(nz0, cmin[2])
                nx1 = min(nx1, cmax[0])
                ny1 = min(ny1, cmax[1])
                nz1 = min(nz1, cmax[2])
                if nx0 > nx1 or ny0 > ny1 or nz0 > nz1:
                    continue

            nreg = copy.deepcopy(reg)
            nreg["origin"] = [nx0, ny0, nz0]
            nreg["size"] = [nx1 - nx0 + 1, ny1 - ny0 + 1, nz1 - nz0 + 1]
            if "position" in nreg:
                nreg["position"] = [nx0, ny0, nz0]
            if "min" in nreg and "max" in nreg:
                nreg["min"] = [nx0, ny0, nz0]
                nreg["max"] = [nx1, ny1, nz1]
            new_regions.append(nreg)
        if new_regions:
            out["regions"] = new_regions
        else:
            out.pop("regions", None)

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


_FROG_VARIANTS = ("temperate", "cold", "warm")
_HORSE_COLORS = ("white", "creamy", "chestnut", "brown", "black", "gray", "dark_brown")
_HORSE_MARKINGS = ("none", "white", "white_field", "white_dots", "black_dots")
_LLAMA_COLORS = ("creamy", "white", "brown", "gray")
_HORSE_ARMORS = ("leather_horse_armor", "iron_horse_armor", "golden_horse_armor", "diamond_horse_armor")


def _variant_index(value: Any, names: Sequence[str], field: str) -> int:
    """Index of a variant given by name or by index."""
    key = str(value).strip().lower()
    key = key.split(":", 1)[-1]
    idx = int(key) if key.isdigit() else (names.index(key) if key in names else -1)
    if not 0 <= idx < len(names):
        raise ValueError(f"Invalid {field} {value!r}. Expected one of {', '.join(names)}.")
    return idx


def _horse_armor_id(armor: Any) -> str:
    """Normalize `iron`, `gold`, `minecraft:diamond_horse_armor`, ... to an engine horse armor id."""
    key = str(armor).strip().lower().split(":", 1)[-1]
    if not key.endswith("_horse_armor"):
        key = f"{'golden' if key == 'gold' else key}_horse_armor"
    if key not in _HORSE_ARMORS:
        raise ValueError(f"Invalid horse armor {armor!r}. Expected one of {', '.join(_HORSE_ARMORS)}.")
    return key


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
        self._pending_block_ticks: List[Dict[str, Any]] = []
        self._pending_fluid_ticks: List[Dict[str, Any]] = []
        self._we_offset: Optional[List[int]] = None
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
            _sync_mc_id_fields(blk)
            b._blocks[pos] = blk
        for inv in data.get("inventories", []):
            pos = (int(inv["pos"][0]), int(inv["pos"][1]), int(inv["pos"][2]))
            b._inventories[pos] = {k: copy.deepcopy(v) for k, v in inv.items() if k != "pos"}
        for wp in data.get("waterlogged", []):
            if wp and len(wp) >= 3:
                b._waterlogged.add((int(wp[0]), int(wp[1]), int(wp[2])))
        b._entities = [copy.deepcopy(e) for e in data.get("entities", [])]
        b._pending_block_ticks = [copy.deepcopy(t) for t in data.get("pending_block_ticks", []) if isinstance(t, dict)]
        b._pending_fluid_ticks = [copy.deepcopy(t) for t in data.get("pending_fluid_ticks", []) if isinstance(t, dict)]
        if isinstance(data.get("we_offset"), (list, tuple)) and len(data["we_offset"]) >= 3:
            b._we_offset = [int(data["we_offset"][0]), int(data["we_offset"][1]), int(data["we_offset"][2])]
        b._inputs = [copy.deepcopy(p) for p in data.get("inputs", [])]
        b._outputs = [copy.deepcopy(p) for p in data.get("outputs", [])]
        return b

    @classmethod
    def from_cannon_result(cls, res: Dict[str, Any]) -> "CircuitBuilder":
        """Construct a CircuitBuilder from an `optimize_tnt_cannon` result dict (`res['best_circuit']`)."""
        if not isinstance(res, dict) or not isinstance(res.get("best_circuit"), dict):
            raise ValueError("from_cannon_result() expects an optimize_tnt_cannon result dict with 'best_circuit'.")
        return cls.from_dict(res["best_circuit"])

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
        world_seed: Optional[int] = None,
        snowy: Optional[bool] = None,
        biome: Optional[str] = None,
        moon_phase: Optional[int] = None,
        witch_hut: Optional[bool] = None,
        pillager_outpost: Optional[bool] = None,
        difficulty: Optional[str] = None,
        player_gold_armor: Optional[bool] = None,
        trader_spawning: Optional[bool] = None,
        raid_active: Optional[bool] = None,
    ) -> "CircuitBuilder":
        """Configure world environment (time, weather, dimension, biome, moon_phase 0..7, structure flags, player sphere, gamerules)."""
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
        if world_seed is not None:
            env["world_seed"] = int(world_seed)
        if snowy is not None:
            env["snowy"] = bool(snowy)
        if biome is not None:
            env["biome"] = str(biome).strip().lower()
        if moon_phase is not None:
            env["moon_phase"] = int(moon_phase) % 8
        if witch_hut is not None:
            env["witch_hut"] = bool(witch_hut)
        if pillager_outpost is not None:
            env["pillager_outpost"] = bool(pillager_outpost)
        if difficulty is not None:
            env["difficulty"] = str(difficulty).strip().lower()
        if player_gold_armor is not None:
            env["player_gold_armor"] = bool(player_gold_armor)
        if raid_active is not None:
            env["raid_active"] = bool(raid_active)
        if trader_spawning is not None:
            env["trader_spawning"] = bool(trader_spawning)
        self._environment = env
        return self

    def set_biome(self, biome: str) -> "CircuitBuilder":
        """Set Wave 20 WorldEnvironment `biome` (plains, swamp, desert, snowy_plains, mushroom_fields, deep_dark, jungle, badlands, savanna)."""
        env = dict(self._environment or {"time_of_day": self.world_time, "weather": "clear", "dimension": "overworld"})
        env["biome"] = str(biome).strip().lower()
        self._environment = env
        return self

    def set_moon_phase(self, moon_phase: int) -> "CircuitBuilder":
        """Set Wave 20 WorldEnvironment `moon_phase` (0 = full moon .. 4 = new moon .. 7)."""
        env = dict(self._environment or {"time_of_day": self.world_time, "weather": "clear", "dimension": "overworld"})
        env["moon_phase"] = int(moon_phase) % 8
        self._environment = env
        return self

    def set_structures(
        self,
        *,
        witch_hut: Optional[bool] = None,
        pillager_outpost: Optional[bool] = None,
        slime_chunk: Optional[bool] = None,
        nether_fortress: Optional[bool] = None,
        ocean_monument: Optional[bool] = None,
    ) -> "CircuitBuilder":
        """Toggle WorldEnvironment structure bounding-box flags (`witch_hut`, `pillager_outpost`, `slime_chunk`, `nether_fortress`, `ocean_monument`)."""
        env = dict(self._environment or {"time_of_day": self.world_time, "weather": "clear", "dimension": "overworld"})
        if witch_hut is not None:
            env["witch_hut"] = bool(witch_hut)
        if pillager_outpost is not None:
            env["pillager_outpost"] = bool(pillager_outpost)
        if slime_chunk is not None:
            env["slime_chunk"] = bool(slime_chunk)
        if nether_fortress is not None:
            env["nether_fortress"] = bool(nether_fortress)
        if ocean_monument is not None:
            env["ocean_monument"] = bool(ocean_monument)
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
            _sync_mc_id_fields(nb)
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
        self._pending_block_ticks = rebuilt._pending_block_ticks
        self._pending_fluid_ticks = rebuilt._pending_fluid_ticks
        self._we_offset = rebuilt._we_offset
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

    def merge(self, other_dict: Any, offset: Tuple[int, int, int] = (0, 0, 0)) -> "CircuitBuilder":
        """Merge another circuit dict or CircuitBuilder at `(dx, dy, dz)`, disambiguating duplicate port names."""
        if hasattr(other_dict, "to_dict") and callable(other_dict.to_dict):
            src = other_dict.to_dict()
        elif isinstance(other_dict, dict):
            src = other_dict
        else:
            raise TypeError(f"merge() expects a circuit dict or CircuitBuilder, got {type(other_dict).__name__}")
        dx, dy, dz = int(offset[0]), int(offset[1]), int(offset[2])
        shifted = transform_circuit_dict(src, translate=(dx, dy, dz))

        shifted_wl: Set[Pos] = set()
        for wp in shifted.get("waterlogged") or []:
            if wp and len(wp) >= 3:
                shifted_wl.add((int(wp[0]), int(wp[1]), int(wp[2])))

        for entry in shifted.get("blocks") or []:
            pos_raw = entry.get("pos")
            if not pos_raw or len(pos_raw) < 3:
                continue
            pos = (int(pos_raw[0]), int(pos_raw[1]), int(pos_raw[2]))
            blk = {k: copy.deepcopy(v) for k, v in entry.items() if k != "pos"}
            is_wl = bool(blk.pop("waterlogged", False)) or (pos in shifted_wl)
            if isinstance(blk.get("props"), dict) and str(blk["props"].get("waterlogged", "")).lower() == "true":
                is_wl = True
            _sync_mc_id_fields(blk)
            self._blocks[pos] = blk
            if is_wl:
                self._waterlogged.add(pos)
            else:
                self._waterlogged.discard(pos)

        for wp in shifted_wl:
            self._waterlogged.add(wp)

        for inv in shifted.get("inventories") or []:
            ip = inv.get("pos")
            if ip and len(ip) >= 3:
                self._inventories[(int(ip[0]), int(ip[1]), int(ip[2]))] = {
                    k: copy.deepcopy(v) for k, v in inv.items() if k != "pos"
                }

        _append_entities_keeping_links(self._entities, shifted.get("entities") or [])

        for tick_attr, tick_key, id_field in (
            ("_pending_block_ticks", "pending_block_ticks", "block"),
            ("_pending_fluid_ticks", "pending_fluid_ticks", "fluid"),
        ):
            existing_ticks: List[Dict[str, Any]] = getattr(self, tick_attr)
            seen_t: Set[Tuple[Pos, int, int, str]] = set()
            for ept in existing_ticks:
                if isinstance(ept, dict) and isinstance(ept.get("pos"), (list, tuple)) and len(ept["pos"]) >= 3:
                    ep = (int(ept["pos"][0]), int(ept["pos"][1]), int(ept["pos"][2]))
                    et = int(ept.get("time", ept.get("delay", 0)))
                    epr = int(ept.get("priority", 0))
                    eid = str(ept.get(id_field) or "")
                    seen_t.add((ep, et, epr, eid))
            for pt in shifted.get(tick_key) or []:
                if not isinstance(pt, dict):
                    continue
                p_raw = pt.get("pos")
                if not isinstance(p_raw, (list, tuple)) or len(p_raw) < 3:
                    continue
                tp = (int(p_raw[0]), int(p_raw[1]), int(p_raw[2]))
                tt = int(pt.get("time", pt.get("delay", 0)))
                tpr = int(pt.get("priority", 0))
                tid = str(pt.get(id_field) or "")
                dkey = (tp, tt, tpr, tid)
                if dkey not in seen_t:
                    seen_t.add(dkey)
                    existing_ticks.append(copy.deepcopy(pt))

        for attr, key in (("_inputs", "inputs"), ("_outputs", "outputs")):
            existing_ports: List[Dict[str, Any]] = getattr(self, attr)
            used_names: Set[str] = {str(p.get("name", "")) for p in existing_ports if isinstance(p, dict)}
            for port in shifted.get(key) or []:
                if not isinstance(port, dict):
                    continue
                np = copy.deepcopy(port)
                base_name = str(np.get("name") or "PORT")
                name = base_name
                if name in used_names:
                    idx = 1
                    while f"{base_name}_{idx}" in used_names:
                        idx += 1
                    name = f"{base_name}_{idx}"
                    np["name"] = name
                used_names.add(name)
                existing_ports.append(np)

        return self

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
            _set_mc_id(blk, k if k.endswith("_trapdoor") else f"{k}_trapdoor")
        elif wood is not None:
            if isinstance(wood, bool):
                _set_mc_id(blk, "oak_trapdoor" if wood else "iron_trapdoor")
            else:
                w = _validate_block_type(str(wood))
                _set_mc_id(blk, w if w.endswith("_trapdoor") else f"{w}_trapdoor")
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
            _set_mc_id(blk, fk)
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
            _set_mc_id(blk, f"{col}_shulker_box")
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
        page: Optional[int] = None,
        pages: Optional[int] = None,
        book_title: Optional[str] = None,
        book_author: Optional[str] = None,
    ) -> "CircuitBuilder":
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        sig = max(0, min(15, int(signal)))
        has_custom_book = (page is not None) or (pages is not None) or (book_title is not None) or (book_author is not None)
        book = (sig > 0 or has_custom_book) if has_book is None else bool(has_book)
        blk: Dict[str, Any] = {
            "type": "container",
            "kind": "lectern",
            "signal": sig,
            "items": 0,
            "props": {
                "facing": fac,
                "has_book": "true" if book else "false",
                "powered": "true" if powered else "false",
            },
        }
        if page is not None or pages is not None:
            total_pages = max(1, int(pages)) if pages is not None else max(15, int(page or 0) + 1)
            if page is not None:
                page_idx = max(0, min(total_pages - 1, int(page)))
            elif total_pages == 1:
                page_idx = 0
            elif sig > 0:
                page_idx = min(total_pages - 1, max(0, math.ceil(((sig - 1) * (total_pages - 1)) / 14.0)))
            else:
                page_idx = 0
            blk["page"] = page_idx
            blk["pages"] = total_pages
            if sig == 0 and book:
                if total_pages == 1:
                    sig = 15
                else:
                    sig = max(1, min(15, int(math.floor((page_idx / float(total_pages - 1)) * 14.0)) + 1))
                blk["signal"] = sig
        elif book and sig == 0:
            blk["signal"] = 1
        if book_title is not None:
            blk["book_title"] = str(book_title)
        if book_author is not None:
            blk["book_author"] = str(book_author)
        return self.set(x, y, z, blk)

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
            blk_l: Dict[str, Any] = {"type": "container", "kind": "cauldron", "signal": 3, "items": 0}
            _set_mc_id(blk_l, "lava_cauldron")
            return self.set(x, y, z, blk_l)
        lvl = max(0, min(3, int(level)))
        if c == "empty" or lvl == 0:
            return self.set(x, y, z, {"type": "container", "kind": "cauldron", "signal": 0, "items": 0})
        if c == "powder_snow":
            blk_ps: Dict[str, Any] = {
                "type": "container",
                "kind": "cauldron",
                "signal": lvl,
                "items": 0,
                "props": {"level": str(lvl)},
            }
            _set_mc_id(blk_ps, "powder_snow_cauldron")
            return self.set(x, y, z, blk_ps)
        if c == "water":
            blk_w: Dict[str, Any] = {
                "type": "container",
                "kind": "cauldron",
                "signal": lvl,
                "items": 0,
                "props": {"level": str(lvl)},
            }
            _set_mc_id(blk_w, "water_cauldron")
            return self.set(x, y, z, blk_w)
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
        blk_d: Dict[str, Any] = {
            "type": btype,
            "open": bool(open),
            "props": {
                "facing": fac,
                "half": h,
                "hinge": hg,
                "powered": "true" if powered else "false",
            },
        }
        _set_mc_id(blk_d, mc_id)
        return self.set(x, y, z, blk_d)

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
        blk_fg: Dict[str, Any] = {
            "type": "oak_fence_gate",
            "open": bool(open),
            "props": {
                "facing": fac,
                "in_wall": "true" if in_wall else "false",
                "powered": "true" if powered else "false",
            },
        }
        _set_mc_id(blk_fg, mc_id)
        return self.set(x, y, z, blk_fg)

    def scaffolding(
        self,
        x: int,
        y: int,
        z: int,
        height: int = 1,
        distance: int = 0,
        bottom: bool = False,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place one or a vertical stack (`height >= 1`) of Scaffolding blocks."""
        dist = max(0, min(7, int(distance)))
        h = max(1, int(height))
        for dy in range(h):
            self.set(
                x,
                y + dy,
                z,
                {
                    "type": "scaffolding",
                    "props": {"distance": str(dist), "bottom": "true" if bottom else "false"},
                },
            )
            if waterlogged:
                self.waterlog(x, y + dy, z)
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

    def double_chest(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        trapped: bool = False,
        items: Optional[Any] = None,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place a paired Double Chest (auto-places `type=left` at `(x,y,z)` and `type=right` at CW neighbor)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        cdx, cdz = _CW_OFFSET[fac]
        ix, iy, iz = int(x), int(y), int(z)
        rx, ry, rz = ix + cdx, iy, iz + cdz
        mc_id = "trapped_chest" if trapped else "chest"
        left_slots: List[Dict[str, Any]] = []
        right_slots: List[Dict[str, Any]] = []
        left_total = 0
        right_total = 0
        if items is not None:
            all_slots, _ = self._normalize_slots(items, size=54)
            for st in all_slots:
                sidx = int(st.get("slot", 0))
                if 0 <= sidx < 27:
                    left_slots.append(st)
                    left_total += int(st.get("count", 0))
                elif 27 <= sidx < 54:
                    st2 = copy.deepcopy(st)
                    st2["slot"] = sidx - 27
                    right_slots.append(st2)
                    right_total += int(st2.get("count", 0))
        blk_left: Dict[str, Any] = {
            "type": "container",
            "kind": mc_id,
            "signal": 0,
            "items": left_total,
            "props": {"facing": fac, "type": "left"},
        }
        _set_mc_id(blk_left, mc_id)
        blk_right: Dict[str, Any] = {
            "type": "container",
            "kind": mc_id,
            "signal": 0,
            "items": right_total,
            "props": {"facing": fac, "type": "right"},
        }
        _set_mc_id(blk_right, mc_id)
        self.set(ix, iy, iz, blk_left)
        self.set(rx, ry, rz, blk_right)
        if waterlogged:
            self.waterlog(ix, iy, iz)
            self.waterlog(rx, ry, rz)
        if items is not None:
            self._inventories[(ix, iy, iz)] = {"size": 27, "locked_slots": 0, "slots": left_slots}
            if right_slots:
                self._inventories[(rx, ry, rz)] = {"size": 27, "locked_slots": 0, "slots": right_slots}
        return self

    def brewing_stand(
        self,
        x: int,
        y: int,
        z: int,
        items: Optional[Any] = None,
        brew_time: int = 0,
        fuel: int = 0,
    ) -> "CircuitBuilder":
        """Place a 5-slot Brewing Stand (slots 0..2 bottles auto-synced to `has_bottle_0..2`, 3 ingredient, 4 blaze powder)."""
        slots, total = self._normalize_slots(items, size=5)
        occ = {int(st["slot"]) for st in slots if int(st.get("count", 0)) > 0}
        props: Dict[str, str] = {
            "has_bottle_0": "true" if 0 in occ else "false",
            "has_bottle_1": "true" if 1 in occ else "false",
            "has_bottle_2": "true" if 2 in occ else "false",
        }
        blk: Dict[str, Any] = {"type": "brewing_stand", "props": props}
        _set_mc_id(blk, "brewing_stand")
        if total > 0:
            blk["items"] = total
        if int(brew_time) > 0:
            blk["brew_time"] = int(brew_time)
        if int(fuel) > 0:
            blk["fuel"] = int(fuel)
        self.set(x, y, z, blk)
        if items is not None:
            self._inventories[(int(x), int(y), int(z))] = {"size": 5, "locked_slots": 0, "slots": slots}
        return self

    def chiseled_bookshelf(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        items: Optional[Any] = None,
        last_interacted_slot: int = -1,
    ) -> "CircuitBuilder":
        """Place a 6-slot Chiseled Bookshelf (auto-syncs `slot_0_occupied..slot_5_occupied` & `last_interacted_slot`)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        slots, total = self._normalize_slots(items, size=6)
        occ = {int(st["slot"]) for st in slots if int(st.get("count", 0)) > 0}
        props: Dict[str, str] = {"facing": fac}
        for i in range(6):
            props[f"slot_{i}_occupied"] = "true" if i in occ else "false"
        blk: Dict[str, Any] = {"type": "chiseled_bookshelf", "props": props}
        _set_mc_id(blk, "chiseled_bookshelf")
        if total > 0:
            blk["items"] = total
        if int(last_interacted_slot) >= 0:
            blk["last_interacted_slot"] = int(last_interacted_slot)
        self.set(x, y, z, blk)
        if items is not None:
            self._inventories[(int(x), int(y), int(z))] = {"size": 6, "locked_slots": 0, "slots": slots}
        return self

    def sign(
        self,
        x: int,
        y: int,
        z: int,
        text: Any = None,
        wood: str = "oak",
        facing: str = "north",
        wall: bool = False,
        hanging: bool = False,
        rotation: int = 0,
        back_text: Any = None,
        waxed: bool = False,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place a standing, wall, or hanging Sign with lossless 1.20+ `sign_text` front/back lines."""
        w = _validate_block_type(wood)
        for sfx in ("_wall_hanging_sign", "_hanging_sign", "_wall_sign", "_sign"):
            if w.endswith(sfx):
                w = w[: -len(sfx)]
                break
        if hanging and wall:
            mc_id = f"{w}_wall_hanging_sign"
        elif hanging:
            mc_id = f"{w}_hanging_sign"
        elif wall:
            mc_id = f"{w}_wall_sign"
        else:
            mc_id = f"{w}_sign"

        props: Dict[str, str] = {}
        if wall:
            props["facing"] = _validate_dir(facing, VALID_DIRS_4, field="facing")
        else:
            props["rotation"] = str(int(rotation) % 16)

        def _norm_lines(raw: Any) -> List[str]:
            if raw is None:
                return ["", "", "", ""]
            if isinstance(raw, str):
                parts = raw.splitlines()
            elif isinstance(raw, (list, tuple)):
                parts = [str(p) for p in raw]
            else:
                parts = [str(raw)]
            return (parts + ["", "", "", ""])[:4]

        sign_data: Dict[str, Any] = {}
        if isinstance(text, dict):
            sign_data["front"] = _norm_lines(text.get("front"))
            if text.get("back") is not None:
                sign_data["back"] = _norm_lines(text.get("back"))
            if text.get("waxed") or waxed:
                sign_data["waxed"] = True
        else:
            sign_data["front"] = _norm_lines(text)
            if back_text is not None:
                sign_data["back"] = _norm_lines(back_text)
            if waxed:
                sign_data["waxed"] = True

        blk: Dict[str, Any] = {"type": mc_id, "props": props, "sign_text": sign_data}
        _set_mc_id(blk, mc_id)
        self.set(x, y, z, blk)
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def bed(
        self,
        x: int,
        y: int,
        z: int,
        color: str = "red",
        facing: str = "north",
    ) -> "CircuitBuilder":
        """Place a 2-block Minecraft Bed (auto-places `part=foot` at `(x,y,z)` and `part=head` toward `facing`)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        col = _validate_block_type(color)
        if col.endswith("_bed"):
            col = col[: -len("_bed")]
        mc_id = f"{col}_bed"
        dx, dz = _FACING_OFFSET[fac]
        ix, iy, iz = int(x), int(y), int(z)
        foot_blk: Dict[str, Any] = {"type": mc_id, "props": {"facing": fac, "part": "foot", "occupied": "false"}}
        _set_mc_id(foot_blk, mc_id)
        head_blk: Dict[str, Any] = {"type": mc_id, "props": {"facing": fac, "part": "head", "occupied": "false"}}
        _set_mc_id(head_blk, mc_id)
        self.set(ix, iy, iz, foot_blk)
        self.set(ix + dx, iy, iz + dz, head_blk)
        return self

    def carpet(
        self,
        x: int,
        y: int,
        z: int,
        color: str = "white",
        auto_support: bool = False,
    ) -> "CircuitBuilder":
        """Place any of the 16 dyed Carpet blocks."""
        col = _validate_block_type(color)
        if col.endswith("_carpet"):
            col = col[: -len("_carpet")]
        if auto_support:
            self._ensure_floor_support(x, y, z)
        return self.block(x, y, z, f"{col}_carpet")

    def stained_glass(
        self,
        x: int,
        y: int,
        z: int,
        color: str = "white",
        pane: bool = False,
    ) -> "CircuitBuilder":
        """Place any of the 16 dyed Stained Glass blocks (or Stained Glass Panes when `pane=True`)."""
        col = _validate_block_type(color)
        for sfx in ("_stained_glass_pane", "_stained_glass"):
            if col.endswith(sfx):
                col = col[: -len(sfx)]
                break
        mc_id = f"{col}_stained_glass_pane" if pane else f"{col}_stained_glass"
        return self.block(x, y, z, mc_id)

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
        def _copy_extra_item_fields(src: Dict[str, Any], dst: Dict[str, Any]) -> None:
            if src.get("custom_name") is not None:
                dst["custom_name"] = str(src["custom_name"])
            if src.get("contents") is not None:
                raw_c = src["contents"]
                if isinstance(raw_c, dict) and isinstance(raw_c.get("slots"), list):
                    nested_slots, _ = CircuitBuilder._normalize_slots(raw_c["slots"], size=27)
                elif isinstance(raw_c, (list, tuple, dict)):
                    nested_slots, _ = CircuitBuilder._normalize_slots(raw_c, size=27)
                else:
                    nested_slots = []
                if nested_slots:
                    dst["contents"] = nested_slots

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
                if isinstance(val, dict):
                    _copy_extra_item_fields(val, slot_obj_d)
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
                _copy_extra_item_fields(entry, slot_obj)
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

    def crafter(
        self,
        x: int,
        y: int,
        z: int,
        orientation: Any = "north_up",
        disabled_slots: Any = None,
        *,
        locked_slots: Any = None,
        triggered: bool = False,
        crafting: bool = False,
    ) -> "CircuitBuilder":
        """Place a 1.21+ 9-slot Crafter with orientation (e.g. 'north_up') and disabled/locked slots."""
        if not isinstance(orientation, str):
            # Backwards-compatible legacy positional call: crafter(x, y, z, locked_slots)
            if locked_slots is None and disabled_slots is None:
                locked_slots = orientation
            orient_str = "north_up"
        else:
            orient_str = str(orientation or "north_up").strip().lower()
        raw_mask_src = disabled_slots if disabled_slots is not None else locked_slots
        mask = _parse_locked_slots_mask(raw_mask_src)
        disabled_list = [i for i in range(9) if (mask & (1 << i)) != 0]
        blk: Dict[str, Any] = {
            "type": "container",
            "kind": "crafter",
            "signal": 0,
            "items": 0,
            "props": {
                "orientation": orient_str,
                "triggered": "true" if triggered else "false",
                "crafting": "true" if crafting else "false",
            },
        }
        if disabled_list:
            blk["disabled_slots"] = disabled_list
        self.set(x, y, z, blk)
        self._inventories[(int(x), int(y), int(z))] = {
            "size": 9,
            "locked_slots": mask,
            "slots": [],
        }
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
        """Add any living Minecraft mob entity (74 mobs supported, including horse, donkey, mule, llama, camel, bat and wandering_trader)."""
        clean_kind = str(mob_type or "sheep").strip().lower()
        if ":" in clean_kind:
            clean_kind = clean_kind.split(":", 1)[1]
        return self.add_entity("mob", pos, vel=vel, mob=clean_kind, **props)

    def add_mob(self, kind: str, pos: Tuple[float, float, float], **attrs: Any) -> "CircuitBuilder":
        """Fluent helper spawning any of the 74 supported Minecraft mobs (`kind`, `pos`, `**attrs`)."""
        extra = dict(attrs)
        raw_vel = extra.pop("vel", (0.0, 0.0, 0.0))
        vel = (float(raw_vel[0]), float(raw_vel[1]), float(raw_vel[2]))
        return self.mob(kind, (float(pos[0]), float(pos[1]), float(pos[2])), vel=vel, **extra)

    def dolphin(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("dolphin", pos, vel=vel, **props)

    def sniffer(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("sniffer", pos, vel=vel, **props)

    def squid(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("squid", pos, vel=vel, **props)

    def glow_squid(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("glow_squid", pos, vel=vel, **props)

    def cave_spider(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("cave_spider", pos, vel=vel, **props)

    def shulker_bullet(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.add_entity("shulker_bullet", pos, vel=vel, **props)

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

    def trident(
        self,
        pos: Tuple[float, float, float],
        stuck: bool = True,
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        channeling: bool = False,
        **props: Any,
    ) -> "CircuitBuilder":
        """Add a thrown Trident (`channeling=True` strikes lightning on mobs and lightning rods in a thunderstorm)."""
        if channeling:
            props["trident_channeling"] = True
        return self.add_entity("trident", pos, vel=vel, stuck=stuck, **props)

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

    def enderman(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("enderman", pos, vel=vel, **props)

    def endermite(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("endermite", pos, vel=vel, **props)

    def creeper(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("creeper", pos, vel=vel, **props)

    def iron_golem(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("iron_golem", pos, vel=vel, **props)

    def villager(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("villager", pos, vel=vel, **props)

    def zombie(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("zombie", pos, vel=vel, **props)

    def skeleton(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("skeleton", pos, vel=vel, **props)

    def piglin(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("piglin", pos, vel=vel, **props)

    def ghast(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("ghast", pos, vel=vel, **props)

    def warden(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("warden", pos, vel=vel, **props)

    def frog(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        """Spawn a Frog; `variant` is `temperate` (orange), `cold` (green) or `warm` (white)."""
        if props.get("variant") is not None and props.get("frog_variant") is None:
            props["frog_variant"] = _variant_index(props["variant"], _FROG_VARIANTS, "frog variant")
        return self.mob("frog", pos, vel=vel, **props)

    def bee(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("bee", pos, vel=vel, **props)

    def bogged(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("bogged", pos, vel=vel, **props)

    def creaking(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("creaking", pos, vel=vel, **props)

    def mooshroom(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        variant: Optional[str] = None,
        **props: Any,
    ) -> "CircuitBuilder":
        """Add a Mooshroom mob (`variant='red'` or `'brown'`)."""
        extra = dict(props)
        if variant is not None:
            extra["variant"] = str(variant).strip().lower()
        return self.mob("mooshroom", pos, vel=vel, **extra)

    # --- Wave 11 Blocks & Entities ---

    def beacon(self, x: int, y: int, z: int) -> "CircuitBuilder":
        """Place a Beacon block (light=15, transparent non-conductor, immovable)."""
        return self.block(x, y, z, "beacon")

    def conduit(self, x: int, y: int, z: int, waterlogged: bool = False) -> "CircuitBuilder":
        """Place a Conduit block (light=15, optionally waterlogged)."""
        self.block(x, y, z, "conduit")
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def sculk_catalyst(self, x: int, y: int, z: int, bloom: bool = False) -> "CircuitBuilder":
        """Place a Sculk Catalyst block (light=6)."""
        return self.set(x, y, z, {"type": "sculk_catalyst", "props": {"bloom": "true" if bloom else "false"}})

    def big_dripleaf(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        tilt: str = "none",
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place a Big Dripleaf block (tilt: 'none'|'unstable'|'partial'|'full')."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        t_clean = str(tilt or "none").strip().lower()
        if t_clean not in ("none", "unstable", "partial", "full"):
            raise ValueError(f"Invalid big_dripleaf tilt '{tilt}'. Expected 'none', 'unstable', 'partial', or 'full'.")
        self.set(x, y, z, {"type": "big_dripleaf", "props": {"facing": fac, "tilt": t_clean}})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def big_dripleaf_stem(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place a Big Dripleaf Stem block."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        self.set(x, y, z, {"type": "big_dripleaf_stem", "props": {"facing": fac}})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def trial_spawner(
        self,
        x: int,
        y: int,
        z: int,
        state: str = "active",
        ominous: bool = False,
    ) -> "CircuitBuilder":
        """Place a 1.21 Trial Spawner block."""
        return self.set(
            x,
            y,
            z,
            {
                "type": "trial_spawner",
                "props": {
                    "ominous": "true" if ominous else "false",
                    "trial_spawner_state": str(state or "active").strip().lower(),
                },
            },
        )

    def vault(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        state: str = "active",
        ominous: bool = False,
    ) -> "CircuitBuilder":
        """Place a 1.21 Vault block."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        return self.set(
            x,
            y,
            z,
            {
                "type": "vault",
                "props": {
                    "facing": fac,
                    "ominous": "true" if ominous else "false",
                    "vault_state": str(state or "active").strip().lower(),
                },
            },
        )

    def creaking_heart(
        self,
        x: int,
        y: int,
        z: int,
        state: str = "awake",
        axis: str = "y",
    ) -> "CircuitBuilder":
        """Place a 1.21.4 Pale Garden Creaking Heart block (`state='uprooted'|'dormant'|'awake'`, `axis='x'|'y'|'z'`)."""
        st = str(state or "awake").strip().lower()
        if st not in ("uprooted", "dormant", "awake"):
            raise ValueError(f"Invalid creaking_heart state '{state}'. Expected 'uprooted', 'dormant', or 'awake'.")
        ax = str(axis or "y").strip().lower()
        if ax not in ("x", "y", "z"):
            raise ValueError(f"Invalid creaking_heart axis '{axis}'. Expected 'x', 'y', or 'z'.")
        return self.set(
            x,
            y,
            z,
            {
                "type": "creaking_heart",
                "props": {"axis": ax, "creaking_heart_state": st},
            },
        )

    def pale_hanging_moss(
        self,
        x: int,
        y: int,
        z: int,
        tip: bool = False,
    ) -> "CircuitBuilder":
        """Place a 1.21.4 Pale Hanging Moss block (`tip=True|False`)."""
        return self.set(
            x,
            y,
            z,
            {"type": "pale_hanging_moss", "props": {"tip": "true" if tip else "false"}},
        )

    def eyeblossom(
        self,
        x: int,
        y: int,
        z: int,
        open: bool = True,
    ) -> "CircuitBuilder":
        """Place a 1.21.4 Pale Garden Eyeblossom (`open_eyeblossom` when `open=True`, else `closed_eyeblossom`)."""
        return self.block(x, y, z, "open_eyeblossom" if open else "closed_eyeblossom")

    def splash_potion(
        self,
        pos: Tuple[float, float, float],
        vel: Optional[Tuple[float, float, float]] = None,
        potion: str = "wind_charged",
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a thrown Splash Potion entity (`potion='wind_charged'|'oozing'|'weaving'|'infested'|...`)."""
        v = (float(vel[0]), float(vel[1]), float(vel[2])) if vel is not None else (0.0, 0.0, 0.0)
        return self.add_entity("splash_potion", pos, vel=v, potion=str(potion), **props)

    def wither(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Wither boss mob."""
        return self.mob("wither", pos, vel=vel, **props)

    def ravager(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Ravager mob."""
        return self.mob("ravager", pos, vel=vel, **props)

    def vex(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Vex mob."""
        return self.mob("vex", pos, vel=vel, **props)

    def zombie_villager(
        self,
        pos: Tuple[float, float, float],
        profession: str = "none",
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Zombie Villager mob (curable into a Villager via Weakness + Golden Apple)."""
        extra = dict(props)
        prof = str(profession or "none").strip().lower()
        extra.setdefault("profession", prof)
        extra.setdefault(
            "villager_data",
            {
                "profession": prof,
                "level": int(extra.get("level", 1)),
                "type": str(extra.get("villager_type", "plains")).strip().lower(),
            },
        )
        return self.mob("zombie_villager", pos, vel=vel, **extra)

    def fishing_bobber(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        lure: int = 0,
        luck_of_the_sea: int = 0,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Fishing Bobber (AFK fish farms / tripwire & pressure-plate triggers) with rod enchants `0..3`."""
        if lure:
            props["fishing_lure"] = max(0, min(3, int(lure)))
        if luck_of_the_sea:
            props["fishing_luck"] = max(0, min(3, int(luck_of_the_sea)))
        return self.add_entity("fishing_bobber", pos, vel=vel, **props)

    # --- Wave 15 Blocks, Ticks, Mobs & Projectiles ---

    def nether_portal(
        self,
        x: int,
        y: int,
        z: int,
        width: int = 4,
        height: int = 5,
        axis: str = "x",
        lit: bool = True,
    ) -> "CircuitBuilder":
        """Build an Obsidian Nether Portal frame (min 4x5, max 23x23) with optional lit interior `nether_portal` blocks."""
        w = max(4, min(23, int(width)))
        h = max(5, min(23, int(height)))
        ax = str(axis or "x").strip().lower()
        if ax not in ("x", "z"):
            raise ValueError(f"Invalid nether_portal axis '{axis}'. Expected 'x' or 'z'.")
        for j in range(h):
            for i in range(w):
                px = x + i if ax == "x" else x
                py = y + j
                pz = z + i if ax == "z" else z
                if i in (0, w - 1) or j in (0, h - 1):
                    self.obsidian(px, py, pz)
                elif lit:
                    self.set(px, py, pz, {"type": "nether_portal", "props": {"axis": ax}})
                else:
                    self.air(px, py, pz)
        return self

    def chorus_tree(
        self,
        x: int,
        y: int,
        z: int,
        height: int = 4,
        flower_age: int = 0,
    ) -> "CircuitBuilder":
        """Place a vertical Chorus Plant stalk topped by a Chorus Flower at `(x, y + height - 1, z)`."""
        h = max(1, int(height))
        age = max(0, min(5, int(flower_age)))
        for dy in range(h - 1):
            self.set(x, y + dy, z, {"type": "chorus_plant", "props": {"down": "true", "up": "true"}})
        self.set(x, y + h - 1, z, {"type": "chorus_flower", "props": {"age": str(age)}})
        return self

    def anvil(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        damage: int = 0,
    ) -> "CircuitBuilder":
        """Place an Anvil (`damage=0` undamaged, `1` `chipped_anvil`, `2` `damaged_anvil`)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        dmg = max(0, min(2, int(damage)))
        btype = ("anvil", "chipped_anvil", "damaged_anvil")[dmg]
        return self.set(x, y, z, {"type": btype, "props": {"facing": fac}})

    def turtle_egg(
        self,
        x: int,
        y: int,
        z: int,
        eggs: int = 4,
        hatch: int = 0,
    ) -> "CircuitBuilder":
        """Place a Turtle Egg cluster (`eggs=1..4`, `hatch=0..2`)."""
        e_cnt = max(1, min(4, int(eggs)))
        h_st = max(0, min(2, int(hatch)))
        return self.set(x, y, z, {"type": "turtle_egg", "props": {"eggs": str(e_cnt), "hatch": str(h_st)}})

    def fire(
        self,
        x: int,
        y: int,
        z: int,
        soul: bool = False,
        age: int = 0,
    ) -> "CircuitBuilder":
        """Place Fire (`age=0..15`) or Soul Fire (`soul=True`)."""
        if soul:
            return self.set(x, y, z, {"type": "soul_fire"})
        a_val = max(0, min(15, int(age)))
        return self.set(x, y, z, {"type": "fire", "props": {"age": str(a_val)}})

    def enchanting_table(self, x: int, y: int, z: int) -> "CircuitBuilder":
        """Place an Enchanting Table block."""
        return self.block(x, y, z, "enchanting_table")

    # --- Wave 16 Blocks & Farm Mechanics ---

    def campfire(
        self,
        x: int,
        y: int,
        z: int,
        lit: bool = True,
        signal_fire: bool = False,
        soul: bool = False,
        cooking_slots: Optional[Sequence[Any]] = None,
        *,
        facing: str = "north",
        waterlogged: bool = False,
        items: Optional[Sequence[Any]] = None,
        cooking_times: Optional[Sequence[int]] = None,
        cooking_total_times: Optional[Sequence[int]] = None,
    ) -> "CircuitBuilder":
        """Place a Campfire or Soul Campfire (`lit`, `signal_fire`, `soul`, `cooking_slots`/`items`, `facing`, `waterlogged`)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        btype = "soul_campfire" if soul else "campfire"
        blk: Dict[str, Any] = {
            "type": btype,
            "props": {
                "facing": fac,
                "lit": "true" if (lit and not waterlogged) else "false",
                "signal_fire": "true" if signal_fire else "false",
            },
        }
        if waterlogged:
            blk["waterlogged"] = True
        if cooking_times is not None:
            blk["cooking_times"] = [int(v) for v in list(cooking_times)[:4]]
            while len(blk["cooking_times"]) < 4:
                blk["cooking_times"].append(0)
        if cooking_total_times is not None:
            blk["cooking_total_times"] = [int(v) for v in list(cooking_total_times)[:4]]
            while len(blk["cooking_total_times"]) < 4:
                blk["cooking_total_times"].append(600)
        self.set(x, y, z, blk)
        eff_items = cooking_slots if cooking_slots is not None else items
        if eff_items is not None:
            slots_norm: List[Dict[str, Any]] = []
            for s_idx, it in enumerate(list(eff_items)[:4]):
                if it is None:
                    continue
                if isinstance(it, str):
                    slots_norm.append({"slot": s_idx, "item": it, "count": 1, "max_stack": 64})
                elif isinstance(it, (tuple, list)) and len(it) >= 2:
                    slots_norm.append({"slot": s_idx, "item": str(it[0]), "count": max(1, int(it[1])), "max_stack": 64})
                elif isinstance(it, dict) and it.get("item"):
                    slots_norm.append(
                        {
                            "slot": int(it.get("slot", s_idx)),
                            "item": str(it["item"]),
                            "count": max(1, int(it.get("count", 1))),
                            "max_stack": int(it.get("max_stack", 64)),
                        }
                    )
            if slots_norm:
                self._inventories[(int(x), int(y), int(z))] = {
                    "pos": [int(x), int(y), int(z)],
                    "size": 4,
                    "is_shulker": False,
                    "slots": slots_norm,
                }
        return self

    def end_portal_frame(
        self,
        x: int,
        y: int,
        z: int,
        facing: str = "north",
        eye: bool = False,
    ) -> "CircuitBuilder":
        """Place an End Portal Frame (`facing`, `eye=True|False`, comparator output 15 when eye inserted)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        return self.set(
            x,
            y,
            z,
            {"type": "end_portal_frame", "props": {"eye": "true" if eye else "false", "facing": fac}},
        )

    def respawn_anchor(
        self,
        x: int,
        y: int,
        z: int,
        charges: int = 0,
    ) -> "CircuitBuilder":
        """Place a Respawn Anchor (`charges=0..4`, comparator output 0/3/7/11/15)."""
        ch = max(0, min(4, int(charges)))
        return self.set(x, y, z, {"type": "respawn_anchor", "props": {"charges": str(ch)}})

    def decorated_pot(
        self,
        x: int,
        y: int,
        z: int,
        sherds: Optional[Sequence[str]] = None,
        item: Optional[Any] = None,
        *,
        facing: str = "north",
        cracked: bool = False,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place a 1.20.3+ Decorated Pot (4 `sherds` + optional single-stack `item` for comparator SS 0..15)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        blk: Dict[str, Any] = {
            "type": "decorated_pot",
            "props": {
                "facing": fac,
                "cracked": "true" if cracked else "false",
            },
        }
        if sherds is not None:
            norm_sh: List[str] = []
            for sh in list(sherds)[:4]:
                s_clean = str(sh or "brick").strip().lower()
                if ":" in s_clean:
                    s_clean = s_clean.split(":", 1)[1]
                norm_sh.append(s_clean or "brick")
            while len(norm_sh) < 4:
                norm_sh.append("brick")
            blk["sherds"] = norm_sh
        item_st: Optional[Dict[str, Any]] = None
        if item is not None:
            if isinstance(item, str) and item.strip():
                it_clean = item.strip().lower()
                if ":" in it_clean:
                    it_clean = it_clean.split(":", 1)[1]
                item_st = {"slot": 0, "item": it_clean, "count": 1, "max_stack": 64}
            elif isinstance(item, (tuple, list)) and len(item) >= 2:
                it_clean = str(item[0]).strip().lower()
                if ":" in it_clean:
                    it_clean = it_clean.split(":", 1)[1]
                ms = int(item[2]) if len(item) > 2 and item[2] is not None else 64
                item_st = {"slot": 0, "item": it_clean, "count": max(1, int(item[1])), "max_stack": ms}
            elif isinstance(item, dict) and item.get("item"):
                it_clean = str(item["item"]).strip().lower()
                if ":" in it_clean:
                    it_clean = it_clean.split(":", 1)[1]
                item_st = {
                    "slot": 0,
                    "item": it_clean,
                    "count": max(1, int(item.get("count", 1))),
                    "max_stack": int(item.get("max_stack", 64)),
                }
        if item_st is not None:
            blk["item"] = {"item": item_st["item"], "count": item_st["count"], "max_stack": item_st["max_stack"]}
        if waterlogged:
            blk["waterlogged"] = True
        self.set(x, y, z, blk)
        if item_st is not None:
            self._inventories[(int(x), int(y), int(z))] = {
                "size": 1,
                "locked_slots": 0,
                "slots": [item_st],
            }
        return self

    def melon_stem(
        self,
        x: int,
        y: int,
        z: int,
        *,
        age: int = 0,
        attached_facing: Optional[str] = None,
    ) -> "CircuitBuilder":
        """Place a Melon Stem (`age=0..7`) or `attached_melon_stem` when `attached_facing` is set."""
        if attached_facing is not None:
            fac = _validate_dir(attached_facing, VALID_DIRS_4, field="attached_facing")
            return self.set(x, y, z, {"type": "attached_melon_stem", "props": {"facing": fac}})
        a_val = max(0, min(7, int(age)))
        return self.set(x, y, z, {"type": "melon_stem", "props": {"age": str(a_val)}})

    def pumpkin_stem(
        self,
        x: int,
        y: int,
        z: int,
        *,
        age: int = 0,
        attached_facing: Optional[str] = None,
    ) -> "CircuitBuilder":
        """Place a Pumpkin Stem (`age=0..7`) or `attached_pumpkin_stem` when `attached_facing` is set."""
        if attached_facing is not None:
            fac = _validate_dir(attached_facing, VALID_DIRS_4, field="attached_facing")
            return self.set(x, y, z, {"type": "attached_pumpkin_stem", "props": {"facing": fac}})
        a_val = max(0, min(7, int(age)))
        return self.set(x, y, z, {"type": "pumpkin_stem", "props": {"age": str(a_val)}})

    def moss_block(self, x: int, y: int, z: int) -> "CircuitBuilder":
        """Place a Moss Block (bone-meal spreadable organic stone converter)."""
        return self.block(x, y, z, "moss_block")

    def snow_layers(self, x: int, y: int, z: int, layers: int = 1) -> "CircuitBuilder":
        """Place layered Snow (`minecraft:snow[layers=1..8]`)."""
        n = max(1, min(8, int(layers)))
        return self.set(x, y, z, {"type": "snow", "props": {"layers": str(n)}})

    def amethyst_cluster(
        self,
        x: int,
        y: int,
        z: int,
        *,
        facing: str = "up",
        stage: int = 3,
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place an Amethyst bud/cluster (`stage=0..3`: small/medium/large bud or full `amethyst_cluster`)."""
        fac = _validate_dir(facing, VALID_DIRS_6, field="facing")
        st = max(0, min(3, int(stage)))
        btype = ("small_amethyst_bud", "medium_amethyst_bud", "large_amethyst_bud", "amethyst_cluster")[st]
        blk: Dict[str, Any] = {"type": btype, "props": {"facing": fac}}
        if waterlogged:
            blk["waterlogged"] = True
        return self.set(x, y, z, blk)

    def budding_amethyst(self, x: int, y: int, z: int) -> "CircuitBuilder":
        """Place an immovable Budding Amethyst block."""
        return self.block(x, y, z, "budding_amethyst")

    def powder_snow(self, x: int, y: int, z: int) -> "CircuitBuilder":
        """Place a Powder Snow block (freezes non-leather-armored mobs; walkable with leather boots)."""
        return self.block(x, y, z, "powder_snow")

    def pointed_dripstone(
        self,
        x: int,
        y: int,
        z: int,
        *,
        vertical_direction: str = "down",
        thickness: str = "tip",
        waterlogged: bool = False,
    ) -> "CircuitBuilder":
        """Place a Pointed Dripstone stalactite/stalagmite (`vertical_direction='down'|'up'`, `thickness`)."""
        vd = str(vertical_direction or "down").strip().lower()
        if vd not in ("up", "down"):
            raise ValueError(f"Invalid vertical_direction '{vertical_direction}'. Expected 'up' or 'down'.")
        th = str(thickness or "tip").strip().lower()
        if th not in ("tip_merge", "tip", "frustum", "middle", "base"):
            raise ValueError(f"Invalid pointed_dripstone thickness '{thickness}'.")
        blk: Dict[str, Any] = {"type": "pointed_dripstone", "props": {"thickness": th, "vertical_direction": vd}}
        if waterlogged:
            blk["waterlogged"] = True
        return self.set(x, y, z, blk)

    def hay_block(self, x: int, y: int, z: int, *, axis: str = "y") -> "CircuitBuilder":
        """Place a Hay Bale (`axis='x'|'y'|'z'`; boosts Campfire smoke height beneath a campfire)."""
        ax = str(axis or "y").strip().lower()
        if ax not in ("x", "y", "z"):
            raise ValueError(f"Invalid hay_block axis '{axis}'. Expected 'x', 'y', or 'z'.")
        return self.set(x, y, z, {"type": "hay_block", "props": {"axis": ax}})

    def tripwire_hook(
        self,
        x: int,
        y: int,
        z: int,
        *,
        facing: str = "north",
        attached: bool = False,
        powered: bool = False,
    ) -> "CircuitBuilder":
        """Place a Tripwire Hook (`facing`, `attached`, `powered`)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        return self.set(
            x,
            y,
            z,
            {
                "type": "tripwire_hook",
                "props": {
                    "attached": "true" if attached else "false",
                    "facing": fac,
                    "powered": "true" if powered else "false",
                },
            },
        )

    # --- Wave 17 Blocks & Entities ---

    def frosted_ice(self, x: int, y: int, z: int, *, age: int = 0) -> "CircuitBuilder":
        """Place Frosted Ice (`age=0..3`, created by Frost Walker boots)."""
        a_val = max(0, min(3, int(age)))
        return self.set(x, y, z, {"type": "frosted_ice", "props": {"age": str(a_val)}})

    def infested_stone(self, x: int, y: int, z: int, *, variant: str = "stone") -> "CircuitBuilder":
        """Place Infested Stone (or `cobblestone`, `stone_bricks`, `deepslate`, etc.)."""
        v = str(variant or "stone").strip().lower()
        btype = v if v.startswith("infested_") else f"infested_{v}"
        return self.block(x, y, z, btype)

    def spawner(
        self,
        x: int,
        y: int,
        z: int,
        mob: str = "zombie",
        delay: int = 20,
        *,
        spawn_data: Optional[Dict[str, Any]] = None,
        spawn_count: Optional[int] = None,
        spawn_range: Optional[int] = None,
        min_spawn_delay: Optional[int] = None,
        max_spawn_delay: Optional[int] = None,
        max_nearby_entities: Optional[int] = None,
        required_player_range: Optional[int] = None,
    ) -> "CircuitBuilder":
        """Place a Monster Spawner (`mob`, `delay`, optional `spawn_data` & spawner rates)."""
        mob_s = str(mob or "zombie").strip().lower()
        if ":" in mob_s:
            mob_short = mob_s.split(":", 1)[1]
            mob_full = mob_s
        else:
            mob_short = mob_s
            mob_full = f"minecraft:{mob_s}"
        blk: Dict[str, Any] = {
            "type": "spawner",
            "spawn_mob": mob_short,
            "spawn_data": dict(spawn_data) if isinstance(spawn_data, dict) else {"entity": {"id": mob_full}},
            "delay": int(delay),
        }
        for k, v in (
            ("spawn_count", spawn_count),
            ("spawn_range", spawn_range),
            ("min_spawn_delay", min_spawn_delay),
            ("max_spawn_delay", max_spawn_delay),
            ("max_nearby_entities", max_nearby_entities),
            ("required_player_range", required_player_range),
        ):
            if v is not None:
                blk[k] = int(v)
        return self.set(x, y, z, blk)

    def jukebox(
        self,
        x: int,
        y: int,
        z: int,
        record: Optional[str] = None,
        *,
        ticks_since_song_started: Optional[int] = None,
    ) -> "CircuitBuilder":
        """Place a Jukebox block (with optional music disc `record` & `ticks_since_song_started`)."""
        has_rec = bool(record and str(record).strip())
        props: Dict[str, str] = {"has_record": "true" if has_rec else "false"}
        blk: Dict[str, Any] = {"type": "jukebox", "props": props}
        if has_rec:
            rec_id = str(record).strip().lower()
            if ":" in rec_id:
                rec_id = rec_id.split(":", 1)[1]
            if not rec_id.startswith("music_disc_"):
                rec_id = f"music_disc_{rec_id}"
            props["record"] = rec_id
            blk["record_item"] = {"item": rec_id, "count": 1, "max_stack": 1}
        if ticks_since_song_started is not None:
            blk["ticks_since_song_started"] = max(0, int(ticks_since_song_started))
        return self.set(x, y, z, blk)

    def suspicious_sand(
        self,
        x: int,
        y: int,
        z: int,
        *,
        dusted: int = 0,
        gravel: bool = False,
    ) -> "CircuitBuilder":
        """Place Suspicious Sand (or Suspicious Gravel when `gravel=True`, `dusted=0..3`)."""
        d_val = max(0, min(3, int(dusted)))
        btype = "suspicious_gravel" if gravel else "suspicious_sand"
        return self.set(x, y, z, {"type": btype, "props": {"dusted": str(d_val)}})

    def pink_petals(
        self,
        x: int,
        y: int,
        z: int,
        *,
        flower_amount: int = 1,
        facing: str = "north",
    ) -> "CircuitBuilder":
        """Place Pink Petals (`flower_amount=1..4`, `facing`)."""
        fac = _validate_dir(facing, VALID_DIRS_4, field="facing")
        fa = max(1, min(4, int(flower_amount)))
        return self.set(
            x,
            y,
            z,
            {"type": "pink_petals", "props": {"facing": fac, "flower_amount": str(fa)}},
        )

    def spore_blossom(self, x: int, y: int, z: int) -> "CircuitBuilder":
        """Place a hanging Spore Blossom block."""
        return self.block(x, y, z, "spore_blossom")

    def armadillo(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        *,
        rolled: bool = False,
        **props: Any,
    ) -> "CircuitBuilder":
        """Add an Armadillo mob (set `rolled=True` for rolled-up defensive shell state)."""
        extra = dict(props)
        if rolled:
            extra["armadillo_rolled"] = True
        return self.mob("armadillo", pos, vel=vel, **extra)

    def phantom(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        *,
        size: int = 0,
        **props: Any,
    ) -> "CircuitBuilder":
        """Add a Phantom mob (`size >= 0`)."""
        extra = dict(props)
        if int(size) > 0:
            extra["size"] = int(size)
        return self.mob("phantom", pos, vel=vel, **extra)

    def large_fireball(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        *,
        explosion_power: int = 1,
        reflected: bool = False,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Ghast Large Fireball projectile (`explosion_power`, `reflected=True|False`)."""
        extra = dict(props)
        extra["explosion_power"] = int(explosion_power)
        if reflected:
            extra["fireball_reflected"] = True
        return self.add_entity("large_fireball", pos, vel=vel, **extra)

    def replace_blocks(
        self,
        mapping_or_old: Any,
        new_type: Optional[str] = None,
        *,
        bounds: Optional[Any] = None,
        preserve_props: bool = True,
    ) -> "CircuitBuilder":
        """In-place palette swap on this CircuitBuilder."""
        return self._load_transformed(
            replace_blocks(
                self.build(),
                mapping_or_old,
                new_type,
                bounds=bounds,
                preserve_props=bool(preserve_props),
            )
        )

    def normalize_origin(self, target: Sequence[int] = (0, 0, 0)) -> "CircuitBuilder":
        """Translate this CircuitBuilder's bounding-box min corner to `target` and update `we_offset`."""
        return self._load_transformed(normalize_origin(self.build(), target=target))

    def schedule_block_tick(
        self,
        x: int,
        y: int,
        z: int,
        block: str,
        delay: int = 1,
        priority: int = 0,
    ) -> "CircuitBuilder":
        """Schedule a pending block tick at `(x, y, z)` (exported to `.litematic` & Sponge v3 `.schem`)."""
        bname = str(block).strip()
        if bname.startswith("minecraft:"):
            bname = bname[10:]
        pos = [int(x), int(y), int(z)]
        t_val = int(delay)
        p_val = int(priority)
        for existing in self._pending_block_ticks:
            if (
                existing.get("pos") == pos
                and int(existing.get("time", existing.get("delay", 0))) == t_val
                and int(existing.get("priority", 0)) == p_val
                and str(existing.get("block", "")) == bname
            ):
                return self
        self._pending_block_ticks.append(
            {"block": bname, "pos": pos, "time": t_val, "priority": p_val, "sub_tick": 0}
        )
        return self

    def schedule_fluid_tick(
        self,
        x: int,
        y: int,
        z: int,
        fluid: str,
        delay: int = 1,
        priority: int = 0,
    ) -> "CircuitBuilder":
        """Schedule a pending fluid tick at `(x, y, z)` (exported to `.litematic` & Sponge v3 `.schem`)."""
        fname = str(fluid).strip()
        if fname.startswith("minecraft:"):
            fname = fname[10:]
        pos = [int(x), int(y), int(z)]
        t_val = int(delay)
        p_val = int(priority)
        for existing in self._pending_fluid_ticks:
            if (
                existing.get("pos") == pos
                and int(existing.get("time", existing.get("delay", 0))) == t_val
                and int(existing.get("priority", 0)) == p_val
                and str(existing.get("fluid", "")) == fname
            ):
                return self
        self._pending_fluid_ticks.append(
            {"fluid": fname, "pos": pos, "time": t_val, "priority": p_val, "sub_tick": 0}
        )
        return self

    def pillager(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("pillager", pos, vel=vel, **props)

    def vindicator(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        johnny: bool = False,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Vindicator; `johnny=True` names it "Johnny", so it attacks every living mob except illagers."""
        if johnny or props.get("custom_name") == "Johnny":
            props["custom_name"] = "Johnny"
            props["vindicator_johnny"] = True
        return self.mob("vindicator", pos, vel=vel, **props)

    def evoker(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("evoker", pos, vel=vel, **props)

    def elder_guardian(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("elder_guardian", pos, vel=vel, **props)

    def piglin_brute(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("piglin_brute", pos, vel=vel, **props)

    def fox(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("fox", pos, vel=vel, **props)

    def turtle(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("turtle", pos, vel=vel, **props)

    def axolotl(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("axolotl", pos, vel=vel, **props)

    def parrot(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("parrot", pos, vel=vel, **props)

    def husk(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("husk", pos, vel=vel, **props)

    def rabbit(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("rabbit", pos, vel=vel, **props)

    def strider(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("strider", pos, vel=vel, **props)

    def wolf(self, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        return self.mob("wolf", pos, vel=vel, **props)

    def _equid(
        self,
        kind: str,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float],
        tamed: bool,
        saddled: bool,
        props: Dict[str, Any],
    ) -> "CircuitBuilder":
        if tamed:
            props["tamed"] = True
        if saddled:
            props["saddled"] = True
        return self.mob(kind, pos, vel=vel, **props)

    def _pack_animal(
        self,
        kind: str,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float],
        tamed: bool,
        saddled: bool,
        chest: bool,
        items: Any,
        props: Dict[str, Any],
    ) -> "CircuitBuilder":
        if chest or items:
            size = 3 * props.get("llama_strength", 3) if kind.endswith("llama") else 15
            props["has_chest"] = True
            slots, _total = self._normalize_slots(items or [], size=size)
            props["mob_inventory"] = {"size": size, "slots": slots}
        return self._equid(kind, pos, vel, tamed, saddled, props)

    def horse(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        tamed: bool = False,
        saddled: bool = False,
        color: Any = None,
        markings: Any = None,
        armor: Optional[str] = None,
        jump_strength: Optional[float] = None,
        speed: Optional[float] = None,
        health: Optional[float] = None,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Horse.

        `color` is one of `white, creamy, chestnut, brown, black, gray, dark_brown` and `markings` one of
        `none, white, white_field, white_dots, black_dots` (or their indices). Vanilla horses have
        `jump_strength` 0.4..1.0, `speed` 0.1125..0.3375 and `health` 15..30.
        """
        if color is not None or markings is not None:
            props["horse_variant"] = _variant_index(color or 0, _HORSE_COLORS, "horse color") | (
                _variant_index(markings or 0, _HORSE_MARKINGS, "horse markings") << 8
            )
        if armor is not None:
            props["horse_armor"] = _horse_armor_id(armor)
        if jump_strength is not None:
            props["horse_jump_strength"] = max(0.4, min(1.0, float(jump_strength)))
        if speed is not None:
            props["horse_speed"] = float(speed)
        if health is not None:
            props["health"] = props["max_health"] = max(15.0, min(30.0, float(health)))
        return self._equid("horse", pos, vel, tamed, saddled, props)

    def donkey(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        tamed: bool = False,
        saddled: bool = False,
        chest: bool = False,
        items: Any = None,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Donkey; `chest=True` (or any `items`) adds its 15-slot chest."""
        return self._pack_animal("donkey", pos, vel, tamed, saddled, chest, items, props)

    def mule(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        tamed: bool = False,
        saddled: bool = False,
        chest: bool = False,
        items: Any = None,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Mule, the foal of a horse and a donkey; `chest=True` (or any `items`) adds its 15-slot chest."""
        return self._pack_animal("mule", pos, vel, tamed, saddled, chest, items, props)

    def llama(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        tamed: bool = False,
        strength: int = 3,
        color: Any = None,
        carpet: Optional[str] = None,
        chest: bool = False,
        items: Any = None,
        trader: bool = False,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Llama, or with `trader=True` a Trader Llama.

        `strength` 1..5 gives its chest 3 slots per point, `color` is `creamy`, `white`, `brown` or `gray` and
        `carpet` a wool carpet (`red_carpet`). Llamas spit back, follow each other when one is led, and cannot be
        steered or saddled.
        """
        props["llama_strength"] = max(1, min(5, int(strength)))
        if color is not None:
            props["llama_variant"] = _variant_index(color, _LLAMA_COLORS, "llama color")
        if carpet is not None:
            props["llama_carpet"] = str(carpet).split(":", 1)[-1]
        return self._pack_animal("trader_llama" if trader else "llama", pos, vel, tamed, False, chest, items, props)

    def bat(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        flying: bool = False,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Bat. It hangs from the block above until someone comes within 4 blocks, and never presses plates."""
        if flying:
            props["bat_flying"] = True
        return self.mob("bat", pos, vel=vel, **props)

    def camel(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        tamed: bool = False,
        saddled: bool = False,
        sitting: bool = False,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Camel (two seats, dash, 1.5-block step); `sitting=True` lowers its hitbox to 0.945 blocks."""
        if sitting:
            props["camel_sitting"] = True
        return self._equid("camel", pos, vel, tamed, saddled, props)

    def tadpole(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        age: int = 0,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Tadpole; it grows into a biome-dependent Frog at `age` 24000."""
        if age:
            props["tadpole_age"] = max(0, min(24000, int(age)))
        return self.mob("tadpole", pos, vel=vel, **props)

    def wandering_trader(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        despawn_ticks: Optional[int] = None,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Wandering Trader (drinks invisibility at night and milk by day). `despawn_ticks=48000` is the stay of a naturally
        spawned trader; without it the trader never leaves, like one from a spawn egg."""
        if despawn_ticks is not None:
            props["trader_despawn_ticks"] = max(0, int(despawn_ticks))
        return self.mob("wandering_trader", pos, vel=vel, **props)

    def lingering_potion(
        self,
        pos: Tuple[float, float, float],
        vel: Optional[Tuple[float, float, float]] = None,
        potion: str = "water",
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a thrown Lingering Potion entity."""
        v = (float(vel[0]), float(vel[1]), float(vel[2])) if vel is not None else (0.0, 0.0, 0.0)
        return self.add_entity("lingering_potion", pos, vel=v, potion=str(potion), **props)

    def firework_rocket(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        flight_duration: int = 1,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Firework Rocket entity."""
        return self.add_entity("firework_rocket", pos, vel=vel, flight_duration=int(flight_duration), **props)

    def wither_skull(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        charged: bool = False,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Wither Skull projectile (`charged=True` for blue high-blast skull)."""
        extra = dict(props)
        if charged:
            extra["charged"] = True
        return self.add_entity("wither_skull", pos, vel=vel, **extra)

    def experience_bottle(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a thrown Bottle o' Enchanting projectile."""
        return self.add_entity("experience_bottle", pos, vel=vel, **props)

    def emerald_block(self, x: int, y: int, z: int) -> "CircuitBuilder":
        """Place an Emerald Block (solid conductive beacon base & Note Block 'bit' instrument)."""
        return self.block(x, y, z, "emerald_block")

    def end_crystal(
        self,
        pos: Tuple[float, float, float],
        show_bottom: bool = True,
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn an End Crystal entity at `(x, y, z)`."""
        return self.add_entity("end_crystal", pos, vel=vel, show_bottom=bool(show_bottom), **props)

    def furnace_minecart(
        self,
        pos: Tuple[float, float, float],
        vel: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        axis: str = "east_west",
        fuel: int = 0,
        **props: Any,
    ) -> "CircuitBuilder":
        """Spawn a Furnace Minecart entity at `(x, y, z)`."""
        return self.add_entity("furnace_minecart", pos, vel=vel, axis=axis, fuel=int(fuel), **props)

    def auto_ports(
        self,
        *,
        replace: bool = False,
        include_containers: bool = False,
        include_dust: bool = False,
    ) -> "CircuitBuilder":
        """Auto-detect Input and Output ports from placed blocks and register them on this CircuitBuilder."""
        updated = auto_ports(
            self.to_dict(),
            replace=bool(replace),
            include_containers=bool(include_containers),
            include_dust=bool(include_dust),
        )
        self._inputs = list(updated.get("inputs") or [])
        self._outputs = list(updated.get("outputs") or [])
        return self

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
        if self._pending_block_ticks:
            out["pending_block_ticks"] = [copy.deepcopy(t) for t in self._pending_block_ticks]
        if self._pending_fluid_ticks:
            out["pending_fluid_ticks"] = [copy.deepcopy(t) for t in self._pending_fluid_ticks]
        if self._we_offset is not None:
            out["we_offset"] = list(self._we_offset)
        return out

    def to_dict(self) -> Dict[str, Any]:
        """Serialize the circuit (including optional `environment`, `entities`, and `inventories`) to a JSON-ready dict."""
        return self.build()


# =============================================================================
# WAVE 10 CIRCUIT COMPOSITION, TILING, BILL OF MATERIALS & SLIME CHUNK HELPERS
# =============================================================================

_BOM_SOLID_COLORS: Tuple[str, ...] = (
    "smooth_stone",
    "white_wool",
    "orange_wool",
    "magenta_wool",
    "light_blue_wool",
    "yellow_wool",
    "lime_wool",
    "pink_wool",
    "gray_wool",
    "light_gray_wool",
    "cyan_wool",
    "purple_wool",
    "blue_wool",
    "brown_wool",
    "green_wool",
    "red_wool",
    "black_wool",
)

_BOM_SKIP_TYPES = frozenset({"air", "cave_air", "void_air", "structure_void", "piston_head", "moving_piston", "b36"})


def _bom_max_stack(item_id: str) -> int:
    from .schematics import _max_stack_for_item

    return _max_stack_for_item(str(item_id).strip())


def _format_mc_stacks(count: int, max_stack: int) -> str:
    n = int(count)
    ms = max(1, int(max_stack))
    if ms == 1:
        return f"{n}x1"
    full, rem = divmod(n, ms)
    if full == 0:
        return str(rem)
    if rem == 0:
        return f"{full}x{ms}"
    return f"{full}x{ms} + {rem}"


def _bom_item_id_for_block(blk: Dict[str, Any]) -> Optional[str]:
    t = str(blk.get("type") or "").strip().lower()
    if not t or t in _BOM_SKIP_TYPES:
        return None
    props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
    raw_mc = blk.get("_mc_id") or props.get("_mc_id")
    if isinstance(raw_mc, str) and raw_mc.strip():
        clean = raw_mc.strip().lower()
        clean = clean.split(":", 1)[1] if ":" in clean else clean
        if clean in ("water_cauldron", "lava_cauldron", "powder_snow_cauldron"):
            return "cauldron"
        if clean.endswith("_wall_sign"):
            return clean.replace("_wall_sign", "_sign")
        if clean.endswith("_wall_hanging_sign"):
            return clean.replace("_wall_hanging_sign", "_hanging_sign")
        return clean
    if t == "solid":
        col = int(blk.get("color", 0))
        return _BOM_SOLID_COLORS[col % len(_BOM_SOLID_COLORS)]
    if t == "dust":
        return "redstone"
    if t == "torch":
        return "redstone_torch"
    if t == "lamp":
        return "redstone_lamp"
    if t == "slime":
        return "slime_block"
    if t == "honey":
        return "honey_block"
    if t == "top_slab":
        return "smooth_stone_slab"
    if t == "trapdoor":
        return "iron_trapdoor"
    if t == "button":
        return "oak_button" if blk.get("wood") else "stone_button"
    if t == "rail":
        rk = str(blk.get("kind") or "powered").lower()
        return {"powered": "powered_rail", "activator": "activator_rail", "detector": "detector_rail"}.get(rk, "rail")
    if t == "container":
        ck = str(blk.get("kind") or "barrel").lower()
        if ck in ("water_cauldron", "lava_cauldron", "powder_snow_cauldron"):
            return "cauldron"
        if ck == "shulker_box" and blk.get("color"):
            return f"{str(blk['color']).lower()}_shulker_box"
        if ck == "shelf":
            return "oak_shelf"
        return ck
    if t in ("water_cauldron", "lava_cauldron", "powder_snow_cauldron"):
        return "cauldron"
    if t.endswith("_wall_sign"):
        return t.replace("_wall_sign", "_sign")
    if t.endswith("_wall_hanging_sign"):
        return t.replace("_wall_hanging_sign", "_hanging_sign")
    return t


def _coerce_circuit_dict(obj: Any) -> Dict[str, Any]:
    if hasattr(obj, "to_dict") and callable(obj.to_dict):
        return obj.to_dict()
    if isinstance(obj, dict):
        return obj
    raise TypeError(f"Expected circuit dict or CircuitBuilder, got {type(obj).__name__}")


_ENTITY_LINK_FIELDS = (
    "passenger",
    "passenger2",
    "vehicle",
    *ENTITY_FIELDS["fields"]["entity"],
    *ENTITY_FIELDS["fields"]["entity_list"],
    *ENTITY_FIELDS["kind_fields"]["entity"],
)


def _append_entities_keeping_links(existing: List[Dict[str, Any]], incoming: Sequence[Any]) -> None:
    """Append copies of `incoming` entities to `existing`, keeping id links (riders, owners) inside each circuit.

    An entity without an `id` is addressed by its 1-based list position, which merging changes, so ids are
    written out (and made unique) whenever either side uses them.
    """
    added = [copy.deepcopy(e) for e in incoming if isinstance(e, dict)]
    if any(e.get(k) is not None for e in (*existing, *added) for k in ("id", *_ENTITY_LINK_FIELDS)):
        for idx, ent in enumerate(existing):
            ent.setdefault("id", idx + 1)
        base = max((int(e["id"]) for e in existing), default=0)
        new_ids: Dict[int, int] = {}
        for idx, ent in enumerate(added):
            new_ids.setdefault(int(ent["id"]) if ent.get("id") is not None else idx + 1, base + idx + 1)
            ent["id"] = base + idx + 1
        for ent in added:
            for key in _ENTITY_LINK_FIELDS:
                if ent.get(key) is None:
                    continue
                refs = ent[key] if isinstance(ent[key], list) else [ent[key]]
                # A link to an entity that is not in `incoming` must not hit one of `existing`.
                found = [new_ids[int(r)] for r in refs if int(r) in new_ids]
                if not found:
                    del ent[key]
                else:
                    ent[key] = found if isinstance(ent[key], list) else found[0]
    existing.extend(added)


def compose_circuits(
    base: Any,
    incoming: Any,
    offset: Tuple[int, int, int] = (0, 0, 0),
    name: Optional[str] = None,
) -> Dict[str, Any]:
    """Compose `incoming` onto `base` at integer `(dx, dy, dz)` offset (shifting blocks, ports, inventories, waterlogged coords & entities)."""
    base_d = _coerce_circuit_dict(base)
    inc_d = _coerce_circuit_dict(incoming)
    b = CircuitBuilder.from_dict(base_d)
    b.merge(inc_d, offset=offset)
    if name:
        b.name = str(name)
    return b.build()


def tile_circuit(
    circuit: Any,
    count: int = 2,
    stride: Tuple[int, int, int] = (0, 0, 1),
    name: Optional[str] = None,
) -> Dict[str, Any]:
    """Tile a circuit `count` times along `stride=(dx, dy, dz)`, disambiguating ports cleanly (`_1`, `_2`, ...)."""
    n = int(count)
    if n < 1:
        raise ValueError(f"tile_circuit count must be >= 1, got {count}")
    src = _coerce_circuit_dict(circuit)
    sx, sy, sz = int(stride[0]), int(stride[1]), int(stride[2])
    b = CircuitBuilder.from_dict(src)
    for i in range(1, n):
        b.merge(src, offset=(sx * i, sy * i, sz * i))
    b.name = str(name) if name else f"{src.get('name', 'circuit')}_x{n}"
    return b.build()


def circuit_bom(circuit: Any, by_layer: bool = True) -> Dict[str, Any]:
    """Compute Minecraft survival Bill of Materials (stack-aware 64/16/1 counts, Shulker Box count, container items, per-Y layers & Markdown table)."""
    c = _coerce_circuit_dict(circuit)
    blocks = c.get("blocks") or []

    # Build lookup so 2-block items (doors: upper+lower, beds: head+foot) don't double-count
    pos_map: Dict[Pos, Dict[str, Any]] = {}
    for b in blocks:
        pos = b.get("pos")
        if pos and len(pos) >= 3:
            pos_map[(int(pos[0]), int(pos[1]), int(pos[2]))] = b

    total_counts: Dict[str, int] = {}
    layer_counts: Dict[int, Dict[str, int]] = {}

    for pos, b in sorted(pos_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0])):
        item_id = _bom_item_id_for_block(b)
        if not item_id:
            continue
        props = b.get("props") if isinstance(b.get("props"), dict) else {}
        # Skip upper half of a 2-tall door if its lower half exists directly underneath
        if item_id.endswith("_door") and str(props.get("half", "")).lower() == "upper":
            below = pos_map.get((pos[0], pos[1] - 1, pos[2]))
            if below is not None and _bom_item_id_for_block(below) == item_id:
                continue
        # Skip head half of a 2-block bed if its foot half exists behind facing
        if item_id.endswith("_bed") and str(props.get("part", "")).lower() == "head":
            fac = str(props.get("facing", "north")).lower()
            dx, dz = _FACING_OFFSET.get(fac, (0, -1))
            foot = pos_map.get((pos[0] - dx, pos[1], pos[2] - dz))
            if foot is not None and _bom_item_id_for_block(foot) == item_id:
                continue
        total_counts[item_id] = total_counts.get(item_id, 0) + 1
        y = pos[1]
        if y not in layer_counts:
            layer_counts[y] = {}
        layer_counts[y][item_id] = layer_counts[y].get(item_id, 0) + 1

    def _build_rows(counts: Dict[str, int]) -> Tuple[List[Dict[str, Any]], int, int]:
        rows: List[Dict[str, Any]] = []
        tot_n = 0
        tot_st = 0
        for item_id, cnt in sorted(counts.items(), key=lambda kv: (-kv[1], kv[0])):
            ms = _bom_max_stack(item_id)
            st_cnt = math.ceil(cnt / ms)
            rows.append(
                {
                    "item": item_id,
                    "count": cnt,
                    "max_stack": ms,
                    "stacks": st_cnt,
                    "formatted": _format_mc_stacks(cnt, ms),
                }
            )
            tot_n += cnt
            tot_st += st_cnt
        return rows, tot_n, tot_st

    block_rows, total_blocks, total_stacks = _build_rows(total_counts)
    shulker_boxes = math.ceil(total_stacks / 27) if total_stacks > 0 else 0

    # Container inventory items (including recursively nested Shulker Box `contents`!)
    inv_counts: Dict[str, int] = {}

    def _accum_slots(slot_list: Any) -> None:
        if not isinstance(slot_list, list):
            return
        for st in slot_list:
            if not isinstance(st, dict):
                continue
            iid = str(st.get("item") or "").strip().lower()
            if ":" in iid:
                iid = iid.split(":", 1)[1]
            cnt = int(st.get("count", 0))
            if iid and cnt > 0:
                inv_counts[iid] = inv_counts.get(iid, 0) + cnt
            nested = st.get("contents")
            if isinstance(nested, list):
                _accum_slots(nested)
            elif isinstance(nested, dict) and isinstance(nested.get("slots"), list):
                _accum_slots(nested["slots"])

    for inv in c.get("inventories") or []:
        if isinstance(inv, dict):
            _accum_slots(inv.get("slots"))

    container_rows, total_container_items, container_stacks = _build_rows(inv_counts)
    combined_stacks = total_stacks + container_stacks
    total_shulker_boxes = math.ceil(combined_stacks / 27) if combined_stacks > 0 else 0

    layers_out: List[Dict[str, Any]] = []
    if by_layer:
        for y in sorted(layer_counts.keys()):
            l_rows, l_tot, l_st = _build_rows(layer_counts[y])
            layers_out.append({"y": y, "total_blocks": l_tot, "total_stacks": l_st, "items": l_rows})

    cname = str(c.get("name") or "circuit")
    md_lines: List[str] = [
        f"### Bill of Materials — `{cname}`",
        "",
        (
            f"**Total blocks:** {total_blocks} | **Unique types:** {len(block_rows)} | "
            f"**Stacks:** {total_stacks} | **Shulker Boxes (blocks):** {shulker_boxes}"
            + (
                f" | **Container items:** {total_container_items} ({container_stacks} stacks, {total_shulker_boxes} total Shulker Boxes)"
                if total_container_items > 0
                else ""
            )
        ),
        "",
        "| Block | Count | Stack Size | Stacks |",
        "| --- | ---: | ---: | ---: |",
    ]
    for row in block_rows:
        md_lines.append(f"| `{row['item']}` | {row['count']} | {row['max_stack']} | {row['formatted']} |")

    if container_rows:
        md_lines.extend(
            [
                "",
                "#### Container Items",
                "",
                "| Item | Count | Stack Size | Stacks |",
                "| --- | ---: | ---: | ---: |",
            ]
        )
        for row in container_rows:
            md_lines.append(f"| `{row['item']}` | {row['count']} | {row['max_stack']} | {row['formatted']} |")

    if by_layer and layers_out:
        md_lines.extend(["", "#### By Y Layer"])
        for layer in layers_out:
            summary_str = ", ".join(f"`{r['item']}` x{r['count']}" for r in layer["items"])
            md_lines.append(f"- **Y={layer['y']}** ({layer['total_blocks']} blocks): {summary_str}")

    out: Dict[str, Any] = {
        "name": cname,
        "total_blocks": total_blocks,
        "unique_blocks": len(block_rows),
        "total_stacks": total_stacks,
        "shulker_boxes": shulker_boxes,
        "items": block_rows,
        "container_items": container_rows,
        "total_container_items": total_container_items,
        "container_stacks": container_stacks,
        "total_shulker_boxes": total_shulker_boxes,
        "markdown": "\n".join(md_lines) + "\n",
    }
    if by_layer:
        out["layers"] = layers_out
    return out


def _to_i32(val: int) -> int:
    v = int(val) & 0xFFFFFFFF
    return v - 0x100000000 if v >= 0x80000000 else v


def _to_i64(val: int) -> int:
    v = int(val) & 0xFFFFFFFFFFFFFFFF
    return v - 0x10000000000000000 if v >= 0x8000000000000000 else v


def is_slime_chunk(cx: int, cz: int, seed: int = 0, version: str = "java_1_21_4") -> bool:
    """Exact Mojang Java (`WorldgenRandom.seedSlimeChunk`) & Bedrock MT19937 Slime Chunk test."""
    ver_s = str(version or "java_1_21_4").strip().lower()
    is_bedrock = ver_s.startswith("bedrock") or ver_s in ("mcbe", "pe", "be")
    cx_i = _to_i32(int(cx))
    cz_i = _to_i32(int(cz))
    if is_bedrock:
        # Bedrock Edition uses seed-independent MT19937 seeded by (cx * 0x1f1f1f1f) ^ cz
        s0 = (((cx_i & 0xFFFFFFFF) * 0x1F1F1F1F) & 0xFFFFFFFF) ^ (cz_i & 0xFFFFFFFF)
        mt = [0] * 624
        mt[0] = s0
        for i in range(1, 624):
            mt[i] = (1812433253 * (mt[i - 1] ^ (mt[i - 1] >> 30)) + i) & 0xFFFFFFFF
        y = (mt[0] & 0x80000000) | (mt[1] & 0x7FFFFFFF)
        x = mt[397] ^ (y >> 1) ^ (0x9908B0DF if (y & 1) else 0)
        x ^= x >> 11
        x ^= (x << 7) & 0x9D2C5680
        x ^= (x << 15) & 0xEFC60000
        x ^= x >> 18
        return (x % 10) == 0

    # Exact Mojang Java `WorldgenRandom.seedSlimeChunk(cx, cz, seed, 987234911L).nextInt(10) == 0`
    t1 = _to_i32(_to_i32(cx_i * cx_i) * 0x4C1906)
    t2 = _to_i32(cx_i * 0x5AC0DB)
    t3 = _to_i64(_to_i32(cz_i * cz_i) * 0x4307A7)
    t4 = _to_i32(cz_i * 0x5F24F)
    combined = _to_i64(int(seed) + t1 + t2 + t3 + t4) ^ 0x3AD8025F
    rng = ((combined & 0xFFFFFFFFFFFFFFFF) ^ 0x5DEECE66D) & ((1 << 48) - 1)
    while True:
        rng = (rng * 0x5DEECE66D + 0xB) & ((1 << 48) - 1)
        bits = rng >> 17
        r = bits % 10
        if _to_i32(bits - r + 9) >= 0:
            return r == 0


def find_slime_seeds(
    cx: int = 0,
    cz: int = 0,
    start_seed: int = 0,
    count: int = 5,
    version: str = "java_1_21_4",
) -> List[int]:
    """Find `count` Minecraft world seeds >= `start_seed` for which chunk `(cx, cz)` is a Slime Chunk."""
    n = max(0, int(count))
    if n == 0:
        return []
    ver_s = str(version or "java_1_21_4").strip().lower()
    is_bedrock = ver_s.startswith("bedrock") or ver_s in ("mcbe", "pe", "be")
    s0 = int(start_seed)
    if is_bedrock:
        return [s0 + i for i in range(n)] if is_slime_chunk(cx, cz, 0, version) else []
    found: List[int] = []
    cur = s0
    limit = s0 + max(100000, n * 1000)
    while len(found) < n and cur < limit:
        if is_slime_chunk(cx, cz, cur, version):
            found.append(cur)
        cur += 1
    return found


# =============================================================================
# WAVE 11 ERGONOMIC TRANSFORMS, BOM DIFF & COMPARATOR SIGNAL STRENGTH CALCULATOR
# =============================================================================

def rotate_circuit(circuit: Any, degrees: int = 90) -> Dict[str, Any]:
    """Rotate a circuit clockwise around +Y by `degrees` (0, 90, 180, or 270)."""
    deg = int(degrees)
    if deg % 90 != 0:
        raise ValueError(f"Invalid rotate_circuit degrees={degrees}: expected 0, 90, 180, or 270.")
    return transform_circuit_dict(_coerce_circuit_dict(circuit), rotate_y=(deg % 360))


def mirror_circuit(circuit: Any, axis: str = "x") -> Dict[str, Any]:
    """Mirror a circuit across `axis` ('x', 'y', 'z', or combinations such as 'xz')."""
    return transform_circuit_dict(_coerce_circuit_dict(circuit), mirror=str(axis))


def translate_circuit(circuit: Any, dx: int = 0, dy: int = 0, dz: int = 0) -> Dict[str, Any]:
    """Translate all blocks, ports, inventories, block_entities, waterlogged coords, and entities by `(dx, dy, dz)`."""
    return transform_circuit_dict(_coerce_circuit_dict(circuit), translate=(int(dx), int(dy), int(dz)))


def crop_circuit(
    circuit: Any,
    min_pos: Sequence[int],
    max_pos: Sequence[int],
    normalize_origin: bool = False,
) -> Dict[str, Any]:
    """Crop blocks, waterlogged coords, block_entities/inventories, entities, and ports/inputs/outputs to `[min_pos..max_pos]`.

    When `normalize_origin=True`, shifts the cropped result so its minimum bounding-box corner is `(0, 0, 0)`.
    """
    cmin = (
        min(int(min_pos[0]), int(max_pos[0])),
        min(int(min_pos[1]), int(max_pos[1])),
        min(int(min_pos[2]), int(max_pos[2])),
    )
    cmax = (
        max(int(min_pos[0]), int(max_pos[0])),
        max(int(min_pos[1]), int(max_pos[1])),
        max(int(min_pos[2]), int(max_pos[2])),
    )
    cropped = transform_circuit_dict(_coerce_circuit_dict(circuit), crop_bounds=(cmin, cmax))
    if normalize_origin:
        blocks = cropped.get("blocks") or []
        if blocks:
            ox = min(int(b["pos"][0]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3)
            oy = min(int(b["pos"][1]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3)
            oz = min(int(b["pos"][2]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3)
        else:
            ox, oy, oz = cmin
        if ox != 0 or oy != 0 or oz != 0:
            cropped = transform_circuit_dict(cropped, translate=(-ox, -oy, -oz))
    return cropped


def diff_bom(circuit_a: Any, circuit_b: Any) -> Dict[str, Any]:
    """Compute a survival Bill-of-Materials delta between `circuit_a` and `circuit_b`."""
    bom_a = circuit_bom(circuit_a, by_layer=False)
    bom_b = circuit_bom(circuit_b, by_layer=False)
    map_a = {r["item"]: r for r in bom_a["items"]}
    map_b = {r["item"]: r for r in bom_b["items"]}

    added: List[Dict[str, Any]] = []
    removed: List[Dict[str, Any]] = []
    changed: List[Dict[str, Any]] = []

    for item_id in sorted(set(map_a.keys()) | set(map_b.keys())):
        ra = map_a.get(item_id)
        rb = map_b.get(item_id)
        if ra is None and rb is not None:
            added.append(
                {
                    "item": item_id,
                    "count": int(rb["count"]),
                    "delta": int(rb["count"]),
                    "max_stack": int(rb["max_stack"]),
                    "stacks_delta": int(rb["stacks"]),
                }
            )
        elif rb is None and ra is not None:
            removed.append(
                {
                    "item": item_id,
                    "count": int(ra["count"]),
                    "delta": -int(ra["count"]),
                    "max_stack": int(ra["max_stack"]),
                    "stacks_delta": -int(ra["stacks"]),
                }
            )
        elif ra is not None and rb is not None and int(ra["count"]) != int(rb["count"]):
            changed.append(
                {
                    "item": item_id,
                    "before": int(ra["count"]),
                    "after": int(rb["count"]),
                    "delta": int(rb["count"]) - int(ra["count"]),
                    "max_stack": int(rb["max_stack"]),
                    "stacks_before": int(ra["stacks"]),
                    "stacks_after": int(rb["stacks"]),
                    "stacks_delta": int(rb["stacks"]) - int(ra["stacks"]),
                }
            )

    net_block_delta = int(bom_b["total_blocks"]) - int(bom_a["total_blocks"])
    net_stack_delta = int(bom_b["total_stacks"]) - int(bom_a["total_stacks"])
    shulker_boxes_delta = int(bom_b["shulker_boxes"]) - int(bom_a["shulker_boxes"])

    md_lines: List[str] = [
        f"### BOM Diff — `{bom_a['name']}` -> `{bom_b['name']}`",
        "",
        (
            f"**Blocks:** {bom_a['total_blocks']} -> {bom_b['total_blocks']} ({net_block_delta:+d}) | "
            f"**Stacks:** {bom_a['total_stacks']} -> {bom_b['total_stacks']} ({net_stack_delta:+d}) | "
            f"**Shulker Boxes:** {bom_a['shulker_boxes']} -> {bom_b['shulker_boxes']} ({shulker_boxes_delta:+d})"
        ),
        "",
    ]
    if added or removed or changed:
        md_lines.extend(
            [
                "| Item | Before | After | Delta | Stacks Delta |",
                "| --- | ---: | ---: | ---: | ---: |",
            ]
        )
        for row in added:
            md_lines.append(f"| `{row['item']}` | 0 | {row['count']} | +{row['count']} | +{row['stacks_delta']} |")
        for row in changed:
            md_lines.append(
                f"| `{row['item']}` | {row['before']} | {row['after']} | {row['delta']:+d} | {row['stacks_delta']:+d} |"
            )
        for row in removed:
            md_lines.append(f"| `{row['item']}` | {row['count']} | 0 | {row['delta']:+d} | {row['stacks_delta']:+d} |")
    else:
        md_lines.append("_No material differences between the two circuits._")

    return {
        "circuit_a": bom_a["name"],
        "circuit_b": bom_b["name"],
        "total_blocks_a": int(bom_a["total_blocks"]),
        "total_blocks_b": int(bom_b["total_blocks"]),
        "added": added,
        "removed": removed,
        "changed": changed,
        "net_block_delta": net_block_delta,
        "net_stack_delta": net_stack_delta,
        "shulker_boxes_delta": shulker_boxes_delta,
        "markdown": "\n".join(md_lines) + "\n",
    }


def items_for_signal_strength(
    ss: int,
    slots: int = 27,
    max_stack: int = 64,
    item: str = "minecraft:redstone",
) -> Dict[str, Any]:
    """Compute exact minimum items & slot entries for Mojang comparator signal strength `ss` (0..15).

    Uses Mojang's exact `AbstractContainerMenu.getRedstoneSignalFromContainer` inverse formula:
        `ss = 0` -> 0 items
        `ss >= 1` -> `max(1, ceil((ss - 1) * slots * max_stack / 14))` (verified against exact IEEE-754 floor).
    Returns `{signal_strength, total_items, slots, slot_entries}` ready for `CircuitBuilder.set_inventory(...)`.
    """
    target_ss = int(ss)
    if target_ss < 0 or target_ss > 15:
        raise ValueError(f"Invalid signal strength {ss}: must be in 0..15.")
    n_slots = int(slots)
    if n_slots < 1:
        raise ValueError(f"Invalid slots={slots}: must be >= 1.")
    ms = int(max_stack)
    if ms < 1 or ms > 64:
        raise ValueError(f"Invalid max_stack={max_stack}: must be in 1..64.")
    item_str = str(item or "minecraft:redstone")

    def _pack(total: int) -> List[Dict[str, Any]]:
        entries: List[Dict[str, Any]] = []
        rem = total
        slot_idx = 0
        while rem > 0 and slot_idx < n_slots:
            take = min(rem, ms)
            entries.append({"slot": slot_idx, "item": item_str, "count": take, "max_stack": ms})
            rem -= take
            slot_idx += 1
        return entries

    def _mojang_ss(entries: List[Dict[str, Any]]) -> int:
        if not entries:
            return 0
        fill_sum = sum(float(st["count"]) / float(ms) for st in entries)
        if fill_sum <= 0.0:
            return 0
        return min(15, int(math.floor((fill_sum / float(n_slots)) * 14.0)) + 1)

    if target_ss == 0:
        return {
            "signal_strength": 0,
            "total_items": 0,
            "slots": n_slots,
            "slot_entries": [],
        }

    capacity = n_slots * ms
    total_items = 1 if target_ss == 1 else max(1, ((target_ss - 1) * capacity + 13) // 14)
    total_items = min(total_items, capacity)
    slot_entries = _pack(total_items)
    actual_ss = _mojang_ss(slot_entries)

    # Guard IEEE-754 boundary rounding (e.g. fill_sum/slots*14 == (ss-1) - 1e-16)
    while actual_ss < target_ss and total_items < capacity:
        total_items += 1
        slot_entries = _pack(total_items)
        actual_ss = _mojang_ss(slot_entries)

    return {
        "signal_strength": actual_ss,
        "total_items": total_items,
        "slots": n_slots,
        "slot_entries": slot_entries,
    }


# =============================================================================
# WAVE 12 BLOCK/ENTITY SEARCH (`find_blocks`) & AUTOMATIC PORT DETECTION (`auto_ports`)
# =============================================================================

def _normalize_search_bounds(bounds: Any) -> Optional[Tuple[Tuple[int, int, int], Tuple[int, int, int]]]:
    if bounds is None:
        return None
    if isinstance(bounds, dict):
        bmin = bounds.get("min")
        bmax = bounds.get("max")
        if bmin is None or bmax is None or len(bmin) < 3 or len(bmax) < 3:
            raise ValueError(f"Invalid bounds dict: {bounds!r}")
    elif isinstance(bounds, (list, tuple)) and len(bounds) == 2:
        bmin, bmax = bounds[0], bounds[1]
        if len(bmin) < 3 or len(bmax) < 3:
            raise ValueError(f"Invalid bounds tuple: {bounds!r}")
    else:
        raise ValueError(f"Invalid bounds: {bounds!r}; expected ((x0,y0,z0), (x1,y1,z1)) or {{'min':..., 'max':...}}")
    lo = (min(int(bmin[0]), int(bmax[0])), min(int(bmin[1]), int(bmax[1])), min(int(bmin[2]), int(bmax[2])))
    hi = (max(int(bmin[0]), int(bmax[0])), max(int(bmin[1]), int(bmax[1])), max(int(bmin[2]), int(bmax[2])))
    return lo, hi


def _strip_mc_prefix(s: str) -> str:
    low = str(s).strip().lower()
    return low.split(":", 1)[1] if ":" in low else low


def _match_kind_patterns(candidates: Sequence[str], patterns: Optional[Sequence[str]]) -> bool:
    if not patterns:
        return True
    clean_cands = [_strip_mc_prefix(c) for c in candidates if c]
    if not clean_cands:
        return False
    for pat in patterns:
        p = _strip_mc_prefix(pat)
        has_glob = any(ch in p for ch in ("*", "?", "["))
        for c in clean_cands:
            if has_glob:
                if fnmatch.fnmatchcase(c, p):
                    return True
            elif c == p:
                return True
    return False


def _match_prop_value(actual: Any, expected: Any) -> bool:
    if actual == expected:
        return True
    if actual is None:
        return False
    if isinstance(expected, bool):
        if isinstance(actual, str):
            return (actual.strip().lower() == "true") == expected
        return bool(actual) == expected
    if isinstance(actual, bool):
        if isinstance(expected, str):
            return actual == (expected.strip().lower() == "true")
        return actual == bool(expected)
    if isinstance(expected, (int, float)) and not isinstance(expected, bool):
        try:
            return float(actual) == float(expected)
        except (TypeError, ValueError):
            return False
    return str(actual).strip().lower() == str(expected).strip().lower()


def _matches_props_subset(obj: Dict[str, Any], req_props: Optional[Dict[str, Any]]) -> bool:
    if not req_props:
        return True
    nested = obj.get("props") if isinstance(obj.get("props"), dict) else {}
    for k, expected in req_props.items():
        if k in obj:
            actual = obj[k]
        elif k in nested:
            actual = nested[k]
        else:
            return False
        if not _match_prop_value(actual, expected):
            return False
    return True


def find_blocks(
    circuit: Any,
    kind: Optional[Any] = None,
    *,
    props: Optional[Dict[str, Any]] = None,
    bounds: Optional[Any] = None,
    predicate: Optional[Callable[[Dict[str, Any]], Any]] = None,
    include_entities: bool = False,
) -> Dict[str, Any]:
    """Query blocks (and optionally entities) in a circuit by kind/glob, property subset, 3D bounds, or Python predicate.

    `kind` matches against `type`, `_mc_id`, or `container.kind` (supporting exact match, list/set of kinds,
    or `fnmatch` globs such as `'*piston*'` or `'*chest*'`).
    Returns `{count, matches: [{pos, type, mc_id, kind, state}], types_found, bounds, entity_matches}`.
    """
    c = _coerce_circuit_dict(circuit)
    if kind is None:
        patterns: Optional[List[str]] = None
    elif isinstance(kind, str):
        patterns = [kind] if kind.strip() else None
    elif isinstance(kind, (list, tuple, set, frozenset)):
        patterns = [str(k) for k in kind if str(k).strip()]
        if not patterns:
            patterns = None
    else:
        raise TypeError(f"find_blocks 'kind' must be str, sequence of str, or None; got {type(kind).__name__}")

    norm_bounds = _normalize_search_bounds(bounds)
    matches: List[Dict[str, Any]] = []
    types_seen: Set[str] = set()
    xs: List[int] = []
    ys: List[int] = []
    zs: List[int] = []

    for blk in c.get("blocks") or []:
        if not isinstance(blk, dict):
            continue
        pos = blk.get("pos")
        if not pos or len(pos) < 3:
            continue
        px, py, pz = int(pos[0]), int(pos[1]), int(pos[2])
        if norm_bounds is not None:
            (x0, y0, z0), (x1, y1, z1) = norm_bounds
            if not (x0 <= px <= x1 and y0 <= py <= y1 and z0 <= pz <= z1):
                continue
        btype = _strip_mc_prefix(str(blk.get("type") or ""))
        blk_props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        raw_mc = blk.get("_mc_id") or blk_props.get("_mc_id") or ""
        mc_id = _strip_mc_prefix(str(raw_mc)) if raw_mc else ""
        ckind = _strip_mc_prefix(str(blk.get("kind") or "")) if blk.get("kind") else ""

        if not _match_kind_patterns((btype, mc_id, ckind), patterns):
            continue
        if not _matches_props_subset(blk, props):
            continue
        if predicate is not None and not bool(predicate(blk)):
            continue

        eff_mc = mc_id or (ckind if btype == "container" and ckind else btype)
        state = {k: v for k, v in blk.items() if k != "pos"}
        matches.append(
            {
                "pos": [px, py, pz],
                "type": btype,
                "mc_id": eff_mc,
                "kind": ckind if ckind else None,
                "state": state,
            }
        )
        types_seen.add(eff_mc)
        xs.append(px)
        ys.append(py)
        zs.append(pz)

    matches.sort(key=lambda m: (m["pos"][1], m["pos"][2], m["pos"][0]))
    found_bounds: Optional[Dict[str, List[int]]] = (
        {"min": [min(xs), min(ys), min(zs)], "max": [max(xs), max(ys), max(zs)]} if matches else None
    )

    entity_matches: List[Dict[str, Any]] = []
    if include_entities:
        for ent in c.get("entities") or []:
            if not isinstance(ent, dict):
                continue
            epos = ent.get("pos")
            if epos and len(epos) >= 3 and norm_bounds is not None:
                (x0, y0, z0), (x1, y1, z1) = norm_bounds
                ex, ey, ez = float(epos[0]), float(epos[1]), float(epos[2])
                if not (x0 <= ex <= x1 + 1.0 and y0 <= ey <= y1 + 1.0 and z0 <= ez <= z1 + 1.0):
                    continue
            etype = _strip_mc_prefix(str(ent.get("type") or ""))
            emob = _strip_mc_prefix(str(ent.get("mob") or "")) if ent.get("mob") else ""
            eitem = _strip_mc_prefix(str(ent.get("item") or "")) if isinstance(ent.get("item"), str) else ""
            if not _match_kind_patterns((etype, emob, eitem), patterns):
                continue
            if not _matches_props_subset(ent, props):
                continue
            if predicate is not None:
                try:
                    if not bool(predicate(ent)):
                        continue
                except Exception:
                    continue
            entity_matches.append(copy.deepcopy(ent))

    return {
        "count": len(matches),
        "matches": matches,
        "types_found": sorted(types_seen),
        "bounds": found_bounds,
        "entity_matches": entity_matches,
    }


_AUTO_PORT_CONTAINER_TYPES = frozenset(
    {
        "hopper",
        "dropper",
        "dispenser",
        "brewing_stand",
        "chiseled_bookshelf",
        "jukebox",
        "decorated_pot",
        "beehive",
        "bee_nest",
    }
)


def auto_ports(
    circuit: Any,
    *,
    replace: bool = False,
    include_containers: bool = False,
    include_dust: bool = False,
) -> Dict[str, Any]:
    """Auto-detect Input & Output ports on a circuit without duplicating existing port positions when `replace=False`.

    Inputs detected: `lever`, `button`, `lectern` (analog), pressure plates, `target` (analog), `daylight_detector` (analog).
    Outputs detected: `lamp`, `copper_bulb`, `note_block`, and optionally containers (`include_containers=True`) or `dust` (`include_dust=True`).
    """
    c = copy.deepcopy(_coerce_circuit_dict(circuit))
    inputs: List[Dict[str, Any]] = [] if replace else [dict(p) for p in (c.get("inputs") or []) if isinstance(p, dict)]
    outputs: List[Dict[str, Any]] = [] if replace else [dict(p) for p in (c.get("outputs") or []) if isinstance(p, dict)]

    in_pos_set: Set[Tuple[int, int, int]] = {
        (int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))
        for p in inputs
        if p.get("pos") and len(p["pos"]) >= 3
    }
    out_pos_set: Set[Tuple[int, int, int]] = {
        (int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))
        for p in outputs
        if p.get("pos") and len(p["pos"]) >= 3
    }
    used_in_names: Set[str] = {str(p.get("name") or "") for p in inputs}
    used_out_names: Set[str] = {str(p.get("name") or "") for p in outputs}

    in_counter = 0
    out_counter = 0

    def _next_in_name() -> str:
        nonlocal in_counter
        while True:
            cand = chr(ord("A") + in_counter) if in_counter < 26 else f"IN{in_counter}"
            in_counter += 1
            if cand not in used_in_names:
                used_in_names.add(cand)
                return cand

    def _next_out_name() -> str:
        nonlocal out_counter
        while True:
            cand = "Y" if out_counter == 0 else f"Y{out_counter}"
            out_counter += 1
            if cand not in used_out_names:
                used_out_names.add(cand)
                return cand

    sorted_blocks = sorted(
        [b for b in (c.get("blocks") or []) if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3],
        key=lambda b: (int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2])),
    )

    for b in sorted_blocks:
        pos_t = (int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2]))
        btype = _strip_mc_prefix(str(b.get("type") or ""))
        ckind = _strip_mc_prefix(str(b.get("kind") or "")) if b.get("kind") else ""

        # Input port detection
        in_kind: Optional[str] = None
        if btype in ("lever", "button") or btype.endswith("_button"):
            in_kind = "digital"
        elif btype == "lectern" or (btype == "container" and ckind == "lectern"):
            in_kind = "analog"
        elif btype in ("light_weighted_pressure_plate", "heavy_weighted_pressure_plate"):
            in_kind = "analog"
        elif btype in ("oak_pressure_plate", "stone_pressure_plate") or btype.endswith("_pressure_plate"):
            in_kind = "digital"
        elif btype in ("target", "daylight_detector"):
            in_kind = "analog"

        if in_kind is not None:
            if pos_t not in in_pos_set:
                inputs.append({"name": _next_in_name(), "pos": list(pos_t), "kind": in_kind})
                in_pos_set.add(pos_t)
            continue

        # Output port detection
        out_kind: Optional[str] = None
        if btype in ("lamp", "copper_bulb", "note_block"):
            out_kind = "digital"
        elif include_containers and (
            (btype == "container" and ckind != "lectern") or btype in _AUTO_PORT_CONTAINER_TYPES
        ):
            out_kind = "analog"
        elif include_dust and btype == "dust":
            out_kind = "analog"

        if out_kind is not None and pos_t not in out_pos_set and pos_t not in in_pos_set:
            outputs.append({"name": _next_out_name(), "pos": list(pos_t), "kind": out_kind})
            out_pos_set.add(pos_t)

    c["inputs"] = inputs
    c["outputs"] = outputs
    return c


# =============================================================================
# WAVE 14 MINIMAL INCREMENTAL `.mcfunction` DIFF PATCH EXPORTER
# =============================================================================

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
    """Emit minimal `.mcfunction` commands transforming `circuit_a` into `circuit_b`.

    Emits commands ONLY for:
      - `-removed` blocks -> `setblock`/`fill ... minecraft:air` (dependent blocks cleared before support blocks)
      - `+added` & `~modified` blocks -> `setblock`/`fill ... <blockstate>[<snbt>]` (structural before dependent)
      - When `compress_fill=True`: applies 3D greedy cuboid `/fill` compression with `<= 32,768`-block chunking
        for removed blocks and NBT-free structural placements.
      - When `data_merge=True` (with `include_nbt=True`): emits `data merge block ~x ~y ~z <snbt>` when ONLY
        BlockEntity/container NBT changed (and separates `setblock` + `data merge block` for new/changed BE blocks).
      - When `include_entities=True`: emits `summon` commands for newly added entities present in `circuit_b`.
      - When `remove_entities=True`: emits targeted `execute positioned ~x ~y ~z run kill @e[type=...,distance=..0.5,limit=1]`
        commands for entities present in `circuit_a` that were deleted in `circuit_b`.
    Unchanged blocks emit zero commands.
    """
    from .export import (
        DEPENDENT_TYPES,
        _greedy_fill_boxes,
        _nbt_to_snbt,
        _split_fill_box,
        blocks_by_pos,
        to_minecraft_blockstate,
    )
    from .schematics import (
        NbtTag,
        _collect_block_entities_nbt,
        _nest_linked_riders,
        _serialize_entity_nbt,
        _sync_blockstate_for_export,
    )

    ca = _coerce_circuit_dict(circuit_a)
    cb = _coerce_circuit_dict(circuit_b)
    ox, oy, oz = int(origin[0]), int(origin[1]), int(origin[2])

    def _index_circuit(c: Dict[str, Any]) -> Tuple[
        Dict[Pos, Dict[str, Any]],
        Set[Pos],
        Dict[Pos, Dict[str, Any]],
        Dict[Pos, str],
    ]:
        non_air = [
            b
            for b in (c.get("blocks") or [])
            if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3 and str(b.get("type") or "air") != "air"
        ]
        bmap: Dict[Pos, Dict[str, Any]] = blocks_by_pos(non_air)
        wl: Set[Pos] = {
            (int(p[0]), int(p[1]), int(p[2]))
            for p in (c.get("waterlogged") or [])
            if p and len(p) >= 3
        }
        for pt, b in bmap.items():
            if b.get("waterlogged") is True or (
                isinstance(b.get("props"), dict) and str(b["props"].get("waterlogged", "")).lower() == "true"
            ):
                wl.add(pt)
        invs: Dict[Pos, Dict[str, Any]] = {}
        for iv in c.get("inventories") or []:
            ip = iv.get("pos")
            if ip and len(ip) >= 3:
                invs[(int(ip[0]), int(ip[1]), int(ip[2]))] = iv
        snbt_map: Dict[Pos, str] = {}
        if include_nbt:
            for rel_pos, te_comp in _collect_block_entities_nbt(c, bmap, 0, 0, 0):
                te_body = {
                    k: v
                    for k, v in te_comp.items()
                    if k not in ("id", "Id", "x", "y", "z", "Pos")
                }
                if te_body:
                    snbt_map[rel_pos] = _nbt_to_snbt(te_body)
        return bmap, wl, invs, snbt_map

    map_a, wl_a, inv_a, snbt_a = _index_circuit(ca)
    map_b, wl_b, inv_b, snbt_b = _index_circuit(cb)

    def _effective_cmd_spec(
        pos: Pos,
        bmap: Dict[Pos, Dict[str, Any]],
        wl: Set[Pos],
        invs: Dict[Pos, Dict[str, Any]],
        snbts: Dict[Pos, str],
    ) -> Optional[Tuple[str, str]]:
        blk = bmap.get(pos)
        if blk is None:
            return None
        eff_b = _sync_blockstate_for_export(blk, invs.get(pos))
        if "pos" not in eff_b:
            eff_b = {**eff_b, "pos": [pos[0], pos[1], pos[2]]}
        state = to_minecraft_blockstate(eff_b, waterlogged=(pos in wl), by_pos=bmap)
        snbt = snbts.get(pos, "") if include_nbt else ""
        return state, snbt

    removed_dep: List[Pos] = []
    removed_struct: List[Pos] = []
    place_struct: List[Tuple[Pos, str, str]] = []
    place_dep: List[Tuple[Pos, str, str]] = []
    merge_cmds: List[Tuple[Pos, str]] = []

    use_dm = bool(data_merge) and bool(include_nbt)
    n_add = n_rem = n_mod = n_unch = 0
    for pos in sorted(set(map_a.keys()) | set(map_b.keys()), key=lambda p: (p[1], p[2], p[0])):
        spec_a = _effective_cmd_spec(pos, map_a, wl_a, inv_a, snbt_a)
        spec_b = _effective_cmd_spec(pos, map_b, wl_b, inv_b, snbt_b)
        if spec_a is None and spec_b is not None:
            n_add += 1
            b_type = str(map_b[pos].get("type") or "")
            if use_dm:
                if b_type in DEPENDENT_TYPES:
                    place_dep.append((pos, spec_b[0], ""))
                else:
                    place_struct.append((pos, spec_b[0], ""))
                if spec_b[1]:
                    merge_cmds.append((pos, spec_b[1]))
            else:
                if b_type in DEPENDENT_TYPES:
                    place_dep.append((pos, spec_b[0], spec_b[1]))
                else:
                    place_struct.append((pos, spec_b[0], spec_b[1]))
        elif spec_b is None and spec_a is not None:
            n_rem += 1
            a_type = str(map_a[pos].get("type") or "")
            if a_type in DEPENDENT_TYPES:
                removed_dep.append(pos)
            else:
                removed_struct.append(pos)
        elif spec_a is not None and spec_b is not None:
            if spec_a != spec_b:
                n_mod += 1
                if use_dm and spec_a[0] == spec_b[0]:
                    # Only BlockEntity / container NBT changed!
                    if spec_b[1]:
                        merge_cmds.append((pos, spec_b[1]))
                    elif pos in inv_a and pos not in inv_b:
                        merge_cmds.append((pos, "{Items:[]}"))
                    else:
                        b_type = str(map_b[pos].get("type") or "")
                        if b_type in DEPENDENT_TYPES:
                            place_dep.append((pos, spec_b[0], ""))
                        else:
                            place_struct.append((pos, spec_b[0], ""))
                elif use_dm:
                    b_type = str(map_b[pos].get("type") or "")
                    if b_type in DEPENDENT_TYPES:
                        place_dep.append((pos, spec_b[0], ""))
                    else:
                        place_struct.append((pos, spec_b[0], ""))
                    if spec_b[1]:
                        merge_cmds.append((pos, spec_b[1]))
                else:
                    b_type = str(map_b[pos].get("type") or "")
                    if b_type in DEPENDENT_TYPES:
                        place_dep.append((pos, spec_b[0], spec_b[1]))
                    else:
                        place_struct.append((pos, spec_b[0], spec_b[1]))
            else:
                n_unch += 1

    summon_lines: List[str] = []
    kill_lines: List[str] = []
    if include_entities or remove_entities:
        def _ent_sig_and_cmds(ent: Dict[str, Any]) -> Tuple[Tuple[str, Tuple[float, float, float], str], str, List[str]]:
            ent_comp = _serialize_entity_nbt(ent, offset=(-float(ox), -float(oy), -float(oz)))
            id_tag = ent_comp.get("id")
            mc_ent_id = str(id_tag.value if isinstance(id_tag, NbtTag) else id_tag or "minecraft:armor_stand")
            pos_raw = ent.get("pos") or [0.5, 0.0, 0.5]
            px, py, pz = float(pos_raw[0]), float(pos_raw[1]), float(pos_raw[2])
            ent_body = {k: v for k, v in ent_comp.items() if k not in ("id", "Id", "Pos")}
            snbt_str = _nbt_to_snbt(ent_body) if ent_body else ""
            sig = (mc_ent_id, (round(px, 4), round(py, 4), round(pz, 4)), snbt_str)
            snbt_part = f" {snbt_str}" if snbt_str else ""
            summon_cmd = f"summon {mc_ent_id} ~{ox + px:g} ~{oy + py:g} ~{oz + pz:g}{snbt_part}"
            kill_cmds = [
                f"execute positioned ~{ox + px:g} ~{oy + py:g} ~{oz + pz:g} "
                f"run kill @e[type={mc_ent_id},distance=..0.5,limit=1]"
            ]
            if ent.get("linked_riders"):
                # Killing a vehicle only dismounts its riders.
                for rider in ent["passengers"]:
                    kill_cmds.extend(_ent_sig_and_cmds(rider)[2])
            return sig, summon_cmd, kill_cmds

        a_ent_buckets: Dict[Tuple[str, Tuple[float, float, float], str], List[List[str]]] = {}
        for ea in _nest_linked_riders(ca.get("entities")):
            sig_a, _, kills_a = _ent_sig_and_cmds(ea)
            a_ent_buckets.setdefault(sig_a, []).append(kills_a)
        for eb in _nest_linked_riders(cb.get("entities")):
            sig_b, summon_b, _ = _ent_sig_and_cmds(eb)
            bucket = a_ent_buckets.get(sig_b)
            if bucket:
                bucket.pop()
            elif include_entities:
                summon_lines.append(summon_b)
        if remove_entities:
            for rem_kills in a_ent_buckets.values():
                for kills in rem_kills:
                    kill_lines.extend(kills)

    name_a = str(ca.get("name") or "circuit_a")
    name_b = str(cb.get("name") or "circuit_b")
    lines: List[str] = [
        f"# RSEngineMC diff patch: {name_a} -> {name_b}",
        f"# Changes: +{n_add} added, -{n_rem} removed, ~{n_mod} modified ({n_unch} unchanged)",
    ]

    def _emit_compressed_grid(grid: Dict[Pos, str]) -> None:
        for (x0, y0, z0), (x1, y1, z1), st in _greedy_fill_boxes(grid):
            for (sx0, sy0, sz0), (sx1, sy1, sz1) in _split_fill_box(x0, y0, z0, x1, y1, z1):
                if sx0 == sx1 and sy0 == sy1 and sz0 == sz1:
                    lines.append(f"setblock ~{ox + sx0} ~{oy + sy0} ~{oz + sz0} {st}")
                else:
                    lines.append(
                        f"fill ~{ox + sx0} ~{oy + sy0} ~{oz + sz0} ~{ox + sx1} ~{oy + sy1} ~{oz + sz1} {st}"
                    )

    if compress_fill:
        if removed_dep:
            _emit_compressed_grid({p: "minecraft:air" for p in removed_dep})
        if removed_struct:
            _emit_compressed_grid({p: "minecraft:air" for p in removed_struct})
        struct_mergeable: Dict[Pos, str] = {}
        struct_nbt: List[Tuple[Pos, str, str]] = []
        for pos, state, snbt in place_struct:
            if snbt:
                struct_nbt.append((pos, state, snbt))
            else:
                struct_mergeable[pos] = state
        if struct_mergeable:
            _emit_compressed_grid(struct_mergeable)
        for (rx, ry, rz), state, snbt in struct_nbt:
            lines.append(f"setblock ~{ox + rx} ~{oy + ry} ~{oz + rz} {state}{snbt}")
    else:
        for rx, ry, rz in removed_dep:
            lines.append(f"setblock ~{ox + rx} ~{oy + ry} ~{oz + rz} minecraft:air")
        for rx, ry, rz in removed_struct:
            lines.append(f"setblock ~{ox + rx} ~{oy + ry} ~{oz + rz} minecraft:air")
        for (rx, ry, rz), state, snbt in place_struct:
            lines.append(f"setblock ~{ox + rx} ~{oy + ry} ~{oz + rz} {state}{snbt}")

    for (rx, ry, rz), state, snbt in place_dep:
        lines.append(f"setblock ~{ox + rx} ~{oy + ry} ~{oz + rz} {state}{snbt}")
    for (rx, ry, rz), snbt in merge_cmds:
        lines.append(f"data merge block ~{ox + rx} ~{oy + ry} ~{oz + rz} {snbt}")
    lines.extend(kill_lines)
    lines.extend(summon_lines)

    return "\n".join(lines) + "\n"


def apply_mcfunction_patch(
    circuit: Any,
    patch_text: str,
    origin: Tuple[int, int, int] = (0, 0, 0),
) -> Dict[str, Any]:
    """Apply `.mcfunction` patch commands (`setblock`, `fill`, `data merge block`, `summon`, `execute positioned`) onto a deep copy of `circuit`.

    Closes the loop with `diff_mcfunction_patch`:
    `apply_mcfunction_patch(A, diff_mcfunction_patch(A, B, origin=O), origin=O)` reproduces `B`!
    """
    from .schematics import (
        _MCFUNC_MAX_FILL_VOLUME,
        _extract_inventory_from_nbt,
        _mcfunc_block_matches_filter,
        _mcfunc_parse_block_spec,
        _mcfunc_parse_coord,
        _mcfunc_read_token,
        _mcfunc_skip_ws,
        _link_nested_riders,
        _nest_linked_riders,
        _parse_entity_nbt,
        from_minecraft_blockstate,
        parse_snbt_prefix,
    )

    base = copy.deepcopy(_coerce_circuit_dict(circuit))
    ox, oy, oz = int(origin[0]), int(origin[1]), int(origin[2])

    block_map: Dict[Pos, Dict[str, Any]] = {}
    wl_set: Set[Pos] = {
        (int(p[0]), int(p[1]), int(p[2]))
        for p in (base.get("waterlogged") or [])
        if p and len(p) >= 3
    }
    for b in base.get("blocks") or []:
        bp = b.get("pos")
        if bp and len(bp) >= 3:
            pt = (int(bp[0]), int(bp[1]), int(bp[2]))
            blk = dict(b)
            if isinstance(blk.get("props"), dict):
                blk["props"] = dict(blk["props"])
            blk["pos"] = [pt[0], pt[1], pt[2]]
            block_map[pt] = blk
            if blk.get("waterlogged") is True or (
                isinstance(blk.get("props"), dict) and str(blk["props"].get("waterlogged", "")).lower() == "true"
            ):
                wl_set.add(pt)

    inv_map: Dict[Pos, Dict[str, Any]] = {}
    for iv in base.get("inventories") or []:
        ip = iv.get("pos")
        if ip and len(ip) >= 3:
            pt = (int(ip[0]), int(ip[1]), int(ip[2]))
            inv_map[pt] = {**copy.deepcopy(iv), "pos": [pt[0], pt[1], pt[2]]}

    entities: List[Dict[str, Any]] = _nest_linked_riders(base.get("entities"))

    def _place(pos: Pos, tpl: Optional[Dict[str, Any]], snbt_dict: Optional[Dict[str, Any]]) -> None:
        if tpl is None:
            block_map.pop(pos, None)
            inv_map.pop(pos, None)
            wl_set.discard(pos)
            return
        blk = dict(tpl)
        if isinstance(blk.get("props"), dict):
            blk["props"] = dict(blk["props"])
        blk["pos"] = [pos[0], pos[1], pos[2]]
        block_map[pos] = blk
        if blk.get("waterlogged") is True:
            wl_set.add(pos)
        else:
            wl_set.discard(pos)
        inv_map.pop(pos, None)
        if isinstance(snbt_dict, dict):
            inv = _extract_inventory_from_nbt(snbt_dict, blk)
            if inv is not None:
                inv_map[pos] = {"pos": [pos[0], pos[1], pos[2]], **inv}

    for raw_line in str(patch_text or "").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("/"):
            line = line[1:].lstrip()
            if not line:
                continue

        verb, idx = _mcfunc_read_token(line, 0)
        verb_low = verb.lower()
        exec_ox = exec_oy = exec_oz = 0.0
        if verb_low == "execute":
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
                    break
            if not found_run:
                continue

        if verb_low == "setblock":
            tx, idx = _mcfunc_read_token(line, idx)
            ty, idx = _mcfunc_read_token(line, idx)
            tz, idx = _mcfunc_read_token(line, idx)
            xv, x_rel = _mcfunc_parse_coord(tx, as_float=True)
            yv, y_rel = _mcfunc_parse_coord(ty, as_float=True)
            zv, z_rel = _mcfunc_parse_coord(tz, as_float=True)
            x = int(math.floor((exec_ox + float(xv)) if x_rel else float(xv))) - ox
            y = int(math.floor((exec_oy + float(yv)) if y_rel else float(yv))) - oy
            z = int(math.floor((exec_oz + float(zv)) if z_rel else float(zv))) - oz
            block_id, bprops, snbt_dict, idx = _mcfunc_parse_block_spec(line, idx)
            mode_tok, idx = _mcfunc_read_token(line, idx)
            mode = mode_tok.lower() if mode_tok else "replace"
            pos = (x, y, z)
            if mode == "keep" and pos in block_map:
                continue
            tpl = from_minecraft_blockstate(block_id, bprops)
            _place(pos, tpl, snbt_dict)

        elif verb_low == "fill":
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
            ax = int(math.floor((exec_ox + float(axv)) if ax_rel else float(axv))) - ox
            ay = int(math.floor((exec_oy + float(ayv)) if ay_rel else float(ayv))) - oy
            az = int(math.floor((exec_oz + float(azv)) if az_rel else float(azv))) - oz
            bx = int(math.floor((exec_ox + float(bxv)) if bx_rel else float(bxv))) - ox
            by = int(math.floor((exec_oy + float(byv)) if by_rel else float(byv))) - oy
            bz = int(math.floor((exec_oz + float(bzv)) if bz_rel else float(bzv))) - oz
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
            if tpl is None and mode in ("replace", "destroy") and filter_id is None:
                to_del = [
                    p
                    for p in block_map.keys()
                    if (x0 <= p[0] <= x1) and (y0 <= p[1] <= y1) and (z0 <= p[2] <= z1)
                ]
                for p in to_del:
                    _place(p, None, None)
                continue
            for fy in range(y0, y1 + 1):
                for fz in range(z0, z1 + 1):
                    for fx in range(x0, x1 + 1):
                        pos = (fx, fy, fz)
                        if mode == "keep":
                            if pos in block_map:
                                continue
                            _place(pos, tpl, snbt_dict)
                        elif mode == "outline":
                            if (fx in (x0, x1)) or (fy in (y0, y1)) or (fz in (z0, z1)):
                                _place(pos, tpl, snbt_dict)
                        elif mode == "hollow":
                            if (fx in (x0, x1)) or (fy in (y0, y1)) or (fz in (z0, z1)):
                                _place(pos, tpl, snbt_dict)
                            else:
                                _place(pos, None, None)
                        elif mode == "replace" and filter_id is not None:
                            if _mcfunc_block_matches_filter(block_map.get(pos), filter_id, filter_props):
                                _place(pos, tpl, snbt_dict)
                        else:
                            _place(pos, tpl, snbt_dict)

        elif verb_low == "data":
            sub1, idx = _mcfunc_read_token(line, idx)
            sub2, idx = _mcfunc_read_token(line, idx)
            if sub1.lower() == "merge" and sub2.lower() == "block":
                tx, idx = _mcfunc_read_token(line, idx)
                ty, idx = _mcfunc_read_token(line, idx)
                tz, idx = _mcfunc_read_token(line, idx)
                xv, x_rel = _mcfunc_parse_coord(tx, as_float=True)
                yv, y_rel = _mcfunc_parse_coord(ty, as_float=True)
                zv, z_rel = _mcfunc_parse_coord(tz, as_float=True)
                x = int(math.floor((exec_ox + float(xv)) if x_rel else float(xv))) - ox
                y = int(math.floor((exec_oy + float(yv)) if y_rel else float(yv))) - oy
                z = int(math.floor((exec_oz + float(zv)) if z_rel else float(zv))) - oz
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
                                if isinstance(blk.get("items"), int):
                                    blk["items"] = 0

        elif verb_low == "summon":
            ent_id, idx = _mcfunc_read_token(line, idx)
            if not ent_id:
                continue
            idx = _mcfunc_skip_ws(line, idx)
            ex, ey, ez = exec_ox - float(ox), exec_oy - float(oy), exec_oz - float(oz)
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
                    ex = ((exec_ox + float(ex_v)) if ex_rel else float(ex_v)) - float(ox)
                    ey = ((exec_oy + float(ey_v)) if ey_rel else float(ey_v)) - float(oy)
                    ez = ((exec_oz + float(ez_v)) if ez_rel else float(ez_v)) - float(oz)
                    idx = _mcfunc_skip_ws(line, idx)
                    if idx < len(line) and line[idx] == "{":
                        parsed_e, idx = parse_snbt_prefix(line, idx)
                        if isinstance(parsed_e, dict):
                            ent_snbt = parsed_e
            ent_nbt = dict(ent_snbt)
            ent_nbt["id"] = ent_id
            ent_nbt["Pos"] = [ex + float(ox), ey + float(oy), ez + float(oz)]
            parsed_ent = _parse_entity_nbt(ent_nbt, origin_offset=(-float(ox), -float(oy), -float(oz)))
            if parsed_ent is not None:
                entities.append(parsed_ent)

        elif verb_low == "kill":
            sel_tok, idx = _mcfunc_read_token(line, idx)
            if sel_tok.startswith("@e"):
                from .schematics import NbtTag, _serialize_entity_nbt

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
                tx_k = float(sel_args["x"]) - float(ox) if "x" in sel_args else (exec_ox - float(ox))
                ty_k = float(sel_args["y"]) - float(oy) if "y" in sel_args else (exec_oy - float(oy))
                tz_k = float(sel_args["z"]) - float(oz) if "z" in sel_args else (exec_oz - float(oz))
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
                        if e_item.get("linked_riders"):
                            kept_entities.extend(e_item["passengers"])
                    else:
                        kept_entities.append(e_item)
                entities = kept_entities

        elif verb_low == "clone":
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
            ax = int(math.floor((exec_ox + float(axv)) if ax_rel else float(axv))) - ox
            ay = int(math.floor((exec_oy + float(ayv)) if ay_rel else float(ayv))) - oy
            az = int(math.floor((exec_oz + float(azv)) if az_rel else float(azv))) - oz
            bx = int(math.floor((exec_ox + float(bxv)) if bx_rel else float(bxv))) - ox
            by = int(math.floor((exec_oy + float(byv)) if by_rel else float(byv))) - oy
            bz = int(math.floor((exec_oz + float(bzv)) if bz_rel else float(bzv))) - oz
            dst_x = int(math.floor((exec_ox + float(dxv)) if dx_rel else float(dxv))) - ox
            dst_y = int(math.floor((exec_oy + float(dyv)) if dy_rel else float(dyv))) - oy
            dst_z = int(math.floor((exec_oz + float(dzv)) if dz_rel else float(dzv))) - oz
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

            snapshot = []
            for sy in range(sy0, sy1 + 1):
                for sz in range(sz0, sz1 + 1):
                    for sx in range(sx0, sx1 + 1):
                        src_p = (sx, sy, sz)
                        dst_p = (dst_x + (sx - sx0), dst_y + (sy - sy0), dst_z + (sz - sz0))
                        src_b = block_map.get(src_p)
                        src_iv = inv_map.get(src_p)
                        src_wl = src_p in wl_set
                        snapshot.append(
                            (
                                src_p,
                                dst_p,
                                copy.deepcopy(src_b) if src_b is not None else None,
                                copy.deepcopy(src_iv) if src_iv is not None else None,
                                src_wl,
                            )
                        )
            if clone_mode == "move":
                for src_p, _dst_p, b_copy, _iv_copy, _src_wl in snapshot:
                    if mask_mode == "masked" and b_copy is None:
                        continue
                    if mask_mode == "filtered" and filter_id_c is not None:
                        if not _mcfunc_block_matches_filter(b_copy, filter_id_c, filter_props_c):
                            continue
                    _place(src_p, None, None)
            for _src_p, dst_p, b_copy, iv_copy, src_wl in snapshot:
                if mask_mode == "masked" and b_copy is None:
                    continue
                if mask_mode == "filtered" and filter_id_c is not None:
                    if not _mcfunc_block_matches_filter(b_copy, filter_id_c, filter_props_c):
                        continue
                if b_copy is None:
                    _place(dst_p, None, None)
                else:
                    b_copy["pos"] = [dst_p[0], dst_p[1], dst_p[2]]
                    block_map[dst_p] = b_copy
                    if src_wl:
                        wl_set.add(dst_p)
                    else:
                        wl_set.discard(dst_p)
                    if iv_copy is not None:
                        iv_copy["pos"] = [dst_p[0], dst_p[1], dst_p[2]]
                        inv_map[dst_p] = iv_copy
                    else:
                        inv_map.pop(dst_p, None)

    base["blocks"] = [
        blk for _, blk in sorted(block_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0]))
    ]
    if inv_map:
        base["inventories"] = [
            inv for _, inv in sorted(inv_map.items(), key=lambda kv: (kv[0][1], kv[0][2], kv[0][0]))
        ]
    else:
        base.pop("inventories", None)
    if wl_set:
        base["waterlogged"] = sorted([x, y, z] for (x, y, z) in wl_set)
    else:
        base.pop("waterlogged", None)
    if entities:
        base["entities"] = _link_nested_riders(entities)
    else:
        base.pop("entities", None)
    for pk in ("inputs", "outputs"):
        if isinstance(base.get(pk), list):
            base[pk] = [
                pt
                for pt in base[pk]
                if not (
                    isinstance(pt, dict)
                    and isinstance(pt.get("pos"), (list, tuple))
                    and len(pt["pos"]) >= 3
                    and (int(pt["pos"][0]), int(pt["pos"][1]), int(pt["pos"][2])) not in block_map
                )
            ]
    return base


# =============================================================================
# WAVE 16 PALETTE SWAP (`replace_blocks`), ORIGIN NORMALIZATION (`normalize_origin`),
# & EXHAUSTIVE PROPAGATION-DELAY MATRIX (`measure_propagation_matrix`)
# =============================================================================

_PROP_FAMILY_SUFFIXES: Tuple[Tuple[str, Tuple[str, ...]], ...] = (
    ("_stairs", ("facing", "half", "shape", "waterlogged")),
    ("_slab", ("type", "waterlogged")),
    ("_trapdoor", ("facing", "half", "open", "powered", "waterlogged")),
    ("_door", ("facing", "half", "hinge", "open", "powered")),
    ("_fence_gate", ("facing", "in_wall", "open", "powered")),
    ("_button", ("face", "facing", "powered")),
    ("_pressure_plate", ("powered", "power")),
    ("_wall", ("east", "north", "south", "up", "west", "waterlogged")),
    ("_fence", ("east", "north", "south", "west", "waterlogged")),
    ("_pane", ("east", "north", "south", "west", "waterlogged")),
    ("_bars", ("east", "north", "south", "west", "waterlogged")),
    ("_hanging_sign", ("attached", "rotation", "facing", "waterlogged")),
    ("_sign", ("rotation", "facing", "waterlogged")),
    ("_banner", ("rotation", "facing")),
    ("_bed", ("facing", "occupied", "part")),
    ("_glazed_terracotta", ("facing",)),
    ("_log", ("axis",)),
    ("_wood", ("axis",)),
    ("_stem", ("axis", "age", "facing")),
    ("_hyphae", ("axis",)),
    ("_pillar", ("axis",)),
    ("_campfire", ("facing", "lit", "signal_fire", "waterlogged")),
    ("_lantern", ("hanging", "waterlogged")),
    ("_shulker_box", ("facing",)),
    ("_shelf", ("facing", "powered", "side_chain", "waterlogged")),
    ("_copper_chest", ("facing", "type", "waterlogged")),
    ("_copper_bulb", ("lit", "powered")),
    ("_lightning_rod", ("facing", "powered", "waterlogged")),
    ("_amethyst_bud", ("facing", "waterlogged")),
    ("_candle", ("candles", "lit", "waterlogged")),
    ("_rail", ("shape", "powered", "waterlogged")),
    ("_ore", ("lit",)),
)

_EXACT_ALLOWED_PROPS: Dict[str, Tuple[str, ...]] = {
    "campfire": ("facing", "lit", "signal_fire", "waterlogged"),
    "soul_campfire": ("facing", "lit", "signal_fire", "waterlogged"),
    "lantern": ("hanging", "waterlogged"),
    "soul_lantern": ("hanging", "waterlogged"),
    "piston": ("facing", "extended"),
    "sticky_piston": ("facing", "extended"),
    "observer": ("facing", "powered"),
    "repeater": ("facing", "delay", "locked", "powered"),
    "comparator": ("facing", "mode", "powered"),
    "hopper": ("facing", "enabled"),
    "dropper": ("facing", "triggered"),
    "dispenser": ("facing", "triggered"),
    "chest": ("facing", "type", "waterlogged"),
    "trapped_chest": ("facing", "type", "waterlogged"),
    "copper_chest": ("facing", "type", "waterlogged"),
    "barrel": ("facing", "open"),
    "furnace": ("facing", "lit"),
    "blast_furnace": ("facing", "lit"),
    "smoker": ("facing", "lit"),
    "lectern": ("facing", "has_book", "powered"),
    "crafter": ("orientation", "crafting", "triggered"),
    "composter": ("level",),
    "lever": ("face", "facing", "powered"),
    "redstone_lamp": ("lit",),
    "copper_bulb": ("lit", "powered"),
    "redstone_torch": ("lit",),
    "redstone_wall_torch": ("facing", "lit"),
    "redstone_wire": ("power", "north", "south", "east", "west"),
    "note_block": ("instrument", "note", "powered"),
    "rail": ("shape", "waterlogged"),
    "target": ("power",),
    "daylight_detector": ("inverted", "power"),
    "sculk_sensor": ("power", "sculk_sensor_phase", "waterlogged"),
    "calibrated_sculk_sensor": ("facing", "power", "sculk_sensor_phase", "waterlogged"),
    "tripwire": ("attached", "disarmed", "powered", "north", "south", "east", "west"),
    "tripwire_hook": ("attached", "facing", "powered"),
    "end_portal_frame": ("eye", "facing"),
    "amethyst_cluster": ("facing", "waterlogged"),
    "pointed_dripstone": ("thickness", "vertical_direction", "waterlogged"),
    "snow": ("layers",),
    "hay_block": ("axis",),
    "bone_block": ("axis",),
    "basalt": ("axis",),
    "polished_basalt": ("axis",),
    "deepslate": ("axis",),
    "nether_portal": ("axis",),
    "lightning_rod": ("facing", "powered", "waterlogged"),
    "creaking_heart": ("axis", "creaking_heart_state", "natural"),
    "pale_hanging_moss": ("tip",),
    "trial_spawner": ("ominous", "trial_spawner_state"),
    "vault": ("facing", "ominous", "vault_state"),
    "scaffolding": ("bottom", "distance", "waterlogged"),
    "anvil": ("facing",),
    "chipped_anvil": ("facing",),
    "damaged_anvil": ("facing",),
    "bell": ("attachment", "facing", "powered"),
    "respawn_anchor": ("charges",),
    "turtle_egg": ("eggs", "hatch"),
    "sea_pickle": ("pickles", "waterlogged"),
    "water": ("level",),
    "lava": ("level",),
    "bubble_column": ("drag",),
    "fire": ("age",),
    "chain": ("axis", "waterlogged"),
    "end_rod": ("facing",),
    "ladder": ("facing", "waterlogged"),
}


def _compatible_mc_props(old_short: str, old_props: Dict[str, str], new_short: str) -> Dict[str, str]:
    """Filter `old_props` to only properties compatible with target block `new_short`."""
    if not old_props:
        return {}
    allowed: Optional[Tuple[str, ...]] = _EXACT_ALLOWED_PROPS.get(new_short)
    if allowed is None:
        for sfx, keys in _PROP_FAMILY_SUFFIXES:
            if new_short.endswith(sfx):
                allowed = keys
                break
    if allowed is None:
        # Unknown/plain full-cube block (e.g. stone, wool, concrete, planks, moss_block) -> no directional/slab/waterlog props
        if old_short == new_short:
            return dict(old_props)
        return {}
    allowed_set = set(allowed)
    return {k: v for k, v in old_props.items() if k in allowed_set}


def replace_blocks(
    circuit: Any,
    mapping_or_old: Any,
    new_type: Optional[str] = None,
    *,
    bounds: Optional[Any] = None,
    preserve_props: bool = True,
) -> Dict[str, Any]:
    """Bounded or whole-circuit palette swap preserving compatible props, inventories, entities, ports & pending ticks.

    Accepts either:
      - `replace_blocks(circuit, {"stone": "deepslate", "white_wool": "red_wool"}, bounds=...)`
      - `replace_blocks(circuit, "stone", "deepslate", bounds=...)`
    """
    from .export import to_minecraft_blockstate
    from .schematics import from_minecraft_blockstate, parse_blockstate_string

    if isinstance(mapping_or_old, dict):
        if new_type is not None:
            raise ValueError("Pass either a mapping dict OR (old_type, new_type), not both.")
        raw_map = mapping_or_old
    elif isinstance(mapping_or_old, str):
        if new_type is None:
            raise ValueError("replace_blocks(circuit, old_type, new_type) requires new_type when old_type is a str.")
        raw_map = {mapping_or_old: str(new_type)}
    else:
        raise TypeError(f"replace_blocks expects mapping dict or str, got {type(mapping_or_old).__name__}")

    exact_map: Dict[str, str] = {}
    glob_rules: List[Tuple[str, str]] = []
    for k, v in raw_map.items():
        ks = _strip_mc_prefix(str(k))
        vs = _strip_mc_prefix(str(v))
        if not ks or not vs:
            continue
        if any(ch in ks for ch in ("*", "?", "[")):
            glob_rules.append((ks, vs))
        else:
            exact_map[ks] = vs

    out = copy.deepcopy(_coerce_circuit_dict(circuit))
    if not exact_map and not glob_rules:
        return out

    norm_bounds = _normalize_search_bounds(bounds)

    def _in_bounds(px: int, py: int, pz: int) -> bool:
        if norm_bounds is None:
            return True
        (x0, y0, z0), (x1, y1, z1) = norm_bounds
        return x0 <= px <= x1 and y0 <= py <= y1 and z0 <= pz <= z1

    def _lookup_target(cands: Sequence[str]) -> Optional[str]:
        for c_id in cands:
            if c_id and c_id in exact_map:
                return exact_map[c_id]
        for pat, tgt in glob_rules:
            for c_id in cands:
                if c_id and fnmatch.fnmatchcase(c_id, pat):
                    return tgt
        return None

    wl_set: Set[Pos] = {
        (int(p[0]), int(p[1]), int(p[2]))
        for p in (out.get("waterlogged") or [])
        if isinstance(p, (list, tuple)) and len(p) >= 3
    }
    for b in out.get("blocks") or []:
        bp = b.get("pos")
        if bp and len(bp) >= 3:
            pt = (int(bp[0]), int(bp[1]), int(bp[2]))
            if b.get("waterlogged") is True or (
                isinstance(b.get("props"), dict) and str(b["props"].get("waterlogged", "")).lower() == "true"
            ):
                wl_set.add(pt)

    replaced_pos_to_new: Dict[Pos, str] = {}
    removed_positions: Set[Pos] = set()
    new_blocks: List[Dict[str, Any]] = []

    for blk in out.get("blocks") or []:
        if not isinstance(blk, dict):
            continue
        bp = blk.get("pos")
        if not bp or len(bp) < 3:
            new_blocks.append(blk)
            continue
        px, py, pz = int(bp[0]), int(bp[1]), int(bp[2])
        pt = (px, py, pz)
        if not _in_bounds(px, py, pz):
            new_blocks.append(blk)
            continue

        btype = _strip_mc_prefix(str(blk.get("type") or ""))
        blk_props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        raw_mc = blk.get("_mc_id") or blk_props.get("_mc_id") or ""
        mc_id = _strip_mc_prefix(str(raw_mc)) if raw_mc else ""
        ckind = _strip_mc_prefix(str(blk.get("kind") or "")) if btype == "container" and blk.get("kind") else ""
        mc_state_str = to_minecraft_blockstate(blk, waterlogged=(pt in wl_set))
        mc_name_full, mc_props = parse_blockstate_string(mc_state_str)
        mc_short = _strip_mc_prefix(mc_name_full)

        target_id = _lookup_target((mc_id, ckind, btype, mc_short))
        if target_id is None:
            new_blocks.append(blk)
            continue

        if target_id in ("air", "cave_air", "void_air"):
            removed_positions.add(pt)
            wl_set.discard(pt)
            continue

        compat_props = _compatible_mc_props(mc_short, mc_props, target_id) if preserve_props else {}
        rebuilt = from_minecraft_blockstate(target_id, compat_props)
        if rebuilt is None:
            removed_positions.add(pt)
            wl_set.discard(pt)
            continue
        rebuilt["pos"] = [px, py, pz]
        _sync_mc_id_fields(rebuilt)
        if rebuilt.get("waterlogged") is True:
            wl_set.add(pt)
        else:
            wl_set.discard(pt)
        replaced_pos_to_new[pt] = target_id
        new_blocks.append(rebuilt)

    out["blocks"] = new_blocks

    if wl_set:
        out["waterlogged"] = sorted([x, y, z] for (x, y, z) in wl_set)
    else:
        out.pop("waterlogged", None)

    if removed_positions:
        for be_key in ("inventories", "block_entities"):
            if isinstance(out.get(be_key), list):
                kept_be = [
                    iv
                    for iv in out[be_key]
                    if not (
                        isinstance(iv, dict)
                        and isinstance(iv.get("pos"), (list, tuple))
                        and len(iv["pos"]) >= 3
                        and (int(iv["pos"][0]), int(iv["pos"][1]), int(iv["pos"][2])) in removed_positions
                    )
                ]
                if kept_be:
                    out[be_key] = kept_be
                else:
                    out.pop(be_key, None)

    if isinstance(out.get("pending_block_ticks"), list):
        new_pbt: List[Dict[str, Any]] = []
        for tick in out["pending_block_ticks"]:
            if not isinstance(tick, dict):
                continue
            tp = tick.get("pos")
            if isinstance(tp, (list, tuple)) and len(tp) >= 3:
                tpt = (int(tp[0]), int(tp[1]), int(tp[2]))
                if tpt in removed_positions:
                    continue
                if tpt in replaced_pos_to_new:
                    nt = copy.deepcopy(tick)
                    nt["block"] = replaced_pos_to_new[tpt]
                    new_pbt.append(nt)
                    continue
            new_pbt.append(tick)
        if new_pbt:
            out["pending_block_ticks"] = new_pbt
        else:
            out.pop("pending_block_ticks", None)

    return out


def normalize_origin(
    circuit: Any,
    target: Sequence[int] = (0, 0, 0),
) -> Dict[str, Any]:
    """Translate a circuit's bounding-box min corner to `target` (default `(0, 0, 0)`),
    shifting blocks, inventories, waterlogged coords, entities, ports, pending ticks, regions,
    and updating `we_offset` so world placement (`local_pos + we_offset`) remains invariant.
    """
    c = _coerce_circuit_dict(circuit)
    tx, ty, tz = int(target[0]), int(target[1]), int(target[2])

    blocks = [b for b in (c.get("blocks") or []) if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3]
    entities = [e for e in (c.get("entities") or []) if isinstance(e, dict) and e.get("pos") and len(e["pos"]) >= 3]
    if blocks:
        min_x = min(int(b["pos"][0]) for b in blocks)
        min_y = min(int(b["pos"][1]) for b in blocks)
        min_z = min(int(b["pos"][2]) for b in blocks)
    elif entities:
        min_x = math.floor(min(float(e["pos"][0]) for e in entities))
        min_y = math.floor(min(float(e["pos"][1]) for e in entities))
        min_z = math.floor(min(float(e["pos"][2]) for e in entities))
    else:
        min_x = min_y = min_z = 0

    dx, dy, dz = tx - min_x, ty - min_y, tz - min_z
    out = transform_circuit_dict(c, translate=(dx, dy, dz))

    # Update `we_offset` so `we_offset' + local_pos' == we_offset + local_pos`
    raw_old_off = c.get("we_offset")
    has_old_off = isinstance(raw_old_off, (list, tuple)) and len(raw_old_off) >= 3
    old_ox, old_oy, old_oz = (
        (int(raw_old_off[0]), int(raw_old_off[1]), int(raw_old_off[2])) if has_old_off else (0, 0, 0)
    )
    new_off = [old_ox - dx, old_oy - dy, old_oz - dz]
    if has_old_off or any(v != 0 for v in new_off):
        out["we_offset"] = new_off
    else:
        out.pop("we_offset", None)

    return out


def measure_propagation_matrix(
    engine: Any,
    circuit: Any,
    *,
    max_inputs: int = 6,
    settle_ticks: int = 32,
    version: Optional[str] = None,
    transition_matrix: bool = False,
    analog_levels: Optional[Sequence[int]] = None,
    custom_vectors: Optional[Sequence[Dict[str, int]]] = None,
) -> Dict[str, Any]:
    """Exhaustively simulate input combinations on `circuit`, measuring steady-state truth table,
    exact per-vector propagation settle latency (`settle_gt`), critical path, and combinational hazards.

    Wave 17 extensions:
      - `transition_matrix=True`: measures true single-bit rising/falling edge delays (`t_PLH`, `t_PHL`,
        max rising/falling settle GT, transition hazard count) across all adjacent Hamming-1 input pairs.
      - `analog_levels`: sequence of signal strengths (e.g. `(0, 5, 10, 15)`) swept for `analog` inputs.
      - `custom_vectors`: explicit list of `{port: val}` input dicts to simulate instead of full cartesian sweep.
    """
    c = _coerce_circuit_dict(circuit)
    in_ports = [p for p in (c.get("inputs") or []) if isinstance(p, dict) and p.get("name")]
    out_ports = [p for p in (c.get("outputs") or []) if isinstance(p, dict) and p.get("name")]

    n_in = len(in_ports)
    max_in = max(0, int(max_inputs))
    if custom_vectors is None and n_in > max_in:
        raise ValueError(
            f"Circuit '{c.get('name', 'circuit')}' has {n_in} input ports, exceeding max_inputs={max_in}."
        )

    settle_t = max(1, int(settle_ticks))
    in_names = [str(p["name"]) for p in in_ports]
    out_names = [str(p["name"]) for p in out_ports]
    eff_ver = str(version or c.get("version") or "java_1_21_4")

    norm_analog: Optional[Tuple[int, ...]] = None
    if analog_levels is not None:
        al_list = [max(0, min(15, int(v))) for v in analog_levels]
        if not al_list:
            raise ValueError("analog_levels must be a non-empty sequence of integers (0..15).")
        norm_analog = tuple(al_list)

    input_vectors_to_run: List[Dict[str, int]] = []
    if custom_vectors is not None:
        for raw_vec in custom_vectors:
            if not isinstance(raw_vec, dict):
                raise ValueError(f"Each custom_vectors entry must be a dict, got {type(raw_vec).__name__}")
            in_map: Dict[str, int] = {pname: int(raw_vec.get(pname, 0)) for pname in in_names}
            for k, v in raw_vec.items():
                sk = str(k)
                if sk not in in_map:
                    in_map[sk] = int(v)
                    in_names.append(sk)
            input_vectors_to_run.append(in_map)
    else:
        domains: List[Tuple[int, ...]] = []
        for p in in_ports:
            is_an = str(p.get("kind") or "").lower() == "analog"
            if is_an:
                domains.append(norm_analog if norm_analog is not None else (0, 15))
            else:
                domains.append((0, 1))
        for vals in itertools.product(*domains):
            input_vectors_to_run.append({str(p["name"]): int(val) for p, val in zip(in_ports, vals)})

    vectors: List[Dict[str, Any]] = []
    for in_map in input_vectors_to_run:
        sim = engine.simulate(
            c,
            ticks=settle_t,
            inputs=in_map,
            record_frames=True,
            version=version,
        )
        frames = sim.get("frames") or []
        final_outputs: Dict[str, int] = {}
        raw_fin = frames[-1].get("outputs") if frames else sim.get("outputs")
        if isinstance(raw_fin, dict):
            for k, v in raw_fin.items():
                final_outputs[str(k)] = int(v)
        for oname in out_names:
            final_outputs.setdefault(oname, 0)

        eval_out_names = list(out_names) if out_names else sorted(final_outputs.keys())
        per_out_settle: Dict[str, int] = {}
        hazards: List[Dict[str, Any]] = []
        vec_settle_gt = 0

        for oname in eval_out_names:
            if frames:
                series = [int((f.get("outputs") or {}).get(oname, 0)) for f in frames]
                gts = [int(f.get("gt", idx)) for idx, f in enumerate(frames)]
            else:
                series = [final_outputs.get(oname, 0)]
                gts = [0]

            fin_v = series[-1]
            last_diff_idx = -1
            for idx_s in range(len(series) - 1, -1, -1):
                if series[idx_s] != fin_v:
                    last_diff_idx = idx_s
                    break
            if last_diff_idx >= 0 and last_diff_idx + 1 < len(gts):
                p_settle = gts[last_diff_idx + 1]
            else:
                p_settle = 0
            per_out_settle[oname] = p_settle
            if p_settle > vec_settle_gt:
                vec_settle_gt = p_settle

            transitions: List[Dict[str, int]] = []
            for idx_s in range(1, len(series)):
                if series[idx_s] != series[idx_s - 1]:
                    transitions.append(
                        {"gt": gts[idx_s], "from": series[idx_s - 1], "to": series[idx_s]}
                    )
            if len(transitions) >= 2:
                if series[0] == 0 and fin_v == 0:
                    h_kind = "static_0"
                elif series[0] > 0 and fin_v > 0:
                    h_kind = "static_1"
                else:
                    h_kind = "dynamic"
                hazards.append(
                    {
                        "port": oname,
                        "kind": h_kind,
                        "transition_count": len(transitions),
                        "transitions": transitions,
                    }
                )

        vectors.append(
            {
                "inputs": in_map,
                "outputs": final_outputs,
                "settle_gt": vec_settle_gt,
                "per_output_settle_gt": per_out_settle,
                "quiescent": bool(sim.get("quiescent", True)),
                "hazards": hazards,
            }
        )

    all_settles = [int(v["settle_gt"]) for v in vectors]
    pos_settles = [s for s in all_settles if s > 0]
    critical_path_gt = max(all_settles) if all_settles else 0
    min_latency_gt = min(pos_settles) if pos_settles else 0
    glitch_vectors = sum(1 for v in vectors if v["hazards"])

    # Optional Wave 17 single-bit Hamming-1 transition matrix (t_PLH / t_PHL / edge hazards)
    tm_payload: Optional[Dict[str, Any]] = None
    if transition_matrix:
        trans_rows: List[Dict[str, Any]] = []
        per_out_tplh: Dict[str, int] = {o: 0 for o in out_names}
        per_out_tphl: Dict[str, int] = {o: 0 for o in out_names}
        max_rising = 0
        max_falling = 0
        tr_haz_vectors = 0
        tr_haz_events = 0

        # Deduplicate vector input tuples preserving order
        uniq_vecs: List[Dict[str, int]] = []
        seen_keys: Set[Tuple[int, ...]] = set()
        for vm in input_vectors_to_run:
            key = tuple(int(vm.get(k, 0)) for k in in_names)
            if key not in seen_keys:
                seen_keys.add(key)
                uniq_vecs.append(vm)

        flip_tick = max(2, settle_t)
        total_tr_ticks = flip_tick + settle_t

        for va in uniq_vecs:
            for vb in uniq_vecs:
                diff_ports = [k for k in in_names if int(va.get(k, 0)) != int(vb.get(k, 0))]
                if len(diff_ports) != 1:
                    continue
                ch_p = diff_ports[0]
                v_from = int(va.get(ch_p, 0))
                v_to = int(vb.get(ch_p, 0))
                sim_tr = engine.simulate(
                    c,
                    ticks=total_tr_ticks,
                    inputs=va,
                    schedule=[{"tick": flip_tick, "port": ch_p, "value": v_to}],
                    record_frames=True,
                    version=version,
                )
                tr_frames = sim_tr.get("frames") or []
                base_idx = max(0, min(len(tr_frames) - 1, flip_tick - 1)) if tr_frames else 0
                post_frames = tr_frames[base_idx:] if tr_frames else []
                before_outs: Dict[str, int] = {}
                after_outs: Dict[str, int] = {}
                if post_frames:
                    raw_b = post_frames[0].get("outputs") or {}
                    raw_a = post_frames[-1].get("outputs") or {}
                    for k, v in raw_b.items():
                        before_outs[str(k)] = int(v)
                    for k, v in raw_a.items():
                        after_outs[str(k)] = int(v)
                else:
                    raw_a = sim_tr.get("outputs") or {}
                    for k, v in raw_a.items():
                        before_outs[str(k)] = int(v)
                        after_outs[str(k)] = int(v)
                eval_outs_tr = list(out_names) if out_names else sorted(set(before_outs.keys()) | set(after_outs.keys()))
                for oname in eval_outs_tr:
                    before_outs.setdefault(oname, 0)
                    after_outs.setdefault(oname, 0)

                per_out_edge_settle: Dict[str, int] = {}
                per_out_edge_kind: Dict[str, str] = {}
                edge_hazards: List[Dict[str, Any]] = []
                edge_settle_max = 0

                for oname in eval_outs_tr:
                    if post_frames:
                        series = [int((f.get("outputs") or {}).get(oname, 0)) for f in post_frames]
                    else:
                        series = [after_outs[oname]]
                    v0, vf = series[0], series[-1]
                    last_diff_i = -1
                    for idx_s in range(len(series) - 1, -1, -1):
                        if series[idx_s] != vf:
                            last_diff_i = idx_s
                            break
                    e_gt = (last_diff_i + 1) if (last_diff_i >= 0 and last_diff_i + 1 < len(series)) else 0
                    per_out_edge_settle[oname] = e_gt
                    if e_gt > edge_settle_max:
                        edge_settle_max = e_gt

                    if vf > v0:
                        ekind = "rising"
                        if e_gt > max_rising:
                            max_rising = e_gt
                        if e_gt > per_out_tplh.get(oname, 0):
                            per_out_tplh[oname] = e_gt
                    elif vf < v0:
                        ekind = "falling"
                        if e_gt > max_falling:
                            max_falling = e_gt
                        if e_gt > per_out_tphl.get(oname, 0):
                            per_out_tphl[oname] = e_gt
                    else:
                        ekind = "steady"
                    per_out_edge_kind[oname] = ekind

                    changes: List[Dict[str, int]] = []
                    for idx_s in range(1, len(series)):
                        if series[idx_s] != series[idx_s - 1]:
                            changes.append({"delta_gt": idx_s, "from": series[idx_s - 1], "to": series[idx_s]})
                    if len(changes) >= 2:
                        if v0 == 0 and vf == 0:
                            h_k = "static_0"
                        elif v0 > 0 and vf > 0:
                            h_k = "static_1"
                        else:
                            h_k = "dynamic"
                        edge_hazards.append(
                            {
                                "port": oname,
                                "kind": h_k,
                                "transition_count": len(changes),
                                "transitions": changes,
                            }
                        )

                if edge_hazards:
                    tr_haz_vectors += 1
                    tr_haz_events += len(edge_hazards)

                trans_rows.append(
                    {
                        "from_inputs": dict(va),
                        "to_inputs": dict(vb),
                        "changed_port": ch_p,
                        "input_edge": "rising" if v_to > v_from else "falling",
                        "from_val": v_from,
                        "to_val": v_to,
                        "from_outputs": before_outs,
                        "to_outputs": after_outs,
                        "settle_gt": edge_settle_max,
                        "per_output_settle_gt": per_out_edge_settle,
                        "per_output_edge": per_out_edge_kind,
                        "hazards": edge_hazards,
                    }
                )

        tm_payload = {
            "total_transitions": len(trans_rows),
            "t_PLH": max_rising,
            "t_PHL": max_falling,
            "max_rising_settle_gt": max_rising,
            "max_falling_settle_gt": max_falling,
            "per_output_t_PLH": per_out_tplh,
            "per_output_t_PHL": per_out_tphl,
            "transition_hazard_count": tr_haz_vectors,
            "total_transition_hazards": tr_haz_events,
            "hazard_free": tr_haz_vectors == 0,
            "transitions": trans_rows,
        }

    # Build clean ASCII/GitHub-flavored Markdown table (zero emojis)
    cname = str(c.get("name") or "circuit")
    cols = in_names + out_names + ["Settle (GT)", "Hazards"]
    md_lines: List[str] = [
        f"### Propagation-Delay Matrix - `{cname}` ({eff_ver})",
        "",
        (
            f"**Vectors:** {len(vectors)} | **Critical Path:** {critical_path_gt} GT | "
            f"**Min Latency:** {min_latency_gt} GT | **Glitch Vectors:** {glitch_vectors}"
        ),
        "",
        "| " + " | ".join(cols) + " |",
        "| " + " | ".join("---:" for _ in cols) + " |",
    ]
    for vec in vectors:
        row_cells = [str(vec["inputs"].get(k, 0)) for k in in_names]
        row_cells.extend(str(vec["outputs"].get(k, 0)) for k in out_names)
        row_cells.append(str(vec["settle_gt"]))
        row_cells.append("CLEAN" if not vec["hazards"] else f"GLITCH({len(vec['hazards'])})")
        md_lines.append("| " + " | ".join(row_cells) + " |")

    if tm_payload is not None:
        md_lines.extend(
            [
                "",
                "#### Single-Bit Transition Delays (Hamming-1)",
                "",
                (
                    f"**Transitions:** {tm_payload['total_transitions']} | "
                    f"**t_PLH (Rising):** {tm_payload['t_PLH']} GT | "
                    f"**t_PHL (Falling):** {tm_payload['t_PHL']} GT | "
                    f"**Transition Hazards:** {tm_payload['transition_hazard_count']}"
                ),
                "",
                "| Transition | Input Edge | Output Change | Settle (GT) | Hazards |",
                "| --- | --- | --- | ---: | --- |",
            ]
        )
        for tr in tm_payload["transitions"]:
            fr_s = ",".join(f"{k}={tr['from_inputs'].get(k, 0)}" for k in in_names)
            to_s = ",".join(f"{k}={tr['to_inputs'].get(k, 0)}" for k in in_names)
            out_s = ", ".join(
                f"{o}:{tr['from_outputs'].get(o, 0)}->{tr['to_outputs'].get(o, 0)}"
                for o in out_names
            ) or "--"
            hz_s = "CLEAN" if not tr["hazards"] else f"HAZARD({len(tr['hazards'])})"
            md_lines.append(
                f"| `{fr_s}` -> `{to_s}` | {tr['changed_port']} ({tr['input_edge']}) | {out_s} | {tr['settle_gt']} | {hz_s} |"
            )

    res: Dict[str, Any] = {
        "circuit": cname,
        "version": eff_ver,
        "input_names": in_names,
        "output_names": out_names,
        "settle_ticks": settle_t,
        "total_vectors": len(vectors),
        "critical_path_gt": critical_path_gt,
        "min_latency_gt": min_latency_gt,
        "glitch_vectors": glitch_vectors,
        "hazard_free": glitch_vectors == 0,
        "vectors": vectors,
        "markdown": "\n".join(md_lines) + "\n",
    }
    if norm_analog is not None:
        res["analog_levels"] = list(norm_analog)
    if custom_vectors is not None:
        res["custom_vectors"] = True
    if tm_payload is not None:
        res["transition_matrix"] = tm_payload
        res["t_PLH"] = tm_payload["t_PLH"]
        res["t_PHL"] = tm_payload["t_PHL"]
        res["max_rising_settle_gt"] = tm_payload["max_rising_settle_gt"]
        res["max_falling_settle_gt"] = tm_payload["max_falling_settle_gt"]
        res["transition_hazard_count"] = tm_payload["transition_hazard_count"]
        res["transitions"] = tm_payload["transitions"]
    return res


# --- Wave 17: Static Redstone Netlist Analyzer, Chunk Footprint/Alignment & IEEE 1364 VCD Exporter ---

_DIR6_DELTA: Dict[str, Pos] = {
    "north": (0, 0, -1),
    "south": (0, 0, 1),
    "east": (1, 0, 0),
    "west": (-1, 0, 0),
    "up": (0, 1, 0),
    "down": (0, -1, 0),
}
_OPP_DIR6: Dict[str, str] = {
    "north": "south",
    "south": "north",
    "east": "west",
    "west": "east",
    "up": "down",
    "down": "up",
}
_SIDE_DIRS_4: Dict[str, Tuple[str, str]] = {
    "north": ("east", "west"),
    "south": ("east", "west"),
    "east": ("north", "south"),
    "west": ("north", "south"),
}

_NET_TRANSPARENT_TYPES: Set[str] = {
    "air",
    "glass",
    "tinted_glass",
    "top_slab",
    "slab",
    "glowstone",
    "ice",
    "packed_ice",
    "blue_ice",
    "frosted_ice",
    "sea_lantern",
    "hopper",
    "piston",
    "sticky_piston",
    "piston_head",
    "chest",
    "trapped_chest",
    "ender_chest",
    "shulker_box",
    "dust",
    "torch",
    "repeater",
    "comparator",
    "lever",
    "button",
    "rail",
    "sculk_sensor",
    "calibrated_sculk_sensor",
    "daylight_detector",
    "tripwire",
    "tripwire_hook",
    "oak_pressure_plate",
    "stone_pressure_plate",
    "light_weighted_pressure_plate",
    "heavy_weighted_pressure_plate",
    "water",
    "lava",
    "bubble_column",
    "campfire",
    "soul_campfire",
    "spawner",
    "mob_spawner",
    "end_portal_frame",
    "beacon",
    "conduit",
    "redstone_block",
    "trapdoor",
    "iron_door",
    "oak_door",
    "oak_fence_gate",
    "snow",
    "pointed_dripstone",
    "amethyst_cluster",
    "pink_petals",
    "spore_blossom",
    "lectern",
    "composter",
    "cauldron",
    "water_cauldron",
    "lava_cauldron",
    "powder_snow_cauldron",
    "brewing_stand",
    "bell",
    "lightning_rod",
    "scaffolding",
}

_NET_DRIVER_TYPES: Set[str] = {
    "lever",
    "button",
    "redstone_block",
    "torch",
    "observer",
    "repeater",
    "comparator",
    "daylight_detector",
    "target",
    "tripwire_hook",
    "sculk_sensor",
    "calibrated_sculk_sensor",
    "oak_pressure_plate",
    "stone_pressure_plate",
    "light_weighted_pressure_plate",
    "heavy_weighted_pressure_plate",
    "lightning_rod",
    "trapped_chest",
    "lectern",
}

_NET_SINK_TYPES: Set[str] = {
    "lamp",
    "copper_bulb",
    "piston",
    "sticky_piston",
    "dropper",
    "dispenser",
    "hopper",
    "note_block",
    "iron_door",
    "oak_door",
    "trapdoor",
    "oak_fence_gate",
    "tnt",
    "crafter",
    "command_block",
    "repeating_command_block",
    "chain_command_block",
    "bell",
    "repeater",
    "comparator",
    "torch",
    "observer",
}


def _net_is_opaque_solid(blk: Optional[Dict[str, Any]]) -> bool:
    if blk is None:
        return False
    bt = str(blk.get("type") or "").strip().lower()
    if not bt or bt in _NET_TRANSPARENT_TYPES:
        return False
    if bt.endswith(
        (
            "_slab",
            "_stairs",
            "_fence",
            "_wall",
            "_glass",
            "_pane",
            "_carpet",
            "_leaves",
            "_sign",
            "_banner",
            "_button",
            "_pressure_plate",
            "_trapdoor",
            "_door",
            "_fence_gate",
            "_shulker_box",
            "_rail",
            "_bed",
        )
    ):
        return False
    return True


def _net_block_kind(blk: Dict[str, Any]) -> str:
    bt = str(blk.get("type") or "").strip().lower()
    if bt == "container":
        return str(blk.get("kind") or "barrel").strip().lower()
    return bt


def _net_is_driver(blk: Dict[str, Any]) -> bool:
    bt = _net_block_kind(blk)
    if bt in _NET_DRIVER_TYPES:
        return True
    if bt == "rail" and str(blk.get("kind") or "").lower() == "detector":
        return True
    if bt.endswith(("_button", "_pressure_plate", "_lightning_rod")):
        return True
    return False


def _net_is_sink(blk: Dict[str, Any]) -> bool:
    bt = _net_block_kind(blk)
    if bt in _NET_SINK_TYPES:
        return True
    if bt == "rail" and str(blk.get("kind") or "powered").lower() in ("powered", "activator"):
        return True
    if bt.endswith(("_door", "_trapdoor", "_fence_gate", "_copper_bulb", "_command_block")):
        return True
    return False


def _net_driver_output_targets(pos: Pos, blk: Dict[str, Any], pos_map: Dict[Pos, Dict[str, Any]]) -> Tuple[Set[Pos], Set[Pos], int]:
    """Return `(direct_powered_positions, strong_solid_positions, initial_ss)` for a redstone driver."""
    px, py, pz = pos
    bt = _net_block_kind(blk)
    direct: Set[Pos] = set()
    strong_solids: Set[Pos] = set()
    init_ss = 15

    if bt in ("repeater", "comparator"):
        fac = str(blk.get("facing") or "east").lower()
        dx, dy, dz = _DIR6_DELTA.get(fac, (1, 0, 0))
        tpos = (px + dx, py + dy, pz + dz)
        direct.add(tpos)
        if _net_is_opaque_solid(pos_map.get(tpos)):
            strong_solids.add(tpos)
        if bt == "comparator" and blk.get("output") is not None and int(blk["output"]) > 0:
            init_ss = max(1, min(15, int(blk["output"])))
    elif bt == "observer":
        fac = str(blk.get("facing") or "west").lower()
        out_dir = _OPP_DIR6.get(fac, "east")
        dx, dy, dz = _DIR6_DELTA.get(out_dir, (1, 0, 0))
        tpos = (px + dx, py + dy, pz + dz)
        direct.add(tpos)
        if _net_is_opaque_solid(pos_map.get(tpos)):
            strong_solids.add(tpos)
    elif bt == "torch":
        att = str(blk.get("attached") or "down").lower()
        att_d = _DIR6_DELTA.get(att, (0, -1, 0))
        att_pos = (px + att_d[0], py + att_d[1], pz + att_d[2])
        for dvec in _DIR6_DELTA.values():
            np = (px + dvec[0], py + dvec[1], pz + dvec[2])
            if np != att_pos:
                direct.add(np)
        up_pos = (px, py + 1, pz)
        if _net_is_opaque_solid(pos_map.get(up_pos)):
            strong_solids.add(up_pos)
    elif bt in ("lever", "button") or bt.endswith("_button"):
        att = str(blk.get("attached") or "down").lower()
        att_d = _DIR6_DELTA.get(att, (0, -1, 0))
        att_pos = (px + att_d[0], py + att_d[1], pz + att_d[2])
        for dvec in _DIR6_DELTA.values():
            direct.add((px + dvec[0], py + dvec[1], pz + dvec[2]))
        if _net_is_opaque_solid(pos_map.get(att_pos)):
            strong_solids.add(att_pos)
    elif bt in ("oak_pressure_plate", "stone_pressure_plate", "light_weighted_pressure_plate", "heavy_weighted_pressure_plate") or bt.endswith("_pressure_plate"):
        for dvec in _DIR6_DELTA.values():
            direct.add((px + dvec[0], py + dvec[1], pz + dvec[2]))
        down_p = (px, py - 1, pz)
        if _net_is_opaque_solid(pos_map.get(down_p)):
            strong_solids.add(down_p)
    else:
        for dvec in _DIR6_DELTA.values():
            direct.add((px + dvec[0], py + dvec[1], pz + dvec[2]))
        if bt == "lectern":
            sig_l = int(blk.get("signal", 0) or 0)
            if sig_l > 0:
                init_ss = max(1, min(15, sig_l))
        elif bt == "daylight_detector" and blk.get("power") is not None and int(blk["power"]) > 0:
            init_ss = max(1, min(15, int(blk["power"])))

    # Strongly powered solid blocks transmit power to all 6 neighbors
    expanded = set(direct)
    for sp in strong_solids:
        sx, sy, sz = sp
        for dvec in _DIR6_DELTA.values():
            np = (sx + dvec[0], sy + dvec[1], sz + dvec[2])
            if np != pos:
                expanded.add(np)
    return expanded, strong_solids, init_ss


def _net_accepts_input_from(sink_pos: Pos, sink_blk: Dict[str, Any], src_pos: Pos) -> bool:
    """Check directional input legality for repeaters, comparators, observers, and torches."""
    bt = _net_block_kind(sink_blk)
    sx, sy, sz = sink_pos
    if bt == "repeater":
        fac = str(sink_blk.get("facing") or "east").lower()
        rear_d = _DIR6_DELTA.get(_OPP_DIR6.get(fac, "west"), (-1, 0, 0))
        rear_p = (sx + rear_d[0], sy + rear_d[1], sz + rear_d[2])
        if src_pos == rear_p:
            return True
        # Side lock only from repeater/comparator
        return False
    if bt == "comparator":
        fac = str(sink_blk.get("facing") or "east").lower()
        rear_d = _DIR6_DELTA.get(_OPP_DIR6.get(fac, "west"), (-1, 0, 0))
        allowed = {(sx + rear_d[0], sy + rear_d[1], sz + rear_d[2])}
        for sdir in _SIDE_DIRS_4.get(fac, ("north", "south")):
            sd = _DIR6_DELTA[sdir]
            allowed.add((sx + sd[0], sy + sd[1], sz + sd[2]))
        return src_pos in allowed
    if bt == "observer":
        fac = str(sink_blk.get("facing") or "west").lower()
        fd = _DIR6_DELTA.get(fac, (-1, 0, 0))
        return src_pos == (sx + fd[0], sy + fd[1], sz + fd[2])
    if bt == "torch":
        att = str(sink_blk.get("attached") or "down").lower()
        ad = _DIR6_DELTA.get(att, (0, -1, 0))
        return src_pos == (sx + ad[0], sy + ad[1], sz + ad[2])
    return True


def analyze_redstone_nets(circuit: Any) -> Dict[str, Any]:
    """Pure-Python BFS over `circuit['blocks']` extracting electrically connected redstone nets.

    Returns drivers, wire segments, dust signal reach (`15 -> 0`), dead-wire warnings where dust
    wire length exceeds 15 blocks without a repeater, downstream sinks, fanout stats, Graphviz
    `dot` string, and a GitHub-flavored `markdown` summary table.
    """
    c = _coerce_circuit_dict(circuit)
    cname = str(c.get("name") or "circuit")
    pos_map: Dict[Pos, Dict[str, Any]] = {}
    for b in c.get("blocks") or []:
        if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3:
            pt = (int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2]))
            pos_map[pt] = b

    in_port_by_pos: Dict[Pos, str] = {}
    for p in c.get("inputs") or []:
        if isinstance(p, dict) and p.get("pos") and len(p["pos"]) >= 3:
            in_port_by_pos[(int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))] = str(p.get("name") or "IN")
    out_port_by_pos: Dict[Pos, str] = {}
    for p in c.get("outputs") or []:
        if isinstance(p, dict) and p.get("pos") and len(p["pos"]) >= 3:
            out_port_by_pos[(int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))] = str(p.get("name") or "OUT")

    dust_positions: Set[Pos] = {p for p, b in pos_map.items() if str(b.get("type") or "").lower() == "dust"}

    def _dust_neighbors(dp: Pos) -> List[Pos]:
        x, y, z = dp
        nbrs: List[Pos] = []
        above_solid = _net_is_opaque_solid(pos_map.get((x, y + 1, z)))
        for dx, dz in ((1, 0), (-1, 0), (0, 1), (0, -1)):
            nx, nz = x + dx, z + dz
            if (nx, y, nz) in dust_positions:
                nbrs.append((nx, y, nz))
            if not above_solid and (nx, y + 1, nz) in dust_positions:
                nbrs.append((nx, y + 1, nz))
            if (nx, y - 1, nz) in dust_positions and not _net_is_opaque_solid(pos_map.get((nx, y, nz))):
                nbrs.append((nx, y - 1, nz))
        return nbrs

    # 1. Partition all dust into connected wire components
    visited_dust: Set[Pos] = set()
    dust_components: List[Set[Pos]] = []
    pos_to_comp: Dict[Pos, int] = {}
    for dp in sorted(dust_positions, key=lambda p: (p[0], p[1], p[2])):
        if dp in visited_dust:
            continue
        comp: Set[Pos] = set()
        q: deque[Pos] = deque([dp])
        visited_dust.add(dp)
        while q:
            cur = q.popleft()
            comp.add(cur)
            for nb in _dust_neighbors(cur):
                if nb not in visited_dust:
                    visited_dust.add(nb)
                    q.append(nb)
        cid = len(dust_components)
        for p in comp:
            pos_to_comp[p] = cid
        dust_components.append(comp)

    # Precompute all drivers and their output targets
    driver_positions = sorted(
        [p for p, b in pos_map.items() if _net_is_driver(b) or p in in_port_by_pos],
        key=lambda p: (p[0], p[1], p[2]),
    )
    driver_info: Dict[Pos, Tuple[Set[Pos], Set[Pos], int]] = {}
    for dp in driver_positions:
        driver_info[dp] = _net_driver_output_targets(dp, pos_map[dp], pos_map)

    nets: List[Dict[str, Any]] = []
    dead_wire_warnings: List[Dict[str, Any]] = []
    direct_pairs_covered: Set[Tuple[Pos, Pos]] = set()

    def _node_desc(p: Pos, role: str) -> Dict[str, Any]:
        blk = pos_map.get(p, {})
        d: Dict[str, Any] = {"pos": [p[0], p[1], p[2]], "type": _net_block_kind(blk)}
        if role == "driver" and p in in_port_by_pos:
            d["port"] = in_port_by_pos[p]
        if role == "sink" and p in out_port_by_pos:
            d["port"] = out_port_by_pos[p]
        return d

    # 2. Analyze each dust wire net
    for cid, comp in enumerate(dust_components):
        net_id = f"net_{len(nets)}"
        net_drivers: List[Pos] = []
        seed_ss: Dict[Pos, int] = {}
        for dpos in driver_positions:
            targets, _strong, init_ss = driver_info[dpos]
            hit_dust = targets & comp
            if hit_dust:
                net_drivers.append(dpos)
                for hd in hit_dust:
                    if init_ss > seed_ss.get(hd, -1):
                        seed_ss[hd] = init_ss

        # Multi-source BFS for signal strength decay (15 -> 0) and hop distance
        reach_ss: Dict[Pos, int] = {}
        hop_dist: Dict[Pos, int] = {}
        undriven = len(net_drivers) == 0

        if not undriven:
            # Propagate maximum signal strength across dust (15 -> 14 -> ... -> 0)
            # and minimum hop distance from any driver entry
            dq: deque[Pos] = deque()
            for sp in sorted(seed_ss.keys()):
                reach_ss[sp] = seed_ss[sp]
                hop_dist[sp] = 0
                dq.append(sp)
            while dq:
                cur = dq.popleft()
                cur_ss = reach_ss[cur]
                cur_d = hop_dist[cur]
                for nb in _dust_neighbors(cur):
                    next_ss = max(0, cur_ss - 1)
                    next_d = cur_d + 1
                    improved = False
                    if nb not in reach_ss or next_ss > reach_ss[nb]:
                        reach_ss[nb] = next_ss
                        improved = True
                    if nb not in hop_dist or next_d < hop_dist[nb]:
                        hop_dist[nb] = next_d
                        improved = True
                    if improved:
                        dq.append(nb)
            max_wire_length = (max(hop_dist.values()) + 1) if hop_dist else len(comp)
            dead_positions = sorted([p for p in comp if reach_ss.get(p, 0) <= 0])
            min_signal = min(reach_ss.values()) if reach_ss else 0
            max_signal = max(reach_ss.values()) if reach_ss else 0
        else:
            # Undriven dust component: run 2-pass BFS to estimate longest dust run
            start_p = min(comp)
            for _pass in range(2):
                dist_u: Dict[Pos, int] = {start_p: 0}
                uq: deque[Pos] = deque([start_p])
                while uq:
                    cur = uq.popleft()
                    for nb in _dust_neighbors(cur):
                        if nb not in dist_u:
                            dist_u[nb] = dist_u[cur] + 1
                            uq.append(nb)
                start_p = max(dist_u.keys(), key=lambda p: (dist_u[p], p))
            hop_dist = dist_u
            reach_ss = {p: 0 for p in comp}
            max_wire_length = (max(hop_dist.values()) + 1) if hop_dist else len(comp)
            dead_positions = sorted([p for p, d in hop_dist.items() if d >= 15])
            min_signal = 0
            max_signal = 0

        # Downstream sinks reachable from this dust component (directly or via weakly-powered solid block)
        net_sinks_set: Set[Pos] = set()
        driver_set = set(net_drivers)
        for dp in comp:
            dx0, dy0, dz0 = dp
            powered_sources: List[Tuple[Pos, bool]] = [(dp, True)]
            # Solid block directly below dust or horizontally adjacent can weakly power adjacent sinks
            for dvec in ((0, -1, 0), (1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)):
                sp = (dx0 + dvec[0], dy0 + dvec[1], dz0 + dvec[2])
                if _net_is_opaque_solid(pos_map.get(sp)):
                    powered_sources.append((sp, False))
            for src_p, is_direct in powered_sources:
                sx, sy, sz = src_p
                # If solid block itself is a sink (e.g. lamp, copper_bulb, dropper, dispenser, note_block, crafter, tnt)
                src_blk = pos_map.get(src_p)
                if not is_direct and src_blk is not None and (_net_is_sink(src_blk) or src_p in out_port_by_pos):
                    if src_p not in driver_set and _net_accepts_input_from(src_p, src_blk, dp):
                        net_sinks_set.add(src_p)
                for dvec in _DIR6_DELTA.values():
                    np = (sx + dvec[0], sy + dvec[1], sz + dvec[2])
                    if np in comp or np == dp:
                        continue
                    nblk = pos_map.get(np)
                    if nblk is None:
                        continue
                    if not (_net_is_sink(nblk) or np in out_port_by_pos):
                        continue
                    if np in driver_set and _net_block_kind(nblk) not in ("repeater", "comparator", "torch", "observer"):
                        continue
                    if _net_accepts_input_from(np, nblk, src_p):
                        net_sinks_set.add(np)

        net_sinks = sorted(net_sinks_set, key=lambda p: (p[0], p[1], p[2]))
        has_dead_wire = len(dead_positions) > 0 or max_wire_length > 15
        if has_dead_wire:
            dead_wire_warnings.append(
                {
                    "net_id": net_id,
                    "kind": "dead_wire",
                    "wire_length": max_wire_length,
                    "dust_count": len(comp),
                    "dead_count": len(dead_positions),
                    "dead_positions": [[p[0], p[1], p[2]] for p in dead_positions[:32]],
                    "undriven": undriven,
                    "message": (
                        f"{net_id}: redstone wire reaches {max_wire_length} blocks (>15) without a repeater "
                        f"({len(dead_positions)} unpowered dust block(s))."
                    ),
                }
            )

        nets.append(
            {
                "net_id": net_id,
                "kind": "wire",
                "drivers": [_node_desc(p, "driver") for p in net_drivers],
                "sinks": [_node_desc(p, "sink") for p in net_sinks],
                "wire_positions": [[p[0], p[1], p[2]] for p in sorted(comp)],
                "dust_count": len(comp),
                "wire_length": max_wire_length,
                "max_signal": max_signal,
                "min_signal": min_signal,
                "reach": {f"{p[0]},{p[1]},{p[2]}": reach_ss.get(p, 0) for p in sorted(comp)},
                "dead_wire": has_dead_wire,
                "dead_positions": [[p[0], p[1], p[2]] for p in dead_positions],
                "undriven": undriven,
                "fanout": len(net_sinks),
            }
        )

    # 3. Direct point-to-point nets (driver -> sink without intervening dust)
    for dpos in driver_positions:
        targets, strong_solids, init_ss = driver_info[dpos]
        direct_sinks: List[Pos] = []
        for tpos in sorted(targets, key=lambda p: (p[0], p[1], p[2])):
            if tpos in dust_positions or tpos == dpos:
                continue
            tblk = pos_map.get(tpos)
            if tblk is None:
                continue
            if not (_net_is_sink(tblk) or tpos in out_port_by_pos):
                continue
            # Check legality either directly from dpos or through a strongly powered solid block
            legal = False
            if abs(tpos[0] - dpos[0]) + abs(tpos[1] - dpos[1]) + abs(tpos[2] - dpos[2]) == 1:
                legal = _net_accepts_input_from(tpos, tblk, dpos)
            if not legal:
                for sp in strong_solids:
                    if sp == tpos:
                        legal = True
                        break
                    if abs(tpos[0] - sp[0]) + abs(tpos[1] - sp[1]) + abs(tpos[2] - sp[2]) == 1:
                        if _net_accepts_input_from(tpos, tblk, sp):
                            legal = True
                            break
            if legal and (dpos, tpos) not in direct_pairs_covered:
                direct_pairs_covered.add((dpos, tpos))
                direct_sinks.append(tpos)
        if direct_sinks:
            net_id = f"net_{len(nets)}"
            nets.append(
                {
                    "net_id": net_id,
                    "kind": "direct",
                    "drivers": [_node_desc(dpos, "driver")],
                    "sinks": [_node_desc(sp, "sink") for sp in direct_sinks],
                    "wire_positions": [],
                    "dust_count": 0,
                    "wire_length": 0,
                    "max_signal": init_ss,
                    "min_signal": init_ss,
                    "reach": {},
                    "dead_wire": False,
                    "dead_positions": [],
                    "undriven": False,
                    "fanout": len(direct_sinks),
                }
            )

    wire_nets = [n for n in nets if n["kind"] == "wire"]
    direct_nets = [n for n in nets if n["kind"] == "direct"]
    fanouts = [int(n["fanout"]) for n in nets]
    stats = {
        "net_count": len(nets),
        "wire_net_count": len(wire_nets),
        "direct_net_count": len(direct_nets),
        "total_drivers": len(driver_positions),
        "total_sinks": len({tuple(s["pos"]) for n in nets for s in n["sinks"]}),
        "total_dust": len(dust_positions),
        "max_wire_length": max((int(n["wire_length"]) for n in nets), default=0),
        "max_fanout": max(fanouts, default=0),
        "avg_fanout": round(sum(fanouts) / float(len(fanouts)), 2) if fanouts else 0.0,
        "dead_wire_count": len(dead_wire_warnings),
    }

    # Graphviz DOT export (zero external URLs, zero emojis)
    dot_lines: List[str] = [
        f'digraph "{cname.replace(chr(34), "")}_nets" {{',
        "  rankdir=LR;",
        '  node [fontname="monospace", fontsize=10];',
    ]
    declared_nodes: Set[str] = set()

    def _dot_id(prefix: str, pos_l: Sequence[int]) -> str:
        return f"{prefix}_{int(pos_l[0])}_{int(pos_l[1])}_{int(pos_l[2])}".replace("-", "m")

    for n in nets:
        nid = n["net_id"]
        fill_c = "#dc2626" if n["dead_wire"] else ("#f59e0b" if n["undriven"] else "#2563eb")
        n_lbl = (
            f"{nid}\\nwire={n['wire_length']} ss={n['max_signal']}..{n['min_signal']}"
            if n["kind"] == "wire"
            else f"{nid}\\ndirect"
        )
        dot_lines.append(
            f'  {nid} [shape=box, style=filled, fillcolor="{fill_c}", fontcolor="#ffffff", label="{n_lbl}"];'
        )
        for drv in n["drivers"]:
            did = _dot_id("drv", drv["pos"])
            if did not in declared_nodes:
                declared_nodes.add(did)
                plbl = f"{drv['port']}\\n" if drv.get("port") else ""
                dot_lines.append(
                    f'  {did} [shape=ellipse, style=filled, fillcolor="#059669", fontcolor="#ffffff", '
                    f'label="{plbl}{drv["type"]} ({drv["pos"][0]},{drv["pos"][1]},{drv["pos"][2]})"];'
                )
            dot_lines.append(f"  {did} -> {nid};")
        for snk in n["sinks"]:
            sid = _dot_id("snk", snk["pos"])
            if sid not in declared_nodes:
                declared_nodes.add(sid)
                plbl = f"{snk['port']}\\n" if snk.get("port") else ""
                dot_lines.append(
                    f'  {sid} [shape=box, style=filled, fillcolor="#d97706", fontcolor="#ffffff", '
                    f'label="{plbl}{snk["type"]} ({snk["pos"][0]},{snk["pos"][1]},{snk["pos"][2]})"];'
                )
            dot_lines.append(f"  {nid} -> {sid};")
    dot_lines.append("}")
    dot_str = "\n".join(dot_lines) + "\n"

    # Markdown summary table (zero emojis)
    md_lines: List[str] = [
        f"### Redstone Electrical Netlist - `{cname}`",
        "",
        (
            f"**Nets:** {stats['net_count']} ({stats['wire_net_count']} wire, {stats['direct_net_count']} direct) | "
            f"**Dust:** {stats['total_dust']} | **Max Wire Len:** {stats['max_wire_length']} | "
            f"**Max Fanout:** {stats['max_fanout']} | **Dead Wires:** {stats['dead_wire_count']}"
        ),
        "",
        "| Net | Kind | Drivers | Wire Len | SS Range | Sinks | Fanout | Status |",
        "| --- | --- | --- | ---: | ---: | --- | ---: | --- |",
    ]
    for n in nets:
        drv_s = ", ".join(
            (f"{d['port']}:{d['type']}" if d.get("port") else f"{d['type']}@{tuple(d['pos'])}")
            for d in n["drivers"][:3]
        ) or "none"
        if len(n["drivers"]) > 3:
            drv_s += f" (+{len(n['drivers']) - 3})"
        snk_s = ", ".join(
            (f"{s['port']}:{s['type']}" if s.get("port") else f"{s['type']}@{tuple(s['pos'])}")
            for s in n["sinks"][:3]
        ) or "none"
        if len(n["sinks"]) > 3:
            snk_s += f" (+{len(n['sinks']) - 3})"
        st_s = "DEAD_WIRE" if n["dead_wire"] else ("UNDRIVEN" if n["undriven"] else "OK")
        md_lines.append(
            f"| {n['net_id']} | {n['kind']} | {drv_s} | {n['wire_length']} | "
            f"{n['max_signal']}..{n['min_signal']} | {snk_s} | {n['fanout']} | {st_s} |"
        )
    if not nets:
        md_lines.append("| -- | -- | none | 0 | 0..0 | none | 0 | EMPTY |")
    if dead_wire_warnings:
        md_lines.extend(["", "#### Dead-Wire Warnings", ""])
        for w in dead_wire_warnings:
            md_lines.append(f"- `{w['net_id']}`: {w['message']}")

    return {
        "circuit": cname,
        "nets": nets,
        "dead_wire_warnings": dead_wire_warnings,
        "warnings": list(dead_wire_warnings),
        "stats": stats,
        "dot": dot_str,
        "markdown": "\n".join(md_lines) + "\n",
    }


_FP_PISTON_TYPES: Set[str] = {"piston", "sticky_piston", "piston_head", "moving_piston", "slime", "honey"}
_FP_HOPPER_TYPES: Set[str] = {
    "hopper",
    "dropper",
    "dispenser",
    "container",
    "chest",
    "trapped_chest",
    "barrel",
    "crafter",
    "shulker_box",
}
_FP_RAIL_TYPES: Set[str] = {"rail", "powered_rail", "detector_rail", "activator_rail"}
_FP_REDSTONE_TYPES: Set[str] = {
    "dust",
    "repeater",
    "comparator",
    "torch",
    "observer",
    "lamp",
    "copper_bulb",
    "lever",
    "button",
    "target",
    "redstone_block",
    "sculk_sensor",
    "calibrated_sculk_sensor",
    "daylight_detector",
    "tripwire",
    "tripwire_hook",
    "note_block",
    "lectern",
    "oak_pressure_plate",
    "stone_pressure_plate",
    "light_weighted_pressure_plate",
    "heavy_weighted_pressure_plate",
}


def _footprint_category(blk: Dict[str, Any]) -> Optional[str]:
    bt = str(blk.get("type") or "").strip().lower()
    if bt in _FP_PISTON_TYPES:
        return "piston"
    if bt in _FP_HOPPER_TYPES or bt.endswith("_shulker_box"):
        return "hopper"
    if bt in _FP_RAIL_TYPES or bt.endswith("_rail"):
        return "rail"
    if bt in _FP_REDSTONE_TYPES or bt.endswith(("_button", "_pressure_plate", "_copper_bulb")):
        return "redstone"
    return None


def circuit_footprint(
    circuit: Any,
    world_seed: int = 0,
    version: str = "java_1_21_4",
) -> Dict[str, Any]:
    """Analyze 16x16 chunk footprint, slime-chunk membership, and chunk-boundary crossings for a circuit.

    Accounts for `circuit["we_offset"]` (`world_pos = local_pos + we_offset`) so builds aligned via
    `align_to_chunk(..., mode="we_offset")` or `mode="translate"` report exact world chunk placement.
    """
    c = _coerce_circuit_dict(circuit)
    cname = str(c.get("name") or "circuit")
    eff_ver = str(version or c.get("version") or "java_1_21_4")
    seed_i = int(world_seed)

    raw_off = c.get("we_offset")
    if isinstance(raw_off, (list, tuple)) and len(raw_off) >= 3:
        ox, oy, oz = int(raw_off[0]), int(raw_off[1]), int(raw_off[2])
    else:
        ox = oy = oz = 0

    blocks = [b for b in (c.get("blocks") or []) if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3]
    if not blocks:
        return {
            "circuit": cname,
            "version": eff_ver,
            "world_seed": seed_i,
            "we_offset": [ox, oy, oz],
            "block_count": 0,
            "local_bounds": {"min": [0, 0, 0], "max": [0, 0, 0], "size": [0, 0, 0]},
            "world_bounds": {"min": [ox, oy, oz], "max": [ox, oy, oz], "size": [0, 0, 0]},
            "touched_chunks": [],
            "chunks": [],
            "slime_chunks": [],
            "chunk_bounds": {"min_cx": 0, "max_cx": 0, "min_cz": 0, "max_cz": 0},
            "chunk_span": [0, 0],
            "cx_span": 0,
            "cz_span": 0,
            "chunk_span_str": "0x0",
            "fits_single_chunk": True,
            "in_single_chunk": True,
            "boundary_crossings": [],
            "crossing_count": 0,
            "has_boundary_crossings": False,
        }

    world_pos_map: Dict[Pos, Dict[str, Any]] = {}
    chunk_counts: Dict[Tuple[int, int], int] = {}
    lxs: List[int] = []
    lys: List[int] = []
    lzs: List[int] = []

    for b in blocks:
        bx, by, bz = int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2])
        lxs.append(bx)
        lys.append(by)
        lzs.append(bz)
        wx, wy, wz = bx + ox, by + oy, bz + oz
        world_pos_map[(wx, wy, wz)] = b
        ch = (wx // 16, wz // 16)
        chunk_counts[ch] = chunk_counts.get(ch, 0) + 1

    min_lx, max_lx = min(lxs), max(lxs)
    min_ly, max_ly = min(lys), max(lys)
    min_lz, max_lz = min(lzs), max(lzs)
    sx = max_lx - min_lx + 1
    sy = max_ly - min_ly + 1
    sz = max_lz - min_lz + 1

    sorted_chunks = sorted(chunk_counts.keys())
    min_cx = min(ch[0] for ch in sorted_chunks)
    max_cx = max(ch[0] for ch in sorted_chunks)
    min_cz = min(ch[1] for ch in sorted_chunks)
    max_cz = max(ch[1] for ch in sorted_chunks)
    cx_span = max_cx - min_cx + 1
    cz_span = max_cz - min_cz + 1

    chunks_list: List[Dict[str, Any]] = []
    slime_chunks: List[List[int]] = []
    for cx, cz in sorted_chunks:
        is_sl = is_slime_chunk(cx, cz, seed=seed_i, version=eff_ver)
        if is_sl:
            slime_chunks.append([cx, cz])
        chunks_list.append(
            {
                "cx": cx,
                "cz": cz,
                "block_count": chunk_counts[(cx, cz)],
                "slime_chunk": is_sl,
            }
        )

    # Detect sensitive redstone/piston/hopper/rail crossings across x%16==15 -> 0 or z%16==15 -> 0
    boundary_crossings: List[Dict[str, Any]] = []
    seen_pairs: Set[Tuple[Pos, Pos]] = set()
    for wpos in sorted(world_pos_map.keys()):
        wx, wy, wz = wpos
        blk = world_pos_map[wpos]
        cat_a = _footprint_category(blk)
        c_a = (wx // 16, wz // 16)

        # Check +X (wx%16==15 -> wx+1 % 16==0) and +Z (wz%16==15 -> wz+1 % 16==0) neighbors
        for axis, dvec in (("x", (1, 0, 0)), ("z", (0, 0, 1))):
            npos = (wx + dvec[0], wy + dvec[1], wz + dvec[2])
            c_b = (npos[0] // 16, npos[2] // 16)
            if c_a == c_b:
                continue
            nblk = world_pos_map.get(npos)
            if nblk is None:
                continue
            cat_b = _footprint_category(nblk)
            if cat_a is None and cat_b is None:
                continue
            pair = (wpos, npos)
            if pair in seen_pairs:
                continue
            seen_pairs.add(pair)
            eff_cat = cat_a or cat_b or "redstone"
            for pri in ("piston", "hopper", "rail", "redstone"):
                if cat_a == pri or cat_b == pri:
                    eff_cat = pri
                    break
            t_a = _net_block_kind(blk)
            t_b = _net_block_kind(nblk)
            boundary_crossings.append(
                {
                    "axis": axis,
                    "from_pos": [wx, wy, wz],
                    "to_pos": [npos[0], npos[1], npos[2]],
                    "from_chunk": [c_a[0], c_a[1]],
                    "to_chunk": [c_b[0], c_b[1]],
                    "from_type": t_a,
                    "to_type": t_b,
                    "category": eff_cat,
                    "warning": (
                        f"{eff_cat} crossing {axis.upper()} chunk border {c_a}->{c_b}: "
                        f"{t_a}@({wx},{wy},{wz}) <-> {t_b}@({npos[0]},{npos[1]},{npos[2]})"
                    ),
                }
            )

        # Also flag directional pistons/hoppers/droppers/dispensers/observers pointing directly across a border into air
        bt = _net_block_kind(blk)
        if bt in ("piston", "sticky_piston", "hopper", "dropper", "dispenser", "observer", "repeater", "comparator"):
            fac = str(blk.get("facing") or ("down" if bt == "hopper" else "east")).lower()
            out_dir = _OPP_DIR6.get(fac, "east") if bt == "observer" else fac
            if out_dir in ("east", "west", "north", "south"):
                dx, dy, dz = _DIR6_DELTA[out_dir]
                tpos = (wx + dx, wy + dy, wz + dz)
                c_t = (tpos[0] // 16, tpos[2] // 16)
                if c_t != c_a and tpos not in world_pos_map:
                    pair = (wpos, tpos) if wpos < tpos else (tpos, wpos)
                    if pair not in seen_pairs:
                        seen_pairs.add(pair)
                        eff_cat = _footprint_category(blk) or "redstone"
                        ax = "x" if dx != 0 else "z"
                        boundary_crossings.append(
                            {
                                "axis": ax,
                                "from_pos": [wx, wy, wz],
                                "to_pos": [tpos[0], tpos[1], tpos[2]],
                                "from_chunk": [c_a[0], c_a[1]],
                                "to_chunk": [c_t[0], c_t[1]],
                                "from_type": bt,
                                "to_type": "air",
                                "category": eff_cat,
                                "warning": (
                                    f"{eff_cat} facing {out_dir} across {ax.upper()} chunk border {c_a}->{c_t}: "
                                    f"{bt}@({wx},{wy},{wz}) -> ({tpos[0]},{tpos[1]},{tpos[2]})"
                                ),
                            }
                        )

    return {
        "circuit": cname,
        "version": eff_ver,
        "world_seed": seed_i,
        "we_offset": [ox, oy, oz],
        "block_count": len(blocks),
        "local_bounds": {"min": [min_lx, min_ly, min_lz], "max": [max_lx, max_ly, max_lz], "size": [sx, sy, sz]},
        "world_bounds": {
            "min": [min_lx + ox, min_ly + oy, min_lz + oz],
            "max": [max_lx + ox, max_ly + oy, max_lz + oz],
            "size": [sx, sy, sz],
        },
        "touched_chunks": [[cx, cz] for cx, cz in sorted_chunks],
        "chunks": chunks_list,
        "slime_chunks": slime_chunks,
        "chunk_bounds": {"min_cx": min_cx, "max_cx": max_cx, "min_cz": min_cz, "max_cz": max_cz},
        "chunk_span": [cx_span, cz_span],
        "cx_span": cx_span,
        "cz_span": cz_span,
        "chunk_span_str": f"{cx_span}x{cz_span}",
        "fits_single_chunk": (sx <= 16 and sz <= 16),
        "in_single_chunk": (cx_span == 1 and cz_span == 1),
        "boundary_crossings": boundary_crossings,
        "crossing_count": len(boundary_crossings),
        "has_boundary_crossings": len(boundary_crossings) > 0,
    }


def align_to_chunk(
    circuit: Any,
    target_chunk: Tuple[int, int] = (0, 0),
    mode: str = "we_offset",
) -> Dict[str, Any]:
    """Align a circuit flush with the `(target_chunk[0]*16, target_chunk[1]*16)` chunk corner so builds
    <= 16x16 fit cleanly inside a single chunk with zero border straddling.

    Modes:
      - `"we_offset"` (default): preserves local coordinates and sets `we_offset` so `min_pos + we_offset` lands at chunk origin.
      - `"translate"`: translates all blocks, ports, inventories, waterlogged, pending ticks & entities to the chunk origin and clears X/Z `we_offset`.
    """
    m = str(mode or "we_offset").strip().lower()
    if m not in ("we_offset", "translate"):
        raise ValueError(f"Invalid align_to_chunk mode '{mode}'. Expected 'we_offset' or 'translate'.")
    tcx, tcz = int(target_chunk[0]), int(target_chunk[1])
    c = _coerce_circuit_dict(circuit)
    blocks = [b for b in (c.get("blocks") or []) if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3]
    if not blocks:
        out = copy.deepcopy(c)
        if m == "we_offset":
            out["we_offset"] = [tcx * 16, 0, tcz * 16]
        return out

    min_x = min(int(b["pos"][0]) for b in blocks)
    min_z = min(int(b["pos"][2]) for b in blocks)
    raw_off = c.get("we_offset")
    cur_oy = int(raw_off[1]) if isinstance(raw_off, (list, tuple)) and len(raw_off) >= 3 else 0

    if m == "we_offset":
        out = copy.deepcopy(c)
        out["we_offset"] = [tcx * 16 - min_x, cur_oy, tcz * 16 - min_z]
        return out

    dx = tcx * 16 - min_x
    dz = tcz * 16 - min_z
    out = translate_circuit(c, dx, 0, dz)
    if cur_oy != 0:
        out["we_offset"] = [0, cur_oy, 0]
    else:
        out.pop("we_offset", None)
    return out


def _vcd_identifier(index: int) -> str:
    """Encode non-negative integer into compact IEEE 1364 VCD printable ASCII identifier (`!`..`~`)."""
    alphabet = 94  # ord('~') - ord('!') + 1
    chars: List[str] = []
    n = int(index)
    while True:
        chars.append(chr(33 + (n % alphabet)))
        n //= alphabet
        if n == 0:
            break
        n -= 1
    return "".join(reversed(chars))


def export_vcd(
    waveform: Dict[str, Any],
    output_path: Optional[Union[str, Path]] = None,
    timescale: str = "50ms",
) -> str:
    """Stdlib-only IEEE 1364 `.vcd` (Value Change Dump) exporter for GTKWave / Surfer.

    Converts `timeline.waveform` digital (`1`-bit) and analog (`4`-bit SS `0..15`) channels into valid
    IEEE 1364 VCD text. Writes UTF-8 file when `output_path` is provided and returns the VCD string.
    """
    if not isinstance(waveform, dict):
        raise TypeError(f"export_vcd expects a waveform dict, got {type(waveform).__name__}")

    raw_channels = waveform.get("channels")
    if isinstance(raw_channels, dict):
        channels: Dict[str, List[int]] = {
            str(k): [int(v) for v in vals]
            for k, vals in raw_channels.items()
            if isinstance(vals, (list, tuple))
        }
    else:
        channels = {
            str(k): [int(v) for v in vals]
            for k, vals in waveform.items()
            if isinstance(vals, (list, tuple)) and all(isinstance(x, (int, float)) for x in vals)
        }

    explicit_analog: Set[str] = set()
    raw_an = waveform.get("analog_channels")
    if isinstance(raw_an, (list, tuple, set)):
        explicit_analog = {str(k) for k in raw_an}

    gt_range = waveform.get("gt_range")
    gt_start = int(gt_range[0]) if isinstance(gt_range, (list, tuple)) and len(gt_range) >= 1 else 0
    raw_mod = str(waveform.get("circuit") or waveform.get("name") or "rsforge_circuit")
    mod_name = re.sub(r"[^A-Za-z0-9_]+", "_", raw_mod).strip("_") or "rsforge_circuit"

    chan_names = list(channels.keys())
    chan_meta: List[Tuple[str, str, int, List[int]]] = []
    max_len = 0
    for idx, cname in enumerate(chan_names):
        vals = channels[cname]
        if len(vals) > max_len:
            max_len = len(vals)
        is_analog = (cname in explicit_analog) or any(v < 0 or v > 1 for v in vals)
        if is_analog:
            peak = max((abs(v) for v in vals), default=0)
            width = max(4, peak.bit_length())
        else:
            width = 1
        safe_sig = re.sub(r"\s+", "_", cname).strip() or f"sig_{idx}"
        vid = _vcd_identifier(idx)
        chan_meta.append((safe_sig, vid, width, vals))

    def _fmt_val(val: int, width: int, vid: str) -> str:
        if width == 1:
            return f"{1 if val != 0 else 0}{vid}"
        clamped = val & ((1 << width) - 1)
        return f"b{format(clamped, f'0{width}b')} {vid}"

    lines: List[str] = [
        "$date",
        "  RSEngineMC Deterministic VCD Export",
        "$end",
        "$version",
        "  RSEngineMC VCD Exporter 1.0",
        "$end",
        f"$timescale {str(timescale or '50ms').strip()} $end",
        f"$scope module {mod_name} $end",
    ]
    for safe_sig, vid, width, _vals in chan_meta:
        lines.append(f"$var wire {width} {vid} {safe_sig} $end")
    lines.extend(["$upscope $end", "$enddefinitions $end"])

    if max_len > 0 and chan_meta:
        lines.append(f"#{gt_start}")
        lines.append("$dumpvars")
        prev_vals: List[int] = []
        for _safe_sig, vid, width, vals in chan_meta:
            v0 = vals[0] if vals else 0
            prev_vals.append(v0)
            lines.append(_fmt_val(v0, width, vid))
        lines.append("$end")

        last_emitted_t = gt_start
        for step in range(1, max_len):
            step_changes: List[str] = []
            for ci, (_safe_sig, vid, width, vals) in enumerate(chan_meta):
                cur_v = vals[step] if step < len(vals) else prev_vals[ci]
                if cur_v != prev_vals[ci]:
                    prev_vals[ci] = cur_v
                    step_changes.append(_fmt_val(cur_v, width, vid))
            if step_changes:
                t_val = gt_start + step
                lines.append(f"#{t_val}")
                lines.extend(step_changes)
                last_emitted_t = t_val
        end_t = gt_start + max_len - 1
        if end_t > last_emitted_t:
            lines.append(f"#{end_t}")
    else:
        lines.extend([f"#{gt_start}", "$dumpvars", "$end"])

    vcd_text = "\n".join(lines) + "\n"
    if output_path is not None:
        p_out = Path(output_path)
        p_out.parent.mkdir(parents=True, exist_ok=True)
        p_out.write_text(vcd_text, encoding="utf-8")
    return vcd_text


# =============================================================================
# WAVE 18: IEEE 1364 .VCD PARSER/DIFF & STATIC LOOP / PISTON PUSH-CHAIN CHECKS
# =============================================================================

def parse_vcd(text_or_path: Union[str, Path]) -> Dict[str, Any]:
    """Pure-stdlib IEEE 1364 `.vcd` (Value Change Dump) parser.

    Accepts either raw VCD text or a path to a `.vcd` file, returning:
      `{timescale, ticks, gt_range, channels, analog_channels, transitions, widths}`.
    """
    if isinstance(text_or_path, Path):
        raw_text = text_or_path.read_text(encoding="utf-8")
    elif isinstance(text_or_path, str):
        if "\n" not in text_or_path and "\r" not in text_or_path:
            cand = Path(text_or_path)
            if cand.exists() and cand.is_file():
                raw_text = cand.read_text(encoding="utf-8")
            else:
                raw_text = text_or_path
        else:
            raw_text = text_or_path
    else:
        raise TypeError(f"parse_vcd expects a str or Path, got {type(text_or_path).__name__}")

    tokens = raw_text.split()
    n_tok = len(tokens)
    idx = 0
    timescale = "50ms"
    scope_stack: List[str] = []
    # vid -> (channel_name, width)
    id_to_meta: Dict[str, Tuple[str, int]] = {}
    channel_order: List[str] = []
    channel_widths: Dict[str, int] = {}
    analog_channels: List[str] = []
    in_defs = True

    # Header parsing until $enddefinitions
    while idx < n_tok and in_defs:
        tok = tokens[idx]
        idx += 1
        if tok == "$timescale":
            ts_parts: List[str] = []
            while idx < n_tok and tokens[idx] != "$end":
                ts_parts.append(tokens[idx])
                idx += 1
            if idx < n_tok and tokens[idx] == "$end":
                idx += 1
            if ts_parts:
                timescale = "".join(ts_parts) if len(ts_parts) == 2 and ts_parts[0].isdigit() else " ".join(ts_parts)
        elif tok == "$scope":
            sc_parts: List[str] = []
            while idx < n_tok and tokens[idx] != "$end":
                sc_parts.append(tokens[idx])
                idx += 1
            if idx < n_tok and tokens[idx] == "$end":
                idx += 1
            if len(sc_parts) >= 2:
                scope_stack.append(sc_parts[1])
            elif sc_parts:
                scope_stack.append(sc_parts[0])
        elif tok == "$upscope":
            while idx < n_tok and tokens[idx] != "$end":
                idx += 1
            if idx < n_tok and tokens[idx] == "$end":
                idx += 1
            if scope_stack:
                scope_stack.pop()
        elif tok == "$var":
            v_parts: List[str] = []
            while idx < n_tok and tokens[idx] != "$end":
                v_parts.append(tokens[idx])
                idx += 1
            if idx < n_tok and tokens[idx] == "$end":
                idx += 1
            # Format: <type> <size> <identifier_code> <reference> [<bit_select>]
            if len(v_parts) >= 4:
                width = max(1, int(v_parts[1]))
                vid = v_parts[2]
                ref = v_parts[3]
                if len(scope_stack) > 1:
                    cname = ".".join(scope_stack[1:] + [ref])
                else:
                    cname = ref
                if cname in channel_widths and vid not in id_to_meta:
                    cname = ".".join(scope_stack + [ref]) if scope_stack else f"{ref}_{len(channel_order)}"
                id_to_meta[vid] = (cname, width)
                if cname not in channel_widths:
                    channel_order.append(cname)
                    channel_widths[cname] = width
                    if width > 1:
                        analog_channels.append(cname)
        elif tok == "$enddefinitions":
            while idx < n_tok and tokens[idx] != "$end":
                idx += 1
            if idx < n_tok and tokens[idx] == "$end":
                idx += 1
            in_defs = False
        elif tok.startswith("$"):
            while idx < n_tok and tokens[idx] != "$end":
                idx += 1
            if idx < n_tok and tokens[idx] == "$end":
                idx += 1

    # Value-change section parsing
    events_by_t: Dict[int, List[Tuple[str, int]]] = {}
    cur_t = 0
    seen_timestamps: List[int] = []
    seen_first_t = False

    def _parse_scalar_bit(ch: str) -> int:
        return 1 if ch == "1" else 0

    def _parse_bin_vec(bits: str) -> int:
        cleaned = bits.lower().replace("x", "0").replace("z", "0").replace("_", "")
        return int(cleaned, 2) if cleaned else 0

    while idx < n_tok:
        tok = tokens[idx]
        idx += 1
        if tok.startswith("#") and len(tok) > 1 and tok[1:].lstrip("-").isdigit():
            cur_t = int(tok[1:])
            seen_first_t = True
            seen_timestamps.append(cur_t)
            events_by_t.setdefault(cur_t, [])
            continue
        if tok == "$comment":
            while idx < n_tok and tokens[idx] != "$end":
                idx += 1
            if idx < n_tok and tokens[idx] == "$end":
                idx += 1
            continue
        if tok in ("$dumpvars", "$dumpall", "$dumpon", "$dumpoff", "$end"):
            continue
        if tok.startswith("$"):
            while idx < n_tok and tokens[idx] != "$end":
                idx += 1
            if idx < n_tok and tokens[idx] == "$end":
                idx += 1
            continue
        if tok[0] in ("b", "B") and len(tok) > 1:
            if idx < n_tok:
                vid = tokens[idx]
                idx += 1
                meta = id_to_meta.get(vid)
                if meta is not None:
                    if not seen_first_t:
                        seen_first_t = True
                        seen_timestamps.append(cur_t)
                    events_by_t.setdefault(cur_t, []).append((meta[0], _parse_bin_vec(tok[1:])))
            continue
        if tok[0] in ("r", "R") and len(tok) > 1:
            if idx < n_tok:
                vid = tokens[idx]
                idx += 1
                meta = id_to_meta.get(vid)
                if meta is not None:
                    if not seen_first_t:
                        seen_first_t = True
                        seen_timestamps.append(cur_t)
                    try:
                        val_i = int(round(float(tok[1:])))
                    except ValueError:
                        val_i = 0
                    events_by_t.setdefault(cur_t, []).append((meta[0], val_i))
            continue
        if len(tok) >= 2 and tok[0] in ("0", "1", "x", "X", "z", "Z"):
            vid = tok[1:]
            meta = id_to_meta.get(vid)
            if meta is not None:
                if not seen_first_t:
                    seen_first_t = True
                    seen_timestamps.append(cur_t)
                events_by_t.setdefault(cur_t, []).append((meta[0], _parse_scalar_bit(tok[0])))

    if not seen_timestamps:
        return {
            "timescale": timescale,
            "ticks": 0,
            "gt_range": [0, 0],
            "channels": {cn: [] for cn in channel_order},
            "analog_channels": analog_channels,
            "transitions": [],
            "widths": channel_widths,
        }

    gt_start = min(seen_timestamps)
    gt_end = max(seen_timestamps)
    cur_vals: Dict[str, int] = {cn: 0 for cn in channel_order}
    channels: Dict[str, List[int]] = {cn: [] for cn in channel_order}
    transitions: List[Dict[str, Any]] = []

    for t in range(gt_start, gt_end + 1):
        prev_snap = dict(cur_vals)
        for cn, new_v in events_by_t.get(t, ()):
            cur_vals[cn] = int(new_v)
        for cn in channel_order:
            channels[cn].append(cur_vals[cn])
            if t > gt_start and cur_vals[cn] != prev_snap[cn]:
                transitions.append(
                    {"gt": t, "channel": cn, "from": prev_snap[cn], "to": cur_vals[cn]}
                )

    return {
        "timescale": timescale,
        "ticks": gt_end - gt_start + 1,
        "gt_range": [gt_start, gt_end],
        "channels": channels,
        "analog_channels": analog_channels,
        "transitions": transitions,
        "widths": channel_widths,
    }


def _coerce_waveform_channels(wf: Any) -> Tuple[Dict[str, List[int]], int]:
    if isinstance(wf, (str, Path)):
        parsed = parse_vcd(wf)
        gt_r = parsed.get("gt_range") or [0, 0]
        return dict(parsed.get("channels") or {}), int(gt_r[0]) if gt_r else 0
    if not isinstance(wf, dict):
        raise TypeError(f"Expected waveform dict, VCD string, or Path; got {type(wf).__name__}")
    gt_r = wf.get("gt_range")
    gt_start = int(gt_r[0]) if isinstance(gt_r, (list, tuple)) and len(gt_r) >= 1 else 0
    raw_ch = wf.get("channels")
    if isinstance(raw_ch, dict):
        return {str(k): [int(v) for v in vals] for k, vals in raw_ch.items() if isinstance(vals, (list, tuple))}, gt_start
    return {
        str(k): [int(v) for v in vals]
        for k, vals in wf.items()
        if isinstance(vals, (list, tuple)) and all(isinstance(x, (int, float)) for x in vals)
    }, gt_start


def diff_waveforms(
    expected: Any,
    actual: Any,
    *,
    tolerance_gt: int = 0,
    strict_channels: bool = False,
) -> Dict[str, Any]:
    """Compare two waveforms (or `.vcd` files/strings) cycle-by-cycle with optional timing tolerance `tolerance_gt`.

    Returns `{match, mismatch_count, first_mismatch, mismatches, channels_compared, missing_channels, extra_channels, tolerance_gt, summary}`.
    """
    tol = max(0, int(tolerance_gt))
    exp_ch, exp_start = _coerce_waveform_channels(expected)
    act_ch, _act_start = _coerce_waveform_channels(actual)

    missing_channels = [c for c in exp_ch if c not in act_ch]
    extra_channels = [c for c in act_ch if c not in exp_ch]
    compared = [c for c in exp_ch if c in act_ch]

    mismatches: List[Dict[str, Any]] = []
    for mc in missing_channels:
        mismatches.append(
            {
                "gt": exp_start,
                "channel": mc,
                "expected": exp_ch[mc][0] if exp_ch[mc] else None,
                "actual": None,
                "reason": f"channel '{mc}' missing from actual waveform",
            }
        )
    if strict_channels:
        for ec in extra_channels:
            mismatches.append(
                {
                    "gt": exp_start,
                    "channel": ec,
                    "expected": None,
                    "actual": act_ch[ec][0] if act_ch[ec] else None,
                    "reason": f"unexpected extra channel '{ec}' in actual waveform",
                }
            )

    for ch in compared:
        e_vals = exp_ch[ch]
        a_vals = act_ch[ch]
        n_exp = len(e_vals)
        n_act = len(a_vals)
        cmp_len = max(n_exp, n_act) if strict_channels else n_exp
        for t in range(cmp_len):
            ev = e_vals[t] if t < n_exp else None
            av = a_vals[t] if t < n_act else None
            if ev == av:
                continue
            if ev is not None and tol > 0 and n_act > 0:
                lo = max(0, t - tol)
                hi = min(n_act - 1, t + tol)
                if any(a_vals[k] == ev for k in range(lo, hi + 1)):
                    continue
            mismatches.append(
                {
                    "gt": exp_start + t,
                    "channel": ch,
                    "expected": ev,
                    "actual": av,
                }
            )

    mismatches.sort(key=lambda m: (int(m["gt"]), str(m["channel"])))
    first = mismatches[0] if mismatches else None
    if not mismatches:
        summary = f"Waveforms match across {len(compared)} channel(s) (tolerance_gt={tol})"
    else:
        summary = (
            f"Waveform mismatch: {len(mismatches)} difference(s); first at GT {first['gt']} "
            f"channel '{first['channel']}' (expected={first['expected']}, actual={first['actual']})"
        )
    return {
        "match": len(mismatches) == 0,
        "mismatch_count": len(mismatches),
        "first_mismatch": first,
        "mismatches": mismatches,
        "channels_compared": compared,
        "missing_channels": missing_channels,
        "extra_channels": extra_channels,
        "tolerance_gt": tol,
        "summary": summary,
    }


def _static_component_delay_gt(blk: Dict[str, Any]) -> int:
    bt = _net_block_kind(blk)
    if bt == "repeater":
        return 2 * max(1, min(4, int(blk.get("delay", 1) or 1)))
    if bt in ("comparator", "torch", "observer"):
        return 2
    if bt in ("piston", "sticky_piston"):
        return 2
    return 0


def _static_is_inverting(blk: Dict[str, Any]) -> bool:
    bt = _net_block_kind(blk)
    if bt == "torch":
        return True
    if bt == "comparator" and str(blk.get("mode") or "compare").lower() == "subtract":
        return True
    return False


def detect_combinational_loops(circuit: Any) -> Dict[str, Any]:
    """Static directed cycle detection across repeater, comparator, torch, observer, and dust nets.

    Returns `{has_loops, loop_count, loops, min_period_gt}`.
    """
    c = _coerce_circuit_dict(circuit)
    pos_map: Dict[Pos, Dict[str, Any]] = {}
    for b in c.get("blocks") or []:
        if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3:
            pos_map[(int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2]))] = b

    net_rep = analyze_redstone_nets(c)
    adj: Dict[Pos, Set[Pos]] = {}

    def _add_edge(u: Pos, v: Pos) -> None:
        adj.setdefault(u, set()).add(v)
        adj.setdefault(v, set())

    for n in net_rep.get("nets") or []:
        drvs = [tuple(int(x) for x in d["pos"]) for d in (n.get("drivers") or [])]
        snks = [tuple(int(x) for x in s["pos"]) for s in (n.get("sinks") or [])]
        for u in drvs:
            for v in snks:
                _add_edge(u, v)

    # Also capture observer-watch edges (e.g. face-to-face observer clocks) and repeater side-locks
    for pos, blk in pos_map.items():
        bt = _net_block_kind(blk)
        px, py, pz = pos
        if bt == "observer":
            fac = str(blk.get("facing") or "west").lower()
            dx, dy, dz = _DIR6_DELTA.get(fac, (-1, 0, 0))
            watched = (px + dx, py + dy, pz + dz)
            wblk = pos_map.get(watched)
            if wblk is not None:
                wbt = _net_block_kind(wblk)
                if wbt in ("observer", "repeater", "comparator", "torch", "piston", "sticky_piston", "lamp", "copper_bulb", "note_block", "dust"):
                    _add_edge(watched, pos)
        elif bt == "repeater":
            fac = str(blk.get("facing") or "east").lower()
            for sdir in _SIDE_DIRS_4.get(fac, ("north", "south")):
                sd = _DIR6_DELTA[sdir]
                spos = (px + sd[0], py + sd[1], pz + sd[2])
                sblk = pos_map.get(spos)
                if sblk is not None and _net_block_kind(sblk) in ("repeater", "comparator"):
                    sfac = str(sblk.get("facing") or "east").lower()
                    if sfac == _OPP_DIR6.get(sdir):
                        _add_edge(spos, pos)

    # Extract canonical simple cycles (including length-1 self-loops like comparator subtract clock)
    canonical_seen: Set[Tuple[Pos, ...]] = set()
    raw_cycles: List[List[Pos]] = []
    max_cycles = 64

    nodes_sorted = sorted(adj.keys())
    for start in nodes_sorted:
        if len(raw_cycles) >= max_cycles:
            break
        # Direct self-loop
        if start in adj.get(start, ()):
            key = (start,)
            if key not in canonical_seen:
                canonical_seen.add(key)
                raw_cycles.append([start])

        # Iterative DFS for simple cycles starting at `start` (only traversing nodes >= start to avoid duplicates)
        stack: List[Tuple[Pos, List[Pos], List[Pos]]] = [
            (start, [start], sorted(nb for nb in adj.get(start, ()) if nb >= start and nb != start))
        ]
        while stack and len(raw_cycles) < max_cycles:
            cur, path, nbrs = stack[-1]
            if not nbrs:
                stack.pop()
                continue
            nxt = nbrs.pop()
            if nxt in path:
                continue
            if start in adj.get(nxt, ()):
                cyc = path + [nxt]
                key = tuple(cyc)
                if key not in canonical_seen:
                    canonical_seen.add(key)
                    raw_cycles.append(cyc)
            if len(path) < 24:
                next_nbrs = sorted(nb for nb in adj.get(nxt, ()) if nb > start and nb not in path)
                if next_nbrs:
                    stack.append((nxt, path + [nxt], next_nbrs))

    loops: List[Dict[str, Any]] = []
    for cyc in raw_cycles:
        nodes_info: List[Dict[str, Any]] = []
        loop_delay = 0
        inversions = 0
        for p in cyc:
            b = pos_map.get(p, {})
            d_gt = _static_component_delay_gt(b)
            loop_delay += d_gt
            if _static_is_inverting(b):
                inversions += 1
            nodes_info.append(
                {"pos": [p[0], p[1], p[2]], "type": _net_block_kind(b), "delay_gt": d_gt}
            )
        if loop_delay == 0:
            period_gt = 0
        elif inversions % 2 == 1:
            period_gt = max(2, loop_delay * 2)
        else:
            period_gt = max(2, loop_delay)
        loops.append(
            {
                "length": len(cyc),
                "nodes": nodes_info,
                "loop_delay_gt": loop_delay,
                "period_gt": period_gt,
                "inversions": inversions,
                "is_oscillator": (inversions % 2 == 1) or any(n["type"] in ("observer", "repeater") for n in nodes_info),
            }
        )

    loops.sort(key=lambda lp: (int(lp["period_gt"]), int(lp["length"])))
    min_period_gt = min((int(lp["period_gt"]) for lp in loops), default=None)
    return {
        "has_loops": len(loops) > 0,
        "loop_count": len(loops),
        "loops": loops,
        "min_period_gt": min_period_gt,
    }


_PISTON_IMMOVABLE_TYPES: Set[str] = {
    "obsidian",
    "crying_obsidian",
    "bedrock",
    "respawn_anchor",
    "reinforced_deepslate",
    "end_portal_frame",
    "end_portal",
    "end_gateway",
    "nether_portal",
    "command_block",
    "repeating_command_block",
    "chain_command_block",
    "structure_block",
    "jigsaw",
    "barrier",
    "light",
    "spawner",
    "mob_spawner",
    "trial_spawner",
    "vault",
    "beacon",
    "lodestone",
    "budding_amethyst",
    "enchanting_table",
    "ender_chest",
    "grindstone",
    "anvil",
    "chipped_anvil",
    "damaged_anvil",
    "piston_head",
    "moving_piston",
    "b36",
}

_PISTON_BE_IMMOVABLE_TYPES: Set[str] = {
    "container",
    "chest",
    "trapped_chest",
    "copper_chest",
    "barrel",
    "hopper",
    "dropper",
    "dispenser",
    "crafter",
    "furnace",
    "blast_furnace",
    "smoker",
    "brewing_stand",
    "lectern",
    "jukebox",
    "chiseled_bookshelf",
    "decorated_pot",
    "beehive",
    "bee_nest",
    "campfire",
    "soul_campfire",
    "shulker_box",
    "shelf",
    "sculk_sensor",
    "calibrated_sculk_sensor",
    "sculk_catalyst",
    "sculk_shrieker",
    "daylight_detector",
}

_PISTON_BREAKABLE_TYPES: Set[str] = {
    "air",
    "water",
    "lava",
    "bubble_column",
    "dust",
    "torch",
    "lever",
    "button",
    "repeater",
    "comparator",
    "tripwire",
    "tripwire_hook",
    "oak_pressure_plate",
    "stone_pressure_plate",
    "light_weighted_pressure_plate",
    "heavy_weighted_pressure_plate",
    "rail",
    "powered_rail",
    "detector_rail",
    "activator_rail",
    "snow",
    "fire",
    "soul_fire",
    "carpet",
    "white_carpet",
    "open_eyeblossom",
    "closed_eyeblossom",
    "pale_hanging_moss",
    "pink_petals",
    "spore_blossom",
    "resin_clump",
    "melon_stem",
    "pumpkin_stem",
    "attached_melon_stem",
    "attached_pumpkin_stem",
    "turtle_egg",
    "amethyst_cluster",
    "small_amethyst_bud",
    "medium_amethyst_bud",
    "large_amethyst_bud",
    "pointed_dripstone",
    "big_dripleaf",
    "big_dripleaf_stem",
    "flower_pot",
    "sugar_cane",
    "wheat",
    "carrots",
    "potatoes",
    "beetroots",
}


def _piston_block_category(blk: Optional[Dict[str, Any]], *, movable_be: bool = False) -> str:
    """Return 'empty' | 'breakable' | 'immovable' | 'slime' | 'honey' | 'glazed' | 'solid'."""
    if blk is None:
        return "empty"
    bt = str(blk.get("type") or "").strip().lower()
    if bt in ("air", ""):
        return "empty"
    if bt in ("slime", "slime_block"):
        return "slime"
    if bt in ("honey", "honey_block"):
        return "honey"
    if bt == "glazed_terracotta" or bt.endswith("_glazed_terracotta"):
        return "glazed"
    if bt in ("piston", "sticky_piston"):
        return "immovable" if bool(blk.get("extended")) else "solid"
    if bt in _PISTON_IMMOVABLE_TYPES:
        return "immovable"
    if bt.endswith("_bed") or bt.endswith("_banner") or bt.endswith("_sign") or bt.endswith("_door"):
        return "immovable"
    if bt in _PISTON_BREAKABLE_TYPES or bt.endswith(("_button", "_pressure_plate", "_carpet", "_rail")):
        return "breakable"
    if bt in _PISTON_BE_IMMOVABLE_TYPES or bt.endswith(("_shulker_box", "_copper_chest", "_shelf")):
        # Note: shulker boxes pop/break when pushed in vanilla Java; other BEs are immovable unless MBE enabled
        if bt == "shulker_box" or bt.endswith("_shulker_box") or (bt == "container" and str(blk.get("kind") or "") == "shulker_box"):
            return "breakable"
        return "solid" if movable_be else "immovable"
    return "solid"


def check_piston_push_chains(circuit: Any, *, push_limit: int = 12) -> Dict[str, Any]:
    """Static Mojang-exact BFS over slime/honey/solid push chains ahead of every piston.

    Flags `push_limit_exceeded` (`> 12` blocks pushed) and `immovable_block` jams (e.g., obsidian,
    bedrock, extended pistons, or non-movable block entities in the push/sticky chain).
    Returns `{ok, piston_count, max_push_count, violation_count, violations, pistons}`.
    """
    c = _coerce_circuit_dict(circuit)
    limit = max(1, int(push_limit))
    env = c.get("environment") if isinstance(c.get("environment"), dict) else {}
    ver_s = str(c.get("version") or "java_1_21_4").lower()
    movable_be = bool(env.get("movable_block_entities")) or ver_s.startswith("bedrock")

    pos_map: Dict[Pos, Dict[str, Any]] = {}
    for b in c.get("blocks") or []:
        if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3:
            pos_map[(int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2]))] = b

    pistons_out: List[Dict[str, Any]] = []
    all_violations: List[Dict[str, Any]] = []

    piston_positions = sorted(
        p for p, b in pos_map.items() if str(b.get("type") or "").lower() in ("piston", "sticky_piston")
    )

    for ppos in piston_positions:
        pblk = pos_map[ppos]
        ptype = str(pblk.get("type") or "piston").lower()
        fac = str(pblk.get("facing") or "east").lower()
        dx, dy, dz = _DIR6_DELTA.get(fac, (1, 0, 0))
        front = (ppos[0] + dx, ppos[1] + dy, ppos[2] + dz)

        to_push: List[Pos] = []
        visited: Set[Pos] = set()
        immovable_hits: List[Tuple[Pos, str]] = []
        seen_imm: Set[Pos] = set()
        scan_cap = max(limit + 32, 64)

        def _add_line(origin: Pos) -> None:
            cur = origin
            while len(to_push) < scan_cap:
                if cur == ppos:
                    if cur not in seen_imm:
                        seen_imm.add(cur)
                        immovable_hits.append((cur, ptype))
                    return
                if cur in visited:
                    return
                blk_c = pos_map.get(cur)
                cat = _piston_block_category(blk_c, movable_be=movable_be)
                if cat in ("empty", "breakable"):
                    return
                if cat == "immovable":
                    if cur not in seen_imm:
                        seen_imm.add(cur)
                        immovable_hits.append((cur, _net_block_kind(blk_c or {})))
                    return
                visited.add(cur)
                to_push.append(cur)
                cur = (cur[0] + dx, cur[1] + dy, cur[2] + dz)

        _add_line(front)
        scan_idx = 0
        while scan_idx < len(to_push) and len(to_push) < scan_cap:
            cur_p = to_push[scan_idx]
            scan_idx += 1
            cur_cat = _piston_block_category(pos_map.get(cur_p), movable_be=movable_be)
            if cur_cat not in ("slime", "honey"):
                continue
            for ndx, ndy, ndz in _DIR6_DELTA.values():
                nb = (cur_p[0] + ndx, cur_p[1] + ndy, cur_p[2] + ndz)
                if nb == ppos or nb in visited:
                    continue
                nb_blk = pos_map.get(nb)
                nb_cat = _piston_block_category(nb_blk, movable_be=movable_be)
                if nb_cat in ("empty", "breakable", "glazed"):
                    continue
                if (cur_cat == "slime" and nb_cat == "honey") or (cur_cat == "honey" and nb_cat == "slime"):
                    continue
                if nb_cat == "immovable":
                    if nb not in seen_imm:
                        seen_imm.add(nb)
                        immovable_hits.append((nb, _net_block_kind(nb_blk or {})))
                    continue
                _add_line(nb)

        p_viols: List[Dict[str, Any]] = []
        for imm_p, imm_t in immovable_hits:
            v_obj = {
                "code": "immovable_block",
                "piston_pos": [ppos[0], ppos[1], ppos[2]],
                "facing": fac,
                "blocker_pos": [imm_p[0], imm_p[1], imm_p[2]],
                "blocker_type": imm_t,
                "message": f"{ptype}@{ppos} facing {fac} jammed by immovable {imm_t}@{imm_p}",
            }
            p_viols.append(v_obj)
            all_violations.append(v_obj)
        if len(to_push) > limit:
            v_obj = {
                "code": "push_limit_exceeded",
                "piston_pos": [ppos[0], ppos[1], ppos[2]],
                "facing": fac,
                "push_count": len(to_push),
                "push_limit": limit,
                "message": f"{ptype}@{ppos} facing {fac} push chain has {len(to_push)} blocks (exceeds limit of {limit})",
            }
            p_viols.append(v_obj)
            all_violations.append(v_obj)

        pistons_out.append(
            {
                "piston_pos": [ppos[0], ppos[1], ppos[2]],
                "type": ptype,
                "facing": fac,
                "push_count": len(to_push),
                "pushed_positions": [[p[0], p[1], p[2]] for p in to_push],
                "ok": len(p_viols) == 0,
                "violations": p_viols,
            }
        )

    return {
        "ok": len(all_violations) == 0,
        "piston_count": len(pistons_out),
        "max_push_count": max((int(p["push_count"]) for p in pistons_out), default=0),
        "push_limit": limit,
        "violation_count": len(all_violations),
        "violations": all_violations,
        "pistons": pistons_out,
    }


# =============================================================================
# WAVE 19: STATIC TIMING ANALYSIS (STA) & VCD STIMULUS REPLAY
# =============================================================================

def _sta_component_delay_gt(blk: Dict[str, Any]) -> int:
    """Exact Java 1.21.4 component propagation delay in Game Ticks (GT)."""
    bt = _net_block_kind(blk)
    if bt == "repeater":
        return 2 * max(1, min(4, int(blk.get("delay", 1) or 1)))
    if bt in ("comparator", "torch", "observer", "copper_bulb") or bt.endswith("_copper_bulb"):
        return 2
    if bt in ("piston", "sticky_piston"):
        return 3
    if bt == "dust":
        return 0
    return 0


def analyze_timing_paths(
    circuit: Any,
    target_gt: Optional[int] = None,
) -> Dict[str, Any]:
    """Static Timing Analysis (STA) walking the redstone netlist DAG with exact Java 1.21.4 delays.

    Delays (GT):
      - repeater: `2 * delay` (2..8 GT)
      - comparator: `2` GT
      - torch: `2` GT
      - observer: `2` GT
      - copper_bulb: `2` GT
      - piston / sticky_piston: `3` GT
      - dust / wire: `0` GT

    Computes `critical_path_gt`, `critical_path_nodes`, `critical_path_edges`,
    `min_arrival_gt` & `max_arrival_gt` per output port, `slack_by_path` (when `target_gt` given),
    and `reconvergent_skew_warnings` where two paths from the same input/fanout converge at a
    gate with `|t_a - t_b| > 0`.
    """
    c = _coerce_circuit_dict(circuit)
    cname = str(c.get("name") or "circuit")
    pos_map: Dict[Pos, Dict[str, Any]] = {}
    for b in c.get("blocks") or []:
        if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3:
            pos_map[(int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2]))] = b

    in_port_by_pos: Dict[Pos, str] = {}
    in_port_order: List[Tuple[str, Pos]] = []
    for p in c.get("inputs") or []:
        if isinstance(p, dict) and p.get("pos") and len(p["pos"]) >= 3:
            pt = (int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))
            pname = str(p.get("name") or "IN")
            in_port_by_pos[pt] = pname
            in_port_order.append((pname, pt))

    out_port_by_pos: Dict[Pos, str] = {}
    out_port_order: List[Tuple[str, Pos]] = []
    for p in c.get("outputs") or []:
        if isinstance(p, dict) and p.get("pos") and len(p["pos"]) >= 3:
            pt = (int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))
            pname = str(p.get("name") or "OUT")
            out_port_by_pos[pt] = pname
            out_port_order.append((pname, pt))

    net_rep = analyze_redstone_nets(c)
    raw_adj: Dict[Pos, Set[Pos]] = {}
    edge_net_id: Dict[Tuple[Pos, Pos], str] = {}
    all_nodes: Set[Pos] = set(in_port_by_pos.keys()) | set(out_port_by_pos.keys())

    def _add_raw_edge(u: Pos, v: Pos, net_id: Optional[str] = None) -> None:
        if u == v:
            return
        raw_adj.setdefault(u, set()).add(v)
        raw_adj.setdefault(v, set())
        all_nodes.add(u)
        all_nodes.add(v)
        if net_id is not None and (u, v) not in edge_net_id:
            edge_net_id[(u, v)] = net_id

    for n in net_rep.get("nets") or []:
        nid = str(n.get("net_id") or "")
        drvs = [tuple(int(x) for x in d["pos"]) for d in (n.get("drivers") or [])]
        snks = [tuple(int(x) for x in s["pos"]) for s in (n.get("sinks") or [])]
        dust_pts = {tuple(int(x) for x in dp) for dp in (n.get("dust_positions") or [])}

        # Include input/output ports sitting directly on dust wire
        eff_drvs = list(drvs)
        for dp in sorted(dust_pts):
            if dp in in_port_by_pos and dp not in eff_drvs:
                eff_drvs.append(dp)
        eff_snks = list(snks)
        for dp in sorted(dust_pts):
            if dp in out_port_by_pos and dp not in eff_snks:
                eff_snks.append(dp)

        for u in eff_drvs:
            for v in eff_snks:
                _add_raw_edge(u, v, nid)

    # Observer watch edges, repeater side-locks, and comparator reading copper_bulb / state blocks
    for pos, blk in pos_map.items():
        bt = _net_block_kind(blk)
        px, py, pz = pos
        if bt == "observer":
            fac = str(blk.get("facing") or "west").lower()
            dx, dy, dz = _DIR6_DELTA.get(fac, (-1, 0, 0))
            watched = (px + dx, py + dy, pz + dz)
            wblk = pos_map.get(watched)
            if wblk is not None:
                wbt = _net_block_kind(wblk)
                if wbt in (
                    "observer", "repeater", "comparator", "torch",
                    "piston", "sticky_piston", "lamp", "copper_bulb",
                    "note_block", "dust", "lever", "button",
                ) or wbt.endswith("_copper_bulb"):
                    _add_raw_edge(watched, pos)
        elif bt == "repeater":
            fac = str(blk.get("facing") or "east").lower()
            for sdir in _SIDE_DIRS_4.get(fac, ("north", "south")):
                sd = _DIR6_DELTA[sdir]
                spos = (px + sd[0], py + sd[1], pz + sd[2])
                sblk = pos_map.get(spos)
                if sblk is not None and _net_block_kind(sblk) in ("repeater", "comparator"):
                    sfac = str(sblk.get("facing") or "east").lower()
                    if sfac == _OPP_DIR6.get(sdir):
                        _add_raw_edge(spos, pos)
        elif bt == "comparator":
            fac = str(blk.get("facing") or "east").lower()
            rear_d = _DIR6_DELTA.get(_OPP_DIR6.get(fac, "west"), (-1, 0, 0))
            rpos = (px + rear_d[0], py + rear_d[1], pz + rear_d[2])
            rblk = pos_map.get(rpos)
            if rblk is not None:
                rbt = _net_block_kind(rblk)
                if rbt == "copper_bulb" or rbt.endswith("_copper_bulb") or rbt in ("container", "lectern", "chiseled_bookshelf", "cauldron"):
                    _add_raw_edge(rpos, pos)

    for nd in all_nodes:
        raw_adj.setdefault(nd, set())

    # Break any back-edges via deterministic DFS so STA never hangs on oscillators/loops
    dfs_state: Dict[Pos, int] = {}  # 0=unvisited, 1=visiting, 2=done
    dag_adj: Dict[Pos, List[Pos]] = {nd: [] for nd in all_nodes}
    dag_preds: Dict[Pos, List[Pos]] = {nd: [] for nd in all_nodes}
    back_edges: List[Tuple[Pos, Pos]] = []

    dfs_roots: List[Pos] = []
    seen_roots: Set[Pos] = set()
    for _pname, ipt in in_port_order:
        if ipt in all_nodes and ipt not in seen_roots:
            dfs_roots.append(ipt)
            seen_roots.add(ipt)
    # Add zero-indegree nodes first, then any remaining nodes in sorted order
    raw_indeg: Dict[Pos, int] = {nd: 0 for nd in all_nodes}
    for u, nbrs in raw_adj.items():
        for v in nbrs:
            raw_indeg[v] = raw_indeg.get(v, 0) + 1
    for nd in sorted(all_nodes):
        if raw_indeg.get(nd, 0) == 0 and nd not in seen_roots:
            dfs_roots.append(nd)
            seen_roots.add(nd)
    for nd in sorted(all_nodes):
        if nd not in seen_roots:
            dfs_roots.append(nd)
            seen_roots.add(nd)

    for root in dfs_roots:
        if dfs_state.get(root, 0) != 0:
            continue
        dfs_state[root] = 1
        stack: List[Tuple[Pos, List[Pos], int]] = [(root, sorted(raw_adj.get(root, ())), 0)]
        while stack:
            u, nbrs, idx = stack[-1]
            if idx >= len(nbrs):
                dfs_state[u] = 2
                stack.pop()
                continue
            v = nbrs[idx]
            stack[-1] = (u, nbrs, idx + 1)
            st_v = dfs_state.get(v, 0)
            if st_v == 1:
                back_edges.append((u, v))
            else:
                dag_adj[u].append(v)
                dag_preds[v].append(u)
                if st_v == 0:
                    dfs_state[v] = 1
                    stack.append((v, sorted(raw_adj.get(v, ())), 0))

    # Topological order on acyclic DAG via Kahn's algorithm
    in_deg: Dict[Pos, int] = {nd: len(dag_preds[nd]) for nd in all_nodes}
    ready: deque[Pos] = deque(sorted(nd for nd, d in in_deg.items() if d == 0))
    topo: List[Pos] = []
    while ready:
        u = ready.popleft()
        topo.append(u)
        for v in dag_adj[u]:
            in_deg[v] -= 1
            if in_deg[v] == 0:
                ready.append(v)

    node_delay: Dict[Pos, int] = {nd: _sta_component_delay_gt(pos_map.get(nd, {})) for nd in all_nodes}

    # Global source seeds: declared input ports, or all 0-indegree nodes when no inputs declared
    source_nodes: Set[Pos] = set(in_port_by_pos.keys())
    if not source_nodes:
        source_nodes = {nd for nd in all_nodes if len(dag_preds[nd]) == 0}
    else:
        # Also seed any 0-indegree node that feeds into an output not reached by declared inputs
        for nd in all_nodes:
            if len(dag_preds[nd]) == 0 and nd not in source_nodes and nd not in out_port_by_pos:
                bt = _net_block_kind(pos_map.get(nd, {}))
                if bt in ("lever", "button", "redstone_block", "torch", "observer", "daylight_detector", "container"):
                    source_nodes.add(nd)

    min_arr: Dict[Pos, int] = {}
    max_arr: Dict[Pos, int] = {}
    max_pred: Dict[Pos, Optional[Pos]] = {}

    for nd in topo:
        d_nd = node_delay[nd]
        preds_reach = [u for u in dag_preds[nd] if u in max_arr]
        if nd in in_port_by_pos and not preds_reach:
            min_arr[nd] = d_nd
            max_arr[nd] = d_nd
            max_pred[nd] = None
        elif preds_reach:
            best_min = min(min_arr[u] + d_nd for u in preds_reach)
            best_u = max(preds_reach, key=lambda u: (max_arr[u], u))
            best_max = max_arr[best_u] + d_nd
            if nd in source_nodes:
                if d_nd < best_min:
                    best_min = d_nd
                if d_nd > best_max:
                    best_max = d_nd
                    best_u = None  # type: ignore[assignment]
            min_arr[nd] = best_min
            max_arr[nd] = best_max
            max_pred[nd] = best_u
        elif nd in source_nodes:
            min_arr[nd] = d_nd
            max_arr[nd] = d_nd
            max_pred[nd] = None

    def _node_meta(p: Pos) -> Dict[str, Any]:
        blk = pos_map.get(p, {})
        port = in_port_by_pos.get(p) or out_port_by_pos.get(p)
        return {
            "pos": [p[0], p[1], p[2]],
            "type": _net_block_kind(blk),
            "port": port,
            "delay_gt": node_delay.get(p, 0),
            "arrival_gt": max_arr.get(p, 0),
            "min_arrival_gt": min_arr.get(p, 0),
        }

    def _reconstruct_max_path(target_p: Pos, pred_map: Dict[Pos, Optional[Pos]]) -> List[Pos]:
        seq: List[Pos] = []
        seen_p: Set[Pos] = set()
        cur: Optional[Pos] = target_p
        while cur is not None and cur not in seen_p:
            seen_p.add(cur)
            seq.append(cur)
            cur = pred_map.get(cur)
        seq.reverse()
        return seq

    # Per-output-port arrival times & per (input -> output) path breakdown
    min_arrival_gt: Dict[str, int] = {}
    max_arrival_gt: Dict[str, int] = {}
    paths_out: List[Dict[str, Any]] = []
    slack_by_path: Dict[str, int] = {}

    for oname, opt in out_port_order:
        if opt in max_arr:
            min_arrival_gt[oname] = int(min_arr[opt])
            max_arrival_gt[oname] = int(max_arr[opt])

    # Run per-source DP for exact (input -> output) paths AND reconvergent skew detection
    candidate_origins: List[Pos] = []
    seen_orig: Set[Pos] = set()
    for _pname, ipt in in_port_order:
        if ipt in all_nodes and ipt not in seen_orig:
            candidate_origins.append(ipt)
            seen_orig.add(ipt)
    for nd in topo:
        if len(dag_adj[nd]) >= 2 and nd not in seen_orig:
            candidate_origins.append(nd)
            seen_orig.add(nd)

    reconvergent_skew_warnings: List[Dict[str, Any]] = []
    seen_skew_keys: Set[Tuple[Pos, Pos]] = set()
    out_set = {opt for _, opt in out_port_order}

    for src in candidate_origins:
        s_min: Dict[Pos, int] = {src: node_delay[src]}
        s_max: Dict[Pos, int] = {src: node_delay[src]}
        s_pred: Dict[Pos, Optional[Pos]] = {src: None}

        for nd in topo:
            if nd == src:
                continue
            r_preds = [u for u in dag_preds[nd] if u in s_max]
            if not r_preds:
                continue
            d_nd = node_delay[nd]
            u_fast = min(r_preds, key=lambda u: (s_min[u], u))
            u_slow = max(r_preds, key=lambda u: (s_max[u], u))
            t_fast = s_min[u_fast] + d_nd
            t_slow = s_max[u_slow] + d_nd
            s_min[nd] = t_fast
            s_max[nd] = t_slow
            s_pred[nd] = u_slow

            # True reconvergent fanout: >= 2 DISTINCT predecessors of `nd` reachable from `src` with different arrival times
            if len(r_preds) >= 2 and u_fast != u_slow and (t_slow - t_fast) > 0:
                if (src, nd) not in seen_skew_keys:
                    seen_skew_keys.add((src, nd))
                    src_lbl = in_port_by_pos.get(src) or f"{_net_block_kind(pos_map.get(src, {}))}@{list(src)}"
                    nd_lbl = out_port_by_pos.get(nd) or f"{_net_block_kind(pos_map.get(nd, {}))}@{list(nd)}"
                    reconvergent_skew_warnings.append(
                        {
                            "source_pos": [src[0], src[1], src[2]],
                            "source_port": in_port_by_pos.get(src),
                            "source_type": _net_block_kind(pos_map.get(src, {})),
                            "converge_pos": [nd[0], nd[1], nd[2]],
                            "converge_port": out_port_by_pos.get(nd),
                            "converge_type": _net_block_kind(pos_map.get(nd, {})),
                            "fast_path_gt": int(t_fast),
                            "slow_path_gt": int(t_slow),
                            "skew_gt": int(t_slow - t_fast),
                            "fast_predecessor": [u_fast[0], u_fast[1], u_fast[2]],
                            "slow_predecessor": [u_slow[0], u_slow[1], u_slow[2]],
                            "message": (
                                f"Reconvergent skew of {t_slow - t_fast} GT at {nd_lbl} from {src_lbl} "
                                f"(fast={t_fast} GT vs slow={t_slow} GT)"
                            ),
                        }
                    )

        # Record input->output paths when src is a declared input port
        if src in in_port_by_pos:
            iname = in_port_by_pos[src]
            for oname, opt in out_port_order:
                if opt in s_max and opt in out_set:
                    pkey = f"{iname}->{oname}"
                    p_seq = _reconstruct_max_path(opt, s_pred)
                    slack_v = (int(target_gt) - int(s_max[opt])) if target_gt is not None else None
                    if slack_v is not None:
                        slack_by_path[pkey] = slack_v
                    paths_out.append(
                        {
                            "path": pkey,
                            "input": iname,
                            "output": oname,
                            "min_gt": int(s_min[opt]),
                            "max_gt": int(s_max[opt]),
                            "skew_gt": int(s_max[opt] - s_min[opt]),
                            "slack_gt": slack_v,
                            "nodes": [
                                {
                                    "pos": [p[0], p[1], p[2]],
                                    "type": _net_block_kind(pos_map.get(p, {})),
                                    "port": in_port_by_pos.get(p) or out_port_by_pos.get(p),
                                    "delay_gt": node_delay.get(p, 0),
                                    "arrival_gt": int(s_max.get(p, 0)),
                                }
                                for p in p_seq
                            ],
                        }
                    )

    # Choose overall critical-path sink (prefer declared output ports; fall back to any reachable node)
    crit_target: Optional[Pos] = None
    if out_port_order:
        reach_outs = [opt for _oname, opt in out_port_order if opt in max_arr]
        if reach_outs:
            crit_target = max(reach_outs, key=lambda p: (max_arr[p], p))
    if crit_target is None and max_arr:
        crit_target = max(max_arr.keys(), key=lambda p: (max_arr[p], p))

    if crit_target is not None:
        crit_gt = int(max_arr[crit_target])
        crit_seq = _reconstruct_max_path(crit_target, max_pred)
        crit_nodes = [_node_meta(p) for p in crit_seq]
        crit_edges = [
            {
                "from": [crit_seq[i][0], crit_seq[i][1], crit_seq[i][2]],
                "to": [crit_seq[i + 1][0], crit_seq[i + 1][1], crit_seq[i + 1][2]],
                "net_id": edge_net_id.get((crit_seq[i], crit_seq[i + 1])),
                "delay_gt": node_delay.get(crit_seq[i + 1], 0),
                "arrival_gt": int(max_arr.get(crit_seq[i + 1], 0)),
            }
            for i in range(len(crit_seq) - 1)
        ]
    else:
        crit_gt = 0
        crit_nodes = []
        crit_edges = []

    # Populate slack_by_path for output ports if no input->output paths were emitted
    if target_gt is not None and not slack_by_path:
        if max_arrival_gt:
            for oname, m_gt in max_arrival_gt.items():
                slack_by_path[oname] = int(target_gt) - int(m_gt)
        else:
            slack_by_path["critical_path"] = int(target_gt) - crit_gt

    reconvergent_skew_warnings.sort(key=lambda w: (-int(w["skew_gt"]), tuple(w["converge_pos"])))
    node_arrivals = {
        f"{p[0]},{p[1]},{p[2]}": {
            "min_gt": int(min_arr[p]),
            "max_gt": int(max_arr[p]),
            "delay_gt": int(node_delay.get(p, 0)),
        }
        for p in sorted(max_arr.keys())
    }
    meets_timing = (crit_gt <= int(target_gt)) if target_gt is not None else None
    worst_slack_gt = (int(target_gt) - crit_gt) if target_gt is not None else None

    summary = (
        f"STA [{cname}]: critical_path={crit_gt} GT ({len(crit_nodes)} nodes), "
        f"{len(max_arrival_gt)} output(s), {len(reconvergent_skew_warnings)} skew warning(s)"
        + (f", target={int(target_gt)} GT (slack={worst_slack_gt:+d} GT, {'PASS' if meets_timing else 'FAIL'})" if target_gt is not None else "")
        + (f", {len(back_edges)} loop back-edge(s) broken" if back_edges else "")
    )
    return {
        "circuit": cname,
        "critical_path_gt": crit_gt,
        "critical_path_nodes": crit_nodes,
        "critical_path_edges": crit_edges,
        "min_arrival_gt": min_arrival_gt,
        "max_arrival_gt": max_arrival_gt,
        "target_gt": int(target_gt) if target_gt is not None else None,
        "meets_timing": meets_timing,
        "worst_slack_gt": worst_slack_gt,
        "slack_by_path": slack_by_path,
        "paths": paths_out,
        "reconvergent_skew_warnings": reconvergent_skew_warnings,
        "skew_warning_count": len(reconvergent_skew_warnings),
        "has_loops": len(back_edges) > 0,
        "broken_back_edges": [
            {"from": list(u), "to": list(v)} for u, v in back_edges
        ],
        "node_arrivals": node_arrivals,
        "summary": summary,
    }


def vcd_to_actions(
    vcd_or_path: Union[str, Path, Dict[str, Any]],
    input_ports: Optional[Any] = None,
    scale_gt: int = 1,
) -> List[Dict[str, Any]]:
    """Convert a parsed `.vcd` (or raw VCD text / `.vcd` file path) into an RSEngineMC `actions` list.

    Each action has the form `{"gt": <int>, "type": "set_input", "port": <str>, "value": <int>}`.
    - `input_ports`: optional collection of port names (or circuit dict/CircuitBuilder whose `inputs`
      are extracted) used to filter which VCD channels become input stimuli. When `None`, all channels
      in the VCD are included.
    - `scale_gt`: positive integer multiplier applied to every VCD timestamp (default `1`).
    """
    scale = max(1, int(scale_gt))
    if isinstance(vcd_or_path, dict) and isinstance(vcd_or_path.get("channels"), dict):
        parsed = vcd_or_path
    else:
        parsed = parse_vcd(vcd_or_path)  # type: ignore[arg-type]

    channels: Dict[str, List[int]] = parsed.get("channels") or {}
    gt_range = parsed.get("gt_range") or [0, 0]
    gt_start = int(gt_range[0]) if isinstance(gt_range, (list, tuple)) and gt_range else 0

    allowed: Optional[Set[str]] = None
    if input_ports is not None:
        if hasattr(input_ports, "to_dict") and callable(input_ports.to_dict):
            input_ports = input_ports.to_dict()
        if isinstance(input_ports, dict) and isinstance(input_ports.get("inputs"), list):
            allowed = {str(p["name"]) for p in input_ports["inputs"] if isinstance(p, dict) and p.get("name")}
        elif isinstance(input_ports, str):
            allowed = {input_ports}
        else:
            allowed = {str(p) for p in input_ports}

    selected_channels = [
        ch for ch in channels.keys() if (allowed is None or ch in allowed)
    ]
    ch_rank = {ch: idx for idx, ch in enumerate(selected_channels)}

    actions: List[Dict[str, Any]] = []
    for ch in selected_channels:
        vals = [int(v) for v in (channels.get(ch) or [])]
        if not vals:
            continue
        # Emit initial non-zero level at gt_start so initial HIGH inputs are faithfully replayed
        if vals[0] != 0:
            actions.append(
                {
                    "gt": gt_start * scale,
                    "type": "set_input",
                    "port": ch,
                    "value": int(vals[0]),
                }
            )
        for i in range(1, len(vals)):
            if vals[i] != vals[i - 1]:
                actions.append(
                    {
                        "gt": (gt_start + i) * scale,
                        "type": "set_input",
                        "port": ch,
                        "value": int(vals[i]),
                    }
                )

    actions.sort(key=lambda a: (int(a["gt"]), ch_rank.get(str(a["port"]), 0)))
    return actions


def sta_markdown(report: Dict[str, Any]) -> str:
    """Format an `analyze_timing_paths(...)` Static Timing Analysis report into crisp GitHub-flavored Markdown (zero emojis)."""
    cname = str(report.get("circuit") or "circuit")
    crit_gt = int(report.get("critical_path_gt", 0))
    crit_nodes = list(report.get("critical_path_nodes") or [])
    min_arr = dict(report.get("min_arrival_gt") or {})
    max_arr = dict(report.get("max_arrival_gt") or {})
    target_gt = report.get("target_gt")
    meets = report.get("meets_timing")
    worst_slack = report.get("worst_slack_gt")
    paths = list(report.get("paths") or [])
    skews = list(report.get("reconvergent_skew_warnings") or [])
    broken = list(report.get("broken_back_edges") or [])

    lines: List[str] = [f"### Static Timing Analysis: `{cname}`", ""]
    status_bits = [f"**Critical Path:** `{crit_gt} GT` ({len(crit_nodes)} nodes)"]
    if target_gt is not None:
        st_txt = "PASS" if meets else "FAIL"
        sl_txt = f"{int(worst_slack):+d} GT" if worst_slack is not None else "--"
        status_bits.append(f"**Target:** `{int(target_gt)} GT` (slack `{sl_txt}`, **{st_txt}**)")
    status_bits.append(f"**Skew Warnings:** `{len(skews)}`")
    if broken:
        status_bits.append(f"**Loop Back-Edges Broken:** `{len(broken)}`")
    lines.append(" | ".join(status_bits))
    lines.append("")

    if crit_nodes:
        chain = " -> ".join(
            f"{(str(n['port']) + ':' if n.get('port') else '')}{n.get('type', '?')}@{tuple(n.get('pos', []))} (+{int(n.get('arrival_gt', 0))} GT)"
            for n in crit_nodes
        )
        lines.append(f"**Critical Path Chain:** `{chain}`")
        lines.append("")

    if max_arr:
        lines.append("#### Output Arrival Window")
        lines.append("")
        lines.append("| Output | Min Arrival (GT) | Max Arrival (GT) | Skew (GT) |")
        lines.append("| --- | ---: | ---: | ---: |")
        for oname in sorted(max_arr.keys()):
            mn = int(min_arr.get(oname, max_arr[oname]))
            mx = int(max_arr[oname])
            lines.append(f"| `{oname}` | {mn} | {mx} | {mx - mn} |")
        lines.append("")

    if paths:
        lines.append("#### Input-to-Output Timing Paths")
        lines.append("")
        if target_gt is not None:
            lines.append("| Path | Min (GT) | Max (GT) | Skew (GT) | Slack (GT) | Status |")
            lines.append("| --- | ---: | ---: | ---: | ---: | --- |")
            for p in paths:
                sl = p.get("slack_gt")
                sl_s = f"{int(sl):+d}" if sl is not None else "--"
                st_s = "PASS" if (sl is None or int(sl) >= 0) else "FAIL"
                lines.append(
                    f"| `{p.get('path', '')}` | {int(p.get('min_gt', 0))} | {int(p.get('max_gt', 0))} | "
                    f"{int(p.get('skew_gt', 0))} | {sl_s} | {st_s} |"
                )
        else:
            lines.append("| Path | Min (GT) | Max (GT) | Skew (GT) |")
            lines.append("| --- | ---: | ---: | ---: |")
            for p in paths:
                lines.append(
                    f"| `{p.get('path', '')}` | {int(p.get('min_gt', 0))} | {int(p.get('max_gt', 0))} | {int(p.get('skew_gt', 0))} |"
                )
        lines.append("")

    if skews:
        lines.append("#### Reconvergent Skew Warnings")
        lines.append("")
        for sw in skews:
            lines.append(f"- **[SKEW +{int(sw.get('skew_gt', 0))} GT]** {sw.get('message', '')}")
        lines.append("")
    else:
        lines.append("Reconvergent skew warnings: `0` (balanced).")
        lines.append("")

    return "\n".join(lines)
