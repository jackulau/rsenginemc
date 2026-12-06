"""Self-contained interactive 2.5D Isometric + Layer Slicer + Waveform + Hill-Climb HTML Visualizer."""

from __future__ import annotations
import json
from typing import Any, Dict, List, Optional


def render_html_viewer(
    circuit: Dict[str, Any],
    frames: Optional[List[Dict[str, Any]]] = None,
    verification: Optional[Dict[str, Any]] = None,
    optimization: Optional[Dict[str, Any]] = None,
    title: Optional[str] = None,
) -> str:
    """Build a crisp, theme-adaptive, self-contained HTML visualizer (works standalone & in T3 html_render)."""
    payload = {
        "circuit": circuit,
        "frames": frames or [{"gt": 0, "outputs": {}, "blocks": circuit.get("blocks", [])}],
        "verification": verification,
        "optimization": optimization,
        "title": title or circuit.get("name", "RedstoneForge Circuit"),
    }
    data_json = json.dumps(payload).replace("</", "<\\/")

    return f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{payload["title"]}</title>
<style>
  :root {{
    color-scheme: dark light;
    --bg: var(--background, #0f1117);
    --fg: var(--foreground, #e5e7eb);
    --mut: var(--muted-foreground, #94a3b8);
    --crd: var(--card, #171b24);
    --sec: var(--secondary, #1f2533);
    --brd: var(--border, #2b3345);
    --acc: var(--primary, #ef4444);
    --ok: var(--success, #22c55e);
    --warn: var(--warning, #f59e0b);
    --inf: var(--info, #38bdf8);
    --rad: var(--radius, 10px);
    --sans: var(--font-sans, system-ui, -apple-system, Segoe UI, Roboto, sans-serif);
    --mono: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  }}
  * {{ box-sizing: border-box; }}
  html, body {{
    margin: 0;
    padding: 0;
    color: var(--fg);
    font-family: var(--sans);
    font-size: 13px;
    line-height: 1.45;
  }}
  .wrap {{
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 100%;
  }}
  .header {{
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    background: var(--crd);
    border: 1px solid var(--brd);
    border-radius: var(--rad);
    padding: 12px 16px;
  }}
  .title {{
    font-size: 15px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }}
  .sub {{
    color: var(--mut);
    font-family: var(--mono);
    font-size: 11px;
  }}
  .badges {{
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }}
  .badge {{
    padding: 3px 8px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    font-family: var(--mono);
    border: 1px solid var(--brd);
    background: var(--sec);
  }}
  .badge.ok {{ border-color: var(--ok); color: var(--ok); }}
  .badge.warn {{ border-color: var(--warn); color: var(--warn); }}
  .badge.info {{ border-color: var(--inf); color: var(--inf); }}
  .grid-two {{
    display: grid;
    grid-template-columns: 1.35fr 1fr;
    gap: 12px;
  }}
  @media (max-width: 600px) {{
    .grid-two {{ grid-template-columns: 1fr; }}
  }}
  .panel {{
    background: var(--crd);
    border: 1px solid var(--brd);
    border-radius: var(--rad);
    padding: 14px 16px;
  }}
  .panel-title {{
    font-size: 12px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--mut);
    margin-bottom: 10px;
    display: flex;
    justify-content: space-between;
    align-items: center;
  }}
  canvas {{
    width: 100%;
    display: block;
    border-radius: 6px;
    background: rgba(0, 0, 0, 0.22);
  }}
  .controls {{
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
    font-family: var(--mono);
    font-size: 11px;
  }}
  button {{
    background: var(--sec);
    color: var(--fg);
    border: 1px solid var(--brd);
    border-radius: 6px;
    padding: 4px 10px;
    cursor: pointer;
    font-size: 11px;
    font-weight: 600;
  }}
  button:hover {{ border-color: var(--inf); }}
  input[type=range] {{
    flex: 1;
    min-width: 90px;
    accent-color: var(--acc);
  }}
  .kpi-row {{
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }}
  .kpi {{
    background: var(--sec);
    border: 1px solid var(--brd);
    border-radius: 8px;
    padding: 8px 10px;
  }}
  .kpi .k {{ font-size: 10px; text-transform: uppercase; color: var(--mut); }}
  .kpi .v {{ font-size: 16px; font-weight: 700; font-family: var(--mono); margin-top: 2px; }}
  .kpi .d {{ font-size: 10px; color: var(--ok); font-family: var(--mono); }}
  .legend {{
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
    font-size: 11px;
    color: var(--mut);
  }}
  .leg-item {{ display: flex; align-items: center; gap: 4px; }}
  .swatch {{ width: 10px; height: 10px; border-radius: 2px; display: inline-block; }}
</style>
</head>
<body>
<div class="wrap">
  <div class="header">
    <div>
      <div class="title" id="hdr-title"></div>
      <div class="sub" id="hdr-sub"></div>
    </div>
    <div class="badges" id="hdr-badges"></div>
  </div>

  <div class="kpi-row" id="kpi-row"></div>

  <div class="grid-two">
    <div class="panel">
      <div class="panel-title">
        <span>3D Isometric Redstone View</span>
        <span id="tick-label" style="font-family:var(--mono)">GT 0</span>
      </div>
      <canvas id="iso-canvas" height="270"></canvas>
      <div class="controls">
        <button id="btn-play">Play</button>
        <button id="btn-rot">Rotate 90°</button>
        <input id="tick-slider" type="range" min="0" max="0" value="0" />
        <span id="layer-label">All Y</span>
        <input id="layer-slider" type="range" min="-1" max="0" value="-1" style="max-width:85px" />
      </div>
      <div class="legend">
        <span class="leg-item"><span class="swatch" style="background:#ef4444"></span>Dust / Torch</span>
        <span class="leg-item"><span class="swatch" style="background:#f97316"></span>Repeater</span>
        <span class="leg-item"><span class="swatch" style="background:#38bdf8"></span>Comparator</span>
        <span class="leg-item"><span class="swatch" style="background:#facc15"></span>Lamp / Bulb</span>
        <span class="leg-item"><span class="swatch" style="background:#22c55e"></span>Piston / Slime</span>
        <span class="leg-item"><span class="swatch" style="background:#64748b"></span>Solid</span>
      </div>
    </div>

    <div class="panel">
      <div class="panel-title">
        <span id="right-chart-title">Optimization / Waveform</span>
        <span id="right-chart-sub" style="font-family:var(--mono)"></span>
      </div>
      <canvas id="chart-canvas" height="270"></canvas>
      <div class="sub" id="chart-foot" style="margin-top:8px"></div>
    </div>
  </div>
</div>

<script>
const DATA = {data_json};

const blocks0 = DATA.circuit.blocks || [];
const frames = DATA.frames || [];
const ver = DATA.verification;
const opt = DATA.optimization;

let minX=0, maxX=0, minY=0, maxY=0, minZ=0, maxZ=0;
if (blocks0.length) {{
  minX = Math.min(...blocks0.map(b => b.pos[0]));
  maxX = Math.max(...blocks0.map(b => b.pos[0]));
  minY = Math.min(...blocks0.map(b => b.pos[1]));
  maxY = Math.max(...blocks0.map(b => b.pos[1]));
  minZ = Math.min(...blocks0.map(b => b.pos[2]));
  maxZ = Math.max(...blocks0.map(b => b.pos[2]));
}}
const W = maxX - minX + 1, H = maxY - minY + 1, D = maxZ - minZ + 1;

document.getElementById("hdr-title").textContent = DATA.title;
document.getElementById("hdr-sub").textContent =
  `Bounds: ${{W}}x${{H}}x${{D}} (vol=${{W*H*D}}) | Blocks: ${{blocks0.length}} | Inputs: ${{(DATA.circuit.inputs||[]).map(p=>p.name).join(",") || "none"}} -> Outputs: ${{(DATA.circuit.outputs||[]).map(p=>p.name).join(",") || "none"}}`;

const badgesEl = document.getElementById("hdr-badges");
function addBadge(txt, cls) {{
  const s = document.createElement("span");
  s.className = "badge " + (cls || "");
  s.textContent = txt;
  badgesEl.appendChild(s);
}}
if (ver) {{
  addBadge(ver.verified ? "FORMALLY VERIFIED" : "UNVERIFIED", ver.verified ? "ok" : "warn");
  if (ver.sat_verified) addBadge("SAT UNSAT PROOF", "ok");
  if (ver.tileable === true) addBadge("TILEABLE", "info");
  if (ver.glitch_free === true) addBadge("GLITCH-FREE", "info");
}} else if (opt && opt.best_metrics) {{
  addBadge(opt.best_metrics.verified ? "OPTIMIZED & VERIFIED" : "SEARCHING", opt.best_metrics.verified ? "ok" : "warn");
}}

const kpiRow = document.getElementById("kpi-row");
function addKpi(k, v, d) {{
  const div = document.createElement("div");
  div.className = "kpi";
  div.innerHTML = `<div class="k">${{k}}</div><div class="v">${{v}}</div>${{d ? `<div class="d">${{d}}</div>` : ""}}`;
  kpiRow.appendChild(div);
}}
if (opt && opt.initial_metrics && opt.best_metrics) {{
  const im = opt.initial_metrics, bm = opt.best_metrics;
  const volPct = im.volume ? Math.round((1 - bm.volume / im.volume) * 100) : 0;
  const latPct = im.worst_latency_gt ? Math.round((1 - bm.worst_latency_gt / im.worst_latency_gt) * 100) : 0;
  addKpi("Volume", `${{bm.volume}}`, `${{im.volume}} -> ${{bm.volume}} (-${{volPct}}%)`);
  addKpi("Worst Latency", `${{bm.worst_latency_gt}} GT`, `${{im.worst_latency_gt}} -> ${{bm.worst_latency_gt}} GT (-${{latPct}}%)`);
  addKpi("Blocks", `${{bm.block_count}}`, `pruned ${{opt.pruned_blocks || 0}}`);
  addKpi("Evaluations", `${{opt.evaluations}}`, `${{(opt.elapsed_ms||0).toFixed(0)}} ms`);
}} else {{
  addKpi("Bounding Vol", `${{W*H*D}}`, `${{W}}x${{H}}x${{D}}`);
  addKpi("Blocks", `${{blocks0.length}}`, "Java 1.21");
  addKpi("Worst Latency", ver && ver.worst_latency_gt !== undefined ? `${{ver.worst_latency_gt}} GT` : "—", "");
  addKpi("DRC Errors", ver && ver.drc ? `${{ver.drc.error_count}}` : "0", "buildable");
}}

// --- Isometric 3D Voxel Renderer ---
const isoCanvas = document.getElementById("iso-canvas");
const ctx = isoCanvas.getContext("2d");
const tickSlider = document.getElementById("tick-slider");
const layerSlider = document.getElementById("layer-slider");
tickSlider.max = Math.max(0, frames.length - 1);
layerSlider.min = -1;
layerSlider.max = H - 1;
layerSlider.value = -1;

let curFrame = Math.max(0, frames.length - 1);
tickSlider.value = curFrame;
let rot = 0;
let layerFilter = -1;
let playing = false;
let playTimer = null;

function blockColor(b) {{
  const t = b.type;
  if (t === "solid" || t === "smooth_stone" || t === "stone" || t === "cobblestone" || t === "deepslate") return ["#70798a", "#596273", "#444c5c"];
  if (t === "bedrock") return ["#334155", "#1e293b", "#0f172a"];
  if (t === "dirt" || t === "grass_block") return [t === "grass_block" ? "#4ade80" : "#92400e", "#78350f", "#5c2b0e"];
  if (t === "oak_planks" || t === "oak_log") return ["#d97706", "#b45309", "#92400e"];
  if (t === "sand" || t === "red_sand" || t === "sandstone") return ["#fde68a", "#fcd34d", "#d97706"];
  if (t === "gravel") return ["#9ca3af", "#6b7280", "#4b5563"];
  if (t === "tnt") return ["#ef4444", "#f8fafc", "#dc2626"];
  if (t === "water" || t === "bubble_column") return ["rgba(56,189,248,0.68)", "rgba(14,165,233,0.62)", "rgba(2,132,199,0.62)"];
  if (t === "lava") return ["#fb923c", "#f97316", "#ea580c"];
  if (t === "blue_ice" || t === "packed_ice" || t === "ice") return ["#7dd3fc", "#38bdf8", "#0284c7"];
  if (t === "soul_sand") return ["#78350f", "#451a03", "#291002"];
  if (t === "magma_block") return ["#ea580c", "#7c2d12", "#431407"];
  if (t && t.endsWith("_wool")) return ["#f8fafc", "#e2e8f0", "#cbd5e1"];
  if (t && (t.endsWith("_concrete") || t.endsWith("_concrete_powder"))) return ["#f87171", "#ef4444", "#b91c1c"];
  if (t === "sculk_sensor" || t === "calibrated_sculk_sensor") return (b.power||0) > 0 ? ["#2dd4bf", "#0f766e", "#115e59"] : ["#14b8a6", "#134e4a", "#042f2e"];
  if (t === "daylight_detector") return ["#fef08a", "#94a3b8", "#64748b"];
  if (t === "glass" || t === "top_slab") return ["rgba(148,163,184,0.45)", "rgba(100,116,139,0.4)", "rgba(71,85,105,0.4)"];
  if (t === "glowstone") return ["#fde047", "#eab308", "#ca8a04"];
  if (t === "target") return ["#f87171", "#e2e8f0", "#cbd5e1"];
  if (t === "redstone_block") return ["#dc2626", "#b91c1c", "#991b1b"];
  if (t === "obsidian") return ["#312e81", "#1e1b4b", "#0f172a"];
  if (t === "slime") return ["#4ade80", "#22c55e", "#16a34a"];
  if (t === "honey") return ["#fbbf24", "#f59e0b", "#d97706"];
  if (t === "dust") {{
    const p = b.power || 0;
    const r = Math.round(90 + (p / 15) * 165);
    return [`rgb(${{r}},${{Math.round(p*3)}},${{Math.round(p*2)}})`, "#5b1515", "#3f0d0d"];
  }}
  if (t === "torch") return b.lit ? ["#ff4d4d", "#dc2626", "#7f1d1d"] : ["#78716c", "#57534e", "#44403c"];
  if (t === "repeater") return b.powered ? ["#fb923c", "#ea580c", "#9a3412"] : ["#9ca3af", "#6b7280", "#4b5563"];
  if (t === "comparator") return (b.output||0) > 0 ? ["#38bdf8", "#0284c7", "#0369a1"] : ["#94a3b8", "#64748b", "#475569"];
  if (t === "observer") return b.powered ? ["#f43f5e", "#475569", "#334155"] : ["#64748b", "#475569", "#334155"];
  if (t === "piston" || t === "sticky_piston") return t === "sticky_piston" ? ["#86efac", "#92400e", "#78350f"] : ["#d6d3d1", "#92400e", "#78350f"];
  if (t === "lamp") return b.lit ? ["#fef08a", "#facc15", "#ca8a04"] : ["#78350f", "#5c2b0e", "#451a03"];
  if (t === "copper_bulb") return b.lit ? ["#fde047", "#c2410c", "#9a3412"] : ["#b45309", "#92400e", "#78350f"];
  if (t === "lever" || t === "button") return b.powered ? ["#34d399", "#059669", "#047857"] : ["#9ca3af", "#6b7280", "#4b5563"];
  if (t === "hopper" || t === "dropper" || t === "container") return ["#a78bfa", "#7c3aed", "#5b21b6"];
  return ["#94a3b8", "#64748b", "#475569"];
}}

function drawIso() {{
  const rect = isoCanvas.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  isoCanvas.width = Math.max(240, Math.floor(rect.width * dpr));
  isoCanvas.height = Math.floor(270 * dpr);
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const cw = rect.width, ch = 270;
  ctx.clearRect(0, 0, cw, ch);

  const frame = frames[curFrame] || frames[0];
  document.getElementById("tick-label").textContent = `GT ${{frame.gt}}`;
  const blks = (frame.blocks || []).filter(b => layerFilter < 0 || (b.pos[1] - minY) <= layerFilter);

  const span = Math.max(W + D, H * 2 + 2, 5);
  const tileW = Math.min(34, (cw * 0.78) / span);
  const tileH = tileW * 0.52;
  const blockH = tileW * 0.62;

  const transformed = blks.map(b => {{
    let rx = b.pos[0] - minX, ry = b.pos[1] - minY, rz = b.pos[2] - minZ;
    if (rot === 1) {{ const t = rx; rx = D - 1 - rz; rz = t; }}
    else if (rot === 2) {{ rx = W - 1 - rx; rz = D - 1 - rz; }}
    else if (rot === 3) {{ const t = rx; rx = rz; rz = W - 1 - t; }}
    return {{ b, rx, ry, rz, depth: rx + rz + ry * 0.01 }};
  }}).sort((a, b) => (a.ry - b.ry) || ((a.rx + a.rz) - (b.rx + b.rz)));

  const cx = cw * 0.44;
  const cy = ch * 0.46 + (H * blockH) * 0.22 - ((W + D) * tileH) * 0.20;

  for (const item of transformed) {{
    const {{ b, rx, ry, rz }} = item;
    const isFlat = b.type === "dust" || b.type === "repeater" || b.type === "comparator" || b.type === "rail";
    const bh = isFlat ? blockH * 0.25 : (b.type === "torch" || b.type === "lever" ? blockH * 0.55 : blockH);
    const sx = cx + (rx - rz) * tileW;
    const sy = cy + (rx + rz) * tileH - ry * blockH;
    const [topC, leftC, rightC] = blockColor(b);

    // Top face
    ctx.beginPath();
    ctx.moveTo(sx, sy - bh);
    ctx.lineTo(sx + tileW, sy + tileH - bh);
    ctx.lineTo(sx, sy + 2 * tileH - bh);
    ctx.lineTo(sx - tileW, sy + tileH - bh);
    ctx.closePath();
    ctx.fillStyle = topC;
    ctx.fill();
    ctx.strokeStyle = "rgba(0,0,0,0.32)";
    ctx.lineWidth = 0.8;
    ctx.stroke();

    // Left face
    ctx.beginPath();
    ctx.moveTo(sx - tileW, sy + tileH - bh);
    ctx.lineTo(sx, sy + 2 * tileH - bh);
    ctx.lineTo(sx, sy + 2 * tileH);
    ctx.lineTo(sx - tileW, sy + tileH);
    ctx.closePath();
    ctx.fillStyle = leftC;
    ctx.fill();
    ctx.stroke();

    // Right face
    ctx.beginPath();
    ctx.moveTo(sx + tileW, sy + tileH - bh);
    ctx.lineTo(sx, sy + 2 * tileH - bh);
    ctx.lineTo(sx, sy + 2 * tileH);
    ctx.lineTo(sx + tileW, sy + tileH);
    ctx.closePath();
    ctx.fillStyle = rightC;
    ctx.fill();
    ctx.stroke();

    // Label power/direction on key components
    if (b.type === "dust" && (b.power || 0) > 0) {{
      ctx.fillStyle = "#fff";
      ctx.font = "bold 9px monospace";
      ctx.textAlign = "center";
      ctx.fillText(String(b.power), sx, sy + tileH - bh + 3);
    }} else if (b.type === "repeater" || b.type === "comparator") {{
      ctx.fillStyle = "#0f172a";
      ctx.font = "bold 9px monospace";
      ctx.textAlign = "center";
      ctx.fillText(b.type === "repeater" ? `R${{b.delay||1}}` : (b.mode==="subtract" ? "C-" : "C="), sx, sy + tileH - bh + 3);
    }}
  }}
}}

// --- Right Chart: Optimization History OR Output Waveform ---
const chartCanvas = document.getElementById("chart-canvas");
const cctx = chartCanvas.getContext("2d");

function drawRightChart() {{
  const rect = chartCanvas.getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  chartCanvas.width = Math.max(220, Math.floor(rect.width * dpr));
  chartCanvas.height = Math.floor(270 * dpr);
  cctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const cw = rect.width, ch = 270;
  cctx.clearRect(0, 0, cw, ch);

  if (opt && opt.initial_metrics && opt.best_metrics) {{
    const hist = opt.history || [];
    if (hist.length > 3) {{
      document.getElementById("right-chart-title").textContent = "Hill-Climbing Curve";
      document.getElementById("right-chart-sub").textContent = `${{hist.length}} improvements`;
      const padL = 38, padR = 14, padT = 18, padB = 28;
      const pw = cw - padL - padR, ph = ch - padT - padB;
      const maxStep = Math.max(1, hist[hist.length - 1].step);
      const maxVol = Math.max(...hist.map(h => h.volume), 1);
      const maxLat = Math.max(...hist.map(h => h.worst_latency_gt), 1);
      cctx.strokeStyle = "rgba(148,163,184,0.18)";
      cctx.lineWidth = 1;
      for (let i = 0; i <= 4; i++) {{
        const y = padT + (ph * i) / 4;
        cctx.beginPath(); cctx.moveTo(padL, y); cctx.lineTo(cw - padR, y); cctx.stroke();
      }}
      cctx.strokeStyle = "#38bdf8"; cctx.lineWidth = 2.2; cctx.beginPath();
      hist.forEach((h, idx) => {{
        const x = padL + (h.step / maxStep) * pw;
        const y = padT + ph - (h.volume / maxVol) * ph * 0.9;
        if (idx === 0) cctx.moveTo(x, y); else cctx.lineTo(x, y);
      }});
      cctx.stroke();
      cctx.strokeStyle = "#f59e0b"; cctx.lineWidth = 2.2; cctx.beginPath();
      hist.forEach((h, idx) => {{
        const x = padL + (h.step / maxStep) * pw;
        const y = padT + ph - (h.worst_latency_gt / maxLat) * ph * 0.9;
        if (idx === 0) cctx.moveTo(x, y); else cctx.lineTo(x, y);
      }});
      cctx.stroke();
    }} else {{
      document.getElementById("right-chart-title").textContent = "Before vs. After Optimization";
      document.getElementById("right-chart-sub").textContent = `${{opt.evaluations}} evals`;
      const im = opt.initial_metrics, bm = opt.best_metrics;
      const metrics = [
        {{ label: "Volume", before: im.volume, after: bm.volume, unit: "b³" }},
        {{ label: "Blocks", before: im.block_count, after: bm.block_count, unit: "" }},
        {{ label: "Cost", before: im.resource_cost, after: bm.resource_cost, unit: "" }},
        {{ label: "Latency", before: im.worst_latency_gt, after: bm.worst_latency_gt, unit: " GT" }},
      ];
      const padL = 56, padR = 44, padT = 26, rowH = (ch - padT - 16) / metrics.length;
      cctx.font = "10px monospace";
      cctx.fillStyle = "#94a3b8"; cctx.fillRect(padL, 8, 10, 8); cctx.fillText("Before", padL + 14, 15);
      cctx.fillStyle = "#22c55e"; cctx.fillRect(padL + 74, 8, 10, 8); cctx.fillText("After (Verified)", padL + 88, 15);
      metrics.forEach((m, i) => {{
        const y = padT + i * rowH;
        const mx = Math.max(m.before, m.after, 1);
        const bw = cw - padL - padR;
        cctx.fillStyle = "#cbd5e1";
        cctx.font = "bold 11px monospace";
        cctx.fillText(m.label, 6, y + 22);
        // Before bar
        const w1 = Math.max(4, (m.before / mx) * bw);
        cctx.fillStyle = "rgba(148,163,184,0.45)";
        cctx.fillRect(padL, y + 6, w1, 13);
        cctx.fillStyle = "#94a3b8";
        cctx.font = "10px monospace";
        cctx.fillText(`${{m.before}}${{m.unit}}`, padL + w1 + 5, y + 16);
        // After bar
        const w2 = Math.max(4, (m.after / mx) * bw);
        cctx.fillStyle = "#22c55e";
        cctx.fillRect(padL, y + 23, w2, 13);
        cctx.fillStyle = "#4ade80";
        cctx.fillText(`${{m.after}}${{m.unit}}`, padL + w2 + 5, y + 33);
      }});
    }}
    const im = opt.initial_metrics, bm = opt.best_metrics;
    document.getElementById("chart-foot").textContent =
      `Verified hill-climbing: Volume ${{im.volume}} -> ${{bm.volume}} | Latency ${{im.worst_latency_gt}} -> ${{bm.worst_latency_gt}} GT | Blocks ${{im.block_count}} -> ${{bm.block_count}}`;
  }} else {{
    document.getElementById("right-chart-title").textContent = "Signal Waveform Trace";
    const ports = Object.keys((frames[0] && frames[0].outputs) || {{}});
    document.getElementById("right-chart-sub").textContent = `${{frames.length}} ticks`;
    if (!ports.length) {{
      cctx.fillStyle = "#94a3b8";
      cctx.font = "12px monospace";
      cctx.fillText("No output trace recorded", 20, 40);
      return;
    }}
    const padL = 44, padR = 12, padT = 14, padB = 22;
    const pw = cw - padL - padR, ph = ch - padT - padB;
    const laneH = ph / ports.length;
    const colors = ["#22c55e", "#38bdf8", "#f59e0b", "#ef4444", "#a78bfa"];

    ports.forEach((pname, pi) => {{
      const y0 = padT + pi * laneH;
      const vals = frames.map(f => (f.outputs && f.outputs[pname]) || 0);
      const maxV = Math.max(1, ...vals);
      cctx.fillStyle = colors[pi % colors.length];
      cctx.font = "bold 11px monospace";
      cctx.fillText(pname, 6, y0 + laneH * 0.55);

      cctx.strokeStyle = colors[pi % colors.length];
      cctx.lineWidth = 2;
      cctx.beginPath();
      vals.forEach((v, ti) => {{
        const x = padL + (ti / Math.max(1, vals.length - 1)) * pw;
        const y = y0 + laneH * 0.82 - (v / maxV) * (laneH * 0.62);
        if (ti === 0) cctx.moveTo(x, y);
        else {{
          const px = padL + ((ti - 1) / Math.max(1, vals.length - 1)) * pw;
          cctx.lineTo(x, y0 + laneH * 0.82 - (vals[ti - 1] / maxV) * (laneH * 0.62));
          cctx.lineTo(x, y);
        }}
      }});
      cctx.stroke();
    }});
    document.getElementById("chart-foot").textContent = `Ports: ${{ports.join(", ")}}`;
  }}
}}

tickSlider.addEventListener("input", e => {{ curFrame = Number(e.target.value); drawIso(); }});
layerSlider.addEventListener("input", e => {{
  layerFilter = Number(e.target.value);
  document.getElementById("layer-label").textContent = layerFilter < 0 ? "All Y" : `Y<=${{minY + layerFilter}}`;
  drawIso();
}});
document.getElementById("btn-rot").addEventListener("click", () => {{ rot = (rot + 1) % 4; drawIso(); }});
document.getElementById("btn-play").addEventListener("click", () => {{
  playing = !playing;
  document.getElementById("btn-play").textContent = playing ? "Pause" : "Play";
  if (playing) {{
    playTimer = setInterval(() => {{
      curFrame = (curFrame + 1) % Math.max(1, frames.length);
      tickSlider.value = curFrame;
      drawIso();
    }}, 220);
  }} else if (playTimer) {{
    clearInterval(playTimer);
  }}
}});

drawIso();
drawRightChart();
window.addEventListener("resize", () => {{ drawIso(); drawRightChart(); }});
</script>
</body>
</html>"""
