"""Record probes on Java 1.16.5, 1.12.2 and 1.8.9: python/tests/live_golden/versions_<version>.json.

These versions have no `tick freeze`, so the game runs at its normal speed here. Console commands all run at the end of a tick,
so everything that is written to the console in one go happens between two ticks; a game time query at both ends proves it.
The recorder sends one such batch per tick and runs many probes side by side, each in its own pen. A probe whose batch comes a
tick late is thrown away and done again. As in live_parity_recorder.py a rendered, signed-in client has to be online the whole time.

The server's console has to be a fifo `console.in` and a file `console.out` in the server folder:
    mkfifo console.in; java -jar server.jar nogui <>console.in >console.out
    python examples/live_parity_old_versions.py --game-version 1.16.5 --server-dir path/to/server --port 25566 --rcon-port 25576 \\
        --rcon-password-file path/to/file

The file format is that of live_parity_recorder.py, with these additions, which the file's `format_notes` repeat:
`timing`, `origin`, `path` in reads, `polled_from` in tick_until.
"""

from __future__ import annotations

import argparse
import gc
import hashlib
import json
import math
import os
import random
import re
import struct
import sys
import threading
import time
import uuid
import zlib
from concurrent.futures import Future, ThreadPoolExecutor
from pathlib import Path
from typing import Any, Callable, Dict, Generator, List, Optional, Sequence, Tuple

import live_parity_recorder as R
from live_parity_recorder import HELPER, PARENT_A, PARENT_B, Helper, Lab, LongRcon, glass_cell, parse_snbt, room
from rsforge import RedstoneEngine, configure_headed_studio, mc_server, wait_for_headed_client

PROFILES = {"1.16.5": "java_1_16", "1.12.2": "java_1_11", "1.8.9": "java_1_8"}
DATA = R.ROOT / "minecraft_bridge/node_modules/minecraft-data/minecraft-data/data/pc"
Steps = Generator[int, None, None]
NOTES = [
    "The game ran at 20 ticks per second; console commands written in one go run together at the end of one tick.",
    "timing exact: every command and read ran at the end of the tick that the steps say. polled: some polls came late, at most error_ticks "
    "ticks. end_result: only the result matters, the time between the steps was not measured.",
    "~ in a command is relative to `origin`. Many probes ran side by side, each in its own pen; a selector only looked inside the pen of its probe.",
    "{read: command, path: p, as: k}: the command prints the whole entity or block; p is the part of it that was kept. In a path a[k=v] is the list entry whose k is v.",
    "tick_until with polled_from n: first looked n ticks after the setup; all reads that follow come from the tick in which the test passed.",
    f"{HELPER} is the helper player; OWNER_UUID stands for its UUID.",
    "An entity that left its pen, or is gone, reads as null.",
    "other_build_orders: a circuit that differs was also built with the same blocks set backwards and shuffled (carriers first, then what stands on them).",
]
NOT_RECORDED = {
    "1.16.5": ["a natural wandering trader with its llamas: at 20 ticks per second that is not quick"],
    "1.12.2": ["parrots do not breed", "wandering traders, conduits, drowned and piglins came later"],
    "1.8.9": ["llamas, parrots, wandering traders, conduits, drowned and piglins came later"],
}


# ------------------------------------------------------------------------------------ what each version calls things

OLD_IDS = {"experience_orb": "xp_orb", "cat": "ocelot", "grass_block": "grass"}
IDS_1_8 = {
    "mooshroom": "MushroomCow", "ocelot": "Ozelot", "horse": "EntityHorse", "donkey": "EntityHorse", "mule": "EntityHorse", "tnt": "PrimedTnt",
    "falling_block": "FallingSand", "minecart": "MinecartRideable", "chest_minecart": "MinecartChest", "experience_orb": "XPOrb",
}
NAMES_1_8 = {"cat": "Cat", "mooshroom": "Mooshroom"}  # what an entity without a name of its own is called
ATTR_OLD = {"max_health": "generic.maxHealth", "movement_speed": "generic.movementSpeed", "jump_strength": "horse.jumpStrength"}
# States that ids and data values cannot hold: the old game works them out when it draws the block.
NOT_STORED = {
    "redstone_wire": ("north", "east", "south", "west"), "repeater": ("locked",), "note_block": ("note", "powered", "instrument"), "chest": ("type",),
    "oak_stairs": ("shape",), "stone_brick_stairs": ("shape",), "oak_leaves": ("distance",), "piston_head": ("short",),
    **{b: ("north", "east", "south", "west", "up") for b in ("oak_fence", "iron_bars", "cobblestone_wall")},
}


class Version:
    def __init__(self, name: str):
        self.name = name
        self.n = int(name.split(".")[1])
        self.old = self.n < 13
        self.kill = f"kill @e[type=!{'Player' if self.n == 8 else 'player'}]"
        self.errors = re.compile(r"<--\[HERE\]|^Unknown|^Incorrect|^Expected|^Invalid|^Unable|^Usage|parsing failed|^There is no|An unexpected error|^Cannot|outside of the world|^Could not (?!set the block|clear the inventory)")
        if self.old:
            legacy = json.loads((DATA / "common/legacy.json").read_text())["blocks"]
            ids = {b["id"]: b["name"] for b in json.loads((DATA / ("1.8" if self.n == 8 else "1.12") / "blocks.json").read_text())}
            self.modern: Dict[Tuple[int, int], Tuple[str, Dict[str, Any]]] = {}
            self.names = ids
            for key, state in legacy.items():
                b, m = map(int, key.split(":"))
                if b in ids:
                    self.modern[b, m] = self._modern(b, m, state)
            self.used: Dict[str, str] = {}

    @staticmethod
    def _modern(b: int, m: int, state: str) -> Tuple[str, Dict[str, Any]]:
        name, _, tail = state.removeprefix("minecraft:").partition("[")
        name = {"stone": "smooth_stone", "stone_slab": "smooth_stone_slab"}.get(name, name)  # what the engine calls a plain solid block
        props: Dict[str, Any] = dict(kv.split("=") for kv in tail.rstrip("]").split(",") if kv)
        for k in NOT_STORED.get(name, ()):
            props.pop(k, None)
        if name == "comparator":
            props["powered"] = str(b == 150 or m >= 8).lower()
        return name, {k: {"true": True, "false": False}.get(v, v) for k, v in props.items()}

    def block(self, state: str) -> str:
        """A 1.13 style block state in the words of this version, as setblock and fill take it."""
        state = state.removeprefix("minecraft:")
        if not self.old:
            return state
        if state in self.used:
            return self.used[state]
        name, _, tail = state.partition("[")
        want = dict(kv.split("=") for kv in tail.rstrip("]").split(",") if kv)
        name = {"grass_block": "grass_block", "stone_slab": "smooth_stone_slab"}.get(name, name)
        if name in ("cobblestone", "stone"):  # `stone` is the block that set_live_input swaps in for a moment; the solid itself is stone here
            return "cobblestone 0"
        for (b, m), (n, props) in sorted(self.modern.items()):
            have = {k: str(v).lower() for k, v in props.items()}
            if n == name and all(have.get(k, v) == v for k, v in want.items()):
                self.used[state] = f"{self.names[b]} {m}"  # without the 0, 1.12 takes the default state, which is another one for some blocks
                return self.used[state]
        raise ValueError(f"{self.name} has no block {state}")

    def spell(self, cmd: str) -> str:
        m = re.match(r"(setblock (?:\S+ ){3}|fill (?:\S+ ){6})([a-z_:]+(?:\[[^]]*\])?)(.*)$", cmd)
        if not m or not self.old:
            return cmd
        return m.group(1) + self.block(m.group(2)) + m.group(3)

    def kind(self, kind: str) -> str:
        if self.n == 8:
            return IDS_1_8.get(OLD_IDS.get(kind, kind) if kind == "cat" else kind, kind.capitalize())
        return OLD_IDS.get(kind, kind) if self.old else kind

    def sel(self, kind: Optional[str] = None, tag: Optional[str] = None, child: bool = False, many: bool = False) -> str:
        """One entity (or with `many` all) of a kind, with a tag, or not one of the parents, who carry the tag lp."""
        parts = [f"type={self.kind(kind)}"] if kind else []
        if self.n == 8:
            if child:
                parts.append(f"name={NAMES_1_8.get(kind or '', (kind or '').capitalize())}")
            elif tag:
                parts.append(f"name={tag}")
        elif tag or child:
            parts.append(f"tag={tag}" if tag else "tag=!lp")
        if not many:
            parts.append("c=1" if self.old else "limit=1")
        return f"@e[{','.join(parts)}]"

    def q(self, sel: str) -> str:
        return f"entitydata {sel} {{}}" if self.old else f"data get entity {sel}"

    def count(self, kind: str, child: bool = False) -> str:
        sel = self.sel(kind, child=child, many=True)
        return f"testfor {sel}" if self.old else f"execute if entity {sel}"

    def summon(self, kind: str, x: float, y: float, z: float, nbt: str = "", tag: Optional[str] = None) -> str:
        parts = []
        if tag and self.n == 8:
            parts.append(f'CustomName:"{tag}"')
        elif tag:
            parts.append(f"Tags:[lp,{tag}]")
        if self.n == 8 and kind in ("donkey", "mule"):
            parts.append(f"Type:{1 if kind == 'donkey' else 2}")
        if nbt:
            parts.append(nbt)
        at = " ".join("~" + (f"{c:g}" if c else "") for c in (x, y, z))
        return f"summon {self.kind(kind)} {at} {{{','.join(parts)}}}"

    def attr(self, name: str) -> str:
        return ATTR_OLD[name] if self.old else "minecraft:" + ("horse." if name == "jump_strength" else "generic.") + name

    def stats(self, values: Dict[str, float]) -> str:
        """Base values of attributes, and full health."""
        attrs = ",".join(f'{{Name:"{self.attr(a)}",Base:{values[a]}d}}' for a in R.ATTRS if a in values)
        return f"{self.health}:{values['max_health']}f,Attributes:[{attrs}]"

    @property
    def health(self) -> str:
        return "HealF" if self.n == 8 else "Health"

    @property
    def owner(self) -> str:
        return 'OwnerUUID:"OWNER_UUID"' if self.old else "Owner:OWNER_UUID"

    def give(self, slot: int, item: str, count: int = 1, tag: str = "") -> str:
        """Put an item into the helper's hotbar."""
        if not self.old:
            return f"replaceitem entity {HELPER} hotbar.{slot} {item}{tag} {count}"
        item, meta = ("dye", 4) if item == "lapis_lazuli" else (item, 0)
        return f"replaceitem entity {HELPER} slot.hotbar.{slot} {item} {count} {meta} {tag}".rstrip()

    def levels(self, n: int) -> List[str]:
        return [f"xp -10000L {HELPER}", f"xp {n}L {HELPER}"] if self.old else [f"xp set {HELPER} {n} levels"]


# --------------------------------------------------------------------------------------------------- saved data

def parse_nbt(raw: bytes) -> Any:
    """Binary NBT to plain Python values."""
    at = 0

    def take(fmt: str) -> Any:
        nonlocal at
        out = struct.unpack_from(">" + fmt, raw, at)
        at += struct.calcsize(">" + fmt)
        return out

    def text() -> str:
        nonlocal at
        (n,) = take("H")
        at += n
        return raw[at - n:at].decode("utf-8", "replace")

    def value(t: int) -> Any:
        nonlocal at
        if t in (1, 2, 3, 4, 5, 6):
            return take("bhiqfd"[t - 1])[0]
        if t == 7:
            (n,) = take("i")
            at += n
            return raw[at - n:at]
        if t == 8:
            return text()
        if t == 9:
            t, n = take("bi")
            return [value(t) for _ in range(n)]
        if t == 10:
            out = {}
            while True:
                (t,) = take("b")
                if t == 0:
                    return out
                key = text()
                out[key] = value(t)
        (n,) = take("i")
        return list(take(f"{n}{'i' if t == 11 else 'q'}"))

    take("b")
    text()
    return value(10)


def read_chunk(world: Path, cx: int, cz: int) -> bytes:
    """The packed chunk as the server wrote it last."""
    with open(world / "region" / f"r.{cx >> 5}.{cz >> 5}.mca", "rb") as f:
        f.seek(4 * ((cx & 31) + 32 * (cz & 31)))
        entry = int.from_bytes(f.read(4), "big")
        f.seek((entry >> 8) * 4096)
        size = int.from_bytes(f.read(4), "big")
        return f.read(size)[1:]


class Chunk:
    def __init__(self, packed: bytes, version: Version):
        self.version = version
        self.level = parse_nbt(zlib.decompress(packed))["Level"]
        self.sections = {s["Y"]: s for s in self.level["Sections"]}

    def state(self, x: int, y: int, z: int) -> Tuple[str, Dict[str, Any]]:
        s = self.sections.get(y >> 4)
        i = (y & 15) << 8 | (z & 15) << 4 | (x & 15)
        if s is None or ("Palette" not in s and not self.version.old):
            return "air", {}
        if self.version.old:
            meta = s["Data"][i >> 1] >> (4 if i & 1 else 0) & 15
            key = (s["Blocks"][i], meta)
            if key[0] == 36:
                return "moving_piston", {}
            return self.version.modern.get(key) or self.version.modern[key[0], 0]
        bits = max(4, math.ceil(math.log2(len(s["Palette"]))))
        per = 64 // bits
        p = s["Palette"][(s["BlockStates"][i // per] >> (i % per * bits)) & ((1 << bits) - 1)]
        return p["Name"].removeprefix("minecraft:"), {k: {"true": True, "false": False}.get(v, v) for k, v in p.get("Properties", {}).items()}


# --------------------------------------------------------------------------------------- the console, tick by tick

class Answer:
    """What the game printed for one command. Parsed only when somebody needs it: there is little time between two ticks."""

    __slots__ = ("lines",)

    def __init__(self) -> None:
        self.lines: List[str] = []

    def has(self, text: str) -> bool:
        return any(text in line for line in self.lines)

    @property
    def found(self) -> bool:
        return any("{" in line and ("has the following" in line or "did not change" in line) for line in self.lines)

    @property
    def nbt(self) -> Any:
        for line in self.lines:
            if ("has the following" in line or "did not change" in line) and "{" in line:
                return parse_snbt(re.sub(r"(?<=[\[,])\d+:", "", line[line.index("{"):]))  # 1.8 numbers the entries of a list
        return None

    @property
    def count(self) -> int:
        for line in self.lines:
            m = re.search(r"Test passed, count: (\d+)", line)
            if m:
                return int(m.group(1))
        return sum(line.startswith("Found ") for line in self.lines)


def dig(v: Any, path: str) -> Any:
    for part in re.findall(r"[^.\[\]]+(?:\[[^\]]*\])?", path):
        key, _, index = part.rstrip("]").partition("[")
        v = v.get(key) if isinstance(v, dict) else None
        if v is None:
            return None
        if "=" in index:
            k, want = index.split("=")
            v = next((i for i in v if str(i.get(k)) == want), None)
        elif index:
            v = v[int(index)] if len(v) > int(index) else None
    return v


class Console:
    TIME = re.compile(r"^(?:The time is|Time is) (\d+)$")
    LINE = re.compile(r"^\[\d\d:\d\d:\d\d\] \[Server thread/INFO\]: (.*)$")
    ASK = "time query gametime"

    def __init__(self, folder: Path):
        self.out = open(folder / "console.out", "r", encoding="utf-8", errors="replace")
        self.out.seek(0, 2)
        self.fd = os.open(folder / "console.in", os.O_WRONLY)
        self.rest = ""

    def send(self, groups: Sequence[Sequence[Tuple[str, Optional[Answer]]]]) -> Tuple[int, int, List[List[str]]]:
        """Run all commands between the same two ticks. Returns the game time at both ends and what each group printed."""
        text, owners, seen = [self.ASK], [], {}
        group_lines: List[List[str]] = [[] for _ in groups]
        shared: List[Tuple[Answer, Answer]] = []
        for g, cmds in enumerate(groups):
            quiet = False
            for cmd, answer in cmds:
                if answer is None:
                    text.append(cmd)
                    quiet = True
                    continue
                if cmd in seen:
                    shared.append((answer, seen[cmd]))
                    continue
                seen[cmd] = answer
                if quiet:
                    text.append(self.ASK)
                    owners.append(group_lines[g])
                    quiet = False
                text += [cmd, self.ASK]
                owners.append(answer.lines)
            if quiet:
                text.append(self.ASK)
                owners.append(group_lines[g])
        if not owners:
            text.append(self.ASK)
            owners.append([])
        data = ("\n".join(text) + "\n").encode()
        while data:
            data = data[os.write(self.fd, data):]
        times: List[int] = []
        give_up = time.time() + 30
        while len(times) <= len(owners):
            new = self.out.read()
            if not new:
                if time.time() > give_up:
                    raise RuntimeError("the server console does not answer")
                time.sleep(0.0005)
                continue
            lines = (self.rest + new).split("\n")
            self.rest = lines.pop()
            for line in lines:
                m = self.LINE.match(line)
                if not m:
                    continue
                t = self.TIME.match(m.group(1))
                if t:
                    times.append(int(t.group(1)))
                elif 0 < len(times) <= len(owners):
                    owners[len(times) - 1].append(m.group(1))
        for answer, other in shared:
            answer.lines = other.lines
        return times[0], times[-1], group_lines


class Later:
    """A value in `observed` that is worked out from an answer after the run."""

    def __init__(self, answer: Answer, path: str, digits: int = 6):
        self.answer, self.path, self.digits = answer, path, digits

    def value(self, origin: Sequence[int]) -> Any:
        nbt = self.answer.nbt
        v = nbt if nbt is None or not self.path else dig(nbt, self.path)
        if self.path == "Pos" and v:
            return [round(c - o, self.digits) for c, o in zip(v, origin)]
        return clean(v)


def clean(v: Any) -> Any:
    if isinstance(v, dict):
        return {k: clean(x) for k, x in v.items() if "UUID" not in k and k not in ("Owner", "LoveCause", "Pos")}
    if isinstance(v, list):
        return [clean(x) for x in v]
    return round(v, 6) if isinstance(v, float) else v


class Late(RuntimeError):
    pass


class Pen:
    """One probe in its own part of the world. The body is a generator: `yield n` sends the commands of this tick and goes on n ticks later."""

    def __init__(self, lab: "OldLab", name: str, origin: R.Pos, r: int = 15, h: int = 15):
        self.lab, self.v, self.name, self.o, self.r, self.h = lab, lab.v, name, origin, r, h
        x, y, z = origin
        self.box = f"x={x - r},y={max(0, y - 3)},z={z - r},dx={2 * r},dy={h + 15},dz={2 * r}"
        self.buf: List[Tuple[str, Optional[Answer]]] = []
        self.setup_cmds: List[Any] = []
        self.steps: List[Dict[str, Any]] = []
        self.observed: Dict[str, Any] = {}
        self.note: Optional[str] = None
        self.timing = "exact"
        self.error = 0
        self.strict = False
        self.flushed = 0  # game time at which this pen's last commands ran
        self.extra: Dict[str, Any] = {}
        self.finish: Callable[[], None] = lambda: None
        self.known: Dict[str, str] = {}
        self.failed = False  # missed a tick: the pen is being emptied, and the job starts again
        self.outside: List[str] = []  # commands that remove what the probe puts outside its pen

    def real(self, cmd: str) -> str:
        """The command as it goes to the game: absolute positions, selectors that stay in the pen, the real owner."""
        if cmd in self.known:
            return self.known[cmd]
        i = -1

        def at(m: "re.Match[str]") -> str:
            nonlocal i
            i += 1
            off = m.group(1)
            return f"{self.o[i % 3] + float(off):.4f}" if "." in off else str(self.o[i % 3] + int(off or 0))

        out = re.sub(r"(?<= )~(-?[\d.]*)", at, cmd).replace("@e[", f"@e[{self.box},").replace("OWNER_UUID", self.lab.owner)
        self.known[cmd] = out
        return out

    def quiet(self, *cmds: str) -> None:
        self.buf += [(self.real(self.v.spell(c)), None) for c in cmds]

    def setup(self, *cmds: str) -> None:
        self.quiet(*cmds)
        self.setup_cmds += [self.v.spell(c) for c in cmds]

    def cmd(self, *cmds: str) -> None:
        self.quiet(*cmds)
        self.steps += [{"cmd": self.v.spell(c)} for c in cmds]

    def ask(self, cmd: str) -> Answer:
        a = Answer()
        self.buf.append((self.real(cmd), a))
        return a

    def see(self, sel: str) -> Answer:
        return self.ask(self.v.q(sel))

    def keep(self, key: str, answer: Answer, sel: str, path: str) -> None:
        self.steps.append({"read": self.v.q(sel), "path": path, "as": key})
        self.observed[key] = Later(answer, path)

    def read(self, key: str, sel: str, path: str) -> None:
        self.keep(key, self.see(sel), sel, path)

    def tick(self, n: int) -> Steps:
        self.steps.append({"tick": n})
        yield n

    def each_tick(self, n: int, reads: Dict[str, Tuple[str, str]], stop: Optional[Callable[[Dict[str, Answer]], bool]] = None, digits: int = 6) -> Steps:
        """Reads are (selector, path); the selector "gametime" stands for the game time."""
        rows: List[Dict[str, Any]] = []
        for i in range(n):
            yield 1
            if rows:
                rows[-1]["t"] = self.flushed
                if stop and stop(rows[-1]):
                    break
            rows.append({k: self.see(sel) for k, (sel, _) in reads.items() if sel != "gametime"})
        else:
            yield 1
            rows[-1]["t"] = self.flushed
        self.steps.append({"each_tick": len(rows), "read": {k: "time query gametime" if s == "gametime" else {"read": self.v.q(s), "path": p} for k, (s, p) in reads.items()}})
        for k, (sel, path) in reads.items():
            self.observed[k] = [r["t"] if sel == "gametime" else Later(r[k], path, digits) for r in rows]

    def until(self, key: str, test: str, passed: Callable[[Answer], bool], limit: int) -> Steps:
        """Ask the same thing every tick until the answer passes."""
        self.steps.append({"tick_until": test, "max": limit, "as": key})
        if self.buf:
            yield 1
        t0 = self.flushed
        while True:
            a = self.ask(test)
            yield 1
            if passed(a) or self.flushed - t0 >= limit:
                self.observed[key] = self.flushed - t0 if passed(a) else None
                return

    def helper(self, action: str, **params: Any) -> Generator[int, None, Any]:
        self.steps.append({"helper": {"action": action, **params}})
        job = self.lab.pool.submit(self.lab.helper.call, action, **params)  # type: ignore[union-attr]
        while not job.done():
            yield 1
        return job.result()

    def me(self, reads: Dict[str, str]) -> Steps:
        """Read from the helper's own data: from the file the server saves, where commands cannot read a player."""
        if self.v.old:
            self.cmd("save-all")
            yield 1
            nbt = parse_nbt(zlib.decompress(self.lab.playerdata.read_bytes(), 31))
        else:
            a = self.see(HELPER)
            yield 1
            nbt = a.nbt
        for k, path in reads.items():
            self.steps.append({"read": "the saved data of the helper" if self.v.old else self.v.q(HELPER), "path": path, "as": k})
            self.observed[k] = clean(dig(nbt, path))

    def done(self) -> Dict[str, Any]:
        def value(v: Any) -> Any:
            return v.value(self.o) if isinstance(v, Later) else [value(x) for x in v] if isinstance(v, list) else v

        self.observed = {k: value(v) for k, v in self.observed.items()}
        self.finish()
        out: Dict[str, Any] = {"name": self.name}
        if self.note:
            out["note"] = self.note
        out["timing"] = "polled" if self.timing == "exact" and self.error else self.timing
        if self.error:
            out["error_ticks"] = self.error
        return {**out, "origin": list(self.o), "setup": self.setup_cmds, "steps": self.steps, "observed": self.observed, **self.extra}


class Job:
    def __init__(self, name: str, body: Callable[[Pen], Steps], helper: bool = False, timing: str = "exact", note: Optional[str] = None):
        """`timing`: exact probes are done again when a tick is missed, polled and end_result ones go on."""
        self.name, self.body, self.helper, self.timing, self.note = name, body, helper, timing, note
        self.tries = 0


GRID = [(x, 4, z) for z in (-16, 16, -48, 48, -80, 80) for x in (-16, 16, -48, 48, -80, 80)]


class OldLab(Lab):
    def __init__(self, rcon: LongRcon, player: str, engine: RedstoneEngine, helper: Optional[Helper], folder: Path):
        super().__init__(rcon, player, engine, helper)
        self.v = Version(rcon.game_version)
        self.folder = folder
        self.world = folder / "redstone_lab"
        self.console = Console(folder)
        self.pool = ThreadPoolExecutor(1)
        h = bytearray(hashlib.md5(f"OfflinePlayer:{HELPER}".encode()).digest())
        h[6], h[8] = h[6] & 15 | 48, h[8] & 63 | 128
        name = uuid.UUID(bytes=bytes(h))
        self.owner = str(name) if self.v.old else "[I;" + ",".join(map(str, struct.unpack(">4i", name.bytes))) + "]"
        self.playerdata = self.world / "playerdata" / f"{name}.dat"
        self.tick_lag: List[int] = []
        self.only: Optional["re.Pattern[str]"] = None

    def prepare(self, time_of_day: int = 6000) -> None:
        rules = {"doMobSpawning": "false", "doDaylightCycle": "false", "doWeatherCycle": "false", "doMobLoot": "true", "mobGriefing": "true",
                 "randomTickSpeed": 3, "spawnRadius": 0, "logAdminCommands": "false", "keepInventory": "true"}
        cmds = [f"gamerule {k} {x}" for k, x in rules.items()] + ["weather clear 1000000", "save-off", f"time set {time_of_day}", "setworldspawn 0 4 0"]
        if not self.v.old:
            cmds += ["forceload add -112 -112 111 111", "gamerule doTraderSpawning false", "gamerule doInsomnia false", "gamerule doPatrolSpawning false"]
        cmds += [self.v.kill, f"gamemode spectator {self.player}", f"tp {self.player} 0.5 44 -30.5 0 50"]
        if self.helper:
            cmds += [f"gamemode creative {HELPER}", self.park]
        self.console.send([[(c, None) for c in cmds]])
        time.sleep(3)

    park = f"tp {HELPER} 0.5 120 0.5"

    def watch(self, stop: threading.Event, lost: List[BaseException]) -> None:
        while not stop.wait(5):
            try:
                self.check_headed()
            except BaseException as e:
                lost.append(e)
                return

    def clear(self, p: Pen) -> None:  # type: ignore[override]
        r, h = p.r, p.h
        layers = min(15, 32768 // (2 * r + 1) ** 2)  # the most blocks that one fill command takes
        p.quiet(self.v.kill)
        for lo in range(0, h + 8, layers):
            p.quiet(f"fill ~{-r} ~{lo} ~{-r} ~{r} ~{min(lo + layers - 1, h + 8)} ~{r} air")
        p.quiet(f"fill ~{-r} ~-3 ~{-r} ~{r} ~-1 ~{r} smooth_stone", *p.outside)

    def life(self, p: Pen, job: Job) -> Steps:
        for _ in range(2):
            self.clear(p)
            yield 22
        p.quiet(self.v.kill)
        yield 3
        p.strict = job.timing == "exact"
        yield from job.body(p)
        self.clear(p)  # a pet left behind would go to its owner in another pen, and a conduit works far away
        yield 0

    def wash(self, p: Pen, job: Job) -> Steps:
        """Empty the pen of a try that missed a tick, before anything else runs there or the helper goes to another pen."""
        if job.helper:
            p.quiet(f"gamemode creative {HELPER}", self.park)
        for _ in range(2):  # the second time for what the first one dropped
            self.clear(p)
            yield 22

    def wash_all(self, grid: Sequence[R.Pos], r: int, h: int) -> None:
        """Empty every pen that this run or an earlier one may have used, whatever ended it."""
        pens = [Pen(self, "wash", o, 15, 25) for o in GRID] + [Pen(self, "wash", o, r, h) for o in grid if o not in GRID or r > 15 or h > 25]
        for _ in range(2):
            self.console.send([[(self.v.kill, None)]])
            for i in range(0, len(pens), 3):
                for p in pens[i:i + 3]:
                    p.buf = []
                    self.clear(p)
                self.console.send([p.buf for p in pens[i:i + 3]])
            time.sleep(1.2)

    def run(self, jobs: Sequence[Job], grid: Sequence[R.Pos] = GRID, r: int = 15, h: int = 15) -> List[Dict[str, Any]]:
        """Run the jobs side by side. Nothing of it counts unless the rendered client was online from start to end."""
        if self.only:
            jobs = [j for j in jobs if self.only.fullmatch(j.name)]
            if not jobs:
                return []
        self.check_headed()
        stop, lost = threading.Event(), []  # type: ignore[var-annotated]
        watcher = threading.Thread(target=self.watch, args=(stop, lost), daemon=True)
        watcher.start()
        try:
            self.wash_all(grid, r, h)
            out = self.play(jobs, grid, r, h, lost)
        finally:
            stop.set()
            watcher.join()
        if lost:
            raise lost[0]
        self.check_headed()
        return out

    def play(self, jobs: Sequence[Job], grid: Sequence[R.Pos], r: int, h: int, lost: Sequence[BaseException] = ()) -> List[Dict[str, Any]]:
        """One batch of commands per tick, until every job is finished."""
        gc.collect()
        gc.disable()
        finished: Dict[str, Pen] = {}
        queue, free, active = list(jobs), list(grid), []  # type: ignore[var-annotated]
        helper_busy = False
        try:
            _, now, _ = self.console.send([])
            while queue or active:
                if lost:
                    raise lost[0]
                started = 0
                while free and started < 3:  # a few per tick: clearing a pen takes the server a moment
                    job = next((j for j in queue if not (j.helper and helper_busy)), None)
                    if job is None:
                        break
                    queue.remove(job)
                    job.tries += 1
                    p = Pen(self, job.name, free.pop(0), r, h)
                    p.timing, p.note = job.timing, job.note
                    helper_busy |= job.helper
                    active.append([now + 1, p, job, self.life(p, job)])
                    started += 1
                target = now + 1
                due, redo = [], []
                for task in list(active):
                    at, p, job, gen = task
                    if at > target:
                        continue
                    if at < target and p.strict:
                        redo.append(task)
                        continue
                    was, started_at = p.strict, at if p.timing == "polled" and p.setup_cmds else 0
                    try:
                        wait = next(gen)
                    except StopIteration:
                        if p.failed:
                            queue.insert(0, job)
                        else:
                            finished[job.name] = p
                        active.remove(task)
                        free.append(p.o)
                        helper_busy &= not job.helper
                        continue
                    due.append((task, was, wait, started_at))
                begin, end, said = self.console.send([task[1].buf for task, *_ in due])
                for (task, was, wait, planned), lines in zip(due, said):
                    p = task[1]
                    for line in lines:
                        if p.v.errors.search(line) and p.setup_cmds:
                            raise RuntimeError(f"{p.name}: {line}\n  " + "\n  ".join(c for c, a in p.buf if a is None)[:3000])
                    p.buf = []
                    late = end - target if was else end - begin
                    if planned:
                        p.error = max(p.error, end - planned)
                    p.flushed = end
                    task[0] = end + max(1, wait)
                    if late and p.strict and task not in redo:
                        redo.append(task)
                    elif wait == 0:
                        p.strict = False
                for task in redo:
                    _, p, job, gen = task
                    gen.close()
                    print(f"    {job.name}: try {job.tries} in pen {p.o} missed a tick", flush=True)
                    if job.tries >= 12:
                        raise Late(f"{job.name}: missed a tick {job.tries} times")
                    p.failed, p.strict, p.buf = True, False, []
                    task[0], task[3] = end + 1, self.wash(p, job)
                    self.tick_lag.append(end - target)
                now = end
                if end - begin > 1 or end - target > 4:
                    print(f"    slow batch: {begin}..{end} for {target}, {sum(len(t[0][1].buf) for t in due)} commands", flush=True)
        finally:
            gc.enable()
        if self.helper.proc.poll() is not None:
            raise RuntimeError("helper player stopped, so the probes that need it are worth nothing")
        return [finished[j.name].done() for j in jobs]


# ------------------------------------------------------------------------------------------------------ breeding

def breeders(v: Version) -> Dict[str, Tuple[Tuple[str, str], Tuple[str, str], Tuple[str, ...]]]:
    """Name: the two parents as (mob, extra data), the fields that a child can inherit."""
    pick = {k: R.BREEDERS[k] for k in ("cow", "pig", "sheep", "chicken", "rabbit")}
    pick["mooshroom"] = R.BREEDERS["mooshroom"] if v.n == 16 else (("mooshroom", ""), ("mooshroom", ""), ())
    pick["wolf"] = (("wolf", f"{v.owner},CollarColor:14b"), ("wolf", f"{v.owner},CollarColor:11b"), ("CollarColor", "Sitting"))
    colour = [f",CollarColor:{c}b" if v.n == 16 else "" for c in (14, 11)]
    pick["cat"] = (("cat", f"{v.owner},CatType:1{colour[0]}"), ("cat", f"{v.owner},CatType:2{colour[1]}"), ("CatType", "CollarColor", "Sitting"))
    if v.n >= 12:
        pick["llama"] = R.BREEDERS["llama"]
    if v.n == 16:
        pick.update({k: R.BREEDERS[k] for k in ("ocelot", "fox", "bee", "hoglin", "strider", "turtle", "trader_llama_llama", "llama_trader_llama")})
        pick["hoglin"] = tuple((m, x + ",PersistenceRequired:1b") for m, x in pick["hoglin"][:2]) + ((),)  # type: ignore[assignment]
        pick["panda"] = (("panda", 'MainGene:"lazy",HiddenGene:"brown"'), ("panda", 'MainGene:"playful",HiddenGene:"brown"'), ("MainGene", "HiddenGene"))
    return pick


def breed(v: Version, name: str, a: Tuple[str, str], b: Tuple[str, str], child: Optional[str], fields: Sequence[str], attrs: Sequence[str] = (),
          closed: bool = True, loves: int = 600) -> Job:
    pet = "OWNER_UUID" in a[1]
    turtle = a[0] == "turtle"

    def body(p: Pen) -> Steps:
        if closed:
            p.setup(*room(4, 4, 4))
        if a[0] == "panda":  # pandas only breed near bamboo
            p.setup("setblock ~3 ~-1 ~3 dirt", "setblock ~3 ~ ~3 bamboo")
        if pet:
            p.setup(f"gamemode creative {HELPER}", f"tp {HELPER} ~3.5 ~ ~3.5")
        for tag, x, (mob, extra) in (("a", -0.5, a), ("b", 1.5, b)):
            p.setup(v.summon(mob, x, 0, 0.5, f"Age:0,InLove:{loves}{',' + extra if extra else ''}", tag))
        sels = {t: v.sel(m[0] if v.n == 8 else None, t) for t, m in (("a", a), ("b", b))}
        kids = sorted({child, *((a[0], b[0]) if "llama" in name else ())} if child else ())
        see = dict(sels, orb=v.sel("experience_orb"), **{f"child_{k}": v.sel(k, child=True) for k in kids})
        # Every poll also looks at everything else, so that all values come from the tick of the birth itself.
        p.steps.append({"tick_until": "a parent has HasEgg" if turtle else " or ".join(f"an answer to {v.q(see[f'child_{k}'])}" for k in kids),
                        "max": 400, "as": "birth_tick", "polled_from": 50})
        yield 50
        t0 = p.flushed
        while True:
            rows = {k: p.see(s) for k, s in see.items()}
            count = p.ask(v.count("experience_orb"))
            yield 1
            born = any(rows[t].has("HasEgg: 1b") for t in "ab") if turtle else any(rows[f"child_{k}"].found for k in kids)
            if born or p.flushed - t0 >= 400:
                break
        p.observed["birth_tick"] = p.flushed - t0 if born else None
        for t in "ab":
            for k in ("Pos", "Age", "InLove", *(["HasEgg"] if turtle else [])):
                p.keep(f"{t}_{k}", rows[t], sels[t], k)
        if born:
            if not turtle:
                got = next(k for k in kids if rows[f"child_{k}"].found)
                if len(kids) > 1:
                    p.observed["child_kind"] = got
                answer, sel = rows[f"child_{got}"], see[f"child_{got}"]
                for k in ("Pos", "Age", v.health, *fields):
                    p.keep(f"child_{'Health' if k == v.health else k}", answer, sel, k)
                for at in attrs:
                    p.keep(f"child_{at}", answer, sel, f"Attributes[Name={v.attr(at)}].Base")
                if pet:
                    p.observed["child_has_owner"] = any('OwnerUUID:"' in x and 'OwnerUUID:""' not in x or "Owner: [I;" in x for x in answer.lines)
            p.steps.append({"read": v.count("experience_orb"), "as": "xp_orbs"})
            p.observed["xp_orbs"] = count.count
            p.keep("xp_value", rows["orb"], see["orb"], "Value")
            p.keep("xp_Pos", rows["orb"], see["orb"], "Pos")
        if pet:
            p.cmd(OldLab.park)

    note = "birth_tick is the tick in which a parent gets HasEgg" if turtle else "the owner is the helper, who stands in the room" if pet else None
    return Job(name, body, helper=pet, note=note)


def breeding(lab: OldLab) -> List[Dict[str, Any]]:
    v = lab.v
    jobs = []
    for mob, (a, b, fields) in breeders(v).items():
        jobs += [breed(v, f"breed_{mob}_{i}", a, b, None if mob == "turtle" else a[0], fields) for i in range(3)]

    def horse(kind: str, stats: Dict[str, float]) -> Tuple[str, str]:
        variant = f",Variant:{int(stats['Variant'])}" if kind == "horse" else ""
        return kind, f"Tame:1b,{v.stats(stats)}{variant}"

    for name, kinds, child, n in (("donkey", ("donkey", "donkey"), "donkey", 3), ("horse_donkey", ("horse", "donkey"), "mule", 3), ("horse", ("horse", "horse"), "horse", 40)):
        fields = ("Tame", "Bred", *(["Variant"] if child == "horse" else []))
        jobs += [breed(v, f"breed_{name}_{i:0{2 if n > 9 else 1}d}", horse(kinds[0], PARENT_A), horse(kinds[1], PARENT_B), child, fields, R.ATTRS, closed=False) for i in range(n)]
    if v.n >= 12:
        llamas = [("llama", f"Tame:1b,Strength:{s},Variant:{c},{v.stats(stats)}") for stats, s, c in ((PARENT_A, 5, 0), (PARENT_B, 2, 3))]
        jobs += [breed(v, f"breed_llama_strength_{i:02d}", llamas[0], llamas[1], "llama", ("Strength", "Variant"), R.ATTRS) for i in range(20)]
    return lab.run(jobs)


# ----------------------------------------------------------------------------------- traders, tables and anvils

def traders(lab: OldLab) -> List[Dict[str, Any]]:
    def body(p: Pen) -> Steps:
        p.setup(p.v.summon("wandering_trader", 0.5, 0, 0.5, "NoAI:0b"))
        yield from p.tick(1)
        p.read("Recipes", p.v.sel("wandering_trader"), "Offers.Recipes")
        p.read("DespawnDelay", p.v.sel("wandering_trader"), "DespawnDelay")

    return lab.run([Job(f"summoned_trader_{i:02d}", body) for i in range(12)]) if lab.v.n == 16 else []


def enchanting(lab: OldLab) -> List[Dict[str, Any]]:
    v = lab.v
    ring = [(x, y, z) for y in (0, 1) for x in range(-2, 3) for z in range(-2, 3) if 2 in (abs(x), abs(z))][:15]
    items = ("diamond_sword", "iron_pickaxe", "bow", "golden_chestplate", "book", "leather_boots", "trident" if v.n == 16 else "fishing_rod")
    lapis = "dye" if v.old else "lapis_lazuli"

    def one(i: int, shelves: int, item: str) -> Job:
        def body(p: Pen) -> Steps:
            p.setup("setblock ~ ~ ~ enchanting_table", *(f"setblock ~{x} ~{y} ~{z} bookshelf" for x, y, z in ring[:shelves]),
                    f"gamemode survival {HELPER}", f"clear {HELPER}", *v.levels(100), v.give(0, item), v.give(1, "lapis_lazuli", 64), f"tp {HELPER} ~0.5 ~ ~1.5 180 20")
            p.observed.update(shelves=shelves, item=item)
            yield 10
            yield from p.me({"XpSeed": "XpSeed"})
            r = yield from p.helper("enchant", item=item, slot=3 if i % 2 == 0 else 1 + i // 2 % 2, lapis=lapis)
            p.observed.update(offers=r["offers"], clicked=r["clicked"], seed_shown_to_client=r["seed"])
            yield 2
            if v.n == 8:  # closing the table throws the items on the ground, and they cannot be picked up for 40 ticks
                p.cmd(f"tp {v.sel('item', many=True)} ~0.5 ~ ~1.5")
                yield 50
            got = "enchanted_book" if item == "book" else item
            yield from p.me({"result": f"Inventory[id=minecraft:{got}].tag", "XpSeed_after": "XpSeed", "XpLevel_after": "XpLevel", "lapis_after": f"Inventory[id=minecraft:{lapis}].Count"})
            p.cmd(f"clear {HELPER}", f"gamemode creative {HELPER}", OldLab.park)

        return Job(f"enchant_{i:02d}", body, helper=True, timing="end_result",
                   note="offers = [cost, clue enchantment, clue level] of the three slots; clicked = the slot (1 to 3); seed_shown_to_client is cut to 16 bits with the lowest four bits cleared")

    return lab.run([one(i, s, it) for i, (it, s) in enumerate((it, s) for it in items for s in (0, 5, 15))])


def anvils(lab: OldLab) -> List[Dict[str, Any]]:
    v = lab.v
    kinds = ("anvil", "chipped_anvil", "damaged_anvil")

    def look(p: Pen, x: int, z: int) -> Callable[[], str]:
        """What stands at y = ~: one of `kinds` or air."""
        if v.old:
            a = p.ask(f"testforblock ~{x} ~ ~{z} anvil 0")

            def name() -> str:
                if a.has("Successfully"):
                    return "anvil"
                m = re.search(r"had the data value of (\d+)", " ".join(a.lines))
                return kinds[int(m.group(1)) >> 2] if m else "air"
            return name
        tests = {k: p.ask(f"execute if block ~{x} ~ ~{z} {k}") for k in kinds}
        return lambda: next((k for k, t in tests.items() if t.has("passed")), "air")

    def fall(h: int) -> Job:
        cells = [(x, z) for x in range(-9, 10, 2) for z in (-1, 1)]

        def body(p: Pen) -> Steps:
            p.setup(*(f"setblock ~{x} ~{h} ~{z} anvil" for x, z in cells))
            yield from p.tick(80)
            seen = [look(p, x, z) for x, z in cells]
            p.steps.append({"count_blocks": "the block at y = ~ below every placed anvil", "as": "counts"})
            yield 1
            names = [s() for s in seen]
            p.observed["counts"] = {k: names.count(k) for k in (*kinds, "air")}

        return Job(f"anvil_wear_{h:02d}", body, note="20 anvils dropped h blocks onto stone; counts of what is there after 80 ticks")

    near = [f"gamemode survival {HELPER}", f"clear {HELPER}", f"tp {HELPER} ~0.5 ~ ~2.5", "setblock ~ ~ ~ anvil"]
    sharp = '{id:16s,lvl:1s}' if v.old else '{id:"minecraft:sharpness",lvl:1s}'

    def cost(a: int, b: int) -> Job:
        def body(p: Pen) -> Steps:
            p.setup(*near, *v.levels(100), v.give(0, "diamond_sword", 1, f"{{RepairCost:{a}}}"), v.give(1, "enchanted_book", 1, f"{{RepairCost:{b},StoredEnchantments:[{sharp}]}}"))
            yield 10
            p.observed["accepted"] = yield from p.helper("anvil", first="diamond_sword", second="enchanted_book")
            yield 2
            yield from p.me({"sword": "Inventory[id=minecraft:diamond_sword].tag", "levels_left": "XpLevel"})

        return Job(f"anvil_repair_cost_{a}_{b}", body, helper=True, timing="end_result", note="diamond sword (repair cost a) + sharpness 1 book (repair cost b)")

    def wear(uses: int) -> Job:
        def body(p: Pen) -> Steps:
            p.setup(*near)
            counts = dict.fromkeys((*kinds, "air"), 0)
            yield 10
            i = missed = 0
            while i < uses:
                p.quiet("setblock ~ ~ ~ air", "setblock ~ ~ ~ anvil", *v.levels(100), f"clear {HELPER}", v.give(0, "stick"))
                yield 3
                before = len(p.steps)
                ok = yield from p.helper("anvil", first="stick", name=f"n{i}")
                del p.steps[before:]
                if not ok:  # the game had not shown a result yet, so nothing was used
                    missed += 1
                    if missed > 5:
                        raise RuntimeError("the helper cannot rename items")
                    continue
                i += 1
                yield 1
                seen = look(p, 0, 0)
                yield 1
                counts[seen()] += 1
            p.steps.append({"helper": {"action": "anvil", "first": "stick", "name": "<new name>"}, "times": uses, "as": "counts"})
            p.observed["counts"] = counts
            p.cmd(f"clear {HELPER}", f"gamemode creative {HELPER}", OldLab.park)

        return Job("anvil_wear_per_use", body, helper=True, timing="end_result", note="one rename per use, a fresh anvil each time; what the anvil is afterwards")

    out = lab.run([fall(h) for h in (3, 10, 20)], h=22)
    return out + lab.run([*(cost(a, b) for a, b in ((0, 0), (1, 0), (0, 1), (3, 0), (3, 7), (7, 0), (15, 0), (31, 0))), wear(40)])


# ------------------------------------------------------------------------------------------------ mobs and physics

def conduit(lab: OldLab) -> List[Dict[str, Any]]:
    v = lab.v
    if v.n != 16:
        return []
    frame = R.conduit_frame()

    def build(p: Pen, n: int) -> None:
        p.setup("fill ~-4 ~2 ~-4 ~4 ~10 ~4 glass", "fill ~-3 ~3 ~-3 ~3 ~9 ~3 water",
                *(f"setblock ~{x} ~{y + 6} ~{z} prismarine" for x, y, z in frame[:n]), "setblock ~ ~6 ~ conduit")

    def hit(n: int, i: int) -> Job:
        def body(p: Pen) -> Steps:
            build(p, n)
            p.setup(v.summon("drowned", 3.5, 6, 3.5, f"NoAI:1b,PersistenceRequired:1b,{v.stats({'max_health': 1000})}"))
            yield from p.each_tick(200, {"Health": (v.sel("drowned"), "Health"), "game_time": ("gametime", "")})
        return Job(f"conduit_hits_drowned_frame_{n}_{i}", body)

    def power(n: int, d: int) -> Job:
        def body(p: Pen) -> Steps:
            p.outside = [f"fill ~{d - 1} ~5 ~-1 ~{d + 1} ~8 ~1 air"]
            build(p, n)
            if d > 3:
                p.setup(f"fill ~{d - 1} ~5 ~-1 ~{d + 1} ~8 ~1 glass", f"fill ~{d} ~6 ~ ~{d} ~7 ~ water")
            p.setup(f"gamemode creative {HELPER}", f"effect clear {HELPER}", f"tp {HELPER} ~{d}.5 ~6 ~0.5")
            yield from p.each_tick(85, {"game_time": ("gametime", ""), "conduit_power": (HELPER, "ActiveEffects[Id=29].Duration")})
            p.cmd(OldLab.park, f"fill ~{d - 1} ~5 ~-1 ~{d + 1} ~8 ~1 air")
        return Job(f"conduit_power_frame_{n}_distance_{d}", body, helper=True, note="helper stands in water d blocks away along x")

    hits = lab.run([hit(41, 0), hit(42, 0), hit(42, 1)])
    return hits + lab.run([power(n, d) for n, d in ((15, 3), (16, 3), (16, 31), (16, 33), (21, 47), (21, 49), (42, 94), (42, 97))], [(-80, 4, 0)])


def mobs(lab: OldLab) -> List[Dict[str, Any]]:
    v = lab.v

    def bat(d: int, i: int) -> Job:
        def body(p: Pen) -> Steps:
            p.setup(f"gamemode survival {HELPER}", f"tp {HELPER} ~{d}.5 ~3.1 ~0.5", "setblock ~ ~4 ~ stone", v.summon("bat", 0.5, 3.1, 0.5, "BatFlags:1b"))
            yield from p.each_tick(60, {"BatFlags": (v.sel("bat"), "BatFlags"), "Pos": (v.sel("bat"), "Pos")})
            p.cmd(f"gamemode creative {HELPER}", OldLab.park)
        return Job(f"bat_hanging_player_{d}_{i}", body, helper=True, note="the only player who is not a spectator stands d blocks away along x, feet at the height of the bat")

    def convert(a: str, b: str, setup: Sequence[str], reads: Sequence[str]) -> Job:
        def body(p: Pen) -> Steps:
            p.setup(*setup, v.summon(a, 0.5, 0, 0.5, "PersistenceRequired:1b"))
            yield from p.each_tick(5, {k: (v.sel(a), k) for k in reads})
            test = f"execute if entity {v.sel(b)}"
            yield from p.until(f"ticks_to_{b}_after_5", test, lambda x: x.has("passed"), 1200)
        return Job(f"{a}_to_{b}", body, timing="polled")

    def regrow(p: Pen) -> Steps:
        cells = [(x, z) for x in (-8, -4, 0, 4, 8) for z in (-3, 3)]
        for i, (x, z) in enumerate(cells):
            p.setup(*glass_cell(x, z), f"setblock ~{x} ~-1 ~{z} grass_block", v.summon("sheep", x + 0.5, 0, z + 0.5, "Sheared:1b", f"s{i}"))
        regrown: List[Optional[int]] = [None] * len(cells)
        yield 1
        t0 = p.flushed
        while None in regrown and p.flushed - t0 < 6000:
            asked = {i: p.see(v.sel("sheep", f"s{i}")) for i, x in enumerate(regrown) if x is None}
            yield 1
            for i, a in asked.items():
                if a.has("Sheared:0b") or a.has("Sheared: 0b"):
                    regrown[i] = p.flushed - t0
        p.steps.append({"each_tick": p.flushed - t0, "record": "the tick at which sheep s0..s9 has Sheared:0b", "as": "regrown"})
        p.observed["regrown"] = regrown

    jobs = [Job("sheep_regrow", regrow, timing="polled", note="ten sheared adults, each alone on one grass block; regrown[i] = the tick at which sheep i has wool again, at most 6000")]
    jobs += [bat(d, i) for d in (5, 3) for i in range(3)]
    if v.n == 16:
        jobs.append(convert("zombie", "drowned", glass_cell(0, 0, 4) + ["fill ~ ~ ~ ~ ~3 ~ water"], ("InWaterTime", "DrownedConversionTime")))
        jobs.append(convert("piglin", "zombified_piglin", ["fill ~-2 ~ ~-2 ~2 ~4 ~2 glass", "fill ~-1 ~ ~-1 ~1 ~3 ~1 air"], ("TimeInOverworld",)))
    return lab.run(jobs + pets(v))


def pets(v: Version) -> List[Job]:
    def follow(kind: str, d: int, i: int) -> Job:
        def body(p: Pen) -> Steps:
            p.quiet(f"gamemode spectator {HELPER}", f"tp {HELPER} ~{0.5 + d / 2:g} ~ ~0.5")  # shakes a parrot off the shoulder
            yield 20
            p.quiet(v.kill)
            yield 2
            p.setup(f"gamemode creative {HELPER}", f"tp {HELPER} ~{0.5 + d / 2:g} ~ ~0.5", v.summon(kind, 0.5 - d / 2, 0, 0.5, f"{v.owner},Age:0,OnGround:1b,PersistenceRequired:1b", "p"))
            p.observed["owner_Pos"] = [0.5 + d / 2, 0.0, 0.5]
            sel = v.sel(kind, "p")
            yield from p.each_tick(100, {"Pos": (sel, "Pos"), "OnGround": (sel, "OnGround")}, digits=4)
            p.cmd(OldLab.park)

            def finish() -> None:
                """A step of more than 1.5 blocks in one tick is a teleport."""
                path = [[0.5 - d / 2, 0.0, 0.5], *p.observed["Pos"]]
                own = [math.floor(c) for c in p.observed["owner_Pos"]]
                p.observed["teleport_tick"] = p.observed["landing_offset"] = None
                for t, (one, two) in enumerate(zip(path, path[1:]), 1):
                    if one and two and math.dist(one, two) > 1.5:
                        p.observed.update(teleport_tick=t, landing_offset=[math.floor(c) - o for c, o in zip(two, own)])
                        break

            p.finish = finish

        return Job(f"pet_follow_{kind}_{d}_{i}", body, helper=True, note="distance along x, centre to centre; the owner stands still")

    return [follow(kind, d, i) for kind in ("wolf", "cat", "parrot")[:2 if v.n == 8 else 3] for d in (9, 11, 15) for i in range(3)]


def physics(lab: OldLab) -> List[Dict[str, Any]]:
    v = lab.v

    def tnt(p: Pen) -> Steps:
        p.setup("setblock ~ ~ ~ tnt", "setblock ~ ~-1 ~ redstone_block")
        yield from p.each_tick(85, {"fuse": (v.sel("tnt"), "Fuse"), "Pos": (v.sel("tnt"), "Pos")})

    def sand(h: int) -> Job:
        def body(p: Pen) -> Steps:
            p.setup(f"setblock ~ ~{h} ~ sand")
            sel = v.sel("falling_block")
            seen = [False]

            def gone(row: Dict[str, Answer]) -> bool:
                seen[0] |= row["Pos"].found
                return seen[0] and not row["Pos"].found

            yield from p.each_tick(60, {"Pos": (sel, "Pos")}, stop=gone)
        return Job(f"sand_drop_{h:02d}", body, note="placed h blocks above its landing place; Pos = null before the block starts to fall and once it has landed")

    def cart(rest: bool) -> Job:
        def body(p: Pen) -> Steps:
            power = "fill ~-20 ~-1 ~ ~20 ~-1 ~ redstone_block"
            rails = "fill ~-20 ~ ~ ~20 ~ ~ powered_rail[shape=east_west]"
            p.setup(*([rails] if rest else [power, rails]), "setblock ~-21 ~ ~ stone", v.summon("minecart", -19.5, 0.0625, 0.5, "" if rest else "Motion:[0.1d,0.0d,0.0d]"))
            if rest:
                yield from p.tick(5)
                p.cmd(power)
            yield from p.each_tick(40 if rest else 100, {"Pos": (v.sel("minecart"), "Pos")})
        return Job("minecart_powered_rail_from_rest" if rest else "minecart_powered_rail_empty", body, note=(
            "the cart touches the block behind it and stands still; the rails get power before tick 1" if rest else "all rails powered; the cart starts next to a block"))

    return lab.run([Job("tnt_lit_by_redstone", tnt, note="first state one tick after the redstone block was placed"), *(sand(h) for h in (1, 3, 10))]) \
        + lab.run([cart(False), cart(True)], [(0, 4, 0)], r=25)


# ------------------------------------------------------------------------------------------------ random circuits

SPARE = 12  # ticks after a snapshot before anything happens: writing the world to disk takes the server a while
CIRCUITS = {"static": 25, "dynamic": 25, "chaos": 20, "shapes": 10, "sticky": 8, "hoppers": 7, "rails": 5}
SUBSTITUTES = {
    "1.16.5": "a redstone lamp stands for a copper bulb, glass for tinted glass",
    "1.12.2": "a redstone lamp stands for a copper bulb, glass for tinted glass, a lever for a lectern, a plain solid block for a target, slime for honey, "
              "a dropper for a barrel or a second chest; glass under dust, repeaters, comparators and rails is a plain solid block, because they cannot stand on glass",
}
SUBSTITUTES["1.8.9"] = SUBSTITUTES["1.12.2"] + "; a plain solid block also stands for an observer and for glazed terracotta"


def old_blocks(circuit: Dict[str, Any], v: Version) -> Dict[str, Any]:
    """Swap the blocks that the version does not have yet."""
    grid = {tuple(b["pos"]): b for b in circuit["blocks"]}

    def turn(b: Dict[str, Any], **new: Any) -> None:
        pos = b["pos"]
        b.clear()
        b.update(new, pos=pos)

    for pos, b in grid.items():
        t = b["type"]
        if t == "copper_bulb":
            turn(b, type="lamp", lit=False)
        elif t == "tinted_glass":
            turn(b, type="glass")
        elif not v.old:
            continue
        elif t == "lectern" or b.get("kind") == "lectern":
            turn(b, type="lever", attached="down", powered=b.get("signal", 0) > 0)
        elif t == "target" or v.n == 8 and t in ("observer", "glazed_terracotta"):
            turn(b, type="solid")
        elif t == "honey":
            turn(b, type="slime")
        elif t == "barrel" or t == "chest" and any(grid.get((pos[0] + x, pos[1], pos[2] + z), {}).get("type") == "chest" for x, z in ((1, 0), (-1, 0), (0, 1), (0, -1))):
            turn(b, type="dropper", facing="up", items=0, triggered=False)
            for inv in circuit.get("inventories", []):
                if tuple(inv["pos"]) == pos:
                    inv["size"] = 9
    if v.old:
        for pos, b in grid.items():
            if b["type"] in ("dust", "repeater", "comparator", "rail", "torch", "lever"):
                side = mc_server.DIR_OFFSETS[b.get("attached", "down")]
                under = grid.get(tuple(c + d for c, d in zip(pos, side)))  # type: ignore[arg-type]
                if under and "glass" in under["type"]:
                    turn(under, type="solid")
        for port in circuit["inputs"]:
            if port.get("kind") == "analog":
                port["kind"] = "digital"
    return circuit


class Capture:
    """Stands in for the RCON connection and writes down the block commands of deploy_circuit and set_live_input."""

    def __init__(self) -> None:
        self.cmds: List[str] = []
        self.now = 0

    def command(self, cmd: str) -> str:
        if cmd.startswith("time query"):
            return f"The time is {self.now}"
        if cmd.startswith("tick step"):
            self.now += int(cmd.split()[2])
            return "Stepping"
        if not cmd.startswith("fill"):
            self.cmds.append(cmd)
        return ""


ORDERS = ("as usual", "backwards", "shuffled")


def reorder(cmds: List[str], circuit: Dict[str, Any], off: R.Pos, order: int) -> List[str]:
    """The block commands of deploy_circuit in another order. Blocks that carry something still come before what they carry."""
    kinds = {tuple(b["pos"]): b["type"] for b in circuit["blocks"]}
    kind = lambda c: kinds.get(tuple(int(x) - o for x, o in zip(c.split()[1:4], off)))  # type: ignore[arg-type]
    blocks = [c for c in cmds if c.startswith("setblock")]
    cut = next((i for i, c in enumerate(blocks) if kind(c) in mc_server.DEPENDENT_TYPES), len(blocks))
    parts = [blocks[:cut], blocks[cut:]]
    for part in parts:
        if order == 1:
            part.reverse()
        elif order == 2:
            random.Random(cut).shuffle(part)
    rails = [c for c in parts[1] if kind(c) == "rail"]
    if order and rails:
        parts[1] = rails + [c for c in parts[1] if kind(c) != "rail"]
    at = max((i + 1 for i, c in enumerate(parts[1]) if kind(c) == "rail"), default=0)
    parts[1][at:at] = rails  # a new rail turns towards its neighbours by itself; a second setblock, before anything has power, puts it back
    return parts[0] + parts[1] + [c for c in cmds if not c.startswith("setblock")]


class Circuit:
    def __init__(self, mode: str, seed: int, v: Version, order: int = 0):
        self.mode, self.seed, self.v, self.order = mode, seed, v, order
        circuit, self.settle, self.inputs = R.fuzz_case(mode, seed, PROFILES[v.name])
        self.circuit = old_blocks(circuit, v)
        at = [b["pos"] for b in circuit["blocks"]]
        self.lo = [min(p[i] for p in at) - (i != 1) for i in range(3)]
        self.hi = [max(p[i] for p in at) + (2 if i == 1 else 1) for i in range(3)]
        self.saves: List[Tuple[bytes, Optional[Answer]]] = []

    def real(self, cmds: Sequence[str]) -> List[str]:
        return [self.v.spell(R.dialect(c, self.v.name).replace(" replace", "").replace("minecraft:", "")) for c in cmds]

    def deploy(self, origin: R.Pos) -> List[str]:
        """Commands that build the circuit with its lowest corner at `origin`."""
        to = Capture()
        self.origin = origin
        self.off = mc_server.deploy_circuit(to, self.circuit, origin=origin)  # type: ignore[arg-type]
        cmds = self.real(reorder(to.cmds, self.circuit, self.off, self.order))
        cell = lambda pos: " ".join(f"{a + b:g}" if isinstance(a, int) else f"{a + b:.4f}" for a, b in zip(pos, self.off))
        for inv in self.circuit.get("inventories", []):
            for s in inv["slots"]:
                slot = f"slot.container.{s['slot']} {s['item']} {s['count']} 0" if self.v.old else f"container.{s['slot']} {s['item']} {s['count']}"
                cmds.append(f"replaceitem block {cell(inv['pos'])} {slot}")
        for e in self.circuit.get("entities", []):
            kind = self.v.kind("chest_minecart" if e["variant"] == "chest" else "minecart")
            cmds.append(f"summon {kind} {cell(e['pos'])} {{Motion:[{e['vel'][0]}d,0d,0d]}}")
        return cmds

    def set(self, values: Dict[str, int]) -> List[str]:
        to = Capture()
        for port, value in values.items():
            mc_server.set_live_input(to, self.circuit, self.off, port, value)  # type: ignore[arg-type]
        return self.real(to.cmds)

    def box(self) -> str:
        x, y, z = self.origin
        return f"x={x - 4},y={y - 1},z={z - 4},dx=14,dy=12,dz=14"

    def states(self, chunk: Chunk) -> Dict[R.Pos, Tuple[str, Dict[str, Any]]]:
        rng = [range(a, b + 1) for a, b in zip(self.lo, self.hi)]
        return {(x, y, z): chunk.state(x + self.off[0], y + self.off[1], z + self.off[2]) for x in rng[0] for y in rng[1] for z in rng[2]}

    def contents(self, chunk: Chunk, cart: Optional[Answer]) -> Dict[str, Any]:
        out: Dict[str, Any] = {}
        boxes = {tuple(b["pos"]) for b in self.circuit["blocks"] if b["type"] in ("hopper", "barrel", "chest", "dropper")}
        if boxes:
            out["inventories"] = {}
            for te in sorted(chunk.level["TileEntities"], key=lambda t: (t["x"], t["y"], t["z"])):
                pos = tuple(te[k] - o for k, o in zip("xyz", self.off))
                if pos in boxes and te.get("Items"):
                    out["inventories"][",".join(map(str, pos))] = [[i["Slot"], i["id"].removeprefix("minecraft:"), i["Count"]] for i in te["Items"]]
        if cart is not None:
            pos = dig(cart.nbt, "Pos")
            out["cart_pos"] = pos and [round(c - o, 4) for c, o in zip(pos, self.off)]
        return out

    def result(self, engine: RedstoneEngine) -> Dict[str, Any]:
        """Compare every snapshot with the engine on the same schedule, and write the probe."""
        import differential_fuzzer as fuzz

        steps: List[Dict[str, Any]] = [{"tick": self.settle}]
        observed: Dict[str, Any] = {"cells": []}
        settled, diffs, schedule, t, n = True, [], [], self.settle, 0  # type: ignore[var-annotated]
        own = [tuple(b["pos"]) for b in self.circuit["blocks"]]

        def snapshot(key: str) -> Tuple[Dict[R.Pos, Any], Dict[str, Any]]:
            packed, cart = self.saves[n]
            chunk = Chunk(packed, self.v)
            snap = self.states(chunk)
            num = lambda c: R.PALETTE.setdefault(R.block_state(*snap[c]), len(R.PALETTE))
            steps.append({"read_cells": key})
            observed.setdefault(key, []).append({"blocks": [num(c) for c in own], "elsewhere": {
                ",".join(map(str, c)): num(c) for c in sorted(snap) if c not in owned and snap[c][0] != "air"}})
            held = self.contents(chunk, cart)
            if held:
                steps.append({"read_contents": "contents"})
                observed.setdefault("contents", []).append(held)
            return snap, held

        owned = set(own)
        for inp, dt in self.inputs:
            schedule += [{"tick": t + 1, "port": k, "value": x} for k, x in inp.items()]
            steps += [{"inputs": inp}, {"tick": dt}]
            t += dt
            if dt < 10:
                continue
            snap, held = snapshot("cells")
            n += 1
            eng = engine.simulate(self.circuit, ticks=t, schedule=schedule, version=PROFILES[self.v.name])
            settled &= bool(eng.get("quiescent")) and not int(eng.get("burnout_count", 0))
            bad = fuzz.compare_states(eng["final_circuit"]["blocks"], snap) + (R.compare_contents(self.circuit, eng["final_circuit"], held) if held else [])
            if bad and not diffs:
                diffs = [{"snapshot": n - 1, "pos": d["pos"], "engine": d["rs"], "game": d["mc"]} for d in bad]
            steps.append({"tick": SPARE})
            t += SPARE
        snapshot(f"cells_{SPARE + 1}_ticks_later")
        return {"name": f"fuzz_{self.mode}_{self.seed}", "timing": "exact", "origin": list(self.origin), "setup": [{"deploy_circuit": self.circuit}],
                "steps": steps, "observed": observed, "engine": {"settles": settled, "diffs": diffs}}


def circuit_wave(lab: OldLab, circuits: Sequence[Circuit], shift: int) -> List[Dict[str, Any]]:
    """Up to 16 circuits of one mode at once, one per chunk. They share one schedule, so that one save of the world serves all of them."""
    spots = [(x * 16 + 4, 4, z * 16 + 4) for z in range(-2, 2) for x in range(-2, 2)]

    def body(p: Pen) -> Steps:
        for c in circuits:
            c.saves = []
        inert = re.compile(r" (?:obsidian|minecraft:obsidian)$")
        late = []
        for i, c in enumerate(circuits):
            cmds = c.deploy(spots[(i + shift) % 16])
            p.quiet(*(x for x in cmds if inert.search(x) and x.split()[2] == "4"))  # the floor changes nothing, and saves time in the tick that matters
            late.append([x for x in cmds if not (inert.search(x) and x.split()[2] == "4")])
        yield 20
        p.buf += [(x, None) for cmds in late for x in cmds]
        p.setup_cmds = ["circuits"]
        yield circuits[0].settle
        inputs = [c.inputs for c in circuits]

        def save() -> Steps:
            p.buf.append(("save-all flush", None))
            carts = []
            for c in circuits:
                kind = next((("chest_minecart" if e["variant"] == "chest" else "minecart") for e in c.circuit.get("entities", [])), None)
                a = Answer() if kind else None
                if a:
                    p.buf.append((p.v.q(p.v.sel(kind)).replace("@e[", f"@e[{c.box()},"), a))
                carts.append(a)
            yield 1
            for c, a in zip(circuits, carts):
                c.saves.append((read_chunk(lab.world, c.origin[0] >> 4, c.origin[2] >> 4), a))

        for k in range(len(inputs[0])):
            for c, steps in zip(circuits, inputs):
                p.buf += [(x, None) for x in c.set(steps[k][0])]
            dt = inputs[0][k][1]
            yield dt
            if dt >= 10:
                yield from save()
                if k + 1 < len(inputs[0]):
                    yield SPARE - 1
        yield SPARE
        yield from save()

    lab.run([Job(f"circuits_{circuits[0].mode}_{circuits[0].seed}", body)], [(0, 4, 0)], r=34, h=10)
    return [c.result(lab.engine) for c in circuits]


def circuits(lab: OldLab) -> List[Dict[str, Any]]:
    v, first = lab.v, 5000
    runs: Dict[Tuple[str, int], List[Dict[str, Any]]] = {}
    for mode, n in CIRCUITS.items():
        for lo in range(first, first + n, 16):
            for turn, order in enumerate((0, 0, 1, 2)):  # every circuit that differs once more, and in two other building orders
                todo = [s for s in range(lo, min(lo + 16, first + n)) if not turn or runs[mode, s][0]["engine"]["diffs"]]
                if todo:
                    for s, p in zip(todo, circuit_wave(lab, [Circuit(mode, s, v, order) for s in todo], 5 * (turn == 1))):
                        runs.setdefault((mode, s), []).append(p)
    for ps in runs.values():
        if len(ps) > 1:
            ps[0]["other_build_orders"] = {name: {"ends_like_this_one": p["observed"] == ps[0]["observed"], "diffs_to_engine": len(p["engine"]["diffs"])}
                                           for name, p in zip(ORDERS[1:], ps[2:])}
    lab.summary["circuit_blocks"] = SUBSTITUTES[v.name]
    if v.old:
        lab.summary["block_ids"] = {k: x for k, x in sorted(v.used.items())}
        lab.summary["states_not_stored"] = {k: list(x) for k, x in NOT_STORED.items()}
    known = R.fuzz_probe
    R.fuzz_probe = lambda _lab, mode, seed, *_: runs[mode, seed].pop(0)  # type: ignore[assignment]
    try:
        return R.many_fuzz_probes(lab, CIRCUITS, first, 60, 20, PROFILES[v.name], "fuzz")
    finally:
        R.fuzz_probe = known


GROUPS: Dict[str, Callable[[OldLab], List[Dict[str, Any]]]] = {
    "breeding": breeding, "traders": traders, "enchanting": enchanting, "anvils": anvils, "conduit": conduit, "mobs": mobs, "physics": physics, "circuits": circuits,
}


def replace_probes(path: Path, probes: Sequence[Dict[str, Any]], player: str) -> None:
    """Put these probes in the place of the ones with the same names."""
    head, *lines, end = path.read_text(encoding="utf-8").rstrip("\n").split("\n")
    new = {p["name"]: json.dumps(p, separators=(",", ":")) for p in probes}
    names = [json.loads(line.rstrip(","))["name"] for line in lines]
    missing = set(new) - set(names)
    if missing:
        raise RuntimeError(f"not in {path.name}: {sorted(missing)}")
    text = head + "\n" + ",\n".join(new.get(n, line.rstrip(",")) for n, line in zip(names, lines)) + f"\n{end}\n"
    json.loads(text)
    if player.lower() in text.lower() or str(Path.home()) in text:
        raise RuntimeError("refusing to save: the output contains the player name or a local path")
    path.write_text(text, encoding="utf-8")


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    ap.add_argument("--game-version", choices=sorted(PROFILES), required=True)
    ap.add_argument("--server-dir", type=Path, required=True)
    ap.add_argument("--port", type=int, default=25565)
    ap.add_argument("--rcon-port", type=int, default=25575)
    ap.add_argument("--rcon-password-file", type=Path, required=True)
    ap.add_argument("--player", help="name of the headed client's player (default: whoever is online)")
    ap.add_argument("--wait", type=float, default=180.0, help="seconds to wait for the headed client")
    ap.add_argument("--only", help="record just the probes (not circuits) whose whole name matches this pattern, and replace them in the existing file")
    args = ap.parse_args()

    rcon = LongRcon(host="127.0.0.1", port=args.rcon_port, password=args.rcon_password_file.read_text().strip())
    rcon.game_version = args.game_version
    rcon.connect()
    helper = None
    try:
        player = wait_for_headed_client(rcon, args.player, timeout_s=args.wait, mc_port=args.port)
        configure_headed_studio(rcon)
        helper = Helper(args.port, args.game_version)
        lab = OldLab(rcon, player, RedstoneEngine().start(), helper, args.server_dir)
        lab.check_headed()
        print("headed client confirmed", flush=True)
        lab.prepare()
        lab.only = re.compile(args.only) if args.only else None
        probes: List[Dict[str, Any]] = []
        for name, run in GROUPS.items():
            if lab.only and name == "circuits":
                continue
            got = run(lab)
            print(f"  {name}: {len(got)} probes", flush=True)
            probes += got
        lab.check_headed()
        if lab.only:
            replace_probes(R.OUT_DIR / f"versions_{args.game_version}.json", probes, player)
            print("replaced: " + ", ".join(p["name"] for p in probes), flush=True)
            return 0
        lab.summary["format_notes"] = NOTES
        lab.summary["not_recorded"] = NOT_RECORDED[args.game_version]
        path = R.write_section("versions_{version}", probes, player, lab.summary, args.game_version)
        print(f"{len(probes)} probes, {path.stat().st_size} bytes", flush=True)
    finally:
        if helper:
            helper.close()
        rcon.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
