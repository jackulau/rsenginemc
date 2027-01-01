"""Wave 22 tests: horse, donkey, mule and camel breeding, Wandering Trader trades, and the live Minecraft bridge."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any, Dict, List, Optional

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from rsforge import CircuitBuilder, RedstoneEngine, mc_server
from rsforge.cli import main as cli_main
from rsforge.client import RedstoneEngineError
from rsforge.mcp_server import API_CATALOG, ENTITIES_MECHANICS_DOC, LEGACY_TOOLS, RedstoneMcpServer


def _field(size: int = 12) -> CircuitBuilder:
    return CircuitBuilder("field").floor(0, 0, size, size)


def _mob(state: Dict[str, Any], kind: str, baby: Optional[bool] = None) -> Optional[Dict[str, Any]]:
    found = (e for e in state["entities"] if e.get("mob") == kind and baby in (None, bool(e.get("baby"))))
    return next(found, None)


class Wave22Tests(unittest.TestCase):
    engine: RedstoneEngine

    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    def _birth(self, circuit: CircuitBuilder, food: str, foal: str, version: str = "java_1_21_4") -> Dict[str, Any]:
        """Feed every animal, wait for the foal and return the state at its birth."""
        with self.engine.open_timeline(circuit, version=version) as tl:
            parents: List[int] = [e["id"] for e in tl.step(2)["entities"]]
            for eid in parents:
                fed = tl.feed_mob(eid, food)
                self.assertEqual(fed["action"], "in_love")
            self.assertTrue(all(e["in_love_ticks"] > 590 for e in fed["state"]["entities"]))
            for _ in range(130):
                state = tl.step(1)
                if _mob(state, foal, baby=True):
                    for eid in parents:
                        parent = next(e for e in state["entities"] if e["id"] == eid)
                        self.assertGreater(parent["breed_cooldown"], 5990)
                        self.assertNotIn("in_love_ticks", parent)
                    return state
        raise AssertionError(f"no {foal} was born")

    def test_horses_and_camels_breed(self) -> None:
        pair = _field().horse((5.5, 1, 5.5), tamed=True).horse((7.2, 1, 5.5), tamed=True)
        for version in ("java_1_16", "java_1_21_4", "java_26_1", "bedrock_1_21"):
            with self.subTest(version):
                foal = _mob(self._birth(pair, "golden_carrot", "horse", version), "horse", baby=True)
                assert foal is not None
                self.assertTrue(15 <= foal["max_health"] <= 30)
                self.assertTrue(0.4 <= foal["horse_jump_strength"] <= 1.0)
                self.assertTrue(0.1125 <= foal["horse_speed"] <= 0.3375)
                self.assertFalse(foal.get("tamed"))
        camels = _field().camel((4.5, 1, 5.5)).camel((7.5, 1, 5.5))
        self._birth(camels, "cactus", "camel")

    def test_mule(self) -> None:
        pair = _field().horse((5.5, 1, 5.5), tamed=True).donkey((7.2, 1, 5.5), tamed=True)
        self._birth(pair, "golden_apple", "mule")
        mules = _field().mule((3.5, 1, 5.5), tamed=True, saddled=True, items=["hopper"]).mule((8.5, 1, 5.5))
        with self.engine.open_timeline(mules, version="java_1_21_4") as tl:
            packed, wild = (e for e in tl.step(2)["entities"])
            self.assertEqual(packed["mob_inventory"]["slots"][0]["item"].split(":")[-1], "hopper")
            for eid in (packed["id"], wild["id"]):
                tl.mount_action(eid, "tame")
                self.assertEqual(tl.feed_mob(eid, "golden_carrot")["action"], "in_love")
            self.assertIsNone(_mob(tl.step(130), "mule", baby=True), "mules fall in love but never breed")
            self.assertEqual(tl.mount_action(packed["id"], "jump")["jumped_vy"], 0.5)
            self.assertEqual(tl.mount_action(wild["id"], "equip_chest")["chest_slots"], 15)

    def test_breeding_survives_seeking(self) -> None:
        pair = _field().horse((5.5, 1, 5.5), tamed=True).horse((7.2, 1, 5.5), tamed=True)
        with self.engine.open_timeline(pair, version="java_1_21_4") as tl:
            for e in tl.step(2)["entities"]:
                tl.feed_mob(e["id"], "golden_carrot")
            later = tl.step(100)["entities"]
            self.assertIsNone(_mob(tl.seek(30), "horse", baby=True))
            self.assertEqual(tl.seek(102)["entities"], later)

    def test_trader_offers_and_trades(self) -> None:
        camp = _field().mob("wandering_trader", (5.5, 1, 5.5)).mob("cow", (9.5, 1, 9.5))
        with self.engine.open_timeline(camp, version="java_1_21_4", world_seed=7) as tl:
            state = tl.step(2)
            trader, cow = _mob(state, "wandering_trader"), _mob(state, "cow")
            assert trader is not None and cow is not None
            offers = tl.trader_offers(trader["id"])["offers"]
            self.assertEqual(len(offers), 6)
            self.assertEqual(len({o["sell"]["item"] for o in offers[:5]}), 5)
            self.assertTrue(all(o["buy"]["item"].endswith("emerald") and not o["sold_out"] for o in offers))
            self.assertEqual(tl.trader_offers(trader["id"])["offers"], offers)
            self.assertEqual(_mob(tl.step(1), "wandering_trader")["trader_offers"], offers)
            sale = tl.trader_trade(trader["id"], 0, times=64)
            limit = offers[0]["max_uses"]
            self.assertEqual((sale["ok"], sale["times"]), (True, limit))
            self.assertEqual(sale["paid"], limit * offers[0]["buy"]["count"])
            self.assertEqual(sale["received"], limit * offers[0]["sell"]["count"])
            self.assertTrue(3 * limit <= sale["xp_dropped"] <= 6 * limit)
            self.assertTrue(sale["offer"]["sold_out"])
            again = tl.trader_trade(trader["id"], 0)
            self.assertEqual((again["ok"], again["times"], bool(again["reason"])), (False, 0, True))
            for bad in ((cow["id"], 0), (trader["id"], 99)):
                with self.assertRaises(RedstoneEngineError):
                    tl.trader_trade(*bad)
        with self.engine.open_timeline(camp, version="java_26_1") as tl:
            offers = tl.trader_offers(_mob(tl.step(1), "wandering_trader")["id"])["offers"]
            self.assertEqual(len(offers), 9)
            self.assertTrue(all(o["sell"]["item"].endswith("emerald") for o in offers[:2]), "he buys two things first")
        with self.engine.open_timeline(camp, version="java_1_11") as tl:
            with self.assertRaises(RedstoneEngineError):
                tl.trader_offers(_mob(tl.step(1), "wandering_trader")["id"])

    def test_mcp_and_docs(self) -> None:
        catalog = {m["name"] for m in API_CATALOG}
        tools = {t["name"]: t for t in LEGACY_TOOLS}
        self.assertIn("mule", [m["mob"] for m in json.loads(json.dumps(ENTITIES_MECHANICS_DOC))["wave22_mobs"]])
        with RedstoneMcpServer(mode="full", engine=self.engine) as srv:
            srv.circuits["camp"] = _field().mob("wandering_trader", (5.5, 1, 5.5)).to_dict()
            for name in ("trader_offers", "trader_trade"):
                self.assertIn(f"timeline.{name}", catalog)
                self.assertIn("annotations", tools[f"rs_timeline_{name}"])
                self.assertTrue(callable(getattr(srv._rs_api.timeline, name)))
            listed = srv.call_tool("rs_timeline_trader_offers", {"circuit_id": "camp", "entity_id": 1})
            self.assertEqual(len(listed["offers"]), 6)
            sale = srv.call_tool("rs_timeline_trader_trade", {"circuit_id": "camp", "entity_id": 1, "offer": 5})
            self.assertEqual(sale["times"], 1)

    def test_cli_trade(self) -> None:
        def run(*argv: str) -> str:
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertIn(cli_main(list(argv)), (0, None))
            return out.getvalue()

        with tempfile.TemporaryDirectory() as tmp:
            path = str(Path(tmp) / "camp.json")
            circuit = _field().mob("wandering_trader", (5.5, 1, 5.5)).to_dict()
            Path(path).write_text(json.dumps(circuit), encoding="utf-8")
            listing = run("trade", path, "1", "--world-seed", "7")
            self.assertEqual(len(listing.strip().splitlines()), 6)
            self.assertIn("minecraft:emerald" if "minecraft:" in listing else "emerald", listing)
            self.assertIn("[OK] 2 trade(s)", run("trade", path, "1", "--offer", "0", "--times", "2", "--world-seed", "7"))
            sale = json.loads(run("trade", path, "1", "--offer", "1", "--version", "java_26_1", "--json"))
            self.assertTrue(sale["offer"]["sell"]["item"].endswith("emerald"))


class FakeServer:
    """Answers RCON commands the way the 1.21.4 server was seen to."""

    def __init__(self, block: str = "", frozen: bool = True) -> None:
        self.block, self.frozen, self.now, self.goal, self.log = block, frozen, 100, 100, []

    def command(self, cmd: str) -> str:
        self.log.append(cmd)
        if cmd == "time query gametime":
            self.now = min(self.goal, self.now + 7)
            return f"The time is {self.now}"
        if cmd.startswith("tick step"):
            if not self.frozen:
                return "Unable to step the game - the game must be frozen first"
            self.goal = self.now + int(cmd.split()[-1])
            return f"Stepping {cmd.split()[-1]} tick(s)"
        if cmd.startswith("execute if block"):
            name, _, want = cmd.split()[-1].rstrip("]").partition("[")
            mine, _, props = self.block.rstrip("]").partition("[")
            have = dict(p.split("=") for p in props.split(",") if p)
            if name != mine:
                return "Test failed"
            key, _, value = want.partition("=")
            if want and key not in have:
                return f"Block {name} does not have property '{key}'"
            return "Test passed" if have.get(key, "") == value else "Test failed"
        return ""


class LiveBridgeTests(unittest.TestCase):
    def test_waits_for_every_step(self) -> None:
        server = FakeServer()
        mc_server.tick_step_and_sync(server, 100, wait_s=0)
        self.assertEqual(server.now, 200)
        server = FakeServer(frozen=False)
        mc_server.tick_step_and_sync(server, 1, wait_s=0)
        self.assertEqual(server.log[-1], "tick step 1")

    def test_reads_every_kind_of_output(self) -> None:
        rail = {"type": "rail", "kind": "powered", "axis": "east_west"}
        for block, state, kind, want in (
            (rail, "minecraft:powered_rail[powered=true,shape=east_west]", "digital", 1),
            (rail, "minecraft:powered_rail[powered=false,shape=east_west]", "digital", 0),
            ({"type": "observer", "facing": "up"}, "minecraft:observer[facing=up,powered=true]", "digital", 1),
            ({"type": "dust"}, "minecraft:redstone_wire[power=11]", "analog", 11),
            ({"type": "dust"}, "minecraft:redstone_wire[power=11]", "digital", 1),
            ({"type": "dust"}, "minecraft:redstone_wire[power=0]", "digital", 0),
            ({"type": "lamp"}, "minecraft:redstone_lamp[lit=true]", "analog", 15),
            ({"type": "lamp"}, "minecraft:air", "digital", 0),
        ):
            circuit = {"blocks": [{**block, "pos": [0, 0, 0]}], "outputs": [{"name": "Q", "pos": [0, 0, 0], "kind": kind}]}
            with self.subTest(state=state, kind=kind):
                self.assertEqual(mc_server.read_live_output(None, FakeServer(state), circuit, (0, 0, 0), "Q"), want)

    def test_turns_the_lectern_page(self) -> None:
        circuit = {"blocks": [{"type": "lectern", "pos": [0, 0, 0]}], "inputs": [{"name": "A", "pos": [0, 0, 0], "kind": "analog"}]}
        for value, pages in ((0, []), (1, [1, 0]), (9, [0, 8])):
            server = FakeServer()
            mc_server.set_live_input(server, circuit, (4, 5, 6), "A", value)
            self.assertEqual([c for c in server.log if "Page" in c and "merge" in c], [f"data merge block 4 5 6 {{Page:{n}}}" for n in pages])


if __name__ == "__main__":
    unittest.main()
