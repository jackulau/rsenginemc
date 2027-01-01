"""Every entity field the engine serialises must survive export to a schematic and import back.

The field list is read from `engine/src/json.rs`, so a field added there without a sample in
`entity_samples.json` (shared with `studio/test_wasm.mjs`) or without export support fails here.
Entities are compared after the engine has read them, so a key the engine ignores does not count.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any, Dict, Iterator, List, Optional, Set, Tuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import RedstoneEngine, export_litematic, export_mcfunction, export_sponge_schem
from rsforge import load_litematic, load_schem
from rsforge.dsl import compose_circuits, rotate_circuit
from rsforge.entity_fields import ENTITY_FIELDS
from rsforge.schematics import (
    _nest_linked_riders,
    _serialize_entity_nbt,
    extract_region_mca,
    load_legacy_schematic,
    load_mcstructure,
    load_structure_nbt,
    nbt_byte_array,
    nbt_list,
    nbt_short,
    nbt_str,
    parse_mcfunction,
    save_mcstructure,
    save_structure_nbt,
    write_nbt_bytes,
    write_region_mca,
)

SAMPLES = Path(__file__).with_name("entity_samples.json")
GAME_TAGS = Path(__file__).with_name("entity_game_tags.json")
JS_FIELDS = ROOT / "studio" / "entity_fields.js"
JSON_RS = ROOT / "engine" / "src" / "json.rs"
ORIGIN = (3, 2, 5)
WIDTH = 10
REF_FIELDS = (
    "passenger", "passenger2", "vehicle", "owner_id", "hooked_entity", "guardian_target", "fireball_source_id",
    "shulker_bullet_target", "warden_target", "mate", "arrow_pierced_ids", "leash_holder", "caravan_head",
    "caravan_tail", "spit_target",
)
POS_FIELDS = (
    "workstation_pos", "allay_note_pos", "creaking_heart_pos", "beam_target", "door_break_pos", "goat_ram_target",
    "trident_owner_pos", "home_pos", "leash_knot", "walk_target",
)
# `id` is renumbered on import and `alive` is always true in a file, which holds only living entities.
NOT_COMPARED = {"id", "alive", "pos"}


def contract_keys(source: Optional[str] = None) -> Set[str]:
    """Keys written by `entity_to_json_with_meta`, the engine's entity contract."""
    text = source if source is not None else JSON_RS.read_text(encoding="utf-8")
    start = text.index("pub fn entity_to_json_with_meta")
    body = text[start : text.index("\npub fn ", start + 10)]
    return set(re.findall(r'\bo\.insert\(\s*"([a-z0-9_]+)"', body))


def sample_circuit() -> Dict[str, Any]:
    """Every sample on a floor whose min corner is not the world origin."""
    entities = []
    for i, fields in enumerate(json.loads(SAMPLES.read_text(encoding="utf-8"))["entities"]):
        pos = [ORIGIN[0] + i % WIDTH + 0.5, ORIGIN[1] + 1.0, ORIGIN[2] + i // WIDTH + 0.5]
        entities.append({"id": 10 + 7 * i, "pos": pos, "vel": [0.0, 0.0, 0.0], **fields})
    depth = (len(entities) - 1) // WIDTH + 1
    blocks = [
        {"pos": [ORIGIN[0] + x, ORIGIN[1], ORIGIN[2] + z], "type": "solid"} for x in range(WIDTH) for z in range(depth)
    ]
    return {"name": "entities", "blocks": blocks, "entities": entities}


def through_every_format(circuit: Dict[str, Any]) -> Iterator[Tuple[str, Dict[str, Any]]]:
    with tempfile.TemporaryDirectory() as tmp:
        d = Path(tmp)
        export_litematic(circuit, d / "c.litematic")
        yield "litematic", load_litematic(d / "c.litematic")
        for ver in (2, 3):
            export_sponge_schem(circuit, d / f"c{ver}.schem", version=ver)
            yield f"schem v{ver}", load_schem(d / f"c{ver}.schem")
        save_structure_nbt(circuit, d / "c.nbt")
        yield "structure nbt", load_structure_nbt(d / "c.nbt")
        save_mcstructure(circuit, d / "c.mcstructure")
        yield "mcstructure", load_mcstructure(d / "c.mcstructure")
        yield "mcfunction", parse_mcfunction(export_mcfunction(circuit, include_nbt=True))
        yield "mcfunction absolute", parse_mcfunction(
            export_mcfunction(circuit, origin=(100, 64, -30), include_nbt=True, absolute=True)
        )
        write_region_mca(circuit, d / "r.0.0.mca", origin=(0, 64, 0))
        yield "mca", extract_region_mca(d, ((0, 64, 0), (31, 90, 31)))
        size = [1 + max(b["pos"][i] for b in circuit["blocks"]) - ORIGIN[i] for i in range(3)]
        cells = size[0] * size[1] * size[2]
        root = {
            "Width": nbt_short(size[0]),
            "Height": nbt_short(size[1]),
            "Length": nbt_short(size[2]),
            "Materials": nbt_str("Alpha"),
            "Blocks": nbt_byte_array(bytes([1]) * cells),
            "Data": nbt_byte_array(bytes(cells)),
            "TileEntities": nbt_list(10, []),
            "Entities": nbt_list(
                10, [_serialize_entity_nbt(e, offset=tuple(map(float, ORIGIN))) for e in _nest_linked_riders(circuit["entities"])]
            ),
        }
        (d / "c.schematic").write_bytes(write_nbt_bytes("Schematic", root, compress=True))
        yield "legacy schematic", load_legacy_schematic(d / "c.schematic")


def engine_entities(engine: Any, circuit: Dict[str, Any]) -> List[Dict[str, Any]]:
    """The circuit's entities as the engine understands them."""
    bare = {k: circuit[k] for k in ("name", "blocks", "entities") if k in circuit}
    opened = engine.call("timeline_open", {"circuit": bare})
    engine.call("timeline_close", {"timeline_id": opened["timeline_id"]})
    return opened["state"]["entities"]


def comparable(entities: List[Dict[str, Any]], corner: List[int]) -> Dict[Tuple[float, ...], Dict[str, Any]]:
    """Entities by position, with references and stored positions made independent of ids and of the origin."""
    place = lambda p: tuple(round(float(a) - b, 3) for a, b in zip(p, corner))
    at = {e["id"]: place(e["pos"]) for e in entities}
    out: Dict[Tuple[float, ...], Dict[str, Any]] = {}
    for ent in entities:
        got = {k: v for k, v in ent.items() if k not in NOT_COMPARED}
        for key in REF_FIELDS:
            if key in got:
                refs = got[key] if isinstance(got[key], list) else [got[key]]
                got[key] = [at.get(r, "dangling") for r in refs]
        for key in POS_FIELDS:
            if key in got:
                got[key] = place(got[key])
        if "sniffer_dug_history" in got:
            got["sniffer_dug_history"] = [place(p) for p in got["sniffer_dug_history"]]
        if "wind_launch_y" in got:
            got["wind_launch_y"] -= corner[1]
        out[at[ent["id"]]] = got
    return out


def same(a: Any, b: Any) -> bool:
    if isinstance(a, bool) or isinstance(b, bool):
        return a is b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(a - b) <= 1e-4 * max(1.0, abs(a))
    if isinstance(a, (list, tuple)) and isinstance(b, (list, tuple)):
        return len(a) == len(b) and all(same(x, y) for x, y in zip(a, b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(same(a[k], b[k]) for k in a)
    return a == b


def min_corner(circuit: Dict[str, Any]) -> List[int]:
    return [min(b["pos"][i] for b in circuit["blocks"]) for i in range(3)]


def differences(engine: Any, circuit: Dict[str, Any], loaded: Dict[str, Any]) -> Dict[str, List[str]]:
    """{field: ["mob: before -> after"]} for everything the trip lost, changed or invented."""
    before = comparable(engine_entities(engine, circuit), min_corner(circuit))
    after = comparable(engine_entities(engine, loaded), min_corner(loaded))
    out: Dict[str, List[str]] = {}
    for at, src in before.items():
        name = src.get("mob") or src["type"]
        got = after.get(at)
        if got is None:
            out.setdefault("(entity)", []).append(f"{name}: missing")
            continue
        for key in sorted(src.keys() | got.keys()):
            if not same(src.get(key), got.get(key)):
                out.setdefault(key, []).append(f"{name}: {src.get(key)!r} -> {got.get(key)!r}")
    for at in after.keys() - before.keys():
        out.setdefault("(entity)", []).append(f"{after[at].get('mob') or after[at]['type']}: not in the original")
    return out


class EntityRoundTripTests(unittest.TestCase):
    maxDiff = None
    engine: Any

    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    def test_samples_cover_the_contract(self) -> None:
        used: Set[str] = set()
        for ent in engine_entities(self.engine, sample_circuit()):
            used |= ent.keys()
        self.assertEqual(sorted(contract_keys() - used), [], "add a sample for these fields to entity_samples.json")

    def test_every_field_survives_every_format(self) -> None:
        circuit = sample_circuit()
        for fmt, loaded in through_every_format(circuit):
            with self.subTest(fmt):
                self.assertEqual(differences(self.engine, circuit, loaded), {})

    def test_engine_state_survives_every_format(self) -> None:
        circuit = sample_circuit()
        circuit["entities"] = engine_entities(self.engine, circuit)
        for fmt, loaded in through_every_format(circuit):
            with self.subTest(fmt):
                self.assertEqual(differences(self.engine, circuit, loaded), {})

    def test_browser_uses_the_same_table(self) -> None:
        text = JS_FIELDS.read_text(encoding="utf-8")
        self.assertEqual(json.loads(text[text.index("{") : text.rindex("}") + 1]), ENTITY_FIELDS)

    @unittest.skipUnless(shutil.which("node"), "needs Node.js")
    def test_python_and_browser_read_each_other(self) -> None:
        circuit = sample_circuit()
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            export_litematic(circuit, d / "python.litematic")
            save_mcstructure(circuit, d / "python.mcstructure")
            run = subprocess.run(
                ["node", str(ROOT / "studio" / "entity_roundtrip.mjs"), tmp], capture_output=True, text=True, encoding="utf-8"
            )
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertEqual(json.loads(run.stdout), {})
            self.assertEqual(differences(self.engine, circuit, load_litematic(d / "studio.litematic")), {})
            self.assertEqual(differences(self.engine, circuit, load_mcstructure(d / "studio.mcstructure")), {})

    def test_game_tags(self) -> None:
        cases = json.loads(GAME_TAGS.read_text(encoding="utf-8"))
        floor = [{"pos": [0, 0, 0], "type": "solid"}]
        for ent, tags in cases["export"]:
            text = export_mcfunction({"blocks": floor, "entities": [{"pos": [0.5, 1, 0.5], **ent}]}, include_nbt=True)
            for tag in tags:
                with self.subTest(ent.get("mob") or ent["type"], tag=tag):
                    self.assertIn(tag, re.sub(r"[\s\"']", "", text))
        for kind, snbt, want in cases["import"]:
            got = parse_mcfunction(f"setblock ~ ~ ~ minecraft:stone\nsummon minecraft:{kind} ~0.5 ~1 ~0.5 {snbt}")["entities"][0]
            with self.subTest(kind, snbt=snbt):
                self.assertEqual({k: got.get(k) for k in want}, want)


class EntityLinkTests(unittest.TestCase):
    """References between entities, and positions stored in them."""

    FLOOR = [{"pos": [x, 0, z], "type": "solid"} for x in range(4) for z in range(4)]

    def _trip(self, circuit: Dict[str, Any]) -> List[Dict[str, Any]]:
        with tempfile.TemporaryDirectory() as tmp:
            save_structure_nbt(circuit, Path(tmp) / "c.nbt")
            return load_structure_nbt(Path(tmp) / "c.nbt")["entities"]

    def _hunt(self) -> Dict[str, Any]:
        return {
            "blocks": self.FLOOR,
            "entities": [
                {"id": 5, "type": "mob", "mob": "squid", "pos": [1.5, 1.0, 1.5]},
                {"id": 9, "type": "mob", "mob": "guardian", "pos": [2.5, 1.0, 1.5], "guardian_target": 5},
                {"id": 12, "type": "mob", "mob": "villager", "pos": [3.5, 1.0, 0.5], "workstation_pos": [3, 0, 2]},
            ],
        }

    def _assert_hunts(self, entities: List[Dict[str, Any]], pairs: int) -> None:
        ids = [e["id"] for e in entities]
        self.assertEqual(len(ids), len(set(ids)))
        by_id = {e["id"]: e for e in entities}
        hunters = [e for e in entities if e.get("mob") == "guardian"]
        self.assertEqual(len(hunters), pairs)
        for hunter in hunters:
            prey = by_id[hunter["guardian_target"]]
            self.assertEqual(prey["mob"], "squid")
            self.assertAlmostEqual(sum(abs(a - b) for a, b in zip(prey["pos"], hunter["pos"])), 1.0)

    def test_reference_to_a_missing_entity_is_dropped(self) -> None:
        circuit = self._hunt()
        del circuit["entities"][0]
        self.assertNotIn("guardian_target", self._trip(circuit)[0])

    def test_pasted_copies_keep_their_own_links(self) -> None:
        self._assert_hunts(self._trip(self._hunt()), 1)
        twice = compose_circuits(self._hunt(), self._hunt(), offset=(10, 0, 0))
        self._assert_hunts(self._trip(twice), 2)

    def test_stored_positions_move_with_the_build(self) -> None:
        moved = compose_circuits({"blocks": self.FLOOR}, self._hunt(), offset=(10, 2, 3))
        self.assertEqual([13, 2, 5], list(self._trip(moved)[-1]["workstation_pos"]))
        turned = rotate_circuit(self._hunt(), 90)
        job = next(e for e in turned["entities"] if e["mob"] == "villager")["workstation_pos"]
        self.assertEqual([1, 0, 3], [a - b for a, b in zip(job, min_corner(turned))])


if __name__ == "__main__":
    unittest.main()
