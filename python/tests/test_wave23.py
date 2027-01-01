"""Wave 23 tests: llamas, bats, every animal's young, leads, enchanting offers and copper bulb variants."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any, Dict, Optional

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from rsforge import CircuitBuilder, RedstoneEngine
from rsforge.cli import main as cli_main
from rsforge.client import RedstoneEngineError
from rsforge.mcp_server import API_CATALOG, ENTITIES_MECHANICS_DOC, RedstoneMcpServer

ERAS = ("java_1_5", "java_1_8", "java_1_11", "java_1_13", "java_1_16", "java_1_18", "java_1_21", "java_1_21_4", "java_1_21_exp", "java_26_1", "bedrock_1_21")


def _field(size: int = 12) -> CircuitBuilder:
    return CircuitBuilder("field").floor(0, 0, size, size)


def _ent(state: Dict[str, Any], eid: int) -> Optional[Dict[str, Any]]:
    return next((e for e in state["entities"] if e["id"] == eid), None)


class Wave23Tests(unittest.TestCase):
    engine: RedstoneEngine

    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    def test_llama_builder_and_mount_actions(self) -> None:
        pen = _field().llama((4.5, 1, 5.5), tamed=True, strength=5, color="gray", carpet="minecraft:red_carpet", chest=True, items=["diamond"])
        pen.llama((8.5, 1, 5.5), strength=2, trader=True)
        with self.engine.open_timeline(pen) as tl:
            tame, wild = tl.step(1)["entities"]
            self.assertEqual((tame["mob"], tame["llama_strength"], tame["llama_variant"], tame["llama_carpet"]), ("llama", 5, 3, "red_carpet"))
            self.assertEqual(tame["mob_inventory"]["size"], 15)
            self.assertEqual(wild["mob"], "trader_llama")
            for action in ("saddle", "jump"):
                self.assertFalse(tl.mount_action(tame["id"], action)["ok"], action)
            self.assertFalse(tl.mount_action(wild["id"], "equip_chest")["ok"])
            for _ in range(5):
                tl.feed_mob(wild["id"], "hay_block")
            self.assertTrue(tl.mount_action(wild["id"], "try_tame")["tamed"])
            self.assertEqual(tl.mount_action(wild["id"], "equip_chest")["chest_slots"], 6)
            blue = tl.mount_action(wild["id"], "equip_carpet", armor="blue_carpet")
            self.assertEqual(_ent(blue["state"], wild["id"])["llama_carpet"], "blue_carpet")
        with self.assertRaises(ValueError):
            _field().llama((4.5, 1, 5.5), color="purple")

    def test_animals_breed_in_every_era(self) -> None:
        for version in ERAS:
            pen = _field().mob("cow", (5, 1, 5.5)).mob("cow", (7, 1, 5.5))
            with self.subTest(version), self.engine.open_timeline(pen, version=version) as tl:
                for mob in tl.step(2)["entities"]:
                    self.assertEqual(tl.feed_mob(mob["id"], "wheat")["action"], "in_love")
                calf = [e for e in tl.step(70)["entities"] if e.get("baby")]
                self.assertEqual([e["mob"] for e in calf], ["cow"])

    def test_leads(self) -> None:
        yard = _field(20).block(2, 1, 2, "oak_fence").mob("iron_golem", (4.5, 1, 8.5), no_ai=True)
        yard.llama((6.5, 1, 8.5), tamed=True).llama((9.5, 1, 8.5), tamed=True)
        with self.engine.open_timeline(yard) as tl:
            golem, first, second = (e["id"] for e in tl.step(1)["entities"])
            self.assertEqual(tl.leash_mob(first, holder_id=golem)["leash_holder"], golem)
            state = tl.step(4)
            self.assertEqual(_ent(state, second)["caravan_head"], first)
            self.assertTrue(tl.leash_mob(first)["ok"])
            self.assertFalse(tl.leash_mob(first)["ok"])
            self.assertEqual(tl.leash_mob(first, fence_pos=(2, 1, 2))["leash_knot"], [2, 1, 2])
            self.assertFalse(tl.leash_mob(second, fence_pos=(3, 1, 3))["ok"])
            with self.assertRaises(RedstoneEngineError):
                tl.leash_mob(second, holder_id=999)

    def test_bats_hang_until_someone_comes(self) -> None:
        cave = _field(8).block(4, 4, 4, "stone").bat((4.5, 3.1, 4.5))
        with self.engine.open_timeline(cave) as tl:
            self.assertFalse(tl.step(20)["entities"][0].get("bat_flying"))
            tl.set_environment(player_pos=[4.5, 1, 4.5])
            self.assertTrue(tl.step(2)["entities"][0]["bat_flying"])

    def test_mobs_without_ai_stay_put(self) -> None:
        rig = _field(8).zombie((3.5, 4, 3.5), no_ai=True).villager((4.3, 4, 3.5), no_ai=True)
        with self.engine.open_timeline(rig) as tl:
            state = tl.step(100)
            self.assertEqual([(e["pos"], e["health"], e["no_ai"]) for e in state["entities"]], [([3.5, 4, 3.5], 20, True), ([4.3, 4, 3.5], 20, True)])

    def test_enchanting_offers(self) -> None:
        res = self.engine.enchanting_offers("diamond_pickaxe", xp_seed=1234, bookshelves=15)
        self.assertEqual([(o["slot"], o["lapis"], o["levels_spent"]) for o in res["offers"]], [(0, 1, 1), (1, 2, 2), (2, 3, 3)])
        self.assertEqual(res["offers"][2]["level"], 30)
        self.assertTrue(res["matches_game"])
        self.assertEqual(res, self.engine.enchanting_offers("minecraft:diamond_pickaxe", xp_seed=1234))
        room = _field(7).block(3, 1, 3, "enchanting_table")
        for x in range(1, 6):
            room.block(x, 1, 1, "bookshelf")
        with self.engine.open_timeline(room) as tl:
            self.assertEqual(tl.enchanting_offers("bow", pos=(3, 1, 3))["bookshelves"], 5)
        for version in ERAS:
            with self.subTest(version):
                offers = self.engine.enchanting_offers("diamond_sword", xp_seed=7, version=version)["offers"]
                self.assertEqual(len(offers), 3)
                names = {e["id"] for o in offers for e in o["enchants"]}
                self.assertFalse(names & {"mending", "soul_speed", "swift_sneak", "wind_burst"}, "treasure never comes from a table")

    def test_copper_bulb_variants(self) -> None:
        for name in ("copper_bulb", "exposed_copper_bulb", "waxed_oxidized_copper_bulb"):
            rig = _field(6).input_lever("A", 1, 1, 2).block(2, 1, 2, name).comparator(3, 1, 2, "east").dust(4, 1, 2).output_dust("Q", 4, 1, 2)
            with self.subTest(name), self.engine.open_timeline(rig) as tl:
                seen = []
                for value in (1, 0, 1, 0):
                    tl.edit_at(tl.state()["gt"], {"type": "set_input", "port": "A", "value": value})
                    seen.append(tl.step(8)["outputs"]["Q"])
                self.assertEqual(seen, [1, 1, 0, 0])

    def test_cli(self) -> None:
        def run(*argv: str) -> str:
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                cli_main(list(argv))
            return out.getvalue()

        offers = run("enchant", "diamond_pickaxe", "--xp-seed", "1234")
        self.assertIn("3: level 30, 3 lapis", offers)
        self.assertEqual(json.loads(run("enchant", "book", "--version", "java_1_16", "--json"))["version"], "java_1_16")
        with tempfile.TemporaryDirectory() as tmp:
            path = str(Path(tmp) / "pen.json")
            pen = _field().llama((4.5, 1, 5.5), tamed=True).mob("iron_golem", (7.5, 1, 5.5), no_ai=True).to_dict()
            Path(path).write_text(json.dumps(pen), encoding="utf-8")
            self.assertIn("still on the lead", run("leash", path, "1", "--holder", "2"))
            self.assertIn("REFUSED", run("leash", path, "1", "--fence", "4,0,4"))

    def test_mcp_and_catalog(self) -> None:
        names = {api["name"] for api in API_CATALOG}
        self.assertLessEqual({"timeline.leash_mob", "world.enchanting_offers"}, names)
        self.assertEqual({m["mob"] for m in ENTITIES_MECHANICS_DOC["wave23_mobs"]}, {"llama", "trader_llama", "bat"})
        with RedstoneMcpServer(mode="full", engine=self.engine) as srv:
            res = srv.call_tool("rs_enchanting_offers", {"item": "diamond_pickaxe", "xp_seed": 1234})
            self.assertEqual(res["offers"][2]["level"], 30)
            srv.circuits["pen"] = _field().llama((4.5, 1, 5.5), tamed=True).mob("iron_golem", (7.5, 1, 5.5), no_ai=True).to_dict()
            led = srv.call_tool("rs_timeline_leash_mob", {"circuit_id": "pen", "entity_id": 1, "holder_id": 2})
            self.assertEqual(led["leash_holder"], 2)


if __name__ == "__main__":
    unittest.main()
