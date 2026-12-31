"""Python RPC Client wrapping the compiled Rust `rsforge` redstone engine."""

from __future__ import annotations
from collections import deque
import json
import os
import shutil
import subprocess
import sys
import threading
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple


def default_binary_path() -> Path:
    env_bin = os.environ.get("RSFORGE_BIN")
    if env_bin:
        p = Path(env_bin).expanduser()
        if p.exists():
            return p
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
    found = shutil.which("rsforge")
    if found:
        return Path(found)
    return candidates[0]


def _coerce_circuit(circuit: Any) -> Dict[str, Any]:
    if hasattr(circuit, "to_dict") and callable(circuit.to_dict):
        return circuit.to_dict()
    return circuit


class RedstoneEngineError(RuntimeError):
    pass


class RedstoneEngine:
    """Thread-safe persistent stdio JSON-RPC client to the high-speed Rust `rsforge` core."""

    def __init__(self, binary_path: Optional[str | Path] = None):
        self.binary_path = Path(binary_path) if binary_path else default_binary_path()
        self._proc: Optional[subprocess.Popen[str]] = None
        self._req_id = 0
        self._lock = threading.Lock()
        self._stderr_tail: deque[str] = deque(maxlen=64)
        self._stderr_thread: Optional[threading.Thread] = None

    def _drain_stderr(self, pipe: Any) -> None:
        try:
            for line in pipe:
                self._stderr_tail.append(line.rstrip("\r\n"))
        except Exception:
            pass

    def start(self) -> "RedstoneEngine":
        with self._lock:
            return self._start_unlocked()

    def _start_unlocked(self) -> "RedstoneEngine":
        if self._proc is not None and self._proc.poll() is None:
            return self
        if not self.binary_path.exists():
            raise FileNotFoundError(
                f"rsforge binary not found at {self.binary_path}. Build it via `cargo build --release` in engine/ or set RSFORGE_BIN."
            )
        self._stderr_tail.clear()
        self._proc = subprocess.Popen(
            [str(self.binary_path), "serve"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
        )
        if self._proc.stderr is not None:
            t = threading.Thread(target=self._drain_stderr, args=(self._proc.stderr,), daemon=True)
            t.start()
            self._stderr_thread = t
        return self

    def close(self) -> None:
        with self._lock:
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
        with self._lock:
            if self._proc is None or self._proc.poll() is not None:
                self._start_unlocked()
            assert self._proc is not None and self._proc.stdin is not None and self._proc.stdout is not None
            self._req_id += 1
            payload = dict(params) if params else {}
            if "circuit" in payload:
                payload["circuit"] = _coerce_circuit(payload["circuit"])
            req = {"id": self._req_id, "method": method, "params": payload}
            self._proc.stdin.write(json.dumps(req) + "\n")
            self._proc.stdin.flush()
            line = self._proc.stdout.readline()
            if not line:
                err = "\n".join(self._stderr_tail)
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
        world_time: Optional[int] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        c = _coerce_circuit(circuit)
        if world_time is not None or environment is not None:
            c = dict(c)
            if world_time is not None:
                c["world_time"] = int(world_time)
            if environment is not None:
                c["environment"] = dict(environment)
        params: Dict[str, Any] = {"circuit": c, "settle_ticks": int(settle_ticks)}
        if version is not None:
            params["version"] = version
        if world_time is not None:
            params["world_time"] = int(world_time)
        if environment is not None:
            params["environment"] = dict(environment)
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

    def sim_bench_active(self, session_id: int, ticks: int = 2000) -> Dict[str, Any]:
        return self.call("sim_bench_active", {"session_id": int(session_id), "ticks": int(ticks)})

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
        environment: Optional[Dict[str, Any]] = None,
        world_seed: Optional[int] = None,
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
        if environment is not None:
            params["environment"] = environment
        if world_seed is not None:
            params["world_seed"] = int(world_seed)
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
        settle_ticks: Optional[int] = None,
        require_drc: bool = True,
        analog_values: Optional[Sequence[int]] = None,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "require_drc": bool(require_drc),
        }
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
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
        settle_ticks: Optional[int] = None,
        require_drc: bool = True,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "spec": spec,
            "require_drc": bool(require_drc),
        }
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        if versions is not None:
            params["versions"] = list(versions)
        return self.call("verify_cross_version", params)

    def verify_bedrock_determinism(
        self,
        circuit: Dict[str, Any],
        spec: str,
        trials: int = 16,
        settle_ticks: Optional[int] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "spec": spec, "trials": int(trials)}
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        return self.call("verify_bedrock_determinism", params)

    def verify_physics(
        self,
        circuit: Dict[str, Any],
        assertions: List[Dict[str, Any]],
        schedule: Optional[List[Dict[str, Any]]] = None,
        total_ticks: int = 120,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        c = _coerce_circuit(circuit)
        if environment is not None:
            c = dict(c)
            c["environment"] = dict(environment)
        params: Dict[str, Any] = {
            "circuit": c,
            "schedule": schedule or [],
            "total_ticks": int(total_ticks),
            "assertions": assertions,
        }
        if version is not None:
            params["version"] = version
        if world_seed is not None:
            params["world_seed"] = int(world_seed)
        if environment is not None:
            params["environment"] = dict(environment)
        return self.call("verify_physics", params)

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
        settle_ticks: Optional[int] = None,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "spec": spec}
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        if version is not None:
            params["version"] = version
        return self.call("verify_symbolic_sat", params)

    def verify_fsm(
        self,
        circuit: Dict[str, Any],
        fsm: Dict[str, Any],
        max_states: int = 256,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "fsm": fsm, "max_states": int(max_states)}
        if version is not None:
            params["version"] = version
        return self.call("verify_fsm", params)

    def verify_temporal(
        self,
        circuit: Dict[str, Any],
        schedule: List[Dict[str, Any]],
        total_ticks: int,
        properties: List[Dict[str, Any]],
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "schedule": schedule,
            "total_ticks": int(total_ticks),
            "properties": properties,
        }
        if version is not None:
            params["version"] = version
        return self.call("verify_temporal", params)

    def verify_hazards(
        self,
        circuit: Dict[str, Any],
        settle_ticks: Optional[int] = None,
        all_pairs: bool = False,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "all_pairs": bool(all_pairs),
        }
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
        if version is not None:
            params["version"] = version
        return self.call("verify_hazards", params)

    def verify_tileable(
        self,
        circuit: Dict[str, Any],
        stride: Tuple[int, int, int] = (0, 0, 1),
        settle_ticks: int = 20,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "stride": list(stride),
            "settle_ticks": int(settle_ticks),
        }
        if version is not None:
            params["version"] = version
        return self.call("verify_tileable", params)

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
        settle_ticks: Optional[int] = 24,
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
            "enforce_drc": bool(enforce_drc),
            "allow_analog": bool(allow_analog),
        }
        if settle_ticks is not None:
            params["settle_ticks"] = int(settle_ticks)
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

    # --- Deterministic Time-Travel & Sub-Tick Causal Backtrace ---

    def timeline_open(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        keyframe_interval: int = 16,
        bedrock_seed: int = 0,
        actions: Optional[List[Dict[str, Any]]] = None,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "keyframe_interval": int(keyframe_interval),
            "bedrock_seed": int(bedrock_seed),
        }
        if version is not None:
            params["version"] = version
        if actions is not None:
            params["actions"] = actions
        if world_seed is not None:
            params["world_seed"] = int(world_seed)
        return self.call("timeline_open", params)

    def timeline_step(self, timeline_id: int, ticks: int = 1) -> Dict[str, Any]:
        return self.call("timeline_step", {"timeline_id": int(timeline_id), "ticks": int(ticks)})

    def timeline_step_delta(self, timeline_id: int, ticks: int = 1) -> Dict[str, Any]:
        return self.call("timeline_step_delta", {"timeline_id": int(timeline_id), "ticks": int(ticks)})

    def timeline_step_subtick(self, timeline_id: int) -> Dict[str, Any]:
        return self.call("timeline_step_subtick", {"timeline_id": int(timeline_id)})

    def timeline_seek(self, timeline_id: int, gt: int) -> Dict[str, Any]:
        return self.call("timeline_seek", {"timeline_id": int(timeline_id), "gt": int(gt)})

    def timeline_edit_at(self, timeline_id: int, gt: int, action: Dict[str, Any]) -> Dict[str, Any]:
        return self.call(
            "timeline_edit_at",
            {"timeline_id": int(timeline_id), "gt": int(gt), "action": action},
        )

    def timeline_switch_branch(
        self, timeline_id: int, branch_id: int, gt: Optional[int] = None
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"timeline_id": int(timeline_id), "branch_id": int(branch_id)}
        if gt is not None:
            params["gt"] = int(gt)
        return self.call("timeline_switch_branch", params)

    def timeline_state(self, timeline_id: int) -> Dict[str, Any]:
        return self.call("timeline_state", {"timeline_id": int(timeline_id)})

    def timeline_subticks(self, timeline_id: int, gt: Optional[int] = None) -> Dict[str, Any]:
        params: Dict[str, Any] = {"timeline_id": int(timeline_id)}
        if gt is not None:
            params["gt"] = int(gt)
        return self.call("timeline_subticks", params)

    def timeline_causal_trace(
        self,
        timeline_id: int,
        pos: Tuple[int, int, int],
        gt: Optional[int] = None,
        window_gt: int = 24,
        max_depth: int = 16,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": list(pos),
            "window_gt": int(window_gt),
            "max_depth": int(max_depth),
        }
        if gt is not None:
            params["gt"] = int(gt)
        return self.call("timeline_causal_trace", params)

    def timeline_close(self, timeline_id: int) -> Dict[str, Any]:
        return self.call("timeline_close", {"timeline_id": int(timeline_id)})

    # --- Compiled Redstone JIT Engine ---

    def jit_compile(self, circuit: Dict[str, Any], version: Optional[str] = None) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit}
        if version is not None:
            params["version"] = version
        return self.call("jit_compile", params)

    def jit_set_input(self, jit_id: int, port: str, value: int) -> Dict[str, Any]:
        return self.call("jit_set_input", {"jit_id": int(jit_id), "port": port, "value": int(value)})

    def jit_step(
        self, jit_id: int, ticks: int = 1, inputs: Optional[Dict[str, int]] = None
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"jit_id": int(jit_id), "ticks": int(ticks)}
        if inputs is not None:
            params["inputs"] = inputs
        return self.call("jit_step", params)

    def jit_close(self, jit_id: int) -> Dict[str, Any]:
        return self.call("jit_close", {"jit_id": int(jit_id)})

    def jit_benchmark(
        self, circuit: Dict[str, Any], version: Optional[str] = None, ticks: int = 50000
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "ticks": int(ticks)}
        if version is not None:
            params["version"] = version
        return self.call("jit_benchmark", params)

    def jit_bench_active(self, jit_id: int, ticks: int = 200000) -> Dict[str, Any]:
        return self.call("jit_bench_active", {"jit_id": int(jit_id), "ticks": int(ticks)})

    def voxel_bench_active(
        self, circuit: Dict[str, Any], version: Optional[str] = None, ticks: int = 2000
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {"circuit": circuit, "ticks": int(ticks)}
        if version is not None:
            params["version"] = version
        return self.call("voxel_bench_active", params)

    def bench(self, quick: bool = False, filter: Optional[str] = None) -> Dict[str, Any]:
        """Run the standardized native Rust benchmark suite inside the engine and return structured JSON metrics."""
        params: Dict[str, Any] = {"quick": bool(quick)}
        if filter:
            params["filter"] = str(filter)
        return self.call("bench", params)

    def bench_timeline_delta(
        self,
        template: str = "flying_machine_2way",
        version: str = "java_1_21_4",
        ticks: int = 2000,
        keyframe_interval: int = 16,
        include_json: bool = False,
    ) -> Dict[str, Any]:
        """Run pure-Rust `bench_timeline_delta` benchmark inside the engine (zero stdio per-tick overhead)."""
        return self.call(
            "bench_timeline_delta",
            {
                "template": str(template),
                "version": str(version),
                "ticks": int(ticks),
                "keyframe_interval": int(keyframe_interval),
                "include_json": bool(include_json),
            },
        )

    # --- Multi-Core Parallel Trials ---

    def run_trials(
        self,
        circuit: Dict[str, Any],
        trials: List[Dict[str, Any]],
        version: Optional[str] = None,
        max_threads: Optional[int] = 16,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        params: Dict[str, Any] = {
            "circuit": circuit,
            "trials": trials,
            "max_threads": int(max_threads) if max_threads is not None else 16,
        }
        if version is not None:
            params["version"] = version
        if world_seed is not None:
            params["world_seed"] = int(world_seed)
        return self.call("run_trials", params)

    # --- Build-to-Code Decompiler ---

    def decompile_circuit(
        self, circuit: Dict[str, Any], version: Optional[str] = None
    ) -> Dict[str, Any]:
        """Convert any 3D Minecraft build into human-readable code (pseudocode, Python, JS, Verilog, Build DSL)."""
        params: Dict[str, Any] = {"circuit": circuit}
        if version is not None:
            params["version"] = version
        return self.call("decompile_circuit", params)

    # --- World-Logic Engine (Light, Mob Spawning, Crops, Fluids, Copper) ---

    def analyze_world_logic(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        """Run Mojang-exact light propagation, mob spawning, crop growth, fluid generator, ice-melt & copper oxidation analysis."""
        params: Dict[str, Any] = {"circuit": circuit}
        if version is not None:
            params["version"] = version
        if environment is not None:
            params["environment"] = environment
        return self.call("analyze_world_logic", params)

    def optimize_world_logic(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
        objective: str = "spawn_proof",
        steps: int = 200,
        seed: int = 42,
    ) -> Dict[str, Any]:
        """Hill-climb world-logic metrics (spawn_proof, mob_farm, creeper_farm) with minimal block changes."""
        params: Dict[str, Any] = {
            "circuit": circuit,
            "objective": str(objective),
            "steps": int(steps),
            "seed": int(seed),
        }
        if version is not None:
            params["version"] = version
        if environment is not None:
            params["environment"] = environment
        return self.call("optimize_world_logic", params)
