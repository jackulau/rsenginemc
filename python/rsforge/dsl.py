"""Fluent 3D Redstone Circuit Builder DSL for AI agents and engineers."""

from __future__ import annotations
from typing import Dict, List, Optional, Tuple, Any

Pos = Tuple[int, int, int]


class CircuitBuilder:
    """Ergonomic 3D voxel & physics builder supporting all Minecraft versions & real blocks."""

    def __init__(self, name: str = "circuit", version: str = "java_1_21", world_time: int = 6000):
        self.name = name
        self.version = version
        self.world_time = int(world_time)
        self._blocks: Dict[Pos, Dict[str, Any]] = {}
        self._entities: List[Dict[str, Any]] = []
        self._inventories: Dict[Pos, Dict[str, Any]] = {}
        self._inputs: List[Dict[str, Any]] = []
        self._outputs: List[Dict[str, Any]] = []

    @classmethod
    def from_dict(cls, data: Dict[str, Any]) -> "CircuitBuilder":
        b = cls(
            data.get("name", "circuit"),
            version=data.get("version", "java_1_21"),
            world_time=int(data.get("world_time", 6000)),
        )
        for entry in data.get("blocks", []):
            pos = tuple(entry["pos"])
            blk = {k: v for k, v in entry.items() if k != "pos"}
            b._blocks[pos] = blk
        for inv in data.get("inventories", []):
            pos = tuple(inv["pos"])
            b._inventories[pos] = {k: v for k, v in inv.items() if k != "pos"}
        b._entities = [dict(e) for e in data.get("entities", [])]
        b._inputs = [dict(p) for p in data.get("inputs", [])]
        b._outputs = [dict(p) for p in data.get("outputs", [])]
        return b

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
        self._blocks.pop((int(x), int(y), int(z)), None)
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

    def top_slab(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "top_slab"})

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

    def slime(self, x: int, y: int, z: int) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "slime"})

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

    def trapdoor(self, x: int, y: int, z: int, open: bool = False) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "trapdoor", "open": open})

    def hopper(self, x: int, y: int, z: int, facing: str = "down", items: int = 0) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "hopper", "facing": facing, "items": int(items)})

    def dropper(self, x: int, y: int, z: int, facing: str = "east", items: int = 0) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "dropper", "facing": facing, "items": int(items)})

    def container(self, x: int, y: int, z: int, kind: str = "lectern", signal: int = 0, items: int = 0) -> "CircuitBuilder":
        return self.set(x, y, z, {"type": "container", "kind": kind, "signal": int(signal), "items": int(items)})

    def rail(self, x: int, y: int, z: int, kind: str = "powered", axis: str = "east_west", auto_support: bool = True) -> "CircuitBuilder":
        if auto_support:
            self._ensure_floor_support(x, y, z)
        return self.set(x, y, z, {"type": "rail", "kind": kind, "axis": axis})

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

    def sculk_sensor(self, x: int, y: int, z: int, calibrated: bool = False, facing: str = "north") -> "CircuitBuilder":
        return self.block(x, y, z, "calibrated_sculk_sensor" if calibrated else "sculk_sensor", calibrated=calibrated, facing=facing)

    def dispenser(self, x: int, y: int, z: int, facing: str = "east", payload: str = "items", items: int = 16) -> "CircuitBuilder":
        return self.block(x, y, z, "dispenser", facing=facing, payload=payload, items=int(items))

    def pressure_plate(self, x: int, y: int, z: int, kind: str = "oak_pressure_plate", auto_support: bool = True) -> "CircuitBuilder":
        if auto_support:
            self._ensure_floor_support(x, y, z)
        return self.block(x, y, z, kind)

    def daylight_detector(self, x: int, y: int, z: int, inverted: bool = False) -> "CircuitBuilder":
        return self.block(x, y, z, "daylight_detector", inverted=inverted)

    def crafter(self, x: int, y: int, z: int, locked_slots: int = 0) -> "CircuitBuilder":
        self.container(x, y, z, kind="crafter", signal=0, items=0)
        self._inventories[(int(x), int(y), int(z))] = {"size": 9, "locked_slots": int(locked_slots), "slots": []}
        return self

    def set_inventory(self, x: int, y: int, z: int, items: List[Tuple[str, int]], size: int = 27, locked_slots: int = 0) -> "CircuitBuilder":
        """Assign a slot-accurate inventory to a container/hopper/dropper/dispenser/crafter at (x,y,z)."""
        slots = [{"slot": i, "item": it, "count": int(cnt)} for i, (it, cnt) in enumerate(items)]
        self._inventories[(int(x), int(y), int(z))] = {"size": int(size), "locked_slots": int(locked_slots), "slots": slots}
        return self

    def mob(self, mob_type: str, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), **props: Any) -> "CircuitBuilder":
        """Add a living Minecraft mob entity (sheep, iron_golem, chicken, zombie, skeleton, creeper, cow, pig, villager, witch, piglin, enderman)."""
        return self.add_entity("mob", pos, vel=vel, mob=mob_type, **props)

    def minecart(self, variant: str, pos: Tuple[float, float, float], vel: Tuple[float, float, float] = (0.0, 0.0, 0.0), axis: str = "east_west", items: Optional[List[Dict[str, Any]]] = None) -> "CircuitBuilder":
        """Add a Minecart entity (variant: 'minecart', 'hopper_minecart', 'chest_minecart', 'tnt_minecart')."""
        extra: Dict[str, Any] = {"axis": axis}
        if items:
            extra["items"] = items
        return self.add_entity(variant, pos, vel=vel, **extra)

    def armor_stand(self, pos: Tuple[float, float, float]) -> "CircuitBuilder":
        return self.add_entity("armor_stand", pos)

    def boat(self, pos: Tuple[float, float, float], wood: str = "oak") -> "CircuitBuilder":
        return self.add_entity("boat", pos, wood=wood)

    def trident(self, pos: Tuple[float, float, float], stuck: bool = True) -> "CircuitBuilder":
        return self.add_entity("trident", pos, stuck=stuck)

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
        if self._entities:
            out["entities"] = list(self._entities)
        if self._inventories:
            invs = []
            for pos in sorted(self._inventories.keys()):
                io = dict(self._inventories[pos])
                io["pos"] = list(pos)
                invs.append(io)
            out["inventories"] = invs
        return out
