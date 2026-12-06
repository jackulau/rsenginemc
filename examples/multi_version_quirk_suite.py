"""Multi-Version & Multi-Edition Live Differential Quirk Suite:
Rust RedstoneForge vs. 7 REAL Official Mojang Servers!

Live-verifies Rust RedstoneForge (`version=...`) directly against:
  1. `java_1_5`      -> Mojang server-1.7.10.jar (JRE 8)
  2. `java_1_8`      -> Mojang server-1.8.9.jar  (JRE 8)
  3. `java_1_11`     -> Mojang server-1.12.2.jar (JRE 8)
  4. `java_1_16`     -> Mojang server-1.16.5.jar (JRE 8) & server-1.20.4.jar (Java 25)
  5. `java_1_21`     -> Mojang server-1.21.4.jar (Java 25)
  6. `java_1_21_exp` -> Mojang server-1.21.4.jar + `redstone_experiments` (Java 25)
  7. `bedrock_1_21`  -> Mojang Windows Bedrock Dedicated Server (`bedrock_server.exe`)
"""

from __future__ import annotations
import argparse
import gzip
import json
import queue
import shutil
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "python"))

from rsforge import CircuitBuilder, RedstoneEngine
from rsforge.mc_server import (
    HeadedVerificationRequiredError,
    RconClient,
    wait_for_headed_client,
)

VERSIONS_DIR = ROOT / "minecraft_bridge" / "versions"
JRE8 = str(next(VERSIONS_DIR.glob("jre8/*/bin/java.exe"), "java"))
JAVA25 = shutil.which("java") or "java"
JAR_1_21_4 = next((ROOT / "minecraft_bridge").rglob("server-1.21.4.jar"), ROOT / "minecraft_bridge" / "server" / "server-1.21.4.jar").resolve()
BDS_DIR = (VERSIONS_DIR / "bds").resolve()


def read_spawn_xz(level_dat: Path) -> Tuple[int, int]:
    raw = gzip.decompress(level_dat.read_bytes())

    def find_int(name: bytes) -> int:
        pat = b"\x03" + struct.pack(">H", len(name)) + name
        idx = raw.find(pat)
        assert idx >= 0, f"missing {name!r} in {level_dat}"
        return struct.unpack(">i", raw[idx + len(pat) : idx + len(pat) + 4])[0]

    return find_int(b"SpawnX"), find_int(b"SpawnZ")


# ============================================================================
# Shared Rust Circuit Builders for Differential Cross-Version Probes!
# ============================================================================

def rs_eval(eng: RedstoneEngine, version: str, c: Dict[str, Any], ticks: int = 12, inputs: Dict[str, int] | None = None, schedule=None) -> Dict[str, Any]:
    c2 = dict(c, version=version)
    return eng.simulate(c2, ticks=ticks, inputs=inputs or {}, schedule=schedule or [])


def build_cond_circuit(blk_spec: Dict[str, Any]) -> Dict[str, Any]:
    b = CircuitBuilder("cond")
    for x in range(4):
        b.solid(x, 0, 0)
    b.redstone_block(0, 1, 0)
    b.repeater(1, 1, 0, facing="east", delay=1)
    b.set(2, 1, 0, blk_spec)
    b.dust(3, 1, 0)
    b.output_port("OUT", 3, 1, 0, kind="analog")
    return b.build()


def build_diode_up_circuit(blk_spec: Dict[str, Any]) -> Dict[str, Any]:
    b = CircuitBuilder("diode_up")
    for x in range(3):
        b.solid(x, 0, 0)
    b.redstone_block(0, 1, 0)
    b.dust(1, 1, 0)
    b.set(2, 1, 0, blk_spec)
    b.dust(2, 2, 0)
    b.output_port("OUT", 2, 2, 0, kind="analog")
    return b.build()


def build_diode_down_circuit(blk_spec: Dict[str, Any]) -> Dict[str, Any]:
    b = CircuitBuilder("diode_down")
    for x in range(3):
        for z in range(2):
            b.solid(x, 0, z)
    b.set(2, 1, 0, blk_spec)
    b.solid(2, 1, 1)
    b.dust(2, 2, 0)
    b.dust(1, 1, 0)
    b.redstone_block(2, 2, 1)
    b.output_port("OUT", 1, 1, 0, kind="analog")
    return b.build()


def build_wire_cut_circuit(blk_spec: Dict[str, Any]) -> Dict[str, Any]:
    b = CircuitBuilder("wire_cut")
    for x in range(3):
        b.solid(x, 0, 0)
    b.redstone_block(0, 1, 0)
    b.dust(1, 1, 0)
    b.set(1, 2, 0, blk_spec)
    b.solid(2, 1, 0)
    b.dust(2, 2, 0)
    b.output_port("OUT", 2, 2, 0, kind="analog")
    return b.build()


def build_climb_bend_circuit(blk_spec: Dict[str, Any]) -> Dict[str, Any]:
    b = CircuitBuilder("climb_bend")
    for x in range(4):
        for z in range(3):
            b.solid(x, 0, z)
    b.redstone_block(1, 1, 0)
    b.dust(1, 1, 1)
    b.set(2, 1, 1, blk_spec)
    b.dust(2, 2, 1)
    b.lamp(1, 1, 2)
    b.output_port("SOUTH_LIT", 1, 1, 2, kind="digital")
    return b.build()


def build_comp_side_circuit(side_blk: Dict[str, Any]) -> Dict[str, Any]:
    b = CircuitBuilder("comp_side")
    for x in range(4):
        for z in range(2):
            b.solid(x, 0, z)
    b.redstone_block(0, 1, 0)
    b.dust(1, 1, 0)
    b.comparator(2, 1, 0, facing="east", mode="subtract")
    b.dust(3, 1, 0)
    b.set(2, 1, 1, side_blk)
    b.output_port("OUT", 3, 1, 0, kind="analog")
    return b.build()


def build_comp_through_solid_circuit(container_blk: Dict[str, Any], strong15: bool) -> Dict[str, Any]:
    b = CircuitBuilder("comp_through_solid")
    for x in range(4):
        for z in range(4):
            b.solid(x, 0, z)
    b.set(0, 1, 0, container_blk)
    b.solid(1, 1, 0)
    b.comparator(2, 1, 0, facing="east", mode="compare")
    b.dust(3, 1, 0)
    if strong15:
        b.repeater(1, 1, 1, facing="north", delay=1)
        b.redstone_block(1, 1, 2)
    else:
        b.dust(1, 1, 1)
        b.dust(1, 1, 2)
        b.redstone_block(1, 1, 3)  # weak 14 into solid(1,1,0)
    b.output_port("OUT", 3, 1, 0, kind="analog")
    return b.build()


def build_push_circuit(target_blk: Dict[str, Any]) -> Dict[str, Any]:
    b = CircuitBuilder("push")
    for x in range(5):
        b.solid(x, 0, 0)
    b.redstone_block(0, 1, 0)
    b.piston(1, 1, 0, facing="east")
    b.set(2, 1, 0, target_blk)
    b.output_port("AT2", 2, 1, 0, kind="block_state")
    b.output_port("AT3", 3, 1, 0, kind="block_state")
    b.output_port("EXT", 1, 1, 0, kind="digital")
    return b.build()


def build_push_breaks_dust_circuit() -> Dict[str, Any]:
    b = CircuitBuilder("push_breaks_dust")
    for x in range(5):
        b.solid(x, 0, 0)
    b.redstone_block(0, 1, 0)
    b.piston(1, 1, 0, facing="east")
    b.solid(2, 1, 0)
    b.dust(2, 2, 0)
    b.output_port("DUST", 2, 2, 0, kind="block_state")
    return b.build()


def build_torch_on_rb_circuit() -> Dict[str, Any]:
    b = CircuitBuilder("torch_on_rb")
    b.solid(1, 0, 0)
    b.redstone_block(1, 1, 0)
    b.torch(1, 2, 0, attached="down", lit=True)
    b.output_port("LIT", 1, 2, 0, kind="digital")
    return b.build()


def build_soft_inversion_circuit() -> Dict[str, Any]:
    b = CircuitBuilder("soft_inversion")
    for x in range(3):
        b.solid(x, 0, 0)
    b.redstone_block(0, 1, 0)
    b.piston(1, 1, 0, facing="south")
    b.torch(1, 2, 0, attached="down", lit=True)
    b.output_port("LIT", 1, 2, 0, kind="digital")
    return b.build()


def build_dust_redir_piston_circuit() -> Dict[str, Any]:
    b = CircuitBuilder("dust_redir_piston")
    for x in range(3):
        for z in range(4):
            b.solid(x, 0, z)
    b.redstone_block(0, 1, 0)
    b.dust(1, 1, 0)
    b.dust(2, 1, 0)
    b.piston(1, 1, 1, facing="south")
    b.solid(1, 1, 2)
    b.output_port("MOVED", 1, 1, 3, kind="block_state")
    return b.build()


def build_qc_diagonal_circuit() -> Dict[str, Any]:
    b = CircuitBuilder("qc_diag")
    for x in range(-1, 4):
        b.solid(x, 0, 0)
    b.piston(1, 1, 0, facing="east")
    b.solid(2, 1, 0)
    b.redstone_block(2, 2, 0)  # diagonal above piston (QC range ONLY!)
    # Lamp at (0,1,0) powered weakly by lever(-1,1,0) sends an UNPOWERED neighbor update to piston(1,1,0)!
    b.lever(-1, 1, 0, attached="down", powered=False)
    b.lamp(0, 1, 0, lit=False)
    b.input_port("UPD", -1, 1, 0, kind="digital")
    b.output_port("MOVED", 3, 1, 0, kind="block_state")
    return b.build()


def build_sticky_2gt_spit_circuit() -> Dict[str, Any]:
    b = CircuitBuilder("sticky_2gt")
    for x in range(5):
        b.solid(x, 0, 0)
    b.lever(0, 1, 0, attached="down", powered=False)
    b.sticky_piston(1, 1, 0, facing="east")
    b.solid(2, 1, 0)
    b.input_port("P", 0, 1, 0, kind="digital")
    b.output_port("AT2", 2, 1, 0, kind="block_state")
    b.output_port("AT3", 3, 1, 0, kind="block_state")
    return b.build()


def classify_rs_push(r: Dict[str, Any]) -> str:
    ext = r["outputs"]["EXT"]
    at3 = r["outputs"]["AT3"]
    if ext == 0:
        return "blocked"
    return "moved" if at3 == 1 else "broke"


# ============================================================================
# Server Runners (Legacy Java, Modern Java, Bedrock Dedicated Server)
# ============================================================================

class AutoReconnectRcon:
    """Resilient RCON wrapper that transparently reconnects if legacy 1.7-1.12 resets idle/burst sockets."""
    def __init__(self, host: str, port: int, password: str, timeout: float = 15.0):
        self.host, self.port, self.password, self.timeout = host, port, password, timeout
        self._rcon = RconClient(host, port, password, timeout=timeout)
        self._rcon.connect()

    def command(self, cmd: str) -> str:
        for attempt in range(3):
            try:
                return self._rcon.command(cmd)
            except (ConnectionResetError, ConnectionAbortedError, BrokenPipeError, TimeoutError, OSError):
                if attempt == 2:
                    raise
                try:
                    self._rcon.close()
                except Exception:
                    pass
                time.sleep(0.25)
                self._rcon = RconClient(self.host, self.port, self.password, timeout=self.timeout)
                self._rcon.connect()
        return ""

    def close(self) -> None:
        try:
            self._rcon.close()
        except Exception:
            pass


class JavaServerRunner:
    def __init__(self, vid: str, jar: Path, java_bin: str, extra_props: List[str] | None = None, port_offset: int = 0):
        self.vid = vid
        self.jar = jar
        self.java = java_bin
        self.extra_props = extra_props or []
        self.mc_port = 25575 + port_offset
        self.rcon_port = 25585 + port_offset
        self.run_dir = VERSIONS_DIR / f"verify_{vid.replace('.', '_').replace('-', '_')}"
        self.proc = None

    def start(self) -> RconClient:
        if self.run_dir.exists():
            shutil.rmtree(self.run_dir, ignore_errors=True)
        self.run_dir.mkdir(parents=True, exist_ok=True)
        (self.run_dir / "eula.txt").write_text("eula=true\n", encoding="utf-8")
        is_modern = self.vid.startswith(("1.16", "1.20", "1.21"))
        props = [
            f"server-port={self.mc_port}",
            "online-mode=false",
            "level-type=minecraft\\:flat" if self.vid.startswith(("1.20", "1.21")) else ("level-type=flat" if is_modern else "level-type=FLAT"),
            "gamemode=creative" if is_modern else "gamemode=1",
            "difficulty=peaceful" if is_modern else "difficulty=0",
            "spawn-protection=0",
            "generate-structures=false",
            "allow-nether=false",
            "spawn-animals=false",
            "spawn-monsters=false",
            "spawn-npcs=false",
            "enable-rcon=true",
            f"rcon.port={self.rcon_port}",
            "rcon.password=rsforge",
            "max-players=4",
            "view-distance=4",
        ] + self.extra_props
        (self.run_dir / "server.properties").write_text("\n".join(props) + "\n", encoding="utf-8")
        flag = "--nogui" if self.vid.startswith("1.21") else "nogui"
        self.proc = subprocess.Popen(
            [self.java, "-Xmx1G", "-Xms256M", "-jar", str(self.jar), flag],
            cwd=str(self.run_dir),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
        )
        ready = threading.Event()
        logs: List[str] = []

        def _rd() -> None:
            assert self.proc and self.proc.stdout
            for ln in self.proc.stdout:
                logs.append(ln.rstrip("\r\n"))
                if any("RCON running on" in x for x in logs) and any("Done (" in x for x in logs):
                    ready.set()

        threading.Thread(target=_rd, daemon=True).start()
        if not ready.wait(timeout=120):
            self.stop()
            raise RuntimeError(f"{self.vid} failed to boot:\n" + "\n".join(logs[-25:]))
        time.sleep(0.8)
        return AutoReconnectRcon("127.0.0.1", self.rcon_port, "rsforge", timeout=15.0)

    def console(self, cmd: str) -> None:
        if self.proc and self.proc.stdin:
            self.proc.stdin.write(cmd + "\n")
            self.proc.stdin.flush()

    def stop(self) -> None:
        if self.proc:
            try:
                if self.proc.stdin:
                    self.proc.stdin.write("stop\n")
                    self.proc.stdin.flush()
                self.proc.wait(timeout=8)
            except Exception:
                self.proc.kill()
            self.proc = None


def verify_legacy_java(
    eng: RedstoneEngine,
    vid: str,
    rs_ver: str,
    port_offset: int = 0,
    player: Optional[str] = None,
    wait_timeout: float = 180.0,
    launch_client: bool = False,
) -> Tuple[int, int, List[Dict[str, Any]]]:
    srv = JavaServerRunner(vid, VERSIONS_DIR / f"server-{vid}.jar", JRE8, port_offset=port_offset)
    rcon = srv.start()
    passed = total = 0
    mismatches: List[Dict[str, Any]] = []
    try:
        rcon.command("save-all")
        time.sleep(0.35)
        OX, OZ = read_spawn_xz(srv.run_dir / "world" / "level.dat")
        OY = 5
        joined = wait_for_headed_client(
            rcon,
            player=player,
            timeout_s=wait_timeout,
            mc_port=srv.mc_port,
            launch_client=launch_client,
        )
        srv.console(f"gamemode 1 {joined}")
        srv.console(f"tp {joined} {OX - 2} {OY + 3} {OZ + 5}")

        def sb(dx, dy, dz, blk, data=0):
            # Queue mutations on server console (main Server thread) to avoid legacy 1.12.2 RCON TickNextTick race!
            srv.console(f"setblock {OX+dx} {OY+dy} {OZ+dz} {blk} {data} replace")

        def tfb(dx, dy, dz, blk, data=-1):
            out = rcon.command(f"testforblock {OX+dx} {OY+dy} {OZ+dz} {blk}" + (f" {data}" if data >= 0 else ""))
            return "Successfully found" in out

        def clear():
            if vid == "1.7.10":
                for x in range(-1, 6):
                    for z in range(-1, 5):
                        for y in range(0, 3):
                            srv.console(f"setblock {OX+x} {OY+y} {OZ+z} minecraft:air 0 replace")
                        srv.console(f"setblock {OX+x} {OY-1} {OZ+z} minecraft:stone 0 replace")
                time.sleep(0.12)
            else:
                srv.console(f"fill {OX-1} {OY} {OZ-1} {OX+12} {OY+3} {OZ+5} minecraft:air 0 replace")
                srv.console(f"fill {OX-1} {OY-1} {OZ-1} {OX+12} {OY-1} {OZ+5} minecraft:stone 0 replace")
                time.sleep(0.08)

        def read_dust(dx, dy, dz):
            if tfb(dx, dy, dz, "minecraft:redstone_wire", 0):
                return 0
            for p in range(15, 0, -1):
                if tfb(dx, dy, dz, "minecraft:redstone_wire", p):
                    return p
            return -1

        def check(name: str, rs_val: Any, mc_val: Any):
            nonlocal passed, total
            total += 1
            if rs_val == mc_val:
                passed += 1
            else:
                print(f"    [DIFF] {vid} ({rs_ver}) {name}: rs={rs_val!r} mc={mc_val!r}")
                mismatches.append({"version": vid, "rs_ver": rs_ver, "probe": name, "rs": rs_val, "mc": mc_val})

        # 1. Conductivities
        cond_cases = [
            ("stone", {"type": "solid"}, "minecraft:stone", 0),
            ("glass", {"type": "glass"}, "minecraft:glass", 0),
            ("top_slab", {"type": "top_slab"}, "minecraft:stone_slab", 8),
            ("glowstone", {"type": "glowstone"}, "minecraft:glowstone", 0),
            ("soul_sand", {"type": "soul_sand"}, "minecraft:soul_sand", 0),
            ("ice", {"type": "ice"}, "minecraft:ice", 0),
            ("packed_ice", {"type": "packed_ice"}, "minecraft:packed_ice", 0),
            ("piston", {"type": "piston", "facing": "south"}, "minecraft:piston", 3),
            ("chest", {"type": "container", "kind": "chest", "signal": 0}, "minecraft:chest", 2),
            ("hopper", {"type": "hopper", "facing": "down"}, "minecraft:hopper", 0),
            ("dropper", {"type": "dropper", "facing": "south"}, "minecraft:dropper", 3),
            ("noteblock", {"type": "note_block"}, "minecraft:noteblock", 0),
            ("cauldron", {"type": "container", "kind": "cauldron", "signal": 0}, "minecraft:cauldron", 0),
            ("lamp", {"type": "lamp"}, "minecraft:redstone_lamp", 0),
        ]
        if vid != "1.7.10":
            cond_cases += [("slime", {"type": "slime"}, "minecraft:slime", 0), ("sea_lantern", {"type": "sea_lantern"}, "minecraft:sea_lantern", 0)]
        if vid == "1.12.2":
            cond_cases += [("observer", {"type": "observer", "facing": "south"}, "minecraft:observer", 3), ("glazed", {"type": "glazed_terracotta"}, "minecraft:cyan_glazed_terracotta", 0)]
        for nm, rspec, bid, dat in cond_cases:
            clear()
            sb(1, 0, 0, "minecraft:unpowered_repeater", 1)
            sb(2, 0, 0, bid, dat)
            sb(3, 0, 0, "minecraft:redstone_wire", 0)
            sb(0, 0, 0, "minecraft:redstone_block", 0)
            time.sleep(0.18)
            mc_v = read_dust(3, 0, 0) > 0
            rs_v = rs_eval(eng, rs_ver, build_cond_circuit(rspec))["outputs"]["OUT"] > 0
            check(f"cond_{nm}", rs_v, mc_v)

        # 2. Comparator side RedstoneBlock, Lever, Torch!
        for snm, rspec, bid, dat in [
            ("redstone_block", {"type": "redstone_block"}, "minecraft:redstone_block", 0),
            ("lever", {"type": "lever", "attached": "down", "powered": True}, "minecraft:lever", 13),
            ("torch", {"type": "torch", "attached": "down", "lit": True}, "minecraft:redstone_torch", 5),
        ]:
            clear()
            sb(1, 0, 0, "minecraft:redstone_wire", 0)
            sb(2, 0, 0, "minecraft:unpowered_comparator", 1 | 4)
            sb(3, 0, 0, "minecraft:redstone_wire", 0)
            sb(0, 0, 0, "minecraft:redstone_block", 0)
            sb(2, 0, 1, bid, dat)
            time.sleep(0.2)
            mc_p = read_dust(3, 0, 0)
            rs_p = rs_eval(eng, rs_ver, build_comp_side_circuit(rspec))["outputs"]["OUT"]
            check(f"comp_side_{snm}", rs_p, mc_p)

        # 3. Comparator through solid (weak 14 vs strong 15)!
        for is_strong15 in (False, True):
            clear()
            sb(0, 0, 0, "minecraft:cauldron", 2)
            sb(1, 0, 0, "minecraft:stone", 0)
            sb(2, 0, 0, "minecraft:unpowered_comparator", 1)
            sb(3, 0, 0, "minecraft:redstone_wire", 0)
            if is_strong15:
                sb(1, 0, 1, "minecraft:unpowered_repeater", 0)
                sb(1, 0, 2, "minecraft:redstone_block", 0)
            else:
                sb(1, 0, 1, "minecraft:redstone_wire", 0)
                sb(1, 0, 2, "minecraft:redstone_wire", 0)
                sb(1, 0, 3, "minecraft:redstone_block", 0)
            time.sleep(0.22)
            mc_p = read_dust(3, 0, 0)
            rs_p = rs_eval(eng, rs_ver, build_comp_through_solid_circuit({"type": "container", "kind": "cauldron", "signal": 2}, is_strong15))["outputs"]["OUT"]
            check(f"comp_through_solid_{'15' if is_strong15 else '14'}", rs_p, mc_p)

        # 4. Piston pushability (rail, trapdoor, noteblock, cauldron, chest, hopper, daylight_detector)
        push_cases = [
            ("rail", {"type": "rail", "kind": "powered", "axis": "north_south"}, "minecraft:golden_rail", 0),
            ("trapdoor", {"type": "trapdoor"}, "minecraft:trapdoor", 0),
            ("noteblock", {"type": "note_block"}, "minecraft:noteblock", 0),
            ("cauldron", {"type": "container", "kind": "cauldron", "signal": 2}, "minecraft:cauldron", 2),
            ("chest", {"type": "container", "kind": "chest", "signal": 0}, "minecraft:chest", 2),
            ("hopper", {"type": "hopper", "facing": "down"}, "minecraft:hopper", 0),
            ("daylight_detector", {"type": "daylight_detector"}, "minecraft:daylight_detector", 0),
        ]
        for nm, rspec, bid, dat in push_cases:
            clear()
            sb(1, 0, 0, "minecraft:piston", 5)
            sb(2, 0, 0, bid, dat)
            sb(0, 0, 0, "minecraft:redstone_block", 0)
            time.sleep(0.25)
            moved = tfb(3, 0, 0, bid)
            blocked = tfb(2, 0, 0, bid)
            mc_st = "moved" if moved else ("blocked" if blocked else "broke")
            rs_st = classify_rs_push(rs_eval(eng, rs_ver, build_push_circuit(rspec)))
            check(f"push_{nm}", rs_st, mc_st)

        # 5. Pre-1.16 bottom dust climbing UP onto Glowstone & TopSlab does NOT bend away from South lamp!
        for nm, rspec, bid, dat in [
            ("glowstone", {"type": "glowstone"}, "minecraft:glowstone", 0),
            ("top_slab", {"type": "top_slab"}, "minecraft:stone_slab", 8),
        ]:
            clear()
            sb(1, 0, 0, "minecraft:redstone_block", 0)
            sb(1, 0, 1, "minecraft:redstone_wire", 0)
            sb(2, 0, 1, bid, dat)
            sb(2, 1, 1, "minecraft:redstone_wire", 0)
            sb(1, 0, 2, "minecraft:redstone_lamp", 0)
            time.sleep(0.22)
            mc_lit = 1 if tfb(1, 0, 2, "minecraft:lit_redstone_lamp") else 0
            rs_lit = rs_eval(eng, rs_ver, build_climb_bend_circuit(rspec))["outputs"]["SOUTH_LIT"]
            check(f"climb_bend_{nm}", rs_lit, mc_lit)

            # Downward diode blocked!
            clear()
            sb(2, 0, 0, bid, dat)
            sb(2, 0, 1, "minecraft:stone", 0)
            sb(2, 1, 0, "minecraft:redstone_wire", 0)
            sb(1, 0, 0, "minecraft:redstone_wire", 0)
            sb(2, 1, 1, "minecraft:redstone_block", 0)
            time.sleep(0.2)
            mc_dn = read_dust(1, 0, 0)
            rs_dn = rs_eval(eng, rs_ver, build_diode_down_circuit(rspec))["outputs"]["OUT"]
            check(f"diode_down_{nm}", rs_dn, mc_dn)

        # 6. Support-loss breaking, Torch on Redstone Block, Glass dust DRC rejection!
        clear()
        sb(1, 0, 0, "minecraft:piston", 5)
        sb(2, 0, 0, "minecraft:stone", 0)
        sb(2, 1, 0, "minecraft:redstone_wire", 0)
        sb(0, 0, 0, "minecraft:redstone_block", 0)
        time.sleep(0.25)
        check("push_breaks_dust_on_support", rs_eval(eng, rs_ver, build_push_breaks_dust_circuit())["outputs"]["DUST"], 0 if tfb(2, 1, 0, "minecraft:air") else 1)

        clear()
        sb(1, 0, 0, "minecraft:redstone_block", 0)
        sb(1, 1, 0, "minecraft:redstone_torch", 5)
        time.sleep(0.22)
        check("torch_on_redstone_block", rs_eval(eng, rs_ver, build_torch_on_rb_circuit())["outputs"]["LIT"], 0 if tfb(1, 1, 0, "minecraft:unlit_redstone_torch") else 1)

        # Glass cannot support dust in 1.7.10 / 1.8.9 / 1.12.2 -> DRC valid=False!
        clear()
        sb(2, 0, 0, "minecraft:glass", 0)
        sb(2, 1, 0, "minecraft:redstone_wire", 0)
        time.sleep(0.15)
        mc_glass_holds = not tfb(2, 1, 0, "minecraft:air")
        rs_drc_ok = eng.drc(dict(build_diode_up_circuit({"type": "glass"}), version=rs_ver))["valid"]
        check("glass_supports_dust", rs_drc_ok, mc_glass_holds)

        return passed, total, mismatches
    finally:
        rcon.close()
        srv.stop()


def verify_modern_java(
    eng: RedstoneEngine,
    vid: str,
    rs_ver: str,
    jar: Path,
    java_bin: str,
    extra_props: List[str] | None = None,
    port_offset: int = 0,
    player: Optional[str] = None,
    wait_timeout: float = 180.0,
    launch_client: bool = False,
) -> Tuple[int, int, List[Dict[str, Any]]]:
    srv = JavaServerRunner(vid, jar, java_bin, extra_props=extra_props, port_offset=port_offset)
    rcon = srv.start()
    passed = total = 0
    mismatches: List[Dict[str, Any]] = []
    try:
        rcon.command("forceload add 0 0 16 16")
        time.sleep(0.3)
        OX, OY, OZ = 0, (4 if vid == "1.16.5" else -59), 0
        joined = wait_for_headed_client(
            rcon,
            player=player,
            timeout_s=wait_timeout,
            mc_port=srv.mc_port,
            launch_client=launch_client,
        )
        rcon.command(f"gamemode spectator {joined}")
        rcon.command(f"tp {joined} {OX - 2.5} {OY + 3.0} {OZ + 5.5} -150 28")

        def sb(dx, dy, dz, state):
            return rcon.command(f"setblock {OX+dx} {OY+dy} {OZ+dz} {state} replace")

        def ifb(dx, dy, dz, state):
            return "passed" in rcon.command(f"execute if block {OX+dx} {OY+dy} {OZ+dz} {state}").lower()

        def clear():
            rcon.command(f"fill {OX-1} {OY} {OZ-1} {OX+12} {OY+4} {OZ+5} minecraft:air")
            rcon.command(f"fill {OX-1} {OY-1} {OZ-1} {OX+12} {OY-1} {OZ+5} minecraft:smooth_stone")
            time.sleep(0.06)

        def read_dust(dx, dy, dz):
            if ifb(dx, dy, dz, "minecraft:redstone_wire[power=0]"):
                return 0
            for p in range(15, 0, -1):
                if ifb(dx, dy, dz, f"minecraft:redstone_wire[power={p}]"):
                    return p
            return -1

        def check(name: str, rs_val: Any, mc_val: Any):
            nonlocal passed, total
            total += 1
            if rs_val == mc_val:
                passed += 1
            else:
                print(f"    [DIFF] {vid} ({rs_ver}) {name}: rs={rs_val!r} mc={mc_val!r}")
                mismatches.append({"version": vid, "rs_ver": rs_ver, "probe": name, "rs": rs_val, "mc": mc_val})

        cond_cases = [
            ("smooth_stone", {"type": "solid"}, "minecraft:smooth_stone"),
            ("slime", {"type": "slime"}, "minecraft:slime_block"),
            ("honey", {"type": "honey"}, "minecraft:honey_block"),
            ("glass", {"type": "glass"}, "minecraft:glass"),
            ("top_slab", {"type": "top_slab"}, "minecraft:smooth_stone_slab[type=top]"),
            ("glowstone", {"type": "glowstone"}, "minecraft:glowstone"),
            ("target", {"type": "target"}, "minecraft:target"),
            ("observer", {"type": "observer", "facing": "south"}, "minecraft:observer[facing=south]"),
            ("piston", {"type": "piston", "facing": "south"}, "minecraft:piston[facing=south]"),
            ("soul_sand", {"type": "soul_sand"}, "minecraft:soul_sand"),
            ("sea_lantern", {"type": "sea_lantern"}, "minecraft:sea_lantern"),
            ("ice", {"type": "ice"}, "minecraft:ice"),
            ("packed_ice", {"type": "packed_ice"}, "minecraft:packed_ice"),
            ("barrel", {"type": "container", "kind": "barrel", "signal": 0}, "minecraft:barrel"),
            ("chest", {"type": "container", "kind": "chest", "signal": 0}, "minecraft:chest"),
            ("hopper", {"type": "hopper", "facing": "down"}, "minecraft:hopper"),
            ("dropper", {"type": "dropper", "facing": "south"}, "minecraft:dropper"),
            ("note_block", {"type": "note_block"}, "minecraft:note_block"),
            ("composter", {"type": "container", "kind": "composter", "signal": 0}, "minecraft:composter"),
            ("cauldron", {"type": "container", "kind": "cauldron", "signal": 0}, "minecraft:cauldron"),
        ]
        if vid.startswith("1.21"):
            cond_cases += [
                ("copper_bulb", {"type": "copper_bulb", "lit": False, "powered": False}, "minecraft:copper_bulb"),
                ("crafter", {"type": "container", "kind": "crafter", "signal": 0}, "minecraft:crafter"),
            ]
        for nm, rspec, st in cond_cases:
            clear()
            sb(1, 0, 0, "minecraft:repeater[facing=west,delay=1]")
            sb(2, 0, 0, st)
            sb(3, 0, 0, "minecraft:redstone_wire")
            sb(0, 0, 0, "minecraft:redstone_block")
            time.sleep(0.18)
            check(f"cond_{nm}", rs_eval(eng, rs_ver, build_cond_circuit(rspec))["outputs"]["OUT"] > 0, read_dust(3, 0, 0) > 0)

        # Glass / Glowstone / TopSlab climb bend + upward-only diode + wire cut!
        diode_cases = [
            ("glass", {"type": "glass"}, "minecraft:glass"),
            ("glowstone", {"type": "glowstone"}, "minecraft:glowstone"),
            ("top_slab", {"type": "top_slab"}, "minecraft:smooth_stone_slab[type=top]"),
        ]
        if vid.startswith("1.21"):
            diode_cases.append(("copper_bulb", {"type": "copper_bulb", "lit": False, "powered": False}, "minecraft:copper_bulb"))
        for nm, rspec, st in diode_cases:
            clear()
            sb(1, 0, 0, "minecraft:redstone_block")
            sb(1, 0, 1, "minecraft:redstone_wire")
            sb(2, 0, 1, st)
            sb(2, 1, 1, "minecraft:redstone_wire")
            sb(1, 0, 2, "minecraft:redstone_lamp")
            time.sleep(0.2)
            mc_lit = 1 if ifb(1, 0, 2, "minecraft:redstone_lamp[lit=true]") else 0
            check(f"climb_bend_{nm}", rs_eval(eng, rs_ver, build_climb_bend_circuit(rspec))["outputs"]["SOUTH_LIT"], mc_lit)

            clear()
            sb(2, 0, 0, st)
            sb(2, 0, 1, "minecraft:smooth_stone")
            sb(2, 1, 0, "minecraft:redstone_wire")
            sb(1, 0, 0, "minecraft:redstone_wire")
            sb(2, 1, 1, "minecraft:redstone_block")
            time.sleep(0.18)
            check(f"diode_down_{nm}", rs_eval(eng, rs_ver, build_diode_down_circuit(rspec))["outputs"]["OUT"], read_dust(1, 0, 0))

            clear()
            sb(2, 0, 0, "minecraft:smooth_stone")
            sb(1, 0, 0, "minecraft:redstone_wire")
            sb(2, 1, 0, "minecraft:redstone_wire")
            sb(1, 1, 0, st)
            sb(0, 0, 0, "minecraft:redstone_block")
            time.sleep(0.18)
            check(f"wire_cut_{nm}", rs_eval(eng, rs_ver, build_wire_cut_circuit(rspec))["outputs"]["OUT"], read_dust(2, 1, 0))

        # Comp side RedstoneBlock + through solid 14 vs 15
        clear()
        sb(1, 0, 0, "minecraft:redstone_wire")
        sb(2, 0, 0, "minecraft:comparator[facing=west,mode=subtract]")
        sb(3, 0, 0, "minecraft:redstone_wire")
        sb(0, 0, 0, "minecraft:redstone_block")
        sb(2, 0, 1, "minecraft:redstone_block")
        time.sleep(0.2)
        check("comp_side_redstone_block", rs_eval(eng, rs_ver, build_comp_side_circuit({"type": "redstone_block"}))["outputs"]["OUT"], read_dust(3, 0, 0))

        for is15 in (False, True):
            clear()
            sb(0, 0, 0, "minecraft:composter[level=3]")
            sb(1, 0, 0, "minecraft:smooth_stone")
            sb(2, 0, 0, "minecraft:comparator[facing=west,mode=compare]")
            sb(3, 0, 0, "minecraft:redstone_wire")
            if is15:
                sb(1, 0, 1, "minecraft:repeater[facing=south,delay=1]")
                sb(1, 0, 2, "minecraft:redstone_block")
            else:
                sb(1, 0, 1, "minecraft:redstone_wire")
                sb(1, 0, 2, "minecraft:redstone_wire")
                sb(1, 0, 3, "minecraft:redstone_block")
            time.sleep(0.22)
            check(f"comp_through_solid_{'15' if is15 else '14'}", rs_eval(eng, rs_ver, build_comp_through_solid_circuit({"type": "container", "kind": "composter", "signal": 3}, is15))["outputs"]["OUT"], read_dust(3, 0, 0))

        # Pushability + support-loss + soft-inversion negative check + dust-piston negative check!
        push_cases = [
            ("rail", {"type": "rail", "kind": "powered", "axis": "north_south"}, "minecraft:powered_rail"),
            ("trapdoor", {"type": "trapdoor"}, "minecraft:iron_trapdoor"),
            ("note_block", {"type": "note_block"}, "minecraft:note_block"),
            ("composter", {"type": "container", "kind": "composter", "signal": 3}, "minecraft:composter[level=3]"),
            ("cauldron", {"type": "container", "kind": "cauldron", "signal": 0}, "minecraft:cauldron"),
            ("barrel", {"type": "container", "kind": "barrel", "signal": 0}, "minecraft:barrel"),
            ("hopper", {"type": "hopper", "facing": "down"}, "minecraft:hopper"),
            ("daylight_detector", {"type": "daylight_detector"}, "minecraft:daylight_detector"),
        ]
        if vid.startswith(("1.20", "1.21")):
            push_cases.append(("sculk_sensor", {"type": "sculk_sensor"}, "minecraft:sculk_sensor"))
        for nm, rspec, st in push_cases:
            clear()
            sb(1, 0, 0, "minecraft:piston[facing=east]")
            sb(2, 0, 0, st)
            sb(0, 0, 0, "minecraft:redstone_block")
            time.sleep(0.25)
            bname = st.split("[")[0]
            mc_st = "moved" if ifb(3, 0, 0, bname) else ("blocked" if ifb(2, 0, 0, bname) else "broke")
            check(f"push_{nm}", classify_rs_push(rs_eval(eng, rs_ver, build_push_circuit(rspec))), mc_st)

        clear()
        sb(1, 0, 0, "minecraft:redstone_wire")
        sb(2, 0, 0, "minecraft:redstone_wire")
        sb(1, 0, 1, "minecraft:piston[facing=south]")
        sb(1, 0, 2, "minecraft:smooth_stone")
        sb(0, 0, 0, "minecraft:redstone_block")
        time.sleep(0.25)
        check("dust_no_redirect_piston", rs_eval(eng, rs_ver, build_dust_redir_piston_circuit())["outputs"]["MOVED"], 1 if ifb(1, 0, 3, "minecraft:smooth_stone") else 0)

        clear()
        sb(1, 0, 0, "minecraft:piston[facing=south]")
        sb(1, 1, 0, "minecraft:redstone_torch")
        sb(0, 0, 0, "minecraft:redstone_block")
        time.sleep(0.25)
        check("no_soft_inversion_piston_torch", rs_eval(eng, rs_ver, build_soft_inversion_circuit())["outputs"]["LIT"], 1 if ifb(1, 1, 0, "minecraft:redstone_torch[lit=true]") else 0)

        return passed, total, mismatches
    finally:
        rcon.close()
        srv.stop()


def verify_bedrock(
    eng: RedstoneEngine,
    player: Optional[str] = None,
    wait_timeout: float = 180.0,
) -> Tuple[int, int, List[Dict[str, Any]]]:
    rs_ver = "bedrock_1_21"
    proc = subprocess.Popen(
        [str(BDS_DIR / "bedrock_server.exe")],
        cwd=str(BDS_DIR),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        bufsize=1,
    )
    q: queue.Queue[str] = queue.Queue()
    threading.Thread(target=lambda: [q.put(l.rstrip("\r\n")) for l in proc.stdout], daemon=True).start()
    while "Server started." not in q.get(timeout=30):
        pass
    time.sleep(0.25)
    while not q.empty():
        q.get_nowait()

    def cmd(c: str) -> str:
        while not q.empty():
            q.get_nowait()
        assert proc.stdin
        proc.stdin.write(c + "\n")
        proc.stdin.flush()
        lines, t0 = [], time.time()
        while time.time() - t0 < 3.0:
            try:
                ln = q.get(timeout=0.15)
                lines.append(ln)
                if "INFO]" in ln or "ERROR]" in ln:
                    time.sleep(0.01)
                    while not q.empty():
                        lines.append(q.get_nowait())
                    break
            except queue.Empty:
                if lines:
                    break
        return "\n".join(lines)

    ok = lambda r: "Successfully found the block" in r
    OX, OY, OZ = 4, 4, 4
    sb = lambda dx, dy, dz, s: cmd(f"setblock {OX+dx} {OY+dy} {OZ+dz} {s}")
    tfb = lambda dx, dy, dz, s: ok(cmd(f"testforblock {OX+dx} {OY+dy} {OZ+dz} {s}"))

    def clear():
        cmd(f"fill {OX-1} {OY} {OZ-1} {OX+10} {OY+5} {OZ+6} air")
        cmd(f"fill {OX-1} {OY-1} {OZ-1} {OX+10} {OY-1} {OZ+6} smooth_stone")

    def read_dust(dx, dy, dz):
        if tfb(dx, dy, dz, 'redstone_wire ["redstone_signal"=0]'):
            return 0
        for p in range(15, 0, -1):
            if tfb(dx, dy, dz, f'redstone_wire ["redstone_signal"={p}]'):
                return p
        return -1

    passed = total = 0
    mismatches: List[Dict[str, Any]] = []

    def check(name: str, rs_val: Any, mc_val: Any):
        nonlocal passed, total
        total += 1
        if rs_val == mc_val:
            passed += 1
        else:
            print(f"    [DIFF] bedrock_1_21 {name}: rs={rs_val!r} bds={mc_val!r}")
            mismatches.append({"version": "bedrock_bds", "rs_ver": rs_ver, "probe": name, "rs": rs_val, "mc": mc_val})

    try:
        cmd("tickingarea add 0 0 0 32 0 32 testpad")
        print(f"[HEADED] Waiting up to {wait_timeout:.0f}s for a headed Minecraft Bedrock client to join UDP :19132 ...", flush=True)
        deadline = time.time() + max(0.0, float(wait_timeout))
        bds_player: Optional[str] = None
        while time.time() < deadline:
            resp = cmd("list")
            for ln in resp.splitlines():
                if "players online:" in ln.lower():
                    after = ln.split(":", 1)[1].strip()
                    names = [n.strip() for n in after.split(",") if n.strip()]
                    if names:
                        if player:
                            bds_player = next((n for n in names if n.lower() == player.lower()), None)
                        else:
                            bds_player = names[0]
                        if bds_player:
                            break
            if bds_player:
                break
            time.sleep(0.5)
        if not bds_player:
            raise HeadedVerificationRequiredError(
                "Headed Minecraft Bedrock verification requires a real Bedrock client connected on UDP :19132."
            )
        cmd(f"gamemode creative {bds_player}")
        cmd(f"tp {bds_player} {OX - 2} {OY + 3} {OZ + 5}")

        # 1. All 26 Block Conductivities (including Honey=True & CopperBulb=False!)
        cond_cases = [
            ("smooth_stone", {"type": "solid"}, "smooth_stone"),
            ("copper_bulb", {"type": "copper_bulb", "lit": False, "powered": False}, "copper_bulb"),
            ("slime", {"type": "slime"}, "slime"),
            ("honey", {"type": "honey"}, "honey_block"),
            ("glass", {"type": "glass"}, "glass"),
            ("top_slab", {"type": "top_slab"}, 'smooth_stone_slab ["minecraft:vertical_half"="top"]'),
            ("glowstone", {"type": "glowstone"}, "glowstone"),
            ("target", {"type": "target"}, "target"),
            ("lamp", {"type": "lamp"}, "redstone_lamp"),
            ("observer", {"type": "observer", "facing": "south"}, 'observer ["minecraft:facing_direction"="south"]'),
            ("piston", {"type": "piston", "facing": "south"}, 'piston ["facing_direction"=2]'),
            ("soul_sand", {"type": "soul_sand"}, "soul_sand"),
            ("sea_lantern", {"type": "sea_lantern"}, "sea_lantern"),
            ("ice", {"type": "ice"}, "ice"),
            ("packed_ice", {"type": "packed_ice"}, "packed_ice"),
            ("barrel", {"type": "container", "kind": "barrel", "signal": 0}, "barrel"),
            ("chest", {"type": "container", "kind": "chest", "signal": 0}, "chest"),
            ("hopper", {"type": "hopper", "facing": "down"}, "hopper"),
            ("dropper", {"type": "dropper", "facing": "south"}, "dropper"),
            ("dispenser", {"type": "dispenser", "facing": "south"}, "dispenser"),
            ("note_block", {"type": "note_block"}, "noteblock"),
            ("magma_block", {"type": "magma_block"}, "magma"),
            ("glazed_terracotta", {"type": "glazed_terracotta"}, "cyan_glazed_terracotta"),
            ("composter", {"type": "container", "kind": "composter", "signal": 0}, "composter"),
            ("cauldron", {"type": "container", "kind": "cauldron", "signal": 0}, "cauldron"),
            ("crafter", {"type": "container", "kind": "crafter", "signal": 0}, "crafter"),
        ]
        for nm, rspec, bspec in cond_cases:
            clear()
            sb(1, 0, 0, 'unpowered_repeater ["minecraft:cardinal_direction"="west","repeater_delay"=0]')
            sb(2, 0, 0, bspec)
            sb(3, 0, 0, 'redstone_wire')
            sb(0, 0, 0, 'redstone_block')
            time.sleep(0.22)
            check(f"cond_{nm}", rs_eval(eng, rs_ver, build_cond_circuit(rspec))["outputs"]["OUT"] > 0, read_dust(3, 0, 0) > 0)

        # 2. Bedrock Upward / Downward / Wire-Cut / Climb-Bend across 7 materials!
        for nm, rspec, bspec in [
            ("glass", {"type": "glass"}, "glass"),
            ("top_slab", {"type": "top_slab"}, 'smooth_stone_slab ["minecraft:vertical_half"="top"]'),
            ("glowstone", {"type": "glowstone"}, "glowstone"),
            ("copper_bulb", {"type": "copper_bulb", "lit": False, "powered": False}, "copper_bulb"),
            ("honey", {"type": "honey"}, "honey_block"),
            ("piston", {"type": "piston", "facing": "south"}, 'piston ["facing_direction"=2]'),
            ("smooth_stone", {"type": "solid"}, "smooth_stone"),
        ]:
            clear()
            sb(2, 0, 0, bspec); sb(1, 0, 0, 'redstone_wire'); sb(2, 1, 0, 'redstone_wire'); sb(0, 0, 0, 'redstone_block')
            time.sleep(0.18)
            check(f"diode_up_{nm}", rs_eval(eng, rs_ver, build_diode_up_circuit(rspec))["outputs"]["OUT"], read_dust(2, 1, 0))

            clear()
            sb(2, 0, 0, bspec); sb(2, 0, 1, 'smooth_stone'); sb(2, 1, 0, 'redstone_wire'); sb(1, 0, 0, 'redstone_wire'); sb(2, 1, 1, 'redstone_block')
            time.sleep(0.18)
            check(f"diode_down_{nm}", rs_eval(eng, rs_ver, build_diode_down_circuit(rspec))["outputs"]["OUT"], read_dust(1, 0, 0))

            clear()
            sb(2, 0, 0, 'smooth_stone'); sb(1, 0, 0, 'redstone_wire'); sb(2, 1, 0, 'redstone_wire'); sb(1, 1, 0, bspec); sb(0, 0, 0, 'redstone_block')
            time.sleep(0.18)
            check(f"wire_cut_{nm}", rs_eval(eng, rs_ver, build_wire_cut_circuit(rspec))["outputs"]["OUT"], read_dust(2, 1, 0))

            clear()
            sb(1, 0, 0, 'redstone_block'); sb(1, 0, 1, 'redstone_wire'); sb(2, 0, 1, bspec); sb(2, 1, 1, 'redstone_wire'); sb(1, 0, 2, 'redstone_lamp')
            time.sleep(0.22)
            check(f"climb_bend_{nm}", rs_eval(eng, rs_ver, build_climb_bend_circuit(rspec))["outputs"]["SOUTH_LIT"], 1 if tfb(1, 0, 2, 'lit_redstone_lamp') else 0)

        # 3. Bedrock exclusives: Dust redirects into Piston, Soft Inversion, NO QC, NO 2-GT Spit!
        clear()
        sb(1, 0, 0, 'redstone_wire'); sb(2, 0, 0, 'redstone_wire'); sb(1, 0, 1, 'piston ["facing_direction"=2]'); sb(1, 0, 2, 'smooth_stone'); sb(0, 0, 0, 'redstone_block')
        time.sleep(0.3)
        check("dust_redirects_into_piston", rs_eval(eng, rs_ver, build_dust_redir_piston_circuit())["outputs"]["MOVED"], 1 if tfb(1, 0, 3, 'smooth_stone') else 0)

        clear()
        sb(1, 0, 0, 'piston ["facing_direction"=2]'); sb(1, 1, 0, 'redstone_torch'); sb(0, 0, 0, 'redstone_block')
        time.sleep(0.3)
        check("soft_inversion_torch_on_piston", rs_eval(eng, rs_ver, build_soft_inversion_circuit())["outputs"]["LIT"], 0 if tfb(1, 1, 0, 'unlit_redstone_torch') else 1)

        clear()
        sb(1, 0, 0, 'piston ["facing_direction"=4]'); sb(2, 0, 0, 'smooth_stone'); sb(2, 1, 0, 'redstone_block'); sb(0, 0, 0, 'smooth_stone')
        time.sleep(0.25)
        check("no_qc_diagonal", rs_eval(eng, rs_ver, build_qc_diagonal_circuit(), schedule=[{"tick": 2, "port": "UPD", "value": 1}])["outputs"]["MOVED"], 1 if tfb(3, 0, 0, 'smooth_stone') else 0)

        clear()
        sb(0, 0, 0, 'lever ["lever_direction"="up_north_south","open_bit"=false]')
        sb(1, 0, 0, 'observer ["minecraft:facing_direction"="west"]')
        sb(2, 0, 0, 'sticky_piston ["facing_direction"=4]')
        sb(3, 0, 0, 'smooth_stone')
        time.sleep(0.3)
        sb(0, 0, 0, 'lever ["lever_direction"="up_north_south","open_bit"=true]')
        time.sleep(0.7)
        rs_spit = rs_eval(eng, rs_ver, build_sticky_2gt_spit_circuit(), ticks=24, schedule=[{"tick": 2, "port": "P", "value": 1}, {"tick": 4, "port": "P", "value": 0}])
        check("no_sticky_spit_on_2gt", (rs_spit["outputs"]["AT2"], rs_spit["outputs"]["AT3"]), (1 if tfb(3, 0, 0, 'smooth_stone') else 0, 1 if tfb(4, 0, 0, 'smooth_stone') else 0))

        # 4. Bedrock Comparator side (ignores RedstoneBlock!) & through-solid (container ALWAYS wins!)
        clear()
        sb(1, 0, 0, 'redstone_wire'); sb(2, 0, 0, 'unpowered_comparator ["minecraft:cardinal_direction"="west","output_subtract_bit"=true]'); sb(3, 0, 0, 'redstone_wire'); sb(0, 0, 0, 'redstone_block'); sb(2, 0, 1, 'redstone_block')
        time.sleep(0.25)
        check("comp_side_ignores_redstone_block", rs_eval(eng, rs_ver, build_comp_side_circuit({"type": "redstone_block"}))["outputs"]["OUT"], read_dust(3, 0, 0))

        for nm, rcont, bcont in [
            ("composter3_through_15", {"type": "container", "kind": "composter", "signal": 3}, 'composter ["composter_fill_level"=3]'),
            ("empty_barrel_through_15", {"type": "container", "kind": "barrel", "signal": 0}, "barrel"),
        ]:
            clear()
            sb(0, 0, 0, bcont); sb(1, 0, 0, 'smooth_stone'); sb(2, 0, 0, 'unpowered_comparator ["minecraft:cardinal_direction"="west","output_subtract_bit"=false]'); sb(3, 0, 0, 'redstone_wire')
            sb(1, 0, 1, 'unpowered_repeater ["minecraft:cardinal_direction"="south","repeater_delay"=0]'); sb(1, 0, 2, 'redstone_block')
            time.sleep(0.25)
            check(f"comp_{nm}", rs_eval(eng, rs_ver, build_comp_through_solid_circuit(rcont, True))["outputs"]["OUT"], read_dust(3, 0, 0))

        # 5. All 18 Bedrock pushability checks (Chest..Crafter..DaylightDetector MOVED; SculkSensor & Obsidian BLOCKED!)
        for nm, rspec, bname in [
            ("chest", {"type": "container", "kind": "chest", "signal": 0}, "chest"),
            ("barrel", {"type": "container", "kind": "barrel", "signal": 0}, "barrel"),
            ("hopper", {"type": "hopper", "facing": "down"}, "hopper"),
            ("dropper", {"type": "dropper", "facing": "south"}, "dropper"),
            ("dispenser", {"type": "dispenser", "facing": "south"}, "dispenser"),
            ("furnace", {"type": "container", "kind": "furnace", "signal": 0}, "furnace"),
            ("crafter", {"type": "container", "kind": "crafter", "signal": 0}, "crafter"),
            ("lectern", {"type": "container", "kind": "lectern", "signal": 0}, "lectern"),
            ("sculk_sensor", {"type": "sculk_sensor"}, "sculk_sensor"),
            ("daylight_detector", {"type": "daylight_detector"}, "daylight_detector"),
            ("composter", {"type": "container", "kind": "composter", "signal": 0}, "composter"),
            ("cauldron", {"type": "container", "kind": "cauldron", "signal": 0}, "cauldron"),
            ("note_block", {"type": "note_block"}, "noteblock"),
            ("copper_bulb", {"type": "copper_bulb", "lit": False, "powered": False}, "copper_bulb"),
            ("rail", {"type": "rail", "kind": "powered", "axis": "north_south"}, "golden_rail"),
            ("trapdoor", {"type": "trapdoor"}, "iron_trapdoor"),
            ("obsidian", {"type": "obsidian"}, "obsidian"),
            ("glazed_terracotta", {"type": "glazed_terracotta"}, "cyan_glazed_terracotta"),
        ]:
            clear()
            sb(1, 0, 0, 'piston ["facing_direction"=4]'); sb(2, 0, 0, bname); sb(0, 0, 0, 'redstone_block')
            time.sleep(0.3)
            mc_st = "moved" if tfb(3, 0, 0, bname) else ("blocked" if tfb(2, 0, 0, bname) else "broke")
            check(f"push_{nm}", classify_rs_push(rs_eval(eng, rs_ver, build_push_circuit(rspec))), mc_st)

        clear()
        sb(1, 0, 0, 'piston ["facing_direction"=4]'); sb(2, 0, 0, 'smooth_stone'); sb(2, 1, 0, 'redstone_wire'); sb(0, 0, 0, 'redstone_block')
        time.sleep(0.3)
        check("push_breaks_dust_on_support", rs_eval(eng, rs_ver, build_push_breaks_dust_circuit())["outputs"]["DUST"], 0 if tfb(2, 1, 0, 'air') else 1)

        clear()
        sb(1, 0, 0, 'redstone_block'); sb(1, 1, 0, 'redstone_torch')
        time.sleep(0.25)
        check("torch_on_redstone_block", rs_eval(eng, rs_ver, build_torch_on_rb_circuit())["outputs"]["LIT"], 0 if tfb(1, 1, 0, 'unlit_redstone_torch') else 1)

        cmd("stop")
        return passed, total, mismatches
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except Exception:
            proc.kill()


def main() -> None:
    ap = argparse.ArgumentParser(description="Headed Multi-Version & Multi-Edition Differential Quirk Suite")
    ap.add_argument("--player", help="Headed Minecraft player username (auto-detects first real player if omitted)")
    ap.add_argument(
        "--version",
        default="1.21.4",
        choices=["all", "1.7.10", "1.8.9", "1.12.2", "1.16.5", "1.20.4", "1.21.4", "1.21.4-exp", "bedrock"],
        help="Target Minecraft version to verify live with your headed client (default: 1.21.4)",
    )
    ap.add_argument("--wait-timeout", type=float, default=180.0, help="Seconds to wait for headed client")
    ap.add_argument("--launch-client", action="store_true", help="Open installed official Minecraft Launcher")
    args = ap.parse_args()

    print("=" * 84)
    print(f"  HEADED MULTI-VERSION DIFFERENTIAL SUITE (target={args.version})")
    print("=" * 84)
    summary = []
    all_mismatches: List[Dict[str, Any]] = []
    grand_pass = grand_total = 0

    with RedstoneEngine() as eng:
        all_runs = [
            ("1.7.10", "Java 1.7.10  (java_1_5)", lambda: verify_legacy_java(eng, "1.7.10", "java_1_5", port_offset=0, player=args.player, wait_timeout=args.wait_timeout, launch_client=args.launch_client)),
            ("1.8.9", "Java 1.8.9   (java_1_8)", lambda: verify_legacy_java(eng, "1.8.9", "java_1_8", port_offset=1, player=args.player, wait_timeout=args.wait_timeout, launch_client=args.launch_client)),
            ("1.12.2", "Java 1.12.2  (java_1_11)", lambda: verify_legacy_java(eng, "1.12.2", "java_1_11", port_offset=2, player=args.player, wait_timeout=args.wait_timeout, launch_client=args.launch_client)),
            ("1.16.5", "Java 1.16.5  (java_1_16)", lambda: verify_modern_java(eng, "1.16.5", "java_1_16", VERSIONS_DIR / "server-1.16.5.jar", JRE8, port_offset=3, player=args.player, wait_timeout=args.wait_timeout, launch_client=args.launch_client)),
            ("1.20.4", "Java 1.20.4  (java_1_16)", lambda: verify_modern_java(eng, "1.20.4", "java_1_16", VERSIONS_DIR / "server-1.20.4.jar", JAVA25, port_offset=4, player=args.player, wait_timeout=args.wait_timeout, launch_client=args.launch_client)),
            ("1.21.4", "Java 1.21.4  (java_1_21)", lambda: verify_modern_java(eng, "1.21.4", "java_1_21", JAR_1_21_4, JAVA25, port_offset=5, player=args.player, wait_timeout=args.wait_timeout, launch_client=args.launch_client)),
            ("1.21.4-exp", "Java 1.21.4e (java_1_21_exp)", lambda: verify_modern_java(eng, "1.21.4-exp", "java_1_21_exp", JAR_1_21_4, JAVA25, extra_props=["initial-enabled-packs=vanilla,redstone_experiments"], port_offset=6, player=args.player, wait_timeout=args.wait_timeout, launch_client=args.launch_client)),
            ("bedrock", "Bedrock BDS  (bedrock_1_21)", lambda: verify_bedrock(eng, player=args.player, wait_timeout=args.wait_timeout)),
        ]
        runs = [(label, fn) for key, label, fn in all_runs if args.version in ("all", key)]
        for label, fn in runs:
            t0 = time.perf_counter()
            p, tot, mm = fn()
            dt = time.perf_counter() - t0
            grand_pass += p
            grand_total += tot
            all_mismatches.extend(mm)
            status = "PASS 100%" if p == tot else f"DIFF ({len(mm)})"
            print(f"  [{status:9s}] {label:30s} | {p:2d}/{tot:2d} matched | {dt:5.1f}s")
            summary.append({"label": label, "passed": p, "total": tot, "mismatches": mm})

    print("=" * 84)
    print(f"  HEADED GRAND TOTAL: {grand_pass}/{grand_total} MATCHED ({len(all_mismatches)} MISMATCHES)")
    print("=" * 84)
    (ROOT / "outputs" / "multi_version_report.json").write_text(
        json.dumps({"verification_mode": "headed", "passed": grand_pass, "total": grand_total, "runs": summary}, indent=2),
        encoding="utf-8",
    )
    if all_mismatches:
        sys.exit(1)


if __name__ == "__main__":
    main()
