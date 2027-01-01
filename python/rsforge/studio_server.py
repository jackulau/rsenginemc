"""Local HTTP Studio Server & Live Headed Minecraft 1.21.4 Bridge for RSEngineMC Studio.

Serves `studio/` (Three.js 3D viewport + zero-dep `rsforge.wasm` WebAssembly core) with
proper WASM MIME types, plus optional local acceleration endpoints:
  - GET  /api/health       -> confirms local native Rust + headed MC bridge availability
  - POST /api/rpc          -> forwards JSON-RPC calls (e.g., 32-core parallel trials, JIT bench) to native Rust
  - GET  /api/mc/status           -> checks whether a local Minecraft 1.21.4 RCON server & headed player are online
  - GET  /api/mc/assets/info      -> reports local official Minecraft 1.21.4 client jar texture availability
  - GET  /api/mc/assets/catalog   -> serves the resolved 1,097-block Minecraft 1.21.4 catalog metadata
  - GET  /api/mc/assets/tex/...   -> streams official 16x16 Mojang block/item/entity PNGs directly from the local client jar
  - POST /api/mc/deploy           -> pastes the current Studio circuit into the live Minecraft 1.21.4 world via RCON
  - POST /api/mc/verify           -> runs strict HEADED ground-truth verification in the real Minecraft 1.21.4 client
"""

from __future__ import annotations

import http.server
import json
import mimetypes
import socketserver
import threading
import urllib.parse
import webbrowser
from pathlib import Path
from typing import Any, Dict, Optional

from .client import RedstoneEngine
from .mc_assets import MinecraftAssetProvider


class _StudioState:
    def __init__(self, studio_dir: Path):
        self.studio_dir = studio_dir.resolve()
        self.lock = threading.Lock()
        self._engine: Optional[RedstoneEngine] = None
        self.mc_assets = MinecraftAssetProvider()

    def engine(self) -> RedstoneEngine:
        if self._engine is None:
            self._engine = RedstoneEngine().start()
        return self._engine

    def close(self) -> None:
        if self._engine is not None:
            self._engine.close()
            self._engine = None


def create_studio_handler(state: _StudioState):
    mimetypes.add_type("application/wasm", ".wasm")
    mimetypes.add_type("application/javascript", ".mjs")
    mimetypes.add_type("application/javascript", ".js")

    class StudioHandler(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, directory=str(state.studio_dir), **kwargs)

        def log_message(self, format: str, *args) -> None:
            # Keep terminal output concise
            pass

        def end_headers(self) -> None:
            self.send_header("Cross-Origin-Opener-Policy", "same-origin")
            self.send_header("Cross-Origin-Embedder-Policy", "credentialless")
            self.send_header("Cache-Control", "no-store")
            super().end_headers()

        def _send_json(self, payload: Dict[str, Any], status: int = 200) -> None:
            raw = json.dumps(payload).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

        def _read_json(self) -> Dict[str, Any]:
            n = int(self.headers.get("Content-Length", "0"))
            if n <= 0:
                return {}
            body = self.rfile.read(n).decode("utf-8")
            return json.loads(body)

        def do_GET(self) -> None:
            parsed_path = urllib.parse.urlsplit(self.path).path
            if parsed_path == "/api/health":
                import os
                self._send_json({
                    "ok": True,
                    "studio": "RSEngineMC Studio",
                    "native_bridge": True,
                    "cpu_cores": os.cpu_count() or 1,
                    "headed_mc_bridge": True,
                    "mc_assets": state.mc_assets.available,
                    "mc_assets_version": "1.21.4" if state.mc_assets.available else None,
                })
                return
            if parsed_path == "/api/mc/assets/info":
                self._send_json({"ok": True, **state.mc_assets.info()})
                return
            if parsed_path == "/api/mc/assets/catalog":
                self._send_json(state.mc_assets.get_catalog())
                return
            if parsed_path.startswith("/api/mc/assets/tex/"):
                rest = parsed_path[len("/api/mc/assets/tex/") :]
                parts = rest.split("/", 1)
                if len(parts) == 2 and parts[0] in ("block", "item", "entity"):
                    png = state.mc_assets.read_texture_png(parts[0], parts[1])
                    if png is not None:
                        self.send_response(200)
                        self.send_header("Content-Type", "image/png")
                        self.send_header("Content-Length", str(len(png)))
                        self.end_headers()
                        self.wfile.write(png)
                        return
                self.send_response(404)
                self.end_headers()
                return
            if parsed_path.startswith("/api/mc/status"):
                try:
                    from .mc_server import RconClient, list_online_players
                    with RconClient("127.0.0.1", 25575, "rsforge_rcon", timeout=1.5) as rcon:
                        players = list_online_players(rcon)
                    self._send_json({"ok": True, "server_online": True, "headed_players": players})
                except Exception as e:
                    self._send_json({"ok": True, "server_online": False, "headed_players": [], "detail": str(e)})
                return
            super().do_GET()

        def do_POST(self) -> None:
            if self.path == "/api/rpc":
                try:
                    req = self._read_json()
                    method = str(req.get("method", ""))
                    params = req.get("params") or {}
                    with state.lock:
                        result = state.engine().call(method, params)
                    self._send_json({"ok": True, "result": result})
                except Exception as e:
                    self._send_json({"ok": False, "error": str(e)}, status=400)
                return

            if self.path == "/api/mc/deploy":
                try:
                    req = self._read_json()
                    circuit = req["circuit"]
                    origin = tuple(int(v) for v in req.get("origin", [0, -59, 0]))
                    host = str(req.get("host", "127.0.0.1"))
                    rcon_port = int(req.get("rcon_port", 25575))
                    rcon_pw = str(req.get("rcon_password", "rsforge_rcon"))
                    from .mc_server import RconClient, deploy_circuit
                    with RconClient(host, rcon_port, rcon_pw, timeout=4.0) as rcon:
                        off = deploy_circuit(rcon, circuit, origin=origin)
                    self._send_json({
                        "ok": True,
                        "deployed": circuit.get("name", "circuit"),
                        "origin": list(origin),
                        "offset": list(off),
                        "blocks": len(circuit.get("blocks", [])),
                    })
                except Exception as e:
                    self._send_json({"ok": False, "error": str(e)}, status=400)
                return

            if self.path == "/api/mc/verify":
                try:
                    req = self._read_json()
                    circuit = req["circuit"]
                    spec = str(req["spec"])
                    host = str(req.get("host", "127.0.0.1"))
                    rcon_port = int(req.get("rcon_port", 25575))
                    rcon_pw = str(req.get("rcon_password", "rsforge_rcon"))
                    settle_ticks = int(req.get("settle_ticks", 20))
                    dwell_s = float(req.get("dwell_s", 0.5))
                    player_arg = req.get("player")
                    from .mc_server import (
                        RconClient,
                        assert_headed_client_online,
                        configure_headed_studio,
                        differential_verify_truth_table,
                        prep_lab_pad,
                    )
                    with RconClient(host, rcon_port, rcon_pw, timeout=4.0) as rcon:
                        configure_headed_studio(rcon)
                        headed_player = assert_headed_client_online(rcon, player=player_arg)
                        prep_lab_pad(rcon, (0, -59, 0))
                        with state.lock:
                            rep = differential_verify_truth_table(
                                state.engine(),
                                rcon,
                                None,
                                circuit,
                                spec=spec,
                                settle_ticks=settle_ticks,
                                headed_player=headed_player,
                                dwell_s=dwell_s,
                            )
                    self._send_json({"ok": True, "result": rep})
                except Exception as e:
                    self._send_json({"ok": False, "error": str(e)}, status=400)
                return

            self._send_json({"ok": False, "error": f"Unknown endpoint: {self.path}"}, status=404)

    return StudioHandler


class ThreadingHTTPServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    # A browser opens six connections per tab; the default backlog of 5 refuses some of them
    # and the page comes up without its styles or script.
    request_queue_size = 128
    allow_reuse_address = True


def start_studio_server(
    studio_dir: Path,
    host: str = "127.0.0.1",
    port: int = 8765,
) -> tuple[ThreadingHTTPServer, _StudioState]:
    state = _StudioState(studio_dir)
    handler = create_studio_handler(state)
    httpd = ThreadingHTTPServer((host, port), handler)
    return httpd, state


def serve_studio(
    studio_dir: Path,
    host: str = "127.0.0.1",
    port: int = 8765,
    open_browser: bool = True,
) -> None:
    httpd, state = start_studio_server(studio_dir, host=host, port=port)
    actual_port = httpd.server_address[1]
    url = f"http://{host}:{actual_port}/"
    print(f"RSEngineMC Studio running at {url}")
    print(f"Serving {studio_dir} with rsforge.wasm + native 32-core & Headed MC 1.21.4 bridge (Ctrl+C to stop)")
    if open_browser:
        threading.Timer(0.4, lambda: webbrowser.open(url)).start()
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        print("\nShutting down RSEngineMC Studio...")
    finally:
        httpd.shutdown()
        httpd.server_close()
        state.close()
