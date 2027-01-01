"""Wave 21 tests: horses, camels, tadpoles, wandering traders, fishing, anvils, grindstones and name tags.

`Wave21PythonTests` needs no Wave 21 engine. `Wave21EngineTests` runs the new RPCs and templates end to end
and needs an engine build that has them; its expected values come from vanilla Java 1.21.4.
"""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any, Dict, Iterator, List, Optional, Tuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import CircuitBuilder, RedstoneEngine, export_litematic, export_mcfunction, export_sponge_schem
from rsforge import load_litematic, load_schem, render_html_viewer
from rsforge.cli import _parse_item_arg, build_parser, main as cli_main
from rsforge.client import RedstoneEngineError
from rsforge.dsl import apply_mcfunction_patch, compose_circuits, diff_mcfunction_patch, rotate_circuit, tile_circuit
from rsforge.mcp_server import API_CATALOG, ENTITIES_MECHANICS_DOC, LEGACY_TOOLS, RedstoneMcpServer
from rsforge.schematics import (
    _KNOWN_MOB_IDS,
    _max_stack_for_item,
    _serialize_entity_nbt,
    extract_region_mca,
    load_mcstructure,
    load_structure_nbt,
    parse_mcfunction,
    save_mcstructure,
    save_structure_nbt,
    write_region_mca,
)
from rsforge.visualizer import _svg_block_colors, render_html_report, render_wiring_schematic_svg

NEW_MOBS = ("horse", "donkey", "camel", "tadpole", "wandering_trader")
NEW_TEMPLATES = (
    "equid_camel_tadpole_trader_lab",
    "open_water_fishing_conduit_bell_rig",
    "anvil_grindstone_composter_cauldron_workshop",
)
NEW_RPCS = (
    "timeline_mount_action",
    "timeline_cast_fishing_rod",
    "timeline_use_anvil",
    "timeline_use_grindstone",
    "timeline_name_mob",
)
DONKEY_CHEST = {
    "size": 15,
    "slots": [
        {"slot": 2, "item": "redstone", "count": 12, "max_stack": 64},
        {"slot": 14, "item": "hopper", "count": 3, "max_stack": 64},
    ],
}

# (entity type, mob, engine fields)
Sample = Tuple[str, Optional[str], Dict[str, Any]]
WAVE21_SAMPLES: List[Sample] = [
    (
        "mob",
        "horse",
        {
            "tamed": True,
            "saddled": True,
            "horse_jump_strength": 0.7,
            "horse_speed": 0.25,
            "horse_armor": "iron_horse_armor",
            "horse_variant": 3 | 2 << 8,
            "health": 25.0,
            "max_health": 28.0,
            "custom_name": "Dinnerbone",
        },
    ),
    ("mob", "donkey", {"tamed": True, "has_chest": True, "mob_inventory": DONKEY_CHEST}),
    ("mob", "camel", {"saddled": True, "camel_sitting": True, "camel_dash_cooldown": 40, "camel_pose_ticks": 30}),
    ("mob", "tadpole", {"tadpole_age": 12000}),
    (
        "mob",
        "wandering_trader",
        {"trader_despawn_ticks": 47000, "drink_timer": 12, "drinking_item": "potion", "invisibility_ticks": 3000},
    ),
    ("mob", "vindicator", {"custom_name": "Johnny", "vindicator_johnny": True, "door_break_ticks": 100}),
    ("mob", "sheep", {"custom_name": "jeb_", "sheep_color": 5}),
    ("mob", "frog", {"frog_variant": 0}),
    ("mob", "frog", {"frog_variant": 1}),
    ("mob", "frog", {"frog_variant": 2}),
    ("trident", None, {"trident_channeling": True, "stuck": True}),
    (
        "fishing_bobber",
        None,
        {
            "fishing_lure": 3,
            "fishing_luck": 2,
            "fishing_open_water": True,
            "fishing_wait_ticks": 300,
            "fishing_hook_ticks": 20,
            "fishing_bite_ticks": 10,
        },
    ),
]
WAVE20_SAMPLES: List[Sample] = [
    ("mob", "allay", {"allay_dancing": True, "allay_duplication_cooldown": 6000}),
    ("mob", "parrot", {"parrot_dancing": True, "parrot_tamed": True, "parrot_mimic_kind": "creeper"}),
    ("mob", "axolotl", {"axolotl_variant": 4, "axolotl_dry_ticks": 100, "play_dead_ticks": 200}),
    ("mob", "rabbit", {"rabbit_variant": 99, "rabbit_more_carrot_ticks": 40}),
    ("mob", "sheep", {"fatal_poison_ticks": 80, "hunger_ticks": 90, "mining_fatigue_ticks": 100}),
    ("mob", "vindicator", {"shield_raised_ticks": 5, "shield_disabled_ticks": 100}),
    ("arrow", None, {"arrow_piercing": 4}),
    ("arrow", None, {"arrow_is_spectral": True}),
    (
        "trident",
        None,
        {
            "trident_impaling": 5,
            "trident_loyalty": 3,
            "trident_owner_pos": [12.5, 7.0, 23.5],
            "trident_returning": True,
            "trident_returned": True,
        },
    ),
]


def _circuit(samples: List[Sample], at: Tuple[int, int, int] = (10, 3, 20)) -> Dict[str, Any]:
    """One entity per sample on a strip of blocks whose min corner is not the world origin."""
    entities = []
    for i, (etype, mob, fields) in enumerate(samples):
        ent = {"type": etype, "pos": [at[0] + i + 0.5, at[1] + 1.0, at[2] + 0.5], "vel": [0.0, 0.0, 0.0], **fields}
        if mob:
            ent["mob"] = mob
        entities.append(ent)
    return {
        "name": "wave21",
        "blocks": [{"pos": [at[0] + i, at[1], at[2]], "type": "solid"} for i in range(len(samples))],
        "entities": entities,
    }


def _through_every_format(circuit: Dict[str, Any]) -> Iterator[Tuple[str, Dict[str, Any]]]:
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
        yield "mcfunction positioned", parse_mcfunction(
            export_mcfunction(circuit, origin=(1, 2, 3), include_nbt=True, positioned_origin=(100, 64, -30))
        )
        write_region_mca(circuit, d / "r.0.0.mca", origin=(0, 64, 0))
        yield "mca", extract_region_mca(d, ((0, 64, 0), (31, 90, 31)))


def _rider_names(circuit: Dict[str, Any]) -> List[Tuple[str, List[str]]]:
    ents = circuit["entities"]
    by_id = {e.get("id", i + 1): e for i, e in enumerate(ents)}
    for ent_id, e in by_id.items():
        if "vehicle" in e:
            vehicle = by_id[e["vehicle"]]
            assert ent_id in (vehicle["passenger"], vehicle.get("passenger2")), f"{e} is not riding {vehicle}"
    return sorted(
        (e["mob"], [by_id[e[k]]["mob"] for k in ("passenger", "passenger2") if k in e]) for e in ents if "passenger" in e
    )


class _RecordingEngine:
    """Engine stand-in that records the JSON-RPC calls made by the real client methods."""

    def __init__(self) -> None:
        self.calls: List[Tuple[str, Dict[str, Any]]] = []

    def call(self, method: str, params: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        self.calls.append((method, dict(params or {})))
        return {"ok": True, "timeline_id": 7}

    def close(self) -> None:
        pass

    def __getattr__(self, name: str) -> Any:
        method = getattr(RedstoneEngine, name)
        return lambda *args, **kwargs: method(self, *args, **kwargs)


class Wave21PythonTests(unittest.TestCase):
    maxDiff = None

    def _assert_fields_survive(self, samples: List[Sample]) -> None:
        circuit = _circuit(samples)
        for fmt, loaded in _through_every_format(circuit):
            got = sorted(loaded.get("entities") or [], key=lambda e: e["pos"][0])
            self.assertEqual(len(got), len(samples), fmt)
            for src, ent in zip(circuit["entities"], got):
                label = f"{fmt}: {src.get('mob', src['type'])}"
                self.assertEqual((ent["type"], ent.get("mob")), (src["type"], src.get("mob")), label)
                for key, want in src.items():
                    if key in ("type", "mob", "pos", "vel"):
                        continue
                    with self.subTest(label, field=key):
                        have = ent.get(key)
                        self.assertIsNotNone(have)
                        if key == "trident_owner_pos":
                            want = [a - b for a, b in zip(want, src["pos"])]
                            have = [a - b for a, b in zip(have, ent["pos"])]
                            for a, b in zip(want, have):
                                self.assertAlmostEqual(a, b, places=3)
                        elif key == "mob_inventory":
                            pick = lambda inv: [(s["slot"], s["item"].split(":")[-1], s["count"]) for s in inv["slots"]]
                            self.assertEqual(pick(have), pick(want))
                        elif isinstance(want, float):
                            self.assertAlmostEqual(have, want, places=4)
                        else:
                            self.assertEqual(have, want)

    def test_wave21_fields_survive_every_format(self) -> None:
        self._assert_fields_survive(WAVE21_SAMPLES)

    def test_wave20_fields_survive_every_format(self) -> None:
        self._assert_fields_survive(WAVE20_SAMPLES)

    def test_java_tags_match_vanilla(self) -> None:
        def nbt(mob: str, **fields: Any) -> Dict[str, Any]:
            return _serialize_entity_nbt({"type": "mob", "mob": mob, "pos": [0.5, 1.0, 0.5], **fields})

        horse = nbt("horse", tamed=True, saddled=True, horse_variant=3 | 2 << 8, horse_armor="iron_horse_armor", horse_jump_strength=0.7)
        self.assertEqual(horse["id"].value, "minecraft:horse")
        self.assertEqual((horse["Tame"].value, horse["Variant"].value), (1, 515))
        self.assertEqual(horse["SaddleItem"].value["id"].value if hasattr(horse["SaddleItem"], "value") else horse["SaddleItem"]["id"].value, "minecraft:saddle")
        armor = horse["body_armor_item"]
        armor = getattr(armor, "value", armor)
        self.assertEqual(armor["id"].value, "minecraft:iron_horse_armor")
        self.assertIn("attributes", horse)
        donkey = nbt("donkey", has_chest=True, mob_inventory=DONKEY_CHEST)
        self.assertEqual(donkey["ChestedHorse"].value, 1)
        self.assertIn("Items", donkey)
        self.assertLess(nbt("camel", camel_sitting=True)["LastPoseTick"].value, 0)
        self.assertNotIn("LastPoseTick", nbt("camel"))
        self.assertEqual(nbt("tadpole", tadpole_age=12000)["Age"].value, 12000)
        self.assertEqual(nbt("wandering_trader", trader_despawn_ticks=47000)["DespawnDelay"].value, 47000)
        self.assertEqual(nbt("vindicator", vindicator_johnny=True)["Johnny"].value, 1)

    def test_riders_stay_linked(self) -> None:
        circuit = _circuit(
            [
                ("mob", "camel", {"saddled": True, "passenger": 2, "passenger2": 3}),
                ("mob", "villager", {"vehicle": 1}),
                ("mob", "husk", {"vehicle": 1}),
                ("mob", "cow", {}),
                ("mob", "horse", {"passenger": 6}),
                ("mob", "skeleton", {"vehicle": 5}),
            ]
        )
        want = [("camel", ["villager", "husk"]), ("horse", ["skeleton"])]
        for fmt, loaded in _through_every_format(circuit):
            with self.subTest(fmt):
                self.assertEqual(len(loaded["entities"]), 6)
                self.assertEqual(_rider_names(loaded), want)
        self.assertEqual(_rider_names(tile_circuit(circuit, 2, (0, 0, 5))), sorted(want * 2))
        bare = {**circuit, "entities": [{"type": "mob", "mob": "pig", "pos": [10.5, 4.0, 20.5], "id": 2}]}
        self.assertEqual(_rider_names(compose_circuits(bare, circuit, offset=(0, 0, 3))), want)

        empty = {**circuit, "entities": []}
        flags = {"include_entities": True, "remove_entities": True}
        added = apply_mcfunction_patch(empty, self._patch_text(diff_mcfunction_patch(empty, circuit, **flags)))
        self.assertEqual(_rider_names(added), want)
        removed = apply_mcfunction_patch(circuit, self._patch_text(diff_mcfunction_patch(circuit, empty, **flags)))
        self.assertFalse(removed.get("entities"))

    @staticmethod
    def _patch_text(patch: Any) -> str:
        return patch if isinstance(patch, str) else patch["patch"]

    def test_item_stack_sizes(self) -> None:
        sizes = {
            1: (
                "tadpole_bucket", "axolotl_bucket", "cod_bucket", "pufferfish_bucket", "water_bucket", "milk_bucket",
                "saddle", "iron_horse_armor", "leather_horse_armor", "fishing_rod", "enchanted_book", "potion",
                "diamond_axe", "oak_chest_boat", "red_shulker_box", "music_disc_cat",
            ),
            16: ("bucket", "ender_pearl", "oak_sign", "oak_hanging_sign", "white_banner", "written_book", "egg"),
            64: ("bowl", "waxed_copper_block", "horse_spawn_egg", "name_tag", "anvil", "bell", "turtle_egg", "slime_ball"),
        }
        for size, items in sizes.items():
            for item in items:
                self.assertEqual(_max_stack_for_item(item), size, item)
                self.assertEqual(_max_stack_for_item(f"minecraft:{item}"), size, item)

    def test_rpc_wire_format(self) -> None:
        eng = _RecordingEngine()
        sword = {"item": "iron_sword", "durability": 100, "enchants": {"sharpness": 3}, "repair_cost": 1}
        with RedstoneEngine.open_timeline(eng, {"name": "wire", "blocks": []}) as tl:  # type: ignore[arg-type]
            eng.calls.clear()
            tl.mount_action(4, "dash", power=0.5, yaw_deg=-90)
            tl.mount_action(4, "equip_armor", armor="iron_horse_armor")
            tl.mount_action(4, "mount", passenger_id=9)
            tl.cast_fishing_rod((1, 2, 3))
            tl.cast_fishing_rod((1, 2, 3), vel=(0, 0.2, 0), lure=3, luck_of_the_sea=2)
            tl.use_anvil((1, 1, 1), sword, "iron_ingot", rename="Bob", creative=False)
            tl.use_grindstone((2, 1, 1), "iron_sword")
            tl.name_mob(5, "Johnny")
            tl.set_environment(raid_active=True)
            tl.set_environment(biome="desert")
            tl.bucket_mob(action="release", pos=(1, 1, 1), mob_type="tadpole")
        tid = {"timeline_id": 7}
        wire_sword = {"item": "iron_sword", "durability": 100, "enchants": [{"id": "sharpness", "level": 3}], "repair_cost": 1}
        self.assertEqual(
            eng.calls[:-1],
            [
                ("timeline_mount_action", {**tid, "entity_id": 4, "action": "dash", "power": 0.5, "yaw_deg": -90.0}),
                ("timeline_mount_action", {**tid, "entity_id": 4, "action": "equip_armor", "armor": "iron_horse_armor"}),
                ("timeline_mount_action", {**tid, "entity_id": 4, "action": "mount", "passenger_id": 9}),
                ("timeline_cast_fishing_rod", {**tid, "pos": [1.0, 2.0, 3.0]}),
                (
                    "timeline_cast_fishing_rod",
                    {**tid, "pos": [1.0, 2.0, 3.0], "vel": [0.0, 0.2, 0.0], "lure": 3, "luck_of_the_sea": 2},
                ),
                (
                    "timeline_use_anvil",
                    {
                        **tid,
                        "pos": [1, 1, 1],
                        "left": wire_sword,
                        "right": {"item": "iron_ingot"},
                        "rename": "Bob",
                        "creative": False,
                    },
                ),
                ("timeline_use_grindstone", {**tid, "pos": [2, 1, 1], "left": {"item": "iron_sword"}}),
                ("timeline_name_mob", {**tid, "entity_id": 5, "name": "Johnny"}),
                ("timeline_set_environment", {**tid, "raid_active": True}),
                ("timeline_set_environment", {**tid, "biome": "desert"}),
                ("timeline_bucket_mob", {**tid, "action": "release", "pos": [1.0, 1.0, 1.0], "mob_type": "tadpole"}),
            ],
        )
        self.assertEqual(eng.calls[-1][0], "timeline_close")
        with self.assertRaises(ValueError):
            RedstoneEngine.timeline_use_anvil(eng, 7, (1, 1, 1), {"count": 2})  # type: ignore[arg-type]

    def test_builder_helpers(self) -> None:
        ents = (
            CircuitBuilder("helpers")
            .horse((0.5, 1, 0.5), tamed=True, color="brown", markings="white_field", armor="gold", jump_strength=2, health=40)
            .donkey((1.5, 1, 0.5), items=[("redstone", 5)])
            .camel((2.5, 1, 0.5), sitting=True)
            .tadpole((3.5, 1, 0.5), age=23999)
            .wandering_trader((4.5, 1, 0.5), despawn_ticks=100)
            .vindicator((5.5, 1, 0.5), johnny=True)
            .frog((6.5, 1, 0.5), variant="warm")
            .fishing_bobber((7.5, 1, 0.5), lure=3, luck_of_the_sea=9)
            .trident((8.5, 1, 0.5), channeling=True)
            .to_dict()["entities"]
        )
        horse, donkey, camel, tadpole, trader, johnny, frog, bobber, trident = ents
        self.assertEqual(horse["horse_variant"], 3 | 2 << 8)
        self.assertEqual(horse["horse_armor"], "golden_horse_armor")
        self.assertEqual((horse["tamed"], horse["horse_jump_strength"], horse["max_health"]), (True, 1.0, 30.0))
        self.assertTrue(donkey["has_chest"])
        self.assertEqual(donkey["mob_inventory"]["slots"][0]["count"], 5)
        self.assertTrue(camel["camel_sitting"])
        self.assertEqual(tadpole["tadpole_age"], 23999)
        self.assertEqual(trader["trader_despawn_ticks"], 100)
        self.assertEqual((johnny["custom_name"], johnny["vindicator_johnny"]), ("Johnny", True))
        self.assertEqual(frog["frog_variant"], 2)
        self.assertEqual((bobber["fishing_lure"], bobber["fishing_luck"]), (3, 3))
        self.assertTrue(trident["trident_channeling"])
        for bad in ({"color": "purple"}, {"armor": "netherite"}):
            with self.assertRaises(ValueError):
                CircuitBuilder("bad").horse((0, 1, 0), **bad)

        c = CircuitBuilder("turn").floor(0, 0, 4, 4).add_entity("trident", (1.5, 1, 0.5), trident_owner_pos=[3.5, 1.0, 0.5])
        turned = rotate_circuit(c.to_dict(), 90)["entities"][0]
        gap = [a - b for a, b in zip(turned["trident_owner_pos"], turned["pos"])]
        self.assertEqual([round(v, 6) for v in gap], [0.0, 0.0, 2.0])

    def test_mcp_catalog_tools_and_docs(self) -> None:
        catalog = {e["name"]: e for e in API_CATALOG}
        tools = {t["name"]: t for t in LEGACY_TOOLS}
        eng = _RecordingEngine()
        with RedstoneMcpServer(mode="full", engine=eng) as srv:  # type: ignore[arg-type]
            srv.circuits["c"] = {"name": "c", "blocks": []}
            for rpc in NEW_RPCS:
                short = rpc.replace("timeline_", "", 1)
                self.assertIn(f"timeline.{short}", catalog)
                self.assertTrue(callable(getattr(srv._rs_api.timeline, short)))
                self.assertIn("annotations", tools[f"rs_{rpc}"])
            eng.calls.clear()
            srv.call_tool("rs_timeline_name_mob", {"timeline_id": 3, "entity_id": 1, "name": "Toast"})
            self.assertEqual(eng.calls, [("timeline_name_mob", {"timeline_id": 3, "entity_id": 1, "name": "Toast"})])
            eng.calls.clear()
            srv.call_tool("rs_timeline_use_anvil", {"circuit_id": "c", "gt": 5, "pos": [1, 1, 1], "left": "bow", "rename": "B"})
            self.assertEqual(
                [m for m, _ in eng.calls], ["timeline_open", "timeline_seek", "timeline_use_anvil", "timeline_close"]
            )
            with self.assertRaises(ValueError):
                srv.call_tool("rs_timeline_cast_fishing_rod", {"pos": [1, 1, 1]})
            eng.calls.clear()
            srv._rs_api.timeline.set_environment(3, raid_active=True)
            self.assertEqual(eng.calls, [("timeline_set_environment", {"timeline_id": 3, "raid_active": True})])
        self.assertIn("raid_active", catalog["timeline.set_environment"]["params"])

        doc = ENTITIES_MECHANICS_DOC
        listed = [m["mob"] for key, mobs in doc.items() if key.endswith("_mobs") or key == "mobs_36" for m in mobs]
        self.assertEqual(len(listed), len(set(listed)))
        self.assertEqual(set(listed), set(_KNOWN_MOB_IDS))
        self.assertEqual(doc["total_mob_count"], 74)
        self.assertEqual(len(set(listed) - {"ender_dragon"}), 74)
        self.assertEqual({m["mob"] for m in doc["wave21_mobs"]}, set(NEW_MOBS))

    def test_cli_arguments(self) -> None:
        parser = build_parser()
        a = parser.parse_args(["anvil", "diamond_sword", "enchanted_book+sharpness:5", "--rename", "Edge", "--creative"])
        self.assertEqual((a.cmd, a.rename, a.creative), ("anvil", "Edge", True))
        self.assertEqual(_parse_item_arg(a.left), "diamond_sword")
        self.assertEqual(
            _parse_item_arg(a.right), {"item": "enchanted_book", "enchants": [{"id": "sharpness", "level": 5}]}
        )
        self.assertEqual(_parse_item_arg('{"item": "bow", "durability": 9}'), {"item": "bow", "durability": 9})
        with self.assertRaises(ValueError):
            _parse_item_arg("bow+power")
        m = parser.parse_args(["mount", "lab", "3", "dash", "--power", "0.5", "--yaw", "-90"])
        self.assertEqual((m.entity_id, m.action, m.power, m.yaw), (3, "dash", 0.5, -90.0))
        self.assertEqual(parser.parse_args(["fish", "rig", "3.5,3,3.5", "--lure", "3"]).lure, 3)
        self.assertEqual(parser.parse_args(["name-mob", "lab", "2", "Johnny"]).name, "Johnny")
        self.assertEqual(parser.parse_args(["grindstone", "bow"]).right, None)

    def test_rendering(self) -> None:
        circuit = _circuit(WAVE21_SAMPLES)
        for i, block in enumerate(("anvil", "chipped_anvil", "damaged_anvil", "grindstone", "bell")):
            circuit["blocks"].append({"pos": [10 + 2 * i, 3, 23], "type": block})
            self.assertNotEqual(_svg_block_colors({"type": block}), _svg_block_colors({"type": "unknown"}), block)
        report = render_html_report(circuit)
        for text in (*(f"mob:{m}" for m in NEW_MOBS), "horse_armor=iron_horse_armor", "chest_slots=2/15", "fishing_lure=3"):
            self.assertIn(text, report)
        wiring = render_wiring_schematic_svg(circuit)
        for abbr in ("ANV", "GRN", "BEL"):
            self.assertIn(f">{abbr}<", wiring)
        self.assertIn('"grindstone"', render_html_viewer({"blocks": []}))


def _enchants(raw: List[Dict[str, Any]]) -> Dict[str, int]:
    return {e["id"].split(":")[-1]: e["level"] for e in raw}


def _short(item: Optional[str]) -> Optional[str]:
    return item.split(":")[-1] if item else item


class Wave21EngineTests(unittest.TestCase):
    """End-to-end tests of the Wave 21 engine RPCs, mob behaviour and templates."""

    engine: RedstoneEngine

    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    def _open(self, circuit: Any, **kwargs: Any) -> Any:
        return self.engine.open_timeline(circuit, version="java_1_21_4", **kwargs)

    @staticmethod
    def _ent(state: Dict[str, Any], mob_or_id: Any) -> Dict[str, Any]:
        for e in state["entities"]:
            if e.get("mob") == mob_or_id or e["id"] == mob_or_id:
                return e
        raise AssertionError(f"{mob_or_id} not in {[(e['id'], e.get('mob') or e['type']) for e in state['entities']]}")

    def _assert_refused(self, call: Any, *args: Any, **kwargs: Any) -> None:
        try:
            res = call(*args, **kwargs)
        except RedstoneEngineError as exc:
            self.assertNotIn("unknown method", str(exc))
            return
        self.assertFalse(res["ok"], res)

    @staticmethod
    def _field(size: int = 12) -> CircuitBuilder:
        return CircuitBuilder("field").floor(0, 0, size, size)

    @staticmethod
    def _pool(half: int, depth: int) -> CircuitBuilder:
        """Square water pool centred on x = z = 0 with its surface at y = depth and a one-block rim."""
        r = half + 1
        b = CircuitBuilder("pool").fill_box((-r, 0, -r), (r, depth, r), "stone")
        return b.fill_box((-half, 1, -half), (half, depth, half), "water")

    # --- state and circuit JSON ---

    def test_circuit_entities_keep_their_fields(self) -> None:
        circuit = _circuit([s for s in WAVE21_SAMPLES if s[0] == "mob"], at=(0, 0, 0))
        with self._open(circuit) as tl:
            got = sorted(tl.state()["entities"], key=lambda e: e["id"])
        self.assertEqual(len(got), len(circuit["entities"]))
        for src, ent in zip(circuit["entities"], got):
            for key, want in src.items():
                if key in ("type", "pos", "vel"):
                    continue
                with self.subTest(src["mob"], field=key):
                    if key == "mob_inventory":
                        slots = {s["slot"]: (_short(s["item"]), s["count"]) for s in ent[key]["slots"] if s.get("count")}
                        self.assertEqual(slots, {2: ("redstone", 12), 14: ("hopper", 3)})
                    elif isinstance(want, float):
                        self.assertAlmostEqual(ent[key], want, places=4)
                    else:
                        self.assertEqual(ent.get(key), want)

    def test_default_mob_stats(self) -> None:
        b = self._field()
        for i, mob in enumerate(NEW_MOBS):
            b.mob(mob, (1.5 + 2 * i, 1.0, 5.5))
        with self._open(b) as tl:
            state = tl.state()
        for mob, hp in {"horse": 22, "donkey": 22, "camel": 32, "tadpole": 6, "wandering_trader": 20}.items():
            self.assertEqual((self._ent(state, mob)["health"], self._ent(state, mob)["max_health"]), (hp, hp), mob)

    # --- mounts ---

    def test_horse_tame_saddle_armor_and_jump(self) -> None:
        with self._open(self._field().horse((6.5, 1, 6.5), jump_strength=0.7)) as tl:
            horse = self._ent(tl.step(5), "horse")["id"]
            self._assert_refused(tl.mount_action, horse, "saddle")
            self.assertTrue(tl.mount_action(horse, "tame")["tamed"])
            self.assertTrue(tl.mount_action(horse, "saddle")["saddled"])
            armored = tl.mount_action(horse, "equip_armor", armor="diamond_horse_armor")
            self.assertEqual(_short(armored["horse_armor"]), "diamond_horse_armor")
            self._assert_refused(tl.mount_action, horse, "equip_chest")
            self._assert_refused(tl.mount_action, horse, "dash")
            jump = tl.mount_action(horse, "jump")
            self.assertEqual((jump["ok"], jump["action"], jump["mob_type"]), (True, "jump", "horse"))
            self.assertAlmostEqual(jump["jumped_vy"], 0.7, places=3)
            top = max(self._ent(tl.step(1), horse)["pos"][1] for _ in range(15))
            self.assertGreater(top - 1.0, 2.0)

    def test_donkey_chest(self) -> None:
        with self._open(self._field().donkey((6.5, 1, 6.5))) as tl:
            donkey = self._ent(tl.step(5), "donkey")["id"]
            self._assert_refused(tl.mount_action, donkey, "equip_chest")
            tl.mount_action(donkey, "tame")
            res = tl.mount_action(donkey, "equip_chest")
            self.assertEqual((res["has_chest"], res["chest_slots"]), (True, 15))
            self._assert_refused(tl.mount_action, donkey, "equip_armor", armor="iron_horse_armor")
            tl.mount_action(donkey, "saddle")
            self.assertAlmostEqual(tl.mount_action(donkey, "jump")["jumped_vy"], 0.5, places=3)

    def test_camel_dash_sit_and_two_riders(self) -> None:
        b = CircuitBuilder("run").floor(0, 0, 40, 6)
        b.camel((4.5, 1, 3.5), tamed=True, saddled=True).villager((2.5, 1, 1.5)).mob("husk", (2.5, 1, 5.5))
        b.mob("pig", (1.5, 1, 1.5))
        b.set_environment(time_of_day=18000)
        with self._open(b) as tl:
            state = tl.step(2)
            camel, villager, husk, pig = (self._ent(state, m)["id"] for m in ("camel", "villager", "husk", "pig"))
            self.assertEqual(tl.mount_action(camel, "mount", passenger_id=villager)["passenger"], villager)
            self.assertEqual(tl.mount_action(camel, "mount", passenger_id=husk)["passenger2"], husk)
            self._assert_refused(tl.mount_action, camel, "mount", passenger_id=pig)

            dash = tl.mount_action(camel, "dash", power=1.0, yaw_deg=-90)
            self.assertTrue(dash["ok"])
            self.assertEqual(dash["dash_cooldown"], 55)
            vel = self._ent(dash["state"], camel)["vel"]
            self.assertAlmostEqual(vel[0], 22.2222 * 0.09, delta=0.02)
            self.assertAlmostEqual(vel[1], 1.4285 * 0.42, delta=0.02)
            self.assertAlmostEqual(vel[2], 0.0, delta=0.02)
            self._assert_refused(tl.mount_action, camel, "dash")
            state = tl.step(10)
            moved = self._ent(state, camel)
            self.assertGreater(moved["pos"][0], 7.0)
            self.assertEqual(moved["camel_dash_cooldown"], 45)
            for rider in (villager, husk):
                self.assertLess(abs(self._ent(state, rider)["pos"][0] - moved["pos"][0]), 1.0)

            state = tl.step(50)
            self.assertNotIn("camel_dash_cooldown", self._ent(state, camel))
            freed = tl.mount_action(camel, "dismount", passenger_id=villager)
            self.assertNotIn(villager, (freed["passenger"], freed["passenger2"]))
            self.assertIn(husk, (freed["passenger"], freed["passenger2"]))
            self.assertTrue(tl.mount_action(camel, "toggle_sit")["camel_sitting"])
            self._assert_refused(tl.mount_action, camel, "dash")
            self._assert_refused(tl.mount_action, camel, "toggle_sit")
            tl.step(40)  # sitting down takes 40 GT
            self.assertFalse(tl.mount_action(camel, "toggle_sit")["camel_sitting"])

    def test_riders_load_from_circuit(self) -> None:
        circuit = self._field().horse((6.5, 1, 6.5), tamed=True, saddled=True, passenger=2).villager((6.5, 2.2, 6.5)).to_dict()
        with self._open(circuit) as tl:
            state = tl.step(5)
            horse, villager = self._ent(state, "horse"), self._ent(state, "villager")
            self.assertEqual(horse["passenger"], villager["id"])
            self.assertGreater(villager["pos"][1], horse["pos"][1] + 0.3)

    def test_mount_food_heals(self) -> None:
        b = self._field().horse((3.5, 1, 3.5), tamed=True).camel((8.5, 1, 8.5))
        ents = b.to_dict()
        ents["entities"][0]["health"] = 15.0
        ents["entities"][1]["health"] = 20.0
        with self._open(ents) as tl:
            state = tl.state()
            horse, camel = self._ent(state, "horse")["id"], self._ent(state, "camel")["id"]
            self.assertEqual(self._ent(tl.feed_mob(horse, "wheat")["state"], horse)["health"], 17)
            self.assertEqual(self._ent(tl.feed_mob(camel, "cactus")["state"], camel)["health"], 22)

    # --- tadpole and wandering trader ---

    def test_tadpole_growth_follows_biome(self) -> None:
        for biome, variant in (("plains", 0), ("snowy_plains", 1), ("desert", 2)):
            with self.subTest(biome), self._open(self._pool(3, 3).tadpole((0.5, 2.0, 0.5), age=23995)) as tl:
                tl.set_environment(biome=biome)
                state = tl.step(10)
                self.assertFalse([e for e in state["entities"] if e.get("mob") == "tadpole"])
                self.assertEqual(self._ent(state, "frog")["frog_variant"], variant)

    def test_tadpole_bucket_and_slime_ball(self) -> None:
        with self._open(self._pool(3, 3).tadpole((0.5, 2.0, 0.5))) as tl:
            tadpole = self._ent(tl.state(), "tadpole")["id"]
            fed = self._ent(tl.feed_mob(tadpole, "slime_ball")["state"], tadpole)
            # Feeding skips 10% of the remaining growth time, counted in whole seconds.
            self.assertEqual(fed["tadpole_age"], 2400)
            scooped = tl.bucket_mob(action="scoop", entity_id=tadpole)
            self.assertEqual(_short(scooped["bucket_item"]), "tadpole_bucket")
            self.assertFalse([e for e in scooped["state"]["entities"] if e.get("mob") == "tadpole"])
            released = tl.bucket_mob(action="release", pos=(0.5, 2.0, 0.5), mob_type="tadpole")
            self.assertEqual(self._ent(released["state"], released["entity_id"])["mob"], "tadpole")

    def test_wandering_trader_potions_despawn_and_drops(self) -> None:
        b = self._field().wandering_trader((6.5, 1, 6.5), despawn_ticks=48000).set_environment(time_of_day=18000)
        with self._open(b) as tl:
            drinking = [self._ent(tl.step(1), "wandering_trader").get("drinking_item") for _ in range(20)]
            self.assertIn("potion", drinking)
            trader = self._ent(tl.step(40), "wandering_trader")
            self.assertGreater(trader["invisibility_ticks"], 3500)
            self.assertLessEqual(trader["invisibility_ticks"], 3600)
            self.assertEqual(trader["trader_despawn_ticks"], 48000 - 60)
            tl.set_environment(time_of_day=6000)
            self.assertNotIn("invisibility_ticks", self._ent(tl.step(60), "wandering_trader"))
            tl.damage_mob(trader["id"], amount=100)
            state = tl.step(30)
            self.assertFalse([e for e in state["entities"] if e.get("mob") == "wandering_trader" and e["alive"]])
            self.assertFalse([e for e in state["entities"] if e["type"] == "item"])
        with self._open(self._field().wandering_trader((6.5, 1, 6.5), despawn_ticks=20)) as tl:
            self.assertFalse(tl.step(25)["entities"])

    # --- fishing ---

    def _bite(self, tl: Any, bobber: int, limit: int = 1500) -> int:
        for gt in range(1, limit + 1):
            if self._ent(tl.step(1), bobber).get("fishing_bite_ticks"):
                return gt
        self.fail(f"no bite within {limit} GT")

    def test_fishing_in_open_water(self) -> None:
        with self._open(self._pool(4, 4), world_seed=21) as tl:
            cast = tl.cast_fishing_rod((0.5, 6.0, 0.5), lure=3, luck_of_the_sea=3)
            self.assertEqual((cast["ok"], cast["lure"], cast["luck_of_the_sea"]), (True, 3, 3))
            bobber = self._ent(cast["state"], cast["entity_id"])
            self.assertEqual((bobber["type"], bobber["fishing_lure"], bobber["fishing_luck"]), ("fishing_bobber", 3, 3))
            self._bite(tl, cast["entity_id"])
            reel = tl.reel_fishing_bobber(cast["entity_id"])
            self.assertTrue(reel["biting"])
            self.assertTrue(reel["in_open_water"])
            self.assertIn(reel["caught_category"], ("fish", "junk", "treasure"))
            self.assertTrue(reel["caught_item"])
            self.assertEqual(reel["durability_cost"], 1)
            self.assertIn(reel["xp_awarded"], range(1, 7))
            self.assertFalse([e for e in reel["state"]["entities"] if e["id"] == cast["entity_id"]])

    def test_fishing_in_a_small_pool_never_gives_treasure(self) -> None:
        for seed in range(4):
            with self._open(self._pool(1, 2), world_seed=seed) as tl:
                bobber = tl.cast_fishing_rod((0.5, 4.0, 0.5), lure=3, luck_of_the_sea=3)["entity_id"]
                self._bite(tl, bobber)
                reel = tl.reel_fishing_bobber(bobber)
                self.assertFalse(reel["in_open_water"])
                self.assertIn(reel["caught_category"], ("fish", "junk"))

    def test_reeling_without_a_bite(self) -> None:
        with self._open(self._pool(4, 4)) as tl:
            bobber = tl.cast_fishing_rod((0.5, 6.0, 0.5))["entity_id"]
            tl.step(40)
            reel = tl.reel_fishing_bobber(bobber)
            self.assertFalse(reel["biting"])
            self.assertEqual((reel["caught_category"], reel["caught_item"]), (None, None))
            self.assertEqual((reel["xp_awarded"], reel["durability_cost"]), (0, 0))
        with self._open(self._field()) as tl:
            bobber = tl.cast_fishing_rod((6.5, 2.0, 6.5))["entity_id"]
            tl.step(40)
            self.assertEqual(tl.reel_fishing_bobber(bobber)["durability_cost"], 2)

    # --- anvil and grindstone ---

    @staticmethod
    def _bench(block: str) -> CircuitBuilder:
        return CircuitBuilder("bench").floor(0, 0, 2, 2).block(1, 1, 1, block, props={"facing": "north"})

    def _anvil(self, left: Any, right: Any = None, **kwargs: Any) -> Dict[str, Any]:
        with self._open(self._bench("anvil")) as tl:
            return tl.use_anvil((1, 1, 1), left, right, **kwargs)

    def test_anvil_enchant_repair_and_combine(self) -> None:
        book = {"item": "enchanted_book", "enchants": {"sharpness": 5}}
        res = self._anvil("diamond_sword", book)
        self.assertEqual((_short(res["result_item"]), res["xp_level_cost"], res["new_repair_cost"]), ("diamond_sword", 5, 1))
        self.assertEqual(_enchants(res["result_enchants"]), {"sharpness": 5})
        self.assertFalse(res["too_expensive"])

        worn = {"item": "diamond_pickaxe", "durability": 1, "max_durability": 1561}
        res = self._anvil(worn, {"item": "diamond", "count": 64})
        self.assertEqual((res["result_durability"], res["materials_used"], res["xp_level_cost"]), (1561, 4, 4))

        sword = {"item": "iron_sword", "durability": 100, "max_durability": 250}
        res = self._anvil({**sword, "enchants": {"sharpness": 3}}, {**sword, "enchants": {"sharpness": 3}})
        self.assertEqual(res["result_durability"], 100 + 100 + 30)
        self.assertEqual(_enchants(res["result_enchants"]), {"sharpness": 4})
        self.assertEqual(res["xp_level_cost"], 2 + 4)

        self.assertIsNone(self._anvil("diamond_sword", "dirt")["result_item"])

    def test_anvil_limit_rename_and_creative(self) -> None:
        book = {"item": "enchanted_book", "enchants": {"sharpness": 5}}
        worked = {"item": "diamond_sword", "repair_cost": 63}
        res = self._anvil(worked, book)
        self.assertTrue(res["too_expensive"])
        self.assertIsNone(res["result_item"])
        self.assertEqual(res["xp_level_cost"], 68)
        res = self._anvil(worked, book, creative=True)
        self.assertEqual(_enchants(res["result_enchants"]), {"sharpness": 5})
        self.assertFalse(res["anvil_chipped"])
        res = self._anvil(worked, rename="Old Friend")
        self.assertEqual((res["result_name"], res["xp_level_cost"], res["new_repair_cost"]), ("Old Friend", 39, 63))

    def test_anvil_wears_out(self) -> None:
        stages = ["anvil", "chipped_anvil", "damaged_anvil", "air"]
        with self._open(self._bench("anvil"), world_seed=5) as tl:
            stage, uses = 0, 0
            while stage < 3:
                uses += 1
                self.assertLess(uses, 400, "a 12% chance per use should have broken the anvil")
                res = tl.use_anvil((1, 1, 1), "stick", rename=f"Stick {uses}")
                self.assertTrue(res["ok"])
                stage += bool(res["anvil_chipped"])
                self.assertEqual(_short(res["anvil_block_after"] or "air"), stages[stage])
                tl.step(1)
            self.assertGreater(uses, 3)
            self._assert_refused(tl.use_anvil, (1, 1, 1), "stick", rename="Gone")

    def test_grindstone(self) -> None:
        with self._open(self._bench("grindstone")) as tl:
            sword = {"item": "iron_sword", "durability": 100, "max_durability": 250}
            res = tl.use_grindstone((1, 1, 1), {**sword, "enchants": {"sharpness": 3, "vanishing_curse": 1}, "repair_cost": 7})
            self.assertEqual(_short(res["result_item"]), "iron_sword")
            self.assertEqual(_enchants(res["stripped_enchants"]), {"sharpness": 3})
            self.assertEqual(_enchants(res["preserved_curses"]), {"vanishing_curse": 1})
            self.assertEqual(res["new_repair_cost"], 1)
            # Sharpness III needs at least 23 enchanting power: ceil(23 / 2) + 0..11 XP.
            self.assertIn(res["xp_dropped"], range(12, 24))
            res = tl.use_grindstone((1, 1, 1), sword, sword)
            self.assertEqual((res["result_durability"], res["new_repair_cost"], res["xp_dropped"]), (212, 0, 0))
            self._assert_refused(tl.use_grindstone, (1, 0, 1), sword)

    # --- names, raids and bells ---

    def test_name_tags(self) -> None:
        b = self._field().vindicator((2.5, 1, 2.5)).rabbit((9.5, 1, 2.5))
        b.mob("sheep", (9.5, 1, 9.5)).mob("cow", (2.5, 1, 9.5))
        with self._open(b) as tl:
            ids = {e["mob"]: e["id"] for e in tl.state()["entities"]}
            for mob, name, egg in (
                ("vindicator", "johnny", None),
                ("vindicator", "Johnny", "johnny"),
                ("sheep", "jeb_", "jeb_"),
                ("rabbit", "Toast", "toast"),
                ("cow", "Dinnerbone", "dinnerbone"),
                ("cow", "Grumm", "dinnerbone"),
                ("cow", "Bessie", None),
            ):
                with self.subTest(mob=mob, name=name):
                    res = tl.name_mob(ids[mob], name)
                    self.assertEqual((res["custom_name"], res["easter_egg"], res["persistent"]), (name, egg, True))
                    self.assertEqual(self._ent(res["state"], ids[mob])["custom_name"], name)
            self.assertTrue(self._ent(tl.state(), ids["vindicator"])["vindicator_johnny"])

    def test_johnny_attacks_everything_but_illagers(self) -> None:
        for johnny in (True, False):
            b = CircuitBuilder("pen").fill_box((0, 0, 0), (6, 4, 6), "stone").fill_box((1, 1, 1), (5, 3, 5), "air")
            b.vindicator((2.5, 1, 3.5), johnny=johnny).mob("cow", (4.5, 1, 3.5)).pillager((1.5, 1, 1.5))
            with self.subTest(johnny=johnny), self._open(b) as tl:
                state = tl.step(200)
                cows = [e for e in state["entities"] if e.get("mob") == "cow" and e["alive"]]
                unhurt = bool(cows) and cows[0]["health"] == 10
                self.assertEqual(unhurt, not johnny)
                self.assertEqual(self._ent(state, "pillager")["health"], 24)

    def test_vindicators_break_doors_only_in_raids(self) -> None:
        def corridor() -> CircuitBuilder:
            b = CircuitBuilder("corridor").fill_box((0, 0, 0), (8, 3, 2), "stone").fill_box((1, 1, 1), (7, 2, 1), "air")
            b.door(4, 1, 1, facing="east", half="lower").door(4, 2, 1, facing="east", half="upper")
            return b.vindicator((2.5, 1, 1.5)).villager((6.5, 1, 1.5))

        def has_door(state: Dict[str, Any]) -> bool:
            return any(x["pos"] == [4, 1, 1] and "door" in str(x.get("type")) for x in state["blocks"])

        for raid, difficulty, breaks in ((False, "normal", False), (True, "easy", False), (True, "normal", True)):
            with self.subTest(raid=raid, difficulty=difficulty), self._open(corridor()) as tl:
                env = tl.set_environment(raid_active=raid, difficulty=difficulty)
                self.assertEqual((env["raid_active"], env["state"]["raid_active"]), (raid, raid))
                self.assertTrue(has_door(tl.step(200)))
                self.assertEqual(has_door(tl.step(150)), not breaks)

    def test_bell_reveals_raiders_after_45_ticks(self) -> None:
        def rig(*xs: float) -> CircuitBuilder:
            b = CircuitBuilder("bell").floor(0, 0, 60, 2).block(1, 1, 1, "bell", props={"attachment": "floor", "facing": "north"})
            for x in xs:
                b.pillager((x, 1, 1.5), no_ai=True)
            return b

        with self._open(rig(20.5, 42.5, 58.5)) as tl:
            near, far, out = (e["id"] for e in sorted(tl.state()["entities"], key=lambda e: e["pos"][0]))
            ring = tl.ring_bell((1, 1, 1))
            self.assertEqual((ring["glowing_raiders"], ring["reveal_in_gt"]), (2, 45))
            self.assertEqual([x["pos"] for x in ring["state"]["active_bells"]], [[1, 1, 1]])
            state = tl.step(40)
            self.assertFalse([e for e in state["entities"] if e.get("glowing_ticks")])
            self.assertTrue(state["active_bells"][0]["resonating"])
            state = tl.step(6)
            self.assertEqual(sorted(e["id"] for e in state["entities"] if e.get("glowing_ticks")), sorted([near, far]))
            self.assertNotIn("glowing_ticks", self._ent(state, out))
        with self._open(rig(42.5)) as tl:
            ring = tl.ring_bell((1, 1, 1))
            self.assertEqual((ring["glowing_raiders"], ring["reveal_in_gt"]), (0, None))

    def test_note_block_state_and_event(self) -> None:
        b = CircuitBuilder("note").floor(0, 0, 3, 2).note_block(1, 1, 1, note=12).input_lever("A", 2, 1, 1)
        with self._open(b, actions=[{"gt": 2, "type": "set_input", "port": "A", "value": 1}]) as tl:
            self.assertIsNone(tl.state()["last_note_played"])
            note = tl.step(8)["last_note_played"]
            self.assertEqual((note["pos"], note["note"], note["is_mob_head"]), ([1, 1, 1], 12, False))

    # --- templates, MCP and CLI ---

    def test_templates(self) -> None:
        names = [t["name"] for t in self.engine.list_templates()]
        self.assertEqual(len(names), 109)
        mobs: set = set()
        blocks: set = set()
        for name in NEW_TEMPLATES:
            with self.subTest(name):
                self.assertIn(name, names)
                circuit = self.engine.get_template(name)
                issues = self.engine.drc(circuit).get("issues") or []
                self.assertFalse([i for i in issues if "floating" in json.dumps(i).lower()])
                self.assertTrue(circuit.get("outputs"))
                mobs |= {e.get("mob") for e in circuit.get("entities") or []}
                blocks |= {b.get("kind") if b["type"] == "container" else b["type"] for b in circuit["blocks"]}
                with self._open(circuit) as tl:
                    self.assertEqual(tl.step(100)["gt"], 100)
                for fmt, loaded in _through_every_format(circuit):
                    if fmt != "mca":
                        self.assertEqual(len(loaded.get("entities") or []), len(circuit.get("entities") or []), fmt)
        self.assertLessEqual(set(NEW_MOBS), mobs)
        self.assertLessEqual({"bell", "conduit", "anvil", "grindstone", "composter"}, blocks)

    def test_mcp_tools(self) -> None:
        with RedstoneMcpServer(mode="full", engine=self.engine) as srv:
            srv.circuits["w"] = self._bench("grindstone").to_dict()
            sword = {"item": "iron_sword", "enchants": [{"id": "sharpness", "level": 1}]}
            res = srv.call_tool("rs_timeline_use_grindstone", {"circuit_id": "w", "pos": [1, 1, 1], "left": sword})
            self.assertEqual(_enchants(res["stripped_enchants"]), {"sharpness": 1})
            srv.circuits["m"] = self._field().camel((6.5, 1, 6.5)).to_dict()
            res = srv.call_tool("rs_timeline_mount_action", {"circuit_id": "m", "entity_id": 1, "action": "toggle_sit"})
            self.assertTrue(res["camel_sitting"])

    def test_cli_commands(self) -> None:
        def run(*argv: str) -> Dict[str, Any]:
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                cli_main([*argv, "--json"])
            return json.loads(out.getvalue())

        self.assertEqual(run("anvil", "diamond_sword", "enchanted_book+sharpness:5")["xp_level_cost"], 5)
        self.assertEqual(_enchants(run("grindstone", "bow+power:2")["stripped_enchants"]), {"power": 2})
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "field.json"
            path.write_text(json.dumps(self._field().vindicator((6.5, 1, 6.5)).to_dict()), encoding="utf-8")
            self.assertEqual(run("name-mob", str(path), "1", "Johnny")["easter_egg"], "johnny")
            path.write_text(json.dumps(self._field().horse((6.5, 1, 6.5)).to_dict()), encoding="utf-8")
            self.assertTrue(run("mount", str(path), "1", "tame")["tamed"])
            path.write_text(json.dumps(self._pool(4, 4).to_dict()), encoding="utf-8")
            self.assertTrue(run("fish", str(path), "0.5,6,0.5", "--lure", "3")["caught_item"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
