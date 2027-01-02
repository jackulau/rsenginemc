"""Wave 24 tests: pets and their owner, and traders that come by themselves."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any, Dict

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from rsforge import CircuitBuilder, RedstoneEngine, export_litematic, export_sponge_schem
from rsforge.client import RedstoneEngineError
from rsforge.mcp_server import API_CATALOG, RedstoneMcpServer
from rsforge.schematics import load_any_schematic, save_structure_nbt


def _lawn(size: int = 30, **environment: Any) -> CircuitBuilder:
    lawn = CircuitBuilder("lawn").floor(0, 0, size, size)
    return lawn.set_environment(**environment) if environment else lawn


def _ent(state: Dict[str, Any], eid: int) -> Dict[str, Any]:
    return next(e for e in state["entities"] if e["id"] == eid)


class Wave24Tests(unittest.TestCase):
    engine: RedstoneEngine

    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    def test_pets_follow_sit_and_wait(self) -> None:
        lawn = _lawn(player_pos=[3.5, 1, 15.5]).mob("wolf", (14.5, 1, 15.5), tamed=True, owner="a").mob("wolf", (20.5, 1, 5.5))
        with self.engine.open_timeline(lawn) as tl:
            self.assertFalse(tl.pet_action(2, "sit")["ok"], "a wild wolf does not listen")
            with self.assertRaises(RedstoneEngineError):
                tl.pet_action(1, "dance")
            self.assertLess(_ent(tl.step(200), 1)["pos"][0], 6.6)
            self.assertTrue(tl.pet_action(1, "sit")["pet_sitting"])
            tl.set_environment(player_pos=[3.5, 1, 1.5])
            self.assertGreater(_ent(tl.step(60), 1)["pos"][2], 14)
            self.assertFalse(tl.pet_action(1, "stand")["pet_sitting"])
            self.assertTrue(tl.pet_action(1, "owner_leaves")["owner_offline"])
            self.assertIn("reason", tl.pet_action(1, "stand"))
            self.assertGreater(_ent(tl.step(60), 1)["pos"][2], 14)
            self.assertFalse(tl.pet_action(1, "owner_returns")["owner_offline"])
            self.assertLess(_ent(tl.step(100), 1)["pos"][2], 6)

    def test_calling_a_trader(self) -> None:
        with self.engine.open_timeline(_lawn()) as tl:
            with self.assertRaises(RedstoneEngineError):
                tl.spawn_trader()
            came = next(r for r in (tl.spawn_trader([15, 1, 15]) for _ in range(20)) if r["ok"])
            self.assertEqual(len(came["llama_ids"]), 2)
            trader = _ent(came["state"], came["trader_id"])
            self.assertEqual((trader["mob"], trader["trader_despawn_ticks"]), ("wandering_trader", 48000))
            for llama in came["llama_ids"]:
                self.assertEqual(_ent(came["state"], llama)["leash_holder"], came["trader_id"])
            self.assertFalse(tl.spawn_trader([500, 1, 500])["ok"], "no ground there")
        with self.engine.open_timeline(_lawn(), version="java_1_13") as tl:
            self.assertFalse(tl.spawn_trader([15, 1, 15])["ok"])

    def test_trader_spawning_survives_schematics(self) -> None:
        circuit = _lawn(4, trader_spawning=True, raid_active=True, player_pos=[1.5, 1, 1.5]).to_dict()
        with tempfile.TemporaryDirectory() as tmp:
            for name, export in (("a.litematic", export_litematic), ("a.schem", export_sponge_schem), ("a.nbt", save_structure_nbt)):
                export(circuit, Path(tmp) / name)
                env = load_any_schematic(Path(tmp) / name)["environment"]
                self.assertTrue(env["trader_spawning"] and env["raid_active"], name)
        with self.engine.open_timeline(circuit) as tl:
            self.assertTrue(tl.step(1)["trader_spawning"])
            self.assertFalse(tl.set_environment(trader_spawning=False)["trader_spawning"])

    def test_mcp_and_catalog(self) -> None:
        self.assertLessEqual({"timeline.pet_action", "timeline.spawn_trader"}, {api["name"] for api in API_CATALOG})
        with RedstoneMcpServer(mode="full", engine=self.engine) as srv:
            srv.circuits["lawn"] = _lawn().mob("cat", (4.5, 1, 5.5), tamed=True, owner="a").to_dict()
            self.assertTrue(srv.call_tool("rs_timeline_pet_action", {"circuit_id": "lawn", "entity_id": 1, "action": "sit"})["pet_sitting"])
            self.assertIn("llama_ids", srv.call_tool("rs_timeline_spawn_trader", {"circuit_id": "lawn", "pos": [15, 1, 15]}))


if __name__ == "__main__":
    unittest.main()
