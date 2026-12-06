"""Download official Mojang Minecraft Java Dedicated Server jar & configure the headed Redstone lab."""

from __future__ import annotations
import hashlib
import json
import sys
import time
import urllib.request
from pathlib import Path

MANIFEST_URL = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
DEFAULT_VERSION = "1.21.4"


def _retry(fn, attempts: int = 5):
    last_err = None
    for i in range(attempts):
        try:
            return fn()
        except Exception as e:
            last_err = e
            if i + 1 < attempts:
                time.sleep(1.0 * (i + 1))
    raise last_err


def fetch_json(url: str) -> dict:
    def _do():
        req = urllib.request.Request(url, headers={"User-Agent": "RedstoneForge/0.2"})
        with urllib.request.urlopen(req, timeout=30) as resp:
            return json.loads(resp.read().decode("utf-8"))
    return _retry(_do)


def setup_server(
    server_dir: Path,
    mc_version: str = DEFAULT_VERSION,
    accept_eula: bool = True,
    rcon_port: int = 25575,
    mc_port: int = 25565,
    rcon_password: str = "rsforge_rcon",
) -> Path:
    server_dir.mkdir(parents=True, exist_ok=True)
    jar_path = server_dir / f"server-{mc_version}.jar"

    if not jar_path.exists():
        print(f"[setup] Fetching Mojang manifest for Minecraft Java {mc_version}...")
        manifest = fetch_json(MANIFEST_URL)
        ver_entry = next((v for v in manifest["versions"] if v["id"] == mc_version), None)
        if ver_entry is None:
            raise RuntimeError(f"Minecraft version {mc_version} not found in Mojang manifest")
        ver_meta = fetch_json(ver_entry["url"])
        srv_dl = ver_meta["downloads"]["server"]
        dl_url = srv_dl["url"]
        expected_sha1 = srv_dl["sha1"]
        size_mb = srv_dl["size"] / (1024 * 1024)
        print(f"[setup] Downloading official Mojang server {mc_version} ({size_mb:.1f} MB)...")
        tmp = jar_path.with_suffix(".tmp")
        _retry(lambda: urllib.request.urlretrieve(dl_url, tmp))
        actual_sha1 = hashlib.sha1(tmp.read_bytes()).hexdigest()
        if actual_sha1 != expected_sha1:
            tmp.unlink(missing_ok=True)
            raise RuntimeError(f"SHA-1 mismatch: expected {expected_sha1}, got {actual_sha1}")
        tmp.replace(jar_path)
        print(f"[setup] Verified SHA-1 {actual_sha1[:12]}... -> {jar_path.name}")
    else:
        print(f"[setup] Using existing {jar_path.name}")

    # Write eula.txt
    (server_dir / "eula.txt").write_text(
        f"# Agreed by user for local RedstoneForge headed verification lab\neula={'true' if accept_eula else 'false'}\n",
        encoding="utf-8",
    )

    # Flat, clean Redstone Ready world with RCON enabled and joinable by local/LAN headed Minecraft clients
    props = "\n".join([
        "accepts-transfers=false",
        "allow-flight=true",
        "allow-nether=false",
        "difficulty=peaceful",
        "enable-command-block=true",
        "enable-rcon=true",
        "enforce-secure-profile=false",
        "force-gamemode=true",
        "gamemode=creative",
        "generate-structures=false",
        "generator-settings={\"layers\"\\:[{\"block\"\\:\"minecraft\\:bedrock\",\"height\"\\:1},{\"block\"\\:\"minecraft\\:smooth_stone\",\"height\"\\:3}],\"biome\"\\:\"minecraft\\:plains\"}",
        "level-name=redstone_lab",
        "level-type=minecraft\\:flat",
        "max-players=8",
        "motd=RedstoneForge Headed Verification Lab",
        "online-mode=false",
        "pvp=false",
        f"rcon.password={rcon_password}",
        f"rcon.port={rcon_port}",
        "server-ip=",
        f"server-port={mc_port}",
        "simulation-distance=4",
        "spawn-animals=false",
        "spawn-monsters=false",
        "spawn-npcs=false",
        "spawn-protection=0",
        "view-distance=6",
    ]) + "\n"
    (server_dir / "server.properties").write_text(props, encoding="utf-8")
    print(f"[setup] Configured headed lab server in {server_dir} (MC:{mc_port}, RCON:{rcon_port})")
    return jar_path


if __name__ == "__main__":
    ver = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_VERSION
    base = Path(__file__).resolve().parent / "server"
    setup_server(base, mc_version=ver, accept_eula=True)
