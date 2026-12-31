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
from typing import Any, Dict, List, Optional, Sequence, Tuple, Union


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


def _compare_cond_op(actual: Any, op: str, expected: Any) -> bool:
    op_c = str(op or "==").strip().lower()
    alias = {"eq": "==", "ne": "!=", "gt": ">", "ge": ">=", "gte": ">=", "lt": "<", "le": "<=", "lte": "<="}
    op_c = alias.get(op_c, op_c)

    lhs, rhs = actual, expected
    if isinstance(rhs, bool) and isinstance(lhs, str) and lhs.strip().lower() in ("true", "false"):
        lhs = lhs.strip().lower() == "true"
    elif isinstance(rhs, (int, float)) and not isinstance(rhs, bool) and isinstance(lhs, str):
        try:
            lhs = float(lhs)
        except ValueError:
            pass

    if op_c == "==":
        return bool(lhs == rhs)
    if op_c == "!=":
        return bool(lhs != rhs)
    if lhs is None or rhs is None:
        return False
    if op_c == ">":
        return bool(lhs > rhs)
    if op_c == ">=":
        return bool(lhs >= rhs)
    if op_c == "<":
        return bool(lhs < rhs)
    if op_c == "<=":
        return bool(lhs <= rhs)
    raise ValueError(f"Unsupported run_until comparison operator {op!r}; expected one of ==, !=, >, >=, <, <=")


def _eval_declarative_condition(
    cond: Dict[str, Any],
    snapshot: Dict[str, Any],
) -> Tuple[bool, Dict[str, Any]]:
    ctype = str(cond.get("type") or "").strip().lower()
    if ctype == "port":
        port = str(cond.get("port") or "")
        op = str(cond.get("op") or "==")
        expected = cond.get("value", 1)
        outputs = snapshot["outputs"]
        actual = outputs.get(port, 0)
        matched = _compare_cond_op(actual, op, expected)
        return matched, {"type": "port", "port": port, "op": op, "expected": expected, "actual": actual}

    if ctype == "block_change":
        raw_pos = cond.get("pos")
        if not isinstance(raw_pos, (list, tuple)) or len(raw_pos) < 3:
            raise ValueError("block_change condition requires 'pos': [x, y, z]")
        ptup = (int(raw_pos[0]), int(raw_pos[1]), int(raw_pos[2]))
        before = snapshot["initial_blocks"].get(ptup)
        after = snapshot["blocks"].get(ptup)
        matched = before != after
        return matched, {"type": "block_change", "pos": list(ptup), "before": before, "after": after}

    if ctype == "block_state":
        raw_pos = cond.get("pos")
        if not isinstance(raw_pos, (list, tuple)) or len(raw_pos) < 3:
            raise ValueError("block_state condition requires 'pos': [x, y, z]")
        ptup = (int(raw_pos[0]), int(raw_pos[1]), int(raw_pos[2]))
        field = str(cond.get("field") or "")
        op = str(cond.get("op") or "==")
        expected = cond.get("value")
        blk = snapshot["blocks"].get(ptup)
        if blk is None:
            actual = "air" if field == "type" else None
        elif field in blk:
            actual = blk[field]
        elif isinstance(blk.get("props"), dict) and field in blk["props"]:
            actual = blk["props"][field]
        else:
            actual = None
        matched = _compare_cond_op(actual, op, expected)
        return matched, {
            "type": "block_state",
            "pos": list(ptup),
            "field": field,
            "op": op,
            "expected": expected,
            "actual": actual,
        }

    if ctype == "container_items":
        raw_pos = cond.get("pos")
        if not isinstance(raw_pos, (list, tuple)) or len(raw_pos) < 3:
            raise ValueError("container_items condition requires 'pos': [x, y, z]")
        ptup = (int(raw_pos[0]), int(raw_pos[1]), int(raw_pos[2]))
        op = str(cond.get("op") or ">=")
        target_count = int(cond.get("count", 1))
        raw_item = cond.get("item")
        item_filter = None
        if raw_item is not None and str(raw_item).strip():
            s = str(raw_item).strip().lower()
            item_filter = s.split(":", 1)[1] if ":" in s else s
        inv = snapshot["inventories"].get(ptup)
        total = 0
        if isinstance(inv, dict) and isinstance(inv.get("slots"), list):
            for st in inv["slots"]:
                if not isinstance(st, dict):
                    continue
                if item_filter is not None:
                    sname = str(st.get("item") or "").strip().lower()
                    sname = sname.split(":", 1)[1] if ":" in sname else sname
                    if sname != item_filter:
                        continue
                total += int(st.get("count", 0))
        elif item_filter is None:
            blk = snapshot["blocks"].get(ptup)
            if isinstance(blk, dict) and isinstance(blk.get("items"), (int, float)) and not isinstance(blk.get("items"), bool):
                total = int(blk["items"])
        matched = _compare_cond_op(total, op, target_count)
        return matched, {
            "type": "container_items",
            "pos": list(ptup),
            "item": item_filter,
            "op": op,
            "expected": target_count,
            "actual": total,
        }

    if ctype == "entity_count":
        op = str(cond.get("op") or "==")
        target_count = int(cond.get("count", 0))
        raw_et = cond.get("entity_type")
        et_filter = None
        if raw_et is not None and str(raw_et).strip():
            s = str(raw_et).strip().lower()
            et_filter = s.split(":", 1)[1] if ":" in s else s
        ents = snapshot["entities"]
        if et_filter is None:
            cnt = len(ents)
        else:
            cnt = 0
            for e in ents:
                if not isinstance(e, dict):
                    continue
                et = str(e.get("type") or "").strip().lower()
                em = str(e.get("mob") or "").strip().lower()
                if et == et_filter or em == et_filter:
                    cnt += 1
        matched = _compare_cond_op(cnt, op, target_count)
        return matched, {
            "type": "entity_count",
            "entity_type": et_filter,
            "op": op,
            "expected": target_count,
            "actual": cnt,
        }

    if ctype in ("all", "any"):
        subs = cond.get("conditions") or []
        if not isinstance(subs, list) or not subs:
            raise ValueError(f"'{ctype}' condition requires a non-empty 'conditions' list")
        results = [_eval_declarative_condition(sub, snapshot) for sub in subs]
        matched = all(r[0] for r in results) if ctype == "all" else any(r[0] for r in results)
        return matched, {"type": ctype, "sub_results": [r[1] for r in results]}

    raise ValueError(
        f"Unsupported declarative run_until condition type {ctype!r}; "
        "expected 'port', 'block_change', 'block_state', 'container_items', 'entity_count', 'all', or 'any'."
    )


class RedstoneEngineError(RuntimeError):
    pass


def _client_sample_block_signal(blk: Optional[Dict[str, Any]]) -> int:
    if not blk:
        return 0
    btype = str(blk.get("type") or "")
    if "power" in blk:
        return int(blk["power"])
    if "output" in blk:
        return int(blk["output"])
    if "signal" in blk:
        return int(blk["signal"])
    if btype in ("torch", "lamp", "copper_bulb") and "lit" in blk:
        return 1 if blk["lit"] else 0
    if "powered" in blk:
        return 1 if blk["powered"] else 0
    if "extended" in blk:
        return 1 if blk["extended"] else 0
    if "open" in blk:
        return 1 if blk["open"] else 0
    if btype == "redstone_block":
        return 15
    return 0


class TimelineSession:
    """Context manager wrapping an open engine timeline handle (`timeline_open` / `timeline_close`)."""

    def __init__(
        self,
        engine: "RedstoneEngine",
        circuit: Any,
        *,
        version: Optional[str] = None,
        keyframe_interval: int = 16,
        bedrock_seed: int = 0,
        actions: Optional[List[Dict[str, Any]]] = None,
        world_seed: Optional[int] = None,
    ) -> None:
        self._engine = engine
        self._circuit = circuit
        self._version = version
        self._keyframe_interval = int(keyframe_interval)
        self._bedrock_seed = int(bedrock_seed)
        self._actions = actions
        self._world_seed = world_seed
        self.timeline_id: Optional[int] = None
        self.open_result: Optional[Dict[str, Any]] = None
        self._closed = False

    def open(self) -> "TimelineSession":
        if self.timeline_id is None and not self._closed:
            res = self._engine.timeline_open(
                self._circuit,
                version=self._version,
                keyframe_interval=self._keyframe_interval,
                bedrock_seed=self._bedrock_seed,
                actions=self._actions,
                world_seed=self._world_seed,
            )
            self.open_result = res
            self.timeline_id = int(res["timeline_id"])
        return self

    def close(self) -> Optional[Dict[str, Any]]:
        if self._closed or self.timeline_id is None:
            self._closed = True
            return None
        tid = self.timeline_id
        self._closed = True
        self.timeline_id = None
        return self._engine.timeline_close(tid)

    @property
    def is_open(self) -> bool:
        return self.timeline_id is not None and not self._closed

    @property
    def closed(self) -> bool:
        return self._closed

    def _tid(self) -> int:
        if self.timeline_id is None or self._closed:
            raise RedstoneEngineError("TimelineSession is not open (use `with eng.open_timeline(...) as tl:`).")
        return self.timeline_id

    def __enter__(self) -> "TimelineSession":
        return self.open()

    def __exit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        try:
            self.close()
        except Exception:
            if exc is None:
                raise

    def step(self, ticks: int = 1) -> Dict[str, Any]:
        return self._engine.timeline_step(self._tid(), ticks=int(ticks))

    def step_delta(self, ticks: int = 1) -> Dict[str, Any]:
        return self._engine.timeline_step_delta(self._tid(), ticks=int(ticks))

    def step_subtick(self) -> Dict[str, Any]:
        return self._engine.timeline_step_subtick(self._tid())

    def seek(self, gt: int) -> Dict[str, Any]:
        return self._engine.timeline_seek(self._tid(), int(gt))

    def edit_at(self, gt: int, action: Dict[str, Any]) -> Dict[str, Any]:
        return self._engine.timeline_edit_at(self._tid(), int(gt), action)

    def switch_branch(self, branch_id: int, gt: Optional[int] = None) -> Dict[str, Any]:
        return self._engine.timeline_switch_branch(self._tid(), int(branch_id), gt=gt)

    def state(self) -> Dict[str, Any]:
        return self._engine.timeline_state(self._tid())

    def subticks(self, gt: Optional[int] = None) -> Dict[str, Any]:
        return self._engine.timeline_subticks(self._tid(), gt=gt)

    def subticks_filtered(
        self,
        gt: Optional[int] = None,
        phases: Optional[Sequence[int]] = None,
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_subticks_filtered(self._tid(), gt=gt, phases=phases, pos=pos)

    def causal_trace(
        self,
        pos: Tuple[int, int, int],
        gt: Optional[int] = None,
        window_gt: int = 24,
        max_depth: int = 16,
    ) -> Dict[str, Any]:
        return self._engine.timeline_causal_trace(
            self._tid(), pos=pos, gt=gt, window_gt=window_gt, max_depth=max_depth
        )

    def provoke_zombified_piglins(
        self,
        entity_id: Optional[int] = None,
        pos: Optional[Sequence[Union[int, float]]] = None,
        anger_ticks: int = 600,
    ) -> Dict[str, Any]:
        return self._engine.timeline_provoke_zombified_piglins(
            self._tid(), entity_id=entity_id, pos=pos, anger_ticks=anger_ticks
        )

    def eat_cake(self, pos: Sequence[int]) -> Dict[str, Any]:
        return self._engine.timeline_eat_cake(self._tid(), pos)

    def set_shulker_peek(self, entity_id: int, peek: int) -> Dict[str, Any]:
        return self._engine.timeline_set_shulker_peek(self._tid(), entity_id, peek)

    def enderman_block(
        self,
        entity_id: int,
        action: str = "pickup",
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._engine.timeline_enderman_block(self._tid(), entity_id, action=action, pos=pos)

    def compost_item(self, pos: Sequence[int], item: str) -> Dict[str, Any]:
        return self._engine.timeline_compost_item(self._tid(), pos, item)


class JitSession:
    """Context manager wrapping a compiled signal-graph JIT handle (`jit_compile` / `jit_close`)."""

    def __init__(
        self,
        engine: "RedstoneEngine",
        circuit: Any,
        *,
        version: Optional[str] = None,
    ) -> None:
        self._engine = engine
        self._circuit = circuit
        self._version = version
        self.jit_id: Optional[int] = None
        self.compile_result: Optional[Dict[str, Any]] = None
        self.node_count: int = 0
        self.edge_count: int = 0
        self.collapsed_dust: int = 0
        self._closed = False

    def open(self) -> "JitSession":
        if self.jit_id is None and not self._closed:
            res = self._engine.jit_compile(self._circuit, version=self._version)
            self.compile_result = res
            if not res.get("compiled") or "jit_id" not in res:
                raise RedstoneEngineError(
                    f"Circuit could not be compiled by JIT: {res.get('reason', 'unsupported dynamic blocks')}"
                )
            self.jit_id = int(res["jit_id"])
            self.node_count = int(res.get("node_count", 0))
            self.edge_count = int(res.get("edge_count", 0))
            self.collapsed_dust = int(res.get("collapsed_dust", 0))
        return self

    def close(self) -> Optional[Dict[str, Any]]:
        if self._closed or self.jit_id is None:
            self._closed = True
            return None
        jid = self.jit_id
        self._closed = True
        self.jit_id = None
        return self._engine.jit_close(jid)

    @property
    def is_open(self) -> bool:
        return self.jit_id is not None and not self._closed

    @property
    def closed(self) -> bool:
        return self._closed

    def _jid(self) -> int:
        if self.jit_id is None or self._closed:
            raise RedstoneEngineError("JitSession is not open (use `with eng.open_jit(...) as jit:`).")
        return self.jit_id

    def __enter__(self) -> "JitSession":
        return self.open()

    def __exit__(self, exc_type: Any, exc: Any, tb: Any) -> None:
        try:
            self.close()
        except Exception:
            if exc is None:
                raise

    def set_input(self, port: str, value: int) -> Dict[str, Any]:
        return self._engine.jit_set_input(self._jid(), str(port), int(value))

    def step(self, ticks: int = 1, inputs: Optional[Dict[str, int]] = None) -> Dict[str, Any]:
        return self._engine.jit_step(self._jid(), ticks=int(ticks), inputs=inputs)

    def bench_active(self, ticks: int = 200000) -> Dict[str, Any]:
        return self._engine.jit_bench_active(self._jid(), ticks=int(ticks))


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

    def propagation_matrix(
        self,
        circuit: Any,
        *,
        max_inputs: int = 6,
        settle_ticks: int = 32,
        version: Optional[str] = None,
        transition_matrix: bool = False,
        analog_levels: Optional[Sequence[int]] = None,
        custom_vectors: Optional[Sequence[Dict[str, int]]] = None,
    ) -> Dict[str, Any]:
        """Exhaustively simulate input combinations, returning truth table, critical-path GT latency, hazards, and optional Hamming-1 transition delays."""
        from .dsl import measure_propagation_matrix

        return measure_propagation_matrix(
            self,
            circuit,
            max_inputs=int(max_inputs),
            settle_ticks=int(settle_ticks),
            version=version,
            transition_matrix=bool(transition_matrix),
            analog_levels=analog_levels,
            custom_vectors=custom_vectors,
        )

    def export_vcd(
        self,
        waveform: Dict[str, Any],
        output_path: Optional[Union[str, Path]] = None,
        timescale: str = "50ms",
    ) -> str:
        """Export a digital/analog redstone waveform dict to IEEE 1364 `.vcd` (GTKWave / Surfer)."""
        from .dsl import export_vcd as _export_vcd

        return _export_vcd(waveform, output_path=output_path, timescale=timescale)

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

    def timeline_subticks_filtered(
        self,
        timeline_id: int,
        gt: Optional[int] = None,
        phases: Optional[Sequence[int]] = None,
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        """Fetch sub-tick events for `gt` and filter client-side by phase numbers (`0..5`) and/or voxel `pos=[x,y,z]`."""
        raw = self.timeline_subticks(timeline_id, gt=gt)
        out = dict(raw) if isinstance(raw, dict) else {"events": []}
        events = list(out.get("events") or [])
        phase_set: Optional[set] = None
        if phases is not None:
            if isinstance(phases, int):
                phase_set = {int(phases)}
            else:
                phase_set = {int(p) for p in phases}
        target_pos: Optional[List[int]] = None
        if pos is not None:
            target_pos = [int(pos[0]), int(pos[1]), int(pos[2])]

        filtered: List[Dict[str, Any]] = []
        for ev in events:
            if not isinstance(ev, dict):
                continue
            if phase_set is not None:
                raw_ph = ev.get("phase")
                if raw_ph is None:
                    raw_ph = ev.get("phase_num")
                try:
                    ev_ph = int(raw_ph) if raw_ph is not None else -1
                except (TypeError, ValueError):
                    ev_ph = -1
                if ev_ph not in phase_set:
                    continue
            if target_pos is not None:
                ep = ev.get("pos")
                if not (isinstance(ep, (list, tuple)) and len(ep) >= 3):
                    continue
                if [int(ep[0]), int(ep[1]), int(ep[2])] != target_pos:
                    continue
            filtered.append(ev)

        out["events"] = filtered
        out["total_events"] = len(events)
        out["filtered_count"] = len(filtered)
        out["filters"] = {
            "phases": sorted(phase_set) if phase_set is not None else None,
            "pos": target_pos,
        }
        return out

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

    def timeline_strike_lightning(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Strike lightning at integer voxel `pos` on an open timeline (redirects to lightning rods, charges creepers, de-oxidizes copper, transforms villagers/pigs/mooshrooms)."""
        return self.call(
            "timeline_strike_lightning",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_give_allay_item(
        self, timeline_id: int, entity_id: int, item: Optional[str] = None
    ) -> Dict[str, Any]:
        """Give (or clear when `item=None`) an Allay's held filter item on an open timeline."""
        return self.call(
            "timeline_give_allay_item",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "item": str(item) if item is not None else None,
            },
        )

    def timeline_detonate_creeper(self, timeline_id: int, entity_id: int) -> Dict[str, Any]:
        """Trigger a Creeper (normal or charged) detonation on an open timeline."""
        return self.call(
            "timeline_detonate_creeper",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
            },
        )

    def timeline_interact_redstone_ore(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Interact with / step on Redstone Ore or Deepslate Redstone Ore at `pos` to light it and emit a block update."""
        return self.call(
            "timeline_interact_redstone_ore",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_interact_bed(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Interact with a Bed at `pos` on an open timeline (triggers Nether/End bed explosion or Overworld sleep/respawn check)."""
        return self.call(
            "timeline_interact_bed",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_interact_respawn_anchor(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Interact with a Respawn Anchor at `pos` on an open timeline (charges glowstone or detonates outside the Nether)."""
        return self.call(
            "timeline_interact_respawn_anchor",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_interact_dragon_egg(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        """Interact with a Dragon Egg at `pos` on an open timeline (teleports deterministically and triggers block updates)."""
        return self.call(
            "timeline_interact_dragon_egg",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_set_boat_input(
        self, timeline_id: int, entity_id: int, thrust: Sequence[float]
    ) -> Dict[str, Any]:
        """Apply `[forward, strafe]` (or `[vx, vz]`) boat steering thrust to a Boat/Chest Boat entity on an open timeline."""
        return self.call(
            "timeline_set_boat_input",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "thrust": [float(thrust[0]), float(thrust[1])],
            },
        )

    def timeline_interact_vault(
        self,
        timeline_id: int,
        pos: Sequence[int],
        player: str = "p1",
        key_item: str = "trial_key",
    ) -> Dict[str, Any]:
        """Unlock a Trial Chamber Vault at `pos` for `player` using `key_item` ('trial_key' or 'ominous_trial_key')."""
        return self.call(
            "timeline_interact_vault",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "player": str(player),
                "key_item": str(key_item),
            },
        )

    def timeline_cure_villager(
        self,
        timeline_id: int,
        entity_id: int,
        fast_ticks: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Start curing a Zombie Villager entity on an open timeline (Weakness + Golden Apple; optional `fast_ticks`)."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
        }
        if fast_ticks is not None:
            params["fast_ticks"] = int(fast_ticks)
        return self.call("timeline_cure_villager", params)

    def timeline_apply_ominous_bottle(
        self,
        timeline_id: int,
        amplifier: int = 0,
    ) -> Dict[str, Any]:
        """Apply Bad Omen (Ominous Bottle I..V, `amplifier=0..4`) to trigger Trial Omen / Raid Omen on an open timeline."""
        return self.call(
            "timeline_apply_ominous_bottle",
            {
                "timeline_id": int(timeline_id),
                "amplifier": int(amplifier),
            },
        )

    def timeline_ring_bell(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Ring a Bell block at `pos` on an open timeline (emits vibration, highlights raiders, updates villagers)."""
        return self.call(
            "timeline_ring_bell",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_reel_fishing_bobber(
        self,
        timeline_id: int,
        entity_id: int,
    ) -> Dict[str, Any]:
        """Reel in a Fishing Bobber entity on an open timeline (yields catch/loot or pulls hooked entity)."""
        return self.call(
            "timeline_reel_fishing_bobber",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
            },
        )

    def timeline_damage_mob(
        self,
        timeline_id: int,
        entity_id: int,
        amount: float = 1.0,
    ) -> Dict[str, Any]:
        """Deal `amount` damage to a living mob entity on an open timeline (triggers drops, Infested/Oozing/Weaving/Wind Charged effects, Creaking resin)."""
        return self.call(
            "timeline_damage_mob",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "amount": float(amount),
            },
        )

    def timeline_ignite_block(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str = "flint_and_steel",
    ) -> Dict[str, Any]:
        """Ignite a block or Nether Portal frame at `pos` using `flint_and_steel` or `fire_charge` on an open timeline."""
        return self.call(
            "timeline_ignite_block",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "item": str(item),
            },
        )

    def timeline_repair_iron_golem(
        self,
        timeline_id: int,
        entity_id: int,
    ) -> Dict[str, Any]:
        """Repair a damaged Iron Golem by +25 HP (one Iron Ingot) on an open timeline, updating its crackiness tier."""
        return self.call(
            "timeline_repair_iron_golem",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
            },
        )

    def timeline_equip_mob(
        self,
        timeline_id: int,
        entity_id: int,
        item: str,
        frost_walker_level: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Equip an item/armor (e.g. `iron_helmet`, `carved_pumpkin`, `diamond_boots` with optional `frost_walker_level`) onto a living mob on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
            "item": str(item),
        }
        if frost_walker_level is not None:
            params["frost_walker_level"] = int(frost_walker_level)
        return self.call("timeline_equip_mob", params)

    def timeline_set_mob_immunity(
        self,
        timeline_id: int,
        entity_id: int,
        immune_to_zombification: bool = True,
    ) -> Dict[str, Any]:
        """Toggle `IsImmuneToZombification` on a Piglin, Piglin Brute, or Hoglin on an open timeline."""
        return self.call(
            "timeline_set_mob_immunity",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "immune_to_zombification": bool(immune_to_zombification),
            },
        )

    def timeline_throw_potion(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Sequence[float],
        potion: str = "water",
    ) -> Dict[str, Any]:
        """Spawn and throw a Splash Potion projectile at `pos` with velocity `vel` on an open timeline."""
        return self.call(
            "timeline_throw_potion",
            {
                "timeline_id": int(timeline_id),
                "pos": [float(pos[0]), float(pos[1]), float(pos[2])],
                "vel": [float(vel[0]), float(vel[1]), float(vel[2])],
                "potion": str(potion),
            },
        )

    def timeline_campfire_add_item(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str,
    ) -> Dict[str, Any]:
        """Place a raw food item onto a lit Campfire at `pos` on an open timeline (up to 4 slots, 600 GT cook time)."""
        return self.call(
            "timeline_campfire_add_item",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "item": str(item),
            },
        )

    def timeline_extinguish_campfire(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Extinguish a lit Campfire / Soul Campfire at `pos` on an open timeline (drops cooking items & updates observers)."""
        return self.call(
            "timeline_extinguish_campfire",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_insert_ender_eye(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Insert an Eye of Ender into an End Portal Frame at `pos` (emits comparator SS 15 & activates 12-frame End Portal)."""
        return self.call(
            "timeline_insert_ender_eye",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_break_tripwire(
        self,
        timeline_id: int,
        pos: Sequence[int],
        with_shears: bool = False,
    ) -> Dict[str, Any]:
        """Break a Tripwire block at `pos` (`with_shears=True` disarms silently; `False` pulses attached Tripwire Hooks)."""
        return self.call(
            "timeline_break_tripwire",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "with_shears": bool(with_shears),
            },
        )

    def timeline_villager_trade(
        self,
        timeline_id: int,
        entity_id: int,
        base_price: int = 32,
        price_multiplier: float = 0.2,
        execute: bool = True,
    ) -> Dict[str, Any]:
        """Quote or execute a Villager trade on an open timeline (demand pricing, curing discount, trade lock & restock state)."""
        return self.call(
            "timeline_villager_trade",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "base_price": int(base_price),
                "price_multiplier": float(price_multiplier),
                "execute": bool(execute),
            },
        )

    def timeline_set_spawner_mob(
        self,
        timeline_id: int,
        pos: Sequence[int],
        mob: str,
        delay: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Configure a Monster Spawner at `pos` with target `mob` and optional spawn `delay` ticks on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            "mob": str(mob),
        }
        if delay is not None:
            params["delay"] = int(delay)
        return self.call("timeline_set_spawner_mob", params)

    def timeline_scrape_copper(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Axe-scrape wax or one oxidation stage off a Copper block / Copper Bulb / Copper Chest at `pos` on an open timeline."""
        return self.call(
            "timeline_scrape_copper",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_brush_armadillo(
        self,
        timeline_id: int,
        entity_id: int,
        brush_durability: int = 64,
    ) -> Dict[str, Any]:
        """Brush an Armadillo entity to drop an Armadillo Scute and consume brush durability on an open timeline."""
        return self.call(
            "timeline_brush_armadillo",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "brush_durability": int(brush_durability),
            },
        )

    def timeline_reflect_fireball(
        self,
        timeline_id: int,
        entity_id: int,
        dir: Optional[Sequence[float]] = None,
    ) -> Dict[str, Any]:
        """Deflect/reflect a Ghast Large Fireball projectile along optional 3D direction vector `dir` on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
        }
        if dir is not None:
            params["dir"] = [float(dir[0]), float(dir[1]), float(dir[2])]
        return self.call("timeline_reflect_fireball", params)

    def timeline_interact_piglin_trigger(
        self,
        timeline_id: int,
        pos: Sequence[int],
        action: str = "open_container",
    ) -> Dict[str, Any]:
        """Trigger Piglin aggro (e.g. `open_container`, `break_gold`) near `pos` on an open timeline."""
        return self.call(
            "timeline_interact_piglin_trigger",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "action": str(action),
            },
        )

    def timeline_provoke_zombified_piglins(
        self,
        timeline_id: int,
        entity_id: Optional[int] = None,
        pos: Optional[Sequence[Union[int, float]]] = None,
        anger_ticks: int = 600,
    ) -> Dict[str, Any]:
        """Provoke a Zombified Piglin (and nearby pack) on an open timeline (`entity_id` and/or `pos`, `anger_ticks`)."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "anger_ticks": int(anger_ticks),
        }
        if entity_id is not None:
            params["entity_id"] = int(entity_id)
        if pos is not None:
            p_vals = []
            for v in pos[:3]:
                fv = float(v)
                p_vals.append(int(fv) if fv.is_integer() else fv)
            params["pos"] = p_vals
        return self.call("timeline_provoke_zombified_piglins", params)

    def timeline_eat_cake(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        """Eat one slice of a Cake at `pos` on an open timeline (steps `bites=0..6`, comparator SS `14..2`, removes on bite 7)."""
        return self.call(
            "timeline_eat_cake",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
            },
        )

    def timeline_set_shulker_peek(
        self,
        timeline_id: int,
        entity_id: int,
        peek: int,
    ) -> Dict[str, Any]:
        """Set a Shulker entity's shell peek opening (`0..100`) on an open timeline."""
        return self.call(
            "timeline_set_shulker_peek",
            {
                "timeline_id": int(timeline_id),
                "entity_id": int(entity_id),
                "peek": int(peek),
            },
        )

    def timeline_enderman_block(
        self,
        timeline_id: int,
        entity_id: int,
        action: str = "pickup",
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        """Command an Enderman entity to `'pickup'` or `'place'` a carryable block at optional `pos` on an open timeline."""
        params: Dict[str, Any] = {
            "timeline_id": int(timeline_id),
            "entity_id": int(entity_id),
            "action": str(action),
        }
        if pos is not None:
            params["pos"] = [int(pos[0]), int(pos[1]), int(pos[2])]
        return self.call("timeline_enderman_block", params)

    def timeline_compost_item(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str,
    ) -> Dict[str, Any]:
        """Attempt to compost `item` into a Composter at `pos` on an open timeline (advances fill level 0..8 -> bone meal)."""
        return self.call(
            "timeline_compost_item",
            {
                "timeline_id": int(timeline_id),
                "pos": [int(pos[0]), int(pos[1]), int(pos[2])],
                "item": str(item),
            },
        )

    def open_timeline(
        self,
        circuit: Any,
        version: Optional[str] = None,
        keyframe_interval: int = 16,
        bedrock_seed: int = 0,
        actions: Optional[List[Dict[str, Any]]] = None,
        world_seed: Optional[int] = None,
    ) -> TimelineSession:
        """Create a `TimelineSession` context manager that reliably closes its engine handle on exit."""
        return TimelineSession(
            self,
            circuit,
            version=version,
            keyframe_interval=keyframe_interval,
            bedrock_seed=bedrock_seed,
            actions=actions,
            world_seed=world_seed,
        )

    def open_jit(
        self,
        circuit: Any,
        version: Optional[str] = None,
    ) -> JitSession:
        """Create a `JitSession` context manager that compiles the circuit on enter and closes `jit_id` on exit."""
        return JitSession(self, circuit, version=version)

    def verify_golden_vcd(
        self,
        circuit: Any,
        vcd_path: Union[str, Path],
        *,
        ticks: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        ports: Optional[Sequence[str]] = None,
        world_seed: Optional[int] = None,
        tolerance_gt: int = 0,
    ) -> Dict[str, Any]:
        """Simulate `circuit` and compare its recorded port waveform against a golden IEEE 1364 `.vcd` file or text."""
        from .dsl import diff_waveforms, parse_vcd

        c_dict = _coerce_circuit(circuit)
        golden = parse_vcd(vcd_path)
        sim_ticks = int(ticks) if ticks is not None else max(0, int(golden.get("ticks", 1)) - 1)
        port_filter = {str(p) for p in ports} if ports is not None else None

        in_ports = list(c_dict.get("inputs") or [])
        out_ports = list(c_dict.get("outputs") or [])
        in_names = {str(p.get("name", "")) for p in in_ports}
        out_names = {str(p.get("name", "")) for p in out_ports}
        colliding = in_names & out_names

        channel_specs: List[Tuple[str, str, Any, bool]] = []
        for p in in_ports:
            pname = str(p.get("name") or "")
            if not pname:
                continue
            ch_name = f"IN:{pname}" if pname in colliding else pname
            if port_filter is not None and pname not in port_filter and ch_name not in port_filter:
                continue
            pos = p.get("pos")
            ptup = (int(pos[0]), int(pos[1]), int(pos[2])) if pos and len(pos) >= 3 else None
            channel_specs.append((ch_name, "input", (pname, ptup), str(p.get("kind", "")) == "analog"))

        for p in out_ports:
            pname = str(p.get("name") or "")
            if not pname:
                continue
            ch_name = f"OUT:{pname}" if pname in colliding else pname
            if port_filter is not None and pname not in port_filter and ch_name not in port_filter:
                continue
            pos = p.get("pos")
            ptup = (int(pos[0]), int(pos[1]), int(pos[2])) if pos and len(pos) >= 3 else None
            channel_specs.append((ch_name, "output", (pname, ptup), str(p.get("kind", "")) == "analog"))

        channels: Dict[str, List[int]] = {spec[0]: [] for spec in channel_specs}
        analog_set = {spec[0] for spec in channel_specs if spec[3]}

        with self.open_timeline(
            c_dict,
            version=version,
            keyframe_interval=max(4, min(16, sim_ticks or 4)),
            actions=actions or [],
            world_seed=world_seed,
        ) as tl:
            st0 = (tl.open_result or {}).get("state") or tl.state()
            block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
            for b in st0.get("blocks") or []:
                pos = b.get("pos")
                if pos and len(pos) >= 3:
                    block_map[(int(pos[0]), int(pos[1]), int(pos[2]))] = b

            def _rec(outs: Dict[str, Any]) -> None:
                for ch_name, kind, ref, _hint in channel_specs:
                    pname, ptup = ref
                    if kind == "output" and pname in outs:
                        val = int(outs[pname])
                    else:
                        val = _client_sample_block_signal(block_map.get(ptup) if ptup is not None else None)
                    channels[ch_name].append(val)
                    if val > 1:
                        analog_set.add(ch_name)

            _rec(st0.get("outputs") or {})
            for _gt in range(1, sim_ticks + 1):
                delta = tl.step_delta(1)
                for rpos in delta.get("removed_positions") or []:
                    if rpos and len(rpos) >= 3:
                        block_map.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
                for cb in delta.get("changed_blocks") or []:
                    cpos = cb.get("pos")
                    if cpos and len(cpos) >= 3:
                        block_map[(int(cpos[0]), int(cpos[1]), int(cpos[2]))] = cb
                _rec(delta.get("outputs") or {})

        actual_wf: Dict[str, Any] = {
            "circuit": str(c_dict.get("name") or "circuit"),
            "ticks": sim_ticks,
            "gt_range": [0, sim_ticks],
            "channels": channels,
            "analog_channels": sorted(analog_set),
        }
        diff_res = diff_waveforms(golden, actual_wf, tolerance_gt=int(tolerance_gt))
        return {
            "verified": bool(diff_res["match"]),
            "match": bool(diff_res["match"]),
            "mismatch_count": int(diff_res["mismatch_count"]),
            "first_mismatch": diff_res["first_mismatch"],
            "mismatches": diff_res["mismatches"],
            "channels_compared": diff_res["channels_compared"],
            "tolerance_gt": int(tolerance_gt),
            "summary": diff_res["summary"],
            "ticks": sim_ticks,
            "version": str(version or c_dict.get("version") or "java_1_21_4"),
            "golden": golden,
            "actual": actual_wf,
        }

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

    def analyze_beacons_conduits(
        self,
        circuit: Dict[str, Any],
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        """Analyze Beacon pyramids (level 0..4, sky beam clearance, stained-glass tint, range, effect duration)
        and Conduit prismarine frames (3x3x3 water cube, frame block count, active/hostile-attack status, range)."""
        rep = self.analyze_world_logic(circuit, version=version, environment=environment)
        beacons = list(rep.get("beacons") or [])
        conduits = list(rep.get("conduits") or [])
        beacon_count = len(beacons)
        active_beacons = sum(
            1 for b in beacons if int(b.get("level", 0)) > 0 and bool(b.get("beam_clear", False))
        )
        max_beacon_level = max((int(b.get("level", 0)) for b in beacons), default=0)
        conduit_count = len(conduits)
        active_conduits = sum(1 for c in conduits if bool(c.get("active", False)))
        attacking_conduits = sum(1 for c in conduits if bool(c.get("attacks_hostiles", False)))

        bc_warnings: List[str] = []
        for w in rep.get("warnings") or []:
            ws = str(w)
            low = ws.lower()
            if "beacon" in low or "conduit" in low or "pyramid" in low or "prismarine" in low:
                bc_warnings.append(ws)
        for b in beacons:
            pos = b.get("pos")
            if not bool(b.get("beam_clear", False)):
                msg = f"Beacon at {pos} has a blocked sky beam."
                if msg not in bc_warnings:
                    bc_warnings.append(msg)
            elif int(b.get("level", 0)) == 0:
                msg = f"Beacon at {pos} has an incomplete pyramid base (level 0)."
                if msg not in bc_warnings:
                    bc_warnings.append(msg)
        for c in conduits:
            pos = c.get("pos")
            if not bool(c.get("water_cube_ok", False)):
                msg = f"Conduit at {pos} is missing a complete 3x3x3 water cube."
                if msg not in bc_warnings:
                    bc_warnings.append(msg)
            elif int(c.get("frame_blocks", 0)) < 16:
                msg = f"Conduit at {pos} needs >= 16 prismarine/sea_lantern frame blocks (found {int(c.get('frame_blocks', 0))})."
                if msg not in bc_warnings:
                    bc_warnings.append(msg)

        summary = (
            f"Beacons: {active_beacons}/{beacon_count} active (max L{max_beacon_level}); "
            f"Conduits: {active_conduits}/{conduit_count} active ({attacking_conduits} attacking)"
        )
        return {
            "version": rep.get("version"),
            "beacon_count": beacon_count,
            "active_beacons": active_beacons,
            "max_beacon_level": max_beacon_level,
            "beacons": beacons,
            "conduit_count": conduit_count,
            "active_conduits": active_conduits,
            "attacking_conduits": attacking_conduits,
            "conduits": conduits,
            "warnings": bc_warnings,
            "summary": summary,
        }

    def run_until(
        self,
        circuit: Dict[str, Any],
        condition: Any,
        max_ticks: int = 200,
        actions: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        include_subticks: bool = True,
    ) -> Dict[str, Any]:
        """Step a timeline 1 GT at a time via `timeline_step_delta` until `condition` matches or `max_ticks` elapses.

        `condition` accepts EITHER:
          - A Python callable `condition(snapshot) -> bool`, OR
          - A declarative dict:
            - `{"type": "port", "port": "Y", "op": "==", "value": 1}`
            - `{"type": "block_change", "pos": [x, y, z]}`
            - `{"type": "block_state", "pos": [x, y, z], "field": "lit", "op": "==", "value": True}`
            - `{"type": "container_items", "pos": [x, y, z], "op": ">=", "count": 64, "item": None}`
            - `{"type": "entity_count", "entity_type": None, "op": "==", "count": 0}`
        """
        is_fn = callable(condition)
        if not is_fn and not isinstance(condition, dict):
            raise TypeError(
                f"run_until 'condition' must be a callable or declarative condition dict; got {type(condition).__name__}"
            )
        max_t = max(0, int(max_ticks))
        c_dict = _coerce_circuit(circuit)

        tl = self.timeline_open(
            c_dict,
            version=version,
            keyframe_interval=max(8, min(32, max_t or 8)),
            actions=actions or [],
            world_seed=world_seed,
        )
        tid = int(tl["timeline_id"])
        try:
            st0 = tl.get("state") or self.timeline_state(tid)
            block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
            for b in st0.get("blocks") or []:
                bp = b.get("pos")
                if bp and len(bp) >= 3:
                    block_map[(int(bp[0]), int(bp[1]), int(bp[2]))] = dict(b)
            initial_block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {
                k: dict(v) for k, v in block_map.items()
            }

            def _index_invs(inv_list: Any) -> Dict[Tuple[int, int, int], Dict[str, Any]]:
                out: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
                for iv in inv_list or []:
                    if isinstance(iv, dict) and iv.get("pos") and len(iv["pos"]) >= 3:
                        ip = iv["pos"]
                        out[(int(ip[0]), int(ip[1]), int(ip[2]))] = iv
                return out

            cur_gt = int(st0.get("gt", 0))
            cur_outputs: Dict[str, Any] = dict(st0.get("outputs") or {})
            cur_invs_list: List[Dict[str, Any]] = list(st0.get("inventories") or [])
            inv_map = _index_invs(cur_invs_list)
            cur_entities: List[Dict[str, Any]] = list(st0.get("entities") or [])
            cur_quiescent = bool(st0.get("quiescent", False))
            cur_burnout = int(st0.get("burnout_count", 0))
            cur_items_lost = int(st0.get("items_lost", 0))
            last_changed: List[Dict[str, Any]] = []
            last_removed: List[List[int]] = []

            def _make_snapshot() -> Dict[str, Any]:
                return {
                    "gt": cur_gt,
                    "outputs": dict(cur_outputs),
                    "blocks": block_map,
                    "block_list": list(block_map.values()),
                    "initial_blocks": initial_block_map,
                    "inventories": inv_map,
                    "inventory_list": list(cur_invs_list),
                    "entities": list(cur_entities),
                    "entity_count": len(cur_entities),
                    "changed_blocks": list(last_changed),
                    "removed_positions": list(last_removed),
                    "quiescent": cur_quiescent,
                    "burnout_count": cur_burnout,
                    "items_lost": cur_items_lost,
                }

            def _check() -> Tuple[bool, Dict[str, Any]]:
                snap = _make_snapshot()
                if is_fn:
                    ok = bool(condition(snap))
                    return ok, {"type": "callable", "gt": cur_gt, "matched": ok}
                return _eval_declarative_condition(condition, snap)

            matched, matched_detail = _check()
            if not matched:
                for step_i in range(1, max_t + 1):
                    delta = self.timeline_step_delta(tid, 1)
                    last_removed = list(delta.get("removed_positions") or [])
                    last_changed = list(delta.get("changed_blocks") or [])
                    for rpos in last_removed:
                        if rpos and len(rpos) >= 3:
                            block_map.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
                    for cb in last_changed:
                        cp = cb.get("pos")
                        if cp and len(cp) >= 3:
                            block_map[(int(cp[0]), int(cp[1]), int(cp[2]))] = dict(cb)
                    cur_gt = int(delta.get("gt", step_i))
                    cur_outputs = dict(delta.get("outputs") or {})
                    if "inventories" in delta:
                        cur_invs_list = list(delta.get("inventories") or [])
                        inv_map = _index_invs(cur_invs_list)
                    if "entities" in delta:
                        cur_entities = list(delta.get("entities") or [])
                    cur_quiescent = bool(delta.get("quiescent", False))
                    cur_burnout = int(delta.get("burnout_count", 0))
                    cur_items_lost = int(delta.get("items_lost", 0))
                    matched, matched_detail = _check()
                    if matched:
                        break

            subticks: List[Dict[str, Any]] = []
            if matched and include_subticks:
                sub_rep = self.timeline_subticks(tid, cur_gt)
                subticks = list(sub_rep.get("events") or [])
        finally:
            self.timeline_close(tid)

        reason = (
            f"Condition matched at GT {cur_gt}"
            if matched
            else f"Condition not met within max_ticks={max_t}"
        )
        return {
            "matched": matched,
            "trigger_gt": cur_gt if matched else None,
            "ticks_run": cur_gt,
            "max_ticks": max_t,
            "reason": reason,
            "outputs": dict(cur_outputs),
            "matched_detail": matched_detail,
            "subticks": subticks,
            "entity_count": len(cur_entities),
        }
