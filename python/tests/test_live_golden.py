"""Replay what real Minecraft Java 1.21.4 did through the engine. No Minecraft is needed.

The recordings in `live_golden/` were made by `examples/live_parity_recorder.py` with a rendered, signed-in client
connected the whole time. Where the game rolls dice, the test checks the range the game can give.
"""

from __future__ import annotations

import json
import math
import sys
import unittest
from pathlib import Path
from typing import Any, Dict, Iterator, List, Optional, Sequence, Tuple

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "python"), str(ROOT / "examples")]

import differential_fuzzer as fuzz
from live_parity_recorder import compare_contents, engine_run, load_golden
from rsforge import RedstoneEngine

GOLDEN = Path(__file__).resolve().parent / "live_golden"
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


# Recorded circuits that the engine plays differently, and why.
RANDOM = "a dropper picks its slot at random"
PLACED = "the recorder's own way of placing or filling blocks left a state that no player gets"
SPLASH = "flowing water washes items away near a sculk sensor, and where they splash is random"
RARE_BUT_DIFFERENT: Dict[str, str] = {
    **dict.fromkeys(("rare_hoppers_1005", "rare_hoppers_1022", "rare_hoppers_1024"), RANDOM),
    **dict.fromkeys(("rare_dynamic_1030", "rare_dynamic_1051", "rare_crafters_1009", "rare_crafters_1018", "rare_hoppers_1036"), PLACED),
    **dict.fromkeys(("rare_bulbs_1017", "rare_bulbs_1022", "rare_bulbs_1034"), PLACED),
    **dict.fromkeys([f"rare_waterlogged_{n}" for n in (1008, 1014, 1016, 1020, 1021, 1022, 1032, 1033, 1057)], SPLASH),
}


# Enchantments by number, as items stored them before 1.13.
OLD_NUMBERS = {
    first + n: "minecraft:" + name
    for first, names in (
        (0, "protection fire_protection feather_falling blast_protection projectile_protection respiration aqua_affinity thorns depth_strider"),
        (16, "sharpness smite bane_of_arthropods knockback fire_aspect looting sweeping_edge"),
        (32, "efficiency silk_touch unbreaking fortune"), (48, "power punch flame infinity"), (61, "luck_of_the_sea lure"))
    for n, name in enumerate(names.split())
}


class LiveGoldenTests(unittest.TestCase):
    version = "java_1_21_4"
    observers_pulse_when_placed = False
    engine: RedstoneEngine
    probes: Dict[str, Dict[str, Any]]

    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()
        cls.files = {p.stem: load_golden(p) for p in sorted(GOLDEN.glob("*.json"))}
        # versions_<version>.json holds other game versions; test_live_golden_versions.py replays them
        cls.probes = {p["name"]: p for name, f in cls.files.items() if not name.startswith("versions_") for p in f["probes"]}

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
        circuit = {"name": "probe", "version": self.version, "world_time": time, "blocks": list(cells.values()), "inputs": [], "outputs": [],
                   "entities": list(entities), "environment": {"time_of_day": time, **env}}
        return self.engine.open_timeline(circuit, version=self.version, world_seed=seed)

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
            version = name.removeprefix("versions_") if name.startswith("versions_") else "1.21.4"
            self.assertEqual((data["mode"], data["game_version"]), ("headed", version), name)
        self.assertGreaterEqual(len(self.probes), 845)

    def test_quirks_and_templates(self) -> None:
        names = [n for n in self.probes if n.startswith(("quirk_", "template_"))]
        self.assertGreaterEqual(len(names), 120)
        for name in names:
            with self.subTest(name):
                game = self.seen(name)["outputs"]
                got = self._outputs(self.probes[name])
                self.assertEqual([{k: int(o.get(k, 0)) for k in g} for o, g in zip(got, game)], game)

    def replay_circuits(self, recording: str, prefix: str, skip: Dict[str, str]) -> int:
        """Run recorded circuits and compare every cell, and container contents where they were recorded, each time the recorder looked."""
        palette, compared = self.files[recording]["palette"], 0
        names = {p["name"] for p in self.files[recording]["probes"]}
        self.assertEqual(set(skip) - names, set())
        for probe in self.files[recording]["probes"]:
            if not probe["name"].startswith(prefix) or probe["name"] in skip:
                continue
            circuit, seen, steps, settle = probe["setup"][0]["deploy_circuit"], iter(probe["observed"]["cells"]), [], None
            if self.observers_pulse_when_placed:
                circuit = {**circuit, "blocks": [{**b, "powered": True} if b["type"] == "observer" else b for b in circuit["blocks"]]}
            kind, contents = probe["name"].split("_")[1], iter(probe["observed"].get("contents", ()))
            inputs: Dict[str, int] = {}
            for s in probe["steps"]:
                if "inputs" in s:
                    inputs = s["inputs"]
                elif "tick" in s and settle is None:
                    settle = s["tick"]
                elif "tick" in s:
                    steps.append((inputs, s["tick"]))
                    inputs = {}
                elif s.get("read_cells") == "cells":
                    with self.subTest(probe["name"], step=len(steps)):
                        snap = _Snapshot(circuit, next(seen), palette)
                        eng = engine_run(self.engine, circuit, settle, steps, len(steps), self.version)
                        held = next(contents, None)
                        if not eng["quiescent"] or eng.get("burnout_count"):
                            continue  # never settles, so there is no single right answer at one tick
                        blocks = eng["final_circuit"]["blocks"]
                        if kind == "static":
                            bad = fuzz.compare_all_cells(blocks, snap, (0, 0, 0))
                            if "repeater" in self.files[recording].get("states_not_stored", ()):  # its `locked`, before 1.13
                                bad = [b for b in bad if set(b["rs"]) != {"powered", "locked"} or b["rs"]["powered"] != b["mc"]["powered"]]
                        elif kind in fuzz.FEATURES:
                            game = {at: "air" for at in (tuple(b["pos"]) for b in (*circuit["blocks"], *blocks))} | snap.cells
                            states = {at: _parse_state(text) for at, text in game.items()}
                            bad = fuzz.compare_states(blocks, {at: (s["name"], s["properties"]) for at, s in states.items()})
                            bad += compare_contents(circuit, eng["final_circuit"], held) if held is not None else []
                        else:
                            bad = fuzz.compare_3d_volume(blocks, snap, (0, 0, 0))[1]
                        compared += 1
                        self.assertEqual(bad, [])
        return compared

    def test_random_circuits_cell_by_cell(self) -> None:
        self.assertGreater(self.replay_circuits("redstone_circuits", "fuzz_", {}), 200)

    def test_rare_circuits(self) -> None:
        self.assertGreater(self.replay_circuits("rare_cases", "rare_", RARE_BUT_DIFFERENT), 30)

    def test_circuits_in_any_build_order(self) -> None:
        by_order = [n for n in (p["name"] for p in self.files["order_check"]["probes"]) if n.split("_")[2] in ("1017", "1022", "1034", "1030", "1051") or n == "order_bulbs_1049_backwards"]
        self.assertEqual(self.replay_circuits("order_check", "order_", dict.fromkeys(by_order, PLACED)), 70)

    def test_circuits_tick_by_tick(self) -> None:
        recording = self.files["sensor_timing"]
        ticks = 0
        for name in ("rare_rails_1011", "fuzz_rails_5008", "rare_sculk_1047_without_drops", "rare_waterlogged_1014_without_drops", "rare_waterlogged_1016_without_drops"):
            probe = next(p for p in recording["probes"] if p["name"] == "timing_" + name)
            circuit, seen = probe["setup"][0]["deploy_circuit"], probe["observed"]
            cells, schedule, t = _Snapshot(circuit, seen["cells_at_start"][0], recording["palette"]).cells, [], 0
            for s in probe["steps"]:
                schedule += [{"tick": t + 1, "port": k, "value": v} for k, v in s.get("inputs", {}).items()]
                t += s.get("each_tick_cells", 0)
            for t, change in enumerate(seen["changes"], 1):
                cells.update({tuple(map(int, k.split(","))): recording["palette"][n] for k, n in change.items()})
                eng = self.engine.simulate(circuit, ticks=t, schedule=[s for s in schedule if s["tick"] <= t], silent_inputs=True, version=self.version)["final_circuit"]
                game = {at: _parse_state(text) for at, text in ({tuple(b["pos"]): "air" for b in (*circuit["blocks"], *eng["blocks"])} | cells).items()}
                bad = fuzz.compare_states(eng["blocks"], {at: (s["name"], s["properties"]) for at, s in game.items()})
                # While a piston comes back the game calls its base a moving piston.
                bad = [b for b in bad if (b["rs"]["name"], b["mc"]["name"]) != ("piston", "moving_piston")]
                with self.subTest(name, tick=t):
                    self.assertEqual(bad, [])
                    if "cart" in seen:
                        self.assertTrack([eng["entities"][0]["pos"]], [seen["cart"][t][0]])
                ticks += 1
        self.assertEqual(ticks, 940)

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
                    # The 60 recorded foals jump 0.644 on average, 4.5 errors low. 120 more (`test_foal_jump`) do not repeat that, and the code treats jump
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

    # ---------------------------------------------------------------------------------------------- other animals

    def _pair(self, kinds: Tuple[str, str], most: int = 130, seed: int = 0, each: Sequence[Dict[str, Any]] = ({}, {})) -> Tuple[Optional[int], Dict[str, Any]]:
        """Like `_breed`, for animals with plain attributes; an egg, spawn or pregnancy also counts as the birth."""
        pair = [_mob(i + 1, kind, [x, 0, 0.5], in_love_ticks=600, **fields) for i, (kind, x, fields) in enumerate(zip(kinds, (-0.5, 1.5), each))]
        with self.world([], pair, size=5, seed=seed) as tl:
            for tick in range(1, most + 1):
                state = tl.step(1)
                if any(self.find(state, n).get("breed_cooldown") for n in (1, 2)):
                    return tick, state
        return None, state

    @staticmethod
    def _babies(state: Dict[str, Any]) -> List[Dict[str, Any]]:
        return [e for e in state["entities"] if e["type"] == "mob" and e.get("baby")]

    def test_every_animal_breeds(self) -> None:
        by_goal = ("cow", "mooshroom", "pig", "sheep", "chicken", "rabbit", "wolf", "cat", "ocelot", "fox", "bee", "strider", "turtle", "llama")
        by_brain = ("goat", "hoglin", "axolotl", "frog", "armadillo", "sniffer")
        for kind in by_goal + by_brain:
            game = [self.seen(f"breed_{kind}_{n}") for n in range(5)]
            tick, state = self._pair((kind, kind), each=[{"tamed": True}] * 2 if kind in ("wolf", "cat", "llama") else ({}, {}))
            with self.subTest(kind):
                if kind in by_goal:
                    self.assertEqual({tick}, {o["birth_tick"] for o in game})
                else:
                    self.assertTrue(all(61 <= t <= 129 for t in (tick, *(o["birth_tick"] for o in game))))
                health = {o["child_Health"] for o in game if o.get("child_Health") is not None}
                self.assertEqual({e["health"] for e in self._babies(state)}, health)
                self.assertEqual([e["mob"] for e in self._babies(state)], [kind] * len(health))
        # How far they walk: a path ends one block short of the other animal.
        for kind, seen in (("fox", "a_Pos"), ("cat", "a_Pos"), ("strider", "a_Pos"), ("llama", "a_Pos"), ("wolf", "b_Pos")):
            state = self._pair((kind, kind), each=[{"tamed": True}] * 2)[1]
            mine = self.find(state, 1 if seen == "a_Pos" else 2)["pos"][0]
            with self.subTest(walks=kind):
                self.assertLess(min(abs(self.seen(f"breed_{kind}_{n}")[seen][0] - mine) for n in range(5)), 0.05)

    def test_trader_llama_waits_for_the_llama(self) -> None:
        for kinds in (("trader_llama", "llama"), ("llama", "trader_llama")):
            tick, state = self._pair(kinds, each=[{"tamed": True, "llama_strength": 3}] * 2)
            with self.subTest(kinds):
                game = [p["observed"] for p in self.named("breed_" + "_".join(kinds))]
                self.assertIn(tick, {o["birth_tick"] for o in game})
                self.assertEqual({(o["children_llama"], o["children_trader_llama"]) for o in game}, {(1, False)})
                self.assertEqual([e["mob"] for e in self._babies(state)], ["llama"])
                self.assertAlmostEqual(self.find(state, 1 + kinds.index("trader_llama"))["pos"][0], (-0.5, 1.5)[kinds.index("trader_llama")])

    def test_lamb_colours(self) -> None:
        dyes = "white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black".split()
        for pair, mixed in ((("white", "black"), {"gray"}), (("red", "yellow"), {"orange"}), (("blue", "white"), {"light_blue"}), (("green", "red"), {"green", "red"})):
            game = {dyes[p["observed"]["child_Color"]] for p in self.named("breed_sheep_colour_" + "_".join(pair))}
            ours = {self._babies(self._pair(("sheep", "sheep"), seed=n, each=[{"sheep_color": dyes.index(c)} for c in pair])[1])[0].get("sheep_color", 0) for n in range(8)}
            with self.subTest(pair):
                self.assertEqual(game, mixed)
                self.assertEqual({dyes[n] for n in ours}, mixed)

    def test_cria_strength(self) -> None:
        game = [p["observed"]["child_Strength"] for p in self.named("breed_llama_strength_")]
        ours = [self._babies(self._pair(("llama", "llama"), seed=n, each=[{"tamed": True, "llama_strength": s} for s in (5, 2)])[1])[0]["llama_strength"] for n in range(40)]
        for source, values in (("engine", ours), ("game", game)):
            with self.subTest(source):
                self.assertEqual(set(values), {1, 2, 3, 4, 5})
                self.assertAlmostEqual(sum(values) / 40, 3, delta=4 * 2**0.5 / 40**0.5)

    def test_foal_jump(self) -> None:
        game = [p["observed"]["child_jump_strength"] for p in self.named("foal_jump_")]
        self.assertEqual(len(game), 120)
        self.assertTrue(all(0.4 <= v <= 1.0 for v in game))
        self.assertAlmostEqual(sum(game) / 120, 0.7, delta=4 * 0.58 / 6 / 120**0.5)

    def test_feeding(self) -> None:
        for name, kind, fields in (("cow_wheat", "cow", {}), ("pig_carrot", "pig", {}), ("chicken_wheat_seeds", "chicken", {}), ("rabbit_dandelion", "rabbit", {}),
                                   ("llama_hay_block", "llama", {"tamed": True, "health": 53.0}), ("llama_wheat", "llama", {"tamed": True, "health": 20.0}),
                                   ("llama_hurt_hay_block", "llama", {"tamed": True, "health": 20.0})):
            game = self.seen("feed_" + name)
            with self.subTest(name), self.world([], [_mob(1, kind, [0.5, 0, 0.5], no_ai=True, **({"max_health": 53.0} if kind == "llama" else {}), **fields)]) as tl:
                for n in (1, 2):
                    tl.feed_mob(1, name.split("_", 1)[1].replace("hurt_", ""))
                    mob = self.find(tl.state(), 1)
                    self.assertEqual((mob.get("in_love_ticks", 0), mob["health"]), (game[f"InLove_after_{n}"], game[f"Health_after_{n}"]))
                    if kind == "llama":
                        self.assertEqual(mob.get("temper", 0), game[f"Temper_after_{n}"])
        calf, age = self.seen("feed_baby_cow_wheat"), 0
        with self.world([], [_mob(1, "cow", [0.5, 0, 0.5], no_ai=True, baby=True)]) as tl:
            for n in (1, 2):
                tl.feed_mob(1, "wheat")
                age = self.find(tl.state(), 1)["baby_grow_ticks"]
                self.assertEqual(age - 24000, calf[f"Age_after_{n}"])

    def test_tadpoles(self) -> None:
        for start in (0, 6000, 12000, 20000, 23900, 23995):
            with self.subTest(start), self.world([{"type": "water", "pos": [0, 0, 0]}], [_mob(1, "tadpole", [0.5, 0.2, 0.5], no_ai=True, tadpole_age=start)]) as tl:
                for n in (1, 2, 3):
                    tl.feed_mob(1, "slime_ball")
                    self.assertEqual(self.find(tl.state(), 1)["tadpole_age"], self.seen(f"tadpole_slimeball_at_{start}")[f"Age_after_{n}"])

    def test_llama_chest_slots(self) -> None:
        for strength in range(1, 6):
            with self.subTest(strength), self.world([], [_mob(1, "llama", [0.5, 0, 0.5], no_ai=True, tamed=True, llama_strength=strength)]) as tl:
                chest = tl.mount_action(1, "equip_chest")
                self.assertEqual(chest["chest_slots"], self.seen(f"llama_chest_{strength}")["slots"])

    def test_trader_llama_leaves(self) -> None:
        for probe, llama, other in (("free", 30, None), ("tamed", 30, None), ("leashed_to_trader", 30, "wandering_trader"), ("leashed_to_pig", 30, "pig")):
            game = self.seen("llama_despawn_" + probe)["DespawnDelay"]
            mobs = [_mob(1, "trader_llama", [0.5, 0, 0.5], trader_despawn_ticks=llama, tamed=probe == "tamed", **({"leash_holder": 2} if other else {}))]
            if other:
                mobs.insert(0, _mob(2, other, [2.5, 0, 0.5], no_ai=True, **({"trader_despawn_ticks": 20} if other != "pig" else {})))
            with self.subTest(probe), self.world([], mobs, size=4) as tl:
                seen = [self.find(tl.step(1), 1) for _ in game]
                self.assertEqual([m and m["trader_despawn_ticks"] for m in seen], game)

    def test_llama_spits_at_wolves(self) -> None:
        game = [p["observed"] for p in self.named("llama_spit_wolf_")]
        first, gaps = [], set()
        for o in game:
            hits = [t for t, (a, b) in enumerate(zip([False, *o["spit"]], o["spit"])) if b and not a]
            first += hits[:1]
            gaps |= {b - a for a, b in zip(hits, hits[1:])}
        self.assertEqual(gaps, {40})
        for seed in range(6):
            with self.subTest(seed=seed), self.world([], [_mob(1, "trader_llama", [0.5, 0, 0.5], llama_strength=3), _mob(2, "wolf", [3.5, 0, 0.5], no_ai=True)], seed=seed, size=5) as tl:
                shots, seen, health = [], set(), []
                for t in range(200):
                    state = tl.step(1)
                    new = {e["id"] for e in state["entities"] if e["type"] == "llama_spit"} - seen
                    seen |= new
                    shots += [t] * len(new)
                    health.append(self.find(state, 2)["health"])
                self.assertTrue(min(first) <= shots[0] <= 140, shots)
                self.assertEqual({b - a for a, b in zip(shots, shots[1:])}, {40})
                self.assertEqual({a - b for a, b in zip(health, health[1:])}, {0, 1})

    # ---------------------------------------------------------------------------------------------- bats, bulbs, enchanting

    def test_hanging_bats(self) -> None:
        for d in (20, 5, 3):
            game = {tuple(p["observed"]["BatFlags"][:20]) for p in self.named(f"bat_hanging_player_{d}_")}
            with self.subTest(distance=d), self.world([{"type": "solid", "pos": [0, 4, 0]}], [_mob(1, "bat", [0.5, 3.1, 0.5])], player_pos=[d + 0.5, 3.1, 0.5]) as tl:
                seen = [0 if self.find(tl.step(1), 1).get("bat_flying") else 1 for _ in range(20)]
                self.assertEqual({tuple(seen)}, game)
        with self.world([{"type": "solid", "pos": [0, 4, 0]}], [_mob(1, "bat", [0.5, 3.1, 0.5])]) as tl:
            self.assertFalse(self.find(tl.step(5), 1).get("bat_flying"))
            tl.edit_at(5, {"type": "set_block", "pos": [0, 4, 0], "block": {"type": "air"}})
            self.assertTrue(self.find(tl.step(1), 1)["bat_flying"])
        self.assertEqual({p["observed"]["BatFlags"][0] for p in self.named("bat_hanging_block_removed")}, {0})

    def test_bats_press_nothing(self) -> None:
        for kind, mob in (("bat_flying", "bat"), ("pig_control", "pig")):
            game = self.seen("bat_on_pressure_plate_" + kind)["powered"]
            extra = {"bat_flying": True} if mob == "bat" else {}
            with self.subTest(kind), self.world([{"type": "oak_pressure_plate", "pos": [0, 0, 0]}], [_mob(1, mob, [0.5, 0.1, 0.5], **extra)]) as tl:
                pressed = []
                for _ in range(5):
                    plate = next(b for b in tl.step(1)["blocks"] if b["pos"] == [0, 0, 0])
                    pressed.append(bool(plate.get("powered") or plate.get("power")))
                self.assertEqual(pressed, [bool(v) for v in game[:5]])

    def test_fall(self) -> None:
        game = self.seen("bat_fall_pig_control")
        with self.world([], [_mob(1, "pig", [0.5, 10, 0.5])]) as tl:
            states = [self.find(tl.step(1), 1) for _ in range(22)]
        self.assertTrack([e["pos"] for e in states], game["Pos"][:22])
        self.assertEqual(states[-1]["health"], game["Health"][21])

    def test_enchanting_table(self) -> None:
        for probe in self.named("enchant_"):
            o = probe["observed"]
            with self.subTest(probe["name"], item=o["item"], shelves=o["shelves"]):
                offers = self.engine.enchanting_offers(o["item"], xp_seed=o["XpSeed"], bookshelves=o["shelves"], version=self.version)["offers"]
                clues = [(f["clue"] or {"id": None, "level": -1}) for f in offers]
                renamed = {"minecraft:sweeping": "minecraft:sweeping_edge"}  # until 1.20.4
                self.assertEqual([[f["level"], c["id"] and "minecraft:" + c["id"], c["level"]] for f, c in zip(offers, clues)], [[n or 0, renamed.get(i, i), level] for n, i, level in o["offers"]])
                result = o["result"] or {}
                levels = (result.get("minecraft:enchantments") or result.get("minecraft:stored_enchantments") or {}).get("levels")
                old = result.get("Enchantments") or result.get("StoredEnchantments") or []  # before 1.20.5
                levels = levels or {OLD_NUMBERS.get(e["id"]) or renamed.get(e["id"], e["id"]): e["lvl"] for e in old}
                if levels:
                    self.assertEqual({"minecraft:" + e["id"]: e["level"] for e in offers[o["clicked"] - 1]["enchants"]}, levels)

    def test_bell_reveals_raiders(self) -> None:
        for probe in self.named("bell_"):
            glow = probe["observed"]
            raiders = [_mob(n + 1, "pillager", [int(k[5:]) + 0.5, 0, 0.5], no_ai=True) for n, k in enumerate(glow)]
            bell = {"type": "bell", "pos": [0, 0, 0], "props": {"attachment": "floor", "facing": "north"}}
            with self.subTest(probe["name"]), self.world([bell], raiders) as tl:
                tl.ring_bell((0, 0, 0))
                seen: Dict[int, int] = {}
                for t in range(60):
                    for e in tl.step(1)["entities"]:
                        if e.get("glowing_ticks"):
                            seen.setdefault(e["id"], t)
                first = {n + 1: next((t for t, v in enumerate(ticks) if v), None) for n, ticks in enumerate(glow.values())}
                self.assertEqual(seen, {n: t for n, t in first.items() if t is not None})

    def test_anvil_prior_work(self) -> None:
        for probe in self.named("anvil_repair_cost_"):
            left, right = map(int, probe["name"].split("_")[3:])
            sword, book = ({"item": i, "repair_cost": n} for i, n in (("diamond_sword", left), ("enchanted_book", right)))
            with self.subTest(probe["name"]), self.world([{"type": "anvil", "pos": [0, 0, 0]}]) as tl:
                out = tl.use_anvil((0, 0, 0), sword, {**book, "enchants": [{"id": "sharpness", "level": 1}]})
                want = probe["observed"]
                self.assertEqual((100 - out["xp_level_cost"], out["new_repair_cost"]), (want["levels_left"], want["sword"]["minecraft:repair_cost"]))

    # ---------------------------------------------------------------------------------------------- camels

    def test_camel_getting_up_holds_it(self) -> None:
        for probe in self.named("camel_standing_up_holds_it"):
            game = [p[0] for p in probe["observed"]["Pos"]]
            pair = [_mob(1, "camel", [-3.5, 0, 0.5], camel_pose_ticks=52, in_love_ticks=600),
                    _mob(2, "camel", [3.5, 0, 0.5], no_ai=True, in_love_ticks=600)]
            with self.subTest(probe["name"]), self.world([], pair, size=6) as tl:
                seen = [self.find(tl.step(1), 1)["pos"][0] for _ in game]
                first = [next(t for t, x in enumerate(xs, 1) if x != -3.5) for xs in (seen, game)]
                # The partner is looked for every 20 ticks, so the walk may start that much later.
                self.assertEqual(first[1], 52)
                self.assertTrue(52 <= first[0] <= 72, first)

    def test_hurt_camel_stands_at_once(self) -> None:
        game = self.seen("camel_sitting_hurt_stands_up")
        # `standUpInstantly`: the pose change counts as 52 ticks old, one more than it takes.
        self.assertEqual(game["game_time_after_damage"] - game["LastPoseTick_after_damage"], 53)
        with self.world([], [_mob(1, "camel", [0.5, 0, 0.5], camel_sitting=True)]) as tl:
            tl.step(5)
            tl.damage_mob(1, 1.0)
            camel = self.find(tl.step(1), 1)
        self.assertFalse(camel.get("camel_sitting") or camel.get("camel_pose_ticks"))

    def test_idle_camel_changes_pose(self) -> None:
        o = self.seen("camel_idle_sitting")
        times = [abs(t) for t in o["pose_changes"][1:]]
        game = [b - a for a, b in zip(times, times[1:])]
        gaps: List[int] = []
        for seed in range(4):
            with self.world([], [_mob(1, "camel", [0.5, 0, 0.5])], seed=seed) as tl:
                sits, last = False, None
                for t in range(6000):
                    now = bool(self.find(tl.step(1), 1).get("camel_sitting"))
                    if now != sits:
                        gaps += [t - last] if last is not None else []
                        sits, last = now, t
        self.assertEqual(min(game), 400)
        self.assertGreaterEqual(min(gaps), 400)
        self.assertLess(abs(sum(gaps) / len(gaps) - sum(game) / len(game)), 45)

    # ---------------------------------------------------------------------------------------------- conduits

    @staticmethod
    def _conduit(probe: Dict[str, Any]) -> List[Block]:
        """The recorded frame, water and glass around a conduit at (0, 6, 0)."""
        cells: Dict[Tuple[int, int, int], Block] = {}
        for cmd in probe["setup"]:
            word, *rest = cmd.split()
            if word == "fill":
                a, b = ([int(v[1:] or 0) for v in rest[i:i + 3]] for i in (0, 3))
                kind = rest[6]
                spots = [(x, y, z) for x in range(a[0], b[0] + 1) for y in range(a[1], b[1] + 1) for z in range(a[2], b[2] + 1)]
            elif word == "setblock":
                spots, kind = [tuple(int(v[1:] or 0) for v in rest[:3])], rest[3]
            else:
                continue
            for p in spots:
                block = {"type": "water", "level": 0} if kind == "water" else {"type": "glass"} if kind == "glass" else {"type": kind}
                cells[p] = {**block, "pos": list(p)}
        return list(cells.values())

    def test_conduit_power_reach_and_countdown(self) -> None:
        for probe in self.named("conduit_power_frame_"):
            o, distance = probe["observed"], int(probe["name"].rsplit("_", 1)[1])
            want = o["conduit_power"]
            with self.subTest(probe["name"]), self.world(self._conduit(probe), player_pos=[distance + 0.5, 6, 0.5]) as tl:
                seen = []
                for _ in range(120):
                    fx = tl.step(1).get("active_effects") or []
                    seen.append(next((e["ticks_left"] for e in fx if e["kind"] == "conduit_power"), None))
                # Both beat every 40 ticks of the world clock; only the phase differs.
                start = [next((t for t, v in enumerate(track) if v), None) for track in (seen, want)]
                self.assertEqual(start[0] is None, start[1] is None)
                if start[1] is not None:
                    self.assertEqual(o["game_time"][start[1]] % 40, 0)
                    n = len(want) - start[1]
                    self.assertEqual(seen[start[0]:start[0] + n], want[start[1]:])

    def test_conduit_hits_drowned(self) -> None:
        for probe in self.named("conduit_hits_drowned_frame_"):
            o = probe["observed"]
            victim = _mob(1, "drowned", [3.5, 6, 3.5], health=1000, max_health=1000, no_ai=True)
            with self.subTest(probe["name"]), self.world(self._conduit(probe), [victim]) as tl:
                seen = [self.find(tl.step(1), 1)["health"] for _ in range(240)]
            hits = [[t for t, (a, b) in enumerate(zip(track, track[1:]), 1) if b < a] for track in (seen, o["Health"])]
            self.assertEqual([b - a for a, b in zip(hits[0], hits[0][1:])][:4], [b - a for a, b in zip(hits[1], hits[1][1:])])
            self.assertEqual(bool(hits[0]), bool(hits[1]))
            if hits[0]:
                self.assertEqual({o["game_time"][t] % 40 for t in hits[1]}, {0})
                self.assertEqual(seen[hits[0][0] - 1] - seen[hits[0][0]], 4.0)

    # ---------------------------------------------------------------------------------------------- anvil wear

    def assertSameRate(self, a: int, n: int, b: int, m: int) -> None:
        """Two counts of the same dice: no more than 3.5 standard errors apart."""
        p = (a + b) / (n + m)
        self.assertLessEqual(abs(a / n - b / m), 3.5 * (p * (1 - p) * (1 / n + 1 / m)) ** 0.5 + 1e-9, (a, n, b, m))

    def test_falling_anvil_wear(self) -> None:
        for height in (3, 10, 20):
            game = self.seen(f"anvil_wear_{height:02d}")["counts"]
            spots = [(x, z) for x in range(-14, 15, 2) for z in range(-9, 10, 2)]
            with self.subTest(height), self.world([{"type": "anvil", "pos": [x, height, z]} for x, z in spots], size=15) as tl:
                kinds = [b["type"] for b in tl.step(80)["blocks"] if b["pos"][1] == 0]
            self.assertEqual(len(kinds), len(spots))
            self.assertEqual(game["damaged_anvil"] + game["air"] + kinds.count("damaged_anvil"), 0)
            self.assertSameRate(kinds.count("chipped_anvil"), len(kinds), game["chipped_anvil"], 60)

    def test_anvil_wear_per_use(self) -> None:
        game = self.seen("anvil_wear_per_use")["counts"]
        chipped, uses = 0, 400
        with self.world([{"type": "anvil", "pos": [x, 0, z]} for x in range(-10, 10) for z in range(-10, 10)], size=10) as tl:
            for n in range(uses):
                chipped += tl.use_anvil((n % 20 - 10, 0, n // 20 - 10), {"item": "stick"}, rename="probe")["anvil_block_after"] == "chipped_anvil"
        self.assertSameRate(chipped, uses, game["chipped_anvil"], sum(game.values()))

    # ---------------------------------------------------------------------------------------------- pets and traders

    def _pet(self, kind: str, distance: float, ticks: int, walk: float = 0.0, seed: int = 0, blocks: Sequence[Block] = (), **fields: Any) -> List[Any]:
        """Where a pet stands on each tick while its owner is `distance` blocks east of it and walks on by `walk` blocks a tick."""
        tame = {"parrot_tamed": True} if kind == "parrot" else {"tamed": True}
        owner = [distance + 0.5, 0.0, 0.5]
        with self.world(blocks, [_mob(1, kind, [0.5, 0, 0.5], owner="player", **tame, **fields)], size=max(12, math.ceil(distance) + 5), seed=seed, player_pos=owner) as tl:
            out = []
            for _ in range(ticks):
                if walk:
                    owner = [owner[0] + walk, 0.0, 0.5]
                    tl.set_environment(player_pos=owner)
                out.append(self.find(tl.step(1), 1)["pos"])
        return out

    def test_pets_walk_to_their_owner(self) -> None:
        for kind, far in (("wolf", 10.1), ("wolf", 11), ("wolf", 11.9), ("cat", 10.1), ("cat", 11), ("cat", 11.9), ("parrot", 6), ("parrot", 9), ("parrot", 11)):
            tracks = [p["observed"]["Pos"] for p in self.named(f"pet_follow_{kind}_{far}_")]
            ours = self._pet(kind, far, 60)
            with self.subTest(kind, far=far):
                apart = [max(abs((at[0] - t[0][0]) - (b[0] - ours[0][0])) for at, b in zip(t[:30], ours)) for t in tracks]
                self.assertLess(min(apart), 0.15 if kind == "parrot" else 0.04)  # a summoned wolf or cat misses one step on its second tick
        for kind, near in (("wolf", 9.9), ("cat", 9.9), ("parrot", 4)):
            with self.subTest(kind, near=near):
                self.assertEqual({tuple(p) for p in self._pet(kind, near, 60)}, {(0.5, 0, 0.5)})
                self.assertTrue(any(p["observed"]["Pos"][0] == p["observed"]["Pos"][59] for p in self.named(f"pet_follow_{kind}_{near}_")))

    def test_pets_teleport_to_their_owner(self) -> None:
        for kind in ("wolf", "cat", "parrot"):
            game = [p["observed"] for p in self.probes.values() if p["name"].startswith(f"pet_teleport_{kind}_") and "teleport_tick" in p["observed"]
                    and p["name"].rsplit("_", 1)[0] == f"pet_teleport_{kind}"]
            ours = [next((t, [math.floor(a) - b for a, b in zip(at, (20, 0, 0))]) for t, at in enumerate(self._pet(kind, 20, 4, seed=n), 1) if at[0] > 10) for n in range(24)]
            with self.subTest(kind):
                self.assertEqual(len(game), 40)
                for tick, (x, y, z) in (*((o["teleport_tick"], o["landing_offset"]) for o in game), *ours):
                    self.assertTrue(1 <= tick <= 3 and y == 0 and max(abs(x), abs(z)) in (2, 3), (tick, x, y, z))
                self.assertGreater(len({tuple(at) for _, at in ours}), 8)
        for kind in ("wolf", "cat", "parrot"):
            with self.subTest(kind, sits=True):
                self.assertTrue(all(len({tuple(at) for at in p["observed"]["Pos"]}) == 1 for p in self.named(f"pet_sitting_{kind}")))
                self.assertEqual({tuple(at) for at in self._pet(kind, 20, 30, pet_sitting=True)}, {(0.5, 0, 0.5)})

    def test_pets_walk_behind_their_owner(self) -> None:
        for kind, band in (("wolf", (10, 50)), ("cat", (10, 50)), ("parrot", (10, 35))):
            game = [next(t for t, (a, b) in enumerate(zip(o, o[1:]), 2) if abs(a[0] - b[0]) > 0.02) for o in (p["observed"]["Pos"] for p in self.named(f"pet_walk_{kind}"))]
            track = self._pet(kind, 2, 60, walk=0.2)
            with self.subTest(kind, game=game):
                self.assertTrue(all(band[0] <= t <= band[1] for t in (*game, next(t for t, at in enumerate(track, 1) if at[0] > 0.52))))

    def test_pets_without_their_owner(self) -> None:
        for kind in ("wolf", "cat"):
            game = self.seen(f"breed_{kind}_owner_offline")
            self.assertIsNone(game["birth_tick"])
            tick, state = self._pair((kind, kind), most=250, each=[{"tamed": True, "owner_offline": True}] * 2)
            with self.subTest(kind):
                self.assertIsNone(tick)
                for eid, side in ((1, "a"), (2, "b")):
                    pet = self.find(state, eid)
                    self.assertEqual(pet["in_love_ticks"], game[side + "_InLove"])
                    self.assertTrack([pet["pos"]], [game[side + "_Pos"]])

    def test_traders_that_come_by_themselves(self) -> None:
        spawns = self.seen("trader_natural_llamas")["spawns"]

        def check(trader: Sequence[float], stay: int, llamas: Sequence[Dict[str, Any]], player: Sequence[float]) -> None:
            self.assertEqual(stay, 47_999)
            self.assertEqual(len(llamas), 2)
            self.assertTrue(all(-48 <= trader[i] - 0.5 - player[i] < 48 for i in (0, 2)))
            for m in llamas:
                self.assertTrue(all(-4 <= m["pos"][i] - trader[i] < 4 for i in (0, 2)), m)
                self.assertEqual((m["pos"][1], m["stay"], m["speed"], m["jump"]), (trader[1], 47_998, 0.175, 0.5))
                self.assertTrue(1 <= m["strength"] <= 5 and 0 <= m["variant"] <= 3 and 15 <= m["hp"] <= 30)

        for s in spawns:
            check(s["trader_Pos"], s["trader_DespawnDelay"], [
                {"pos": m["Pos"], "stay": m["DespawnDelay"], "speed": round(m["movement_speed"], 6), "jump": m["jump_strength"],
                 "strength": m["Strength"], "variant": m["Variant"], "hp": m["Health"]} for m in s["llamas"]], (0, 0, 0))
        for seed in range(6):
            with self.subTest(seed), self.world(size=52, seed=seed, player_pos=[0.5, 0, 0.5]) as tl:
                came = tl.spawn_trader()
                state = tl.step(1)
                trader, *llamas = (self.find(state, n) for n in (came["trader_id"], *came["llama_ids"]))
                self.assertEqual({m["leash_holder"] for m in llamas}, {came["trader_id"]})
                check(trader["pos"], trader["trader_despawn_ticks"], [
                    {"pos": [round(v * 2) / 2 for v in m["pos"]], "stay": m["trader_despawn_ticks"], "speed": 0.175, "jump": 0.5,
                     "strength": m["llama_strength"], "variant": m.get("llama_variant", 0), "hp": m["health"]} for m in llamas], (0, 0, 0))


if __name__ == "__main__":
    unittest.main()
