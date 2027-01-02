"""Replay what other real Java versions did through the engine, each with its own version profile. No Minecraft is needed.

Every class below runs the same tests on one `live_golden/versions_<version>.json`, made by `examples/live_parity_versions.py`.
Tests that only read the recording say what the game did; where the game rolls dice, both must stay inside what it can give.
"""

from __future__ import annotations

import unittest
from typing import Any, Dict, List, Sequence

import test_live_golden as base

# These tests of Java 1.21.4 need nothing that only its recordings have.
SAME_TEST = ("test_enchanting_table", "test_conduit_hits_drowned", "test_camel_getting_up_holds_it", "test_hurt_camel_stands_at_once")
# Recorded circuits that the engine plays differently, and why.
DIFFERENT = {"fuzz_dynamic_5014": base.PLACED, "fuzz_hoppers_5010": base.PLACED, "fuzz_sticky_5018": base.PLACED}
# The command that filled the hopper woke no comparator, so the one behind it stays dark in the recording.
DIFFERENT_1_16 = {"fuzz_hoppers_5004": base.PLACED}
# The circuit does not say which block the iron trapdoor hangs on. Before 1.9 it fell off, if there was none on that side.
NO_HINGE = "the trapdoor hung on nothing when it was placed"
DIFFERENT_1_8 = {**DIFFERENT_1_16, **dict.fromkeys([f"fuzz_dynamic_{n}" for n in (5002, 5003, 5013, 5014, 5019, 5023, 5024)], NO_HINGE)}
# Not in the engine: nautiluses, pandas, and the looks that cows, pigs, chickens, cats and wolves got over time.
NOT_MODELLED = ("nautilus", "panda")
BY_BRAIN = ("goat", "hoglin", "axolotl", "frog", "armadillo", "sniffer", "camel")
STEEDS = ("donkey", "horse_donkey", "camel")


class _Version(base.LiveGoldenTests):
    game = ""
    different: Dict[str, str] = DIFFERENT
    least_circuits, least_kinds = 35, 23
    by_goal, by_brain = (58, 59), (61, 129)  # ticks until the young one comes
    pets = {"wolf": 0.04, "cat": 0.04, "parrot": 0.15}  # how far apart the game and the engine may be on the way
    pets_walk_from_afar = False

    @classmethod
    def setUpClass(cls) -> None:
        super().setUpClass()
        cls.probes = {p["name"]: p for p in cls.files["versions_" + cls.game]["probes"]}

    def many(self, prefix: str) -> List[Dict[str, Any]]:
        return [p["observed"] for p in self.named(prefix)]

    def test_circuits(self) -> None:
        self.assertGreaterEqual(self.replay_circuits("versions_" + self.game, "fuzz_", self.different), self.least_circuits)

    def test_breeding(self) -> None:
        kinds = sorted({n[6:-2] for n in self.probes if n.startswith("breed_") and n[-2] == "_" and "colour" not in n} - {*NOT_MODELLED})
        self.assertGreaterEqual(len(kinds), self.least_kinds)
        for name in kinds:
            game = self.many(f"breed_{name}_")[:3] if name not in ("horse", "llama") else [self.seen(f"breed_{name}_{n}") for n in range(3)]
            pair = {"trader_llama_llama": ("trader_llama", "llama"), "llama_trader_llama": ("llama", "trader_llama"), "horse_donkey": ("horse", "donkey")}.get(name, (name, name))
            child = {"horse_donkey": "mule"}.get(name, "llama" if "llama" in name else name)
            tame = {"tamed": True, "llama_strength": 3} if "llama" in name else {"tamed": True} if name in ("wolf", "cat") else {}
            tick, state = self._breed(pair) if name in STEEDS else self._pair(pair, each=[tame] * 2)
            with self.subTest(name):
                low, high = self.by_brain if name in BY_BRAIN else self.by_goal
                self.assertTrue(all(low <= t <= high for t in (tick, *(o["birth_tick"] for o in game))), (tick, game))
                babies = self._babies(state)
                seen = {o["child_Health"] for o in game if o.get("child_Health") is not None and name not in STEEDS[:2]}
                if name not in ("turtle", "frog", "sniffer"):  # those leave eggs or spawn
                    self.assertEqual([e["mob"] for e in babies], [child])
                if seen and "llama" not in name:
                    self.assertEqual({e["health"] for e in babies}, seen)

    def test_foals(self) -> None:
        game = self.many("breed_horse_")
        game = [o for o in game if o.get("child_Variant") is not None]
        self.assertEqual(len(game), 40)
        for field, mean, low, high, spread in (("child_max_health", 24, 15, 30, 16.5), ("child_movement_speed", 0.225, 0.1125, 0.3375, 0.2175),
                                               ("child_jump_strength", 0.7, 0.4, 1.0, 0.58)):
            values = [o[field] for o in game]
            with self.subTest(field):  # the same rolls as in test_foal_stats, which checks the engine
                self.assertTrue(all(low <= v <= high for v in values))
                self.assertAlmostEqual(sum(values) / 40, mean, delta=4 * spread / 6 / 40**0.5)

    def test_crias_and_lambs(self) -> None:
        strengths = [o["child_Strength"] for o in self.many("breed_llama_strength_")]
        self.assertTrue(len(strengths) == 20 and set(strengths) <= {1, 2, 3, 4, 5} and abs(sum(strengths) / 20 - 3) < 4 * 2**0.5 / 20**0.5)
        for pair, mixed in ((("white", "black"), {7}), (("green", "red"), {13, 14})):
            ours = {self._babies(self._pair(("sheep", "sheep"), seed=n, each=[{"sheep_color": c} for c in {7: (0, 15)}.get(min(mixed), (13, 14))])[1])[0].get("sheep_color", 0) for n in range(8)}
            with self.subTest(pair):
                self.assertEqual(ours, mixed)
                self.assertLessEqual({o["child_Color"] for o in self.many("breed_sheep_colour_" + "_".join(pair))}, mixed)

    def test_trader_offers_of_this_version(self) -> None:
        names = {"potion": ("water_bottle", "long_invisibility_potion")}

        def line(item: str, n: int, other: str, m: int, uses: int) -> Any:
            return item, n, other, 0 if item == "iron_pickaxe" else m, uses  # the pickaxe costs more with a better enchantment

        ours, sizes = set(), set()
        for seed in range(150):
            with self.world([], [base._mob(1, "wandering_trader", [0.5, 0, 0.5])], seed=seed) as tl:
                tl.step(1)
                offers = tl.trader_offers(1)["offers"]
            sizes.add(len(offers))
            ours |= {line(o["sell"]["item"], o["sell"]["count"], o["buy"]["item"], o["buy"]["count"], o["max_uses"]) for o in offers}
        count = lambda stack: stack.get("count", stack.get("Count"))
        for o in self.many("summoned_trader_"):
            self.assertEqual({len(o["Recipes"])}, sizes)
            for r in o["Recipes"]:
                sell, buy = r["sell"]["id"][10:], r["buy"]["id"][10:]
                same = {line(s, count(r["sell"]), b, count(r["buy"]), r.get("maxUses", 4)) for s in names.get(sell, (sell,)) for b in names.get(buy, (buy,))}
                with self.subTest(sell=sell, buy=buy):
                    self.assertTrue(same & ours, same)

    def test_trader_that_came_by_itself(self) -> None:
        for s in self.seen("trader_natural_llamas")["spawns"]:
            self.assertEqual(len(s["llamas"]), 2)
            for m in s["llamas"]:
                self.assertEqual(s["trader_DespawnDelay"] - m["DespawnDelay"], 1)
                self.assertEqual((round(m["movement_speed"], 6), m["jump_strength"], m["leashed_to_trader"]), (0.175, 0.5, True))
                self.assertTrue(1 <= m["Strength"] <= 5 and 15 <= m["Health"] <= 53)  # 1.20.4 may leave the 53 it had before its own roll

    def test_conduit_reach(self) -> None:
        for probe in self.named("conduit_power_frame_"):
            distance = int(probe["name"].rsplit("_", 1)[1])
            # Effects of players run on while the world is stepped, so only whether the power comes can be compared.
            with self.subTest(probe["name"]), self.world(self._conduit(probe), player_pos=[distance + 0.5, 6, 0.5]) as tl:
                fx = [e["kind"] for _ in range(80) for e in tl.step(1).get("active_effects") or []]
                self.assertEqual("conduit_power" in fx, any(probe["observed"]["conduit_power"]))

    def test_anvils(self) -> None:
        for height in (3, 10, 20):
            game = self.seen(f"anvil_wear_{height:02d}")["counts"]
            spots = [(x, z) for x in range(-14, 15, 2) for z in range(-9, 10, 2)]
            with self.subTest(height), self.world([{"type": "anvil", "pos": [x, height, z]} for x, z in spots], size=15) as tl:
                chipped = sum(b["type"] == "chipped_anvil" for b in tl.step(80)["blocks"] if b["pos"][1] == 0)
                self.assertSameRate(chipped, len(spots), game["chipped_anvil"], 20)
        game = self.seen("anvil_wear_per_use")["counts"]
        self.assertSameRate(48, 400, game["chipped_anvil"], sum(game.values()))  # 12% a use
        for probe in self.named("anvil_repair_cost_"):
            left, right = map(int, probe["name"].split("_")[3:])
            want, sword = probe["observed"], probe["observed"]["sword"]
            with self.subTest(probe["name"]), self.world([{"type": "anvil", "pos": [0, 0, 0]}]) as tl:
                out = tl.use_anvil((0, 0, 0), {"item": "diamond_sword", "repair_cost": left},
                                   {"item": "enchanted_book", "repair_cost": right, "enchants": [{"id": "sharpness", "level": 1}]})
                self.assertEqual((100 - out["xp_level_cost"], out["new_repair_cost"]), (want["levels_left"], sword.get("minecraft:repair_cost", sword.get("RepairCost"))))

    def test_bats(self) -> None:
        for d in (5, 3):
            tracks = [tuple(o["BatFlags"][:20]) for o in self.many(f"bat_hanging_player_{d}_")]
            game = {max(tracks, key=tracks.count)}  # one of them hung up again for a tick, at random
            with self.subTest(d), self.world([{"type": "solid", "pos": [0, 4, 0]}], [base._mob(1, "bat", [0.5, 3.1, 0.5])], player_pos=[d + 0.5, 3.1, 0.5]) as tl:
                self.assertEqual({tuple(0 if self.find(tl.step(1), 1).get("bat_flying") else 1 for _ in range(20))}, game)

    def test_warden(self) -> None:
        warden = base._mob(1, "warden", [0.5, 0, 0.5], health=500, max_health=500)
        with self.world([], [warden, base._mob(2, "pig", [5.5, 0, 0.5], health=1000, max_health=1000)], size=8) as tl:
            tl.step(40)
            tl.damage_mob(2, 1)
            anger = [self.find(tl.step(1), 1).get("warden_anger", 0) for _ in range(45)]
        game = [a or 0 for a in self.seen("warden_hears_hurt_pig")["anger_1"][:45]]
        # It strolls meanwhile, so the sound may reach it a tick earlier.
        self.assertLessEqual(abs(anger.index(35) - game.index(35)), 1)
        self.assertLessEqual(max(abs(a - b) for a, b in zip(anger[6:], game[6:])), 1)
        with self.world([], [warden, base._mob(2, "zombie", [5.5, 0, 0.5], health=1000, max_health=1000)], size=8) as tl:
            tl.step(20)
            tl.damage_mob(1, 1, attacker_id=2)
            self.assertEqual(self.find(tl.step(1), 1)["warden_anger"], self.seen("warden_hit_by_zombie")["anger_1"][0])

    def test_allays_dance(self) -> None:
        allays = self.seen("allay_dance_distance")["allays_after_41"]
        jukebox = {"type": "jukebox", "pos": [0, 0, 0], "props": {"has_record": "true", "record": "music_disc_cat", "playing": "true"}}
        mobs = [base._mob(n, "allay", at) for n, (at, _) in enumerate(allays, 1)]
        with self.world([jukebox], mobs, size=15) as tl:
            state = tl.step(1)
        for n, (at, dances) in enumerate(allays, 1):
            with self.subTest(at=at):
                self.assertEqual(bool(self.find(state, n).get("allay_dancing")), dances)

    def test_conversions_of_this_version(self) -> None:
        tank = lambda fill: [{"type": "glass", "pos": [x, y, z]} for x in (-1, 0, 1) for z in (-1, 0, 1) for y in range(4) if (x, z) != (0, 0)] + [
            {"type": "glass", "pos": [0, 4, 0]}] + [{**fill, "pos": [0, y, 0]} for y in range(4)]
        for mob, to, fill in (("zombie", "drowned", {"type": "water", "level": 0}), ("skeleton", "stray", {"type": "powder_snow"}), ("piglin", "zombified_piglin", None)):
            if mob == "skeleton" and self.game == "1.16.5":
                continue  # powder snow came with 1.17
            with self.subTest(mob), self.world(tank(fill) if fill else [], [base._mob(1, mob, [0.5, 0, 0.5])]) as tl:
                self.assertEqual(self._until(tl, 1, to, 1000), 5 + self.seen(f"{mob}_to_{to}")[f"ticks_to_{to}_after_5"])

    def test_sheep_regrow_late(self) -> None:
        ticks = [t or 8000 for t in self.seen("sheep_regrow")["regrown"]]
        self.assertTrue(len(ticks) == 10 and min(ticks) > 36 and sum(t <= 2000 for t in ticks) >= 3, ticks)

    def test_physics(self) -> None:
        for p in self.named("sand_drop"):
            track: List[Any] = []
            with self.subTest(p["name"]), self.world([{"type": "sand", "pos": [0, int(p["name"][-2:]), 0]}]) as tl:
                for _ in p["observed"]["Pos"]:
                    track.append(next((e["pos"] for e in tl.step(1)["entities"] if e["type"] == "falling_block"), None))
                self.assertTrack(track, p["observed"]["Pos"])
        seen = self.seen("tnt_lit_by_redstone")
        with self.world([{"type": "tnt", "pos": [0, 0, 0]}, {"type": "redstone_block", "pos": [0, -1, 0]}], size=3) as tl:
            first = next(e for e in tl.step(1)["entities"] if e["type"] == "primed_tnt")
        self.assertEqual(first["fuse"], seen["fuse"][0])
        self.assertAlmostEqual(first["pos"][1], seen["Pos"][0][1], places=4)
        rails = [{"type": "rail", "kind": "powered", "axis": "east_west", "powered": True, "pos": [x, 0, 0]} for x in range(-20, 21)]
        rails += [{"type": "redstone_block", "pos": [x, -1, 0]} for x in range(-20, 21)] + [{"type": "solid", "pos": [-21, 0, 0]}]
        for probe, speed in (("minecart_powered_rail_empty", 0.1), ("minecart_powered_rail_from_rest", 0.0)):
            cart = {"id": 1, "type": "minecart", "variant": "rideable", "axis": "east_west", "pos": [-19.5, 0.0625, 0.5], "vel": [speed, 0, 0]}
            seen = self.seen(probe)["Pos"]
            with self.subTest(probe), self.world(rails, [cart], size=22) as tl:
                track = [self.find(tl.step(1), 1)["pos"] for _ in range(len(seen) + 1)]
                # The rails of the second probe got their power one tick before the first reading.
                self.assertTrack(track[:-1] if speed or seen[0] != track[1] else track[1:], seen, 1e-3)

    def test_pets(self) -> None:
        for kind, apart_at_most in self.pets.items():
            near = [o["Pos"] for o in self.many(f"pet_follow_{kind}_11_")]
            ours = self._pet(kind, 11, 30)
            with self.subTest(kind, walks=True):
                apart = [max(abs((at[0] - t[0][0]) - (b[0] - ours[0][0])) for at, b in zip(t, ours)) for t in near]
                self.assertLess(min(apart), apart_at_most)
            with self.subTest(kind, teleports=True):
                start = self._pet(kind, 15, 4)
                self.assertEqual(start[-1][0] < 2, self.pets_walk_from_afar)
                jumped = [any(abs(b[0] - a[0]) > 5 for a, b in zip(o["Pos"], o["Pos"][1:])) or o["Pos"][0][0] - o["owner_Pos"][0] > -4 for o in self.many(f"pet_follow_{kind}_15_")]
                self.assertEqual(set(jumped), {not self.pets_walk_from_afar})


for _name in dir(base.LiveGoldenTests):
    if _name.startswith("test_") and _name not in SAME_TEST and _name not in _Version.__dict__:
        setattr(_Version, _name, None)


class Java1122Tests(_Version):
    game, version = "1.12.2", "java_1_11"
    different, least_circuits, least_kinds = DIFFERENT_1_16, 15, 11
    by_goal = (60, 60)
    pets_walk_from_afar = observers_pulse_when_placed = True
    pets = {"wolf": 0.04, "cat": 0.04, "parrot": 0.17}
    # These came later, or were not recorded on this version.
    test_allays_dance = test_warden = test_camel_getting_up_holds_it = test_hurt_camel_stands_at_once = None
    test_crias_and_lambs = test_trader_that_came_by_itself = test_trader_offers_of_this_version = None
    test_conversions_of_this_version = test_conduit_hits_drowned = test_conduit_reach = None


class Java189Tests(Java1122Tests):
    game, version = "1.8.9", "java_1_8"
    different, least_kinds = DIFFERENT_1_8, 10
    pets = {"wolf": 0.11, "cat": 0.11}  # a mob only turned 30 degrees in a tick, so it set off later; the engine has it face its owner
    observers_pulse_when_placed = False


class Java1165Tests(_Version):
    game, version = "1.16.5", "java_1_16"
    different, least_circuits, least_kinds = DIFFERENT_1_16, 20, 19
    by_goal, by_brain = (60, 60), (61, 320)  # goals are looked at in every tick
    # These came later, or were not recorded on this version.
    test_allays_dance = test_warden = test_camel_getting_up_holds_it = test_hurt_camel_stands_at_once = None
    test_crias_and_lambs = test_trader_that_came_by_itself = None


class Java1204Tests(_Version):
    game, version = "1.20.4", "java_1_18"


class Java1211Tests(_Version):
    game, version = "1.21.1", "java_1_21"


class Java261Tests(_Version):
    game, version = "26.1", "java_26_1"


VERSIONS: Sequence[type] = (Java189Tests, Java1122Tests, Java1165Tests, Java1204Tests, Java1211Tests, Java261Tests)


def load_tests(loader: unittest.TestLoader, tests: unittest.TestSuite, pattern: Any) -> unittest.TestSuite:
    return unittest.TestSuite(loader.loadTestsFromTestCase(c) for c in VERSIONS)


if __name__ == "__main__":
    unittest.main()
