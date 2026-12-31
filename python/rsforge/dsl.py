"""Fluent 3D Redstone Circuit Builder DSL for AI agents and engineers."""

from __future__ import annotations
from typing import Dict, List, Optional, Set, Tuple, Any

Pos = Tuple[int, int, int]


class CircuitBuilder:
    """Ergonomic 3D voxel & physics builder supporting all Minecraft versions & real blocks."""

    def __init__(self, name: str = "circuit", version: str = "java_1_21", world_time: int = 6000):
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
            version=data.get("version", "java_1_21"),
            world_time=int(data["world_time"]) if data.get("world_time") is not None else 6000,
        )
        if isinstance(data.get("environment"), dict):
            b._environment = dict(data["environment"])
        for entry in data.get("blocks", []):
            pos = tuple(entry["pos"])
            blk = {k: v for k, v in entry.items() if k != "pos"}
            b._blocks[pos] = blk
        for inv in data.get("inventories", []):
            pos = tuple(inv["pos"])
            b._inventories[pos] = {k: v for k, v in inv.items() if k != "pos"}
        for wp in data.get("waterlogged", []):
            if wp and len(wp) >= 3:
                b._waterlogged.add((int(wp[0]), int(wp[1]), int(wp[2])))
        b._entities = [dict(e) for e in data.get("entities", [])]
        b._inputs = [dict(p) for p in data.get("inputs", [])]
        b._outputs = [dict(p) for p in data.get("outputs", [])]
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
        blk: Dict[str, Any] = {"type": mc_type}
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
        if block.get("type") == "air":
            self._blocks.pop(pos, None)
        else:
            self._blocks[pos] = dict(block)
        return self

    def air(self, x: int, y: int, z: int) -> "CircuitBuilder":
        pos = (int(x), int(y), int(z))
        self._blocks.pop(pos, None)
        self._waterlogged.discard(pos)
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
        return self.set(x, y, z, {"type": "torch", "attached": attached, "lit": lit})

    def repeater(self, x: int, y: int, z: int, facing: str = "east", delay: int = 1, auto_support: bool = True) -> "CircuitBuilder":
        if auto_support:
            self._ensure_floor_support(x, y, z)
        return self.set(x, y, z, {"type": "repeater", "facing": facing, "delay": int(delay)})

    def comparator(self, x: int, y: int, z: int, facing: str = "east", mode: str = "compare", auto_support: bool = True) -> "CircuitBuilder":
        if auto_support:
            self._ensure_floor_support(x, y, z)
        return self.set(x, y, z, {"type": "comparator", "facing": facing, "mode": mode})

    def observer(self, x: int, y: int, z: int, facing: str = "west", powered: bool = False) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "observer", "facing": facing, "powered": powered})

    def piston(self, x: int, y: int, z: int, facing: str = "east", sticky: bool = False) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "sticky_piston" if sticky else "piston", "facing": facing})

    def sticky_piston(self, x: int, y: int, z: int, facing: str = "east") -> "CircuitBuilder":
        return self.piston(x, y, z, facing=facing, sticky=True)

    def lamp(self, x: int, y: int, z: int, lit: bool = False) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "lamp", "lit": lit})

    def copper_bulb(self, x: int, y: int, z: int, lit: bool = False) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "copper_bulb", "lit": lit})

    def note_block(self, x: int, y: int, z: int, note: int = 0) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "note_block", "note": int(note)})

    def trapdoor(self, x: int, y: int, z: int, open: bool = False, waterlogged: bool = False) -> "CircuitBuilder":
        self.set(x, y, z, {"type": "trapdoor", "open": open})
        if waterlogged:
            self.waterlog(x, y, z)
        return self

    def hopper(self, x: int, y: int, z: int, facing: str = "down", items: int = 0) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "hopper", "facing": facing, "items": int(items)})

    def dropper(self, x: int, y: int, z: int, facing: str = "east", items: int = 0) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "dropper", "facing": facing, "items": int(items)})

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

    def lever(self, x: int, y: int, z: int, attached: str = "down", powered: bool = False, auto_support: bool = True) -> "CircuitBuilder":
        if auto_support and attached == "down":
            self._ensure_floor_support(x, y, z)
        return self.set(x, y, z, {"type": "lever", "attached": attached, "powered": powered})

    def button(self, x: int, y: int, z: int, attached: str = "down", wood: bool = False, auto_support: bool = True) -> "CircuitBuilder":
        if auto_support and attached == "down":
            self._ensure_floor_support(x, y, z)
        return self.set(x, y, z, {"type": "button", "attached": attached, "wood": wood})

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

    def dispenser(self, x: int, y: int, z: int, facing: str = "east", payload: str = "items", items: int = 16) -> "CircuitBuilder":
        return self.block(x, y, z, "dispenser", facing=facing, payload=payload, items=int(items))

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

    def crafter(self, x: int, y: int, z: int, locked_slots: int = 0) -> "CircuitBuilder":
        self.container(x, y, z, kind="crafter", signal=0, items=0)
        self._inventories[(int(x), int(y), int(z))] = {"size": 9, "locked_slots": int(locked_slots), "slots": []}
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
            resolved_locked = int(locked_slots)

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
