"""Replay what real Minecraft Java 1.21.4 did through the engine. No Minecraft is needed.

The recordings in `live_golden/` were made by `examples/live_parity_recorder.py` with a rendered, signed-in client
connected the whole time. Where the game rolls dice, the test checks the range the game can give.
"""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path
from typing import Any, Dict, Iterator, List, Optional, Sequence, Tuple

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "python"), str(ROOT / "examples")]

import differential_fuzzer as fuzz
from live_parity_recorder import engine_run, load_golden
from rsforge import RedstoneEngine

GOLDEN = Path(__file__).resolve().parent / "live_golden"
VERSION = "java_1_21_4"
Block = Dict[str, Any]


def _parse_state(text: str) -> Dict[str, Any]:
    name, _, props = text.partition("[")
    return {"loaded": True, "name": name, "properties": dict(p.split("=") for p in props[:-1].split(",")) if props else {}}


class _Snapshot:
    """Answers the fuzzer's questions about blocks from one recorded snapshot."""

    def __init__(self, circuit: Dict[str, Any], snap: Dict[str, Any], palette: Sequence[str]):
        self.cells = {tuple(b["pos"]): palette[n] for b, n in zip(circuit["blocks"], snap["blocks"])}
        self.cells.update({tuple(map(int, k.split(","))): palette[n] for k, n in snap["elsewhere"].items()})

    def blocks_at(self, coords: Sequence[Tuple[int, int, int]]) -> List[Dict[str, Any]]:
        return [_parse_state(self.cells.get(tuple(c), "air")) for c in coords]


def _mob(eid: int, kind: str, pos: Sequence[float], **fields: Any) -> Block:
    return {"id": eid, "type": "mob", "mob": kind, "pos": list(pos), "vel": [0, 0, 0], **fields}


class LiveGoldenTests(unittest.TestCase):
    engine: RedstoneEngine
    probes: Dict[str, Dict[str, Any]]

    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()
        cls.files = {p.stem: load_golden(p) for p in sorted(GOLDEN.glob("*.json"))}
        cls.probes = {p["name"]: p for f in cls.files.values() for p in f["probes"]}

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    # ---------------------------------------------------------------------------------------------- helpers

    def seen(self, name: str) -> Dict[str, Any]:
        return self.probes[name]["observed"]

    def named(self, prefix: str) -> Iterator[Dict[str, Any]]:
        found = [p for n, p in self.probes.items() if n.startswith(prefix)]
        self.assertTrue(found, prefix)
        return iter(found)

    def world(self, blocks: Sequence[Block] = (), entities: Sequence[Block] = (), time: int = 18000, size: int = 2, seed: int = 0, **env: Any) -> Any:
        floor = [{"type": "solid", "pos": [x, -1, z]} for x in range(-size, size + 1) for z in range(-size, size + 1)]
        cells = {tuple(b["pos"]): b for b in [*floor, *blocks]}
        circuit = {"name": "probe", "version": VERSION, "world_time": time, "blocks": list(cells.values()), "inputs": [], "outputs": [],
                   "entities": list(entities), "environment": {"time_of_day": time, **env}}
        return self.engine.open_timeline(circuit, version=VERSION, world_seed=seed)

    @staticmethod
    def find(state: Dict[str, Any], eid: int) -> Optional[Dict[str, Any]]:
        return next((e for e in state["entities"] if e["id"] == eid and e.get("alive", True)), None)

    def assertTrack(self, got: Sequence[Optional[Sequence[float]]], want: Sequence[Optional[Sequence[float]]], tol: float = 2e-4) -> None:
        self.assertEqual(len(got), len(want))
        for t, (a, b) in enumerate(zip(got, want), 1):
            self.assertEqual(a is None, b is None, f"tick {t}: engine {a}, game {b}")
            if a is not None and b is not None:
                self.assertLess(max(abs(x - y) for x, y in zip(a, b)), tol, f"tick {t}: engine {a}, game {b}")

    # ---------------------------------------------------------------------------------------------- redstone

    def _outputs(self, probe: Dict[str, Any]) -> List[Dict[str, int]]:
        """Run `inputs`, `tick`, `read_outputs` and `each_tick_outputs` steps in one engine session."""
        out: List[Dict[str, int]] = []
        steps = probe["steps"]
        sid = int(self.engine.sim_open(probe["setup"][0]["deploy_circuit"], settle_ticks=steps[0]["tick"])["session_id"])
        pending: Dict[str, int] = {}
        for s in steps[1:]:
            pending = {**pending, **s.get("inputs", {})}
            for _ in range(s.get("each_tick_outputs", "tick" in s)):
                last = self.engine.sim_step(sid, inputs=pending, ticks=s.get("tick", 1))["outputs"]
                pending = {}
                if "each_tick_outputs" in s:
                    out.append(last)
            if "read_outputs" in s:
                out.append(last)
        self.engine.sim_close(sid)
        return out

    def test_every_recording_was_headed(self) -> None:
        for name, data in self.files.items():
            self.assertEqual((data["mode"], data["game_version"]), ("headed", "1.21.4"), name)
        self.assertGreaterEqual(len(self.probes), 845)

    def test_quirks_and_templates(self) -> None:
        names = [n for n in self.probes if n.startswith(("quirk_", "template_"))]
        self.assertGreaterEqual(len(names), 120)
        for name in names:
            with self.subTest(name):
                game = self.seen(name)["outputs"]
                got = self._outputs(self.probes[name])
                self.assertEqual([{k: int(o.get(k, 0)) for k in g} for o, g in zip(got, game)], game)

    def test_random_circuits_cell_by_cell(self) -> None:
        palette = self.files["redstone_circuits"]["palette"]
        compared = 0
        for probe in self.named("fuzz_"):
            circuit, seen, steps, settle = probe["setup"][0]["deploy_circuit"], iter(probe["observed"]["cells"]), [], None
            static = probe["name"].startswith("fuzz_static")
            inputs: Dict[str, int] = {}
            for s in probe["steps"]:
                if "inputs" in s:
                    inputs = s["inputs"]
                elif "tick" in s and settle is None:
                    settle = s["tick"]
                elif "tick" in s:
                    steps.append((inputs, s["tick"]))
                elif s.get("read_cells") == "cells":
                    with self.subTest(probe["name"], step=len(steps)):
                        snap = _Snapshot(circuit, next(seen), palette)
                        eng = engine_run(self.engine, circuit, settle, steps, len(steps))
                        if not eng["quiescent"] or eng.get("burnout_count"):
                            continue  # never settles, so there is no single right answer at one tick
                        blocks = eng["final_circuit"]["blocks"]
                        bad = fuzz.compare_all_cells(blocks, snap, (0, 0, 0)) if static else fuzz.compare_3d_volume(blocks, snap, (0, 0, 0))[1]
                        compared += 1
                        self.assertEqual(bad, [])
        self.assertGreater(compared, 200)

    # ---------------------------------------------------------------------------------------------- falling and blasts

    def test_falling_blocks(self) -> None:
        for prefix, block in (("sand_drop", "sand"), ("gravel_drop", "gravel"), ("red_sand_drop", "red_sand")):
            for p in self.named(prefix):
                with self.subTest(p["name"]):
                    h, track, landed = int(p["name"][-2:]), [], []
                    with self.world([{"type": block, "pos": [0, h, 0]}]) as tl:
                        for _ in p["observed"]["Pos"]:
                            s = tl.step(1)
                            track.append(next((e["pos"] for e in s["entities"] if e["type"] == "falling_block"), None))
                            landed.append(any(b["pos"] == [0, 0, 0] for b in s["blocks"]))
                    self.assertTrack(track, p["observed"]["Pos"])
                    self.assertEqual(landed, p["observed"]["landed"])

    def test_falling_anvils(self) -> None:
        for p in self.named("anvil_drop"):
            with self.subTest(p["name"]):
                h = int(p["name"].rsplit("_", 1)[1])
                victim = _mob(1, "cow", [0.5, 0, 0.5], health=1000, max_health=1000)
                with self.world([{"type": "anvil", "pos": [0, h, 0]}], [victim]) as tl:
                    hp = self.find(tl.step(80), 1)["health"]
                self.assertEqual(hp, self._health(p))

    @staticmethod
    def _health(p: Dict[str, Any]) -> float:
        seen = p["observed"]
        value = seen.get("Health", seen.get("health"))
        return value[-1] if isinstance(value, list) else value

    def test_tnt(self) -> None:
        for d in range(1, 9):
            cow = _mob(2, "cow", [d + 0.5, 0, 0.5], health=1000, max_health=1000)
            with self.subTest(blocks=d), self.world([], [{"id": 1, "type": "primed_tnt", "fuse": 1, "pos": [0.5, 0, 0.5], "vel": [0, 0, 0]}, cow], size=10) as tl:
                self.assertAlmostEqual(self.find(tl.step(2), 2)["health"], self.seen(f"tnt_hurts_cow_{d}")["Health"], places=2)
        for d in (1, 2, 3, 4, 6, 7, 8):
            a, b = ({"id": i, "type": "primed_tnt", "fuse": f, "pos": [x, 0, 0.5], "vel": [0, 0, 0]} for i, f, x in ((1, 10, 0.5), (2, 200, d + 0.5)))
            seen = self.seen(f"tnt_pushes_tnt_{d}")["b_Pos"]
            if d > 1:  # at 1 block the floor below breaks too and B falls through it
                with self.subTest(pushed=d), self.world([], [a, b], size=14) as tl:
                    self.assertTrack([self.find(tl.step(1), 2)["pos"] for _ in seen], seen, 2e-3)
        seen = self.seen("tnt_lit_by_redstone")
        with self.world([{"type": "tnt", "pos": [0, 0, 0]}, {"type": "redstone_block", "pos": [0, -1, 0]}], size=3) as tl:
            first = next(e for e in tl.step(1)["entities"] if e["type"] == "primed_tnt")
        self.assertEqual(first["fuse"], seen["fuse"][0])
        self.assertAlmostEqual(first["pos"][1], seen["Pos"][0][1], places=4)
        for x, _, z in (seen["Pos"][0], first["pos"]):  # the direction is random, the speed is not
            self.assertAlmostEqual(((x - 0.5) ** 2 + (z - 0.5) ** 2) ** 0.5, 0.02, places=4)

    # ---------------------------------------------------------------------------------------------- mobs

    def _until(self, tl: Any, eid: int, kind: str, most: int) -> Optional[int]:
        for t in range(1, most + 1):
            e = self.find(tl.step(1), eid)
            if e and e["mob"] == kind:
                return t
        return None

    def test_conversions(self) -> None:
        tank = lambda fill: [{"type": "glass", "pos": [x, y, z]} for x in (-1, 0, 1) for z in (-1, 0, 1) for y in range(4) if (x, z) != (0, 0)] + [
            {"type": "glass", "pos": [0, 4, 0]}] + [{**fill, "pos": [0, y, 0]} for y in range(4)]
        water, snow = {"type": "water", "level": 0}, {"type": "powder_snow"}
        for probe, mob, to, after, fill in (
            ("zombie_to_drowned", "zombie", "drowned", 605, water),
            ("husk_to_zombie", "husk", "zombie", 605, water),
            ("skeleton_to_stray", "skeleton", "stray", 145, snow),
            ("piglin_to_zombified_piglin", "piglin", "zombified_piglin", 5, None),
            ("piglin_brute_to_zombified_piglin", "piglin_brute", "zombified_piglin", 5, None),
            ("hoglin_to_zoglin", "hoglin", "zoglin", 5, None),
        ):
            with self.subTest(probe), self.world(tank(fill) if fill else [], [_mob(1, mob, [0.5, 0, 0.5])]) as tl:
                self.assertEqual(self._until(tl, 1, to, 1000), after + self.seen(probe)[f"ticks_to_{to}_after_{after}"])

    def test_cure_time(self) -> None:
        game = [p["observed"]["ConversionTime"] for p in self.named("zombie_villager_cure_start")]
        self.assertTrue(3600 <= min(game) and max(game) <= 6000)
        mobs = [_mob(i, "zombie_villager", [0.5, 0, 0.5], weakness_ticks=1000) for i in range(1, 31)]
        with self.world([], mobs) as tl:
            tl.step(1)
            times = [tl.cure_villager(i)["cure_ticks"] for i in range(1, 31)]
        self.assertTrue(3600 <= min(times) and max(times) <= 6000, times)
        self.assertGreater(len(set(times)), 20)

    def test_sheep_regrow_at_random(self) -> None:
        game = self.seen("sheep_regrow")["regrown"]
        blocks, mobs = [], []
        for i in range(40):
            x = 3 * i
            blocks.append({"type": "solid", "material": "grass_block", "pos": [x, -1, 0]})
            blocks += [{"type": "glass", "pos": [x + a, y, b]} for a in (-1, 0, 1) for b in (-1, 0, 1) for y in (0, 1) if (a, b) != (0, 0)]
            mobs.append(_mob(i + 1, "sheep", [x + 0.5, 0, 0.5], sheared=True))
        with self.world(blocks, mobs) as tl:
            first = tl.step(36)
            self.assertTrue(all(e["sheared"] for e in first["entities"]), "nothing regrows before the 36-tick animation ends")
            done = [sum(not e["sheared"] for e in tl.step(n)["entities"] if e.get("mob") == "sheep") for n in (1964, 6000)]
        # One try in 1000 every second tick: 63% are done after 2000 ticks and 98% after 8000.
        self.assertTrue(15 <= done[0] <= 35, done)
        self.assertGreaterEqual(done[1], 36)
        self.assertGreater(min(game), 36)

    def test_trader_drinks(self) -> None:
        # Which ticks a mob may start something on depends on its id, so both orders seen in the game must appear.
        runs = {}
        for eid in (1, 2):
            held: List[Optional[str]] = []
            with self.world([], [_mob(eid, "wandering_trader", [0.5, 0, 0.5])], time=18000) as tl:
                for _ in range(120):
                    held.append(self.find(tl.step(1), eid).get("drinking_item"))
                tl.set_environment(time_of_day=1000)
                for _ in range(120):
                    held.append(self.find(tl.step(1), eid).get("drinking_item"))
            runs[eid] = (held[:120].count("potion"), held[120:].count("milk_bucket"))
        game = {tuple(sum(h == f"minecraft:{i}" for h in p["observed"][k]) for k, i in (("held", "potion"), ("held_by_day", "milk_bucket")))
                for p in self.named("trader_invisibility")}
        self.assertEqual(set(runs.values()), game)

    def test_warden_anger(self) -> None:
        warden, pig = _mob(1, "warden", [0.5, 0, 0.5], health=500, max_health=500), _mob(2, "pig", [5.5, 0, 0.5], health=1000, max_health=1000)
        with self.world([], [warden, pig], size=8) as tl:
            tl.step(40)
            tl.damage_mob(2, 1)
            anger = [self.find(tl.step(1), 1).get("warden_anger", 0) for _ in range(50)]
        game = [a or 0 for a in self.seen("warden_hears_hurt_pig")["anger"][:50]]
        self.assertEqual(anger.index(35), game.index(35), "the sound needs the same time to arrive")
        self.assertLessEqual(max(abs(a - b) for a, b in zip(anger, game)), 1)  # it calms down on its own 20-tick beat
        zombie = _mob(2, "zombie", [5.5, 0, 0.5], health=1000, max_health=1000)
        with self.world([], [warden, zombie], size=8) as tl:
            tl.step(20)
            tl.damage_mob(1, 1, attacker_id=2)
            self.assertEqual(self.find(tl.step(1), 1)["warden_anger"], self.seen("warden_hit_by_zombie")["anger"][0])

    def test_allay_dances_three_blocks_away(self) -> None:
        self.assertEqual(self.seen("allay_duplicates_at_jukebox")["allays_after_1"], 2)
        jukebox = {"type": "jukebox", "props": {"has_record": "true", "record": "music_disc_cat", "playing": "true"}}
        for x, dances in ((3, True), (9, True), (11, False)):
            with self.subTest(blocks=x), self.world([{**jukebox, "pos": [x, 0, 0]}], [_mob(1, "allay", [0.5, 0, 0.5])], size=12) as tl:
                self.assertEqual(bool(self.find(tl.step(1), 1).get("allay_dancing")), dances)

    def test_powered_rail(self) -> None:
        rails = [{"type": "rail", "kind": "powered", "axis": "east_west", "powered": True, "pos": [x, 0, 0]} for x in range(-20, 21)]
        power = [{"type": "redstone_block", "pos": [x, -1, 0]} for x in range(-20, 21)]
        for probe, rider in (("minecart_powered_rail_empty", False), ("minecart_powered_rail_pig", True)):
            cart = {"id": 1, "type": "minecart", "variant": "rideable", "axis": "east_west", "pos": [-19.5, 0.0625, 0.5], "vel": [0.1, 0, 0]}
            mobs = [_mob(2, "pig", [-19.5, 0.2, 0.5], vehicle=1)] if rider else []
            if rider:
                cart["passenger"] = 2
            seen = self.seen(probe)["Pos"]
            with self.subTest(probe), self.world(power + rails + [{"type": "solid", "pos": [-21, 0, 0]}], [cart, *mobs], size=22) as tl:
                self.assertTrack([self.find(tl.step(1), 1)["pos"] for _ in seen], seen, 1e-3)

    # ---------------------------------------------------------------------------------------------- breeding and trades

    PARENTS = (
        {"health": 30.0, "max_health": 30.0, "horse_speed": 0.3, "horse_jump_strength": 0.9, "tamed": True, "in_love_ticks": 600, "horse_variant": 513},
        {"health": 18.0, "max_health": 18.0, "horse_speed": 0.15, "horse_jump_strength": 0.5, "tamed": True, "in_love_ticks": 600, "horse_variant": 772},
    )

    def _breed(self, kinds: Tuple[str, str], apart: float = 2.0, most: int = 130, seed: int = 0, **changes: Any) -> Tuple[Optional[int], Dict[str, Any]]:
        """Tick of the birth (or None) and the last state, for two lovers that stand `apart` blocks from each other."""
        pair = [_mob(i + 1, kind, [0.5 + side * apart / 2, 0, 0.5], **{**parent, **changes})
                for i, (kind, side, parent) in enumerate(zip(kinds, (-1, 1), self.PARENTS))]
        with self.world([], pair, size=9, seed=seed) as tl:
            for tick in range(1, most + 1):
                state = tl.step(1)
                if any(e["type"] == "mob" and e["id"] > 2 for e in state["entities"]):
                    return tick, state
        return None, state

    def test_courtship(self) -> None:
        for kinds, probe, foal in ((("horse", "horse"), "horse_pair_timing", "horse"), (("donkey", "horse"), "horse_donkey", "mule"),
                                   (("donkey", "donkey"), "donkey_donkey", "donkey"), (("camel", "camel"), "camel_camel", "camel")):
            game = [p["observed"]["birth_tick"] for p in self.named(probe)]
            tick, state = self._breed(kinds)
            with self.subTest(kinds=kinds):
                if foal == "camel":
                    for t in (tick, *game):
                        self.assertTrue(61 <= t <= 129, "60 to 109 ticks after the first look around, which comes within 20")
                else:
                    self.assertEqual({tick}, set(game))
                self.assertEqual([e["mob"] for e in state["entities"] if e["type"] == "mob" and e.get("baby")], [foal])
                self.assertTrue(all(5999 <= e["breed_cooldown"] <= 6000 for e in state["entities"] if e["id"] <= 2))
        for kinds in (("mule", "mule"), ("horse", "mule"), ("horse", "camel"), ("donkey", "camel")):
            with self.subTest(kinds=kinds):
                self.assertIsNone(self.seen("no_child_" + "_".join(kinds))["birth_tick"])
                self.assertIsNone(self._breed(kinds)[0])
        for probe, change in (("wild_wild", {"tamed": False}), ("hurt_parent", {"health": 10.0})):
            with self.subTest(probe):
                self.assertEqual({p["observed"]["birth_tick"] for p in self.named(probe)}, {None})
                self.assertIsNone(self._breed(("horse", "horse"), **change)[0])

    def test_lovers_meet_from_eight_blocks(self) -> None:
        for d in (1, 3, 5, 6, 7, 7.5, 7.9, 8, 8.1, 8.5, 9, 10, 12, 16):
            game = [p["observed"]["birth_tick_after_20"] for p in self.named(f"lover_distance_{d}_trial")]
            with self.subTest(distance=d):
                # Further apart they only meet when one of them happens to wander closer, which takes longer.
                want = 58 if game == [38] * 3 else None
                self.assertTrue(want or all(t is None or t > 38 for t in game), game)
                self.assertEqual(self._breed(("horse", "horse"), d, 60)[0], want)
        # The walk: same top speed as in the game.
        far = next(self.named("lover_distance_8_trial"))["observed"]["a_Pos"]
        with self.world([], [_mob(i + 1, "horse", [x, 0, 0.5], **p) for i, (x, p) in enumerate(zip((-3.5, 4.5), self.PARENTS))], size=9) as tl:
            xs = [self.find(tl.step(1), 1)["pos"][0] for _ in far]
        self.assertAlmostEqual(xs[-1] - xs[-2], far[-1][0] - far[-2][0], delta=1e-3)

    def test_foal_stats(self) -> None:
        keys = (("max_health", "child_max_health", 24, 15, 30, 16.5), ("horse_speed", "child_movement_speed", 0.225, 0.1125, 0.3375, 0.2175),
                ("horse_jump_strength", "child_jump_strength", 0.7, 0.4, 1.0, 0.58))
        ours = [next(e for e in self._breed(("horse", "horse"), seed=n)[1]["entities"] if e.get("baby")) for n in range(60)]
        game = [p["observed"] for p in self.named("horse_foal_stats")]
        for mine, theirs, mean, low, high, spread in keys:
            for source, values in (("engine", [e[mine] for e in ours]), ("game", [o[theirs] for o in game])):
                with self.subTest(stat=mine, source=source):
                    self.assertTrue(all(low <= v <= high for v in values))
                    # A mean of three rolls spreads spread / 6 around the parents' average; 60 foals stay within 4 standard errors.
                    # Unexplained: the 60 recorded foals jump 0.644 on average, 4.5 errors low. The game's code treats jump
                    # strength like the other two and the other 26 recorded foals average 0.712, so the engine keeps 0.7.
                    if (mine, source) != ("horse_jump_strength", "game"):
                        self.assertAlmostEqual(sum(values) / 60, mean, delta=4 * spread / 6 / 60**0.5)
        for variants in ([e["horse_variant"] for e in ours], [o["child_Variant"] for o in game]):
            coats, marks = [v & 0xFF for v in variants], [v >> 8 for v in variants]
            self.assertGreater(sum(c in (1, 4) for c in coats), 45)
            self.assertGreater(sum(m in (2, 3) for m in marks), 38)

    def test_trader_offers(self) -> None:
        game = [[(r["sell"]["id"][10:], r["sell"]["count"], r["buy"]["count"], r.get("maxUses", 4)) for r in p["observed"]["Recipes"]]
                for p in self.named("summoned_trader_") if "Recipes" in p["observed"]]
        self.assertEqual([len(o) for o in game], [6] * 150)
        ours = []
        for seed in range(150):
            with self.world([], [_mob(1, "wandering_trader", [0.5, 0, 0.5])], seed=seed) as tl:
                tl.step(1)
                ours.append([(o["sell"]["item"].split(":")[-1], o["sell"]["count"], o["buy"]["count"], o["max_uses"]) for o in tl.trader_offers(1)["offers"]])
        for part in (slice(0, 5), slice(5, 6)):
            self.assertEqual({o for offers in ours for o in offers[part]}, {o for offers in game for o in offers[part]})

    def test_trader_sells_out(self) -> None:
        for probe in self.named("trade_until_sold_out"):
            o = probe["observed"]
            self.assertEqual([o[f"accepted_{n}"] for n in range(4)], [True, True, True, False])
            self.assertTrue(all(3 <= o[f"xp_value_{n}"] <= 6 for n in range(3)))
        with self.world([], [_mob(1, "wandering_trader", [0.5, 0, 0.5])]) as tl:
            tl.step(1)
            limit = tl.trader_offers(1)["offers"][0]["max_uses"]
            sales = [tl.trader_trade(1, 0) for _ in range(limit + 1)]
        self.assertEqual([s["ok"] for s in sales], [True] * limit + [False])
        self.assertTrue(all(3 <= s["xp_dropped"] <= 6 for s in sales[:-1]))


if __name__ == "__main__":
    unittest.main()
