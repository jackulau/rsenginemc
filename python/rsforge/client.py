"""Python RPC Client wrapping the compiled Rust `rsforge` redstone engine."""

from __future__ import annotations
import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple


def default_binary_path() -> Path:
    here = Path(__file__).resolve()
    root = here.parents[2]
    exe = "rsforge.exe" if os.name == "nt" else "rsforge"
    candidates = [
        root / "engine" / "target" / "release" / exe,
        root / "engine" / "target" / "debug" / exe,
    ]
    for c in candidates:
        if c.exists():
            return c
    return candidates[0]


class RedstoneEngineError(RuntimeError):
    pass


class RedstoneEngine:
    """Persistent stdio JSON-RPC client to the high-speed Rust `rsforge` core."""

    def __init__(self, binary_path: Optional[str | Path] = None):
        self.binary_path = Path(binary_path) if binary_path else default_binary_path()
        self._proc: Optional[subprocess.Popen[str]] = None
        self._req_id = 0

    def start(self) -> "RedstoneEngine":
        if self._proc is not None and self._proc.poll() is None:
            return self
        if not self.binary_path.exists():
            raise FileNotFoundError(
                f"rsforge binary not found at {self.binary_path}. Build it via `cargo build --release` in engine/."
            )
        self._proc = subprocess.Popen(
            [str(self.binary_path), "serve"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        return self

    def close(self) -> None:
        if self._proc is not None:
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

    def __enter__(self) -> "RedstoneEngine":
        return self.start()

    def __exit__(self, exc_type, exc, tb) -> None:
        self.close()

    def call(self, method: str, params: Optional[Dict[str, Any]] = None) -> Any:
        if self._proc is None or self._proc.poll() is not None:
            self.start()
        assert self._proc is not None and self._proc.stdin is not None and self._proc.stdout is not None
        self._req_id += 1
        req = {"id": self._req_id, "method": method, "params": params or {}}
        self._proc.stdin.write(json.dumps(req) + "\n")
        self._proc.stdin.flush()
        line = self._proc.stdout.readline()
        if not line:
            err = self._proc.stderr.read() if self._proc.stderr else ""
            raise RedstoneEngineError(f"rsforge process exited unexpectedly: {err}")
        resp = json.loads(line)
        if not resp.get("ok"):
            raise RedstoneEngineError(resp.get("error", "unknown engine error"))
        return resp["result"]

    # --- High-level Typed API ---

    def ping(self) -> Dict[str, Any]:
        return self.call("ping")

    def list_templates(self) -> List[Dict[str, str]]:
        return self.call("list_templates")

    def get_template(self, name: str) -> Dict[str, Any]:
        return self.call("get_template", {"name": name})

    def render_ascii(self, circuit: Dict[str, Any]) -> Dict[str, Any]:
        return self.call("render_ascii", {"circuit": circuit})

    def list_versions(self) -> List[Dict[str, Any]]:
        return self.call("list_versions")

    def sim_open(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        settle_ticks: int = 0,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "settle_ticks": int(settle_ticks)}
        if version is not None:
            params["version"] = version
        return self.call("sim_open", params)

    def sim_step(
        self,
        session_id: int,
        inputs: Optional[Dict[str, int]] = None,
        ticks: int = 1,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"session_id": int(session_id), "ticks": int(ticks)}
        if inputs is not None:
            params["inputs"] = inputs
        return self.call("sim_step", params)

    def sim_close(self, session_id: int) -> Dict[str, Any]:
        return self.call("sim_close", {"session_id": int(session_id)})

    def drc(self, circuit: Dict[str, Any], version: Optional[str] = None) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit}
        if version:
            params["version"] = version
        return self.call("drc", params)

    def simulate(
        self,
        circuit: Dict[str, Any],
        ticks: int = 20,
        inputs: Optional[Dict[str, int]] = None,
        schedule: Optional[List[Dict[str, Any]]] = None,
        record_frames: bool = False,
        version: Optional[str] = None,
        world_time: Optional[int] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "ticks": int(ticks),
            "record_frames": bool(record_frames),
        }
        if version is not None:
            params["version"] = version
        if world_time is not None:
            params["world_time"] = int(world_time)
        if inputs is not None:
            params["inputs"] = inputs
        if schedule is not None:
            params["schedule"] = schedule
        return self.call("simulate", params)

    def verify_truth_table(
        self,
        circuit: Dict[str, Any],
        spec: Optional[str] = None,
        vectors: Optional[List[Dict[str, Any]]] = None,
        settle_ticks: int = 24,
        require_drc: bool = True,
        analog_values: Optional[Sequence[int]] = None,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "settle_ticks": int(settle_ticks),
            "require_drc": bool(require_drc),
        }
        if version is not None:
            params["version"] = version
        if spec is not None:
            params["spec"] = spec
        if vectors is not None:
            params["vectors"] = vectors
        if analog_values is not None:
            params["analog_values"] = list(analog_values)
        return self.call("verify_truth_table", params)

    def verify_cross_version(
        self,
        circuit: Dict[str, Any],
        spec: str,
        versions: Optional[Sequence[str]] = None,
        settle_ticks: int = 24,
        require_drc: bool = True,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "spec": spec,
            "settle_ticks": int(settle_ticks),
            "require_drc": bool(require_drc),
        }
        if versions is not None:
            params["versions"] = list(versions)
        return self.call("verify_cross_version", params)

    def verify_bedrock_determinism(
        self,
        circuit: Dict[str, Any],
        spec: str,
        trials: int = 16,
        settle_ticks: int = 24,
    ) -> Dict[str, Any]:
        return self.call(
            "verify_bedrock_determinism",
            {"circuit": circuit, "spec": spec, "trials": int(trials), "settle_ticks": int(settle_ticks)},
        )

    def verify_physics(
        self,
        circuit: Dict[str, Any],
        assertions: List[Dict[str, Any]],
        schedule: Optional[List[Dict[str, Any]]] = None,
        total_ticks: int = 120,
    ) -> Dict[str, Any]:
        return self.call(
            "verify_physics",
            {
                "circuit": circuit,
                "schedule": schedule or [],
                "total_ticks": int(total_ticks),
                "assertions": assertions,
            },
        )

    def optimize_tnt_cannon(
        self,
        circuit: Dict[str, Any],
        target: Tuple[float, float, float],
        fire_port: str = "FIRE",
        total_ticks: int = 140,
        steps: int = 40,
        seed: int = 42,
    ) -> Dict[str, Any]:
        return self.call(
            "optimize_tnt_cannon",
            {
                "circuit": circuit,
                "fire_port": fire_port,
                "target": list(target),
                "total_ticks": int(total_ticks),
                "steps": int(steps),
                "seed": int(seed),
            },
        )

    def verify_symbolic_sat(
        self,
        circuit: Dict[str, Any],
        spec: str,
        settle_ticks: int = 24,
    ) -> Dict[str, Any]:
        return self.call(
            "verify_symbolic_sat",
            {"circuit": circuit, "spec": spec, "settle_ticks": int(settle_ticks)},
        )

    def verify_fsm(
        self,
        circuit: Dict[str, Any],
        fsm: Dict[str, Any],
        max_states: int = 256,
    ) -> Dict[str, Any]:
        return self.call(
            "verify_fsm",
            {"circuit": circuit, "fsm": fsm, "max_states": int(max_states)},
        )

    def verify_temporal(
        self,
        circuit: Dict[str, Any],
        schedule: List[Dict[str, Any]],
        total_ticks: int,
        properties: List[Dict[str, Any]],
    ) -> Dict[str, Any]:
        return self.call(
            "verify_temporal",
            {
                "circuit": circuit,
                "schedule": schedule,
                "total_ticks": int(total_ticks),
                "properties": properties,
            },
        )

    def verify_hazards(
        self,
        circuit: Dict[str, Any],
        settle_ticks: int = 24,
        all_pairs: bool = False,
    ) -> Dict[str, Any]:
        return self.call(
            "verify_hazards",
            {
                "circuit": circuit,
                "settle_ticks": int(settle_ticks),
                "all_pairs": bool(all_pairs),
            },
        )

    def verify_tileable(
        self,
        circuit: Dict[str, Any],
        stride: Tuple[int, int, int] = (0, 0, 1),
        settle_ticks: int = 20,
    ) -> Dict[str, Any]:
        return self.call(
            "verify_tileable",
            {
                "circuit": circuit,
                "stride": list(stride),
                "settle_ticks": int(settle_ticks),
            },
        )

    def hill_climb(
        self,
        circuit: Dict[str, Any],
        spec: Optional[str] = None,
        vectors: Optional[List[Dict[str, Any]]] = None,
        strategy: str = "hybrid",
        objective: str = "balanced",
        steps: int = 1500,
        restarts: int = 2,
        seed: int = 42,
        settle_ticks: int = 24,
        editable_bounds: Optional[Tuple[Tuple[int, int, int], Tuple[int, int, int]]] = None,
        enforce_drc: bool = True,
        allow_analog: bool = True,
        tile_stride: Optional[Tuple[int, int, int]] = None,
        version: Optional[str] = None,
        versions: Optional[Sequence[str]] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "strategy": strategy,
            "objective": objective,
            "steps": int(steps),
            "restarts": int(restarts),
            "seed": int(seed),
            "settle_ticks": int(settle_ticks),
            "enforce_drc": bool(enforce_drc),
            "allow_analog": bool(allow_analog),
        }
        if version is not None:
            params["version"] = version
        if versions is not None:
            params["versions"] = list(versions)
        if spec is not None:
            params["spec"] = spec
        if vectors is not None:
            params["vectors"] = vectors
        if editable_bounds is not None:
            params["editable_bounds"] = {
                "min": list(editable_bounds[0]),
                "max": list(editable_bounds[1]),
            }
        if tile_stride is not None:
            params["tile_stride"] = list(tile_stride)
        return self.call("hill_climb", params)
