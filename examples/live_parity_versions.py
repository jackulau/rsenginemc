"""Record a smaller set of probes on other Java versions: python/tests/live_golden/versions_<version>.json.

The probes, the rules and the file format are those of live_parity_recorder.py; `dialect` there spells the commands for
each version, and the file holds them as they were really sent. Start the server and the client of that version first:
    python examples/live_parity_versions.py --game-version 1.20.4 --port 25561 --rcon-port 25571 --rcon-password-file path/to/file
"""

from __future__ import annotations

from typing import Any, Callable, Dict, List, Tuple

import live_parity_recorder as R
from live_parity_recorder import ATTRS, BREEDERS, DYES, OWNER, PARENT_A, PARENT_B, TRADER, WARDEN, Lab, PetProbe, Probe, ent, glass_cell

# The engine's version profile for each game version.
PROFILES = {"1.20.4": "java_1_18", "1.21.1": "java_1_21", "1.21.4": "java_1_21_4", "26.1": "java_26_1"}
Probes = List[Dict[str, Any]]


def version_of(lab: Lab) -> Tuple[int, ...]:
    return tuple(map(int, lab.rcon.game_version.split(".")))


def breeding(lab: Lab) -> Probes:
    out = []
    breeders = dict(BREEDERS)
    if version_of(lab) < (1, 20, 5):
        del breeders["armadillo"]
    if version_of(lab) >= (1, 21, 5):  # farm animals got variants
        for mob in ("cow", "pig", "chicken"):
            breeders[mob] = ((mob, 'variant:"minecraft:cold"'), (mob, 'variant:"minecraft:warm"'), ("variant",))
    if version_of(lab) >= (1, 21, 11):
        breeders["nautilus"] = (("nautilus", OWNER), ("nautilus", OWNER), ())
        for mob in ("cow", "pig", "chicken", "wolf", "cat"):
            breeders[mob] = (*breeders[mob][:2], (*breeders[mob][2], "sound_variant"))
    for mob, (a, b, fields) in breeders.items():
        out += [R.mob_breed_probe(lab, f"breed_{mob}_{i}", "llama" if "llama" in mob else mob, a, b, fields) for i in range(3)]
    for i in range(3):
        out.append(R.breed_probe(lab, f"breed_donkey_{i}", ("donkey", "donkey"), "donkey"))
        out.append(R.breed_probe(lab, f"breed_horse_donkey_{i}", ("horse", "donkey"), "mule"))
        out.append(R.breed_probe(lab, f"breed_camel_{i}", ("camel", "camel"), "camel"))
    out += [R.breed_probe(lab, f"breed_horse_{i:02d}", ("horse", "horse"), "horse") for i in range(40)]
    parents = []
    for stats, strength, variant in ((PARENT_A, 5, 0), (PARENT_B, 2, 3)):
        attrs = ",".join(f'{{id:"minecraft:{k}",base:{stats[k]}d}}' for k in ATTRS)
        parents.append(("llama", f"Tame:1b,Strength:{strength},Variant:{variant},Health:{stats['max_health']}f,attributes:[{attrs}]"))
    out += [R.mob_breed_probe(lab, f"breed_llama_strength_{i:02d}", "llama", parents[0], parents[1], ("Strength", "Variant"), ATTRS) for i in range(20)]
    for colours in (("white", "black"), ("green", "red")):
        a, b = (("sheep", f"Color:{DYES.index(c)}b") for c in colours)
        out += [R.mob_breed_probe(lab, f"breed_sheep_colour_{'_'.join(colours)}_{i}", "sheep", a, b, ("Color",)) for i in range(5)]
    return out


def traders(lab: Lab) -> Probes:
    out = []
    for i in range(12):
        p = Probe(lab, f"summoned_trader_{i:02d}", 1)
        p.setup("summon wandering_trader ~0.5 ~ ~0.5")
        p.tick(1)
        p.read("Recipes", f"data get entity {TRADER} Offers.Recipes")
        p.read("DespawnDelay", f"data get entity {TRADER} DespawnDelay")
        out.append(p.done())
    return out + [R.natural_trader_probe(lab, 3, 240.0)]


def anvils(lab: Lab) -> Probes:
    out = []
    for h in (3, 10, 20):
        p = Probe(lab, f"anvil_wear_{h:02d}", 3, "20 anvils dropped h blocks onto stone; counts of what is there after 80 ticks")
        cells = [(x, z) for x in range(-9, 10, 2) for z in (-1, 1)]
        p.setup(*(f"setblock ~{x} ~{h} ~{z} anvil" for x, z in cells))
        p.tick(80)
        counts = {k: sum(bool(p.get(f"execute if block ~{x} ~ ~{z} {k}")) for x, z in cells) for k in ("anvil", "chipped_anvil", "damaged_anvil", "air")}
        p.steps.append({"count_blocks": "the block at y = ~ below every placed anvil", "as": "counts"})
        p.observed["counts"] = counts
        out.append(p.done())
    return out + R.anvil_use_probes(lab, 40)


def camels(lab: Lab) -> Probes:
    out = []
    pose = {"LastPoseTick": "data get entity @e[tag=c,limit=1] LastPoseTick", "game_time": "time query gametime"}
    for i in range(3):
        p = Probe(lab, f"camel_standing_up_holds_it_{i}", 3, "the pose changed to standing on tick 0; a partner in love 6 blocks away makes it want to walk")
        p.setup("summon camel ~-3.5 ~ ~0.5 {Tags:[c],Tame:1b,InLove:600}", "summon camel ~3.5 ~ ~0.5 {Tags:[n],NoAI:1b,Tame:1b,InLove:600}",
                "execute store result entity @e[tag=c,limit=1] LastPoseTick long 1 run time query gametime")
        p.each_tick(120, {"Pos": "data get entity @e[tag=c,limit=1] Pos"})
        out.append(p.done())
    p = Probe(lab, "camel_sitting_hurt_stands_up", 3, "LastPoseTick is negative while the camel sits")
    p.setup("summon camel ~0.5 ~ ~0.5 {Tags:[c],Tame:1b,LastPoseTick:-1L}",
            "execute store result entity @e[tag=c,limit=1] LastPoseTick long -1 run time query gametime")
    p.each_tick(5, pose)
    p.cmd("damage @e[tag=c,limit=1] 1 minecraft:generic")
    for k, q in pose.items():
        p.read(f"{k}_after_damage", q)
    out.append(p.done())

    p = Probe(lab, "camel_idle_poses", 3, "ten camels, each alone in a glass pen, for 3000 ticks; pose_changes[i] = every LastPoseTick of camel i, "
              "read every 20 ticks: negative = sat down, positive = stood up at that game time")
    spots = [(x, z) for x in range(-16, 17, 8) for z in (-4, 4)]
    for i, (x, z) in enumerate(spots):
        p.setup(f"fill ~{x - 2} ~ ~{z - 2} ~{x + 2} ~3 ~{z + 2} glass", f"fill ~{x - 1} ~ ~{z - 1} ~{x + 1} ~3 ~{z + 1} air",
                f"summon camel ~{x + 0.5} ~ ~{z + 0.5} {{Tags:[c{i}],Tame:1b}}")
    p.read("game_time_at_start", "time query gametime")
    changes: List[List[int]] = [[] for _ in spots]
    for _ in range(150):
        R.step_exact(lab.rcon, 20)
        for i, seen in enumerate(changes):
            v = p.get(f"data get entity @e[tag=c{i},limit=1] LastPoseTick")
            if not seen or seen[-1] != v:
                seen.append(v)
    p.steps.append({"every": 20, "times": 150, "read": "data get entity @e[tag=c0..c9,limit=1] LastPoseTick", "as": "pose_changes", "keep": "changes only"})
    p.observed["pose_changes"] = changes
    out.append(p.done())

    p = Probe(lab, "camel_dash_server_part", 3, "the helper rides a saddled camel and sends the jump key at full charge three times, closer together than the "
              "cooldown; dash_sounds[i] = how often clients heard the dash sound after press i. The leap and its cooldown run in the rider's client, which the "
              "helper does not simulate; a mob with a player on it also ticks while the server is frozen")
    p.setup('summon camel ~0.5 ~ ~0.5 {Tags:[c],Tame:1b,SaddleItem:{id:"minecraft:saddle",count:1}}', "tp @a[tag=helper] ~0.5 ~ ~2.5")
    p.tick(2)
    p.cmd("ride @a[tag=helper,limit=1] mount @e[tag=c,limit=1]")
    p.tick(1)
    p.read("rider", "execute as @e[tag=c,limit=1] on passengers if entity @s[tag=helper]")
    p.help("sounds")
    dashes = []
    for _ in range(3):
        p.help("riding_jump")
        dashes.append(p.help("sounds").count("entity.camel.dash"))
    p.observed["dash_sounds"] = dashes
    p.read("Pos_after", "data get entity @e[tag=c,limit=1] Pos")
    p.cmd("ride @a[tag=helper,limit=1] dismount")
    p.tick(1)
    out.append(p.done())
    return out


def allay_dance(lab: Lab) -> Dict[str, Any]:
    p = Probe(lab, "allay_dance_distance", 5, "allays with AI (one without AI never dances), each alone in a closed glass cell; after 5 ticks a hopper puts a disc in the "
              "jukebox; allays_after_t = [offset of the feet from the block corner of the jukebox, dancing flag that the server sent to clients] per allay")
    cells = [(2, 0), (4, 0), (6, 0), (8, 0), (10, 0), (12, 0), (-7, 0), (-9, 0), (-11, 0), (0, 8), (0, 10), (0, 12), (0, -9), (0, -11), (0, -14)]
    p.setup(*(c for x, z in cells for c in glass_cell(x, z, 1)), *(f"setblock ~{x} ~1 ~{z} glass" for x, z in cells), "setblock ~ ~ ~ jukebox",
            *(f"summon allay ~{x + 0.5} ~0.1 ~{z + 0.5} {{PersistenceRequired:1b}}" for x, z in cells))
    p.tick(5)
    p.cmd("setblock ~ ~1 ~ " + 'hopper[facing=down]{Items:[{Slot:0b,id:"minecraft:music_disc_cat",count:1}]}')
    for n, when in ((1, 1), (20, 21), (20, 41)):
        p.tick(n)
        p.observed[f"allays_after_{when}"] = sorted(
            [[round(c - o, 3) for c, o in zip(pos, p.o)], bool(flag)] for *pos, flag in lab.helper.call("metadata", type="allay", key="dancing"))  # type: ignore[union-attr]
        p.steps.append({"read": "position and dancing flag of every allay", "as": f"allays_after_{when}"})
    return p.done()


def mobs(lab: Lab) -> Probes:
    out = []

    @R.redo
    def hanging_bat(d: int, i: int) -> Dict[str, Any]:
        p = Probe(lab, f"bat_hanging_player_{d}_{i}", 5, "the only player who is not a spectator stands d blocks away along x, feet at the height of the bat")
        p.setup("gamemode survival @a[tag=helper]", f"tp @a[tag=helper] ~{d}.5 ~3.1 ~0.5", "setblock ~ ~4 ~ stone", "summon bat ~0.5 ~3.1 ~0.5 {BatFlags:1b,NoGravity:0b}")
        p.each_tick(60, {"BatFlags": ent("bat", "BatFlags"), "Pos": ent("bat", "Pos")})
        p.cmd("gamemode creative @a[tag=helper]", "tp @a[tag=helper] ~0.5 ~30 ~-24.5")
        return p.done()

    @R.redo
    def warden(what: str, mob: str) -> Dict[str, Any]:
        p = Probe(lab, "warden_hears_hurt_pig" if what == "pig" else "warden_hit_by_zombie", 5,
                  "anger after every tick; the pig is hurt three times" if what == "pig" else "a direct hit")
        p.setup("time set 18000", WARDEN, mob)
        p.tick(40 if what == "pig" else 20)
        for n in range(1, 4 if what == "pig" else 2):
            p.cmd("damage @e[type=pig,limit=1] 1 minecraft:generic" if what == "pig" else "damage @e[type=warden,limit=1] 1 minecraft:mob_attack by @e[type=zombie,limit=1]")
            p.each_tick(45, {f"anger_{n}": ent("warden", "anger.suspects[0].anger")})
        return p.done()

    water = glass_cell(0, 0, 4) + ["fill ~ ~ ~ ~ ~3 ~ water"]
    pen = ["fill ~-2 ~ ~-2 ~2 ~4 ~2 glass", "fill ~-1 ~ ~-1 ~1 ~3 ~1 air"]

    @R.redo
    def conversion(a: str, b: str, setup: Sequence[str], reads: Sequence[str]) -> Dict[str, Any]:
        p = Probe(lab, f"{a}_to_{b}", 5)
        p.setup("time set 18000", *setup, f"summon {a} ~0.5 ~ ~0.5 {{PersistenceRequired:1b}}")
        p.each_tick(5, {k: ent(a, k) for k in reads})
        p.until(f"ticks_to_{b}_after_5", f"execute if entity @e[type={b}]", 1200)
        return p.done()

    out += [hanging_bat(d, i) for d in (5, 3) for i in range(3)]
    out.append(warden("pig", "summon pig ~5.5 ~ ~0.5 {NoAI:1b," + R.MOB_1000 + "}"))
    out.append(warden("zombie", "summon zombie ~5.5 ~ ~0.5 {NoAI:1b,PersistenceRequired:1b," + R.MOB_1000 + "}"))
    out.append(allay_dance(lab))
    for a, b, setup, reads in (
        ("zombie", "drowned", water, ("InWaterTime", "DrownedConversionTime")),
        ("skeleton", "stray", [*glass_cell(0, 0, 4), "fill ~ ~ ~ ~ ~3 ~ powder_snow"], ("StrayConversionTime",)),
        ("piglin", "zombified_piglin", pen, ("TimeInOverworld",)),
    ):
        out.append(conversion(a, b, setup, reads))
    return out + [sheep_regrow(lab)]


@R.redo
def sheep_regrow(lab: Lab) -> Dict[str, Any]:
    p = Probe(lab, "sheep_regrow", 5, "ten sheared adults, each alone on one grass block; regrown[i] = the tick at which sheep i has wool again, at most 6000")
    cells = [(x, z) for x in (-8, -4, 0, 4, 8) for z in (-3, 3)]
    for i, (x, z) in enumerate(cells):
        p.setup(*glass_cell(x, z), f"setblock ~{x} ~-1 ~{z} grass_block", f"summon sheep ~{x + 0.5} ~ ~{z + 0.5} {{Sheared:1b,Tags:[s{i}]}}")
    regrown: List[Any] = [None] * len(cells)
    for t in p.ticks(6000):
        for i, done in enumerate(regrown):
            if done is None and p.get(f"execute if entity @e[tag=s{i},nbt={{Sheared:0b}}]"):
                regrown[i] = t
        if None not in regrown:
            break
    p.steps.append({"each_tick": t, "record": "the tick at which sheep s0..s9 has Sheared:0b", "as": "regrown"})
    p.observed["regrown"] = regrown
    return p.done()


def physics(lab: Lab) -> Probes:
    out = []
    p = Probe(lab, "tnt_lit_by_redstone", 5, "first entity state one tick after the redstone block was placed")
    p.setup("setblock ~ ~ ~ tnt", "setblock ~ ~-1 ~ redstone_block")
    p.each_tick(85, {"fuse": ent("tnt", "fuse"), "Pos": ent("tnt", "Pos")})
    out.append(p.done())
    for h in (1, 3, 10):
        p = Probe(lab, f"sand_drop_{h:02d}", 5, "placed h blocks above its landing place")
        p.setup(f"setblock ~ ~{h} ~ sand")
        p.each_tick(60, {"Pos": ent("falling_block", "Pos"), "landed": "execute if block ~ ~ ~ sand"}, stop=lambda r: bool(r["landed"]))
        out.append(p.done())
    p = Probe(lab, "minecart_powered_rail_empty", 5, "all rails powered; the cart starts next to a block")
    p.setup("fill ~-20 ~-1 ~ ~20 ~-1 ~ redstone_block", "fill ~-20 ~ ~ ~20 ~ ~ powered_rail[shape=east_west]", "setblock ~-21 ~ ~ stone",
            "summon minecart ~-19.5 ~0.0625 ~0.5 {Motion:[0.1,0.0,0.0]}")
    p.each_tick(100, {"Pos": ent("minecart", "Pos")})
    out.append(p.done())
    p = Probe(lab, "minecart_powered_rail_from_rest", 5, "the cart touches the block behind it and stands still; the rails get power before tick 1")
    p.setup("fill ~-20 ~ ~ ~20 ~ ~ powered_rail[shape=east_west]", "setblock ~-21 ~ ~ stone", "summon minecart ~-19.5 ~0.0625 ~0.5")
    p.tick(5)
    p.cmd("fill ~-20 ~-1 ~ ~20 ~-1 ~ redstone_block")
    p.each_tick(40, {"Pos": ent("minecart", "Pos")})
    out.append(p.done())
    return out


def pets(lab: Lab) -> Probes:
    @R.redo
    def follow(kind: str, d: int, i: int) -> Dict[str, Any]:
        q = PetProbe(lab, f"pet_follow_{kind}_{d}_{i}", "distance along x, centre to centre; the owner stands still")
        q.place(kind, (0.5 - d / 2, 0.5), (0.5 + d / 2, 0, 0.5))
        q.each_tick(100, R.PET_READS)
        return q.done()

    out = [follow(kind, d, i) for kind in R.PETS for d in (11, 15) for i in range(3)]
    lab.rcon.command(f"gamemode creative {R.HELPER}")
    return out


def circuits(lab: Lab) -> Probes:
    counts: Dict[str, int] = {"static": 40, "dynamic": 30, "chaos": 30, "shapes": 20, "sticky": 20, "hoppers": 20, "rails": 20}
    return R.many_fuzz_probes(lab, counts, 5000, 60, 20, PROFILES[lab.rcon.game_version], "fuzz")


GROUPS: Dict[str, Callable[[Lab], Probes]] = {
    "breeding": breeding,
    "traders": traders,
    "enchanting": lambda lab: R.enchant_probes(lab, (0, 5, 15), ("diamond_sword", "iron_pickaxe", "bow", "golden_chestplate", "book", "leather_boots", "trident")),
    "conduit": lambda lab: R.conduit_probes(lab, ((41, 1), (42, 2)), ((15, 3), (16, 3), (16, 31), (16, 33), (21, 47), (21, 49), (42, 94), (42, 97))),
    "anvils": anvils, "camels": camels, "mobs": mobs, "physics": physics, "pets": pets, "circuits": circuits,
}


def section_v(lab: Lab) -> Probes:
    if not lab.helper:
        raise SystemExit("this section needs the helper player")
    if version_of(lab) < (1, 20, 5):
        lab.summary["note"] = (
            "Breeding, mobs and pets: each_tick and tick_until looked at the running game between its ticks, because single steps of a frozen game "
            "change when mobs think in this version (see Probe.ticks). In the random circuits a redstone lamp stands for every copper bulb."
        )
    out: Probes = []
    for name, run in GROUPS.items():
        got = run(lab)
        print(f"  {name}: {len(got)} probes", flush=True)
        out += got
    return out


R.SECTIONS = {"v": ("versions_{version}", section_v)}

if __name__ == "__main__":
    raise SystemExit(R.main())
