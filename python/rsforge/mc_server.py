"""Headed Minecraft Java 1.21.4 Verification Server + RCON + Camera Director + Ground-Truth Oracle.

All Minecraft ground-truth verification in RedstoneForge is **headed**: a real, rendered
Minecraft Java client player MUST be connected to the verification server so every circuit,
lever flip, piston push, copper bulb toggle, and redstone signal propagation runs live in
the actual game window (never headless-only verification or synthetic fake renders).

Provides:
  - RconClient: pure-Python TCP Source RCON client (zero external dependencies)
  - MinecraftServer: launches & manages real `server-1.21.4.jar` for headed client verification
  - HeadedVerificationRequiredError: raised if verification is attempted without a headed client
  - list_online_players() / wait_for_headed_client() / assert_headed_client_online()
  - launch_minecraft_launcher(): opens the user's installed official Minecraft Launcher
  - frame_headed_camera() / orbit_headed_camera() / show_title() / show_actionbar() / prep_lab_pad()
  - start_window_recording() / stop_window_recording(): real ffmpeg capture of the Minecraft window
  - MineflayerBot: optional in-world physical actor helper (`bot.activateBlock` / `bot.blockAt`)
  - deploy_circuit(): pastes any RedstoneForge circuit into the live server
  - differential_verify_truth_table() / differential_verify_pulse_tff(): headed differential
    verification cross-checking Rust RedstoneForge against live Mojang Minecraft 1.21.4!
"""

from __future__ import annotations
import json
import math
import os
import platform
import re
import shutil
import socket
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple

from .client import RedstoneEngine
from .export import DEPENDENT_TYPES, blocks_by_pos, to_minecraft_blockstate

ROOT = Path(__file__).resolve().parents[2]
BRIDGE_DIR = ROOT / "minecraft_bridge"
SERVER_DIR = BRIDGE_DIR / "server"

DEFAULT_BOT_NAMES = ("RedstoneAgent",)
_MC_COLOR_CODE_RE = re.compile(r"\u00a7.")


# ============================================================================
# 1. Pure-Python Source RCON TCP Client
# ============================================================================

class RconError(RuntimeError):
    pass


class HeadedVerificationRequiredError(RuntimeError):
    """Raised whenever Minecraft verification is requested without a real headed client connected."""


class RconClient:
    """Zero-dependency Minecraft RCON client (RFC Source RCON protocol)."""

    def __init__(self, host: str = "127.0.0.1", port: int = 25575, password: str = "rsforge_rcon", timeout: float = 10.0):
        self.host = host
        self.port = int(port)
        self.password = password
        self.timeout = timeout
        self._sock: Optional[socket.socket] = None
        self._req_id = 0

    def connect(self) -> "RconClient":
        self.close()
        s = socket.create_connection((self.host, self.port), timeout=self.timeout)
        s.settimeout(self.timeout)
        self._sock = s
        resp_id, _ = self._exchange(3, self.password)  # type 3 = LOGIN
        if resp_id == -1:
            self.close()
            raise RconError("RCON authentication failed (wrong password)")
        return self

    def close(self) -> None:
        if self._sock is not None:
            try:
                self._sock.close()
            except Exception:
                pass
            self._sock = None

    def __enter__(self) -> "RconClient":
        return self.connect()

    def __exit__(self, exc_type, exc, tb) -> None:
        self.close()

    def _recv_exact(self, n: int) -> bytes:
        assert self._sock is not None
        buf = bytearray()
        while len(buf) < n:
            chunk = self._sock.recv(n - len(buf))
            if not chunk:
                raise RconError("RCON connection closed unexpectedly")
            buf.extend(chunk)
        return bytes(buf)

    def _exchange(self, pkt_type: int, payload: str) -> Tuple[int, str]:
        assert self._sock is not None
        self._req_id += 1
        rid = self._req_id
        body = payload.encode("utf-8")
        packet = struct.pack("<ii", rid, pkt_type) + body + b"\x00\x00"
        self._sock.sendall(struct.pack("<i", len(packet)) + packet)

        raw_len = self._recv_exact(4)
        (resp_len,) = struct.unpack("<i", raw_len)
        resp_data = self._recv_exact(resp_len)
        resp_id, _resp_type = struct.unpack("<ii", resp_data[:8])
        text = resp_data[8:-2].decode("utf-8", errors="replace")
        return resp_id, text

    def command(self, cmd: str) -> str:
        if self._sock is None:
            self.connect()
        _, text = self._exchange(2, cmd)  # type 2 = EXEC_COMMAND
        return text


# ============================================================================
# 2. Headed Minecraft Client Detection, Launcher & In-Game Camera Director
# ============================================================================

def list_online_players(
    rcon: RconClient,
    exclude: Sequence[str] = DEFAULT_BOT_NAMES,
) -> List[str]:
    """Query `list` via RCON and return real headed Minecraft client usernames currently online."""
    raw = _MC_COLOR_CODE_RE.sub("", rcon.command("list") or "").strip()
    if not raw or ":" not in raw:
        return []
    after_colon = raw.split(":", 1)[1].strip()
    if not after_colon:
        return []
    excluded = {n.lower() for n in exclude}
    players: List[str] = []
    for token in re.split(r"[\s,]+", after_colon):
        name = token.strip()
        if name and name.lower() not in excluded:
            players.append(name)
    return players


def local_connect_addresses(mc_port: int = 25565) -> List[str]:
    """Return local loopback + primary LAN addresses a headed Minecraft client can join."""
    addrs = [f"127.0.0.1:{mc_port}"]
    try:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        try:
            s.connect(("8.8.8.8", 80))
            lan_ip = s.getsockname()[0]
            if lan_ip and lan_ip != "127.0.0.1":
                addrs.append(f"{lan_ip}:{mc_port}")
        finally:
            s.close()
    except Exception:
        pass
    return addrs


def launch_minecraft_launcher() -> Optional[str]:
    """Best-effort opener for the user's installed official Minecraft Launcher (never bypasses auth)."""
    sysname = platform.system()
    try:
        if sysname == "Darwin":
            for app in ("/Applications/Minecraft.app", "/Applications/Prism Launcher.app"):
                if Path(app).exists():
                    subprocess.Popen(["open", "-a", app])
                    return app
        elif sysname == "Windows":
            candidates = [
                Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Minecraft Launcher" / "MinecraftLauncher.exe",
                Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Minecraft Launcher" / "MinecraftLauncher.exe",
                Path(os.environ.get("LOCALAPPDATA", "")) / "Programs" / "PrismLauncher" / "prismlauncher.exe",
            ]
            for exe in candidates:
                if exe.exists():
                    subprocess.Popen([str(exe)])
                    return str(exe)
            # Check Microsoft Store / Xbox App UWP Minecraft Launcher package
            probe = subprocess.run(
                [
                    "powershell",
                    "-NoProfile",
                    "-Command",
                    "(Get-AppxPackage -Name 'Microsoft.4297127D64EC6' -ErrorAction SilentlyContinue).PackageFamilyName",
                ],
                capture_output=True,
                text=True,
                timeout=5,
            )
            pfn = probe.stdout.strip()
            if pfn:
                target = f"shell:AppsFolder\\{pfn}!Minecraft"
                subprocess.Popen(["explorer.exe", target])
                return target
        else:
            for cmd in ("minecraft-launcher", "prismlauncher"):
                found = shutil.which(cmd)
                if found:
                    subprocess.Popen([found])
                    return found
    except Exception:
        return None
    return None


def wait_for_headed_client(
    rcon: RconClient,
    player: Optional[str] = None,
    timeout_s: float = 180.0,
    mc_host: str = "127.0.0.1",
    mc_port: int = 25565,
    exclude: Sequence[str] = DEFAULT_BOT_NAMES,
    poll_s: float = 0.5,
    launch_client: bool = False,
) -> str:
    """Wait for a real headed Minecraft Java client player to connect to the verification server.

    Headless verification is NOT supported. If no real headed player connects within `timeout_s`,
    raises `HeadedVerificationRequiredError`.
    """
    if launch_client:
        launched = launch_minecraft_launcher()
        if launched:
            print(f"[HEADED] Opened Minecraft Launcher: {launched}", file=sys.stderr, flush=True)
        else:
            print("[HEADED] No local Minecraft Launcher detected — join from a machine with Minecraft Java installed.", file=sys.stderr, flush=True)

    def _find_match() -> Optional[str]:
        online = list_online_players(rcon, exclude=exclude)
        if not online:
            return None
        if player:
            for name in online:
                if name.lower() == player.lower():
                    return name
            return None
        return online[0]

    matched = _find_match()
    if matched:
        return matched

    addrs = local_connect_addresses(mc_port)
    if mc_host and f"{mc_host}:{mc_port}" not in addrs:
        addrs.insert(0, f"{mc_host}:{mc_port}")
    addr_str = " or ".join(addrs)
    target_desc = f"player '{player}'" if player else "a headed Minecraft Java client"

    if timeout_s > 0:
        print(
            f"[HEADED] Waiting up to {timeout_s:.0f}s for {target_desc} to join Multiplayer -> Direct Connection -> {addr_str} ...",
            file=sys.stderr,
            flush=True,
        )

    deadline = time.time() + max(0.0, float(timeout_s))
    while time.time() < deadline:
        time.sleep(min(poll_s, max(0.05, deadline - time.time())))
        matched = _find_match()
        if matched:
            print(f"[HEADED] Connected to headed Minecraft client: {matched}", file=sys.stderr, flush=True)
            return matched

    raise HeadedVerificationRequiredError(
        f"Headed Minecraft verification requires a real Minecraft Java client to be connected "
        f"(waiting for {target_desc} timed out after {timeout_s:.0f}s). "
        f"Open Minecraft Java 1.21.4 -> Multiplayer -> Direct Connection -> {addr_str}, then retry."
    )


def assert_headed_client_online(
    rcon: RconClient,
    headed_player: Optional[str],
    exclude: Sequence[str] = DEFAULT_BOT_NAMES,
) -> str:
    """Assert that a real headed Minecraft client (`headed_player`) is connected right now."""
    excluded = {n.lower() for n in exclude}
    if not headed_player or not str(headed_player).strip():
        raise HeadedVerificationRequiredError(
            "Headed verification required: pass `headed_player` (or call `wait_for_headed_client(rcon)` first). "
            "Headless Minecraft verification is disabled."
        )
    wanted = str(headed_player).strip()
    if wanted.lower() in excluded:
        raise HeadedVerificationRequiredError(
            f"'{wanted}' is a non-rendered bot, not a real headed Minecraft client. "
            "Join the server with a real Minecraft Java client window."
        )
    online = list_online_players(rcon, exclude=exclude)
    for name in online:
        if name.lower() == wanted.lower():
            return name
    raise HeadedVerificationRequiredError(
        f"Headed Minecraft player '{wanted}' is not connected to the server "
        f"(real players online: {online or 'none'}). "
        "Connect your headed Minecraft Java client before running verification."
    )


def look_at_yaw_pitch(cam: Tuple[float, float, float], tgt: Tuple[float, float, float]) -> Tuple[float, float]:
    """Compute exact Minecraft yaw (deg, 0=+Z South, -90=+X East) & pitch (deg, +down)."""
    dx = tgt[0] - cam[0]
    dy = tgt[1] - cam[1]
    dz = tgt[2] - cam[2]
    horiz = math.hypot(dx, dz)
    yaw = math.degrees(math.atan2(-dx, dz))
    pitch = math.degrees(-math.atan2(dy, max(1e-6, horiz)))
    return yaw, pitch


def circuit_center_and_radius(
    circuit: Dict[str, Any],
    offset: Tuple[int, int, int],
) -> Tuple[Tuple[float, float, float], float]:
    """Return world-space center (cx, cy, cz) and bounding radius for automatic Spectator framing."""
    blocks = circuit.get("blocks", [])
    if not blocks:
        return (float(offset[0]) + 1.5, float(offset[1]) + 1.0, float(offset[2]) + 1.5), 3.0
    xs = [b["pos"][0] + offset[0] for b in blocks]
    ys = [b["pos"][1] + offset[1] for b in blocks]
    zs = [b["pos"][2] + offset[2] for b in blocks]
    cx = 0.5 * (min(xs) + max(xs)) + 0.5
    cy = 0.5 * (min(ys) + max(ys)) + 0.6
    cz = 0.5 * (min(zs) + max(zs)) + 0.5
    span = math.sqrt((max(xs) - min(xs) + 1) ** 2 + (max(ys) - min(ys) + 1) ** 2 + (max(zs) - min(zs) + 1) ** 2)
    return (cx, cy, cz), max(2.6, 0.5 * span)


def configure_headed_studio(rcon: RconClient, time_of_day: int = 3500) -> None:
    """Apply clean live-viewing studio gamerules for a headed Minecraft client."""
    for cmd in (
        "gamerule sendCommandFeedback false",
        "gamerule commandBlockOutput false",
        "gamerule doDaylightCycle false",
        "gamerule doWeatherCycle false",
        "gamerule doMobSpawning false",
        "gamerule doFireTick false",
        f"time set {int(time_of_day)}",
        "weather clear",
        "tick rate 20",
        "tick unfreeze",
    ):
        rcon.command(cmd)


def prep_lab_pad(
    rcon: RconClient,
    origin: Tuple[int, int, int],
    width: int = 16,
    depth: int = 12,
) -> None:
    """Clear build space and lay a clean polished_andesite + smooth_stone studio pad."""
    ox, oy, oz = origin
    rcon.command(f"fill {ox - 6} {oy} {oz - 6} {ox + width} {oy + 10} {oz + depth} minecraft:air")
    rcon.command(f"fill {ox - 4} {oy - 1} {oz - 4} {ox + width - 2} {oy - 1} {oz + depth - 2} minecraft:polished_andesite")
    rcon.command(f"fill {ox - 3} {oy - 1} {oz - 3} {ox + width - 3} {oy - 1} {oz + depth - 3} minecraft:smooth_stone")


def frame_headed_camera(
    rcon: RconClient,
    player: str,
    circuit: Dict[str, Any],
    offset: Tuple[int, int, int],
    angle_deg: float = 242.0,
    dist_scale: float = 1.75,
    height_scale: float = 0.72,
    set_spectator: bool = True,
) -> Tuple[Tuple[float, float, float], float, float]:
    """Position the headed client's Spectator camera for an unobstructed 3/4 view of `circuit`."""
    if set_spectator:
        rcon.command(f"gamemode spectator {player}")
    center, radius = circuit_center_and_radius(circuit, offset)
    dist = max(4.8, radius * dist_scale)
    height = max(2.0, radius * height_scale)
    ang = math.radians(angle_deg)
    cx = center[0] + dist * math.cos(ang)
    cz = center[2] - dist * math.sin(ang)
    cy = center[1] + height
    yaw, pitch = look_at_yaw_pitch((cx, cy + 1.62, cz), center)
    rcon.command(f"tp {player} {cx:.3f} {cy:.3f} {cz:.3f} {yaw:.2f} {pitch:.2f}")
    return center, dist, height


def orbit_headed_camera(
    rcon: RconClient,
    player: str,
    center: Tuple[float, float, float],
    dist: float,
    height: float,
    duration_s: float,
    angle_start_deg: float = 235.0,
    angle_sweep_deg: float = 18.0,
    hz: float = 15.0,
) -> None:
    """Smoothly glide the real Minecraft client's Spectator camera around `center`."""
    steps = max(1, int(duration_s * hz))
    dt = duration_s / steps
    for i in range(steps):
        frac = i / max(1, steps - 1)
        ang = math.radians(angle_start_deg + angle_sweep_deg * frac)
        cx = center[0] + dist * math.cos(ang)
        cz = center[2] - dist * math.sin(ang)
        cy = center[1] + height
        yaw, pitch = look_at_yaw_pitch((cx, cy + 1.62, cz), center)
        rcon.command(f"tp {player} {cx:.3f} {cy:.3f} {cz:.3f} {yaw:.2f} {pitch:.2f}")
        time.sleep(dt)


def _fit_mc_text(text: str, max_chars: int) -> str:
    """Keep Minecraft HUD strings within safe viewport bounds so text never clips at GUI scale 3-4."""
    s = " ".join(str(text).split())
    if len(s) <= max_chars:
        return s
    return s[: max(1, max_chars - 3)].rstrip() + "..."


def show_title(rcon: RconClient, player: str, title: str, subtitle: str, color: str = "aqua") -> None:
    safe_title = _fit_mc_text(title, 18)
    safe_sub = _fit_mc_text(subtitle, 32)
    rcon.command(f"title {player} times 5 30 8")
    rcon.command(f'title {player} subtitle {json.dumps({"text": safe_sub, "color": "gray"})}')
    rcon.command(f'title {player} title {json.dumps({"text": safe_title, "color": color})}')


def show_actionbar(rcon: RconClient, player: str, text: str, color: str = "green") -> None:
    safe_text = _fit_mc_text(text, 54)
    rcon.command(f'title {player} actionbar {json.dumps({"text": safe_text, "color": color})}')


def start_window_recording(
    out_mp4: Path | str,
    window_title: str = "Minecraft 1.21.4",
    fps: int = 30,
) -> subprocess.Popen[bytes]:
    """Start capturing the real headed Minecraft client window to MP4 via `ffmpeg`."""
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise FileNotFoundError("`ffmpeg` not found on PATH; install ffmpeg to record the Minecraft window.")
    out_path = Path(out_mp4)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    sysname = platform.system()
    if sysname == "Windows":
        cmd = [
            ffmpeg, "-y", "-f", "gdigrab", "-framerate", str(fps),
            "-i", f"title={window_title}",
            "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "veryfast", "-crf", "18",
            str(out_path),
        ]
    elif sysname == "Darwin":
        cmd = [
            ffmpeg, "-y", "-f", "avfoundation", "-framerate", str(fps),
            "-capture_cursor", "0", "-i", "1:none",
            "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "veryfast", "-crf", "18",
            str(out_path),
        ]
    else:
        display = os.environ.get("DISPLAY", ":0.0")
        cmd = [
            ffmpeg, "-y", "-f", "x11grab", "-framerate", str(fps),
            "-i", display,
            "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-preset", "veryfast", "-crf", "18",
            str(out_path),
        ]
    return subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def stop_window_recording(proc: Optional[subprocess.Popen[bytes]]) -> None:
    """Cleanly finalize an `ffmpeg` window recording so the MP4 moov atom is written."""
    if proc is None:
        return
    if proc.poll() is None:
        try:
            if proc.stdin:
                proc.stdin.write(b"q\n")
                proc.stdin.flush()
            proc.wait(timeout=10)
        except Exception:
            proc.terminate()
            try:
                proc.wait(timeout=4)
            except Exception:
                proc.kill()


# ============================================================================
# 3. Optional Mineflayer In-World Actor Helper (Node.js stdio JSON-RPC)
# ============================================================================

class MineflayerBot:
    """Optional in-world actor helper (`minecraft_bridge/bot.js`, Mineflayer 4.x) for physical
    lever clicking (`activate_block`) and live blockstate inspection alongside the headed player."""

    def __init__(self, host: str = "127.0.0.1", port: int = 25565, username: str = "RedstoneAgent", version: str = "1.21.4"):
        self.host = host
        self.port = int(port)
        self.username = username
        self.version = version
        self._proc: Optional[subprocess.Popen[str]] = None
        self._req_id = 0

    def start_and_connect(self) -> Dict[str, Any]:
        bot_js = BRIDGE_DIR / "bot.js"
        if not bot_js.exists():
            raise FileNotFoundError(f"Mineflayer bot script missing: {bot_js}")
        self._proc = subprocess.Popen(
            ["node", str(bot_js)],
            cwd=str(BRIDGE_DIR),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        return self.call(
            "connect",
            {"host": self.host, "port": self.port, "username": self.username, "version": self.version},
        )

    def close(self) -> None:
        if self._proc is not None:
            try:
                self.call("disconnect")
            except Exception:
                pass
            try:
                if self._proc.stdin:
                    self._proc.stdin.close()
                if self._proc.stdout:
                    self._proc.stdout.close()
                if self._proc.stderr:
                    self._proc.stderr.close()
                self._proc.wait(timeout=3)
            except Exception:
                self._proc.kill()
            self._proc = None

    def __enter__(self) -> "MineflayerBot":
        self.start_and_connect()
        return self

    def __exit__(self, exc_type, exc, tb) -> None:
        self.close()

    def call(self, method: str, params: Optional[Dict[str, Any]] = None) -> Any:
        if self._proc is None or self._proc.poll() is not None:
            raise RuntimeError("Mineflayer bot process is not running")
        assert self._proc.stdin is not None and self._proc.stdout is not None
        self._req_id += 1
        req = {"id": self._req_id, "method": method, "params": params or {}}
        self._proc.stdin.write(json.dumps(req) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            err = self._proc.stderr.read() if self._proc.stderr else ""
            raise RuntimeError(f"Mineflayer bot exited unexpectedly: {err}")
        resp = json.loads(line)
        if not resp.get("ok"):
            raise RuntimeError(f"Mineflayer error ({method}): {resp.get('error')}")
        return resp["result"]

    def status(self) -> Dict[str, Any]:
        return self.call("status")

    def block_at(self, pos: Tuple[int, int, int]) -> Dict[str, Any]:
        return self.call("block_at", {"pos": list(pos)})

    def blocks_at(self, positions: Sequence[Tuple[int, int, int]]) -> List[Dict[str, Any]]:
        return self.call("blocks_at", {"positions": [list(p) for p in positions]})

    def activate_block(self, pos: Tuple[int, int, int]) -> Dict[str, Any]:
        return self.call("activate_block", {"pos": list(pos)})

    def entities(self) -> List[Dict[str, Any]]:
        return self.call("entities")


# ============================================================================
# 4. Minecraft Java Dedicated Lab Server Manager (for Headed Client Verification)
# ============================================================================

class MinecraftServer:
    """Manages a local Mojang Java Dedicated Server with RCON so a real headed Minecraft
    Java client can join and visually verify circuits live."""

    def __init__(
        self,
        mc_version: str = "1.21.4",
        server_dir: Path = SERVER_DIR,
        mc_port: int = 25565,
        rcon_port: int = 25575,
        rcon_password: str = "rsforge_rcon",
        xmx: str = "1536M",
    ):
        self.mc_version = mc_version
        self.server_dir = Path(server_dir)
        self.mc_port = int(mc_port)
        self.rcon_port = int(rcon_port)
        self.rcon_password = rcon_password
        self.xmx = xmx
        self._proc: Optional[subprocess.Popen[str]] = None
        self._logs: List[str] = []
        self._ready = threading.Event()
        self._rcon_ready = threading.Event()
        self._reader_thread: Optional[threading.Thread] = None

    def start(self, timeout: float = 90.0) -> RconClient:
        jar = self.server_dir / f"server-{self.mc_version}.jar"
        if not jar.exists():
            raise FileNotFoundError(
                f"Server jar not found at {jar}. Run `python minecraft_bridge/setup_server.py {self.mc_version}` first."
            )

        self._ready.clear()
        self._rcon_ready.clear()
        self._logs.clear()

        self._proc = subprocess.Popen(
            ["java", f"-Xmx{self.xmx}", "-Xms512M", "-jar", str(jar), "--nogui"],
            cwd=str(self.server_dir),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
            bufsize=1,
        )

        def _read_stdout():
            assert self._proc is not None and self._proc.stdout is not None
            for line in self._proc.stdout:
                line = line.rstrip("\r\n")
                self._logs.append(line)
                if "Done (" in line:
                    self._ready.set()
                if "RCON running on" in line:
                    self._rcon_ready.set()

        self._reader_thread = threading.Thread(target=_read_stdout, daemon=True)
        self._reader_thread.start()

        deadline = time.time() + timeout
        while time.time() < deadline:
            if self._proc.poll() is not None:
                tail = "\n".join(self._logs[-25:])
                raise RuntimeError(f"Minecraft server exited prematurely (code {self._proc.returncode}):\n{tail}")
            if self._ready.is_set() and self._rcon_ready.is_set():
                break
            time.sleep(0.25)

        if not self._ready.is_set():
            tail = "\n".join(self._logs[-25:])
            self.stop()
            raise TimeoutError(f"Minecraft server timed out after {timeout}s:\n{tail}")

        # Connect RCON and configure clean flat Redstone Lab gamerules
        rcon = RconClient("127.0.0.1", self.rcon_port, self.rcon_password).connect()
        configure_headed_studio(rcon, time_of_day=3500)
        rcon.command("forceload add -2 -2 2 2")
        return rcon

    def stop(self) -> None:
        if self._proc is None:
            return
        if self._proc.poll() is None:
            try:
                if self._proc.stdin:
                    self._proc.stdin.write("stop\n")
                    self._proc.stdin.flush()
                self._proc.wait(timeout=15)
            except Exception:
                self._proc.kill()
        try:
            if self._proc.stdin:
                self._proc.stdin.close()
            if self._proc.stdout:
                self._proc.stdout.close()
        except Exception:
            pass
        self._proc = None

    def recent_logs(self, n: int = 20) -> List[str]:
        return self._logs[-n:]


# ============================================================================
# 5. Circuit Deployment, Input Control & Live Ground-Truth Reading
# ============================================================================

def _lectern_setblock_spec(signal: int) -> str:
    """Exact Minecraft Java 1.21.4 Lectern NBT producing exact comparator signal 0..15!"""
    sig = max(0, min(15, int(signal)))
    if sig == 0:
        return "minecraft:lectern[facing=north,has_book=false,powered=false]"
    pages = ",".join(f'{{raw:"{i}"}}' for i in range(1, 16))
    page_idx = sig - 1
    return (
        'minecraft:lectern[facing=north,has_book=true,powered=false]'
        '{Book:{id:"minecraft:writable_book",count:1,components:{"minecraft:writable_book_content":'
        f'{{pages:[{pages}]}}}}}},Page:{page_idx}}}'
    )


def _turn_lectern_page(rcon: RconClient, pos: Tuple[int, int, int], signal: int) -> None:
    """Turn to another page and back, as a player can. `/setblock` does not tell a comparator that reads the lectern
    through a solid block about its page; turning the page does."""
    page = min(15, int(signal)) - 1
    if page >= 0:
        for to in (0 if page else 1, page):
            rcon.command(f"data merge block {pos[0]} {pos[1]} {pos[2]} {{Page:{to}}}")


DIR_OFFSETS: Dict[str, Tuple[int, int, int]] = {
    "north": (0, 0, -1),
    "south": (0, 0, 1),
    "east": (1, 0, 0),
    "west": (-1, 0, 0),
    "up": (0, 1, 0),
    "down": (0, -1, 0),
}

PLAIN_SOLID_TYPES = {
    "solid", "stone", "smooth_stone", "cobblestone", "deepslate",
    "oak_planks", "bricks", "sandstone", "quartz_block", "iron_block",
    "gold_block", "diamond_block", "obsidian",
}


def _block_to_live_setblock(blk: Dict[str, Any], by_pos: Optional[Dict[Tuple[int, int, int], Dict[str, Any]]] = None) -> str:
    t = blk.get("type", "air")
    if t == "lectern" or (t == "container" and blk.get("kind") == "lectern"):
        return _lectern_setblock_spec(int(blk.get("signal", 0)))
    return to_minecraft_blockstate(blk, by_pos=by_pos)


def deploy_circuit(
    rcon: RconClient,
    circuit: Dict[str, Any],
    origin: Tuple[int, int, int] = (0, -59, 0),
    clear_margin: int = 3,
) -> Tuple[int, int, int]:
    """Clear pad and place every block of `circuit` in real Minecraft (structural blocks first!).
    Returns the coordinate offset `(dx, dy, dz)` mapping circuit coords -> world coords."""
    blocks = circuit.get("blocks", [])
    if not blocks:
        return origin

    xs = [b["pos"][0] for b in blocks]
    ys = [b["pos"][1] for b in blocks]
    zs = [b["pos"][2] for b in blocks]
    min_x, max_x = min(xs), max(xs)
    min_y, max_y = min(ys), max(ys)
    min_z, max_z = min(zs), max(zs)

    ox, oy, oz = origin
    dx, dy, dz = ox - min_x, oy - min_y, oz - min_z
    by_pos = blocks_by_pos(blocks)

    # Clear build volume cleanly (air) and flush 2 ticks so any pending BlockEvents
    # (e.g., an extended piston retract scheduled by clearing a prior circuit's lever)
    # expire BEFORE the new circuit's blocks are placed!
    rcon.command(
        f"fill {ox - clear_margin} {oy} {oz - clear_margin} "
        f"{ox + (max_x - min_x) + clear_margin} {oy + (max_y - min_y) + clear_margin + 2} {oz + (max_z - min_z) + clear_margin} minecraft:air"
    )
    tick_step_and_sync(rcon, 2, wait_s=0.01)
    # Lay a clean smooth_stone safety sub-floor directly beneath `oy`
    rcon.command(
        f"fill {ox - clear_margin} {oy - 1} {oz - clear_margin} "
        f"{ox + (max_x - min_x) + clear_margin} {oy - 1} {oz + (max_z - min_z) + clear_margin} minecraft:smooth_stone"
    )

    # 4-pass placement so Vanilla `/setblock` wakes up every Repeater & Comparator
    # cleanly in a SINGLE rising edge (never double-toggling adjacent Copper Bulbs)
    # AND Observers placed LAST never fire spurious construction-order pulses!
    source_attachments = {"torch", "lever", "button"}

    def _is_static_source(b: Dict[str, Any]) -> bool:
        bt = b.get("type")
        return bt == "redstone_block" or bt == "lectern" or (bt == "container" and b.get("kind") == "lectern")

    dep_positions = {tuple(b["pos"]) for b in blocks if b.get("type") in DEPENDENT_TYPES}
    attached_to_pos = set()
    for b in blocks:
        if b.get("type") in DEPENDENT_TYPES:
            bx, by, bz = b["pos"]
            att = b.get("attached", "down")
            adx, ady, adz = DIR_OFFSETS.get(att, (0, -1, 0))
            attached_to_pos.add((bx + adx, by + ady, bz + adz))

    observers = [b for b in blocks if b.get("type") == "observer"]
    static_sources = [b for b in blocks if _is_static_source(b)]
    pass1_blocks = [
        b for b in blocks
        if b.get("type") not in DEPENDENT_TYPES and not _is_static_source(b) and b.get("type") != "observer"
    ]
    pass2 = [b for b in blocks if b.get("type") in DEPENDENT_TYPES and b.get("type") not in source_attachments]
    pass3 = [b for b in blocks if b.get("type") in source_attachments] + static_sources

    # Pass 1: Structural blocks + inert `obsidian` placeholders for deferred blocks supporting dependent blocks
    for b in sorted(pass1_blocks, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
        x, y, z = b["pos"]
        rcon.command(f"setblock {x + dx} {y + dy} {z + dz} {_block_to_live_setblock(b, by_pos)} replace")
    for b in sorted(static_sources + observers, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
        p = tuple(b["pos"])
        if p in attached_to_pos or (p[0], p[1] + 1, p[2]) in dep_positions:
            rcon.command(f"setblock {p[0] + dx} {p[1] + dy} {p[2] + dz} minecraft:obsidian replace")

    # Pass 2: Passive dependent blocks (dust, repeaters, comparators, rails, plates)
    for b in sorted(pass2, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
        x, y, z = b["pos"]
        rcon.command(f"setblock {x + dx} {y + dy} {z + dz} {_block_to_live_setblock(b, by_pos)} replace")

    # Pass 3: Active signal sources (torches, levers, buttons, redstone_blocks, lecterns) — placed ONCE!
    for b in sorted(pass3, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
        x, y, z = b["pos"]
        rcon.command(f"setblock {x + dx} {y + dy} {z + dz} {_block_to_live_setblock(b, by_pos)} replace")

    for b in static_sources:
        if b.get("type") != "redstone_block":
            x, y, z = b["pos"]
            _turn_lectern_page(rcon, (x + dx, y + dy, z + dz), int(b.get("signal", 0)))

    # Pass 4: Observers placed LAST using Mojang's `powered=true` silent-clear trick
    for b in sorted(observers, key=lambda item: (item["pos"][1], item["pos"][2], item["pos"][0])):
        x, y, z = b["pos"]
        silent_obs = dict(b, powered=True) if not b.get("powered", False) else b
        rcon.command(f"setblock {x + dx} {y + dy} {z + dz} {_block_to_live_setblock(silent_obs)} replace")

    return (dx, dy, dz)


def set_live_input(
    rcon: RconClient,
    circuit: Dict[str, Any],
    offset: Tuple[int, int, int],
    port_name: str,
    value: int,
) -> None:
    """Set a named input port on the live Minecraft server (Lever, Lectern, or RedstoneBlock)."""
    port = next((p for p in circuit.get("inputs", []) if p["name"] == port_name), None)
    if port is None:
        raise ValueError(f"Unknown input port '{port_name}'")
    px, py, pz = port["pos"]
    wx, wy, wz = px + offset[0], py + offset[1], pz + offset[2]

    orig = next((b for b in circuit.get("blocks", []) if b["pos"] == [px, py, pz]), None)
    if orig and orig.get("type") == "lever":
        blk = dict(orig, powered=bool(value > 0))
        rcon.command(f"setblock {wx} {wy} {wz} {to_minecraft_blockstate(blk)} replace")
        # Trigger exact 6-neighbor update on attached solid block (matching player right-click LeverBlock.pull())
        att = orig.get("attached", "down")
        adx, ady, adz = DIR_OFFSETS.get(att, (0, -1, 0))
        ap = [px + adx, py + ady, pz + adz]
        att_blk = next((b for b in circuit.get("blocks", []) if b["pos"] == ap), None)
        if att_blk is not None:
            at = att_blk.get("type", "")
            if at in PLAIN_SOLID_TYPES or at.endswith("_wool") or at.endswith("_concrete"):
                orig_state = to_minecraft_blockstate(att_blk)
                pulse_state = "minecraft:cobblestone" if orig_state == "minecraft:stone" else "minecraft:stone"
                ax, ay, az = ap[0] + offset[0], ap[1] + offset[1], ap[2] + offset[2]
                rcon.command(f"setblock {ax} {ay} {az} {pulse_state} replace")
                rcon.command(f"setblock {ax} {ay} {az} {orig_state} replace")
    elif port.get("kind") == "analog" or (orig and (orig.get("type") == "lectern" or orig.get("kind") == "lectern")):
        rcon.command(f"setblock {wx} {wy} {wz} minecraft:air replace")
        rcon.command(f"setblock {wx} {wy} {wz} {_lectern_setblock_spec(value)} replace")
        _turn_lectern_page(rcon, (wx, wy, wz), value)
    elif port.get("kind") == "block_state":
        rcon.command(f"setblock {wx} {wy} {wz} {'minecraft:redstone_block' if value > 0 else 'minecraft:air'} replace")
    else:
        rcon.command(f"setblock {wx} {wy} {wz} minecraft:lever[face=floor,facing=north,powered={'true' if value > 0 else 'false'}] replace")


def read_live_output(
    bot: Optional[MineflayerBot],
    rcon: RconClient,
    circuit: Dict[str, Any],
    offset: Tuple[int, int, int],
    port_name: str,
) -> int:
    """Read exact output value from live Minecraft via Mineflayer `bot.blockAt()` (or RCON `/execute if block`)."""
    port = next((p for p in circuit.get("outputs", []) if p["name"] == port_name), None)
    if port is None:
        raise ValueError(f"Unknown output port '{port_name}'")
    px, py, pz = port["pos"]
    wx, wy, wz = px + offset[0], py + offset[1], pz + offset[2]
    kind = port.get("kind", "digital")

    if bot is not None:
        info = bot.block_at((wx, wy, wz))
        if info.get("loaded"):
            name = info.get("name") or "air"
            props = info.get("properties") or {}
            if kind == "block_state":
                if name not in ("air", "cave_air", "void_air"):
                    return 1
                res = rcon.command(f"execute if block {wx} {wy} {wz} minecraft:air")
                return 0 if "passed" in res.lower() else 1
            if kind == "analog":
                if "power" in props:
                    return int(props["power"])
                if props.get("lit") in (True, "true") or props.get("powered") in (True, "true"):
                    return 15
                return 0
            if "power" in props:
                return 1 if int(props["power"]) > 0 else 0
            if props.get("lit") in (True, "true") or props.get("powered") in (True, "true") or props.get("extended") in (True, "true"):
                return 1
            if name == "redstone_block":
                return 1
            return 0

    if kind == "block_state":
        res = rcon.command(f"execute if block {wx} {wy} {wz} minecraft:air")
        return 0 if "passed" in res.lower() else 1
    placed = next((b for b in circuit.get("blocks", []) if b["pos"] == [px, py, pz]), None)
    name = to_minecraft_blockstate(placed).split("[")[0] if placed else "minecraft:redstone_wire"
    at = f"execute if block {wx} {wy} {wz} {name}"
    on = 15 if kind == "analog" else 1
    if name == "minecraft:redstone_block":
        return on if "passed" in rcon.command(at).lower() else 0
    # A block without the property in question is an error message, not "Test failed".
    off = rcon.command(f"{at}[power=0]").lower()
    if "passed" in off:
        return 0
    if "failed" in off:
        return next((min(p, on) for p in range(15, 0, -1) if "passed" in rcon.command(f"{at}[power={p}]").lower()), 0)
    return on if any("passed" in rcon.command(f"{at}[{flag}=true]").lower() for flag in ("lit", "powered", "extended")) else 0


def game_time(rcon: RconClient) -> int:
    """Ticks the world has run so far."""
    found = re.search(r"-?\d+", rcon.command("time query gametime"))
    if found is None:
        raise RconError("the server did not answer `time query gametime`")
    return int(found.group())


def tick_step_and_sync(rcon: RconClient, ticks: int, wait_s: float = 0.04) -> None:
    """Advance a frozen vanilla 1.21.4 server by exactly `ticks`, or sleep that long if it is not frozen.

    Waits on the game clock: `tick query` says "frozen" also while steps are still running.
    """
    if ticks <= 0:
        return
    goal = game_time(rcon) + int(ticks)
    resp = rcon.command(f"tick step {int(ticks)}").lower()
    if "stepping" not in resp:
        time.sleep(max(wait_s, ticks * 0.055))
        return
    deadline = time.perf_counter() + 30 + ticks * 0.06
    while True:
        now = game_time(rcon)
        if now >= goal:
            break
        if time.perf_counter() > deadline:
            raise RconError(f"the server stopped at game time {now}, {goal - now} ticks early")
        if goal - now > 20:
            time.sleep(0.005)
    if now != goal:
        raise RconError(f"the server ran to game time {now}, {now - goal} ticks too far")
    if wait_s > 0:
        time.sleep(wait_s)


# ============================================================================
# 6. Headed Differential Ground-Truth Verification: Rust vs. Live Minecraft 1.21.4
# ============================================================================

def differential_verify_truth_table(
    engine: RedstoneEngine,
    rcon: RconClient,
    bot: Optional[MineflayerBot],
    circuit: Dict[str, Any],
    spec: str,
    origin: Tuple[int, int, int] = (0, -59, 0),
    settle_ticks: int = 20,
    analog_values: Optional[Sequence[int]] = None,
    headed_player: Optional[str] = None,
    dwell_s: float = 0.45,
    auto_camera: bool = True,
    show_hud: bool = True,
) -> Dict[str, Any]:
    """Formally cross-verify `circuit` in Rust RedstoneForge AND a live **headed** Minecraft
    Java 1.21.4 session. Requires `headed_player` to be online in a real Minecraft client!"""
    player = assert_headed_client_online(rcon, headed_player)

    rs_report = engine.verify_truth_table(
        circuit,
        spec=spec,
        settle_ticks=settle_ticks,
        analog_values=analog_values,
    )

    inputs = circuit.get("inputs", [])
    outputs = circuit.get("outputs", [])
    domains: List[Tuple[str, List[int]]] = []
    for inp in inputs:
        if inp.get("kind") == "analog":
            vals = list(analog_values) if analog_values is not None else [0, 5, 10, 15]
        else:
            vals = [0, 1]
        domains.append((inp["name"], vals))

    combos: List[Dict[str, int]] = [{}]
    for name, vals in domains:
        combos = [dict(c, **{name: v}) for c in combos for v in vals]

    # Freeze cleanly during 4-pass paste so every block lands on the exact same tick
    rcon.command("tick rate 200")
    rcon.command("tick freeze")
    time.sleep(0.03)
    offset = deploy_circuit(rcon, circuit, origin=origin)
    tick_step_and_sync(rcon, settle_ticks, wait_s=0.04)

    cname = circuit.get("name", "unnamed")
    if auto_camera:
        frame_headed_camera(rcon, player, circuit, offset)
    if show_hud:
        show_title(rcon, player, cname.replace("_", " ")[:18], f"Spec: {spec}", "aqua")

    if dwell_s > 0:
        # Unfreeze at 20 TPS so the headed Minecraft client smoothly animates levers, dust & pistons!
        rcon.command("tick rate 20")
        rcon.command("tick unfreeze")
        time.sleep(min(0.4, dwell_s))

    comparisons: List[Dict[str, Any]] = []
    agreements = 0

    try:
        for idx, vec in enumerate(combos, 1):
            rs_sim = engine.simulate(circuit, ticks=settle_ticks, inputs=vec)
            rs_outs = rs_sim["outputs"]

            for k, v in vec.items():
                set_live_input(rcon, circuit, offset, k, v)

            if dwell_s > 0:
                time.sleep(max(dwell_s, settle_ticks * 0.055))
            else:
                tick_step_and_sync(rcon, settle_ticks, wait_s=0.04)

            mc_outs = {
                p["name"]: read_live_output(bot, rcon, circuit, offset, p["name"])
                for p in outputs
            }

            agreed = all(int(rs_outs.get(k, 0)) == int(mc_outs.get(k, 0)) for k in mc_outs)
            if agreed:
                agreements += 1
            comparisons.append({
                "inputs": vec,
                "rsforge": rs_outs,
                "minecraft_1_21_4": mc_outs,
                "agreed": agreed,
            })

            if show_hud:
                in_s = " ".join(f"{k}={v}" for k, v in vec.items()) or "static"
                rs_s = " ".join(f"{k}={rs_outs.get(k, 0)}" for k in mc_outs)
                mc_s = " ".join(f"{k}={mc_outs[k]}" for k in mc_outs)
                tag = "MATCH" if agreed else "DIFF"
                show_actionbar(
                    rcon,
                    player,
                    f"[{idx}/{len(combos)}] {in_s} | Rust {rs_s} | MC {mc_s} | {tag}",
                    "green" if agreed else "red",
                )
                if dwell_s > 0:
                    time.sleep(min(0.25, dwell_s * 0.5))
    finally:
        rcon.command("tick rate 20")
        rcon.command("tick unfreeze")

    total = len(comparisons)
    return {
        "verification_mode": "headed",
        "headed_player": player,
        "circuit": cname,
        "spec": spec,
        "rsforge_verified": bool(rs_report["verified"]),
        "vectors_tested": total,
        "agreements": agreements,
        "agreement_rate": round(agreements / max(1, total), 4),
        "ground_truth_match": agreements == total and bool(rs_report["verified"]),
        "comparisons": comparisons,
    }


def differential_verify_pulse_tff(
    engine: RedstoneEngine,
    rcon: RconClient,
    bot: Optional[MineflayerBot],
    circuit: Dict[str, Any],
    pulse_port: str,
    pulse_gt: int,
    output_port: str = "Q",
    origin: Tuple[int, int, int] = (0, -59, 0),
    settle_ticks: int = 16,
    headed_player: Optional[str] = None,
    dwell_s: float = 0.6,
    auto_camera: bool = True,
    show_hud: bool = True,
) -> Dict[str, Any]:
    """Headed differential test for sequential T-Flip-Flops (Copper Bulb & 2-GT Sticky Piston
    Block Spitting) comparing Rust RedstoneForge vs. Live Headed Minecraft 1.21.4 across 3 pulses!"""
    player = assert_headed_client_online(rcon, headed_player)

    rcon.command("tick rate 200")
    rcon.command("tick freeze")
    time.sleep(0.03)
    offset = deploy_circuit(rcon, circuit, origin=origin)
    tick_step_and_sync(rcon, settle_ticks, wait_s=0.04)

    cname = circuit.get("name", "tff")
    if auto_camera:
        frame_headed_camera(rcon, player, circuit, offset)
    if show_hud:
        show_title(rcon, player, cname.replace("_", " ")[:18], f"{pulse_gt}-GT Pulse Test", "gold")

    sess = engine.sim_open(circuit, settle_ticks=settle_ticks)
    sid = int(sess["session_id"])

    steps_log = []
    agreements = 0
    try:
        if dwell_s > 0:
            rcon.command("tick rate 20")
            rcon.command("tick unfreeze")
            time.sleep(min(0.45, dwell_s))

        rs_q0 = int(sess["outputs"].get(output_port, 0))
        mc_q0 = read_live_output(bot, rcon, circuit, offset, output_port)
        ok0 = rs_q0 == mc_q0
        agreements += int(ok0)
        steps_log.append({"step": "init", "rsforge": rs_q0, "minecraft_1_21_4": mc_q0, "agreed": ok0})
        if show_hud:
            show_actionbar(
                rcon,
                player,
                f"{cname} init | Rust {output_port}={rs_q0} | MC {output_port}={mc_q0} | {'MATCH' if ok0 else 'DIFF'}",
                "green" if ok0 else "red",
            )

        for p_idx in range(1, 4):
            engine.sim_step(sid, inputs={pulse_port: 1}, ticks=pulse_gt)
            rs_off = engine.sim_step(sid, inputs={pulse_port: 0}, ticks=settle_ticks)
            rs_q = int(rs_off["outputs"].get(output_port, 0))

            # Briefly freeze for exact `pulse_gt` determinism (critical for 2-GT sticky piston block spit!),
            # then unfreeze at 20 TPS during `dwell_s` so the headed client renders the live animation!
            rcon.command("tick freeze")
            set_live_input(rcon, circuit, offset, pulse_port, 1)
            tick_step_and_sync(rcon, pulse_gt, wait_s=0.03)
            set_live_input(rcon, circuit, offset, pulse_port, 0)
            if dwell_s > 0:
                rcon.command("tick rate 20")
                rcon.command("tick unfreeze")
                time.sleep(max(dwell_s, settle_ticks * 0.055))
            else:
                tick_step_and_sync(rcon, settle_ticks, wait_s=0.05)

            mc_q = read_live_output(bot, rcon, circuit, offset, output_port)

            ok = rs_q == mc_q
            agreements += int(ok)
            steps_log.append({
                "step": f"pulse_{p_idx} ({pulse_gt} GT)",
                "rsforge": rs_q,
                "minecraft_1_21_4": mc_q,
                "agreed": ok,
            })
            if show_hud:
                show_actionbar(
                    rcon,
                    player,
                    f"Pulse #{p_idx} ({pulse_gt}GT) | Rust {output_port}={rs_q} | MC {output_port}={mc_q} | {'MATCH' if ok else 'DIFF'}",
                    "green" if ok else "red",
                )
    finally:
        engine.sim_close(sid)
        rcon.command("tick rate 20")
        rcon.command("tick unfreeze")

    return {
        "verification_mode": "headed",
        "headed_player": player,
        "circuit": cname,
        "pulse_gt": pulse_gt,
        "agreements": agreements,
        "total_checks": len(steps_log),
        "ground_truth_match": agreements == len(steps_log),
        "steps": steps_log,
    }
