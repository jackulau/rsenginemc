"""Python RPC Client wrapping the compiled Rust `rsforge` redstone engine."""

from __future__ import annotations
from collections import deque
import json
import os
import shutil
import subprocess
import sys
import threading
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple, Union


def default_binary_path() -> Path:
    env_bin = os.environ.get("RSFORGE_BIN")
    if env_bin:
        p = Path(env_bin).expanduser()
        if p.exists():
            return p
    here = Path(__file__).resolve()
    root = here.parents[2]
    exe = "rsforge.exe" if os.name == "nt" else "rsforge"
    candidates = [
        root / "engine" / "target" / "release" / exe,
        root / "engine" / "target" / "debug" / exe,
    ]
    for c in candidates:
        if c.exists():
            return c
    found = shutil.which("rsforge")
    if found:
        return Path(found)
    return candidates[0]


def _coerce_circuit(circuit: Any) -> Dict[str, Any]:
    if hasattr(circuit, "to_dict") and callable(circuit.to_dict):
        return circuit.to_dict()
    return circuit


def _compare_cond_op(actual: Any, op: str, expected: Any) -> bool:
    op_c = str(op or "==").strip().lower()
    alias = {"eq": "==", "ne": "!=", "gt": ">", "ge": ">=", "gte": ">=", "lt": "<", "le": "<=", "lte": "<="}
    op_c = alias.get(op_c, op_c)

    lhs, rhs = actual, expected
    if isinstance(rhs, bool) and isinstance(lhs, str) and lhs.strip().lower() in ("true", "false"):
        lhs = lhs.strip().lower() == "true"
    elif isinstance(rhs, (int, float)) and not isinstance(rhs, bool) and isinstance(lhs, str):
        try:
            lhs = float(lhs)
        except ValueError:
            pass

    if op_c == "==":
        return bool(lhs == rhs)
    if op_c == "!=":
        return bool(lhs != rhs)
    if lhs is None or rhs is None:
        return False
    if op_c == ">":
        return bool(lhs > rhs)
    if op_c == ">=":
        return bool(lhs >= rhs)
    if op_c == "<":
        return bool(lhs < rhs)
    if op_c == "<=":
        return bool(lhs <= rhs)
    raise ValueError(f"Unsupported run_until comparison operator {op!r}; expected one of ==, !=, >, >=, <, <=")


def _eval_declarative_condition(
    cond: Dict[str, Any],
    snapshot: Dict[str, Any],
) -> Tuple[bool, Dict[str, Any]]:
    ctype = str(cond.get("type") or "").strip().lower()
    if ctype == "port":
        port = str(cond.get("port") or "")
        op = str(cond.get("op") or "==")
        expected = cond.get("value", 1)
        outputs = snapshot["outputs"]
        actual = outputs.get(port, 0)
        matched = _compare_cond_op(actual, op, expected)
        return matched, {"type": "port", "port": port, "op": op, "expected": expected, "actual": actual}

    if ctype == "block_change":
        raw_pos = cond.get("pos")
        if not isinstance(raw_pos, (list, tuple)) or len(raw_pos) < 3:
            raise ValueError("block_change condition requires 'pos': [x, y, z]")
        ptup = (int(raw_pos[0]), int(raw_pos[1]), int(raw_pos[2]))
        before = snapshot["initial_blocks"].get(ptup)
        after = snapshot["blocks"].get(ptup)
        matched = before != after
        return matched, {"type": "block_change", "pos": list(ptup), "before": before, "after": after}

    if ctype == "block_state":
        raw_pos = cond.get("pos")
        if not isinstance(raw_pos, (list, tuple)) or len(raw_pos) < 3:
            raise ValueError("block_state condition requires 'pos': [x, y, z]")
        ptup = (int(raw_pos[0]), int(raw_pos[1]), int(raw_pos[2]))
        field = str(cond.get("field") or "")
        op = str(cond.get("op") or "==")
        expected = cond.get("value")
        blk = snapshot["blocks"].get(ptup)
        if blk is None:
            actual = "air" if field == "type" else None
        elif field in blk:
            actual = blk[field]
        elif isinstance(blk.get("props"), dict) and field in blk["props"]:
            actual = blk["props"][field]
        else:
            actual = None
        matched = _compare_cond_op(actual, op, expected)
        return matched, {
            "type": "block_state",
            "pos": list(ptup),
            "field": field,
            "op": op,
            "expected": expected,
            "actual": actual,
        }

    if ctype == "container_items":
        raw_pos = cond.get("pos")
        if not isinstance(raw_pos, (list, tuple)) or len(raw_pos) < 3:
            raise ValueError("container_items condition requires 'pos': [x, y, z]")
        ptup = (int(raw_pos[0]), int(raw_pos[1]), int(raw_pos[2]))
        op = str(cond.get("op") or ">=")
        target_count = int(cond.get("count", 1))
        raw_item = cond.get("item")
        item_filter = None
        if raw_item is not None and str(raw_item).strip():
            s = str(raw_item).strip().lower()
            item_filter = s.split(":", 1)[1] if ":" in s else s
        inv = snapshot["inventories"].get(ptup)
        total = 0
        if isinstance(inv, dict) and isinstance(inv.get("slots"), list):
            for st in inv["slots"]:
                if not isinstance(st, dict):
                    continue
                if item_filter is not None:
                    sname = str(st.get("item") or "").strip().lower()
                    sname = sname.split(":", 1)[1] if ":" in sname else sname
                    if sname != item_filter:
                        continue
                total += int(st.get("count", 0))
        elif item_filter is None:
            blk = snapshot["blocks"].get(ptup)
            if isinstance(blk, dict) and isinstance(blk.get("items"), (int, float)) and not isinstance(blk.get("items"), bool):
                total = int(blk["items"])
        matched = _compare_cond_op(total, op, target_count)
        return matched, {
            "type": "container_items",
            "pos": list(ptup),
            "item": item_filter,
            "op": op,
            "expected": target_count,
            "actual": total,
        }

    if ctype == "entity_count":
        op = str(cond.get("op") or "==")
        target_count = int(cond.get("count", 0))
        raw_et = cond.get("entity_type")
        et_filter = None
        if raw_et is not None and str(raw_et).strip():
            s = str(raw_et).strip().lower()
            et_filter = s.split(":", 1)[1] if ":" in s else s
        ents = snapshot["entities"]
        if et_filter is None:
            cnt = len(ents)
        else:
            cnt = 0
            for e in ents:
                if not isinstance(e, dict):
                    continue
                et = str(e.get("type") or "").strip().lower()
                em = str(e.get("mob") or "").strip().lower()
                if et == et_filter or em == et_filter:
                    cnt += 1
        matched = _compare_cond_op(cnt, op, target_count)
        return matched, {
            "type": "entity_count",
            "entity_type": et_filter,
            "op": op,
            "expected": target_count,
            "actual": cnt,
        }

    if ctype in ("all", "any"):
        subs = cond.get("conditions") or []
        if not isinstance(subs, list) or not subs:
            raise ValueError(f"'{ctype}' condition requires a non-empty 'conditions' list")
        results = [_eval_declarative_condition(sub, snapshot) for sub in subs]
        matched = all(r[0] for r in results) if ctype == "all" else any(r[0] for r in results)
        return matched, {"type": ctype, "sub_results": [r[1] for r in results]}

    raise ValueError(
        f"Unsupported declarative run_until condition type {ctype!r}; "
        "expected 'port', 'block_change', 'block_state', 'container_items', 'entity_count', 'all', or 'any'."
    )


class RedstoneEngineError(RuntimeError):
    pass


def _client_sample_block_signal(blk: Optional[Dict[str, Any]]) -> int:
    if not blk:
        return 0
    btype = str(blk.get("type") or "")
    if "power" in blk:
        return int(blk["power"])
    if "output" in blk:
        return int(blk["output"])
    if "signal" in blk:
        return int(blk["signal"])
    if btype in ("torch", "lamp", "copper_bulb") and "lit" in blk:
        return 1 if blk["lit"] else 0
    if "powered" in blk:
        return 1 if blk["powered"] else 0
    if "extended" in blk:
        return 1 if blk["extended"] else 0
    if "open" in blk:
        return 1 if blk["open"] else 0
    if btype == "redstone_block":
        return 15
    return 0


def _workshop_item(raw: Union[str, Dict[str, Any]]) -> Dict[str, Any]:
    """Normalize an anvil / grindstone input to `{item, count?, durability?, max_durability?, enchants?, ...}`.

    Enchants may also be given as an `{id: level}` mapping.
    """
    if isinstance(raw, str):
        return {"item": raw}
    if not isinstance(raw, dict) or not raw.get("item"):
        raise ValueError(f"Expected an item id or a dict with an 'item' key, got {raw!r}")
    out: Dict[str, Any] = {"item": str(raw["item"])}
    for key in ("count", "durability", "max_durability", "repair_cost"):
        if raw.get(key) is not None:
            out[key] = int(raw[key])
    if raw.get("name") is not None:
        out["name"] = str(raw["name"])
    enchants = raw.get("enchants")
    if enchants:
        pairs = enchants.items() if isinstance(enchants, dict) else ((e["id"], e.get("level", 1)) for e in enchants)
        out["enchants"] = [{"id": str(eid), "level": int(lvl)} for eid, lvl in pairs]
    return out


class TimelineSession:
    """Context manager wrapping an open engine timeline handle (`timeline_open` / `timeline_close`)."""

    def __init__(
        self,
        engine: "RedstoneEngine",
        circuit: Any,
        *,
        version: Optional[str] = None,
        keyframe_interval: int = 16,
        bedrock_seed: int = 0,
        actions: Optional[List[Dict[str, Any]]] = None,
        world_seed: Optional[int] = None,
    ) -> None:
        self._engine = engine
        self._circuit = circuit
        self._version = version
        self._keyframe_interval = int(keyframe_interval)
        self._bedrock_seed = int(bedrock_seed)
        self._actions = actions
        self._world_seed = world_seed
        self.timeline_id: Optional[int] = None
        self.open_result: Optional[Dict[str, Any]] = None
        self._closed = False

    def open(self) -> "TimelineSession":
        if self.timeline_id is None and not self._closed:
            res = self._engine.timeline_open(
                self._circuit,
                version=self._version,
                keyframe_interval=self._keyframe_interval,
                bedrock_seed=self._bedrock_seed,
                actions=self._actions,
                world_seed=self._world_seed,
            )
            self.open_result = res
            self.timeline_id = int(res["timeline_id"])
        return self

    def close(self) -> Optional[Dict[str, Any]]:
        if self._closed or self.timeline_id is None:
            self._closed = True
            return None
        tid = self.timeline_id
        self._closed = True
        self.timeline_id = None
        return self._engine.timeline_close(tid)

    @property
    def is_open(self) -> bool:
        return self.timeline_id is not None and not self._closed

    @property
    def closed(self) -> bool:
        return self._closed

    def _tid(self) -> int:
        if self.timeline_id is None or self._closed:
            raise RedstoneEngineError("TimelineSession is not open (use `with eng.open_timeline(...) as tl:`).")
        return self.timeline_id

    def __enter__(self) -> "TimelineSession":
        return self.open()

    def __exit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        try:
            self.close()
        except Exception:
            if exc is None:
                raise

    def step(self, ticks: int = 1) -> Dict[str, Any]:
        """Step forward and return the full state. On Bedrock `villages` lists every village: its box, the area where
        golems appear, what villagers claimed, and in `no_golem_because` what keeps golems away."""
        return self._engine.timeline_step(self._tid(), ticks=int(ticks))

    def step_delta(self, ticks: int = 1) -> Dict[str, Any]:
        return self._engine.timeline_step_delta(self._tid(), ticks=int(ticks))

    def step_subtick(self) -> Dict[str, Any]:
        return self._engine.timeline_step_subtick(self._tid())

    def seek(self, gt: int) -> Dict[str, Any]:
        return self._engine.timeline_seek(self._tid(), int(gt))

    def edit_at(self, gt: int, action: Dict[str, Any]) -> Dict[str, Any]:
        return self._engine.timeline_edit_at(self._tid(), int(gt), action)

    def switch_branch(self, branch_id: int, gt: Optional[int] = None) -> Dict[str, Any]:
        return self._engine.timeline_switch_branch(self._tid(), int(branch_id), gt=gt)

    def state(self) -> Dict[str, Any]:
        return self._engine.timeline_state(self._tid())

    def subticks(self, gt: Optional[int] = None) -> Dict[str, Any]:
        return self._engine.timeline_subticks(self._tid(), gt=gt)

    def subticks_filtered(
        self,
        gt: Optional[int] = None,
        phases: Optional[Sequence[int]] = None,
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_subticks_filtered(self._tid(), gt=gt, phases=phases, pos=pos)

    def causal_trace(
        self,
        pos: Tuple[int, int, int],
        gt: Optional[int] = None,
        window_gt: int = 24,
        max_depth: int = 16,
    ) -> Dict[str, Any]:
        return self._engine.timeline_causal_trace(
            self._tid(), pos=pos, gt=gt, window_gt=window_gt, max_depth=max_depth
        )

    def provoke_zombified_piglins(
        self,
        entity_id: Optional[int] = None,
        pos: Optional[Sequence[Union[int, float]]] = None,
        anger_ticks: int = 600,
    ) -> Dict[str, Any]:
        return self._engine.timeline_provoke_zombified_piglins(
            self._tid(), entity_id=entity_id, pos=pos, anger_ticks=anger_ticks
        )

    def eat_cake(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_eat_cake(self._tid(), pos)

    def set_shulker_peek(self, entity_id: int, peek: int) -> Dict[str, Any]:
        return self._engine.timeline_set_shulker_peek(self._tid(), entity_id, peek)

    def enderman_block(
        self,
        entity_id: int,
        action: str = "pickup",
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_enderman_block(self._tid(), entity_id, action=action, pos=pos)

    def compost_item(self, pos: Sequence[int], item: str) -> Dict[str, Any]:
        return self._engine.timeline_compost_item(self._tid(), pos, item)

    # --- Wave 15-18 TimelineSession parity helpers ---

    def strike_lightning(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_strike_lightning(self._tid(), pos)

    def give_allay_item(self, entity_id: int, item: Optional[str] = None) -> Dict[str, Any]:
        return self._engine.timeline_give_allay_item(self._tid(), entity_id, item=item)

    def detonate_creeper(self, entity_id: int) -> Dict[str, Any]:
        return self._engine.timeline_detonate_creeper(self._tid(), entity_id)

    def interact_redstone_ore(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_interact_redstone_ore(self._tid(), pos)

    def interact_bed(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_interact_bed(self._tid(), pos)

    def interact_respawn_anchor(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_interact_respawn_anchor(self._tid(), pos)

    def interact_dragon_egg(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_interact_dragon_egg(self._tid(), pos)

    def set_boat_input(self, entity_id: int, thrust: Sequence[float]) -> Dict[str, Any]:
        return self._engine.timeline_set_boat_input(self._tid(), entity_id, thrust)

    def interact_vault(
        self,
        pos: Sequence[int],
        player: str = "steve",
        key_item: str = "trial_key",
    ) -> Dict[str, Any]:
        return self._engine.timeline_interact_vault(self._tid(), pos, player=player, key_item=key_item)

    def cure_villager(self, entity_id: int, fast_ticks: Optional[int] = None) -> Dict[str, Any]:
        return self._engine.timeline_cure_villager(self._tid(), entity_id, fast_ticks=fast_ticks)

    def apply_ominous_bottle(self, amplifier: int = 0) -> Dict[str, Any]:
        return self._engine.timeline_apply_ominous_bottle(self._tid(), amplifier=amplifier)

    def ring_bell(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_ring_bell(self._tid(), pos)

    def reel_fishing_bobber(self, entity_id: int) -> Dict[str, Any]:
        return self._engine.timeline_reel_fishing_bobber(self._tid(), entity_id)

    def damage_mob(
        self,
        entity_id: int,
        amount: float = 1.0,
        is_axe: Optional[bool] = None,
        attacker_id: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_damage_mob(
            self._tid(), entity_id, amount=amount, is_axe=is_axe, attacker_id=attacker_id
        )

    def ignite_block(self, pos: Sequence[int], item: str = "flint_and_steel") -> Dict[str, Any]:
        return self._engine.timeline_ignite_block(self._tid(), pos, item=item)

    def repair_iron_golem(self, entity_id: int) -> Dict[str, Any]:
        return self._engine.timeline_repair_iron_golem(self._tid(), entity_id)

    def equip_mob(
        self,
        entity_id: int,
        item: str,
        frost_walker_level: Optional[int] = None,
        shield_raised: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_equip_mob(
            self._tid(),
            entity_id,
            item,
            frost_walker_level=frost_walker_level,
            shield_raised=shield_raised,
        )

    def set_mob_immunity(self, entity_id: int, immune_to_zombification: bool = True) -> Dict[str, Any]:
        return self._engine.timeline_set_mob_immunity(
            self._tid(), entity_id, immune_to_zombification=immune_to_zombification
        )

    def throw_potion(
        self,
        pos: Sequence[float],
        vel: Sequence[float],
        potion: str = "water",
    ) -> Dict[str, Any]:
        return self._engine.timeline_throw_potion(self._tid(), pos, vel, potion=potion)

    def campfire_add_item(self, pos: Sequence[int], item: str) -> Dict[str, Any]:
        return self._engine.timeline_campfire_add_item(self._tid(), pos, item)

    def extinguish_campfire(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_extinguish_campfire(self._tid(), pos)

    def insert_ender_eye(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_insert_ender_eye(self._tid(), pos)

    def break_tripwire(self, pos: Sequence[int], with_shears: bool = False) -> Dict[str, Any]:
        return self._engine.timeline_break_tripwire(self._tid(), pos, with_shears=with_shears)

    def villager_trade(
        self,
        entity_id: int,
        base_price: int = 32,
        price_multiplier: float = 0.2,
        execute: bool = True,
    ) -> Dict[str, Any]:
        return self._engine.timeline_villager_trade(
            self._tid(),
            entity_id,
            base_price=base_price,
            price_multiplier=price_multiplier,
            execute=execute,
        )

    def set_spawner_mob(
        self,
        pos: Sequence[int],
        mob: str,
        delay: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_set_spawner_mob(self._tid(), pos, mob, delay=delay)

    def scrape_copper(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_scrape_copper(self._tid(), pos)

    def brush_armadillo(self, entity_id: int, brush_durability: int = 64) -> Dict[str, Any]:
        return self._engine.timeline_brush_armadillo(
            self._tid(), entity_id, brush_durability=brush_durability
        )

    def reflect_fireball(
        self,
        entity_id: int,
        dir: Optional[Sequence[float]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_reflect_fireball(self._tid(), entity_id, dir=dir)

    def interact_piglin_trigger(
        self,
        pos: Sequence[int],
        action: str = "open_container",
    ) -> Dict[str, Any]:
        return self._engine.timeline_interact_piglin_trigger(self._tid(), pos, action=action)

    # --- Wave 19 TimelineSession RPC helpers ---

    def launch_lingering(
        self,
        action: str = "throw",
        kind: str = "lingering_potion",
        pos: Sequence[float] = (0.5, 1.0, 0.5),
        vel: Optional[Sequence[float]] = None,
        potion: Optional[str] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_launch_lingering(
            self._tid(), action=action, kind=kind, pos=pos, vel=vel, potion=potion
        )

    def interact_cauldron(
        self,
        pos: Sequence[int],
        action: str = "fill",
        potion: Optional[str] = None,
        arrow_count: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_interact_cauldron(
            self._tid(), pos=pos, action=action, potion=potion, arrow_count=arrow_count
        )

    def harvest_beehive(
        self,
        pos: Sequence[int],
        tool: str = "shears",
        source: str = "player",
    ) -> Dict[str, Any]:
        return self._engine.timeline_harvest_beehive(
            self._tid(), pos=pos, tool=tool, source=source
        )

    def interact_bookshelf(
        self,
        pos: Sequence[int],
        slot: Optional[int] = None,
        book: Optional[str] = None,
        lectern_action: Optional[str] = None,
        page: Optional[int] = None,
        total_pages: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_interact_bookshelf(
            self._tid(),
            pos=pos,
            slot=slot,
            book=book,
            lectern_action=lectern_action,
            page=page,
            total_pages=total_pages,
        )

    def trigger_mob_combat(
        self,
        entity_id: int,
        action: str = "attack",
        target_pos: Optional[Sequence[float]] = None,
        spell: Optional[str] = None,
        deterministic_stun: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_trigger_mob_combat(
            self._tid(),
            entity_id=entity_id,
            action=action,
            target_pos=target_pos,
            spell=spell,
            deterministic_stun=deterministic_stun,
        )

    # --- Wave 20 TimelineSession RPC helpers ---

    def feed_mob(self, entity_id: int, item: str) -> Dict[str, Any]:
        return self._engine.timeline_feed_mob(self._tid(), entity_id=entity_id, item=item)

    def bucket_mob(
        self,
        action: str = "scoop",
        entity_id: Optional[int] = None,
        pos: Optional[Sequence[float]] = None,
        mob_type: Optional[str] = None,
        variant: Optional[Union[int, str]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_bucket_mob(
            self._tid(),
            action=action,
            entity_id=entity_id,
            pos=pos,
            mob_type=mob_type,
            variant=variant,
        )

    def launch_trident(
        self,
        pos: Sequence[float],
        vel: Sequence[float],
        impaling: Optional[int] = None,
        loyalty: Optional[int] = None,
        channeling: Optional[bool] = None,
        owner_pos: Optional[Sequence[float]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_launch_trident(
            self._tid(),
            pos=pos,
            vel=vel,
            impaling=impaling,
            loyalty=loyalty,
            channeling=channeling,
            owner_pos=owner_pos,
        )

    def shoot_crossbow(
        self,
        pos: Sequence[float],
        vel: Sequence[float],
        piercing: Optional[int] = None,
        spectral: Optional[bool] = None,
        arrow_effect: Optional[str] = None,
        on_fire: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_shoot_crossbow(
            self._tid(),
            pos=pos,
            vel=vel,
            piercing=piercing,
            spectral=spectral,
            arrow_effect=arrow_effect,
            on_fire=on_fire,
        )

    def set_environment(
        self,
        biome: Optional[str] = None,
        moon_phase: Optional[int] = None,
        weather: Optional[str] = None,
        time_of_day: Optional[int] = None,
        difficulty: Optional[str] = None,
        witch_hut: Optional[bool] = None,
        pillager_outpost: Optional[bool] = None,
        player_pos: Optional[Sequence[float]] = None,
        player_mending_damage: Optional[int] = None,
        raid_active: Optional[bool] = None,
        trader_spawning: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_set_environment(
            self._tid(),
            biome=biome,
            moon_phase=moon_phase,
            weather=weather,
            time_of_day=time_of_day,
            difficulty=difficulty,
            witch_hut=witch_hut,
            pillager_outpost=pillager_outpost,
            player_pos=player_pos,
            player_mending_damage=player_mending_damage,
            raid_active=raid_active,
            trader_spawning=trader_spawning,
        )

    # --- Wave 21 TimelineSession RPC helpers ---

    def mount_action(
        self,
        entity_id: int,
        action: str,
        power: Optional[float] = None,
        armor: Optional[str] = None,
        yaw_deg: Optional[float] = None,
        passenger_id: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_mount_action(
            self._tid(),
            entity_id=entity_id,
            action=action,
            power=power,
            armor=armor,
            yaw_deg=yaw_deg,
            passenger_id=passenger_id,
        )

    def leash_mob(
        self,
        entity_id: int,
        holder_id: Optional[int] = None,
        fence_pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_leash_mob(self._tid(), entity_id, holder_id=holder_id, fence_pos=fence_pos)

    def pet_action(self, entity_id: int, action: str) -> Dict[str, Any]:
        return self._engine.timeline_pet_action(self._tid(), entity_id, action)

    def spawn_trader(self, pos: Optional[Sequence[float]] = None) -> Dict[str, Any]:
        return self._engine.timeline_spawn_trader(self._tid(), pos=pos)

    def enchanting_offers(
        self, item: str, xp_seed: int = 0, bookshelves: Optional[int] = None, pos: Optional[Sequence[int]] = None
    ) -> Dict[str, Any]:
        return self._engine.enchanting_offers(
            item, xp_seed=xp_seed, bookshelves=bookshelves, pos=pos, timeline_id=self._tid()
        )

    def trader_offers(self, entity_id: int) -> Dict[str, Any]:
        return self._engine.timeline_trader_offers(self._tid(), entity_id)

    def trader_trade(self, entity_id: int, offer: int, times: int = 1) -> Dict[str, Any]:
        return self._engine.timeline_trader_trade(self._tid(), entity_id, offer, times=times)

    def cast_fishing_rod(
        self,
        pos: Sequence[float],
        vel: Optional[Sequence[float]] = None,
        lure: Optional[int] = None,
        luck_of_the_sea: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_cast_fishing_rod(
            self._tid(), pos=pos, vel=vel, lure=lure, luck_of_the_sea=luck_of_the_sea
        )

    def use_anvil(
        self,
        pos: Sequence[int],
        left: Union[str, Dict[str, Any]],
        right: Optional[Union[str, Dict[str, Any]]] = None,
        rename: Optional[str] = None,
        creative: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_use_anvil(
            self._tid(), pos=pos, left=left, right=right, rename=rename, creative=creative
        )

    def use_grindstone(
        self,
        pos: Sequence[int],
        left: Union[str, Dict[str, Any]],
        right: Optional[Union[str, Dict[str, Any]]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_use_grindstone(self._tid(), pos=pos, left=left, right=right)

    def name_mob(self, entity_id: int, name: str) -> Dict[str, Any]:
        return self._engine.timeline_name_mob(self._tid(), entity_id=entity_id, name=name)

    def run_until(
        self,
        condition: Any,
        max_ticks: int = 200,
        include_subticks: bool = True,
    ) -> Dict[str, Any]:
        """Step this open timeline 1 GT at a time until `condition` matches or `max_ticks` elapses."""
        is_fn = callable(condition)
        if not is_fn and not isinstance(condition, dict):
            raise TypeError(
                f"run_until 'condition' must be a callable or declarative condition dict; got {type(condition).__name__}"
            )
        tid = self._tid()
        max_t = max(0, int(max_ticks))
        st0 = self._engine.timeline_state(tid)
        block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
        for b in st0.get("blocks") or []:
            bp = b.get("pos")
            if bp and len(bp) >= 3:
                block_map[(int(bp[0]), int(bp[1]), int(bp[2]))] = dict(b)
        initial_block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {
            k: dict(v) for k, v in block_map.items()
        }

        def _index_invs(inv_list: Any) -> Dict[Tuple[int, int, int], Dict[str, Any]]:
            out_i: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
            for iv in inv_list or []:
                if isinstance(iv, dict) and iv.get("pos") and len(iv["pos"]) >= 3:
                    ip = iv["pos"]
                    out_i[(int(ip[0]), int(ip[1]), int(ip[2]))] = iv
            return out_i

        start_gt = int(st0.get("gt", 0))
        cur_gt = start_gt
        cur_outputs: Dict[str, Any] = dict(st0.get("outputs") or {})
        cur_invs_list: List[Dict[str, Any]] = list(st0.get("inventories") or [])
        inv_map = _index_invs(cur_invs_list)
        cur_entities: List[Dict[str, Any]] = list(st0.get("entities") or [])
        cur_quiescent = bool(st0.get("quiescent", False))
        cur_burnout = int(st0.get("burnout_count", 0))
        cur_items_lost = int(st0.get("items_lost", 0))
        last_changed: List[Dict[str, Any]] = []
        last_removed: List[List[int]] = []

        def _make_snapshot() -> Dict[str, Any]:
            return {
                "gt": cur_gt,
                "outputs": dict(cur_outputs),
                "blocks": block_map,
                "block_list": list(block_map.values()),
                "initial_blocks": initial_block_map,
                "inventories": inv_map,
                "inventory_list": list(cur_invs_list),
                "entities": list(cur_entities),
                "entity_count": len(cur_entities),
                "changed_blocks": list(last_changed),
                "removed_positions": list(last_removed),
                "quiescent": cur_quiescent,
                "burnout_count": cur_burnout,
                "items_lost": cur_items_lost,
            }

        def _check() -> Tuple[bool, Dict[str, Any]]:
            snap = _make_snapshot()
            if is_fn:
                ok = bool(condition(snap))
                return ok, {"type": "callable", "gt": cur_gt, "matched": ok}
            return _eval_declarative_condition(condition, snap)

        steps_taken = 0
        matched, matched_detail = _check()
        if not matched:
            for step_i in range(1, max_t + 1):
                delta = self._engine.timeline_step_delta(tid, 1)
                steps_taken = step_i
                last_removed = list(delta.get("removed_positions") or [])
                last_changed = list(delta.get("changed_blocks") or [])
                for rpos in last_removed:
                    if rpos and len(rpos) >= 3:
                        block_map.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
                for cb in last_changed:
                    cp = cb.get("pos")
                    if cp and len(cp) >= 3:
                        block_map[(int(cp[0]), int(cp[1]), int(cp[2]))] = dict(cb)
                cur_gt = int(delta.get("gt", start_gt + step_i))
                cur_outputs = dict(delta.get("outputs") or {})
                if "inventories" in delta:
                    cur_invs_list = list(delta.get("inventories") or [])
                    inv_map = _index_invs(cur_invs_list)
                if "entities" in delta:
                    cur_entities = list(delta.get("entities") or [])
                cur_quiescent = bool(delta.get("quiescent", False))
                cur_burnout = int(delta.get("burnout_count", 0))
                cur_items_lost = int(delta.get("items_lost", 0))
                matched, matched_detail = _check()
                if matched:
                    break

        subticks: List[Dict[str, Any]] = []
        if matched and include_subticks:
            sub_rep = self._engine.timeline_subticks(tid, cur_gt)
            subticks = list(sub_rep.get("events") or [])

        reason = (
            f"Condition matched at GT {cur_gt}"
            if matched
            else f"Condition not met within max_ticks={max_t}"
        )
        return {
            "matched": matched,
            "trigger_gt": cur_gt if matched else None,
            "ticks_run": steps_taken,
            "max_ticks": max_t,
            "reason": reason,
            "outputs": dict(cur_outputs),
            "matched_detail": matched_detail,
            "subticks": subticks,
            "entity_count": len(cur_entities),
        }

    def waveform(
        self,
        ticks: int = 20,
        ports: Optional[Sequence[str]] = None,
        probes: Optional[Dict[str, Sequence[int]]] = None,
        include_subticks: bool = True,
    ) -> Dict[str, Any]:
        """Record a multi-channel digital/analog waveform across `ticks` GT on this open timeline."""
        tid = self._tid()
        total_t = max(0, int(ticks))
        c_dict = _coerce_circuit(self._circuit)
        st0 = self._engine.timeline_state(tid)
        gt_start = int(st0.get("gt", 0))

        block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
        for b in st0.get("blocks") or []:
            bp = b.get("pos")
            if bp and len(bp) >= 3:
                block_map[(int(bp[0]), int(bp[1]), int(bp[2]))] = dict(b)

        in_ports: Dict[str, Tuple[int, int, int]] = {}
        out_ports: Dict[str, Tuple[int, int, int]] = {}
        analog_channels: List[str] = []
        for p in c_dict.get("inputs") or []:
            if isinstance(p, dict) and p.get("name") and p.get("pos") and len(p["pos"]) >= 3:
                pname = str(p["name"])
                in_ports[pname] = (int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))
                if str(p.get("kind") or "") == "analog" and pname not in analog_channels:
                    analog_channels.append(pname)
        for p in c_dict.get("outputs") or []:
            if isinstance(p, dict) and p.get("name") and p.get("pos") and len(p["pos"]) >= 3:
                pname = str(p["name"])
                out_ports[pname] = (int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))
                if str(p.get("kind") or "") == "analog" and pname not in analog_channels:
                    analog_channels.append(pname)

        probe_coords: Dict[str, Tuple[int, int, int]] = {}
        if isinstance(probes, dict):
            for k, v in probes.items():
                if isinstance(v, (list, tuple)) and len(v) >= 3:
                    probe_coords[str(k)] = (int(v[0]), int(v[1]), int(v[2]))

        allowed = {str(p) for p in ports} if ports is not None else None
        channel_order: List[str] = []
        for nm in list(in_ports.keys()) + list(out_ports.keys()) + list(probe_coords.keys()):
            if nm not in channel_order and (allowed is None or nm in allowed):
                channel_order.append(nm)
        for nm in (st0.get("outputs") or {}).keys():
            if nm not in channel_order and (allowed is None or nm in allowed):
                channel_order.append(str(nm))

        channels: Dict[str, List[int]] = {ch: [] for ch in channel_order}
        transitions: List[Dict[str, Any]] = []
        subtick_phases: Dict[int, Dict[int, int]] = {}

        def _sample_row(gt_val: int, outs_map: Dict[str, Any]) -> None:
            for ch in channel_order:
                if ch in outs_map:
                    v = int(outs_map[ch])
                elif ch in probe_coords:
                    v = _client_sample_block_signal(block_map.get(probe_coords[ch]))
                elif ch in in_ports:
                    v = _client_sample_block_signal(block_map.get(in_ports[ch]))
                elif ch in out_ports:
                    v = _client_sample_block_signal(block_map.get(out_ports[ch]))
                else:
                    v = 0
                if v > 1 and ch not in analog_channels:
                    analog_channels.append(ch)
                prev = channels[ch][-1] if channels[ch] else None
                channels[ch].append(v)
                if prev is not None and v != prev:
                    transitions.append({"gt": gt_val, "channel": ch, "from": prev, "to": v})

        _sample_row(gt_start, dict(st0.get("outputs") or {}))
        cur_gt = gt_start
        for step_i in range(1, total_t + 1):
            delta = self._engine.timeline_step_delta(tid, 1)
            for rpos in delta.get("removed_positions") or []:
                if rpos and len(rpos) >= 3:
                    block_map.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
            for cb in delta.get("changed_blocks") or []:
                cp = cb.get("pos")
                if cp and len(cp) >= 3:
                    block_map[(int(cp[0]), int(cp[1]), int(cp[2]))] = dict(cb)
            cur_gt = int(delta.get("gt", gt_start + step_i))
            _sample_row(cur_gt, dict(delta.get("outputs") or {}))
            if include_subticks:
                st_rep = self._engine.timeline_subticks(tid, cur_gt)
                pmap: Dict[int, int] = {}
                for ev in st_rep.get("events") or []:
                    if isinstance(ev, dict):
                        ph = int(ev.get("phase", 0))
                        pmap[ph] = pmap.get(ph, 0) + 1
                if pmap:
                    subtick_phases[cur_gt] = pmap

        return {
            "circuit": str(c_dict.get("name") or "circuit"),
            "timeline_id": tid,
            "ticks": total_t,
            "gt_range": [gt_start, cur_gt],
            "channels": channels,
            "analog_channels": analog_channels,
            "transitions": transitions,
            "subtick_phases": subtick_phases,
        }


class JitSession:
    """Context manager wrapping a compiled signal-graph JIT handle (`jit_compile` / `jit_close`)."""

    def __init__(
        self,
        engine: "RedstoneEngine",
        circuit: Any,
        *,
        version: Optional[str] = None,
    ) -> None:
        self._engine = engine
        self._circuit = circuit
        self._version = version
        self.jit_id: Optional[int] = None
        self.compile_result: Optional[Dict[str, Any]] = None
        self.node_count: int = 0
        self.edge_count: int = 0
        self.collapsed_dust: int = 0
        self._closed = False

    def open(self) -> "JitSession":
        if self.jit_id is None and not self._closed:
            res = self._engine.jit_compile(self._circuit, version=self._version)
            self.compile_result = res
            if not res.get("compiled") or "jit_id" not in res:
                raise RedstoneEngineError(
                    f"Circuit could not be compiled by JIT: {res.get('reason', 'unsupported dynamic blocks')}"
                )
            self.jit_id = int(res["jit_id"])
            self.node_count = int(res.get("node_count", 0))
            self.edge_count = int(res.get("edge_count", 0))
            self.collapsed_dust = int(res.get("collapsed_dust", 0))
        return self

    def close(self) -> Optional[Dict[str, Any]]:
        if self._closed or self.jit_id is None:
            self._closed = True
            return None
        jid = self.jit_id
        self._closed = True
        self.jit_id = None
        return self._engine.jit_close(jid)

    @property
    def is_open(self) -> bool:
        return self.jit_id is not None and not self._closed

    @property
    def closed(self) -> bool:
        return self._closed

    def _jid(self) -> int:
        if self.jit_id is None or self._closed:
            raise RedstoneEngineError("JitSession is not open (use `with eng.open_jit(...) as jit:`).")
        return self.jit_id

    def __enter__(self) -> "JitSession":
        return self.open()

    def __exit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        try:
            self.close()
        except Exception:
            if exc is None:
                raise

    def set_input(self, port: str, value: int) -> Dict[str, Any]:
        return self._engine.jit_set_input(self._jid(), str(port), int(value))

    def step(self, ticks: int = 1, inputs: Optional[Dict[str, int]] = None) -> Dict[str, Any]:
        return self._engine.jit_step(self._jid(), ticks=int(ticks), inputs=inputs)

    def bench_active(self, ticks: int = 200000) -> Dict[str, Any]:
        return self._engine.jit_bench_active(self._jid(), ticks=int(ticks))

    def run_vectors(
        self,
        vectors: Sequence[Dict[str, Any]],
        settle_ticks: int = 24,
    ) -> Dict[str, Any]:
        """Batch truth-table / stimulus-vector helper stepping the compiled JIT across `vectors`.

        Each item in `vectors` may be:
          - `{"A": 1, "B": 0}` (input mapping directly), OR
          - `{"inputs": {"A": 1, "B": 0}, "expected": {"Y": 1}}` (with optional expected outputs).
        """
        jid = self._jid()
        settle = max(1, int(settle_ticks))
        rows: List[Dict[str, Any]] = []
        passed_cnt = 0
        failed_cnt = 0

        for idx, raw_vec in enumerate(vectors):
            if not isinstance(raw_vec, dict):
                raise TypeError(f"Vector at index {idx} must be a dict, got {type(raw_vec).__name__}")
            if isinstance(raw_vec.get("inputs"), dict):
                in_map = {str(k): int(v) for k, v in raw_vec["inputs"].items()}
                expected = raw_vec.get("expected") if isinstance(raw_vec.get("expected"), dict) else (
                    raw_vec.get("expected_outputs") if isinstance(raw_vec.get("expected_outputs"), dict) else None
                )
            else:
                expected = raw_vec.get("expected") if isinstance(raw_vec.get("expected"), dict) else (
                    raw_vec.get("expected_outputs") if isinstance(raw_vec.get("expected_outputs"), dict) else None
                )
                in_map = {
                    str(k): int(v)
                    for k, v in raw_vec.items()
                    if k not in ("expected", "expected_outputs", "name", "label")
                }

            step_res = self._engine.jit_step(jid, ticks=settle, inputs=in_map)
            outputs = {str(k): int(v) for k, v in (step_res.get("outputs") or {}).items()}
            mismatches: List[Dict[str, Any]] = []
            if expected is not None:
                for ek, ev in expected.items():
                    ek_s = str(ek)
                    exp_i = int(ev)
                    act_i = outputs.get(ek_s)
                    if act_i is None:
                        mismatches.append({"port": ek_s, "expected": exp_i, "actual": None})
                    elif exp_i in (0, 1) and act_i in (0, 15) and exp_i == (1 if act_i > 0 else 0):
                        # Accept digital 1 <-> SS 15 equivalence when binary expected value is provided
                        pass
                    elif act_i != exp_i:
                        mismatches.append({"port": ek_s, "expected": exp_i, "actual": act_i})

            row_ok = len(mismatches) == 0
            if row_ok:
                passed_cnt += 1
            else:
                failed_cnt += 1
            row: Dict[str, Any] = {
                "index": idx,
                "inputs": in_map,
                "outputs": outputs,
                "passed": row_ok,
                "mismatches": mismatches,
            }
            if expected is not None:
                row["expected"] = {str(k): int(v) for k, v in expected.items()}
            if "name" in raw_vec:
                row["name"] = str(raw_vec["name"])
            rows.append(row)

        return {
            "jit_id": jid,
            "settle_ticks": settle,
            "total": len(rows),
            "passed_count": passed_cnt,
            "failed_count": failed_cnt,
            "all_passed": failed_cnt == 0,
            "results": rows,
        }


class RedstoneEngine:
    """Thread-safe persistent stdio JSON-RPC client to the high-speed Rust `rsforge` core."""

    def __init__(self, binary_path: Optional[str | Path] = None):
        self.binary_path = Path(binary_path) if binary_path else default_binary_path()
        self._proc: Optional[subprocess.Popen[str]] = None
        self._req_id = 0
        self._lock = threading.Lock()
        self._stderr_tail: deque[str] = deque(maxlen=64)
        self._stderr_thread: Optional[threading.Thread] = None

    def _drain_stderr(self, pipe: Any) -> None:
        try:
            for line in pipe:
                self._stderr_tail.append(line.rstrip("\r\n"))
        except Exception:
            pass

    def start(self) -> "RedstoneEngine":
        with self._lock:
            return self._start_unlocked()

    def _start_unlocked(self) -> "RedstoneEngine":
        if self._proc is not None and self._proc.poll() is None:
            return self
        if not self.binary_path.exists():
            raise FileNotFoundError(
                f"rsforge binary not found at {self.binary_path}. Build it via `cargo build --release` in engine/ or set RSFORGE_BIN."
            )
        self._stderr_tail.clear()
        self._proc = subprocess.Popen(
            [str(self.binary_path), "serve"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        if self._proc.stderr is not None:
            t = threading.Thread(target=self._drain_stderr, args=(self._proc.stderr,), daemon=True)
            t.start()
            self._stderr_thread = t
        return self

    def close(self) -> None:
        with self._lock:
            if self._proc is not None:
                try:
                    if self._proc.stdin:
                        self._proc.stdin.close()
                    if self._proc.stdout:
                        self._proc.stdout.close()
                    if self._proc.stderr:
                        self._proc.stderr.close()
                    self._proc.wait(timeout=3)
                except Exception:
                    self._proc.kill()
                self._proc = None

    def __enter__(self) -> "RedstoneEngine":
        return self.start()

    def __exit__(self, exc_type, exc, tb) -> None:
        self.close()

    def call(self, method: str, params: Optional[Dict[str, Any]] = None) -> Any:
        with self._lock:
            if self._proc is None or self._proc.poll() is not None:
                self._start_unlocked()
            assert self._proc is not None and self._proc.stdin is not None and self._proc.stdout is not None
            self._req_id += 1
            payload = dict(params) if params else {}
            if "circuit" in payload:
                payload["circuit"] = _coerce_circuit(payload["circuit"])
            req = {"id": self._req_id, "method": method, "params": payload}
            self._proc.stdin.write(json.dumps(req) + "\n")
            self._proc.stdin.flush()
            line = self._proc.stdout.readline()
            if not line:
                err = "\n".join(self._stderr_tail)
                raise RedstoneEngineError(f"rsforge process exited unexpectedly: {err}")
            resp = json.loads(line)
            if not resp.get("ok"):
                raise RedstoneEngineError(resp.get("error", "unknown engine error"))
            return resp["result"]

    # --- High-level Typed API ---

    def ping(self) -> Dict[str, Any]:
        return self.call("ping")

    def list_templates(self) -> List[Dict[str, str]]:
        return self.call("list_templates")

    def get_template(self, name: str) -> Dict[str, Any]:
        return self.call("get_template", {"name": name})

    def render_ascii(self, circuit: Dict[str, Any]) -> Dict[str, Any]:
        return self.call("render_ascii", {"circuit": circuit})

    def list_versions(self) -> List[Dict[str, Any]]:
        return self.call("list_versions")

    def sim_open(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        settle_ticks: int = 0,
        world_time: Optional[int] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        c = _coerce_circuit(circuit)
        if world_time is not None or environment is not None:
            c = dict(c)
            if world_time is not None:
                c["world_time"] = int(world_time)
            if environment is not None:
                c["environment"] = dict(environment)
        params: Dict[str, Any] = {"circuit": c, "settle_ticks": int(settle_ticks)}
        if version is not None:
            params["version"] = version
        if world_time is not None:
            params["world_time"] = int(world_time)
        if environment is not None:
            params["environment"] = dict(environment)
        return self.call("sim_open", params)

    def sim_step(
        self,
        session_id: int,
        inputs: Optional[Dict[str, int]] = None,
        ticks: int = 1,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"session_id": int(session_id), "ticks": int(ticks)}
        if inputs is not None:
            params["inputs"] = inputs
        return self.call("sim_step", params)

    def sim_close(self, session_id: int) -> Dict[str, Any]:
        return self.call("sim_close", {"session_id": int(session_id)})

    def sim_bench_active(self, session_id: int, ticks: int = 2000) -> Dict[str, Any]:
        return self.call("sim_bench_active", {"session_id": int(session_id), "ticks": int(ticks)})

    def drc(self, circuit: Dict[str, Any], version: Optional[str] = None) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit}
        if version:
            params["version"] = version
        return self.call("drc", params)

    def simulate(
        self,
        circuit: Dict[str, Any],
        ticks: int = 20,
        inputs: Optional[Dict[str, int]] = None,
        schedule: Optional[List[Dict[str, Any]]] = None,
        record_frames: bool = False,
        version: Optional[str] = None,
        world_time: Optional[int] = None,
        environment: Optional[Dict[str, Any]] = None,
        world_seed: Optional[int] = None,
        silent_inputs: bool = False,
    ) -> Dict[str, Any]:
        """`silent_inputs`: inputs change like blocks set by a command, which sculk sensors do not hear."""
        params: Dict[str, Any] = {
            "circuit": circuit,
            "ticks": int(ticks),
            "record_frames": bool(record_frames),
        }
        if version is not None:
            params["version"] = version
        if world_time is not None:
            params["world_time"] = int(world_time)
        if environment is not None:
            params["environment"] = environment
        if world_seed is not None:
            params["world_seed"] = int(world_seed)
        if inputs is not None:
            params["inputs"] = inputs
        if schedule is not None:
            params["schedule"] = schedule
        if silent_inputs:
            params["silent_inputs"] = True
        return self.call("simulate", params)

    def verify_truth_table(
        self,
        circuit: Dict[str, Any],
        spec: Optional[str] = None,
        vectors: Optional[List[Dict[str, Any]]] = None,
        settle_ticks: Optional[int] = None,
        require_drc: bool = True,
        analog_values: Optional[Sequence[int]] = None,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "require_drc": bool(require_drc),
        }
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        if version is not None:
            params["version"] = version
        if spec is not None:
            params["spec"] = spec
        if vectors is not None:
            params["vectors"] = vectors
        if analog_values is not None:
            params["analog_values"] = list(analog_values)
        return self.call("verify_truth_table", params)

    def verify_cross_version(
        self,
        circuit: Dict[str, Any],
        spec: str,
        versions: Optional[Sequence[str]] = None,
        settle_ticks: Optional[int] = None,
        require_drc: bool = True,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "spec": spec,
            "require_drc": bool(require_drc),
        }
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        if versions is not None:
            params["versions"] = list(versions)
        return self.call("verify_cross_version", params)

    def verify_bedrock_determinism(
        self,
        circuit: Dict[str, Any],
        spec: str,
        trials: int = 16,
        settle_ticks: Optional[int] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "spec": spec, "trials": int(trials)}
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        return self.call("verify_bedrock_determinism", params)

    def verify_physics(
        self,
        circuit: Dict[str, Any],
        assertions: List[Dict[str, Any]],
        schedule: Optional[List[Dict[str, Any]]] = None,
        total_ticks: int = 120,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        c = _coerce_circuit(circuit)
        if environment is not None:
            c = dict(c)
            c["environment"] = dict(environment)
        params: Dict[str, Any] = {
            "circuit": c,
            "schedule": schedule or [],
            "total_ticks": int(total_ticks),
            "assertions": assertions,
        }
        if version is not None:
            params["version"] = version
        if world_seed is not None:
            params["world_seed"] = int(world_seed)
        if environment is not None:
            params["environment"] = dict(environment)
        return self.call("verify_physics", params)

    def optimize_tnt_cannon(
        self,
        circuit: Dict[str, Any],
        target: Tuple[float, float, float],
        fire_port: str = "FIRE",
        total_ticks: int = 140,
        steps: int = 40,
        seed: int = 42,
        max_charge_tnt: Optional[int] = None,
        min_charge_tnt: int = 1,
        restarts: int = 3,
        exhaustive: bool = False,
        max_shots_logged: int = 64,
        reach_tolerance: float = 3.0,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "fire_port": fire_port,
            "target": list(target),
            "total_ticks": int(total_ticks),
            "steps": int(steps),
            "seed": int(seed),
            "min_charge_tnt": int(min_charge_tnt),
            "restarts": int(restarts),
            "exhaustive": bool(exhaustive),
            "max_shots_logged": int(max_shots_logged),
            "reach_tolerance": float(reach_tolerance),
        }
        if max_charge_tnt is not None:
            params["max_charge_tnt"] = int(max_charge_tnt)
        return self.call("optimize_tnt_cannon", params)

    def optimize_mace_loadout(
        self,
        target_health: float = 20.0,
        armor: float = 20.0,
        toughness: float = 12.0,
        protection: int = 16,
        max_height: int = 64,
        critical: bool = True,
        *,
        armor_toughness: Optional[float] = None,
        allow_crit: Optional[bool] = None,
    ) -> Dict[str, Any]:
        """Compute smallest one-shot drop heights and damage curves for Mace loadouts (none, Breach I-IV, Density I-V)."""
        eff_toughness = float(armor_toughness) if armor_toughness is not None else float(toughness)
        eff_crit = bool(allow_crit) if allow_crit is not None else bool(critical)
        return self.call(
            "optimize_mace_loadout",
            {
                "target_health": float(target_health),
                "armor": float(armor),
                "toughness": eff_toughness,
                "protection": int(protection),
                "max_height": int(max_height),
                "critical": eff_crit,
            },
        )

    def verify_symbolic_sat(
        self,
        circuit: Dict[str, Any],
        spec: str,
        settle_ticks: Optional[int] = None,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "spec": spec}
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        if version is not None:
            params["version"] = version
        return self.call("verify_symbolic_sat", params)

    def verify_fsm(
        self,
        circuit: Dict[str, Any],
        fsm: Dict[str, Any],
        max_states: int = 256,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "fsm": fsm, "max_states": int(max_states)}
        if version is not None:
            params["version"] = version
        return self.call("verify_fsm", params)

    def verify_temporal(
        self,
        circuit: Dict[str, Any],
        schedule: List[Dict[str, Any]],
        total_ticks: int,
        properties: List[Dict[str, Any]],
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "schedule": schedule,
            "total_ticks": int(total_ticks),
            "properties": properties,
        }
        if version is not None:
            params["version"] = version
        return self.call("verify_temporal", params)

    def verify_hazards(
        self,
        circuit: Dict[str, Any],
        settle_ticks: Optional[int] = None,
        all_pairs: bool = False,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "all_pairs": bool(all_pairs),
        }
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        if version is not None:
            params["version"] = version
        return self.call("verify_hazards", params)

    def propagation_matrix(
        self,
        circuit: Any,
        *,
        max_inputs: int = 6,
        settle_ticks: int = 32,
        version: Optional[str] = None,
        transition_matrix: bool = False,
        analog_levels: Optional[Sequence[int]] = None,
        custom_vectors: Optional[Sequence[Dict[str, int]]] = None,
    ) -> Dict[str, Any]:
        """Exhaustively simulate input combinations, returning truth table, critical-path GT latency, hazards, and optional Hamming-1 transition delays."""
        from .dsl import measure_propagation_matrix

        return measure_propagation_matrix(
            self,
            circuit,
            max_inputs=int(max_inputs),
            settle_ticks=int(settle_ticks),
            version=version,
            transition_matrix=bool(transition_matrix),
            analog_levels=analog_levels,
            custom_vectors=custom_vectors,
        )

    def export_vcd(
        self,
        waveform: Dict[str, Any],
        output_path: Optional[Union[str, Path]] = None,
        timescale: str = "50ms",
    ) -> str:
        """Export a digital/analog redstone waveform dict to IEEE 1364 `.vcd` (GTKWave / Surfer)."""
        from .dsl import export_vcd as _export_vcd

        return _export_vcd(waveform, output_path=output_path, timescale=timescale)

    def verify_tileable(
        self,
        circuit: Dict[str, Any],
        stride: Tuple[int, int, int] = (0, 0, 1),
        settle_ticks: int = 20,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "stride": list(stride),
            "settle_ticks": int(settle_ticks),
        }
        if version is not None:
            params["version"] = version
        return self.call("verify_tileable", params)

    def hill_climb(
        self,
        circuit: Dict[str, Any],
        spec: Optional[str] = None,
        vectors: Optional[List[Dict[str, Any]]] = None,
        strategy: str = "hybrid",
        objective: str = "balanced",
        steps: int = 1500,
        restarts: int = 2,
        seed: int = 42,
        settle_ticks: Optional[int] = None,
        editable_bounds: Optional[Tuple[Tuple[int, int, int], Tuple[int, int, int]]] = None,
        enforce_drc: bool = True,
        allow_analog: bool = True,
        tile_stride: Optional[Tuple[int, int, int]] = None,
        version: Optional[str] = None,
        versions: Optional[Sequence[str]] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "strategy": strategy,
            "objective": objective,
            "steps": int(steps),
            "restarts": int(restarts),
            "seed": int(seed),
            "enforce_drc": bool(enforce_drc),
            "allow_analog": bool(allow_analog),
        }
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        if version is not None:
            params["version"] = version
        if versions is not None:
            params["versions"] = list(versions)
        if spec is not None:
            params["spec"] = spec
        if vectors is not None:
            params["vectors"] = vectors
        if editable_bounds is not None:
            params["editable_bounds"] = {
                "min": list(editable_bounds[0]),
                "max": list(editable_bounds[1]),
            }
        if tile_stride is not None:
            params["tile_stride"] = list(tile_stride)
        return self.call("hill_climb", params)

    # --- Deterministic Time-Travel & Sub-Tick Causal Backtrace ---

    def timeline_open(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        keyframe_interval: int = 16,
        bedrock_seed: int = 0,
        actions: Optional[List[Dict[str, Any]]] = None,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "keyframe_interval": int(keyframe_interval),
            "bedrock_seed": int(bedrock_seed),
        }
        if version is not None:
            params["version"] = version
        if actions is not None:
            params["actions"] = actions
        if world_seed is not None:
            params["world_seed"] = int(world_seed)
        return self.call("timeline_open", params)

    def timeline_step(self, timeline_id: int, ticks: int = 1) -> Dict[str, Any]:
        return self.call("timeline_step", {"timeline_id": int(timeline_id), "ticks": int(ticks)})

    def timeline_step_delta(self, timeline_id: int, ticks: int = 1) -> Dict[str, Any]:
        return self.call("timeline_step_delta", {"timeline_id": int(timeline_id), "ticks": int(ticks)})

    def timeline_step_subtick(self, timeline_id: int) -> Dict[str, Any]:
        return self.call("timeline_step_subtick", {"timeline_id": int(timeline_id)})

    def timeline_seek(self, timeline_id: int, gt: int) -> Dict[str, Any]:
        return self.call("timeline_seek", {"timeline_id": int(timeline_id), "gt": int(gt)})

    def timeline_edit_at(self, timeline_id: int, gt: int, action: Dict[str, Any]) -> Dict[str, Any]:
        return self.call(
            "timeline_edit_at",
            {"timeline_id": int(timeline_id), "gt": int(gt), "action": action},
        )

    def timeline_switch_branch(
        self, timeline_id: int, branch_id: int, gt: Optional[int] = None
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"timeline_id": int(timeline_id), "branch_id": int(branch_id)}
        if gt is not None:
            params["gt"] = int(gt)
        return self.call("timeline_switch_branch", params)

    def timeline_state(self, timeline_id: int) -> Dict[str, Any]:
        return self.call("timeline_state", {"timeline_id": int(timeline_id)})

    def timeline_subticks(self, timeline_id: int, gt: Optional[int] = None) -> Dict[str, Any]:
        params: Dict[str, Any] = {"timeline_id": int(timeline_id)}
        if gt is not None:
            params["gt"] = int(gt)
        return self.call("timeline_subticks", params)

    def timeline_subticks_filtered(
        self,
        timeline_id: int,
        gt: Optional[int] = None,
        phases: Optional[Sequence[int]] = None,
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        """Fetch sub-tick events for `gt` and filter client-side by phase numbers (`0..5`) and/or voxel `pos=[x,y,z]`."""
        raw = self.timeline_subticks(timeline_id, gt=gt)
        out = dict(raw) if isinstance(raw, dict) else {"events": []}
        events = list(out.get("events") or [])
        phase_set: Optional[set] = None
        if phases is not None:
            if isinstance(phases, int):
                phase_set = {int(phases)}
            else:
                phase_set = {int(p) for p in phases}
        target_pos: Optional[List[int]] = None
        if pos is not None:
            target_pos = [int(pos[0]), int(pos[1]), int(pos[2])]

        filtered: List[Dict[str, Any]] = []
        for ev in events:
            if not isinstance(ev, dict):
                continue
            if phase_set is not None:
                raw_ph = ev.get("phase")
                if raw_ph is None:
                    raw_ph = ev.get("phase_num")
                try:
                    ev_ph = int(raw_ph) if raw_ph is not None else -1
                except (TypeError, ValueError):
                    ev_ph = -1
                if ev_ph not in phase_set:
                    continue
            if target_pos is not None:
                ep = ev.get("pos")
                if not (isinstance(ep, (list, tuple)) and len(ep) >= 3):
                    continue
                if [int(ep[0]), int(ep[1]), int(ep[2])] != target_pos:
                    continue
            filtered.append(ev)

        out["events"] = filtered
        out["total_events"] = len(events)
        out["filtered_count"] = len(filtered)
        out["filters"] = {
            "phases": sorted(phase_set) if phase_set is not None else None,
            "pos": target_pos,
        }
        return out

    def timeline_causal_trace(
        self,
        timeline_id: int,
        pos: Tuple[int, int, int],
        gt: Optional[int] = None,
        window_gt: int = 24,
        max_depth: int = 16,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": list(pos),
            "window_gt": int(window_gt),
            "max_depth": int(max_depth),
        }
        if gt is not None:
            params["gt"] = int(gt)
        return self.call("timeline_causal_trace", params)

    def timeline_strike_lightning(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Strike lightning at integer voxel `pos` on an open timeline (redirects to lightning rods, charges creepers, de-oxidizes copper, transforms villagers/pigs/mooshrooms)."""
        return self.call(
            "timeline_strike_lightning",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_give_allay_item(
        self, timeline_id: int, entity_id: int, item: Optional[str] = None
    ) -> Dict[str, Any]:
        """Give (or clear when `item=None`) an Allay's held filter item on an open timeline."""
        return self.call(
            "timeline_give_allay_item",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "item": str(item) if item is not None else None,
            },
        )

    def timeline_detonate_creeper(self, timeline_id: int, entity_id: int) -> Dict[str, Any]:
        """Trigger a Creeper (normal or charged) detonation on an open timeline."""
        return self.call(
            "timeline_detonate_creeper",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
            },
        )

    def timeline_interact_redstone_ore(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Interact with / step on Redstone Ore or Deepslate Redstone Ore at `pos` to light it and emit a block update."""
        return self.call(
            "timeline_interact_redstone_ore",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_interact_bed(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Interact with a Bed at `pos` on an open timeline (triggers Nether/End bed explosion or Overworld sleep/respawn check)."""
        return self.call(
            "timeline_interact_bed",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_interact_respawn_anchor(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Interact with a Respawn Anchor at `pos` on an open timeline (charges glowstone or detonates outside the Nether)."""
        return self.call(
            "timeline_interact_respawn_anchor",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_interact_dragon_egg(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Interact with a Dragon Egg at `pos` on an open timeline (teleports deterministically and triggers block updates)."""
        return self.call(
            "timeline_interact_dragon_egg",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_set_boat_input(
        self, timeline_id: int, entity_id: int, thrust: Sequence[float]
    ) -> Dict[str, Any]:
        """Apply `[forward, strafe]` (or `[vx, vz]`) boat steering thrust to a Boat/Chest Boat entity on an open timeline."""
        return self.call(
            "timeline_set_boat_input",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "thrust": [float(thrust[0]), float(thrust[1])],
            },
        )

    def timeline_interact_vault(
        self,
        timeline_id: int,
        pos: Sequence[int],
        player: str = "p1",
        key_item: str = "trial_key",
    ) -> Dict[str, Any]:
        """Unlock a Trial Chamber Vault at `pos` for `player` using `key_item` ('trial_key' or 'ominous_trial_key')."""
        return self.call(
            "timeline_interact_vault",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "player": str(player),
                "key_item": str(key_item),
            },
        )

    def timeline_cure_villager(
        self,
        timeline_id: int,
        entity_id: int,
        fast_ticks: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Start curing a Zombie Villager entity on an open timeline (Weakness + Golden Apple; optional `fast_ticks`)."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
        }
        if fast_ticks is not None:
            params["fast_ticks"] = int(fast_ticks)
        return self.call("timeline_cure_villager", params)

    def timeline_apply_ominous_bottle(
        self,
        timeline_id: int,
        amplifier: int = 0,
    ) -> Dict[str, Any]:
        """Apply Bad Omen (Ominous Bottle I..V, `amplifier=0..4`) to trigger Trial Omen / Raid Omen on an open timeline."""
        return self.call(
            "timeline_apply_ominous_bottle",
            {
                "timeline_id": int(timeline_id),
                "amplifier": int(amplifier),
            },
        )

    def timeline_ring_bell(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Ring a Bell block at `pos` on an open timeline (emits a vibration, alerts villagers).

        `glowing_raiders` counts the raiders within 48 blocks that will glow, if at least one is within 32;
        they start glowing after `reveal_in_gt` (45 GT, or None when no raider is near).
        """
        return self.call(
            "timeline_ring_bell",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_reel_fishing_bobber(
        self,
        timeline_id: int,
        entity_id: int,
    ) -> Dict[str, Any]:
        """Reel in a Fishing Bobber on an open timeline (yields a catch or pulls the hooked entity).

        Returns `biting`, `in_open_water`, `caught_category` (`fish`, `junk`, `treasure` or None), `caught_item`,
        `xp_awarded` and `durability_cost` (1 catch, 3 item, 5 entity, 2 stuck in ground, 0 nothing).
        """
        return self.call(
            "timeline_reel_fishing_bobber",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
            },
        )

    def timeline_damage_mob(
        self,
        timeline_id: int,
        entity_id: int,
        amount: float = 1.0,
        is_axe: Optional[bool] = None,
        attacker_id: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Deal `amount` damage to a living mob entity on an open timeline (optional `is_axe=True` disables raised shields for 100 GT).

        `attacker_id` names the mob that struck: a Warden turns on it at once."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
            "amount": float(amount),
        }
        if is_axe is not None:
            params["is_axe"] = bool(is_axe)
        if attacker_id is not None:
            params["attacker_id"] = int(attacker_id)
        return self.call("timeline_damage_mob", params)

    def timeline_ignite_block(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str = "flint_and_steel",
    ) -> Dict[str, Any]:
        """Ignite a block or Nether Portal frame at `pos` using `flint_and_steel` or `fire_charge` on an open timeline."""
        return self.call(
            "timeline_ignite_block",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "item": str(item),
            },
        )

    def timeline_repair_iron_golem(
        self,
        timeline_id: int,
        entity_id: int,
    ) -> Dict[str, Any]:
        """Repair a damaged Iron Golem by +25 HP (one Iron Ingot) on an open timeline, updating its crackiness tier."""
        return self.call(
            "timeline_repair_iron_golem",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
            },
        )

    def timeline_equip_mob(
        self,
        timeline_id: int,
        entity_id: int,
        item: str,
        frost_walker_level: Optional[int] = None,
        shield_raised: Optional[bool] = None,
    ) -> Dict[str, Any]:
        """Equip an item/armor/shield (e.g. `iron_helmet`, `carved_pumpkin`, `diamond_boots`, `shield`) onto a living mob on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
            "item": str(item),
        }
        if frost_walker_level is not None:
            params["frost_walker_level"] = int(frost_walker_level)
        if shield_raised is not None:
            params["shield_raised"] = bool(shield_raised)
        return self.call("timeline_equip_mob", params)

    def timeline_set_mob_immunity(
        self,
        timeline_id: int,
        entity_id: int,
        immune_to_zombification: bool = True,
    ) -> Dict[str, Any]:
        """Toggle `IsImmuneToZombification` on a Piglin, Piglin Brute, or Hoglin on an open timeline."""
        return self.call(
            "timeline_set_mob_immunity",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "immune_to_zombification": bool(immune_to_zombification),
            },
        )

    def timeline_throw_potion(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Sequence[float],
        potion: str = "water",
    ) -> Dict[str, Any]:
        """Spawn and throw a Splash Potion projectile at `pos` with velocity `vel` on an open timeline."""
        return self.call(
            "timeline_throw_potion",
            {
                "timeline_id": int(timeline_id),
                "pos": [float(pos[0]), float(pos[1]), float(pos[2])],
                "vel": [float(vel[0]), float(vel[1]), float(vel[2])],
                "potion": str(potion),
            },
        )

    def timeline_campfire_add_item(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str,
    ) -> Dict[str, Any]:
        """Place a raw food item onto a lit Campfire at `pos` on an open timeline (up to 4 slots, 600 GT cook time)."""
        return self.call(
            "timeline_campfire_add_item",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "item": str(item),
            },
        )

    def timeline_extinguish_campfire(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Extinguish a lit Campfire / Soul Campfire at `pos` on an open timeline (drops cooking items & updates observers)."""
        return self.call(
            "timeline_extinguish_campfire",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_insert_ender_eye(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Insert an Eye of Ender into an End Portal Frame at `pos` (emits comparator SS 15 & activates 12-frame End Portal)."""
        return self.call(
            "timeline_insert_ender_eye",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_break_tripwire(
        self,
        timeline_id: int,
        pos: Sequence[int],
        with_shears: bool = False,
    ) -> Dict[str, Any]:
        """Break a Tripwire block at `pos` (`with_shears=True` disarms silently; `False` pulses attached Tripwire Hooks)."""
        return self.call(
            "timeline_break_tripwire",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "with_shears": bool(with_shears),
            },
        )

    def timeline_villager_trade(
        self,
        timeline_id: int,
        entity_id: int,
        base_price: int = 32,
        price_multiplier: float = 0.2,
        execute: bool = True,
    ) -> Dict[str, Any]:
        """Quote or execute a Villager trade on an open timeline (demand pricing, curing discount, trade lock & restock state)."""
        return self.call(
            "timeline_villager_trade",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "base_price": int(base_price),
                "price_multiplier": float(price_multiplier),
                "execute": bool(execute),
            },
        )

    def timeline_set_spawner_mob(
        self,
        timeline_id: int,
        pos: Sequence[int],
        mob: str,
        delay: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Configure a Monster Spawner at `pos` with target `mob` and optional spawn `delay` ticks on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            "mob": str(mob),
        }
        if delay is not None:
            params["delay"] = int(delay)
        return self.call("timeline_set_spawner_mob", params)

    def timeline_scrape_copper(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Axe-scrape wax or one oxidation stage off a Copper block / Copper Bulb / Copper Chest at `pos` on an open timeline."""
        return self.call(
            "timeline_scrape_copper",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_brush_armadillo(
        self,
        timeline_id: int,
        entity_id: int,
        brush_durability: int = 64,
    ) -> Dict[str, Any]:
        """Brush an Armadillo entity to drop an Armadillo Scute and consume brush durability on an open timeline."""
        return self.call(
            "timeline_brush_armadillo",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "brush_durability": int(brush_durability),
            },
        )

    def timeline_reflect_fireball(
        self,
        timeline_id: int,
        entity_id: int,
        dir: Optional[Sequence[float]] = None,
    ) -> Dict[str, Any]:
        """Deflect/reflect a Ghast Large Fireball projectile along optional 3D direction vector `dir` on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
        }
        if dir is not None:
            params["dir"] = [float(dir[0]), float(dir[1]), float(dir[2])]
        return self.call("timeline_reflect_fireball", params)

    def timeline_interact_piglin_trigger(
        self,
        timeline_id: int,
        pos: Sequence[int],
        action: str = "open_container",
    ) -> Dict[str, Any]:
        """Trigger Piglin aggro (e.g. `open_container`, `break_gold`) near `pos` on an open timeline."""
        return self.call(
            "timeline_interact_piglin_trigger",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "action": str(action),
            },
        )

    def timeline_provoke_zombified_piglins(
        self,
        timeline_id: int,
        entity_id: Optional[int] = None,
        pos: Optional[Sequence[Union[int, float]]] = None,
        anger_ticks: int = 600,
    ) -> Dict[str, Any]:
        """Provoke a Zombified Piglin (and nearby pack) on an open timeline (`entity_id` and/or `pos`, `anger_ticks`)."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "anger_ticks": int(anger_ticks),
        }
        if entity_id is not None:
            params["entity_id"] = int(entity_id)
        if pos is not None:
            p_vals = []
            for v in pos[:3]:
                fv = float(v)
                p_vals.append(int(fv) if fv.is_integer() else fv)
            params["pos"] = p_vals
        return self.call("timeline_provoke_zombified_piglins", params)

    def timeline_eat_cake(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Eat one slice of a Cake at `pos` on an open timeline (steps `bites=0..6`, comparator SS `14..2`, removes on bite 7)."""
        return self.call(
            "timeline_eat_cake",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_set_shulker_peek(
        self,
        timeline_id: int,
        entity_id: int,
        peek: int,
    ) -> Dict[str, Any]:
        """Set a Shulker entity's shell peek opening (`0..100`) on an open timeline."""
        return self.call(
            "timeline_set_shulker_peek",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "peek": int(peek),
            },
        )

    def timeline_enderman_block(
        self,
        timeline_id: int,
        entity_id: int,
        action: str = "pickup",
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        """Command an Enderman entity to `'pickup'` or `'place'` a carryable block at optional `pos` on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
            "action": str(action),
        }
        if pos is not None:
            params["pos"] = [int(pos[0]), int(pos[1]), int(pos[2])]
        return self.call("timeline_enderman_block", params)

    def timeline_compost_item(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str,
    ) -> Dict[str, Any]:
        """Attempt to compost `item` into a Composter at `pos` on an open timeline (advances fill level 0..8 -> bone meal)."""
        return self.call(
            "timeline_compost_item",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "item": str(item),
            },
        )

    # --- Wave 19 Timeline RPCs ---

    def timeline_launch_lingering(
        self,
        timeline_id: int,
        action: str = "throw",
        kind: str = "lingering_potion",
        pos: Sequence[float] = (0.5, 1.0, 0.5),
        vel: Optional[Sequence[float]] = None,
        potion: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Launch a Lingering Potion, Dragon Fireball, or spawn an AreaEffectCloud on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "action": str(action),
            "kind": str(kind),
            "pos": [float(pos[0]), float(pos[1]), float(pos[2])],
        }
        if vel is not None:
            params["vel"] = [float(vel[0]), float(vel[1]), float(vel[2])]
        if potion is not None:
            params["potion"] = str(potion)
        return self.call("timeline_launch_lingering", params)

    def timeline_interact_cauldron(
        self,
        timeline_id: int,
        pos: Sequence[int],
        action: str = "fill",
        potion: Optional[str] = None,
        arrow_count: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Fill, dip tipped arrows, or drain a Potion/Water/Lava Cauldron at `pos` on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            "action": str(action),
        }
        if potion is not None:
            params["potion"] = str(potion)
        if arrow_count is not None:
            params["arrow_count"] = int(arrow_count)
        return self.call("timeline_interact_cauldron", params)

    def timeline_harvest_beehive(
        self,
        timeline_id: int,
        pos: Sequence[int],
        tool: str = "shears",
        source: str = "player",
    ) -> Dict[str, Any]:
        """Harvest honey/honeycomb from a Beehive/Bee Nest at `pos` (`tool`: shears/glass_bottle, `source`: player/dispenser)."""
        return self.call(
            "timeline_harvest_beehive",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "tool": str(tool),
                "source": str(source),
            },
        )

    def timeline_interact_bookshelf(
        self,
        timeline_id: int,
        pos: Sequence[int],
        slot: Optional[int] = None,
        book: Optional[str] = None,
        lectern_action: Optional[str] = None,
        page: Optional[int] = None,
        total_pages: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Insert/remove a book in a Chiseled Bookshelf slot or flip/place/take a Lectern book at `pos`."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
        }
        if slot is not None:
            params["slot"] = int(slot)
        if book is not None:
            params["book"] = str(book)
        if lectern_action is not None:
            params["lectern_action"] = str(lectern_action)
        if page is not None:
            params["page"] = int(page)
        if total_pages is not None:
            params["total_pages"] = int(total_pages)
        return self.call("timeline_interact_bookshelf", params)

    def timeline_trigger_mob_combat(
        self,
        timeline_id: int,
        entity_id: int,
        action: str = "attack",
        target_pos: Optional[Sequence[float]] = None,
        spell: Optional[str] = None,
        deterministic_stun: Optional[bool] = None,
    ) -> Dict[str, Any]:
        """Trigger Wave 19 mob combat mechanics (Evoker spells, Ravager shield-stun/roar, Goat ram, Creeper swell, etc.)."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
            "action": str(action),
        }
        if target_pos is not None:
            params["target_pos"] = [float(target_pos[0]), float(target_pos[1]), float(target_pos[2])]
        if spell is not None:
            params["spell"] = str(spell)
        if deterministic_stun is not None:
            params["deterministic_stun"] = bool(deterministic_stun)
        return self.call("timeline_trigger_mob_combat", params)

    # --- Wave 20 Timeline RPCs ---

    def timeline_feed_mob(
        self,
        timeline_id: int,
        entity_id: int,
        item: str,
    ) -> Dict[str, Any]:
        """Feed `item` to a mob on an open timeline (breeding, taming, healing, growth).

        Covers Allay amethyst shard duplication, Parrot seeds / cookie, every animal's own food, taming (bones for
        wolves, raw fish for cats and ocelots) and slimeballs for tadpoles. An adult that is ready to breed returns
        `action="in_love"`; two such animals near each other have a baby (turtles and frogs: eggs) about 60 game
        ticks later. Horses and donkeys need a golden carrot or golden apple, llamas a hay block, camels cactus.
        """
        return self.call(
            "timeline_feed_mob",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "item": str(item),
            },
        )

    def timeline_bucket_mob(
        self,
        timeline_id: int,
        action: str = "scoop",
        entity_id: Optional[int] = None,
        pos: Optional[Sequence[float]] = None,
        mob_type: Optional[str] = None,
        variant: Optional[Union[int, str]] = None,
    ) -> Dict[str, Any]:
        """Scoop an aquatic mob (Axolotl, Pufferfish, Tadpole, etc.) into a bucket or release it at `pos` on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "action": str(action),
        }
        if entity_id is not None:
            params["entity_id"] = int(entity_id)
        if pos is not None:
            params["pos"] = [float(pos[0]), float(pos[1]), float(pos[2])]
        if mob_type is not None:
            params["mob_type"] = str(mob_type)
        if variant is not None:
            if isinstance(variant, int) and not isinstance(variant, bool):
                params["variant"] = int(variant)
            else:
                _ax_map = {"lucy": 0, "wild": 1, "gold": 2, "cyan": 3, "blue": 4}
                v_s = str(variant).strip().lower()
                if v_s in _ax_map:
                    params["variant"] = _ax_map[v_s]
                elif v_s.isdigit():
                    params["variant"] = int(v_s)
                else:
                    params["variant"] = v_s
        return self.call("timeline_bucket_mob", params)

    def timeline_launch_trident(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Sequence[float],
        impaling: Optional[int] = None,
        loyalty: Optional[int] = None,
        channeling: Optional[bool] = None,
        owner_pos: Optional[Sequence[float]] = None,
    ) -> Dict[str, Any]:
        """Launch a thrown Trident projectile with optional Impaling, Loyalty, Channeling, and `owner_pos` on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [float(pos[0]), float(pos[1]), float(pos[2])],
            "vel": [float(vel[0]), float(vel[1]), float(vel[2])],
        }
        if impaling is not None:
            params["impaling"] = int(impaling)
        if loyalty is not None:
            params["loyalty"] = int(loyalty)
        if channeling is not None:
            params["channeling"] = bool(channeling)
        if owner_pos is not None:
            params["owner_pos"] = [float(owner_pos[0]), float(owner_pos[1]), float(owner_pos[2])]
        return self.call("timeline_launch_trident", params)

    def timeline_shoot_crossbow(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Sequence[float],
        piercing: Optional[int] = None,
        spectral: Optional[bool] = None,
        arrow_effect: Optional[str] = None,
        on_fire: Optional[bool] = None,
    ) -> Dict[str, Any]:
        """Shoot a Crossbow bolt/arrow with optional Piercing I-IV, Spectral glowing, tipped `arrow_effect`, or `on_fire` on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [float(pos[0]), float(pos[1]), float(pos[2])],
            "vel": [float(vel[0]), float(vel[1]), float(vel[2])],
        }
        if piercing is not None:
            params["piercing"] = int(piercing)
        if spectral is not None:
            params["spectral"] = bool(spectral)
        if arrow_effect is not None:
            params["arrow_effect"] = str(arrow_effect)
        if on_fire is not None:
            params["on_fire"] = bool(on_fire)
        return self.call("timeline_shoot_crossbow", params)

    def timeline_set_environment(
        self,
        timeline_id: int,
        biome: Optional[str] = None,
        moon_phase: Optional[int] = None,
        weather: Optional[str] = None,
        time_of_day: Optional[int] = None,
        difficulty: Optional[str] = None,
        witch_hut: Optional[bool] = None,
        pillager_outpost: Optional[bool] = None,
        player_pos: Optional[Sequence[float]] = None,
        player_mending_damage: Optional[int] = None,
        raid_active: Optional[bool] = None,
        trader_spawning: Optional[bool] = None,
    ) -> Dict[str, Any]:
        """Mutate live WorldEnvironment (biome, moon_phase 0..7, weather, time_of_day, difficulty, witch_hut, pillager_outpost, player_pos, player_mending_damage, raid_active, trader_spawning) on an open timeline.

        Setting `biome` also sets or clears snow; vindicators only break doors while `raid_active`.
        With `trader_spawning` and a `player_pos`, a trader with two llamas may arrive once a day.
        """
        params: Dict[str, Any] = {"timeline_id": int(timeline_id)}
        if biome is not None:
            params["biome"] = str(biome)
        if moon_phase is not None:
            params["moon_phase"] = int(moon_phase)
        if weather is not None:
            params["weather"] = str(weather)
        if time_of_day is not None:
            params["time_of_day"] = int(time_of_day)
        if difficulty is not None:
            params["difficulty"] = str(difficulty)
        if witch_hut is not None:
            params["witch_hut"] = bool(witch_hut)
        if pillager_outpost is not None:
            params["pillager_outpost"] = bool(pillager_outpost)
        if player_pos is not None:
            params["player_pos"] = [float(player_pos[0]), float(player_pos[1]), float(player_pos[2])]
        if player_mending_damage is not None:
            params["player_mending_damage"] = int(player_mending_damage)
        if raid_active is not None:
            params["raid_active"] = bool(raid_active)
        if trader_spawning is not None:
            params["trader_spawning"] = bool(trader_spawning)
        return self.call("timeline_set_environment", params)

    # --- Wave 21 Timeline RPCs ---

    def timeline_mount_action(
        self,
        timeline_id: int,
        entity_id: int,
        action: str,
        power: Optional[float] = None,
        armor: Optional[str] = None,
        yaw_deg: Optional[float] = None,
        passenger_id: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Act on a horse, donkey, mule, camel or llama on an open timeline.

        `action` is `tame` (always works), `try_tame` (one ride: the more `temper` from feeding, the better the
        odds), `saddle`, `equip_chest`, `equip_armor` (with `armor`), `equip_carpet` (llamas, `armor` names the
        carpet), `jump` / `dash` (with
        `power` 0..1, default 1, and `yaw_deg`, 0 = south/+Z and -90 = east/+X), `toggle_sit`, or `mount` /
        `dismount` (with `passenger_id`). Returns `jumped_vy`, `dash_cooldown`, `tamed`, `saddled`, `has_chest`,
        `chest_slots`, `camel_sitting`, `horse_armor`, `temper`, `passenger`, `passenger2` and `state`, and for llamas
        `llama_strength` and `llama_carpet`.
        """
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
            "action": str(action),
        }
        if power is not None:
            params["power"] = float(power)
        if armor is not None:
            params["armor"] = str(armor)
        if yaw_deg is not None:
            params["yaw_deg"] = float(yaw_deg)
        if passenger_id is not None:
            params["passenger_id"] = int(passenger_id)
        return self.call("timeline_mount_action", params)

    def timeline_leash_mob(
        self,
        timeline_id: int,
        entity_id: int,
        holder_id: Optional[int] = None,
        fence_pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        """Put a mob on a lead held by entity `holder_id` or tied to the fence at `fence_pos`; neither lets it go.

        The lead pulls from 6 blocks and snaps beyond 10. Llamas near a led llama line up behind it as a caravan.
        Returns `leash_holder`, `leash_knot` and `state`; `ok` is False with a `reason` for mobs that take no lead.
        """
        params: Dict[str, Any] = {"timeline_id": int(timeline_id), "entity_id": int(entity_id)}
        if holder_id is not None:
            params["holder_id"] = int(holder_id)
        if fence_pos is not None:
            params["fence_pos"] = [int(v) for v in fence_pos]
        return self.call("timeline_leash_mob", params)

    def timeline_pet_action(self, timeline_id: int, entity_id: int, action: str) -> Dict[str, Any]:
        """Tell a tamed wolf, cat or parrot to `sit` or `stand`, or let its owner log off (`owner_leaves`) or on (`owner_returns`).

        Without their owner all its pets sit down and do not breed. With an owner, standing pets follow `player_pos`
        from 10 blocks away (parrots from 5) and teleport from 12. Returns `pet_sitting`, `owner_offline` and `state`; `ok` is False
        with a `reason` for other mobs.
        """
        return self.call("timeline_pet_action", {"timeline_id": int(timeline_id), "entity_id": int(entity_id), "action": str(action)})

    def timeline_spawn_trader(self, timeline_id: int, pos: Optional[Sequence[float]] = None) -> Dict[str, Any]:
        """Let a Wandering Trader with two llamas arrive the way the game does it: on open ground within 48 blocks of
        the nearest bell, or of `pos` (default: `player_pos`). Returns `trader_id`, `llama_ids` and `state`; `ok` is
        False with a `reason` if there is no room. For the game's own daily roll set `trader_spawning` instead.
        """
        params: Dict[str, Any] = {"timeline_id": int(timeline_id)}
        if pos is not None:
            params["pos"] = [float(v) for v in pos]
        return self.call("timeline_spawn_trader", params)

    def timeline_trader_offers(self, timeline_id: int, entity_id: int) -> Dict[str, Any]:
        """List a Wandering Trader's `offers`, rolling them from the version's trade table on first use.

        Each offer has `buy` and `sell` (`item`, `count`, and `enchant_level` on enchanted tools), `uses`,
        `max_uses`, `price_multiplier` and `sold_out`. Traders never restock.
        """
        return self.call("timeline_trader_offers", {"timeline_id": int(timeline_id), "entity_id": int(entity_id)})

    def timeline_trader_trade(
        self,
        timeline_id: int,
        entity_id: int,
        offer: int,
        times: int = 1,
    ) -> Dict[str, Any]:
        """Use offer number `offer` (from 0) up to `times` times, stopping when it is sold out.

        Returns `times` actually traded, `paid` and `received` item totals, `xp_dropped`, `offer` and `state`;
        `ok` is False with a `reason` when nothing was left to buy.
        """
        return self.call(
            "timeline_trader_trade",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "offer": int(offer),
                "times": int(times),
            },
        )

    def timeline_cast_fishing_rod(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Optional[Sequence[float]] = None,
        lure: Optional[int] = None,
        luck_of_the_sea: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Cast a fishing bobber from `pos` with optional Lure / Luck of the Sea `0..3`; returns its `entity_id`."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [float(pos[0]), float(pos[1]), float(pos[2])],
        }
        if vel is not None:
            params["vel"] = [float(vel[0]), float(vel[1]), float(vel[2])]
        if lure is not None:
            params["lure"] = int(lure)
        if luck_of_the_sea is not None:
            params["luck_of_the_sea"] = int(luck_of_the_sea)
        return self.call("timeline_cast_fishing_rod", params)

    def timeline_use_anvil(
        self,
        timeline_id: int,
        pos: Sequence[int],
        left: Union[str, Dict[str, Any]],
        right: Optional[Union[str, Dict[str, Any]]] = None,
        rename: Optional[str] = None,
        creative: Optional[bool] = None,
    ) -> Dict[str, Any]:
        """Combine, repair, enchant or rename items in the anvil at `pos` on an open timeline.

        `left` / `right` are item ids or `{item, count?, durability? (remaining), max_durability?,
        enchants?: [{id, level}], repair_cost?, name?}`. Returns `xp_level_cost`, `too_expensive`, `result_*`,
        `new_repair_cost`, `materials_used`, `anvil_chipped`, `anvil_block_after` and `state`.
        """
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            "left": _workshop_item(left),
        }
        if right is not None:
            params["right"] = _workshop_item(right)
        if rename is not None:
            params["rename"] = str(rename)
        if creative is not None:
            params["creative"] = bool(creative)
        return self.call("timeline_use_anvil", params)

    def timeline_use_grindstone(
        self,
        timeline_id: int,
        pos: Sequence[int],
        left: Union[str, Dict[str, Any]],
        right: Optional[Union[str, Dict[str, Any]]] = None,
    ) -> Dict[str, Any]:
        """Disenchant or combine items (same shapes as `timeline_use_anvil`) in the grindstone at `pos`.

        Returns `result_item`, `result_durability`, `preserved_curses`, `stripped_enchants`, `new_repair_cost`,
        `xp_dropped` and `state`.
        """
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            "left": _workshop_item(left),
        }
        if right is not None:
            params["right"] = _workshop_item(right)
        return self.call("timeline_use_grindstone", params)

    def timeline_name_mob(self, timeline_id: int, entity_id: int, name: str) -> Dict[str, Any]:
        """Use a name tag on a mob (it stops despawning).

        `easter_egg` in the result is `johnny` (vindicator), `jeb_` (sheep), `toast` (rabbit), `dinnerbone`
        (`Dinnerbone` or `Grumm`) or None.
        """
        return self.call(
            "timeline_name_mob",
            {"timeline_id": int(timeline_id), "entity_id": int(entity_id), "name": str(name)},
        )

    def open_timeline(
        self,
        circuit: Any,
        version: Optional[str] = None,
        keyframe_interval: int = 16,
        bedrock_seed: int = 0,
        actions: Optional[List[Dict[str, Any]]] = None,
        world_seed: Optional[int] = None,
    ) -> TimelineSession:
        """Create a `TimelineSession` context manager that reliably closes its engine handle on exit."""
        return TimelineSession(
            self,
            circuit,
            version=version,
            keyframe_interval=keyframe_interval,
            bedrock_seed=bedrock_seed,
            actions=actions,
            world_seed=world_seed,
        )

    def open_jit(
        self,
        circuit: Any,
        version: Optional[str] = None,
    ) -> JitSession:
        """Create a `JitSession` context manager that compiles the circuit on enter and closes `jit_id` on exit."""
        return JitSession(self, circuit, version=version)

    def verify_golden_vcd(
        self,
        circuit: Any,
        vcd_path: Union[str, Path],
        *,
        ticks: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        ports: Optional[Sequence[str]] = None,
        world_seed: Optional[int] = None,
        tolerance_gt: int = 0,
    ) -> Dict[str, Any]:
        """Simulate `circuit` and compare its recorded port waveform against a golden IEEE 1364 `.vcd` file or text."""
        from .dsl import diff_waveforms, parse_vcd

        c_dict = _coerce_circuit(circuit)
        golden = parse_vcd(vcd_path)
        sim_ticks = int(ticks) if ticks is not None else max(0, int(golden.get("ticks", 1)) - 1)
        port_filter = {str(p) for p in ports} if ports is not None else None

        in_ports = list(c_dict.get("inputs") or [])
        out_ports = list(c_dict.get("outputs") or [])
        in_names = {str(p.get("name", "")) for p in in_ports}
        out_names = {str(p.get("name", "")) for p in out_ports}
        colliding = in_names & out_names

        channel_specs: List[Tuple[str, str, Any, bool]] = []
        for p in in_ports:
            pname = str(p.get("name") or "")
            if not pname:
                continue
            ch_name = f"IN:{pname}" if pname in colliding else pname
            if port_filter is not None and pname not in port_filter and ch_name not in port_filter:
                continue
            pos = p.get("pos")
            ptup = (int(pos[0]), int(pos[1]), int(pos[2])) if pos and len(pos) >= 3 else None
            channel_specs.append((ch_name, "input", (pname, ptup), str(p.get("kind", "")) == "analog"))

        for p in out_ports:
            pname = str(p.get("name") or "")
            if not pname:
                continue
            ch_name = f"OUT:{pname}" if pname in colliding else pname
            if port_filter is not None and pname not in port_filter and ch_name not in port_filter:
                continue
            pos = p.get("pos")
            ptup = (int(pos[0]), int(pos[1]), int(pos[2])) if pos and len(pos) >= 3 else None
            channel_specs.append((ch_name, "output", (pname, ptup), str(p.get("kind", "")) == "analog"))

        channels: Dict[str, List[int]] = {spec[0]: [] for spec in channel_specs}
        analog_set = {spec[0] for spec in channel_specs if spec[3]}

        with self.open_timeline(
            c_dict,
            version=version,
            keyframe_interval=max(4, min(16, sim_ticks or 4)),
            actions=actions or [],
            world_seed=world_seed,
        ) as tl:
            st0 = (tl.open_result or {}).get("state") or tl.state()
            block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
            for b in st0.get("blocks") or []:
                pos = b.get("pos")
                if pos and len(pos) >= 3:
                    block_map[(int(pos[0]), int(pos[1]), int(pos[2]))] = b

            def _rec(outs: Dict[str, Any]) -> None:
                for ch_name, kind, ref, _hint in channel_specs:
                    pname, ptup = ref
                    if kind == "output" and pname in outs:
                        val = int(outs[pname])
                    else:
                        val = _client_sample_block_signal(block_map.get(ptup) if ptup is not None else None)
                    channels[ch_name].append(val)
                    if val > 1:
                        analog_set.add(ch_name)

            _rec(st0.get("outputs") or {})
            for _gt in range(1, sim_ticks + 1):
                delta = tl.step_delta(1)
                for rpos in delta.get("removed_positions") or []:
                    if rpos and len(rpos) >= 3:
                        block_map.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
                for cb in delta.get("changed_blocks") or []:
                    cpos = cb.get("pos")
                    if cpos and len(cpos) >= 3:
                        block_map[(int(cpos[0]), int(cpos[1]), int(cpos[2]))] = cb
                _rec(delta.get("outputs") or {})

        actual_wf: Dict[str, Any] = {
            "circuit": str(c_dict.get("name") or "circuit"),
            "ticks": sim_ticks,
            "gt_range": [0, sim_ticks],
            "channels": channels,
            "analog_channels": sorted(analog_set),
        }
        diff_res = diff_waveforms(golden, actual_wf, tolerance_gt=int(tolerance_gt))
        return {
            "verified": bool(diff_res["match"]),
            "match": bool(diff_res["match"]),
            "mismatch_count": int(diff_res["mismatch_count"]),
            "first_mismatch": diff_res["first_mismatch"],
            "mismatches": diff_res["mismatches"],
            "channels_compared": diff_res["channels_compared"],
            "tolerance_gt": int(tolerance_gt),
            "summary": diff_res["summary"],
            "ticks": sim_ticks,
            "version": str(version or c_dict.get("version") or "java_1_21_4"),
            "golden": golden,
            "actual": actual_wf,
        }

    def timeline_close(self, timeline_id: int) -> Dict[str, Any]:
        return self.call("timeline_close", {"timeline_id": int(timeline_id)})

    # --- Compiled Redstone JIT Engine ---

    def jit_compile(self, circuit: Dict[str, Any], version: Optional[str] = None) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit}
        if version is not None:
            params["version"] = version
        return self.call("jit_compile", params)

    def jit_set_input(self, jit_id: int, port: str, value: int) -> Dict[str, Any]:
        return self.call("jit_set_input", {"jit_id": int(jit_id), "port": port, "value": int(value)})

    def jit_step(
        self, jit_id: int, ticks: int = 1, inputs: Optional[Dict[str, int]] = None
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"jit_id": int(jit_id), "ticks": int(ticks)}
        if inputs is not None:
            params["inputs"] = inputs
        return self.call("jit_step", params)

    def jit_close(self, jit_id: int) -> Dict[str, Any]:
        return self.call("jit_close", {"jit_id": int(jit_id)})

    def jit_benchmark(
        self, circuit: Dict[str, Any], version: Optional[str] = None, ticks: int = 50000
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "ticks": int(ticks)}
        if version is not None:
            params["version"] = version
        return self.call("jit_benchmark", params)

    def jit_bench_active(self, jit_id: int, ticks: int = 200000) -> Dict[str, Any]:
        return self.call("jit_bench_active", {"jit_id": int(jit_id), "ticks": int(ticks)})

    def voxel_bench_active(
        self, circuit: Dict[str, Any], version: Optional[str] = None, ticks: int = 2000
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "ticks": int(ticks)}
        if version is not None:
            params["version"] = version
        return self.call("voxel_bench_active", params)

    def bench(self, quick: bool = False, filter: Optional[str] = None) -> Dict[str, Any]:
        """Run the standardized native Rust benchmark suite inside the engine and return structured JSON metrics."""
        params: Dict[str, Any] = {"quick": bool(quick)}
        if filter:
            params["filter"] = str(filter)
        return self.call("bench", params)

    def bench_timeline_delta(
        self,
        template: str = "flying_machine_2way",
        version: str = "java_1_21_4",
        ticks: int = 2000,
        keyframe_interval: int = 16,
        include_json: bool = False,
    ) -> Dict[str, Any]:
        """Run pure-Rust `bench_timeline_delta` benchmark inside the engine (zero stdio per-tick overhead)."""
        return self.call(
            "bench_timeline_delta",
            {
                "template": str(template),
                "version": str(version),
                "ticks": int(ticks),
                "keyframe_interval": int(keyframe_interval),
                "include_json": bool(include_json),
            },
        )

    # --- Multi-Core Parallel Trials ---

    def run_trials(
        self,
        circuit: Dict[str, Any],
        trials: List[Dict[str, Any]],
        version: Optional[str] = None,
        max_threads: Optional[int] = 16,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "trials": trials,
            "max_threads": int(max_threads) if max_threads is not None else 16,
        }
        if version is not None:
            params["version"] = version
        if world_seed is not None:
            params["world_seed"] = int(world_seed)
        return self.call("run_trials", params)

    # --- Build-to-Code Decompiler ---

    def decompile_circuit(
        self, circuit: Dict[str, Any], version: Optional[str] = None
    ) -> Dict[str, Any]:
        """Convert any 3D Minecraft build into human-readable code (pseudocode, Python, JS, Verilog, Build DSL)."""
        params: Dict[str, Any] = {"circuit": circuit}
        if version is not None:
            params["version"] = version
        return self.call("decompile_circuit", params)

    # --- World-Logic Engine (Light, Mob Spawning, Crops, Fluids, Copper) ---

    def analyze_world_logic(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        """Run Mojang-exact light propagation, mob spawning, crop growth, fluid generator, ice-melt & copper oxidation analysis."""
        params: Dict[str, Any] = {"circuit": circuit}
        if version is not None:
            params["version"] = version
        if environment is not None:
            params["environment"] = environment
        return self.call("analyze_world_logic", params)

    def enchanting_offers(
        self,
        item: str,
        xp_seed: int = 0,
        bookshelves: Optional[int] = None,
        version: Optional[str] = None,
        circuit: Optional[Dict[str, Any]] = None,
        pos: Optional[Sequence[int]] = None,
        timeline_id: Optional[int] = None,
    ) -> Dict[str, Any]:
        """The three offers an enchanting table makes for `item` to a player whose `XpSeed` is `xp_seed`.

        Shelves come from `bookshelves` (default 15) or are counted around the table at `pos` in `circuit` or in an
        open timeline. Each of `offers` has `slot`, `level` needed, `lapis`, `levels_spent`, the `clue` the screen
        shows and all `enchants` you would get. `matches_game` is False in versions whose rolls are only alike.
        """
        params: Dict[str, Any] = {"item": str(item), "xp_seed": int(xp_seed)}
        if bookshelves is not None:
            params["bookshelves"] = int(bookshelves)
        if version is not None:
            params["version"] = version
        if pos is not None:
            params["pos"] = [int(v) for v in pos]
            if circuit is not None:
                params["circuit"] = circuit
            elif timeline_id is not None:
                params["timeline_id"] = int(timeline_id)
        elif timeline_id is not None and version is None:
            params["timeline_id"] = int(timeline_id)
        return self.call("enchanting_offers", params)

    def optimize_world_logic(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
        objective: str = "spawn_proof",
        steps: Optional[int] = None,
        seed: int = 42,
        allow_replace_blocks: bool = False,
    ) -> Dict[str, Any]:
        """Optimize world-logic objectives (spawn_proof, min_lights, mob_farm, mob_farm_patch, crop_layout)."""
        params: Dict[str, Any] = {
            "circuit": circuit,
            "objective": str(objective),
            "seed": int(seed),
            "allow_replace_blocks": bool(allow_replace_blocks),
        }
        if steps is not None:
            params["steps"] = int(steps)
        if version is not None:
            params["version"] = version
        if environment is not None:
            params["environment"] = environment
        return self.call("optimize_world_logic", params)

    def analyze_beacons_conduits(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        """Analyze Beacon pyramids (level 0..4, sky beam clearance, stained-glass tint, range, effect duration)
        and Conduit prismarine frames (3x3x3 water cube, frame block count, active/hostile-attack status, range)."""
        rep = self.analyze_world_logic(circuit, version=version, environment=environment)
        beacons = list(rep.get("beacons") or [])
        conduits = list(rep.get("conduits") or [])
        beacon_count = len(beacons)
        active_beacons = sum(
            1 for b in beacons if int(b.get("level", 0)) > 0 and bool(b.get("beam_clear", False))
        )
        max_beacon_level = max((int(b.get("level", 0)) for b in beacons), default=0)
        conduit_count = len(conduits)
        active_conduits = sum(1 for c in conduits if bool(c.get("active", False)))
        attacking_conduits = sum(1 for c in conduits if bool(c.get("attacks_hostiles", False)))

        bc_warnings: List[str] = []
        for w in rep.get("warnings") or []:
            ws = str(w)
            low = ws.lower()
            if "beacon" in low or "conduit" in low or "pyramid" in low or "prismarine" in low:
                bc_warnings.append(ws)
        for b in beacons:
            pos = b.get("pos")
            if not bool(b.get("beam_clear", False)):
                msg = f"Beacon at {pos} has a blocked sky beam."
                if msg not in bc_warnings:
                    bc_warnings.append(msg)
            elif int(b.get("level", 0)) == 0:
                msg = f"Beacon at {pos} has an incomplete pyramid base (level 0)."
                if msg not in bc_warnings:
                    bc_warnings.append(msg)
        for c in conduits:
            pos = c.get("pos")
            if not bool(c.get("water_cube_ok", False)):
                msg = f"Conduit at {pos} is missing a complete 3x3x3 water cube."
                if msg not in bc_warnings:
                    bc_warnings.append(msg)
            elif int(c.get("frame_blocks", 0)) < 16:
                msg = f"Conduit at {pos} needs >= 16 prismarine/sea_lantern frame blocks (found {int(c.get('frame_blocks', 0))})."
                if msg not in bc_warnings:
                    bc_warnings.append(msg)

        summary = (
            f"Beacons: {active_beacons}/{beacon_count} active (max L{max_beacon_level}); "
            f"Conduits: {active_conduits}/{conduit_count} active ({attacking_conduits} attacking)"
        )
        return {
            "version": rep.get("version"),
            "beacon_count": beacon_count,
            "active_beacons": active_beacons,
            "max_beacon_level": max_beacon_level,
            "beacons": beacons,
            "conduit_count": conduit_count,
            "active_conduits": active_conduits,
            "attacking_conduits": attacking_conduits,
            "conduits": conduits,
            "warnings": bc_warnings,
            "summary": summary,
        }

    def run_until(
        self,
        circuit: Dict[str, Any],
        condition: Any,
        max_ticks: int = 200,
        actions: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        include_subticks: bool = True,
    ) -> Dict[str, Any]:
        """Step a timeline 1 GT at a time via `timeline_step_delta` until `condition` matches or `max_ticks` elapses.

        `condition` accepts EITHER:
          - A Python callable `condition(snapshot) -> bool`, OR
          - A declarative dict:
            - `{"type": "port", "port": "Y", "op": "==", "value": 1}`
            - `{"type": "block_change", "pos": [x, y, z]}`
            - `{"type": "block_state", "pos": [x, y, z], "field": "lit", "op": "==", "value": True}`
            - `{"type": "container_items", "pos": [x, y, z], "op": ">=", "count": 64, "item": None}`
            - `{"type": "entity_count", "entity_type": None, "op": "==", "count": 0}`
        """
        is_fn = callable(condition)
        if not is_fn and not isinstance(condition, dict):
            raise TypeError(
                f"run_until 'condition' must be a callable or declarative condition dict; got {type(condition).__name__}"
            )
        max_t = max(0, int(max_ticks))
        c_dict = _coerce_circuit(circuit)

        tl = self.timeline_open(
            c_dict,
            version=version,
            keyframe_interval=max(8, min(32, max_t or 8)),
            actions=actions or [],
            world_seed=world_seed,
        )
        tid = int(tl["timeline_id"])
        try:
            st0 = tl.get("state") or self.timeline_state(tid)
            block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
            for b in st0.get("blocks") or []:
                bp = b.get("pos")
                if bp and len(bp) >= 3:
                    block_map[(int(bp[0]), int(bp[1]), int(bp[2]))] = dict(b)
            initial_block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {
                k: dict(v) for k, v in block_map.items()
            }

            def _index_invs(inv_list: Any) -> Dict[Tuple[int, int, int], Dict[str, Any]]:
                out: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
                for iv in inv_list or []:
                    if isinstance(iv, dict) and iv.get("pos") and len(iv["pos"]) >= 3:
                        ip = iv["pos"]
                        out[(int(ip[0]), int(ip[1]), int(ip[2]))] = iv
                return out

            cur_gt = int(st0.get("gt", 0))
            cur_outputs: Dict[str, Any] = dict(st0.get("outputs") or {})
            cur_invs_list: List[Dict[str, Any]] = list(st0.get("inventories") or [])
            inv_map = _index_invs(cur_invs_list)
            cur_entities: List[Dict[str, Any]] = list(st0.get("entities") or [])
            cur_quiescent = bool(st0.get("quiescent", False))
            cur_burnout = int(st0.get("burnout_count", 0))
            cur_items_lost = int(st0.get("items_lost", 0))
            last_changed: List[Dict[str, Any]] = []
            last_removed: List[List[int]] = []

            def _make_snapshot() -> Dict[str, Any]:
                return {
                    "gt": cur_gt,
                    "outputs": dict(cur_outputs),
                    "blocks": block_map,
                    "block_list": list(block_map.values()),
                    "initial_blocks": initial_block_map,
                    "inventories": inv_map,
                    "inventory_list": list(cur_invs_list),
                    "entities": list(cur_entities),
                    "entity_count": len(cur_entities),
                    "changed_blocks": list(last_changed),
                    "removed_positions": list(last_removed),
                    "quiescent": cur_quiescent,
                    "burnout_count": cur_burnout,
                    "items_lost": cur_items_lost,
                }

            def _check() -> Tuple[bool, Dict[str, Any]]:
                snap = _make_snapshot()
                if is_fn:
                    ok = bool(condition(snap))
                    return ok, {"type": "callable", "gt": cur_gt, "matched": ok}
                return _eval_declarative_condition(condition, snap)

            matched, matched_detail = _check()
            if not matched:
                for step_i in range(1, max_t + 1):
                    delta = self.timeline_step_delta(tid, 1)
                    last_removed = list(delta.get("removed_positions") or [])
                    last_changed = list(delta.get("changed_blocks") or [])
                    for rpos in last_removed:
                        if rpos and len(rpos) >= 3:
                            block_map.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
                    for cb in last_changed:
                        cp = cb.get("pos")
                        if cp and len(cp) >= 3:
                            block_map[(int(cp[0]), int(cp[1]), int(cp[2]))] = dict(cb)
                    cur_gt = int(delta.get("gt", step_i))
                    cur_outputs = dict(delta.get("outputs") or {})
                    if "inventories" in delta:
                        cur_invs_list = list(delta.get("inventories") or [])
                        inv_map = _index_invs(cur_invs_list)
                    if "entities" in delta:
                        cur_entities = list(delta.get("entities") or [])
                    cur_quiescent = bool(delta.get("quiescent", False))
                    cur_burnout = int(delta.get("burnout_count", 0))
                    cur_items_lost = int(delta.get("items_lost", 0))
                    matched, matched_detail = _check()
                    if matched:
                        break

            subticks: List[Dict[str, Any]] = []
            if matched and include_subticks:
                sub_rep = self.timeline_subticks(tid, cur_gt)
                subticks = list(sub_rep.get("events") or [])
        finally:
            self.timeline_close(tid)

        reason = (
            f"Condition matched at GT {cur_gt}"
            if matched
            else f"Condition not met within max_ticks={max_t}"
        )
        return {
            "matched": matched,
            "trigger_gt": cur_gt if matched else None,
            "ticks_run": cur_gt,
            "max_ticks": max_t,
            "reason": reason,
            "outputs": dict(cur_outputs),
            "matched_detail": matched_detail,
            "subticks": subticks,
            "entity_count": len(cur_entities),
        }
