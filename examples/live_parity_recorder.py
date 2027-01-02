"""Record what real Minecraft Java 1.21.4 does, as small JSON files that tests can replay without Minecraft.

Keep every other RCON connection closed during a run: vanilla mixes the answers of simultaneous connections.

A real, rendered, signed-in Minecraft client must be connected for the whole run. Every probe asserts that
before and after it runs, and a probe that loses the client is thrown away, never saved.

Usage (server already running, client already joined):
    python examples/live_parity_recorder.py --sections c d --rcon-password-file path/to/file

Output: python/tests/live_golden/<section>.json = {game_version, mode, format, probes: [{name, setup, steps, observed}]}

How to replay a probe:
  - `setup` is a list of commands run on a frozen server, then `steps` run in order. Every command runs as
    `execute positioned <origin> run <command>`, so `~` is the probe origin (a block corner). Before the setup the
    arena is empty air above a smooth_stone floor at y = ~-1, daylight and weather are fixed and mob spawning is off.
  - {"cmd": c}                      run a command
  - {"tick": n}                     advance exactly n game ticks
  - {"read": c, "as": k}            save the result of a query as observed[k]
  - {"each_tick": n, "read": {k: c}} n times: advance 1 tick, then save every query, giving one list per key;
                                    with "before": [c, ...] these commands run ahead of each of the n ticks
                                    with "append": true the values go to the end of the lists that are already there
  - "power of <pos> <block>" as a query reads the `power` of that block, which vanilla has no single command for
  - {"tick_until": c, "max": n, "as": k}  advance 1 tick at a time until the test passes; observed[k] = ticks used or null
  - {"helper": action}              an action by the optional helper player (tag=helper)
  - {"inputs": {port: v}}           set input ports: lever on/off, or lectern signal 0 to 15
  - {"read_outputs": k}             append every output port's value to observed[k]
  - {"each_tick_outputs": n}        n times: advance 1 tick, then append every output port's value
  - {"read_cells": k}               append the block state of every cell to observed[k]
  - {"each_tick_cells": n, "as": k} n times: advance 1 tick, then append the cells that changed in that tick to observed[k],
                                    as {"x,y,z": palette index}; "also" names more values that are read after every tick
Circuits: a setup entry {"deploy_circuit": c} places a RedstoneForge circuit. In the file its blocks are [kind, x, y, z]
with `kind` an index into the file's `block_kinds`; load_golden() turns them back. Snapshots of cells are
{"blocks": [one index into the file's `palette` per circuit block, in order], "elsewhere": {"x,y,z": index}}, where
`elsewhere` holds every other block that is not air, out to one block beside and two above the circuit. After a lectern
is set its page is turned, so that comparators reading it through a solid block notice. `engine` in a probe is what the Rust engine answered when it was recorded.
Positions in `observed` are relative to the probe origin. Entity UUIDs and player names are never saved.
"""

from __future__ import annotations

import argparse
import functools
import json
import os
import random
import re
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Any, Callable, Dict, Iterator, List, Optional, Sequence, Tuple

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "python"))
sys.path.insert(0, str(ROOT / "examples"))

from rsforge import RconClient, RedstoneEngine, configure_headed_studio, mc_server, wait_for_headed_client
from rsforge.export import to_minecraft_blockstate
from rsforge.mc_server import HeadedVerificationRequiredError, assert_headed_client_online, game_time, tick_step_and_sync

GAME_VERSION = "1.21.4"  # the commands below are written for this version; `dialect` spells them for others
OUT_DIR = ROOT / "python" / "tests" / "live_golden"
HELPER = "RedstoneAgent"
SLOT_SPACING = 256  # blocks between arenas: further than any mob, sound or bell range used here
Pos = Tuple[int, int, int]


# ----------------------------------------------------------------------------------------------- SNBT and RCON

_SNBT_TOKEN = re.compile(r"""\s*("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\[[BIL];|[\[\]{}:,]|[^\s\[\]{}:,"']+)""")
_SNBT_NUMBER = re.compile(r"^([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)([bslfdBSLFD]?)$")


def parse_snbt(text: str) -> Any:
    """Parse the SNBT printed by `data get` into plain Python values."""
    tokens = _SNBT_TOKEN.findall(text)
    i = 0

    def value() -> Any:
        nonlocal i
        tok = tokens[i]
        i += 1
        if tok == "{":
            out: Dict[str, Any] = {}
            while tokens[i] != "}":
                key = tokens[i]
                i += 2  # key and ":"
                out[key[1:-1] if key[0] in "\"'" else key] = value()
                if tokens[i] == ",":
                    i += 1
            i += 1
            return out
        if tok[0] == "[":
            items = []
            while tokens[i] != "]":
                items.append(value())
                if tokens[i] == ",":
                    i += 1
            i += 1
            return items
        if tok[0] in "\"'":
            return re.sub(r"\\(.)", r"\1", tok[1:-1])
        m = _SNBT_NUMBER.match(tok)
        if not m:
            return {"true": True, "false": False}.get(tok, tok)
        if m.group(2).lower() in ("f", "d") or any(c in m.group(1) for c in ".eE"):
            return float(m.group(1))
        return int(m.group(1))

    return value()


def dialect(cmd: str, version: str) -> str:
    """Spell a command written for Java 1.21.4 in the way another version wants it."""
    v = tuple(map(int, version.split(".")))
    if v < (1, 21, 2):
        cmd = re.sub(r"minecraft:(max_health|movement_speed|jump_strength)\b", r"minecraft:generic.\1", cmd)
    if v < (1, 20, 5):  # items had no components yet
        cmd = cmd.replace("minecraft:generic.jump_strength", "minecraft:horse.jump_strength")
        cmd = re.sub(r'\{id:("minecraft:(?:generic|horse)\.\w+"),base:', r"{Name:\1,Base:", cmd).replace("attributes:[", "Attributes:[")
        pages = re.search(r'components:\{"minecraft:writable_book_content":\{pages:\[([^]]*)\]\}\}', cmd)
        if pages:
            cmd = cmd.replace(pages.group(), "tag:{pages:[" + re.sub(r"\{raw:(\"\w*\")\}", r"\1", pages.group(1)) + "]}")
        cmd = re.sub(r"\[repair_cost=(\d+)\]", r"{RepairCost:\1}", cmd)
        cmd = re.sub(r"\[repair_cost=(\d+),stored_enchantments=\{levels:\{(\w+):(\d+)\}\}\]",
                     r'{RepairCost:\1,StoredEnchantments:[{id:"minecraft:\2",lvl:\3s}]}', cmd)
        cmd = re.sub(r"\.components$", ".tag", re.sub(r"\bcount:(\d+)", r"Count:\1b", cmd))
        cmd = re.sub(r"\.count$", ".Count", re.sub(r"(?<=[ ,{])leash(:\{|$|\.UUID)", r"Leash\1", cmd))
    if v >= (1, 21, 5):
        cmd = re.sub(r"(?<= )FallDistance$", "fall_distance", cmd.replace("HandItems[0]", "equipment.mainhand").replace("HasEgg", "has_egg"))
        cmd = re.sub(r'SaddleItem:(\{[^}]*\})', r"equipment:{saddle:\1}", cmd)
        cmd = cmd.replace("stored_enchantments={levels:{sharpness:1}}", "stored_enchantments={sharpness:1}")
    if v >= (1, 21, 11):
        for old, new in GAMERULES.items():
            cmd = cmd.replace(f"gamerule {old}", f"gamerule {new}")
    return cmd


GAMERULES = {
    "sendCommandFeedback": "send_command_feedback", "commandBlockOutput": "command_block_output", "doDaylightCycle": "advance_time",
    "doWeatherCycle": "advance_weather", "doMobSpawning": "spawn_mobs", "doTraderSpawning": "spawn_wandering_traders",
    "doFireTick false": "fire_spread_radius_around_player 0", "randomTickSpeed": "random_tick_speed",
}


class LongRcon(RconClient):
    """RconClient that also reads answers longer than one 4096 character packet, and speaks the dialect of the server."""

    game_version = GAME_VERSION

    def spell(self, step: Any) -> Any:
        """The recorded form of a step: every command in it as it was really sent."""
        if isinstance(step, dict):
            return step if "deploy_circuit" in step else {k: self.spell(v) for k, v in step.items()}
        if isinstance(step, list):
            return [self.spell(v) for v in step]
        return dialect(step, self.game_version) if isinstance(step, str) else step

    def command(self, cmd: str) -> str:
        cmd = dialect(cmd, self.game_version)
        if len(cmd.encode("utf-8")) > 1440:
            raise ValueError("command is longer than the 1446 bytes vanilla RCON accepts")
        text = super().command(cmd)
        if len(text) < 4096:
            return text
        # More packets may follow. Ask something short: everything before its answer belongs to `cmd`.
        import struct

        assert self._sock is not None
        self._req_id += 1
        marker = self._req_id
        packet = struct.pack("<ii", marker, 2) + b"seed\x00\x00"
        self._sock.sendall(struct.pack("<i", len(packet)) + packet)
        while True:
            (size,) = struct.unpack("<i", self._recv_exact(4))
            data = self._recv_exact(size)
            if struct.unpack("<i", data[:4])[0] == marker:
                return text
            text += data[8:-2].decode("utf-8", errors="replace")


def step_exact(rcon: RconClient, ticks: int) -> None:
    """Advance a frozen server by exactly `ticks` and refuse to go on if it did not."""
    goal = game_time(rcon) + int(ticks)
    tick_step_and_sync(rcon, ticks, wait_s=0.0)
    now = game_time(rcon)
    if now != goal:
        raise RuntimeError(f"game time {now}, wanted {goal}: is the server frozen?")


# ------------------------------------------------------------------------------------------------- helper player

class MissedTick(RuntimeError):
    """The game ticked while a probe was still looking at the previous tick."""


def redo(probe: Callable[..., Dict[str, Any]]) -> Callable[..., Dict[str, Any]]:
    """Do a probe again, up to ten times, when it missed a tick."""

    @functools.wraps(probe)
    def run(*args: Any, **kwargs: Any) -> Dict[str, Any]:
        for left in range(9, -1, -1):
            try:
                return probe(*args, **kwargs)
            except MissedTick as e:
                print(f"  {e} missed a tick, {left} tries left", flush=True)
                if not left:
                    raise
        raise AssertionError

    return run


class Helper:
    """Optional Mineflayer player for the few things commands cannot do (trading, using an item on a mob)."""

    def __init__(self, port: int, game_version: str = GAME_VERSION):
        env = dict(os.environ, NODE_PATH=str(ROOT / "minecraft_bridge" / "node_modules"))
        self.proc = subprocess.Popen(
            ["node", str(ROOT / "examples" / "live_parity_helper.js"), str(port), HELPER, game_version],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=env,
        )
        self.n = 0
        self.port = port
        self.game_version = game_version
        self._read({"ready": True})

    def _read(self, want: Dict[str, Any], timeout: float = 40.0) -> Dict[str, Any]:
        assert self.proc.stdout is not None
        timer = threading.Timer(timeout, self.proc.kill)
        timer.start()
        try:
            for line in self.proc.stdout:
                if not line.startswith("{"):  # the protocol library logs to stdout too
                    sys.stderr.write("helper: " + line[:300])
                    continue
                msg = json.loads(line)
                if all(msg.get(k) == v for k, v in want.items()):
                    if msg.get("error"):
                        raise RuntimeError(msg["error"])
                    return msg
        finally:
            timer.cancel()
        raise RuntimeError("helper player stopped")

    def send(self, action: str, **params: Any) -> int:
        assert self.proc.stdin is not None
        self.n += 1
        self.proc.stdin.write(json.dumps({"id": self.n, "action": action, **params}) + "\n")
        self.proc.stdin.flush()
        return self.n

    def wait(self, n: int) -> Any:
        return self._read({"id": n}).get("result")

    def call(self, action: str, **params: Any) -> Any:
        return self.wait(self.send(action, **params))

    def close(self) -> None:
        if self.proc.stdin is not None:
            self.proc.stdin.close()
        try:
            self.proc.wait(5)
        except subprocess.TimeoutExpired:
            self.proc.kill()


# ----------------------------------------------------------------------------------------------------- the lab

class Lab:
    def __init__(self, rcon: LongRcon, player: str, engine: RedstoneEngine, helper: Optional[Helper]):
        self.rcon, self.player, self.engine, self.helper = rcon, player, engine, helper
        self.slot: Optional[int] = None
        self.summary: Dict[str, Any] = {}  # extra fields for the head of the section's file

    def check_headed(self) -> None:
        assert_headed_client_online(self.rcon, self.player)

    def origin(self, slot: int) -> Pos:
        return (512 + slot * SLOT_SPACING, -59, 512)

    def enter(self, slot: int) -> None:
        """Load the arena and put the spectating client above it."""
        if slot == self.slot:
            return
        x, y, z = self.origin(slot)
        self.rcon.command("forceload remove all")
        self.rcon.command(f"forceload add {x - 64} {z - 64} {x + 64} {z + 64}")
        self.rcon.command(f"gamemode spectator {self.player}")
        self.rcon.command(f"execute in overworld run tp {self.player} {x - 9} {y + 9} {z - 9} -45 38")
        if self.helper:
            self.rcon.command(f"tp {HELPER} {x + 0.5} {y + 30} {z - 24.5}")
        self.slot = slot
        for _ in range(400):  # entities only tick once the chunks are fully loaded
            if "passed" in self.rcon.command(f"execute if loaded {x - 64} {y} {z - 64} if loaded {x + 64} {y} {z + 64}"):
                break
            time.sleep(0.02)
        time.sleep(1.0)
        step_exact(self.rcon, 20)

    def clean(self) -> None:
        x, y, z = self.origin(self.slot or 0)
        for _ in range(2):  # twice: some entities leave drops or children when they die
            self.rcon.command("tp @e[type=!player] ~ -400 ~")
            self.rcon.command("kill @e[type=!player]")
            self.rcon.command(f"fill {x - 21} {y} {z - 21} {x + 21} {y + 15} {z + 21} air")
            step_exact(self.rcon, 2)
            self.rcon.command("kill @e[type=!player]")
        self.rcon.command(f"fill {x - 21} {y + 16} {z - 21} {x + 21} {y + 30} {z + 21} air")
        self.rcon.command(f"fill {x - 21} {y - 1} {z - 21} {x + 21} {y - 1} {z + 21} smooth_stone")
        self.rcon.command("time set 6000")
        step_exact(self.rcon, 1)


class Probe:
    """Runs commands and writes down exactly what it ran and what the game answered."""

    def __init__(self, lab: Lab, name: str, slot: int = 0, note: Optional[str] = None):
        self.lab, self.name, self.note = lab, name, note
        lab.check_headed()
        lab.enter(slot)
        lab.clean()
        ox, oy, oz = lab.origin(slot)
        self.o = (ox, oy, oz)
        self.at = f"execute positioned {ox}.0 {oy} {oz}.0 run "
        self.setup_cmds: List[str] = []
        self.steps: List[Dict[str, Any]] = []
        self.observed: Dict[str, Any] = {}
        self.missed = False

    def raw(self, cmd: str) -> str:
        return self.lab.rcon.command(self.at + cmd)

    def _do(self, cmd: str) -> str:
        out = self.raw(cmd)
        if re.search(r"<--\[HERE\]|^Unknown|^Incorrect|^Expected|^No entity was found|^Invalid|^Unable to", out) and not cmd.startswith(("kill ", "tp @e")):
            raise RuntimeError(f"{self.name}: command failed: {cmd}\n  {out}")
        return out

    def setup(self, *cmds: str) -> None:
        for cmd in cmds:
            self._do(cmd)
            self.setup_cmds.append(cmd)

    def cmd(self, *cmds: str) -> None:
        for cmd in cmds:
            self._do(cmd)
            self.steps.append({"cmd": cmd})

    def tick(self, n: int) -> None:
        step_exact(self.lab.rcon, n)
        self.steps.append({"tick": n})

    def get(self, query: str) -> Any:
        """Result of a query: bool for `execute if|unless`, a value for `data get` and `attribute`, None if nothing matches."""
        out = self.raw(query)
        if out.startswith("Test passed"):
            m = re.search(r"[Cc]ount: (\d+)", out)  # 26.1 writes it with a capital letter
            return int(m.group(1)) if m else True
        if out.startswith("Test failed"):
            return False
        if "has the following" in out:
            return self.clean_value(parse_snbt(out.split(": ", 1)[1]))
        m = re.match(r"The (?:game )?time is (\d+)", out)
        if m:
            return int(m.group(1))
        m = re.search(r" is (-?[\d.]+(?:E-?\d+)?)$", out)
        return float(m.group(1)) if m else None

    def clean_value(self, v: Any) -> Any:
        if isinstance(v, dict):
            return {
                k: [round(c - o, 6) for c, o in zip(x, self.o)] if k == "Pos" else self.clean_value(x)
                for k, x in v.items() if k not in ("UUID", "uuid", "Owner", "LoveCause")
            }
        if isinstance(v, list):
            return [self.clean_value(x) for x in v]
        return round(v, 6) if isinstance(v, float) else v

    def pos(self, sel: str) -> Optional[List[float]]:
        p = self.get(f"data get entity {sel} Pos")
        return [round(c - o, 6) for c, o in zip(p, self.o)] if p else None

    def _query(self, q: str) -> Any:
        if q.startswith("power of "):
            at, _, block = q[len("power of "):].rpartition(" ")
            return next((n for n in range(16) if self.get(f"execute if block {at} {block}[power={n}]")), None)
        if q.endswith(" Pos"):
            return self.pos(q[len("data get entity "):-4])
        return self.get(q)

    def read(self, key: str, query: str) -> Any:
        self.steps.append({"read": query, "as": key})
        self.observed[key] = self._query(query)
        return self.observed[key]

    def each_tick(self, n: int, reads: Dict[str, str], stop: Optional[Callable[[Dict[str, Any]], bool]] = None, before: Sequence[str] = ()) -> None:
        out: Dict[str, List[Any]] = {k: [] for k in reads}
        done = 0
        for cmd in before:
            self._do(cmd)
        for done in self.ticks(n):
            row = {k: self._query(q) for k, q in reads.items()}
            for k, v in row.items():
                out[k].append(v)
            if stop and stop(row):
                break
            for cmd in before if done < n else ():
                self._do(cmd)
        self.steps.append({"each_tick": done, **({"before": list(before)} if before else {}), "read": dict(reads)})
        for k, v in out.items():
            self.observed[k] = v

    def track(self, n: int, reads: Dict[str, str]) -> None:
        """Like `each_tick`, but the values follow those of the last call, so that commands can come in between."""
        for _ in self.ticks(n):
            for k, q in reads.items():
                self.observed.setdefault(k, []).append(self._query(q))
        self.steps.append({"each_tick": n, "read": dict(reads), "append": True})

    def until(self, key: str, test: str, limit: int) -> Optional[int]:
        self.steps.append({"tick_until": test, "max": limit, "as": key})
        self.observed[key] = None
        for i in self.ticks(limit):
            if self.get(test):
                self.observed[key] = i
                break
        return self.observed[key]

    def ticks(self, n: int) -> Iterator[int]:
        """Stop after every one of the next `n` ticks, so the caller can look at the world.

        Before 1.20.5 mobs choose the ticks in which they think by a counter of the server that also runs while the game is frozen,
        so single steps would change their timing. There the game runs slowly instead, and every look has to fit between two ticks."""
        rcon = self.lab.rcon
        if tuple(map(int, rcon.game_version.split("."))) >= (1, 20, 5):
            for i in range(1, n + 1):
                step_exact(rcon, 1)
                yield i
            return
        start = game_time(rcon)
        i = 0
        rcon.command("tick rate 40")
        rcon.command("tick unfreeze")
        try:
            for i in range(1, n + 1):
                while game_time(rcon) < start + i:
                    pass
                yield i
                self.missed |= game_time(rcon) != start + i
        finally:
            rcon.command("tick freeze")
            self.missed |= game_time(rcon) != start + i
            rcon.command("tick rate 1000")

    def help(self, action: str, **params: Any) -> Any:
        if not self.lab.helper:
            raise RuntimeError("this probe needs the helper player")
        self.steps.append({"helper": {"action": action, **params}})
        return self.lab.helper.call(action, **params)

    def done(self) -> Dict[str, Any]:
        self.lab.check_headed()
        if self.missed:
            raise MissedTick(self.name)
        out: Dict[str, Any] = {"name": self.name}
        if self.note:
            out["note"] = self.note
        spell = self.lab.rcon.spell
        out.update(setup=spell(self.setup_cmds), steps=spell(self.steps), observed=self.observed)
        return out


# ------------------------------------------------------------------------------------------ c. breeding equines

ATTRS = ("max_health", "movement_speed", "jump_strength")
PARENT_A = {"max_health": 30.0, "movement_speed": 0.3, "jump_strength": 0.9, "Variant": 1 | 2 << 8}
PARENT_B = {"max_health": 18.0, "movement_speed": 0.15, "jump_strength": 0.5, "Variant": 4 | 3 << 8}


def equine(kind: str, tag: str, x: float, z: float, stats: Dict[str, float], tame: bool = True, love: int = 600, extra: str = "") -> str:
    attrs = ",".join(f'{{id:"minecraft:{a}",base:{stats[a]}d}}' for a in ATTRS if a in stats)
    variant = f",Variant:{int(stats['Variant'])}" if kind == "horse" else ""
    tamed = "" if kind == "camel" else f",Tame:{int(tame)}b"
    return (
        f"summon {kind} ~{x:g} ~ ~{z:g} {{Tags:[lp,{tag}]{tamed},Age:0,InLove:{love},"
        f"Health:{stats['max_health']}f,attributes:[{attrs}]{variant}{extra}}}"
    )


def read_child(p: Probe, kind: str) -> None:
    sel = f"@e[type={kind},tag=!lp,limit=1]"
    for key in ("Pos", "Age", "Health", "Tame", "Bred"):
        p.read(f"child_{key}", f"data get entity {sel} {key}")
    if kind == "horse":
        p.read("child_Variant", f"data get entity {sel} Variant")
    for a in ATTRS:
        p.read(f"child_{a}", f"attribute {sel} minecraft:{a} base get")


@redo
def breed_probe(
    lab: Lab, name: str, kinds: Tuple[str, str], child: str, gap: float = 2.0, limit: int = 300,
    retry: bool = False, note: Optional[str] = None, **opts: Any,
) -> Dict[str, Any]:
    p = Probe(lab, name, 0, note)
    a, b = dict(PARENT_A), dict(PARENT_B)
    for k, d in zip(kinds, (a, b)):
        if k == "donkey":
            d.pop("Variant")
        if k == "camel":
            d.pop("Variant")
            d.pop("jump_strength")
            d["movement_speed"] = 0.09
            d["max_health"] = 32.0
    x0 = 0.5 - gap / 2
    p.setup(
        equine(kinds[0], "a", x0, 0.5, a, tame=opts.get("tame_a", True), extra=opts.get("extra_a", "")),
        equine(kinds[1], "b", x0 + gap, 0.5, b, tame=opts.get("tame_b", True), extra=opts.get("extra_b", "")),
    )
    born = p.until("birth_tick", f"execute if entity @e[type={child},tag=!lp]", limit)
    for t in "ab":
        p.read(f"{t}_Pos", f"data get entity @e[tag={t},limit=1] Pos")
        p.read(f"{t}_Age", f"data get entity @e[tag={t},limit=1] Age")
        p.read(f"{t}_InLove", f"data get entity @e[tag={t},limit=1] InLove")
    if born:
        read_child(p, child)
        p.read("xp_orbs", "execute if entity @e[type=experience_orb]")
        p.read("xp_value", "data get entity @e[type=experience_orb,limit=1] Value")
        p.read("xp_Pos", "data get entity @e[type=experience_orb,limit=1] Pos")
    if retry and born:
        # A refill in the birth tick would let the other parent's still running breed goal finish as well.
        p.tick(20)
        p.cmd("tag @e[type=!player,type=!experience_orb] add lp")
        for t in "ab":
            p.cmd(f"data merge entity @e[tag={t},limit=1] {{InLove:600}}")
        p.each_tick(3, {f"retry_{t}_{k}": f"data get entity @e[tag={t},limit=1] {k}" for t in "ab" for k in ("InLove", "Age")})
        p.until("retry_birth_tick", f"execute if entity @e[type={child},tag=!lp]", 300)
        p.read("retry_children", f"execute if entity @e[type={child},tag=!lp]")
    return p.done()


def section_c(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    for i in range(6):
        out.append(breed_probe(lab, f"horse_pair_timing_and_cooldown_{i}", ("horse", "horse"), "horse", retry=True))
    p = Probe(lab, "in_love_countdown", 0, "one lover alone; InLove after every tick")
    p.setup(equine("horse", "a", 0.5, 0.5, PARENT_A))
    p.each_tick(605, {"InLove": "data get entity @e[tag=a,limit=1] InLove"})
    out.append(p.done())
    p = Probe(lab, "parent_cooldown_countdown", 0, "Age of an adult that has just bred; InLove set during the cooldown is cleared")
    p.setup(equine("horse", "a", 0.5, 0.5, PARENT_A, love=0).replace("Age:0", "Age:20"))
    p.cmd("data merge entity @e[tag=a,limit=1] {InLove:600}")
    p.each_tick(25, {"Age": "data get entity @e[tag=a,limit=1] Age", "InLove": "data get entity @e[tag=a,limit=1] InLove"})
    out.append(p.done())
    p = Probe(lab, "foal_growth", 0, "Age of a foal near adulthood")
    p.setup(equine("horse", "a", 0.5, 0.5, PARENT_A, love=0).replace("Age:0", "Age:-5"))
    p.each_tick(8, {"Age": "data get entity @e[tag=a,limit=1] Age"})
    out.append(p.done())
    for gap in (1, 3, 5, 6, 7, 7.5, 7.9, 8, 8.1, 8.5, 9, 10, 12, 16):
        for trial in range(3):
            p = Probe(lab, f"lover_distance_{gap:g}_trial_{trial}", 0, "centre to centre distance along x; adults may also wander into range")
            p.setup(equine("horse", "a", 0.5 - gap / 2, 0.5, PARENT_A), equine("horse", "b", 0.5 + gap / 2, 0.5, PARENT_B))
            p.each_tick(20, {"a_Pos": "data get entity @e[tag=a,limit=1] Pos", "b_Pos": "data get entity @e[tag=b,limit=1] Pos"})
            p.until("birth_tick_after_20", "execute if entity @e[type=horse,tag=!lp]", 600)
            out.append(p.done())
    for i in range(60):
        out.append(breed_probe(lab, f"horse_foal_stats_{i:02d}", ("horse", "horse"), "horse"))
    for i in range(10):
        out.append(breed_probe(lab, f"horse_donkey_{i}", ("horse", "donkey") if i % 2 else ("donkey", "horse"), "mule", retry=i < 2))
        out.append(breed_probe(lab, f"donkey_donkey_{i}", ("donkey", "donkey"), "donkey"))
        out.append(breed_probe(lab, f"camel_camel_{i}", ("camel", "camel"), "camel", retry=i < 2))
    for i in range(3):
        out.append(breed_probe(lab, f"wild_wild_{i}", ("horse", "horse"), "horse", limit=620, tame_a=False, tame_b=False, note="both untamed"))
        out.append(breed_probe(lab, f"wild_tame_{i}", ("horse", "horse"), "horse", limit=620, tame_a=False, note="a untamed, b tamed"))
        out.append(breed_probe(lab, f"hurt_parent_{i}", ("horse", "horse"), "horse", limit=620, extra_a=",Health:20.0f", note="a is below full health"))
    for kinds in (("mule", "mule"), ("horse", "mule"), ("horse", "camel"), ("donkey", "camel")):
        p = Probe(lab, f"no_child_{kinds[0]}_{kinds[1]}", 0)
        stats = {"max_health": 20.0}
        p.setup(*(equine(k, t, x, 0.5, dict(stats, Variant=0)) for k, t, x in zip(kinds, "ab", (-0.5, 1.5))))
        p.until("birth_tick", "execute if entity @e[type=!player,tag=!lp,type=!item]", 620)
        out.append(p.done())
    return out


# ---------------------------------------------------------------------------------------- d. wandering trader

TRADER = "@e[type=wandering_trader,limit=1]"
OFFER_DEFAULTS_NOTE = (
    "the game leaves default values out of an offer; probe offer_defaults shows which value each missing field stands for"
)


def section_d(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    p = Probe(lab, "offer_defaults", 1, "all fields written with the default values: what is missing in the answer is what the game omits")
    p.setup(
        "summon wandering_trader ~0.5 ~ ~0.5 {NoAI:1b,Offers:{Recipes:[{buy:{id:emerald,count:1},sell:{id:dirt,count:1},"
        "uses:0,maxUses:4,rewardExp:1b,xp:1,priceMultiplier:0.0f,specialPrice:0,demand:0},"
        "{buy:{id:emerald,count:1},sell:{id:dirt,count:1},uses:1,maxUses:5,rewardExp:0b,xp:0,priceMultiplier:0.05f,specialPrice:1,demand:1}]}}"
    )
    p.read("Offers", f"data get entity {TRADER} Offers")
    out.append(p.done())
    for i in range(150):
        p = Probe(lab, f"summoned_trader_{i:03d}", 1, OFFER_DEFAULTS_NOTE if i == 0 else None)
        p.setup("summon wandering_trader ~0.5 ~ ~0.5")
        p.tick(1)
        p.read("Recipes", f"data get entity {TRADER} Offers.Recipes")
        p.read("DespawnDelay", f"data get entity {TRADER} DespawnDelay")
        p.read("llamas", "execute if entity @e[type=trader_llama]")
        out.append(p.done())
    for delay in (1, 40):
        p = Probe(lab, f"despawn_delay_{delay}", 1)
        p.setup(f"summon wandering_trader ~0.5 ~ ~0.5 {{NoAI:1b,DespawnDelay:{delay}}}")
        p.each_tick(delay + 3, {"DespawnDelay": f"data get entity {TRADER} DespawnDelay"})
        out.append(p.done())
    p = Probe(lab, "sold_out_offer_over_24000_ticks", 1, "uses equals maxUses on offer 0, offer 1 is partly used")
    p.setup(
        "summon wandering_trader ~0.5 ~ ~0.5 {DespawnDelay:0,Offers:{Recipes:["
        "{buy:{id:emerald,count:1},sell:{id:dirt,count:1},uses:3,maxUses:3,priceMultiplier:0.05f},"
        "{buy:{id:emerald,count:1},sell:{id:stone,count:1},uses:2,maxUses:12,priceMultiplier:0.05f}]}}"
    )
    for t in range(0, 24001, 6000):
        if t:
            p.tick(6000)
        p.read(f"Recipes_at_{t}", f"data get entity {TRADER} Offers.Recipes")
    out.append(p.done())
    if lab.helper:
        for i in range(8):
            out.append(trade_probe(lab, i))
    return out


def trade_probe(lab: Lab, i: int) -> Dict[str, Any]:
    p = Probe(lab, f"trade_until_sold_out_{i}", 1, "the helper buys one trade at a time from offer 0 (maxUses 3) and then tries a fourth")
    p.setup(
        "summon wandering_trader ~0.5 ~ ~0.5 {NoAI:1b,Offers:{Recipes:["
        "{buy:{id:emerald,count:2},sell:{id:dirt,count:5},maxUses:3,priceMultiplier:0.05f},"
        "{buy:{id:emerald,count:1},sell:{id:stone,count:1},maxUses:12,rewardExp:0b,priceMultiplier:0.05f}]}}",
        "gamemode survival @a[tag=helper]",
        "clear @a[tag=helper]",
        "give @a[tag=helper] emerald 32",
        "tp @a[tag=helper] ~0.5 ~ ~3.0",
    )
    time.sleep(0.3)
    for n, offer in enumerate((0, 0, 0, 0, 1)):
        ok = p.help("trade", offer=offer)
        p.observed[f"accepted_{n}"] = ok
        p.read(f"Recipes_{n}", f"data get entity {TRADER} Offers.Recipes")
        p.read(f"xp_orbs_{n}", "execute if entity @e[type=experience_orb]")
        p.read(f"xp_value_{n}", "data get entity @e[type=experience_orb,limit=1] Value")
        p.cmd("kill @e[type=experience_orb]")
    p.observed["emeralds_left"] = int(re.search(r"(\d+)", p.raw("clear @a[tag=helper] emerald 0")).group(1))  # type: ignore[union-attr]
    lab.rcon.command("gamemode creative @a[tag=helper]")
    lab.rcon.command("clear @a[tag=helper]")
    return p.done()


# ------------------------------------------------------------------------------------------- e. trader llamas

LLAMA = "@e[type=trader_llama,limit=1]"


def glass_cell(x: int, z: int, h: int = 3, lid: bool = True) -> List[str]:
    """A 1x1 cell with glass walls around the block column (x, z)."""
    return [
        f"fill ~{x - 1} ~ ~{z - 1} ~{x + 1} ~{h - 1} ~{z + 1} glass",
        f"fill ~{x} ~ ~{z} ~{x} ~{h - 1} ~{z} air",
    ] + ([f"setblock ~{x} ~{h} ~{z} glass"] if lid else [])


def section_e(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    for i in range(40):
        p = Probe(lab, f"summoned_trader_llama_{i:02d}", 2)
        p.setup("summon trader_llama ~0.5 ~ ~0.5")
        for k in ("Variant", "Strength", "DespawnDelay", "Tame", "Age"):
            p.read(k, f"data get entity {LLAMA} {k}")
        for a in ("max_health", "movement_speed", "jump_strength"):
            p.read(a, f"attribute {LLAMA} minecraft:{a} base get")
        if i == 0:
            p.read("all_fields", f"data get entity {LLAMA}")
        out.append(p.done())
    holder = "UUID:[I;1,2,3,4]"
    leash = "leash:{UUID:[I;1,2,3,4]}"
    cases = {
        "free": ["summon trader_llama ~0.5 ~ ~0.5 {DespawnDelay:30}"],
        "zero": ["summon trader_llama ~0.5 ~ ~0.5 {DespawnDelay:0}"],
        "tamed": ["summon trader_llama ~0.5 ~ ~0.5 {DespawnDelay:30,Tame:1b}"],
        "leashed_to_trader": [
            f"summon wandering_trader ~2.5 ~ ~0.5 {{NoAI:1b,DespawnDelay:20,{holder}}}",
            f"summon trader_llama ~0.5 ~ ~0.5 {{DespawnDelay:30,{leash}}}",
        ],
        "leashed_to_pig": [
            f"summon pig ~2.5 ~ ~0.5 {{NoAI:1b,{holder}}}",
            f"summon trader_llama ~0.5 ~ ~0.5 {{DespawnDelay:30,{leash}}}",
        ],
    }
    for name, cmds in cases.items():
        p = Probe(lab, f"llama_despawn_{name}", 2)
        p.setup(*cmds)
        p.each_tick(45, {"DespawnDelay": f"data get entity {LLAMA} DespawnDelay", "trader_alive": "execute if entity @e[type=wandering_trader]"})
        out.append(p.done())
    for target in ("wolf", "zombie"):
        for i in range(10):
            p = Probe(lab, f"llama_spit_{target}_{i}", 2, "the target has no AI (wolf 3 blocks away: a llama only looks for wolves within 4); spit = llama_spit entities alive after that tick")
            p.setup(
                "time set 18000",
                f"summon {target} ~{3.5 if target == 'wolf' else 6.5} ~ ~0.5 {{Tags:[t],NoAI:1b,PersistenceRequired:1b,Health:100f,attributes:[{{id:\"minecraft:max_health\",base:100d}}]}}",
                "summon trader_llama ~0.5 ~ ~0.5 {Tags:[l],Strength:3}",
            )
            if target == "zombie":
                p.cmd("damage @e[tag=l,limit=1] 1 minecraft:mob_attack by @e[tag=t,limit=1]")
            p.each_tick(200, {"target_Health": "data get entity @e[tag=t,limit=1] Health", "spit": "execute if entity @e[type=llama_spit]"})
            out.append(p.done())
    return out


# --------------------------------------------------------------------------------------------- f. wave 21 mechanics

def section_f(lab: Lab) -> List[Dict[str, Any]]:
    out: List[Dict[str, Any]] = []

    # Bell
    for name, dists in {
        "raiders_near_and_far": (10, 31, 33, 47, 49), "only_raider_at_31": (31,), "only_raider_at_33": (33,), "only_raider_at_47": (47,),
    }.items():
        p = Probe(lab, f"bell_{name}", 3, "glow[d] = remaining ticks of the glowing effect of the pillager d blocks along x")
        p.setup(*(
            f"summon pillager ~{d}.5 ~ ~0.5 {{Tags:[d{d}],NoAI:1b,PersistenceRequired:1b}}" for d in dists
        ), "setblock ~ ~ ~ bell[attachment=floor,facing=north]")
        p.tick(5)
        p.cmd("setblock ~ ~ ~1 redstone_block")
        p.each_tick(160, {f"glow_{d}": f"data get entity @e[tag=d{d},limit=1] active_effects[{{id:\"minecraft:glowing\"}}].duration" for d in dists})
        out.append(p.done())

    # Tadpole
    for age in (0, 23980):
        p = Probe(lab, f"tadpole_growth_from_{age}", 3)
        p.setup(*glass_cell(0, 0), "setblock ~ ~ ~ water", f"summon tadpole ~0.5 ~0.2 ~0.5 {{Age:{age},PersistenceRequired:1b}}")
        if age == 0:
            for t in (1, 999, 20000):
                p.tick(t)
                p.read(f"Age_after_step_of_{t}", "data get entity @e[type=tadpole,limit=1] Age")
        p.until("ticks_to_frog", "execute if entity @e[type=frog]", 4000)
        p.read("frog_variant", "data get entity @e[type=frog,limit=1] variant")
        out.append(p.done())
    if lab.helper:
        for age in (0, 6000, 12000, 20000, 23900, 23995):
            p = Probe(lab, f"tadpole_slimeball_at_{age}", 3)
            p.setup(
                *glass_cell(0, 0, lid=False), "setblock ~ ~ ~ water",
                f"summon tadpole ~0.5 ~0.2 ~0.5 {{Age:{age},NoAI:1b,PersistenceRequired:1b}}",
                "tp @a[tag=helper] ~0.5 ~3 ~0.5", "give @a[tag=helper] slime_ball 8",
            )
            for i in range(3):
                p.help("use_on", type="tadpole")
                p.read(f"Age_after_{i + 1}", "data get entity @e[type=tadpole,limit=1] Age")
            p.cmd("clear @a[tag=helper]")
            out.append(p.done())

    # Camel
    pose = {"LastPoseTick": "data get entity @e[tag=c,limit=1] LastPoseTick", "game_time": "time query gametime"}
    for i in range(6):
        p = Probe(lab, f"camel_standing_up_holds_it_{i}", 3, "the pose changed to standing on tick 0; a partner in love 6 blocks away makes it want to walk")
        p.setup(
            "summon camel ~-3.5 ~ ~0.5 {Tags:[c],Tame:1b,InLove:600}",
            "summon camel ~3.5 ~ ~0.5 {Tags:[n],NoAI:1b,Tame:1b,InLove:600}",
            "execute store result entity @e[tag=c,limit=1] LastPoseTick long 1 run time query gametime",
        )
        p.each_tick(120, {"Pos": "data get entity @e[tag=c,limit=1] Pos"})
        out.append(p.done())
    p = Probe(lab, "camel_sitting_hurt_stands_up", 3, "LastPoseTick is negative while the camel sits")
    p.setup(
        "summon camel ~0.5 ~ ~0.5 {Tags:[c],Tame:1b,LastPoseTick:-1L}",
        "execute store result entity @e[tag=c,limit=1] LastPoseTick long -1 run time query gametime",
    )
    p.each_tick(5, pose)
    p.cmd("damage @e[tag=c,limit=1] 1 minecraft:generic")
    for k, q in pose.items():
        p.read(f"{k}_after_damage", q)
    out.append(p.done())
    p = Probe(lab, "camel_idle_sitting", 3, "a lone camel for 24000 ticks; every change of LastPoseTick is one sit down (negative) or stand up (positive)")
    p.setup(*glass_cell(0, 0, 4), "fill ~-2 ~ ~-2 ~2 ~3 ~2 glass", "fill ~-1 ~ ~-1 ~1 ~3 ~1 air", "summon camel ~0.5 ~ ~0.5 {Tags:[c],Tame:1b}")
    p.read("game_time_at_start", "time query gametime")
    p.steps.append({"every": 20, "times": 1200, "read": pose["LastPoseTick"], "as": "pose_changes", "keep": "changes only"})
    changes: List[int] = []
    for _ in range(1200):
        step_exact(lab.rcon, 20)
        v = p.get(pose["LastPoseTick"])
        if not changes or changes[-1] != v:
            changes.append(v)
    p.observed["pose_changes"] = changes
    out.append(p.done())

    # Anvil
    for h in (1, 2, 3, 4, 5, 8, 10, 15, 19, 20, 21, 22, 25):
        p = Probe(lab, f"anvil_drop_{h:02d}", 3, "the anvil block is placed h blocks above the floor block over an armour-less cow with 1000 health")
        p.setup(
            "summon cow ~0.5 ~ ~0.5 {Tags:[v],NoAI:1b,Health:1000f,attributes:[{id:\"minecraft:max_health\",base:1000d}]}",
            f"setblock ~ ~{h} ~ anvil",
        )
        p.each_tick(60, {"Health": "data get entity @e[tag=v,limit=1] Health", "FallDistance": "data get entity @e[type=falling_block,limit=1] FallDistance"},
                    stop=lambda r: r["Health"] is not None and r["Health"] < 1000)
        out.append(p.done())
    for h in (3, 10, 20):
        p = Probe(lab, f"anvil_wear_{h:02d}", 3, "60 anvils dropped h blocks onto stone in groups; counts of what is there after 80 ticks")
        cells = [(x, z) for x in range(-14, 15, 2) for z in (-3, -1, 1, 3)]
        p.setup(*(f"setblock ~{x} ~{h} ~{z} anvil" for x, z in cells))
        p.tick(80)
        counts = {k: 0 for k in ("anvil", "chipped_anvil", "damaged_anvil", "air")}
        for x, z in cells:
            for k in counts:
                if p.get(f"execute if block ~{x} ~ ~{z} {k}"):
                    counts[k] += 1
        p.steps.append({"count_blocks": "the block at y = ~ below every placed anvil", "as": "counts"})
        p.observed["counts"] = counts
        out.append(p.done())

    # Wandering trader at night and at dawn
    eff = f"data get entity {TRADER} active_effects[{{id:\"minecraft:invisibility\"}}].duration"
    hand = f"data get entity {TRADER} HandItems[0].id"
    for i in range(3):
        p = Probe(lab, f"trader_invisibility_{i}", 3)
        p.setup("time set 18000", "summon wandering_trader ~0.5 ~ ~0.5 {DespawnDelay:0}")
        p.each_tick(120, {"held": hand, "effects": eff})
        p.cmd("time set 1000")
        p.each_tick(120, {"held_by_day": hand, "effects_by_day": eff})
        out.append(p.done())

    out += conduit_probes(lab)
    if lab.helper:
        out += anvil_use_probes(lab)
    return out


def conduit_frame() -> List[Tuple[int, int, int]]:
    cells = []
    for x in range(-2, 3):
        for y in range(-2, 3):
            for z in range(-2, 3):
                a, b, c = abs(x), abs(y), abs(z)
                if max(a, b, c) > 1 and ((x == 0 and 2 in (b, c)) or (y == 0 and 2 in (a, c)) or (z == 0 and 2 in (a, b))):
                    cells.append((x, y, z))
    return cells


def conduit_probes(
    lab: Lab, hits: Sequence[Tuple[int, int]] = ((41, 3), (42, 3)),
    power: Sequence[Tuple[int, int]] = ((15, 3), (16, 3), (42, 3), (16, 30), (16, 31), (16, 33), (16, 34), (21, 47), (21, 49), (42, 94), (42, 97)),
) -> List[Dict[str, Any]]:
    """The conduit is at ~ ~6 ~ in a 7x7x7 water cube; frame blocks are prismarine in the order of conduit_frame()."""
    out = []
    frame = conduit_frame()

    def build(p: Probe, n: int) -> None:
        p.setup("fill ~-4 ~2 ~-4 ~4 ~10 ~4 glass", "fill ~-3 ~3 ~-3 ~3 ~9 ~3 water",
                *(f"setblock ~{x} ~{y + 6} ~{z} prismarine" for x, y, z in frame[:n]), "setblock ~ ~6 ~ conduit")

    for n, trials in hits:
        for i in range(trials):
            p = Probe(lab, f"conduit_hits_drowned_frame_{n}_{i}", 4)
            build(p, n)
            p.setup("time set 18000", "summon drowned ~3.5 ~6 ~3.5 {Tags:[v],NoAI:1b,PersistenceRequired:1b,Health:1000f,attributes:[{id:\"minecraft:max_health\",base:1000d}]}")
            p.each_tick(200, {"Health": "data get entity @e[tag=v,limit=1] Health", "game_time": "time query gametime"})
            out.append(p.done())
    if lab.helper:
        effect = "data get entity @a[tag=helper,limit=1] active_effects[{id:\"minecraft:conduit_power\"}]"
        for n, d in power:
            p = Probe(lab, f"conduit_power_frame_{n}_distance_{d}", 4, "helper stands in water d blocks away along x")
            build(p, n)
            if d > 3:
                p.setup(f"fill ~{d - 1} ~5 ~-1 ~{d + 1} ~8 ~1 glass", f"fill ~{d} ~6 ~ ~{d} ~7 ~ water")
            p.setup("gamemode creative @a[tag=helper]", "effect clear @a[tag=helper]", f"tp @a[tag=helper] ~{d}.5 ~6 ~0.5")
            p.each_tick(85, {"game_time": "time query gametime", "conduit_power": effect + ".duration"})
            p.cmd("tp @a[tag=helper] ~0.5 ~30 ~-24.5", f"fill ~{d - 1} ~5 ~-1 ~{d + 1} ~8 ~1 air")
            out.append(p.done())
    return out


def anvil_use_probes(lab: Lab, uses: int = 200) -> List[Dict[str, Any]]:
    """Repair cost after combining, and wear per use, with the helper working the anvil."""
    out = []
    near = ["gamemode survival @a[tag=helper]", "clear @a[tag=helper]", "tp @a[tag=helper] ~0.5 ~ ~2.5", "setblock ~ ~ ~ anvil"]
    for a, b in ((0, 0), (1, 0), (0, 1), (3, 0), (3, 7), (7, 0), (15, 0), (31, 0)):
        p = Probe(lab, f"anvil_repair_cost_{a}_{b}", 3, "diamond sword (repair_cost a) + sharpness 1 book (repair_cost b)")
        p.setup(*near, "xp set @a[tag=helper] 100 levels",
                f"item replace entity @a[tag=helper] hotbar.0 with diamond_sword[repair_cost={a}]",
                f"item replace entity @a[tag=helper] hotbar.1 with enchanted_book[repair_cost={b},stored_enchantments={{levels:{{sharpness:1}}}}]")
        p.observed["accepted"] = p.help("anvil", first="diamond_sword", second="enchanted_book")
        p.read("sword", "data get entity @a[tag=helper,limit=1] Inventory[{id:\"minecraft:diamond_sword\"}].components")
        p.read("levels_left", "data get entity @a[tag=helper,limit=1] XpLevel")
        out.append(p.done())
    p = Probe(lab, "anvil_wear_per_use", 3, "one rename per use, a fresh anvil each time; what the anvil is afterwards")
    p.setup(*near)
    counts = {"anvil": 0, "chipped_anvil": 0}
    for i in range(uses):
        p._do("setblock ~ ~ ~ anvil")
        p._do("xp set @a[tag=helper] 100 levels")
        p._do("clear @a[tag=helper]")
        p._do("item replace entity @a[tag=helper] hotbar.0 with stick")
        if not lab.helper.call("anvil", first="stick", name=f"n{i}"):  # type: ignore[union-attr]
            raise RuntimeError("the helper could not rename an item")
        for k in counts:
            counts[k] += bool(p.get(f"execute if block ~ ~ ~ {k}"))
    p.steps.append({"helper": {"action": "anvil", "first": "stick", "name": "<new name>"}, "times": uses, "as": "counts"})
    p.observed["counts"] = counts
    out.append(p.done())
    lab.rcon.command("clear @a[tag=helper]")
    lab.rcon.command("gamemode creative @a[tag=helper]")
    return out


# ---------------------------------------------------------------------------------------------- g. older mechanics

MOB_1000 = "Health:1000f,attributes:[{id:\"minecraft:max_health\",base:1000d}]"


WARDEN = "summon warden ~0.5 ~ ~0.5 {PersistenceRequired:1b,Brain:{memories:{\"minecraft:dig_cooldown\":{value:{},ttl:1200L}}}}"


def ent(kind: str, field: str) -> str:
    return f"data get entity @e[type={kind},limit=1] {field}"


def section_g(lab: Lab) -> List[Dict[str, Any]]:
    out: List[Dict[str, Any]] = []

    # Creeper and TNT
    for fuse in (30, 10):
        p = Probe(lab, f"creeper_fuse_{fuse}", 5)
        p.setup(f"summon creeper ~0.5 ~ ~0.5 {{ignited:1b,NoAI:1b,PersistenceRequired:1b,Fuse:{fuse}s}}")
        p.until("ticks_to_explosion", "execute unless entity @e[type=creeper]", 100)
        out.append(p.done())
    p = Probe(lab, "tnt_lit_by_redstone", 5, "first entity state one tick after the redstone block was placed")
    p.setup("setblock ~ ~ ~ tnt", "setblock ~ ~-1 ~ redstone_block")
    p.each_tick(85, {"fuse": ent("tnt", "fuse"), "Pos": ent("tnt", "Pos")})
    out.append(p.done())
    for d in (1, 2, 3, 4, 6, 7, 8):
        p = Probe(lab, f"tnt_pushes_tnt_{d}", 5, "a explodes at tick 10; b has a long fuse and lies d blocks away along x")
        p.setup("summon tnt ~0.5 ~ ~0.5 {Tags:[a],fuse:10}", f"summon tnt ~{d + 0.5} ~ ~0.5 {{Tags:[b],fuse:200}}")
        p.each_tick(60, {"b_Motion": "data get entity @e[tag=b,limit=1] Motion", "b_Pos": "data get entity @e[tag=b,limit=1] Pos"})
        out.append(p.done())
    for d in (1, 2, 3, 4, 5, 6, 7, 8):
        p = Probe(lab, f"tnt_hurts_cow_{d}", 5, "Normal difficulty, nothing in between")
        p.setup("summon tnt ~0.5 ~ ~0.5 {fuse:1}", f"summon cow ~{d + 0.5} ~ ~0.5 {{NoAI:1b,{MOB_1000}}}")
        p.tick(2)
        p.read("Health", ent("cow", "Health"))
        out.append(p.done())

    # Conversions
    def convert(name: str, setup: Sequence[str], reads: Dict[str, str], n: int, target: str, limit: int) -> None:
        q = Probe(lab, name, 5)
        q.setup("time set 18000", *setup)
        if n:
            q.each_tick(n, reads)
        q.until(f"ticks_to_{target}_after_{n}", f"execute if entity @e[type={target}]", limit)
        out.append(q.done())

    water = glass_cell(0, 0, 4) + ["fill ~ ~ ~ ~ ~3 ~ water"]
    for a, b in (("zombie", "drowned"), ("husk", "zombie")):
        convert(f"{a}_to_{b}", [*water, f"summon {a} ~0.5 ~ ~0.5 {{PersistenceRequired:1b}}"],
                {"InWaterTime": ent(a, "InWaterTime"), "DrownedConversionTime": ent(a, "DrownedConversionTime")}, 605, b, 400)
    for a, b in (("piglin", "zombified_piglin"), ("piglin_brute", "zombified_piglin"), ("hoglin", "zoglin")):
        convert(f"{a}_to_{b}", [*glass_cell(0, 0, 4), "fill ~-2 ~ ~-2 ~2 ~3 ~2 glass", "fill ~-1 ~ ~-1 ~1 ~3 ~1 air",
                                f"summon {a} ~0.5 ~ ~0.5 {{PersistenceRequired:1b}}"],
                {"TimeInOverworld": ent(a, "TimeInOverworld")}, 5, b, 400)
    convert("skeleton_to_stray", [*glass_cell(0, 0, 4), "fill ~ ~ ~ ~ ~3 ~ powder_snow", "summon skeleton ~0.5 ~ ~0.5 {PersistenceRequired:1b}"],
            {"StrayConversionTime": ent("skeleton", "StrayConversionTime")}, 145, "stray", 400)
    convert("zombie_villager_cure_end", ["summon zombie_villager ~0.5 ~ ~0.5 {NoAI:1b,PersistenceRequired:1b,ConversionTime:50}"],
            {"ConversionTime": ent("zombie_villager", "ConversionTime")}, 10, "villager", 100)
    if lab.helper:
        for i in range(30):
            p = Probe(lab, f"zombie_villager_cure_start_{i:02d}", 5)
            p.setup("time set 18000", "summon zombie_villager ~0.5 ~ ~0.5 {NoAI:1b,PersistenceRequired:1b}",
                    "effect give @e[type=zombie_villager] weakness 60", "tp @a[tag=helper] ~0.5 ~ ~2.5",
                    "give @a[tag=helper] golden_apple 1")
            p.help("use_on", type="zombie_villager")
            p.read("ConversionTime", ent("zombie_villager", "ConversionTime"))
            p.cmd("clear @a[tag=helper]")
            out.append(p.done())

    # Item movers
    p = Probe(lab, "hopper_to_chest", 5, "count in the chest and in the hopper after every tick")
    p.setup("setblock ~ ~ ~ chest", "setblock ~ ~1 ~ hopper[facing=down]{Items:[{Slot:0b,id:\"minecraft:stone\",count:6}]}")
    p.each_tick(50, {"chest": "data get block ~ ~ ~ Items[0].count", "hopper": "data get block ~ ~1 ~ Items[0].count", "cooldown": "data get block ~ ~1 ~ TransferCooldown"})
    out.append(p.done())
    p = Probe(lab, "chest_hopper_hopper_chest", 5, "two hoppers in a line under a chest")
    p.setup("setblock ~ ~ ~ chest", "setblock ~ ~1 ~ hopper[facing=down]", "setblock ~ ~2 ~ hopper[facing=down]",
            "setblock ~ ~3 ~ chest{Items:[{Slot:0b,id:\"minecraft:stone\",count:6}]}")
    p.each_tick(70, {f"y{y}": f"data get block ~ ~{y} ~ Items[0].count" for y in range(4)})
    out.append(p.done())
    p = Probe(lab, "hopper_picks_up_item", 5)
    p.setup("setblock ~ ~ ~ hopper[facing=down]", "summon item ~0.5 ~1.2 ~0.5 {Item:{id:\"minecraft:stone\",count:5}}")
    p.each_tick(20, {"hopper": "data get block ~ ~ ~ Items[0].count", "item_Pos": ent("item", "Pos")})
    out.append(p.done())
    for kind in ("dropper", "dispenser"):
        for period in (1, 2, 3, 4, 5, 6, 8, 10):
            p = Probe(lab, f"{kind}_period_{period}", 5, "redstone block on for `period` ticks, off for `period` ticks; items left after every tick")
            p.setup(f"setblock ~ ~ ~ {kind}[facing=up]{{Items:[{{Slot:0b,id:\"minecraft:stone\",count:64}}]}}")
            left = []
            for t in range(48):
                if t % period == 0:
                    p.cmd(f"setblock ~1 ~ ~ {'redstone_block' if (t // period) % 2 == 0 else 'air'}")
                step_exact(lab.rcon, 1)
                left.append(p.get("data get block ~ ~ ~ Items[0].count"))
                p.steps.append({"tick": 1})
            p.steps.append({"read_after_every_tick": "data get block ~ ~ ~ Items[0].count", "as": "left"})
            p.observed["left"] = left
            out.append(p.done())

    # Falling blocks, minecart
    for kind in ("sand", "gravel", "red_sand"):
        for h in ((1, 2, 3, 5, 10, 20) if kind == "sand" else (3, 10)):
            p = Probe(lab, f"{kind}_drop_{h:02d}", 5, "placed h blocks above its landing place")
            p.setup(f"setblock ~ ~{h} ~ {kind}")
            p.each_tick(60, {"Pos": ent("falling_block", "Pos"), "landed": f"execute if block ~ ~ ~ {kind}"}, stop=lambda r: bool(r["landed"]))
            out.append(p.done())
    for rider in ("", ",Passengers:[{id:\"minecraft:pig\",NoAI:1b}]"):
        p = Probe(lab, f"minecart_powered_rail_{'pig' if rider else 'empty'}", 5, "all rails powered; the cart starts next to a block")
        p.setup("fill ~-20 ~-1 ~ ~20 ~-1 ~ redstone_block", "fill ~-20 ~ ~ ~20 ~ ~ powered_rail[shape=east_west]", "setblock ~-21 ~ ~ stone",
                f"summon minecart ~-19.5 ~0.0625 ~0.5 {{Motion:[0.1,0.0,0.0]{rider}}}")
        p.each_tick(100, {"Pos": ent("minecart", "Pos")})
        out.append(p.done())

    # Comparator readings
    comp = "data get block ~1 ~ ~ OutputSignal"
    p = Probe(lab, "comparator_reads_item_frame", 5, "frame on the west side of a stone block, comparator on its east side (the glass makes it look again); a list by ItemRotation 0..7, then an empty frame")
    signals = []
    for rot in (*range(8), None):
        item = f"Item:{{id:\"minecraft:stick\",count:1}},ItemRotation:{rot}b," if rot is not None else ""
        p.cmd("kill @e[type=item_frame]", "fill ~ ~ ~ ~1 ~ ~ air", "setblock ~ ~ ~ stone",
              f"summon item_frame ~-0.5 ~0.5 ~0.5 {{{item}Facing:4b,Fixed:1b}}", "setblock ~1 ~ ~ comparator[facing=west]",
              "setblock ~1 ~1 ~ glass", "setblock ~1 ~1 ~ air")
        p.tick(4)
        signals.append(p.get(comp))
        p.steps.append({"append": comp, "as": "signals"})
    p.observed["signals"] = signals
    out.append(p.done())

    def block_signals(name: str, blocks: Sequence[str]) -> None:
        q = Probe(lab, name, 5, "one comparator signal for each block in the steps")
        res = []
        for b in blocks:
            q.cmd("fill ~ ~ ~ ~1 ~ ~ air", f"setblock ~ ~ ~ {b}", "setblock ~1 ~ ~ comparator[facing=west]",
              "setblock ~1 ~1 ~ glass", "setblock ~1 ~1 ~ air")
            q.tick(4)
            res.append(q.get(comp))
            q.steps.append({"append": comp, "as": "signals"})
        q.observed["signals"] = res
        out.append(q.done())

    for pages in (1, 2, 3, 5, 15, 16, 40):
        book = "Book:{id:\"minecraft:writable_book\",count:1,components:{\"minecraft:writable_book_content\":{pages:[" + ",".join(["{raw:\"a\"}"] * pages) + "]}}}"
        block_signals(f"comparator_reads_lectern_{pages}_pages", [f"lectern[facing=north,has_book=true]{{{book},Page:{n}}}" for n in range(pages)])
    block_signals("comparator_reads_composter", [f"composter[level={n}]" for n in range(9)])
    block_signals("comparator_reads_cauldrons", ["cauldron", *(f"water_cauldron[level={n}]" for n in (1, 2, 3)), "lava_cauldron", *(f"powder_snow_cauldron[level={n}]" for n in (1, 2, 3))])
    for item, n in (("wheat_seeds", 10), ("wheat", 10), ("pumpkin_pie", 3)):
        for i in range(n):
            p = Probe(lab, f"composter_fed_{item}_{i}", 5, "a hopper feeds the composter from above; level and items left after every tick")
            p.setup("setblock ~ ~ ~ composter", f"setblock ~ ~1 ~ hopper[facing=down]{{Items:[{{Slot:0b,id:\"minecraft:{item}\",count:64}}]}}")
            level, left = [], []
            lv = 0
            for _ in range(400):
                step_exact(lab.rcon, 1)
                while lv < 8 and p.get(f"execute if block ~ ~ ~ composter[level={lv + 1}]"):
                    lv += 1
                level.append(lv)
                left.append(p.get("data get block ~ ~1 ~ Items[0].count"))
                if lv == 8:
                    break
            p.steps.append({"each_tick": len(level), "read": {"level": "level of the composter", "left": "data get block ~ ~1 ~ Items[0].count"}})
            p.observed.update(level=level, left=left)
            out.append(p.done())

    # Mobs
    for size in (3, 1, 0):
        p = Probe(lab, f"slime_split_size_{size}", 5, "NBT Size (0 is the smallest slime); 40 kills, number of slimes left 21 ticks after each")
        res = []
        sizes = set()
        for _ in range(40):
            p._do(f"summon slime ~0.5 ~ ~0.5 {{Size:{size},NoAI:1b,PersistenceRequired:1b,Tags:[big]}}")
            p._do("damage @e[tag=big,limit=1] 1000 minecraft:generic")
            step_exact(lab.rcon, 21)
            res.append(int(p.get("execute if entity @e[type=slime]") or 0))
            if res[-1]:
                sizes.add(p.get(ent("slime", "Size")))
            p._do("tp @e[type=slime] ~ -400 ~")
            step_exact(lab.rcon, 1)
        p.steps.append({"times": 40, "do": [
            f"summon slime ~0.5 ~ ~0.5 {{Size:{size},NoAI:1b,PersistenceRequired:1b,Tags:[big]}}", "damage @e[tag=big,limit=1] 1000 minecraft:generic",
            {"tick": 21}, {"append": "execute if entity @e[type=slime]", "as": "children"}, "remove every slime"]})
        p.observed.update(children=res, child_sizes=sorted(sizes))
        out.append(p.done())
    p = Probe(lab, "sheep_regrow", 5, "ten sheared adults, each alone on one grass block; ticks until the wool is back")
    cells = [(x, z) for x in (-8, -4, 0, 4, 8) for z in (-3, 3)]
    for i, (x, z) in enumerate(cells):
        p.setup(*glass_cell(x, z), f"setblock ~{x} ~-1 ~{z} grass_block", f"summon sheep ~{x + 0.5} ~ ~{z + 0.5} {{Sheared:1b,Tags:[s{i}]}}")
    regrown: List[Optional[int]] = [None] * len(cells)
    for t in range(1, 15001):
        step_exact(lab.rcon, 1)
        for i in range(len(cells)):
            if regrown[i] is None and p.get(f"execute if entity @e[tag=s{i},nbt={{Sheared:0b}}]"):
                regrown[i] = t
        if None not in regrown:
            break
    p.steps.append({"each_tick": t, "record": "the tick at which sheep s0..s9 has Sheared:0b", "as": "regrown"})
    p.observed["regrown"] = regrown
    out.append(p.done())

    # Warden. Without a dig cooldown a summoned warden digs itself in at once and can hear and feel nothing.
    p = Probe(lab, "warden_hears_hurt_pig", 5, "anger[] entries after every tick; the pig is hurt on tick 0")
    p.setup(WARDEN, "summon pig ~5.5 ~ ~0.5 {NoAI:1b," + MOB_1000 + "}")
    p.tick(40)
    p.cmd("damage @e[type=pig,limit=1] 1 minecraft:generic")
    p.each_tick(120, {"anger": ent("warden", "anger.suspects[0].anger")})
    for _ in range(3):
        p.cmd("damage @e[type=pig,limit=1] 1 minecraft:generic")
        p.each_tick(45, {f"anger_hit_{_ + 2}": ent("warden", "anger.suspects[0].anger")})
    out.append(p.done())
    p = Probe(lab, "warden_hit_by_zombie", 5, "a direct hit")
    p.setup("time set 18000", WARDEN, "summon zombie ~5.5 ~ ~0.5 {NoAI:1b,PersistenceRequired:1b," + MOB_1000 + "}")
    p.tick(20)
    p.cmd("damage @e[type=warden,limit=1] 1 minecraft:mob_attack by @e[type=zombie,limit=1]")
    p.each_tick(45, {"anger": ent("warden", "anger.suspects[0].anger")})
    out.append(p.done())

    # Allay
    p = Probe(lab, "allay_cooldown_countdown", 5)
    p.setup("summon allay ~0.5 ~ ~0.5 {NoAI:1b,DuplicationCooldown:10L}")
    p.each_tick(13, {"DuplicationCooldown": ent("allay", "DuplicationCooldown")})
    out.append(p.done())
    if lab.helper:
        p = Probe(lab, "allay_duplicates_at_jukebox", 5, "a hopper puts the disc into the jukebox; the allay hears it in a glass cage; the helper then uses amethyst shards on it")
        p.setup("setblock ~3 ~ ~ jukebox", "setblock ~3 ~1 ~ hopper[facing=down]{Items:[{Slot:0b,id:\"minecraft:music_disc_cat\",count:1}]}",
                "fill ~-1 ~ ~-1 ~1 ~1 ~1 glass", "setblock ~ ~ ~ air", "summon allay ~0.5 ~ ~0.5 {Tags:[lp]}", "tp @a[tag=helper] ~0.5 ~ ~2.5", "item replace entity @a[tag=helper] weapon.mainhand with amethyst_shard 8")
        p.tick(60)
        for n in (1, 2):
            p.help("use_on", type="allay")
            p.read(f"allays_after_{n}", "execute if entity @e[type=allay]")
            p.read(f"parent_cooldown_{n}", "data get entity @e[type=allay,tag=lp,limit=1] DuplicationCooldown")
            p.read(f"child_cooldown_{n}", "data get entity @e[type=allay,tag=!lp,limit=1] DuplicationCooldown")
            p.tick(20)
        p.cmd("clear @a[tag=helper]")
        out.append(p.done())
    return out


# ---------------------------------------------------------------------- section a and b: redstone circuits
#
# Circuits are placed by rsforge.mc_server.deploy_circuit and driven by set_live_input, and compared with the same
# functions as examples/differential_fuzzer.py and examples/vanilla_quirk_suite.py.

PALETTE: Dict[str, int] = {}


class CircuitProbe(Probe):
    def __init__(self, lab: Lab, name: str, circuit: Dict[str, Any], note: Optional[str] = None, slot: int = 6):
        super().__init__(lab, name, slot, note)
        step_exact(lab.rcon, 20)  # a removed repeater leaves its scheduled tick behind for up to 8 ticks
        self.circuit = circuit
        self.off = mc_server.deploy_circuit(lab.rcon, circuit, origin=self.o)
        self.setup_cmds = [{"deploy_circuit": circuit}]  # type: ignore[list-item]
        at = [b["pos"] for b in circuit["blocks"]]
        lo = [min(p[i] for p in at) - (i != 1) for i in range(3)]
        hi = [max(p[i] for p in at) + (2 if i == 1 else 1) for i in range(3)]
        self.box = lo, hi
        self.snaps: List[Dict[Pos, Tuple[str, Dict[str, Any]]]] = []
        self.engine: Dict[str, Any] = {}
        self.silent: Dict[Pos, Tuple[Any, Any]] = {}  # cells that changed without the client being told: what it shows, what is there
        for inv in circuit.get("inventories", []):
            for s in inv["slots"]:
                lab.rcon.command(f"item replace block {self.cell(inv['pos'])} container.{s['slot']} with {s['item']} {s['count']}")
            locked = [i for i in range(9) if inv.get("locked_slots", 0) >> i & 1]
            if locked:
                lab.rcon.command(f"data merge block {self.cell(inv['pos'])} {{disabled_slots:[I;{','.join(map(str, locked))}]}}")
        by_pos = {tuple(b["pos"]): b for b in circuit["blocks"]}
        for x, y, z in circuit.get("waterlogged", []):
            lab.rcon.command(f"setblock {self.cell((x, y, z))} {to_minecraft_blockstate(by_pos[x, y, z], waterlogged=True, by_pos=by_pos)}")
            # Only a block update makes the water of a block set by a command flow.
            spot, tmp, back = ((x, y - 1, z), "crying_obsidian", "obsidian") if y == 1 else ((x, y + 1, z), "stone", "air")
            for block in (tmp, back):
                lab.rcon.command(f"setblock {self.cell(spot)} {block}")
        for e in circuit.get("entities", []):
            kind = "chest_minecart" if e["variant"] == "chest" else "minecart"
            lab.rcon.command(f"summon {kind} {self.cell(e['pos'])} {{Tags:[lp],Motion:[{e['vel'][0]}d,0d,0d]}}")

    def cell(self, pos: Sequence[float]) -> str:
        return " ".join(f"{a + b:g}" if isinstance(a, int) else f"{a + b:.4f}" for a, b in zip(pos, self.off))

    def read_contents(self) -> Dict[str, Any]:
        """What lies in every container of the circuit, slot by slot, and where the cart is."""
        out: Dict[str, Any] = {}
        boxes = [tuple(b["pos"]) for b in self.circuit["blocks"] if b["type"] in ("hopper", "barrel", "chest", "dropper") or b.get("kind") == "crafter"]
        if boxes:
            out["inventories"] = {}
            for pos in sorted(boxes):
                items = self.get(f"data get block {self.cell(pos)} Items") or []
                if items:
                    out["inventories"][",".join(map(str, pos))] = [[i["Slot"], i["id"].removeprefix("minecraft:"), i.get("count", i.get("Count"))] for i in items]
        if self.circuit.get("entities"):
            raw = self.get(f"execute positioned {self.cell([0, 0, 0])} run data get entity @e[tag=lp,limit=1,sort=nearest] Pos")
            out["cart_pos"] = raw and [round(c - o, 4) for c, o in zip(raw, self.off)]
        if out:
            self.steps.append({"read_contents": "contents"})
            self.observed.setdefault("contents", []).append(out)
        return out

    def inputs(self, values: Dict[str, int]) -> None:
        for port, value in values.items():
            mc_server.set_live_input(self.lab.rcon, self.circuit, self.off, port, value)
        self.steps.append({"inputs": values})

    def outputs_now(self) -> Dict[str, int]:
        return {p["name"]: self.output(p) for p in self.circuit.get("outputs", [])}

    def output(self, port: Dict[str, Any]) -> int:
        return int(mc_server.read_live_output(None, self.lab.rcon, self.circuit, self.off, port["name"]))

    def read_outputs(self, key: str = "outputs") -> Dict[str, int]:
        out = self.outputs_now()
        self.steps.append({"read_outputs": key})
        self.observed.setdefault(key, []).append(out)
        return out

    def snapshot(self, tries: int = 40) -> Dict[Pos, Any]:
        """Ask the helper for the block states, then have the server confirm every one of them in the same tick."""
        assert self.lab.helper is not None
        lo, hi = self.box
        cells = [(x, y, z) for x in range(lo[0], hi[0] + 1) for y in range(lo[1], hi[1] + 1) for z in range(lo[2], hi[2] + 1)]
        for _ in range(tries):
            got = self.lab.helper.call("box", **{"from": [a + b for a, b in zip(lo, self.off)], "to": [a + b for a, b in zip(hi, self.off)]})
            shown = list(got)
            got = [self.silent[c][1] if c in self.silent and self.silent[c][0] == g else g for c, g in zip(cells, got)]
            if None not in got and self.confirm(cells, [block_state(*g) for g in got]):
                break
            time.sleep(0.05)
        else:  # the server does not send every change of a wire's shape or of a piston, so ask it about these cells
            for i, (c, g) in enumerate(zip(cells, got)):
                if not g or not self.confirm([c], [block_state(*g)]):
                    got[i] = self.server_state(c, [x[0] for x in [g, *got] if x])
                    self.silent[c] = shown[i], got[i]
        snap = dict(zip(cells, got))
        self.snaps.append(snap)
        return snap

    def read_cells(self, key: str = "cells") -> None:
        snap = self.snapshot()
        num = lambda c: PALETTE.setdefault(block_state(*snap[c]), len(PALETTE))
        own = [tuple(b["pos"]) for b in self.circuit["blocks"]]
        rest = {c for c, s in snap.items() if s[0] != "air"} - set(own)
        self.steps.append({"read_cells": key})
        self.observed.setdefault(key, []).append(
            {"blocks": [num(c) for c in own], "elsewhere": {",".join(map(str, c)): num(c) for c in sorted(rest)}})

    def server_state(self, cell: Pos, names: Sequence[str]) -> List[Any]:
        """Find a block state by asking the server about every block of the circuit and every value of its properties."""
        names = [*dict.fromkeys([*names, "moving_piston", "piston_head", "water"])]
        name = next((n for n in names if self.confirm([cell], [n])), None)
        if name is None:
            raise RuntimeError(f"{self.name}: cannot tell what is at {cell}")
        props: Dict[str, Any] = {}
        for k, values in STATE_VALUES.items():
            if k in ("north", "east", "south", "west") and name != "redstone_wire":
                values = ("true", "false", "none", "low", "tall")
            found = next((v for v in values if self.confirm([cell], [f"{name}[{k}={v}]"])), None)
            if found is not None:
                props[k] = {"true": True, "false": False}.get(found, found)  # type: ignore[call-overload]
        return [name, props]

    def confirm(self, cells: List[Pos], states: List[str]) -> bool:
        tests = [f" if block {c[0] + self.off[0]} {c[1] + self.off[1]} {c[2] + self.off[2]} {s}" for c, s in zip(cells, states)]
        cmd = "execute"
        for t in tests + [""]:
            if not t or len(cmd) + len(t) > 1400:
                if "passed" not in self.lab.rcon.command(cmd):
                    return False
                cmd = "execute"
            cmd += t
        return True

    def blocks_at(self, world: Sequence[Pos]) -> List[Dict[str, Any]]:
        """Answer the fuzzer's compare functions from the last snapshot, as its Mineflayer bot does."""
        out = []
        for w in world:
            name, props = self.snaps[-1].get(tuple(a - b for a, b in zip(w, self.off)), ("air", {}))  # type: ignore[arg-type]
            out.append({"loaded": True, "name": name, "properties": props})
        return out

    def done(self) -> Dict[str, Any]:
        return dict(super().done(), engine=self.engine)


BOOLS = ("true", "false")
STATE_VALUES: Dict[str, Sequence[Any]] = {
    "facing": ("north", "east", "south", "west", "up", "down"), "power": range(16), "delay": range(1, 5), "level": range(16),
    "powered": BOOLS, "extended": BOOLS, "short": BOOLS, "lit": BOOLS, "locked": BOOLS, "waterlogged": BOOLS, "open": BOOLS, "enabled": BOOLS,
    "triggered": BOOLS, "crafting": BOOLS, "has_book": BOOLS, "has_record": BOOLS, "in_wall": BOOLS, "inverted": BOOLS, "occupied": BOOLS,
    "up": BOOLS, "down": BOOLS, **{d: ("none", "side", "up") for d in ("north", "east", "south", "west")},
    "type": ("normal", "sticky", "single", "left", "right", "top", "bottom", "double"), "half": ("top", "bottom", "upper", "lower"),
    "mode": ("compare", "subtract"), "face": ("floor", "wall", "ceiling"), "sculk_sensor_phase": ("inactive", "active", "cooldown"),
    "shape": ("north_south", "east_west", "ascending_east", "ascending_west", "ascending_north", "ascending_south", "south_east",
              "south_west", "north_west", "north_east", "straight", "inner_left", "inner_right", "outer_left", "outer_right"),
    "hinge": ("left", "right"), "note": range(25), "instrument": ("harp", "basedrum", "snare", "hat", "bass"), "axis": ("x", "y", "z"),
    "orientation": ("north_up", "east_up", "south_up", "west_up", "up_north", "down_north"),
}


def block_state(name: str, props: Dict[str, Any]) -> str:
    text = ",".join(f"{k}={str(v).lower()}" for k, v in sorted(props.items()))
    return f"{name}[{text}]" if text else name


def engine_run(eng: RedstoneEngine, circuit: Dict[str, Any], settle: int, steps: Sequence[Tuple[Dict[str, int], int]], upto: int, version: Optional[str] = None) -> Dict[str, Any]:
    """The engine after the first `upto` steps, on the same schedule as the live server.

    There a command flips the levers, which no sculk sensor hears."""
    t, schedule = settle, []
    for inp, dt in steps[:upto]:
        schedule += [{"tick": t + 1, "port": k, "value": v} for k, v in inp.items()]
        t += dt
    return eng.simulate(circuit, ticks=t, schedule=schedule, silent_inputs=True, **({"version": version} if version else {}))


def compare_contents(circuit: Dict[str, Any], final: Dict[str, Any], game: Dict[str, Any]) -> List[Dict[str, Any]]:
    """Differences between the containers and the cart of the engine's final circuit and what `read_contents` saw."""
    kept = {",".join(map(str, i["pos"])): [[s["slot"], s["item"], s["count"]] for s in i["slots"]] for i in final.get("inventories", []) if i["slots"]}
    seen = game.get("inventories", {})
    bad = [{"pos": [int(c) for c in k.split(",")], "rs": kept.get(k, []), "mc": seen.get(k, [])}
           for k in sorted({*kept, *seen}) if kept.get(k, []) != seen.get(k, [])]
    if circuit.get("entities"):
        cart = next((e["pos"] for e in final.get("entities", [])), None)
        real = game["cart_pos"]
        if (cart is None) != (real is None) or (cart and max(abs(a - b) for a, b in zip(cart, real)) > 0.01):
            bad.append({"pos": "cart", "rs": cart and [round(c, 4) for c in cart], "mc": real})
    return bad


def many_fuzz_probes(lab: Lab, counts: Dict[str, int], first_seed: int, keep_bad: int, keep_good: int, version: Optional[str] = None, prefix: str = "rare") -> List[Dict[str, Any]]:
    """Run many random circuits, each differing one twice, and keep the differing ones and a sample of the rest.

    The totals per mode and the seed of every circuit that differed end up in the head of the file."""
    rng = random.Random(first_seed)
    good: Dict[str, List[Dict[str, Any]]] = {m: [] for m in counts}
    bad: List[Dict[str, Any]] = []
    totals: Dict[str, Dict[str, int]] = {}
    for mode, count in counts.items():
        row = totals[mode] = {"compared": 0, "never_settle": 0, "differ": 0, "differ_but_never_settle": 0, "unstable": 0}
        for seed in range(first_seed, first_seed + count):
            p = fuzz_probe(lab, mode, seed, version)
            p["name"] = f"{prefix}_{mode}_{seed}"
            row["compared"] += 1
            row["never_settle"] += not p["engine"]["settles"]
            if not p["engine"]["diffs"]:
                good[mode].append(p)
                continue
            again = fuzz_probe(lab, mode, seed, version)
            p["unstable"] = again["observed"] != p["observed"]
            row["differ" if p["engine"]["settles"] else "differ_but_never_settle"] += 1
            row["unstable"] += p["unstable"]
            bad.append(p)
        print(f"  {mode}: {row}", flush=True)
    lab.summary["totals"] = totals
    lab.summary["differing"] = [[p["name"], len(p["engine"]["diffs"])] for p in bad]

    # Smallest first, but one of each kind of difference before the second of any kind.
    size = lambda p: (not p["engine"]["settles"], len(p["setup"][0]["deploy_circuit"]["blocks"]) + 5 * len(p["engine"]["diffs"]))
    groups: Dict[str, List[Dict[str, Any]]] = {}
    for p in sorted(bad, key=size):
        d = p["engine"]["diffs"][0]
        what = d["pos"] if d["pos"] == "cart" else [d[k].get("name", list(d[k])) if isinstance(d[k], dict) else type(d[k]).__name__ for k in ("engine", "game")]
        groups.setdefault(f"{p['name'].split('_')[1]} {what}", []).append(p)
    rounds = [g[i] for i in range(max(map(len, groups.values()), default=0)) for g in groups.values() if i < len(g)]
    kept = sorted(rounds[:keep_bad], key=size)
    per_mode = -(-keep_good // len(counts))
    return kept + [p for m in counts for p in rng.sample(good[m], min(per_mode, len(good[m])))]


def section_j(lab: Lab) -> List[Dict[str, Any]]:
    import differential_fuzzer as fuzz

    return many_fuzz_probes(lab, {"static": 300, "dynamic": 150, "chaos": 150, **{m: 60 for m in fuzz.FEATURES}}, 1000, 60, 60)


def fuzz_case(mode: str, seed: int, version: Optional[str] = None) -> Tuple[Dict[str, Any], int, List[Tuple[Dict[str, int], int]]]:
    """Circuit, ticks to settle and input steps of one random circuit, for the engine profile `version` if one is given."""
    import differential_fuzzer as fuzz

    if version:
        circuit, settle, steps = fuzz_case(mode, seed)
        circuit["version"] = version
        if version == "java_1_18":  # copper bulbs came with 1.21, so a lamp stands in their place
            for b in circuit["blocks"]:
                if b["type"] == "copper_bulb":
                    b.pop("powered", None)
                    b.update(type="lamp", lit=False)
        return circuit, settle, steps
    if mode == "static":
        circuit, vectors = fuzz.generate_random_circuit(seed)
        return circuit, 24, [(v, 28) for v in vectors]
    if mode in fuzz.FEATURES:
        circuit, steps = fuzz.generate_random_feature_circuit(mode, seed)
        return circuit, 40, steps
    make = fuzz.generate_random_chaos_circuit if mode == "chaos" else fuzz.generate_random_dynamic_circuit
    circuit, steps = make(seed)
    return circuit, 16, steps


def fuzz_probe(lab: Lab, mode: str, seed: int, version: Optional[str] = None, slot: int = 6) -> Dict[str, Any]:
    import differential_fuzzer as fuzz

    circuit, settle, steps = fuzz_case(mode, seed, version)
    p = CircuitProbe(lab, f"fuzz_{mode}_{seed}", circuit, slot=slot)
    p.tick(settle)
    settled, diffs = True, []
    for i, (inp, dt) in enumerate(steps, 1):
        p.inputs(inp)
        p.tick(dt)
        if dt < 10:
            continue  # the fuzzer only compares where the circuit had time to settle
        p.read_cells()
        eng = engine_run(lab.engine, circuit, settle, steps, i, version)
        settled &= bool(eng.get("quiescent")) and not int(eng.get("burnout_count", 0))
        blocks = eng["final_circuit"]["blocks"]
        if mode == "static":
            bad = fuzz.compare_all_cells(blocks, p, p.off)
        elif mode in fuzz.FEATURES:
            bad = fuzz.compare_states(blocks, p.snaps[-1]) + compare_contents(circuit, eng["final_circuit"], p.read_contents())
        else:
            bad = fuzz.compare_3d_volume(blocks, p, p.off)[1]
        if bad and not diffs:
            diffs = [{"snapshot": len(p.snaps) - 1, "pos": d["pos"], "engine": d["rs"], "game": d["mc"]} for d in bad]
    # A circuit that never settles has no single right answer at a checkpoint; the fuzzer skips those.
    p.tick(3)
    p.read_cells("cells_3_ticks_later")
    p.engine = {"settles": settled, "diffs": diffs}
    return p.done()


def quirk_probe(lab: Lab, pr: Dict[str, Any]) -> Dict[str, Any]:
    circuit = pr["circuit"]
    p = CircuitProbe(lab, "quirk_" + re.sub(r"\W+", "_", pr["name"]).strip("_").lower(), circuit)
    diffs = []

    def compare(step: int, eng: Dict[str, Any]) -> None:
        game = p.read_outputs()
        if any(int(eng.get(k, 0)) != v for k, v in game.items()):
            diffs.append({"step": step, "engine": {k: int(eng.get(k, 0)) for k in game}, "game": game})

    if pr["kind"] == "vectors":
        settle = pr.get("settle", 12)
        p.tick(settle)
        for i, vec in enumerate(pr["vectors"]):
            p.inputs(vec)
            p.tick(settle)
            compare(i, lab.engine.simulate(circuit, ticks=settle, inputs=vec)["outputs"])
    else:
        p.tick(10)
        sid = int(lab.engine.sim_open(circuit, settle_ticks=10)["session_id"])
        for i, (inp, dt) in enumerate(pr["steps"]):
            p.inputs(inp)
            p.tick(dt)
            compare(i, lab.engine.sim_step(sid, inputs=inp, ticks=dt)["outputs"])
        lab.engine.sim_close(sid)
    p.engine = {"diffs": diffs}
    return p.done()


def section_a(lab: Lab) -> List[Dict[str, Any]]:
    import vanilla_quirk_suite

    out = [quirk_probe(lab, pr) for pr in vanilla_quirk_suite.build_all_probes()]
    for mode, count in (("static", 110), ("dynamic", 20), ("chaos", 20)):
        out += [fuzz_probe(lab, mode, 100 + i) for i in range(count)]
    return out


# Templates that are pure redstone with at most four inputs. The specs say what each one is documented to do.
TRUTH_TABLES: Dict[str, Tuple[str, int]] = {
    "not_gate": ("Y = !A", 20), "and_gate": ("Y = A & B", 20), "or_gate": ("Y = A | B", 20),
    "xor_gate": ("Y = A ^ B", 20), "xor_bulky": ("Y = A ^ B", 30), "half_adder": ("S = A ^ B; C = A & B", 20),
    "analog_subtractor": ("Y = sub(A, B)", 20), "analog_compare": ("Y = (A >= B) ? A : 0", 20),
    "glass_diode_tower": ("TOP_OUT = BOT_IN | TOP_IN; BOT_OUT = BOT_IN", 20), "target_redirect": ("Y = A", 20),
    "tileable_1wide_not": ("Y = !A", 20), "nontileable_dust_not": ("Y = !A", 20),
    "cpu_pipeline_32": ("OUT_A = A; OUT_B = B; OR_OUT = A | B", 200),
    "analog_redcoder_16ch": ("; ".join(f"Y{i} = A == {i}" for i in range(1, 16)), 40),
}
# Templates with memory: inputs, then ticks. The outputs are read after every single tick.
SEQUENCES: Dict[str, List[Tuple[Dict[str, int], int]]] = {
    "copper_bulb_tff": [({"T": 1}, 6), ({"T": 0}, 6)] * 3,
    "sticky_piston_tff": [({"PULSE": 1}, 16), ({"PULSE": 0}, 16)] * 3,
    "repeater_dlatch": [({"D": d, "LOCK": k}, 10) for d, k in ((1, 0), (1, 1), (0, 1), (0, 0), (0, 1), (1, 1), (1, 0))],
    "sr_latch": [({"S": s, "R": r}, 10) for s, r in ((1, 0), (0, 0), (0, 1), (0, 0), (1, 0), (0, 0), (1, 1))],
    "qc_bud_piston": [({"QC_SRC": 1}, 10), ({"QC_SRC": 0}, 10)] * 2,
    "double_piston_extender": [({"EXTEND": 1}, 60), ({"EXTEND": 0}, 60)] * 2,
    "piston_feed_tape": [({"STEP": 1}, 40), ({"STEP": 0}, 40)] * 4,
}


def section_b(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    for name, (spec, settle) in TRUTH_TABLES.items():
        p = CircuitProbe(lab, f"template_{name}", lab.engine.get_template(name), f"spec: {spec}")
        analog = sum(i.get("kind") == "analog" for i in p.circuit["inputs"])
        values = list(range(16)) if analog == 1 else [0, 1, 4, 7, 8, 14, 15]
        rep = mc_server.differential_verify_truth_table(
            lab.engine, lab.rcon, None, p.circuit, spec, origin=p.o, settle_ticks=settle, analog_values=values,
            headed_player=lab.player, dwell_s=0, auto_camera=False, show_hud=False)
        lab.rcon.command("tick rate 1000")  # the SDK function leaves the server running
        lab.rcon.command("tick freeze")
        p.steps.append({"tick": settle})
        p.observed["outputs"] = []
        for c in rep["comparisons"]:
            p.steps += [{"inputs": c["inputs"]}, {"tick": settle}, {"read_outputs": "outputs"}]
            p.observed["outputs"].append(c["minecraft_1_21_4"])
        p.engine = {"meets_spec": rep["rsforge_verified"], "diffs": [
            {"inputs": c["inputs"], "engine": {k: c["rsforge"].get(k) for k in c["minecraft_1_21_4"]}, "game": c["minecraft_1_21_4"]}
            for c in rep["comparisons"] if not c["agreed"]]}
        out.append(p.done())
    for name, steps in SEQUENCES.items():
        p = CircuitProbe(lab, f"template_{name}", lab.engine.get_template(name), "outputs are read after every tick")
        p.tick(40)
        sid = int(lab.engine.sim_open(p.circuit, settle_ticks=40)["session_id"])
        diffs = []
        for s, (inp, ticks) in enumerate(steps):
            p.inputs(inp)
            p.steps.append({"each_tick_outputs": ticks})
            for t in range(ticks):
                step_exact(lab.rcon, 1)
                game = p.outputs_now()
                p.observed.setdefault("outputs", []).append(game)
                eng = lab.engine.sim_step(sid, inputs=inp if t == 0 else {}, ticks=1)["outputs"]
                if any(int(eng.get(k, 0)) != v for k, v in game.items()):
                    diffs.append({"input_step": s, "tick": t + 1, "engine": {k: int(eng.get(k, 0)) for k in game}, "game": game})
        lab.engine.sim_close(sid)
        p.engine = {"diffs": diffs}
        out.append(p.done())
    return out


# --------------------------------------------------------------------------------------------- h. wave 23 mechanics

CHILD = "@e[type=!player,type=!item,type=!experience_orb,tag=!lp,limit=1]"
OWNER = "Owner:[I;1,2,3,4]"  # no such player exists
DYES = ("white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue",
        "brown", "green", "red", "black")
# Name: the two parents as (mob, extra data), the fields that a child can inherit.
BREEDERS: Dict[str, Tuple[Tuple[str, str], Tuple[str, str], Tuple[str, ...]]] = {
    "cow": (("cow", ""), ("cow", ""), ()),
    "mooshroom": (("mooshroom", 'Type:"red"'), ("mooshroom", 'Type:"brown"'), ("Type",)),
    "pig": (("pig", ""), ("pig", ""), ()),
    "sheep": (("sheep", "Color:0b"), ("sheep", "Color:14b"), ("Color", "Sheared")),
    "chicken": (("chicken", ""), ("chicken", ""), ()),
    "rabbit": (("rabbit", "RabbitType:1"), ("rabbit", "RabbitType:4"), ("RabbitType",)),
    "wolf": (("wolf", f'{OWNER},variant:"minecraft:pale",CollarColor:14b'), ("wolf", f'{OWNER},variant:"minecraft:ashen",CollarColor:11b'),
             ("variant", "CollarColor", "Sitting")),
    "cat": (("cat", f'{OWNER},variant:"minecraft:tabby",CollarColor:14b'), ("cat", f'{OWNER},variant:"minecraft:black",CollarColor:11b'),
            ("variant", "CollarColor", "Sitting")),
    "ocelot": (("ocelot", "Trusting:1b"), ("ocelot", "Trusting:1b"), ("Trusting",)),
    "fox": (("fox", 'Type:"red"'), ("fox", 'Type:"snow"'), ("Type",)),
    "goat": (("goat", "IsScreamingGoat:0b"), ("goat", "IsScreamingGoat:1b"), ("IsScreamingGoat", "HasLeftHorn", "HasRightHorn")),
    "bee": (("bee", ""), ("bee", ""), ("HasNectar", "HasStung")),
    "hoglin": (("hoglin", "NoAI:0b,IsImmuneToZombification:1b"), ("hoglin", "NoAI:0b,IsImmuneToZombification:1b"),
               ("IsImmuneToZombification", "CannotBeHunted")),
    "strider": (("strider", ""), ("strider", ""), ()),
    "axolotl": (("axolotl", "Variant:0"), ("axolotl", "Variant:3"), ("Variant",)),
    "turtle": (("turtle", ""), ("turtle", ""), ()),
    "frog": (("frog", ""), ("frog", ""), ()),
    "armadillo": (("armadillo", ""), ("armadillo", ""), ("state",)),
    "sniffer": (("sniffer", ""), ("sniffer", ""), ()),
    "llama": (("llama", "Tame:1b,Strength:5,Variant:0"), ("llama", "Tame:1b,Strength:2,Variant:3"), ("Tame", "Strength", "Variant")),
    "trader_llama_llama": (("trader_llama", "Tame:1b,Strength:5,Variant:0"), ("llama", "Tame:1b,Strength:2,Variant:3"),
                           ("Tame", "Strength", "Variant")),
    "llama_trader_llama": (("llama", "Tame:1b,Strength:2,Variant:3"), ("trader_llama", "Tame:1b,Strength:5,Variant:0"),
                           ("Tame", "Strength", "Variant")),
}


def room(rx: int, h: int, rz: int, wall: str = "glass") -> List[str]:
    """A closed room around ~0 ~ ~0 with walls and a lid; the inside is 2*rx+1 by h by 2*rz+1 blocks."""
    return [
        f"fill ~{-rx - 1} ~ ~{-rz - 1} ~{rx + 1} ~{h} ~{rz + 1} {wall}",
        f"fill ~{-rx} ~ ~{-rz} ~{rx} ~{h - 1} ~{rz} air",
    ]


@redo
def mob_breed_probe(lab: Lab, name: str, kind: str, a: Tuple[str, str], b: Tuple[str, str], fields: Sequence[str], child_attrs: Sequence[str] = (), owner_near: bool = True) -> Dict[str, Any]:
    pet = OWNER in a[1]
    note = {"turtle": "birth_tick is the tick in which a parent gets HasEgg", "frog": "birth_tick is the tick in which a parent becomes pregnant",
            "sniffer": "birth_tick is the tick in which the item appears"}.get(kind)
    if pet:
        note = "the owner is the helper, who stands in the room" if owner_near else "the owner is not online; such a pet sits down by itself"
    p = Probe(lab, name, 5, note)
    p.setup(*room(4, 4, 4))
    if kind in ("axolotl", "nautilus"):
        p.setup("fill ~-4 ~ ~-4 ~4 ~1 ~4 water")
    for tag, x, (mob, extra) in (("a", -0.5, a), ("b", 1.5, b)):
        p.setup(f"summon {mob} ~{x:g} ~ ~0.5 {{Tags:[lp,{tag}],Age:0,InLove:600,PersistenceRequired:1b{',' + extra if extra else ''}}}")
    if pet and owner_near:
        p.setup("tp @a[tag=helper] ~3.5 ~ ~3.5", *(f"data modify entity @e[tag={t},limit=1] Owner set from entity @a[tag=helper,limit=1] UUID" for t in "ab"))
    done = {
        "turtle": "execute if entity @e[type=turtle,nbt={HasEgg:1b}]",
        "frog": "execute if entity @e[type=frog,nbt={Brain:{memories:{\"minecraft:is_pregnant\":{}}}}]",
        "sniffer": "execute if entity @e[type=item]",
    }.get(kind, f"execute if entity {CHILD}")
    born = p.until("birth_tick", done, 250)
    for t in "ab":
        for k in ("Pos", "Age", "InLove"):
            p.read(f"{t}_{k}", f"data get entity @e[tag={t},limit=1] {k}")
        if kind == "turtle":
            p.read(f"{t}_HasEgg", f"data get entity @e[tag={t},limit=1] HasEgg")
        if kind == "frog":
            p.read(f"{t}_pregnant", f"execute if data entity @e[tag={t},limit=1] Brain.memories.\"minecraft:is_pregnant\"")
    if born:
        if kind == "sniffer":
            p.read("item", "data get entity @e[type=item,limit=1] Item")
            p.read("item_Pos", "data get entity @e[type=item,limit=1] Pos")
        if kind not in ("turtle", "frog", "sniffer"):
            for mob in sorted({a[0], b[0]}):
                p.read(f"children_{mob}", f"execute if entity @e[type={mob},tag=!lp]")
            for k in ("Pos", "Age", "Health", *fields):
                p.read(f"child_{k}", f"data get entity {CHILD} {k}")
            if pet:
                p.read("child_has_owner", f"execute if data entity {CHILD} Owner")
            for at in child_attrs:
                p.read(f"child_{at}", f"attribute {CHILD} minecraft:{at} base get")
        p.read("xp_orbs", "execute if entity @e[type=experience_orb]")
        p.read("xp_value", "data get entity @e[type=experience_orb,limit=1] Value")
    if pet and owner_near:
        p.cmd("tp @a[tag=helper] ~0.5 ~30 ~-24.5")
    return p.done()


def breeding_probes(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    for mob, (a, b, fields) in BREEDERS.items():
        pet = OWNER in a[1]
        if lab.helper or not pet:
            out += [mob_breed_probe(lab, f"breed_{mob}_{i}", "llama" if "llama" in mob else mob, a, b, fields) for i in range(5)]
        if pet:
            out.append(mob_breed_probe(lab, f"breed_{mob}_owner_offline", mob, a, b, fields, owner_near=False))
    for a, b in (("white", "black"), ("red", "yellow"), ("blue", "white"), ("green", "red")):
        pair = [("sheep", f"Color:{DYES.index(c)}b") for c in (a, b)]
        out += [mob_breed_probe(lab, f"breed_sheep_colour_{a}_{b}_{i}", "sheep", pair[0], pair[1], ("Color",)) for i in range(8)]
    parents = []
    for stats, strength, variant in ((PARENT_A, 5, 0), (PARENT_B, 2, 3)):
        attrs = ",".join(f'{{id:"minecraft:{k}",base:{stats[k]}d}}' for k in ATTRS)
        parents.append(("llama", f"Tame:1b,Strength:{strength},Variant:{variant},Health:{stats['max_health']}f,attributes:[{attrs}]"))
    out += [mob_breed_probe(lab, f"breed_llama_strength_{i:02d}", "llama", parents[0], parents[1], ("Strength", "Variant"), ATTRS) for i in range(40)]
    return out


def feeding_probes(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    for name, mob, data, food in (
        ("cow_wheat", "cow", "", "wheat"), ("pig_carrot", "pig", "", "carrot"), ("chicken_wheat_seeds", "chicken", "", "wheat_seeds"),
        ("rabbit_dandelion", "rabbit", "", "dandelion"), ("llama_hay_block", "llama", "Tame:1b,Strength:3", "hay_block"),
        ("llama_wheat", "llama", "Tame:1b,Strength:3,Health:20f", "wheat"), ("llama_hurt_hay_block", "llama", "Tame:1b,Strength:3,Health:20f", "hay_block"),
        ("baby_cow_wheat", "cow", "Age:-24000", "wheat"),
    ):
        p = Probe(lab, f"feed_{name}", 5, "the helper, in survival mode, uses the food on the mob twice; the server does not tick in between")
        p.setup(f"summon {mob} ~0.5 ~ ~0.5 {{Tags:[m],NoAI:1b{',' + data if data else ''}}}", "gamemode survival @a[tag=helper]", "clear @a[tag=helper]",
                f"item replace entity @a[tag=helper] weapon.mainhand with {food} 8", "tp @a[tag=helper] ~0.5 ~ ~2.5 180 20")
        fields = ("InLove", "Age", "Health") + (("Temper",) if mob == "llama" else ())
        for when in ("before", "after_1", "after_2"):
            if when != "before":
                p.help("use_on", type=mob)
            for k in fields:
                p.read(f"{k}_{when}", f"data get entity @e[tag=m,limit=1] {k}")
            p.read(f"food_{when}", "data get entity @a[tag=helper,limit=1] SelectedItem.count")
        p.tick(1)
        for k in fields:
            p.read(f"{k}_one_tick_later", f"data get entity @e[tag=m,limit=1] {k}")
        p.cmd("clear @a[tag=helper]", "gamemode creative @a[tag=helper]")
        out.append(p.done())
    return out


def llama_probes(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    for s in range(1, 6):
        p = Probe(lab, f"llama_chest_{s}", 5, "slots = how many of horse.0, horse.1, ... exist; slot_n = is the stone there")
        p.setup(f"summon llama ~0.5 ~ ~0.5 {{NoAI:1b,Tame:1b,Strength:{s},ChestedHorse:1b}}")
        slots = 0
        for n in range(15):  # horse.14 is the last slot name that commands accept
            p.cmd(f"item replace entity @e[type=llama,limit=1] horse.{n} with stone {n + 1}")
            if not p.read(f"slot_{n}", f"execute if items entity @e[type=llama,limit=1] horse.{n} stone"):
                break
            slots += 1
        p.observed["slots"] = slots
        out.append(p.done())
    for speed in (0.1, 0.2):
        for i in range(5):
            holder = f"UUID:[I;1,2,{int(speed * 10)},{i}]"  # a UUID of its own: the last probe's holder may still be dying
            p = Probe(lab, f"llama_caravan_{'slow' if speed == 0.1 else 'fast'}_{i}", 5, f"the holder h moves {speed} blocks along x before every tick; a is leashed to it")
            p.setup(
                f"summon pig ~-18.5 ~ ~0.5 {{Tags:[h],NoAI:1b,{holder}}}",
                f"summon llama ~-20.5 ~ ~0.5 {{Tags:[a],Tame:1b,Strength:3,leash:{{{holder}}}}}",
                *(f"summon llama ~{x} ~ ~{z} {{Tags:[{t}],Tame:1b,Strength:3}}" for t, x, z in (("b", -20.5, 4.5), ("c", -16.5, 6.5), ("d", -17.5, -4.5))),
            )
            p.each_tick(200, {f"{t}_Pos": f"data get entity @e[tag={t},limit=1] Pos" for t in "habcd"},
                        before=[f"execute as @e[tag=h] at @s run tp @s ~{speed} ~ ~"])
            p.read("a_leashed", "execute if data entity @e[tag=a,limit=1] leash")
            out.append(p.done())
    return out


def natural_trader_probe(lab: Lab, wanted: int = 10, budget_s: float = 600.0) -> Dict[str, Any]:
    """Let the game itself spawn traders. It tries once a day and nearly always gives up, so this runs many days quickly:
    with every other mob cap full, and peaceful, the server does about 6000 ticks a second."""
    p = Probe(lab, "trader_natural_llamas", 5,
              "a trader and its llamas as the game spawns them near the only player who is not a spectator (the helper, at ~0.5 ~ ~0.5); "
              "spawns[i].days = days since the last one; DespawnDelay starts at 48000 and shows how many ticks ago the spawn was")
    caps = {"bat": 18, "squid": 8, "glow_squid": 8, "axolotl": 8, "cod": 24, "cow": 12}
    p.setup("difficulty peaceful", "gamemode creative @a[tag=helper]", "tp @a[tag=helper] ~0.5 ~ ~0.5",
            *(f"summon {k} ~{3 + i % 6}.5 ~5 ~{3 + i // 6}.5 {{NoAI:1b,NoGravity:1b,Invulnerable:1b}}" for k, n in caps.items() for i in range(n)),
            "gamerule doMobSpawning true", "gamerule doTraderSpawning true")
    lab.rcon.command("tick rate 10000")
    here = "execute if entity @e[type=wandering_trader]"
    spawns: List[Dict[str, Any]] = []
    end = time.time() + budget_s
    try:
        steps = 0
        while len(spawns) < wanted and time.time() < end:
            step_exact(lab.rcon, 1200)  # the spawner acts once every 1200 ticks
            steps += 1
            if not p.get(here):
                continue
            got: Dict[str, Any] = {"days": steps / 20}
            steps = 0
            holder = parse_snbt(p.raw(f"data get entity {TRADER} UUID").split(": ", 1)[1])
            for k in ("Pos", "DespawnDelay"):
                got[f"trader_{k}"] = p._query(f"data get entity {TRADER} {k}")
            llamas: List[Dict[str, Any]] = []
            while p.get("execute if entity @e[type=trader_llama,tag=!seen]"):
                p.raw("tag @e[type=trader_llama,tag=!seen,limit=1] add now")
                one = "@e[type=trader_llama,tag=now,limit=1]"
                info = {k: p._query(f"data get entity {one} {k}") for k in ("Pos", "DespawnDelay", "Variant", "Strength", "Age", "Tame", "Health")}
                info.update({a: p.get(f"attribute {one} minecraft:{a} base get") for a in ATTRS})
                leash = p.raw(f"data get entity {one} leash.UUID")
                info["leashed_to_trader"] = "data: " in leash and parse_snbt(leash.split(": ", 1)[1]) == holder
                llamas.append(info)
                p.raw(f"tag {one} add seen")
                p.raw(f"tag {one} remove now")
            got["llamas"] = llamas
            spawns.append(got)
            p.raw("kill @e[type=trader_llama]")
            p.raw("kill @e[type=wandering_trader]")
    finally:
        for cmd in ("gamerule doMobSpawning false", "gamerule doTraderSpawning false", "difficulty normal", "tick rate 1000"):
            lab.rcon.command(cmd)
    p.steps += [{"tick_until": here, "every": 1200}, {"read": "the trader and every trader_llama", "as": "spawns"},
                {"cmd": "kill @e[type=trader_llama]"}, {"cmd": "kill @e[type=wandering_trader]"}, {"repeat_all_steps": len(spawns)}]
    p.observed["spawns"] = spawns
    return p.done()


def bat_probes(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    bat = {"BatFlags": "data get entity @e[type=bat,limit=1] BatFlags", "Pos": "data get entity @e[type=bat,limit=1] Pos"}
    hang = ["setblock ~ ~4 ~ stone", "summon bat ~0.5 ~3.1 ~0.5 {BatFlags:1b,NoGravity:0b}"]
    if lab.helper:
        for d in (20, 5, 3):
            for i in range(5):
                p = Probe(lab, f"bat_hanging_player_{d}_{i}", 5, "the only player who is not a spectator stands d blocks away along x, feet at the height of the bat")
                p.setup("gamemode survival @a[tag=helper]", f"tp @a[tag=helper] ~{d}.5 ~3.1 ~0.5", *hang)
                p.each_tick(100, bat)
                p.cmd("gamemode creative @a[tag=helper]", "tp @a[tag=helper] ~0.5 ~30 ~-24.5")
                out.append(p.done())
    for i in range(5):
        p = Probe(lab, f"bat_hanging_block_removed_{i}", 5, "no player within 12 blocks; the block above goes after 5 ticks")
        p.setup(*hang)
        p.tick(5)
        p.read("BatFlags_before", bat["BatFlags"])
        p.cmd("setblock ~ ~4 ~ air")
        p.each_tick(40, bat)
        out.append(p.done())
    for i in range(10):
        p = Probe(lab, f"bat_flying_{i}", 5, "stone room, 9x5x9 inside; no player within 12 blocks")
        p.setup(*room(4, 5, 4, "stone"), "summon bat ~0.5 ~2 ~0.5 {NoGravity:0b}")
        p.each_tick(200, bat)
        out.append(p.done())
    things = {
        "pressure_plate": (["setblock ~ ~ ~ oak_pressure_plate"], {"powered": "execute if block ~ ~ ~ oak_pressure_plate[powered=true]"}),
        "tripwire": (["setblock ~-1 ~ ~ tripwire_hook[facing=east,attached=true]", "setblock ~1 ~ ~ tripwire_hook[facing=west,attached=true]",
                      "setblock ~-2 ~ ~ stone", "setblock ~2 ~ ~ stone", "setblock ~ ~ ~ tripwire[attached=true,east=true,west=true]"],
                     {"powered": "execute if block ~ ~ ~ tripwire[powered=true]", "hook_powered": "execute if block ~-1 ~ ~ tripwire_hook[powered=true]"}),
        "big_dripleaf": (["setblock ~ ~-1 ~ clay", "setblock ~ ~ ~ big_dripleaf"],
                         {f"tilt_{t}": f"execute if block ~ ~ ~ big_dripleaf[tilt={t}]" for t in ("none", "unstable", "partial", "full")}),
    }
    for name, (cmds, states) in things.items():
        top = 0.9375 if name == "big_dripleaf" else 0.1
        cases = {
            "bat_noai": f"summon bat ~0.5 ~{top} ~0.5 {{NoAI:1b,BatFlags:1b}}",
            "bat_flying": f"summon bat ~0.5 ~{top} ~0.5 {{NoGravity:0b}}",
            "pig_control": f"summon pig ~0.5 ~{top} ~0.5",
        }
        if name != "big_dripleaf":
            cases["bat_hanging"] = "summon bat ~0.5 ~0.1 ~0.5 {BatFlags:1b}"
        for case, summon in cases.items():
            p = Probe(lab, f"bat_on_{name}_{case}", 5, "one mob in a one block wide glass cell" if case != "bat_hanging" else "the bat hangs from a stone directly above the block that it touches")
            lid = "stone" if case == "bat_hanging" else "glass"
            # The cell is closed in z by glass and in x by glass or by the tripwire hooks.
            p.setup("fill ~-1 ~ ~-1 ~1 ~2 ~1 glass", "fill ~ ~ ~ ~ ~1 ~ air", *cmds)
            if case == "bat_hanging":
                p.setup(f"setblock ~ ~1 ~ {lid}")
            p.setup(summon)
            p.each_tick(40, {**states, "Pos": f"data get entity @e[type={summon.split()[1]},limit=1] Pos"})
            out.append(p.done())
    for case, summon in {
        "bat_noai": "summon bat ~0.5 ~10 ~0.5 {NoAI:1b,NoGravity:0b}", "pig_noai": "summon pig ~0.5 ~10 ~0.5 {NoAI:1b}", "pig_control": "summon pig ~0.5 ~10 ~0.5",
    }.items():
        p = Probe(lab, f"bat_fall_{case}", 5, "10 blocks above the floor")
        p.setup(summon)
        kind = summon.split()[1]
        p.each_tick(60, {"Pos": ent(kind, "Pos"), "Health": ent(kind, "Health"), "FallDistance": ent(kind, "FallDistance")})
        out.append(p.done())
    return out


def enchant_probes(
    lab: Lab, shelf_counts: Sequence[int] = (0, 1, 5, 9, 14, 15),
    items: Sequence[str] = ("diamond_sword", "iron_pickaxe", "bow", "golden_chestplate", "book", "leather_boots", "trident", "fishing_rod", "mace", "crossbow"),
) -> List[Dict[str, Any]]:
    """One table use per sample. Every sample also enchants, because that is what gives the player a new seed."""
    out = []
    ring = [(x, y, z) for y in (0, 1) for x in range(-2, 3) for z in range(-2, 3) if 2 in (abs(x), abs(z))][:15]
    me = "@a[tag=helper,limit=1]"
    for i, (shelves, item) in enumerate((s, it) for it in items for s in shelf_counts):
        p = Probe(lab, f"enchant_{i:02d}", 5, "offers = [cost, clue enchantment, clue level] of the three slots; clicked = the slot (1 to 3); "
                  "an offer with a cost but no clue sells nothing, and the seed then stays the same")
        p.setup("setblock ~ ~ ~ enchanting_table", *(f"setblock ~{x} ~{y} ~{z} bookshelf" for x, y, z in ring[:shelves]),
                "gamemode survival @a[tag=helper]", "clear @a[tag=helper]", "xp set @a[tag=helper] 100 levels",
                f"item replace entity @a[tag=helper] hotbar.0 with {item}", "item replace entity @a[tag=helper] hotbar.1 with lapis_lazuli 64",
                "tp @a[tag=helper] ~0.5 ~ ~1.5 180 20")
        p.observed.update(shelves=shelves, item=item)
        p.read("XpSeed", f"data get entity {me} XpSeed")
        want = 3 if i % 2 == 0 else 1 + i // 2 % 2
        r = p.help("enchant", item=item, slot=want)
        p.observed.update(offers=r["offers"], clicked=r["clicked"], seed_shown_to_client=r["seed"])
        got = "enchanted_book" if item == "book" else item
        p.read("result", f"data get entity {me} Inventory[{{id:\"minecraft:{got}\"}}].components")
        p.read("XpSeed_after", f"data get entity {me} XpSeed")
        p.read("XpLevel_after", f"data get entity {me} XpLevel")
        p.read("lapis_after", f"data get entity {me} Inventory[{{id:\"minecraft:lapis_lazuli\"}}].count")
        p.cmd("clear @a[tag=helper]", "gamemode creative @a[tag=helper]")
        out.append(p.done())
    return out


def bulb_probes(lab: Lab) -> List[Dict[str, Any]]:
    out = []
    for wax in ("", "waxed_"):
        for age in ("", "exposed_", "weathered_", "oxidized_"):
            bulb = f"{wax}{age}copper_bulb"
            for length in (10, 1):
                p = Probe(lab, f"bulb_{bulb}" + ("_one_tick" if length == 1 else ""), 5,
                          f"4 pulses of {length} ticks from a redstone block beside the bulb, 10 ticks apart; a comparator reads the bulb")
                p.setup(f"setblock ~ ~ ~ {bulb}", "setblock ~ ~ ~1 comparator[facing=north]")
                p.tick(5)
                reads = {"lit": f"execute if block ~ ~ ~ {bulb}[lit=true]", "powered": f"execute if block ~ ~ ~ {bulb}[powered=true]",
                         "comparator": "data get block ~ ~ ~1 OutputSignal"}
                for n in range(1, 5):
                    for when, block, ticks in (("on", "redstone_block", length), ("off", "air", 10)):
                        p.cmd(f"setblock ~1 ~ ~ {block}")
                        p.each_tick(ticks, {f"{k}_{n}_{when}": q for k, q in reads.items()})
                out.append(p.done())
    return out


def section_h(lab: Lab) -> List[Dict[str, Any]]:
    out = breeding_probes(lab)
    if lab.helper:
        out += feeding_probes(lab)
    out += llama_probes(lab) + bat_probes(lab)
    if lab.helper:
        out += enchant_probes(lab)
    out += bulb_probes(lab)
    out += [breed_probe(lab, f"foal_jump_{i:03d}", ("horse", "horse"), "horse") for i in range(120)]
    if lab.helper:
        out.append(natural_trader_probe(lab))
    return out


# ------------------------------------------------------------------------------------------------ i. pets and owner

PETS = ("wolf", "cat", "parrot")
PET = "@e[tag=p,limit=1]"
ME = "@a[tag=helper,limit=1]"
PET_READS = {"Pos": f"data get entity {PET} Pos", "OnGround": f"data get entity {PET} OnGround"}


class PetProbe(Probe):
    """A tamed pet whose owner is the helper in creative mode. Positions are rounded to 4 decimals to keep the file small;
    a missing Pos means that the parrot sits on the owner's shoulder."""

    def __init__(self, lab: Lab, name: str, note: Optional[str] = None):
        super().__init__(lab, name, 5, note)
        lab.rcon.command(f"gamemode spectator {HELPER}")  # shakes a parrot off the shoulder
        lab.rcon.command("kill @e[type=parrot]")
        step_exact(lab.rcon, 21)

    def pos(self, sel: str) -> Optional[List[float]]:
        p = super().pos(sel)
        return p and [round(c, 4) for c in p]

    def place(self, kind: str, pet: Tuple[float, float], owner: Tuple[float, float, float], data: str = "", ground: Sequence[str] = ()) -> None:
        """The pet stands on the floor at x, z; its first tick is the first tick of the steps."""
        body = f"Tags:[p],{OWNER},Age:0,OnGround:1b,PersistenceRequired:1b{',' + data if data else ''}"
        self.setup(*ground, "gamemode creative @a[tag=helper]", f"tp @a[tag=helper] ~{owner[0]:g} ~{owner[1]:g} ~{owner[2]:g}")
        if kind.endswith("_in_boat"):
            self.setup(f"summon oak_boat ~{pet[0]:g} ~ ~{pet[1]:g} {{Passengers:[{{id:\"minecraft:{kind[:-8]}\",{body}}}]}}")
        else:
            self.setup(f"summon {kind} ~{pet[0]:g} ~ ~{pet[1]:g} {{{body}}}")
        self.setup(f"data modify entity {PET} Owner set from entity {ME} UUID")
        self.read("owner_Pos", f"data get entity {ME} Pos")

    def teleport(self, limit: int = 200) -> None:
        """Wait for the pet to appear within 8 blocks of the owner, who is further away than it can walk in a tick."""
        tick = self.until("teleport_tick", f"execute at {ME} if entity @e[tag=p,distance=..8]", limit)
        self.read("Pos", f"data get entity {PET} Pos")
        if tick and self.observed["Pos"]:
            own = [int(c // 1) for c in self.observed["owner_Pos"]]
            self.observed["landing_offset"] = [int(c // 1) - o for c, o in zip(self.observed["Pos"], own)]


def section_i(lab: Lab) -> List[Dict[str, Any]]:
    out: List[Dict[str, Any]] = []
    for kind in PETS:
        for d in (4, 6, 9, 9.9, 10.1, 11, 11.9, 12.1, 15, 30):
            for i in range(5):
                p = PetProbe(lab, f"pet_follow_{kind}_{d:g}_{i}", "distance along x, centre to centre; the owner stands still")
                p.place(kind, (0.5 - d / 2, 0.5), (0.5 + d / 2, 0, 0.5))
                p.each_tick(200, PET_READS)
                out.append(p.done())
        for i in range(5):
            p = PetProbe(lab, f"pet_walk_{kind}_{i}", "the owner moves 0.2 blocks along x before every tick; owner_Pos is where it starts")
            p.place(kind, (-20.5, 0.5), (-18.5, 0, 0.5))
            p.each_tick(200, PET_READS, before=["execute as @a[tag=helper] at @s run tp @s ~0.2 ~ ~"])
            p.read("owner_Pos_end", f"data get entity {ME} Pos")
            out.append(p.done())
        for i in range(40):
            p = PetProbe(lab, f"pet_teleport_{kind}_{i:02d}", "landing_offset = block of the pet minus block of the owner after the teleport tick")
            p.place(kind, (-9.5, 0.5), (10.5, 0, 0.5))
            p.teleport()
            out.append(p.done())
        places = {
            "hole": (-2.0, ["fill ~10 ~-2 ~ ~10 ~-1 ~ air"]),
            "pillar": (6.0, ["fill ~10 ~ ~ ~10 ~5 ~ stone"]),
            "leaves": (0.0, ["fill ~5 ~ ~-5 ~15 ~ ~5 oak_leaves[persistent=true]", "setblock ~10 ~ ~ air"]),
            "water": (0.0, ["fill ~5 ~-1 ~-5 ~15 ~-1 ~5 water", "setblock ~10 ~-1 ~ stone"]),
        }
        for where, (y, ground) in places.items():
            for i in range(5):
                p = PetProbe(lab, f"pet_teleport_{kind}_{where}_{i}", {
                    "hole": "the owner stands in a 1x1 hole, 2 deep", "pillar": "the owner stands on a single 6 high pillar",
                    "leaves": "the owner stands in a gap in an 11x11 field of leaves, one block high",
                    "water": "the owner stands on one block in an 11x11 pool, one block deep"}[where])
                p.place(kind, (-9.5, 0.5), (10.5, y, 0.5), ground=ground)
                p.each_tick(150, PET_READS)
                if where == "hole":
                    p.cmd("fill ~10 ~-2 ~ ~10 ~-1 ~ smooth_stone")
                out.append(p.done())
        for i in range(2):
            p = PetProbe(lab, f"pet_sitting_{kind}_{i}")
            p.place(kind, (-9.5, 0.5), (10.5, 0, 0.5), "Sitting:1b")
            p.each_tick(100, {**PET_READS, "Sitting": f"data get entity {PET} Sitting"})
            out.append(p.done())
            for how, k, data in (("leashed", kind, f"leash:{{UUID:[I;1,2,9,{i}]}}"), ("in_boat", kind + "_in_boat", "")):
                p = PetProbe(lab, f"pet_{how}_{kind}_{i}", "leashed to a pig without AI, 2 blocks away" if how == "leashed" else None)
                if how == "leashed":
                    p.setup(f"summon pig ~-9.5 ~ ~2.5 {{NoAI:1b,UUID:[I;1,2,9,{i}]}}")
                p.place(k, (-9.5, 0.5), (10.5, 0, 0.5), data)
                p.each_tick(200, PET_READS)
                if how == "leashed":
                    p.read("leashed", f"execute if data entity {PET} leash")
                out.append(p.done())
        for i in range(2):
            p = PetProbe(lab, f"pet_owner_leaves_returns_{kind}_{i}", "the owner stands 3 blocks away, logs out for 100 ticks and comes back 15 blocks away")
            p.place(kind, (-7.5, 0.5), (-4.5, 0, 0.5))
            reads = {**PET_READS, "Sitting": f"data get entity {PET} Sitting"}
            p.each_tick(20, {f"{k}_before": q for k, q in reads.items()})
            assert lab.helper is not None
            port = lab.helper.port
            lab.helper.close()
            p.steps.append({"helper": "logs out"})
            p.each_tick(100, {f"{k}_away": q for k, q in reads.items()})
            lab.helper = Helper(port, lab.helper.game_version)
            p.steps.append({"helper": "logs in"})
            lab.rcon.command(f"tag {HELPER} add helper")
            p.cmd("gamemode creative @a[tag=helper]", "tp @a[tag=helper] ~7.5 ~ ~0.5")
            p.each_tick(200, {f"{k}_back": q for k, q in reads.items()})
            out.append(p.done())
    lab.rcon.command(f"gamemode spectator {HELPER}")
    lab.rcon.command(f"gamemode creative {HELPER}")
    return out


# --------------------------------------------------------------------------------------------------- output, main

# ------------------------------------------------------------------------------------------ k. sensors tick by tick

AWAY = "~6.5 ~ ~6.5"
STILL = "NoAI:1b,NoGravity:1b,Silent:1b,PersistenceRequired:1b"


def on(block: str) -> str:
    return f"execute if block {block}"


# name: (what to build, where the visitor stands, its type, what is read after every tick, ticks between two looks of the block)
TOUCHED: Dict[str, Tuple[List[str], str, str, Dict[str, str], int]] = {
    "stone_plate": (["setblock ~ ~ ~ stone_pressure_plate"], "~0.5 ~ ~0.5", "pig", {"powered": on("~ ~ ~ stone_pressure_plate[powered=true]")}, 20),
    "stone_plate_armor_stand": (["setblock ~ ~ ~ stone_pressure_plate"], "~0.5 ~ ~0.5", "armor_stand",
                                {"powered": on("~ ~ ~ stone_pressure_plate[powered=true]")}, 20),
    "oak_plate": (["setblock ~ ~ ~ oak_pressure_plate"], "~0.5 ~ ~0.5", "pig", {"powered": on("~ ~ ~ oak_pressure_plate[powered=true]")}, 20),
    "light_plate": (["setblock ~ ~ ~ light_weighted_pressure_plate"], "~0.5 ~ ~0.5", "pig", {"power": "power of ~ ~ ~ light_weighted_pressure_plate"}, 10),
    "heavy_plate": (["setblock ~ ~ ~ heavy_weighted_pressure_plate"], "~0.5 ~ ~0.5", "pig", {"power": "power of ~ ~ ~ heavy_weighted_pressure_plate"}, 10),
    "tripwire": (
        ["setblock ~-2 ~ ~ stone", "setblock ~2 ~ ~ stone", "setblock ~-1 ~ ~ tripwire_hook[facing=east]", "setblock ~1 ~ ~ tripwire_hook[facing=west]",
         "setblock ~ ~ ~ tripwire"], "~0.5 ~ ~0.5", "pig",
        {"wire": on("~ ~ ~ tripwire[powered=true,attached=true]"), "hook_west": on("~-1 ~ ~ tripwire_hook[powered=true]"),
         "hook_east": on("~1 ~ ~ tripwire_hook[powered=true]")}, 10),
    "detector_rail": (["setblock ~ ~ ~ detector_rail[shape=east_west]"], "~0.5 ~0.0625 ~0.5", "minecart",
                      {"powered": on("~ ~ ~ detector_rail[powered=true]")}, 20),
}


def visitor(kind: str, tag: str = "v") -> str:
    return f"summon {kind} {AWAY} {{{STILL + ',' if kind == 'pig' else ''}Tags:[{tag}]}}"


def move(to: str, tag: str = "v") -> str:
    return f"tp @e[tag={tag},limit=1] {to}"


def three_times(make: Callable[[], Dict[str, Any]]) -> Dict[str, Any]:
    """The first of three runs; `other_runs` keeps what the other two saw, where that is not the same."""
    first, *rest = [make() for _ in range(3)]
    first.update(runs=3, same=all(r["observed"] == first["observed"] for r in rest))
    if not first["same"]:
        first["other_runs"] = [{k: v for k, v in r["observed"].items() if v != first["observed"][k]} for r in rest]
    print(f"  {first['name']}: {'same' if first['same'] else 'DIFFERENT'}", flush=True)
    return first


def touch_probe(lab: Lab, kind: str, name: str, visits: Sequence[Tuple[int, bool]], total: int = 70) -> Dict[str, Any]:
    """`visits` are (after this many ticks, on the block or away from it)."""
    build, spot, who, reads, _ = TOUCHED[kind]
    p = Probe(lab, f"timing_{name}")
    p.setup(*build, visitor(who))
    p.tick(25)
    for (start, there), end in zip(visits, [*(v[0] for v in visits[1:]), total]):
        p.cmd(move(spot if there else AWAY))
        p.track(end - start, reads)
    return p.done()


def weighted_probe(lab: Lab, plate: str, count: int) -> Dict[str, Any]:
    p = Probe(lab, f"timing_weighted_{plate}_{count}_to_{count + 1}", note=f"{count} on the plate at tick 0, one more after 3 ticks, one away after 13")
    p.setup(f"setblock ~ ~ ~ {plate}_weighted_pressure_plate", *(visitor("pig", f"v{i}") for i in range(count + 1)))
    p.tick(25)
    reads = {"power": f"power of ~ ~ ~ {plate}_weighted_pressure_plate"}
    p.cmd(*(move("~0.5 ~ ~0.5", f"v{i}") for i in range(count)))
    p.track(3, reads)
    p.cmd(move("~0.5 ~ ~0.5", f"v{count}"))
    p.track(10, reads)
    p.cmd(move(AWAY, "v0"))
    p.track(37, reads)
    return p.done()


def comparator_probe(lab: Lab, name: str, script: Sequence[Tuple[int, Sequence[str]]], total: int = 70) -> Dict[str, Any]:
    """A chest minecart with signal 7 comes onto a detector rail; `script` are (after this many ticks, commands)."""
    p = Probe(lab, f"timing_comparator_{name}", note="12 of 27 slots full is signal 7, 14 is 8, 27 is 15")
    p.setup("setblock ~ ~ ~ detector_rail[shape=east_west]", "setblock ~ ~ ~1 comparator[facing=north]", "setblock ~ ~ ~2 redstone_wire",
            visitor("chest_minecart"), *(f"item replace entity @e[tag=v,limit=1] container.{i} with stone 64" for i in range(12)))
    p.tick(25)
    reads = {"rail": on("~ ~ ~ detector_rail[powered=true]"), "comparator": "data get block ~ ~ ~1 OutputSignal", "dust": "power of ~ ~ ~2 redstone_wire"}
    script = [(0, [move("~0.5 ~0.0625 ~0.5")]), *script]
    for (start, cmds), end in zip(script, [*(s[0] for s in script[1:]), total]):
        p.cmd(*cmds)
        p.track(end - start, reads)
    return p.done()


def approach_probe(lab: Lab, kind: str, side: str, step: int, first: int, last: int) -> Dict[str, Any]:
    """Move the front edge of a visitor 1/`step` further into the cell of the block every 2 ticks, until the block switches on."""
    block = {"minecart": "detector_rail"}.get(kind, "stone_pressure_plate")
    half = {"minecart": 0.49, "pig": 0.45, "armor_stand": 0.25}[kind]
    p = Probe(lab, f"timing_reach_{block}_{kind}_from_{side}_by_{step}", note=f"`overlap` is how far the edge of the visitor is inside the cell, in 1/{step} block; two ticks each")
    p.setup(*([f"setblock ~{x} ~ ~ rail[shape=east_west]" for x in (-3, -2, -1, 1, 2, 3)] if kind == "minecart" else []),
            f"setblock ~ ~ ~ {block}{'[shape=east_west]' if kind == 'minecart' else ''}", visitor(kind))
    p.tick(25)
    reads = {"powered": on(f"~ ~ ~ {block}[powered=true]"), "pos": "data get entity @e[tag=v,limit=1] Pos"}
    p.observed["overlap"] = []
    for k in range(first, last + 1):
        x = k / step - half if side == "west" else 1 + half - k / step
        p.cmd(move(f"~{x:.10f} ~{0.0625 if kind == 'minecart' else 0} ~0.5"))
        p.track(2, reads)
        p.observed["overlap"].append(k)
        if any(p.observed["powered"]):
            break
    return p.done()


class TickProbe(CircuitProbe):
    """A random circuit whose cells, cart, sculk sensors and dropped items are written down after every single tick."""

    def __init__(self, lab: Lab, name: str, circuit: Dict[str, Any], items: bool, note: str):
        super().__init__(lab, name, circuit, note)
        self.start = game_time(lab.rcon)
        self.sensors = [b["pos"] for b in circuit["blocks"] if "sculk_sensor" in b["type"]]
        self.items = items
        self.known: List[str] = []

    def local(self, v: Any, key: str = "") -> Any:
        """Positions in cells of the circuit, times in ticks since the circuit was built, and no entity ids."""
        if key in ("source", "projectile_owner"):
            return True
        if key == "tick":
            return v - self.start if v >= 0 else None  # no vibration waits to be picked
        if isinstance(v, dict):
            return {k: self.local(x, k) for k, x in v.items()}
        if key == "pos":
            return [round(c - o, 6) for c, o in zip(v, self.off)]
        return round(v, 6) if isinstance(v, float) else v

    def ask(self, query: str) -> Any:
        """Like `get`, with the numbers as they are."""
        out = self.raw(query)
        return parse_snbt(out.split(": ", 1)[1]) if "has the following" in out else None

    def look(self) -> Dict[str, Any]:
        row: Dict[str, Any] = {}
        if self.circuit.get("entities"):
            cart = "data get entity @e[tag=lp,limit=1]"
            pos = self.ask(f"{cart} Pos")
            row["cart"] = pos and [self.local(pos, "pos"), self.local(dict(m=self.ask(f"{cart} Motion")))["m"]]
        for s in self.sensors:
            data = self.ask(f"data get block {self.cell(s)}") or {}
            row["sensor " + ",".join(map(str, s))] = {k: self.local(data[k], k) for k in ("last_vibration_frequency", "listener") if k in data}
        if self.items:
            while self.raw("tag @e[type=item,tag=!known,limit=1,sort=nearest] add new").startswith("Added"):
                self.raw(f"tag @e[tag=new] add item{len(self.known)}")
                self.known.append(self.ask("data get entity @e[tag=new,limit=1] Item.id").removeprefix("minecraft:"))
                self.raw("tag @e[tag=new] add known")
                self.raw("tag @e[tag=new] remove new")
            row["items"] = {}
            for i, item in enumerate(self.known):
                pos = self.ask(f"data get entity @e[tag=item{i},limit=1] Pos")
                if pos:
                    row["items"][f"{i} {item}"] = self.local(pos, "pos")
        return row

    def begin(self) -> None:
        self.read_cells("cells_at_start")
        self.observed["changes"] = []
        for k, v in self.look().items():
            self.observed[k] = [v]

    def each_tick_cells(self, n: int) -> None:
        for _ in self.ticks(n):
            old = self.snaps[-1]
            new = self.snapshot(tries=8)
            self.observed["changes"].append(
                {",".join(map(str, c)): PALETTE.setdefault(block_state(*s), len(PALETTE)) for c, s in new.items() if block_state(*s) != block_state(*old[c])})
            for k, v in self.look().items():
                self.observed[k].append(v)
        also = [k for k in self.observed if k not in ("cells_at_start", "changes")]
        self.steps.append({"each_tick_cells": n, "as": "changes", "also": also})


def replay_probe(lab: Lab, source: str, drops: bool = True) -> Dict[str, Any]:
    _, mode, seed = source.split("_")
    circuit, settle, steps = fuzz_case(mode, int(seed))
    items = mode in ("waterlogged", "sculk")  # water and pistons break things there, and a sculk sensor hears the item
    note = ("Positions are in cells of the circuit. The lists of `also` begin with the state before the first tick, so entry n is after n ticks; `changes` begins with tick 1. "
            "`cart` is [position, motion]; `items` are the dropped items that exist, by number and name; `tick` in a listener counts from the building of the circuit, "
            "and an `event` there is a vibration that the sensor has chosen or that is on its way.")
    if not drops:
        note += " Recorded with the game rule doTileDrops false: nothing that water or a piston breaks becomes an item."
    lab.rcon.command(f"gamerule doTileDrops {str(drops).lower()}")
    try:
        p = TickProbe(lab, f"timing_{source}{'' if drops else '_without_drops'}", circuit, items, note)
        p.begin()
        p.each_tick_cells(settle)
        for inp, dt in steps:
            p.inputs(inp)
            p.each_tick_cells(dt)
        p.each_tick_cells(3)
        out = p.done()
    finally:
        lab.rcon.command("gamerule doTileDrops true")
    del out["engine"]
    return out


def section_k(lab: Lab) -> List[Dict[str, Any]]:
    todo: List[Callable[[], Dict[str, Any]]] = []
    add = lambda f, *a, **k: todo.append(functools.partial(f, lab, *a, **k))
    for kind, (*_, period) in TOUCHED.items():
        for n in (1, 5, 15, 19, 20, 21, 25, 39, 40, 41):
            add(touch_probe, kind, f"hold_{kind}_{n}", [(0, True), (n, False)])
        add(touch_probe, kind, f"return_{kind}_just_before_it_looks", [(0, True), (5, False), (period, True), (period + 5, False)])
        add(touch_probe, kind, f"return_{kind}_just_after_it_went_off", [(0, True), (5, False), (period + 1, True), (period + 6, False)])
    for plate, count in (("light", 1), ("heavy", 1), ("heavy", 10)):
        add(weighted_probe, plate, count)
    fill = lambda a, b, what: [f"item replace entity @e[tag=v,limit=1] container.{i} with {what}" for i in range(a, b)]
    for n in (5, 25):
        add(comparator_probe, f"cart_leaves_after_{n}", [(n, [move(AWAY)])])
    add(comparator_probe, "items_added_while_it_stays", [(8, fill(12, 14, "stone 64")), (30, fill(14, 27, "stone 64")), (45, fill(0, 27, "air"))], 90)
    for side in ("west", "east"):
        for who in ("armor_stand", "pig"):
            add(approach_probe, who, side, 64, -2, 20)
        add(approach_probe, "minecart", side, 64, -2, 40)
        add(approach_probe, "armor_stand", side, 1024, 56, 80)
        add(approach_probe, "minecart", side, 1024, 190, 220)
    for source in ("rare_rails_1011", "fuzz_rails_5008", "rare_sculk_1047", "rare_waterlogged_1014", "rare_waterlogged_1016"):
        add(replay_probe, source)
    for source in ("rare_sculk_1047", "rare_waterlogged_1014", "rare_waterlogged_1016"):
        add(replay_probe, source, drops=False)
    return [three_times(make) for make in todo]


SECTIONS: Dict[str, Tuple[str, Callable[[Lab], List[Dict[str, Any]]]]] = {
    "a": ("redstone_circuits", section_a),
    "b": ("templates", section_b),
    "c": ("horse_breeding", section_c),
    "d": ("wandering_trader", section_d),
    "e": ("trader_llama", section_e),
    "f": ("wave21_mechanics", section_f),
    "g": ("older_mechanics", section_g),
    "h": ("wave23_mechanics", section_h),
    "i": ("pets", section_i),
    "j": ("rare_cases", section_j),
    "k": ("sensor_timing", section_k),
}


def pack_circuit(circuit: Dict[str, Any], kinds: Dict[str, int]) -> Dict[str, Any]:
    """Blocks as [kind, x, y, z]; the same few kinds of block make up every circuit."""
    def pack(b: Dict[str, Any]) -> List[int]:
        kind = json.dumps({k: v for k, v in b.items() if k != "pos"}, separators=(",", ":"))
        return [kinds.setdefault(kind, len(kinds)), *b["pos"]]
    return dict(circuit, blocks=[pack(b) for b in circuit["blocks"]])


def load_golden(path: Path) -> Dict[str, Any]:
    """Read a recording, with every circuit back in the form the engine takes."""
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    for probe in data["probes"]:
        for cmd in probe["setup"]:
            if isinstance(cmd, dict) and "deploy_circuit" in cmd:
                circuit = cmd["deploy_circuit"]
                circuit["blocks"] = [{**data["block_kinds"][k], "pos": pos} for k, *pos in circuit["blocks"]]
    return data


def write_section(name: str, probes: List[Dict[str, Any]], player: str, summary: Dict[str, Any], game_version: str = GAME_VERSION) -> Path:
    """One probe per line, so that files stay small and diffs stay readable."""
    head_fields: Dict[str, Any] = {"game_version": game_version, "mode": "headed", **summary}
    if any("read_cells" in step for p in probes for step in p["steps"]):
        head_fields["palette"] = list(PALETTE)
    kinds: Dict[str, int] = {}
    probes = [dict(p, setup=[{"deploy_circuit": pack_circuit(c["deploy_circuit"], kinds)} if isinstance(c, dict) and "deploy_circuit" in c else c
                             for c in p["setup"]]) for p in probes]
    if kinds:
        head_fields["block_kinds"] = [json.loads(k) for k in kinds]
    head = json.dumps(head_fields, separators=(",", ":"))
    lines = [json.dumps(p, separators=(",", ":")) for p in probes]
    text = head[:-1] + ',"probes":[\n' + ",\n".join(lines) + "\n]}\n"
    json.loads(text)
    if player.lower() in text.lower() or str(Path.home()) in text:
        raise RuntimeError("refusing to save: the output contains the player name or a local path")
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    path = OUT_DIR / f"{name.format(version=game_version)}.json"
    path.write_text(text, encoding="utf-8")
    return path


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    ap.add_argument("--sections", nargs="+", choices=sorted(SECTIONS), default=sorted(SECTIONS))
    ap.add_argument("--player", help="name of the headed client's player (default: whoever is online)")
    ap.add_argument("--wait", type=float, default=180.0, help="seconds to wait for the headed client")
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, default=25565)
    ap.add_argument("--rcon-port", type=int, default=25575)
    ap.add_argument("--game-version", default=GAME_VERSION, help="the version that the server and the client run")
    ap.add_argument("--rcon-password-file", type=Path, help="default: the SDK's default password")
    ap.add_argument("--no-helper", action="store_true", help="skip the probes that need the Mineflayer helper player")
    args = ap.parse_args()

    auth = {"password": args.rcon_password_file.read_text().strip()} if args.rcon_password_file else {}
    rcon = LongRcon(host=args.host, port=args.rcon_port, **auth)
    rcon.game_version = args.game_version
    rcon.connect()
    helper: Optional[Helper] = None
    lab: Optional[Lab] = None
    try:
        player = wait_for_headed_client(rcon, args.player, timeout_s=args.wait, mc_host=args.host, mc_port=args.port)
        configure_headed_studio(rcon)
        rcon.command("gamerule randomTickSpeed 3")
        rcon.command("tick rate 1000")
        rcon.command("tick freeze")
        if not args.no_helper:
            helper = Helper(args.port, args.game_version)
            rcon.command(f"tag {HELPER} add helper")
            rcon.command(f"gamemode creative {HELPER}")
        lab = Lab(rcon, player, RedstoneEngine().start(), helper)
        lab.check_headed()
        print("headed client confirmed", flush=True)
        for key in args.sections:
            name, run = SECTIONS[key]
            t = time.time()
            lab.summary = {}
            probes = run(lab)
            lab.check_headed()
            path = write_section(name, probes, player, lab.summary, args.game_version)
            print(f"section {key}: {len(probes)} probes, {path.stat().st_size} bytes, {time.time() - t:.0f} s", flush=True)
    finally:
        if helper:
            ((lab and lab.helper) or helper).close()  # a probe may have replaced it
        rcon.command("tick rate 20")
        rcon.command("tick unfreeze")
        rcon.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
