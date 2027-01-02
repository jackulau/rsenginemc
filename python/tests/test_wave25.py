"""Wave 25: changes to the Python SDK and the MCP catalog that the recordings do not cover."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import RedstoneEngine
from rsforge.mcp_server import API_CATALOG

FLOOR = [{"type": "solid", "pos": [x, 0, z]} for x in range(5) for z in range(5)]


class Wave25Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    def test_silent_inputs(self) -> None:
        blocks = [*FLOOR, {"type": "lever", "attached": "down", "pos": [0, 1, 0]}, {"type": "sculk_sensor", "pos": [3, 1, 0]}]
        circuit = {"name": "ear", "blocks": blocks, "inputs": [{"name": "A", "pos": [0, 1, 0], "kind": "digital"}], "outputs": []}
        heard = {}
        for silent in (False, True):
            final = self.engine.simulate(circuit, ticks=12, schedule=[{"tick": 4, "port": "A", "value": 1}], silent_inputs=silent)["final_circuit"]
            heard[silent] = next(b for b in final["blocks"] if b["pos"] == [3, 1, 0]).get("power", 0) > 0
        self.assertEqual(heard, {False: True, True: False})
        entry = next(e for e in API_CATALOG if e["name"] == "sim.run")
        self.assertIn("silent_inputs", entry["params"])

    def test_one_seed_in_ten_tames_a_parrot(self) -> None:
        tamed = 0
        for seed in range(40):
            circuit = {"name": "parrot", "blocks": FLOOR, "inputs": [], "outputs": [],
                       "entities": [{"id": 1, "type": "mob", "mob": "parrot", "pos": [2.5, 1, 2.5], "vel": [0, 0, 0]}]}
            with self.engine.open_timeline(circuit, version="java_1_21_4", world_seed=seed) as tl:
                actions = [tl.feed_mob(1, "wheat_seeds")["action"] for _ in range(10)]
                tamed += actions.count("tamed")
                first = actions.index("tamed") if "tamed" in actions else len(actions)
                self.assertEqual((set(actions[:first]), set(actions[first + 1:])), ({"fed"} if first else set(), {"noop"} if first < 9 else set()))
        self.assertTrue(16 <= tamed <= 35, tamed)  # 65% of 40 get tamed within ten seeds

    def test_spears_and_lunge_on_26_1(self) -> None:
        seen = {e["id"] for seed in range(60) for o in self.engine.enchanting_offers("iron_spear", xp_seed=seed, bookshelves=15, version="java_26_1")["offers"] for e in o["enchants"]}
        self.assertTrue({"lunge", "sharpness", "looting"} <= seen, seen)
        self.assertNotIn("sweeping_edge", seen)
        with self.assertRaises(Exception):
            self.engine.enchanting_offers("iron_spear", xp_seed=1, bookshelves=15, version="java_1_21_4")


if __name__ == "__main__":
    unittest.main()
