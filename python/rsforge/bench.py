"""Unified, super-easy RSEngineMC Benchmark Suite (Native Engine, JIT, Verify, Hill-Climb, Physics, World-Logic, WASM).

Run from CLI:
    python -m rsforge.cli bench                        # full native + synthesis + WASM suite
    python -m rsforge.cli bench --quick                # fast < 1s smoke benchmark
    python -m rsforge.cli bench --suite jit --json     # JSON output for CI / agents
    python -m rsforge.cli bench --save baseline.json   # save snapshot
    python -m rsforge.cli bench --compare baseline.json
"""

from __future__ import annotations

import concurrent.futures
import json
import os
import platform
import shutil
import subprocess
import time
from pathlib import Path
from typing import Any, Dict, List, Optional

from .client import RedstoneEngine
from .dsl import CircuitBuilder


def _format_val(value: float, unit: str) -> str:
    if unit in ("TPS", "verifications/sec", "vectors/sec"):
        if value >= 1_000_000_000.0:
            return f"{value / 1_000_000_000.0:.2f}B"
        if value >= 1_000_000.0:
            return f"{value / 1_000_000.0:.2f}M"
        if value >= 1_000.0:
            return f"{value / 1_000.0:.1f}K"
        return f"{value:.1f}"
    if value >= 100.0:
        return f"{value:.1f}"
    if value >= 1.0:
        return f"{value:.2f}"
    return f"{value:.4f}"


def _higher_is_better(unit: str) -> bool:
    return unit in ("TPS", "verifications/sec", "vectors/sec", "x")


def run_wasm_bench(repo_root: Optional[Path] = None, quick: bool = False) -> List[Dict[str, Any]]:
    """Run active-switching Node.js WebAssembly benchmark via `studio/rsforge.wasm` if Node & WASM exist."""
    root = repo_root or Path(__file__).resolve().parents[2]
    wasm_path = root / "studio" / "rsforge.wasm"
    node_bin = shutil.which("node")
    if not wasm_path.exists() or not node_bin:
        return []
    ticks = 500_000 if quick else 2_000_000
    v_ticks = 2_000 if quick else 10_000
    script = f"""
import fs from 'fs';
const bytes = fs.readFileSync({json.dumps(str(wasm_path))});
const {{ instance }} = await WebAssembly.instantiate(bytes, {{}});
const ex = instance.exports;
const enc = new TextEncoder();
const dec = new TextDecoder();
let id = 1;
function rpc(method, params = {{}}) {{
  const buf = enc.encode(JSON.stringify({{ id: id++, method, params }}));
  const ptr = ex.alloc(buf.length);
  new Uint8Array(ex.memory.buffer, ptr, buf.length).set(buf);
  const rptr = ex.rpc_call(ptr, buf.length);
  const rlen = ex.rpc_result_len();
  const str = dec.decode(new Uint8Array(ex.memory.buffer, rptr, rlen));
  ex.dealloc(ptr, buf.length);
  const parsed = JSON.parse(str);
  if (!parsed.ok) throw new Error(parsed.error);
  return parsed.result;
}}
const pipe = rpc('get_template', {{ name: 'cpu_pipeline_32' }});
const jc = rpc('jit_compile', {{ circuit: pipe, version: 'java_1_21' }});
// Warm up V8 Liftoff->TurboFan WASM compiler on the active fast path (>=32 ticks) before timing
rpc('jit_bench_active', {{ jit_id: jc.jit_id, ticks: 8192 }});
const t0 = process.hrtime.bigint();
rpc('jit_bench_active', {{ jit_id: jc.jit_id, ticks: {ticks} }});
const dtJ = Number(process.hrtime.bigint() - t0) / 1e9;
const vTicks = {v_ticks};
const simOpen = rpc('sim_open', {{ circuit: pipe, version: 'java_1_21' }});
let dtV;
try {{
  rpc('sim_bench_active', {{ session_id: simOpen.session_id, ticks: 256 }});
  const t1 = process.hrtime.bigint();
  rpc('sim_bench_active', {{ session_id: simOpen.session_id, ticks: vTicks }});
  dtV = Number(process.hrtime.bigint() - t1) / 1e9;
}} catch (_e) {{
  const t1 = process.hrtime.bigint();
  rpc('voxel_bench_active', {{ circuit: pipe, version: 'java_1_21', ticks: vTicks }});
  dtV = Number(process.hrtime.bigint() - t1) / 1e9;
}} finally {{
  rpc('sim_close', {{ session_id: simOpen.session_id }});
}}
rpc('jit_close', {{ jit_id: jc.jit_id }});
const jitTps = {ticks} / Math.max(dtJ, 1e-9);
const voxTps = vTicks / Math.max(dtV, 1e-9);
console.log(JSON.stringify([
  {{ name: 'wasm_jit_cpu_pipeline_32', category: 'wasm', value: jitTps, unit: 'TPS', elapsed_ms: dtJ * 1000, detail: `active toggle {ticks} GT | Voxel=${{voxTps.toFixed(0)}} TPS | Speedup=${{(jitTps/voxTps).toFixed(1)}}x` }},
  {{ name: 'wasm_voxel_cpu_pipeline_32', category: 'wasm', value: voxTps, unit: 'TPS', elapsed_ms: dtV * 1000, detail: `active toggle ${{vTicks}} GT in browser WASM` }}
]));
"""
    try:
        proc = subprocess.run(
            [node_bin, "--input-type=module", "-e", script],
            capture_output=True,
            text=True,
            timeout=60,
            check=True,
        )
        return json.loads(proc.stdout.strip())
    except Exception as exc:
        return [
            {
                "name": "wasm_jit_cpu_pipeline_32",
                "category": "wasm",
                "value": 0.0,
                "unit": "TPS",
                "elapsed_ms": 0.0,
                "detail": f"skipped ({exc})",
            }
        ]


def run_synthesis_bench(eng: RedstoneEngine, quick: bool = False) -> List[Dict[str, Any]]:
    """Run from-scratch redstone gate synthesis benchmarks via Rust hill-climber."""
    tasks = [
        ("synth_not", "Y = !A", 1, ((0, 0, 0), (4, 2, 0)), 400 if quick else 800),
        ("synth_or", "Y = A | B", 2, ((0, 0, 0), (3, 2, 2)), 500 if quick else 1000),
    ]
    if not quick:
        tasks.append(("synth_nor", "Y = !(A | B)", 2, ((0, 0, 0), (5, 2, 2)), 2000))
    out: List[Dict[str, Any]] = []
    for name, spec, n_in, bounds, steps in tasks:
        b = CircuitBuilder(name)
        mx, _my, mz = bounds[1]
        b.floor(0, 0, mx, mz)
        if n_in == 1:
            b.input_lever("A", 0, 1, 0)
            b.output_lamp("Y", mx, 1, 0)
        else:
            b.input_lever("A", 0, 1, 0)
            b.input_lever("B", 0, 1, mz)
            b.output_lamp("Y", mx, 1, mz // 2)
        res = eng.hill_climb(
            b.build(),
            spec=spec,
            objective="volume",
            strategy="hybrid",
            steps=steps,
            restarts=2 if quick else 4,
            seed=77,
            editable_bounds=bounds,
            allow_analog=False,
        )
        bm = res["best_metrics"]
        out.append(
            {
                "name": name,
                "category": "optimize",
                "value": float(res["elapsed_ms"]),
                "unit": "ms",
                "elapsed_ms": float(res["elapsed_ms"]),
                "detail": f"verified={bm['verified']} | acc={bm['accuracy']*100:.0f}% | vol={bm['volume']} | lat={bm['worst_latency_gt']} GT | evals={res['evaluations']}",
            }
        )
    return out


def run_timeline_delta_bench(eng: RedstoneEngine, quick: bool = False) -> List[Dict[str, Any]]:
    """Measure live per-tick `timeline_step_delta(1)` throughput on an active moving flying machine.

    Uses pure-Rust `bench_timeline_delta` RPC when supported by the compiled binary (zero per-tick
    stdio serialization overhead), with graceful fallback to the Python RPC stepping loop.
    """
    rust_ticks = 500 if quick else 2000
    try:
        rep = eng.bench_timeline_delta(
            template="flying_machine_2way",
            version="java_1_21_4",
            ticks=rust_ticks,
            keyframe_interval=16,
            include_json=False,
        )
        ticks_done = int(rep.get("ticks") or rust_ticks)
        elapsed_ms = float(rep.get("elapsed_ms") or 0.0)
        tps = float(rep.get("tps") or (ticks_done / max(elapsed_ms / 1000.0, 1e-9)))
        ms_per_frame = float(rep.get("ms_per_frame") or (elapsed_ms / max(1, ticks_done)))
        total_changed = int(rep.get("total_changed", rep.get("changed_blocks", 0)))
        total_removed = int(rep.get("total_removed", rep.get("removed_positions", 0)))
        return [
            {
                "name": "timeline_step_delta",
                "category": "physics",
                "value": tps,
                "unit": "TPS",
                "elapsed_ms": elapsed_ms,
                "detail": (
                    f"flying_machine_2way native ({ticks_done} GT, {ms_per_frame:.4f} ms/frame, "
                    f"{total_changed} changed, {total_removed} removed)"
                ),
            }
        ]
    except Exception:
        pass

    ticks = 100 if quick else 200
    fm = eng.get_template("flying_machine_2way")
    tl = eng.timeline_open(
        fm,
        version="java_1_21_4",
        keyframe_interval=16,
        actions=[{"gt": 0, "type": "set_input", "port": "LAUNCH", "value": 1}],
    )
    tid = int(tl["timeline_id"])
    total_changed = 0
    total_removed = 0
    try:
        t0 = time.perf_counter()
        for _ in range(ticks):
            delta = eng.timeline_step_delta(tid, 1)
            total_changed += len(delta.get("changed_blocks") or [])
            total_removed += len(delta.get("removed_positions") or [])
        dt = max(time.perf_counter() - t0, 1e-9)
    finally:
        eng.timeline_close(tid)

    tps = float(ticks) / dt
    elapsed_ms = dt * 1000.0
    ms_per_frame = elapsed_ms / float(ticks)
    return [
        {
            "name": "timeline_step_delta",
            "category": "physics",
            "value": tps,
            "unit": "TPS",
            "elapsed_ms": elapsed_ms,
            "detail": (
                f"flying_machine_2way ({ticks} GT, {ms_per_frame:.3f} ms/frame, "
                f"{total_changed} changed, {total_removed} removed)"
            ),
        }
    ]


def run_benchmarks(
    engine: Optional[RedstoneEngine] = None,
    *,
    suite: str = "all",
    quick: bool = False,
    filter: Optional[str] = None,
    include_wasm: bool = True,
    include_synth: bool = False,
    parallel_wasm: bool = False,
) -> Dict[str, Any]:
    """Run unified RSEngineMC benchmarks and return a structured JSON-ready dict."""
    t_start = time.perf_counter()
    suite_l = (suite or "all").strip().lower()
    cat_filter = None if suite_l in ("all", "native") else suite_l

    own_eng = engine is None
    wasm_executor: Optional[concurrent.futures.ThreadPoolExecutor] = None
    wasm_future: Optional[concurrent.futures.Future[List[Dict[str, Any]]]] = None
    if parallel_wasm and include_wasm and suite_l == "all":
        # Optional P6 startup overlap (disabled by default to keep native/WASM timings free of V8 CPU contention)
        wasm_executor = concurrent.futures.ThreadPoolExecutor(
            max_workers=1, thread_name_prefix="rsforge-wasm-bench"
        )
        wasm_future = wasm_executor.submit(run_wasm_bench, quick=quick)

    eng = engine or RedstoneEngine().start()
    try:
        metrics: List[Dict[str, Any]] = []
        if suite_l not in ("wasm", "timeline"):
            native_rep = eng.bench(quick=quick, filter=filter)
            for m in native_rep.get("metrics", []):
                if cat_filter and m.get("category") != cat_filter:
                    continue
                metrics.append(m)
        if suite_l in ("all", "native", "physics", "timeline"):
            for m in run_timeline_delta_bench(eng, quick=quick):
                if filter and filter.lower() not in m["name"].lower():
                    continue
                metrics.append(m)
        if include_synth and suite_l in ("all", "optimize"):
            for m in run_synthesis_bench(eng, quick=quick):
                if filter and filter.lower() not in m["name"].lower():
                    continue
                metrics.append(m)
        if include_wasm and suite_l in ("all", "wasm"):
            wasm_metrics = wasm_future.result() if wasm_future is not None else run_wasm_bench(quick=quick)
            for m in wasm_metrics:
                if filter and filter.lower() not in m["name"].lower():
                    continue
                metrics.append(m)
        ping_info = eng.ping()
    finally:
        if wasm_executor is not None:
            wasm_executor.shutdown(wait=True)
        if own_eng:
            eng.close()

    total_ms = (time.perf_counter() - t_start) * 1000.0
    return {
        "engine": ping_info.get("engine", "rsforge"),
        "version": ping_info.get("version", "0.3.0"),
        "suite": suite_l,
        "quick": bool(quick),
        "filter": filter,
        "platform": f"{platform.system()} {platform.machine()} ({os.cpu_count() or 1} cores)",
        "total_elapsed_ms": round(total_ms, 2),
        "metrics": metrics,
    }


def compare_reports(current: Dict[str, Any], baseline: Dict[str, Any]) -> List[Dict[str, Any]]:
    """Compute speedup / regression ratios between `current` and a saved `baseline` benchmark JSON."""
    base_map = {m["name"]: m for m in baseline.get("metrics", [])}
    rows: List[Dict[str, Any]] = []
    for m in current.get("metrics", []):
        name = m["name"]
        val = float(m.get("value", 0.0))
        unit = str(m.get("unit", ""))
        b = base_map.get(name)
        ratio = None
        if b is not None:
            bval = float(b.get("value", 0.0))
            if val > 0.0 and bval > 0.0:
                ratio = (val / bval) if _higher_is_better(unit) else (bval / val)
        rows.append(
            {
                "name": name,
                "category": m.get("category", ""),
                "value": val,
                "unit": unit,
                "baseline": float(b["value"]) if b is not None else None,
                "speedup_x": round(ratio, 2) if ratio is not None else None,
                "detail": m.get("detail", ""),
            }
        )
    return rows


def format_bench_table(
    report: Dict[str, Any],
    *,
    baseline: Optional[Dict[str, Any]] = None,
    markdown: bool = False,
) -> str:
    """Render clean ASCII or GitHub Markdown benchmark summary table."""
    rows = compare_reports(report, baseline) if baseline else [
        {
            "name": m["name"],
            "category": m.get("category", ""),
            "value": float(m.get("value", 0.0)),
            "unit": str(m.get("unit", "")),
            "baseline": None,
            "speedup_x": None,
            "detail": m.get("detail", ""),
        }
        for m in report.get("metrics", [])
    ]
    if markdown:
        header = "| Benchmark | Category | Result | Delta | Details |" if baseline else "| Benchmark | Category | Result | Details |"
        sep = "|---|---|---|---|---|" if baseline else "|---|---|---|---|"
        lines = [header, sep]
        for r in rows:
            res_s = f"{_format_val(r['value'], r['unit'])} {r['unit']}".strip()
            if baseline:
                if r["speedup_x"] is not None:
                    d_s = f"**{r['speedup_x']:.2f}x**"
                elif r["baseline"] is None:
                    d_s = "(new)"
                else:
                    d_s = "-"
                lines.append(f"| `{r['name']}` | {r['category']} | **{res_s}** | {d_s} | {r['detail']} |")
            else:
                lines.append(f"| `{r['name']}` | {r['category']} | **{res_s}** | {r['detail']} |")
        return "\n".join(lines)

    lines = [
        f"RSEngineMC Benchmark Suite ({report.get('platform', '')}, suite={report.get('suite')}, quick={report.get('quick')})",
        "-" * 104,
    ]
    for r in rows:
        res_s = f"{_format_val(r['value'], r['unit'])} {r['unit']}".strip()
        if baseline:
            if r["speedup_x"] is not None:
                delta_s = f" ({r['speedup_x']:.2f}x)"
            elif r["baseline"] is None:
                delta_s = " (new)"
            else:
                delta_s = " (-)"
        else:
            delta_s = ""
        lines.append(f"{r['name']:<26} [{r['category']:<8}] {res_s:>18}{delta_s:<10} | {r['detail']}")
    lines.append("-" * 104)
    lines.append(f"Completed {len(rows)} benchmarks in {report.get('total_elapsed_ms', 0.0):.1f} ms")
    return "\n".join(lines)
