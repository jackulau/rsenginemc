"""Wave 26: Bedrock villages in the Python SDK, the iron farm experiment, and rules of older versions that no circuit shows."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "python"), str(ROOT / "examples")]

import bedrock_iron_farm_decor as farm
from rsforge import RedstoneEngine
from rsforge.client import RedstoneEngineError
from rsforge.mcp_server import API_CATALOG


class Wave26Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    def test_villages_in_the_state(self) -> None:
        circuit = farm.build_farm().to_dict()
        with self.engine.open_timeline(circuit, version="bedrock_1_21", world_seed=1) as tl:
            full, delta = tl.step(3000), tl.step_delta(1)
        for state in (full, delta):
            village = max(state["villages"], key=lambda v: v["villagers"])
            self.assertEqual((village["villagers"], village["villagers_with_bed"], len(village["claimed"]["bed"])), (20, 20, 20))
            middle = village["center"]
            self.assertEqual(village["golems_from"], [c - r for c, r in zip(middle, (8, 6, 8))])
            self.assertEqual(village["golems_to"], [c + r for c, r in zip(middle, (8, 6, 8))])
            self.assertEqual(len(village["golems_made_at"]), village["golems_made"])
        with self.engine.open_timeline(circuit, version="java_1_21_4", world_seed=1) as tl:
            self.assertNotIn("villages", tl.step(200))
        step = next(e for e in API_CATALOG if e["name"] == "timeline.step")
        self.assertIn("villages", step["returns"])

    def test_what_breaks_a_bedrock_iron_farm(self) -> None:
        def works(*decoration: object) -> bool:
            scene = farm.build_farm()
            if decoration:
                farm.add_decoration(scene, *decoration)
            return bool(farm.measure(scene, 0.05, [1], self.engine)["working_seeds"])

        self.assertTrue(works())
        self.assertTrue(works("beds", 8, "beside", 4))
        self.assertTrue(works("workstations", 8, "above", 4))
        self.assertFalse(works("beds_with_villagers", 48, "above", 4))
        self.assertTrue(works("beds_with_villagers", 112, "beside", 4))

    def test_trapdoors_and_rails_before_1_9(self) -> None:
        floor = [{"type": "obsidian", "pos": [x, 0, z]} for x in range(7) for z in range(3)]
        hinge = {"type": "iron_trapdoor", "pos": [1, 1, 1], "props": {"facing": "east", "half": "bottom", "open": "false"}}
        for version, stays in (("java_1_8", False), ("java_1_11", True)):
            with self.subTest("trapdoor", version=version), self.engine.open_timeline(
                    {"name": "hinge", "version": version, "blocks": [*floor, hinge, {"type": "solid", "pos": [0, 1, 1]}]}) as tl:
                there = lambda s: any(b["pos"] == [1, 1, 1] for b in s["blocks"])
                self.assertTrue(there(tl.step(5)))
                tl.edit_at(5, {"type": "set_block", "pos": [0, 1, 1], "block": {"type": "air"}})
                self.assertEqual(there(tl.step(5)), stays)
        push = [{"type": "lever", "attached": "down", "pos": [0, 1, 1]}, {"type": "piston", "facing": "east", "pos": [1, 1, 1]},
                {"type": "rail", "kind": "powered", "axis": "north_south", "pos": [2, 1, 1]}]
        circuit = {"name": "rail", "blocks": [*floor, *push], "inputs": [{"name": "A", "pos": [0, 1, 1], "kind": "digital"}], "outputs": []}
        for version in ("java_1_8", "java_1_21_4"):
            end = self.engine.simulate(circuit, ticks=12, inputs={"A": 1}, version=version)["final_circuit"]["blocks"]
            with self.subTest("rail", version=version):
                self.assertEqual([b["type"] for b in end if b["pos"] == [3, 1, 1]], ["rail"])

    def test_live_edits_drop_what_hung_on_the_block(self) -> None:
        wall = {"type": "solid", "pos": [3, 2, 1]}
        hung = [{"type": "torch", "attached": "west", "pos": [4, 2, 1]}, {"type": "lever", "attached": "east", "pos": [2, 2, 1]},
                {"type": "dust", "pos": [3, 3, 1]}, {"type": "torch", "attached": "west", "pos": [3, 2, 2]}]
        for version in ("java_beta_1_7", "java_1_8", "java_1_21_4", "bedrock"):
            with self.subTest(version=version), self.engine.open_timeline({"name": "hung", "version": version, "blocks": [wall, *hung]}) as tl:
                self.assertEqual(len(tl.step(2)["blocks"]), 5)
                tl.edit_at(2, {"type": "set_block", "pos": [3, 2, 1], "block": {"type": "air"}})
                # The last torch never had a wall: it is not this block's business.
                self.assertEqual([b["pos"] for b in tl.step(1)["blocks"]], [[3, 2, 2]])

    def test_unknown_mobs_are_refused(self) -> None:
        zoo = {"name": "zoo", "blocks": [{"type": "solid", "pos": [0, 0, 0]}], "entities": [{"id": 1, "type": "mob", "mob": "unicorn", "pos": [0.5, 1, 0.5], "vel": [0, 0, 0]}]}
        with self.assertRaisesRegex(RedstoneEngineError, "unknown mob 'unicorn'"):
            self.engine.simulate(zoo, ticks=1)


if __name__ == "__main__":
    unittest.main()
