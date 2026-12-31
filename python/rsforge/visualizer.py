"""Self-contained interactive 2.5D Isometric + Layer Slicer + Waveform + Hill-Climb HTML & Vector SVG Visualizer."""

from __future__ import annotations
import html
import json
import math
from typing import Any, Dict, Iterable, List, Optional, Sequence, Set, Tuple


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

const DYE_HEX = {{
  white: "#f1f5f9", orange: "#f97316", magenta: "#d946ef", light_blue: "#38bdf8",
  yellow: "#facc15", lime: "#84cc16", pink: "#f472b6", gray: "#4b5563",
  light_gray: "#9ca3af", cyan: "#06b6d4", purple: "#9333ea", blue: "#2563eb",
  brown: "#92400e", green: "#15803d", red: "#dc2626", black: "#1e293b",
}};
const DYE_KEYS = Object.keys(DYE_HEX).sort((a, b) => b.length - a.length);
function shadeDye(hex, f, alpha) {{
  const r = Math.min(255, Math.round(parseInt(hex.slice(1, 3), 16) * f));
  const g = Math.min(255, Math.round(parseInt(hex.slice(3, 5), 16) * f));
  const b = Math.min(255, Math.round(parseInt(hex.slice(5, 7), 16) * f));
  return alpha !== undefined ? `rgba(${{r}},${{g}},${{b}},${{alpha}})` : `rgb(${{r}},${{g}},${{b}})`;
}}
function dyeFaces(dye, translucent) {{
  const hex = DYE_HEX[dye];
  if (!hex) return null;
  if (translucent) return [shadeDye(hex, 1.05, 0.52), shadeDye(hex, 0.85, 0.44), shadeDye(hex, 0.70, 0.36)];
  return [shadeDye(hex, 1.06), shadeDye(hex, 0.84), shadeDye(hex, 0.68)];
}}
function extractDye(name) {{
  if (!name) return null;
  const s = String(name).replace(/^minecraft:/, "").toLowerCase();
  for (const k of DYE_KEYS) {{
    if (s === k || s.startsWith(k + "_")) return k;
  }}
  return null;
}}

function blockColor(b) {{
  const t = b.type;
  const mcId = b._mc_id || (b.props && b.props._mc_id) || "";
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
  if (t && (t.endsWith("_stained_glass") || t.endsWith("_stained_glass_pane"))) {{
    const d = dyeFaces(extractDye(t), true);
    if (d) return d;
  }}
  if (t && (t.endsWith("_wool") || t.endsWith("_concrete") || t.endsWith("_concrete_powder") || t.endsWith("_terracotta") || t.endsWith("_carpet") || t.endsWith("_bed"))) {{
    const d = dyeFaces(extractDye(t), false);
    if (d) return d;
  }}
  if ((t && t.endsWith("_shulker_box")) || (t === "container" && b.kind === "shulker_box")) {{
    const d = dyeFaces(extractDye(b.color || mcId || t), false);
    if (d) return d;
    return ["#a78bfa", "#7c3aed", "#5b21b6"];
  }}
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


# =============================================================================
# ZERO-DEPENDENCY VECTOR SVG & ASCII VISUALIZERS (Isometric 3D + Waveforms)
# =============================================================================

PHASE_META: Dict[int, Tuple[str, str]] = {
    0: ("P0 Input", "#94a3b8"),
    1: ("P1 TileTick", "#38bdf8"),
    2: ("P2 BlockEvent", "#f59e0b"),
    3: ("P3 BlockEntity", "#22c55e"),
    4: ("P4 Physics", "#a855f7"),
    5: ("P5 Instant", "#f43f5e"),
}

_PHASE_COLORS: Dict[int, str] = {k: v[1] for k, v in PHASE_META.items()}
_PHASE_LABELS: Dict[int, str] = {k: v[0] for k, v in PHASE_META.items()}

_WAVE_LANE_COLORS: Tuple[str, ...] = (
    "#22c55e",
    "#38bdf8",
    "#f59e0b",
    "#f43f5e",
    "#a78bfa",
    "#2dd4bf",
    "#fb7185",
    "#facc15",
)

_FLAT_BLOCK_TYPES = frozenset(
    {
        "dust",
        "repeater",
        "comparator",
        "rail",
        "pressure_plate",
        "oak_pressure_plate",
        "stone_pressure_plate",
        "light_weighted_pressure_plate",
        "heavy_weighted_pressure_plate",
        "trapdoor",
        "carpet",
        "white_carpet",
    }
)

_HALF_BLOCK_TYPES = frozenset(
    {
        "torch",
        "lever",
        "button",
        "top_slab",
        "slab",
        "daylight_detector",
        "sculk_sensor",
        "calibrated_sculk_sensor",
    }
)

_QC_TARGET_TYPES = frozenset({"piston", "sticky_piston", "dropper", "dispenser"})

_QC_SOURCE_TYPES = frozenset(
    {
        "redstone_block",
        "torch",
        "lever",
        "button",
        "dust",
        "repeater",
        "comparator",
        "observer",
        "rail",
        "target",
        "lamp",
        "copper_bulb",
        "note_block",
        "daylight_detector",
        "sculk_sensor",
        "calibrated_sculk_sensor",
        "pressure_plate",
        "oak_pressure_plate",
        "stone_pressure_plate",
    }
)


_DYE_HEX: Dict[str, str] = {
    "white": "#f1f5f9",
    "orange": "#f97316",
    "magenta": "#d946ef",
    "light_blue": "#38bdf8",
    "yellow": "#facc15",
    "lime": "#84cc16",
    "pink": "#f472b6",
    "gray": "#4b5563",
    "light_gray": "#9ca3af",
    "cyan": "#06b6d4",
    "purple": "#9333ea",
    "blue": "#2563eb",
    "brown": "#92400e",
    "green": "#15803d",
    "red": "#dc2626",
    "black": "#1e293b",
}

_DYE_KEYS_BY_LEN: Tuple[str, ...] = tuple(sorted(_DYE_HEX.keys(), key=len, reverse=True))


def _shade_hex(hex_col: str, factor: float, alpha: Optional[float] = None) -> str:
    h = hex_col.lstrip("#")
    r = min(255, max(0, round(int(h[0:2], 16) * factor)))
    g = min(255, max(0, round(int(h[2:4], 16) * factor)))
    b = min(255, max(0, round(int(h[4:6], 16) * factor)))
    if alpha is not None:
        return f"rgba({r},{g},{b},{alpha:.2f})"
    return f"#{r:02x}{g:02x}{b:02x}"


def _extract_dye_name(name: Any) -> Optional[str]:
    if not name:
        return None
    s = str(name).strip().lower()
    if ":" in s:
        s = s.split(":", 1)[1]
    for dye in _DYE_KEYS_BY_LEN:
        if s == dye or s.startswith(f"{dye}_"):
            return dye
    return None


def _dye_faces(dye: Optional[str], *, translucent: bool = False) -> Optional[Tuple[str, str, str]]:
    if not dye or dye not in _DYE_HEX:
        return None
    hx = _DYE_HEX[dye]
    if translucent:
        return (_shade_hex(hx, 1.05, 0.52), _shade_hex(hx, 0.85, 0.44), _shade_hex(hx, 0.70, 0.36))
    return (_shade_hex(hx, 1.06), _shade_hex(hx, 0.84), _shade_hex(hx, 0.68))


def _fmt_num(v: float) -> str:
    """Format coordinate to max 1 decimal place without trailing .0."""
    s = f"{v:.1f}"
    if s.endswith(".0"):
        return s[:-2]
    return "0" if s == "-0" else s


def _svg_block_colors(b: Dict[str, Any]) -> Tuple[str, str, str]:
    """Port of the 3-face isometric block palette from render_html_viewer (with full 16-dye support)."""
    t = str(b.get("type") or "")
    props = b.get("props") if isinstance(b.get("props"), dict) else {}
    mc_id = str(b.get("_mc_id") or props.get("_mc_id") or "")
    if t in ("solid", "smooth_stone", "stone", "cobblestone", "deepslate", "stone_bricks"):
        return ("#70798a", "#596273", "#444c5c")
    if t == "bedrock":
        return ("#334155", "#1e293b", "#0f172a")
    if t in ("dirt", "grass_block"):
        return ("#4ade80" if t == "grass_block" else "#92400e", "#78350f", "#5c2b0e")
    if t in ("oak_planks", "oak_log", "spruce_planks", "birch_planks"):
        return ("#d97706", "#b45309", "#92400e")
    if t in ("sand", "red_sand", "sandstone"):
        return ("#fde68a", "#fcd34d", "#d97706")
    if t == "gravel":
        return ("#9ca3af", "#6b7280", "#4b5563")
    if t == "tnt":
        return ("#ef4444", "#f8fafc", "#dc2626")
    if t in ("water", "bubble_column"):
        return ("rgba(56,189,248,0.68)", "rgba(14,165,233,0.62)", "rgba(2,132,199,0.62)")
    if t == "lava":
        return ("#fb923c", "#f97316", "#ea580c")
    if t in ("blue_ice", "packed_ice", "ice"):
        return ("#7dd3fc", "#38bdf8", "#0284c7")
    if t == "soul_sand":
        return ("#78350f", "#451a03", "#291002")
    if t == "magma_block":
        return ("#ea580c", "#7c2d12", "#431407")
    if t.endswith("_stained_glass") or t.endswith("_stained_glass_pane"):
        faces = _dye_faces(_extract_dye_name(t), translucent=True)
        if faces is not None:
            return faces
    if (
        t.endswith("_wool")
        or t.endswith("_concrete")
        or t.endswith("_concrete_powder")
        or t.endswith("_terracotta")
        or t.endswith("_carpet")
        or t.endswith("_bed")
    ):
        faces = _dye_faces(_extract_dye_name(t), translucent=False)
        if faces is not None:
            return faces
    if t.endswith("_shulker_box") or (t == "container" and str(b.get("kind") or "") == "shulker_box"):
        dye = _extract_dye_name(b.get("color") or mc_id or t)
        faces = _dye_faces(dye, translucent=False)
        if faces is not None:
            return faces
        return ("#a78bfa", "#7c3aed", "#5b21b6")
    if t == "brewing_stand":
        return ("#fbbf24", "#78716c", "#57534e")
    if t == "chiseled_bookshelf":
        return ("#b45309", "#92400e", "#78350f")
    if t == "jukebox":
        return ("#9a3412", "#7c2d12", "#431407")
    if t == "decorated_pot":
        return ("#c2410c", "#9a3412", "#7c2d12")
    if t in ("beehive", "bee_nest"):
        return ("#eab308", "#ca8a04", "#a16207")
    if t.endswith("_sign"):
        return ("#d97706", "#b45309", "#92400e")
    if t in ("sculk_sensor", "calibrated_sculk_sensor"):
        return ("#2dd4bf", "#0f766e", "#115e59") if int(b.get("power") or 0) > 0 else ("#14b8a6", "#134e4a", "#042f2e")
    if t == "daylight_detector":
        return ("#fef08a", "#94a3b8", "#64748b")
    if t in ("glass", "top_slab", "slab"):
        return ("rgba(148,163,184,0.45)", "rgba(100,116,139,0.4)", "rgba(71,85,105,0.4)")
    if t == "glowstone":
        return ("#fde047", "#eab308", "#ca8a04")
    if t == "target":
        return ("#f87171", "#e2e8f0", "#cbd5e1")
    if t == "redstone_block":
        return ("#dc2626", "#b91c1c", "#991b1b")
    if t == "obsidian":
        return ("#312e81", "#1e1b4b", "#0f172a")
    if t == "slime":
        return ("#4ade80", "#22c55e", "#16a34a")
    if t == "honey":
        return ("#fbbf24", "#f59e0b", "#d97706")
    if t == "dust":
        p = max(0, min(15, int(b.get("power") or 0)))
        r = round(90 + (p / 15.0) * 165)
        return (f"rgb({r},{p * 3},{p * 2})", "#5b1515", "#3f0d0d")
    if t == "torch":
        return ("#ff4d4d", "#dc2626", "#7f1d1d") if b.get("lit", True) else ("#78716c", "#57534e", "#44403c")
    if t == "repeater":
        return ("#fb923c", "#ea580c", "#9a3412") if b.get("powered") else ("#9ca3af", "#6b7280", "#4b5563")
    if t == "comparator":
        return ("#38bdf8", "#0284c7", "#0369a1") if int(b.get("output") or 0) > 0 else ("#94a3b8", "#64748b", "#475569")
    if t == "observer":
        return ("#f43f5e", "#475569", "#334155") if b.get("powered") else ("#64748b", "#475569", "#334155")
    if t in ("moving_piston", "b36"):
        return ("rgba(192,132,252,0.58)", "rgba(147,51,234,0.48)", "rgba(107,33,168,0.48)")
    if t in ("piston", "sticky_piston", "piston_head"):
        is_sticky = t == "sticky_piston" or bool(b.get("sticky"))
        return ("#86efac", "#92400e", "#78350f") if is_sticky else ("#d6d3d1", "#92400e", "#78350f")
    if t == "lamp":
        return ("#fef08a", "#facc15", "#ca8a04") if b.get("lit") else ("#78350f", "#5c2b0e", "#451a03")
    if t == "copper_bulb":
        return ("#fde047", "#c2410c", "#9a3412") if b.get("lit") else ("#b45309", "#92400e", "#78350f")
    if t in ("lever", "button"):
        return ("#34d399", "#059669", "#047857") if b.get("powered") else ("#9ca3af", "#6b7280", "#4b5563")
    if t == "rail":
        return ("#f97316", "#b45309", "#78350f") if b.get("powered") else ("#cbd5e1", "#94a3b8", "#64748b")
    if t == "note_block":
        return ("#a16207", "#854d0e", "#713f12")
    if t == "trapdoor":
        return ("#d97706", "#92400e", "#78350f")
    if t in ("hopper", "dropper", "dispenser", "container") or "chest" in t or "shulker" in t or "furnace" in t:
        return ("#a78bfa", "#7c3aed", "#5b21b6")
    return ("#94a3b8", "#64748b", "#475569")


def _block_height_factor(b: Dict[str, Any]) -> float:
    t = str(b.get("type") or "")
    if t in _FLAT_BLOCK_TYPES or t.endswith("_pressure_plate") or t.endswith("_carpet") or t.endswith("_trapdoor"):
        return 0.25
    if t in _HALF_BLOCK_TYPES or t.endswith("_slab") or t.endswith("_button"):
        return 0.55
    return 1.0


_HEATMAP_SS_HEX: Tuple[str, ...] = (
    "#1e3a5f",  # SS 0 (cold inactive)
    "#1d4ed8",  # SS 1
    "#2563eb",  # SS 2
    "#0284c7",  # SS 3
    "#06b6d4",  # SS 4
    "#14b8a6",  # SS 5
    "#10b981",  # SS 6
    "#22c55e",  # SS 7
    "#84cc16",  # SS 8
    "#eab308",  # SS 9
    "#facc15",  # SS 10
    "#f59e0b",  # SS 11
    "#f97316",  # SS 12
    "#ea580c",  # SS 13
    "#ef4444",  # SS 14
    "#ff2a2a",  # SS 15 (hot max)
)

_HEATMAP_STRUCTURAL_FACES: Tuple[str, str, str] = (
    "rgba(71,85,105,0.24)",
    "rgba(51,65,85,0.19)",
    "rgba(30,41,59,0.16)",
)


def _block_heatmap_signal(blk: Dict[str, Any]) -> Optional[int]:
    """Return SS 0..15 for redstone components, or None for structural blocks in power_heatmap mode."""
    t = str(blk.get("type") or "").lower()
    if t == "redstone_block":
        return 15
    if t == "dust":
        return max(0, min(15, int(blk.get("power") or 0)))
    if t == "torch":
        return 15 if blk.get("lit", True) else 0
    if t == "repeater":
        return 15 if blk.get("powered") else 0
    if t == "comparator":
        return max(0, min(15, int(blk.get("output") or 0)))
    if t == "observer":
        return 15 if blk.get("powered") else 0
    if t in ("lamp", "copper_bulb"):
        return 15 if (blk.get("lit") or blk.get("powered")) else 0
    if t in ("lever", "button") or t.endswith("_button"):
        return 15 if blk.get("powered") else 0
    if t in ("target", "sculk_sensor", "calibrated_sculk_sensor", "daylight_detector", "light_weighted_pressure_plate", "heavy_weighted_pressure_plate"):
        return max(0, min(15, int(blk.get("power") or 0)))
    if t in ("oak_pressure_plate", "stone_pressure_plate") or t.endswith("_pressure_plate"):
        p = int(blk.get("power") or 0)
        return max(0, min(15, p)) if p > 0 else (15 if blk.get("powered") else 0)
    if t in ("piston", "sticky_piston", "piston_head", "moving_piston", "b36"):
        return 15 if (blk.get("extended") or t in ("piston_head", "moving_piston", "b36")) else 0
    if t == "rail" or t.endswith("_rail"):
        return 15 if blk.get("powered") else 0
    if t in ("note_block", "tripwire", "lightning_rod"):
        return 15 if (blk.get("powered") or blk.get("triggered")) else 0
    if t in ("trapdoor", "iron_door", "oak_door", "oak_fence_gate") or t.endswith(("_trapdoor", "_door", "_fence_gate")):
        return 15 if blk.get("open") else 0
    if t in ("hopper", "dropper", "dispenser"):
        if blk.get("triggered") or blk.get("locked"):
            return 15
        return max(0, min(15, int(blk.get("signal") or 0)))
    if t == "container":
        return max(0, min(15, int(blk.get("signal") or 0)))
    return None


def _svg_heatmap_block_colors(blk: Dict[str, Any]) -> Tuple[str, str, str]:
    """Color structural blocks as muted low-opacity slate and active redstone blocks along SS 0..15 cold-to-hot gradient."""
    ss = _block_heatmap_signal(blk)
    if ss is None:
        return _HEATMAP_STRUCTURAL_FACES
    hx = _HEATMAP_SS_HEX[max(0, min(15, ss))]
    return (_shade_hex(hx, 1.08), _shade_hex(hx, 0.84), _shade_hex(hx, 0.66))


def _is_block_actively_powered(blk: Dict[str, Any]) -> bool:
    """Return True if a block dict represents an actively powered/emitting redstone state."""
    t = str(blk.get("type") or "")
    if t == "redstone_block":
        return True
    if t == "torch":
        return bool(blk.get("lit", True))
    if t in ("lamp", "copper_bulb"):
        return bool(blk.get("lit")) or bool(blk.get("powered"))
    if t == "comparator":
        return int(blk.get("output") or 0) > 0
    if t in ("dust", "sculk_sensor", "calibrated_sculk_sensor", "daylight_detector", "target"):
        return int(blk.get("power") or 0) > 0
    if t in ("lever", "button", "repeater", "observer", "rail", "note_block") or t.endswith("_pressure_plate") or t.endswith("_button"):
        return bool(blk.get("powered")) or int(blk.get("power") or 0) > 0
    return False


_DIR_VECTORS: Dict[str, Tuple[float, float, float]] = {
    "east": (1.0, 0.0, 0.0),
    "west": (-1.0, 0.0, 0.0),
    "south": (0.0, 0.0, 1.0),
    "north": (0.0, 0.0, -1.0),
    "up": (0.0, 1.0, 0.0),
    "down": (0.0, -1.0, 0.0),
}

_DIRECTIONAL_SVG_TYPES = {
    "piston",
    "sticky_piston",
    "observer",
    "hopper",
    "repeater",
    "comparator",
    "dropper",
    "dispenser",
}


def _extract_overlay_cells(
    light_overlay: Any,
    spawn_cells: Optional[List[Dict[str, Any]]],
) -> List[Dict[str, Any]]:
    cells: List[Dict[str, Any]] = []
    if isinstance(light_overlay, dict):
        raw = light_overlay.get("spawn_cells") or light_overlay.get("cells") or []
        if isinstance(raw, list):
            for it in raw:
                if isinstance(it, dict) and it.get("pos"):
                    cells.append(it)
    elif isinstance(light_overlay, list):
        for it in light_overlay:
            if isinstance(it, dict) and it.get("pos"):
                cells.append(it)
            elif isinstance(it, (list, tuple)) and len(it) >= 3:
                cells.append({"pos": [int(it[0]), int(it[1]), int(it[2])]})
    if spawn_cells:
        for it in spawn_cells:
            if isinstance(it, dict) and it.get("pos"):
                cells.append(it)
            elif isinstance(it, (list, tuple)) and len(it) >= 3:
                cells.append({"pos": [int(it[0]), int(it[1]), int(it[2])]})
    return cells


def _chevron_svg(cx: float, cy: float, vx: float, vy: float, size: float, cls: str = "dir") -> str:
    mag = math.hypot(vx, vy)
    if mag < 1e-6:
        return ""
    ux, uy = vx / mag, vy / mag
    px, py = -uy, ux
    tip_x, tip_y = cx + ux * size, cy + uy * size
    back_x, back_y = cx - ux * (size * 0.55), cy - uy * (size * 0.55)
    wing = size * 0.68
    w1x, w1y = back_x + px * wing, back_y + py * wing
    w2x, w2y = back_x - px * wing, back_y - py * wing
    return (
        f'<path class="{cls}" d="M{_fmt_num(w1x)} {_fmt_num(w1y)}'
        f'L{_fmt_num(tip_x)} {_fmt_num(tip_y)}'
        f'L{_fmt_num(w2x)} {_fmt_num(w2y)}"/>'
    )


def _compass_rose_svg(
    w: int,
    h: int,
    dir_screen_fn: Any,
    proj: str,
) -> str:
    """Render a rotated N/E/S/W directional compass rose in the bottom-right corner for iso/top SVGs."""
    if proj not in ("iso", "top"):
        return ""
    cx_c = float(w) - 34.0
    cy_c = float(h) - 42.0
    arm_r = 13.0
    lbl_r = 21.0
    elems: List[str] = [
        f'<circle cx="{_fmt_num(cx_c)}" cy="{_fmt_num(cy_c)}" r="26" fill="#0f172a" fill-opacity="0.86" stroke="#334155" stroke-width="1"/>',
        f'<circle cx="{_fmt_num(cx_c)}" cy="{_fmt_num(cy_c)}" r="2.2" fill="#94a3b8"/>',
    ]
    for dname, lbl, col, sw in (
        ("north", "N", "#f43f5e", 2.0),
        ("east", "E", "#cbd5e1", 1.2),
        ("south", "S", "#94a3b8", 1.2),
        ("west", "W", "#94a3b8", 1.2),
    ):
        vx, vy = dir_screen_fn(dname)
        mag = math.hypot(vx, vy)
        if mag < 1e-6:
            continue
        ux, uy = vx / mag, vy / mag
        ax, ay = cx_c + ux * arm_r, cy_c + uy * arm_r
        lx, ly = cx_c + ux * lbl_r, cy_c + uy * lbl_r + 3.0
        elems.append(
            f'<line x1="{_fmt_num(cx_c)}" y1="{_fmt_num(cy_c)}" x2="{_fmt_num(ax)}" y2="{_fmt_num(ay)}" stroke="{col}" stroke-width="{sw}" stroke-linecap="round"/>'
        )
        if lbl == "N":
            px, py = -uy, ux
            bx, by = ax - ux * 4.5, ay - uy * 4.5
            elems.append(
                f'<polygon points="{_fmt_num(ax + ux * 1.5)},{_fmt_num(ay + uy * 1.5)} {_fmt_num(bx + px * 3.0)},{_fmt_num(by + py * 3.0)} {_fmt_num(bx - px * 3.0)},{_fmt_num(by - py * 3.0)}" fill="{col}"/>'
            )
        cls_c = "cmpn" if lbl == "N" else "cmp"
        elems.append(f'<text class="{cls_c}" x="{_fmt_num(lx)}" y="{_fmt_num(ly)}">{lbl}</text>')
    return '<g class="compass">' + "".join(elems) + "</g>"


def render_isometric_svg(
    circuit: Dict[str, Any],
    *,
    blocks: Optional[List[Dict[str, Any]]] = None,
    entities: Optional[List[Dict[str, Any]]] = None,
    subticks: Optional[List[Dict[str, Any]]] = None,
    qc_links: bool = True,
    rotation: int = 0,
    layer_min_y: Optional[int] = None,
    layer_max_y: Optional[int] = None,
    width: int = 720,
    height: int = 460,
    show_labels: bool = True,
    title: Optional[str] = None,
    gt: Optional[int] = None,
    projection: str = "iso",
    light_overlay: Optional[Any] = None,
    spawn_cells: Optional[List[Dict[str, Any]]] = None,
    power_heatmap: bool = False,
    id_prefix: str = "",
) -> str:
    """Render a compact, zero-dependency 2.5D isometric or orthographic ('top'|'front'|'side') vector SVG."""
    w = max(200, int(width))
    h = max(160, int(height))
    rot = int(rotation) % 4
    proj = str(projection or "iso").strip().lower()
    if proj not in ("iso", "top", "front", "side"):
        raise ValueError(f"Unsupported projection '{projection}'; expected 'iso', 'top', 'front', or 'side'.")
    pfx = str(id_prefix or "")

    all_blocks = list(blocks if blocks is not None else (circuit.get("blocks") or []))
    all_entities = list(entities if entities is not None else (circuit.get("entities") or []))
    version = str(circuit.get("version") or "java_1_21")
    name = str(title or circuit.get("name") or "RedstoneForge Circuit")

    if gt is None:
        if subticks and isinstance(subticks[0], dict) and "gt" in subticks[0]:
            gt_val = int(subticks[0]["gt"])
        else:
            gt_val = int(circuit.get("gt") or 0)
    else:
        gt_val = int(gt)

    if all_blocks:
        xs = [int(b["pos"][0]) for b in all_blocks if b.get("pos")]
        ys = [int(b["pos"][1]) for b in all_blocks if b.get("pos")]
        zs = [int(b["pos"][2]) for b in all_blocks if b.get("pos")]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        min_z, max_z = min(zs), max(zs)
    else:
        min_x = max_x = min_y = max_y = min_z = max_z = 0

    span_x = max_x - min_x + 1
    span_y = max_y - min_y + 1
    span_z = max_z - min_z + 1

    visible_blocks = [
        b
        for b in all_blocks
        if b.get("pos")
        and (layer_min_y is None or int(b["pos"][1]) >= int(layer_min_y))
        and (layer_max_y is None or int(b["pos"][1]) <= int(layer_max_y))
    ]

    def _rot_coords(px: float, py: float, pz: float) -> Tuple[float, float, float]:
        rx = px - min_x
        ry = py - min_y
        rz = pz - min_z
        if rot == 1:
            rx, rz = (span_z - 1) - rz, rx
        elif rot == 2:
            rx, rz = (span_x - 1) - rx, (span_z - 1) - rz
        elif rot == 3:
            rx, rz = rz, (span_x - 1) - rx
        return rx, ry, rz

    def _rot_dir_vec(dx: float, dy: float, dz: float) -> Tuple[float, float, float]:
        if rot == 1:
            return (-dz, dy, dx)
        if rot == 2:
            return (-dx, dy, -dz)
        if rot == 3:
            return (dz, dy, -dx)
        return (dx, dy, dz)

    # Compute exact unit-tile bounding box so every build centers & fits cleanly
    unit_th = 0.52
    unit_bh = 0.62
    header_h = 40.0
    footer_h = 24.0
    pad_x = 24.0
    pad_y = 20.0
    avail_w = max(80.0, w - 2.0 * pad_x)
    avail_h = max(80.0, h - header_h - footer_h - 2.0 * pad_y)

    transformed: List[Dict[str, Any]] = []
    ux_min = float("inf")
    ux_max = float("-inf")
    uy_min = float("inf")
    uy_max = float("-inf")
    for b in visible_blocks:
        px, py, pz = int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2])
        rx, ry, rz = _rot_coords(float(px), float(py), float(pz))
        hf = _block_height_factor(b)
        if proj == "iso":
            ux = rx - rz
            uy = (rx + rz) * unit_th - ry * unit_bh
            ux_min = min(ux_min, ux - 1.0)
            ux_max = max(ux_max, ux + 1.0)
            uy_min = min(uy_min, uy - hf * unit_bh - 0.35)
            uy_max = max(uy_max, uy + 2.0 * unit_th)
        elif proj == "top":
            ux, uy = rx, rz
            ux_min = min(ux_min, ux - 0.5)
            ux_max = max(ux_max, ux + 0.5)
            uy_min = min(uy_min, uy - 0.5)
            uy_max = max(uy_max, uy + 0.5)
        elif proj == "front":
            ux, uy = rx, -ry
            ux_min = min(ux_min, ux - 0.5)
            ux_max = max(ux_max, ux + 0.5)
            uy_min = min(uy_min, uy - 0.5)
            uy_max = max(uy_max, uy + 0.5)
        else:  # side (+Z right, +Y up)
            ux, uy = rz, -ry
            ux_min = min(ux_min, ux - 0.5)
            ux_max = max(ux_max, ux + 0.5)
            uy_min = min(uy_min, uy - 0.5)
            uy_max = max(uy_max, uy + 0.5)
        transformed.append({"b": b, "pos": (px, py, pz), "rx": rx, "ry": ry, "rz": rz, "hf": hf})

    if not transformed:
        ux_min, ux_max, uy_min, uy_max = -2.0, 2.0, -2.0, 2.0

    unit_w = max(2.0, ux_max - ux_min)
    unit_h = max(2.0, uy_max - uy_min)
    max_tw = 34.0 if proj == "iso" else 42.0
    tile_w = max(4.0, min(max_tw, avail_w / unit_w, avail_h / unit_h))
    tile_h = tile_w * unit_th
    block_h = tile_w * unit_bh

    cx = (w * 0.5) - ((ux_min + ux_max) * 0.5) * tile_w
    cy = header_h + pad_y + (avail_h * 0.5) - ((uy_min + uy_max) * 0.5) * tile_w

    def _project_point(px: float, py: float, pz: float, hf: float = 1.0) -> Tuple[float, float]:
        rx, ry, rz = _rot_coords(px, py, pz)
        if proj == "iso":
            sx = cx + (rx - rz) * tile_w
            sy = cy + (rx + rz) * tile_h - ry * block_h
            return sx, sy + tile_h - block_h * hf
        if proj == "top":
            return cx + rx * tile_w, cy + rz * tile_w
        if proj == "front":
            return cx + rx * tile_w, cy - ry * tile_w
        return cx + rz * tile_w, cy - ry * tile_w

    def _dir_screen_vec(facing: str) -> Tuple[float, float]:
        dv = _DIR_VECTORS.get(facing.lower())
        if dv is None:
            return (0.0, 0.0)
        rdx, rdy, rdz = _rot_dir_vec(*dv)
        if proj == "iso":
            return ((rdx - rdz) * tile_w, (rdx + rdz) * tile_h - rdy * block_h)
        if proj == "top":
            return (rdx, rdz) if (abs(rdx) > 1e-6 or abs(rdz) > 1e-6) else (0.0, -rdy)
        if proj == "front":
            return (rdx, -rdy) if (abs(rdx) > 1e-6 or abs(rdy) > 1e-6) else (rdz * 0.5, rdz * 0.5)
        return (rdz, -rdy) if (abs(rdz) > 1e-6 or abs(rdy) > 1e-6) else (rdx * 0.5, rdx * 0.5)

    # Painter's algorithm order per projection
    if proj == "iso":
        transformed.sort(key=lambda it: (it["ry"], it["rx"] + it["rz"], it["rx"]))
    elif proj == "top":
        transformed.sort(key=lambda it: (it["ry"], it["rz"], it["rx"]))
    elif proj == "front":
        transformed.sort(key=lambda it: (it["rz"], it["ry"], it["rx"]))
    else:  # side
        transformed.sort(key=lambda it: (it["rx"], it["ry"], it["rz"]))

    # Deduplicate face fill colors (.c0, .c1, ...) and block glyphs (<defs><g id="b0">...)
    color_classes: Dict[str, str] = {}
    glyph_defs: Dict[Tuple[str, str, str, str, str], str] = {}
    def_elems: List[str] = []

    def _cls_for(color: str) -> str:
        c = color_classes.get(color)
        if c is None:
            c = f"{pfx}c{len(color_classes)}"
            color_classes[color] = c
        return c

    tw_s = _fmt_num(tile_w)
    th_s = _fmt_num(tile_h)

    def _glyph_for(hf: float, top_c: str, left_c: str, right_c: str, is_b36: bool = False) -> str:
        bh_val = block_h * hf
        bh_s = _fmt_num(bh_val)
        tag = "b36" if is_b36 else "std"
        key = (bh_s, top_c, left_c, right_c, tag)
        gid = glyph_defs.get(key)
        if gid is None:
            gid = f"{pfx}b{len(glyph_defs)}"
            glyph_defs[key] = gid
            tc, lc, rc = _cls_for(top_c), _cls_for(left_c), _cls_for(right_c)
            extra = ' class="b36"' if is_b36 else ""
            if proj == "iso":
                ly_s = _fmt_num(tile_h - bh_val)
                def_elems.append(
                    f'<g id="{gid}"{extra}>'
                    f'<path class="{tc}" d="M0 -{bh_s}l{tw_s} {th_s} -{tw_s} {th_s} -{tw_s} -{th_s}z"/>'
                    f'<path class="{lc}" d="M-{tw_s} {ly_s}l{tw_s} {th_s}v{bh_s}l-{tw_s} -{th_s}z"/>'
                    f'<path class="{rc}" d="M{tw_s} {ly_s}l-{tw_s} {th_s}v{bh_s}l{tw_s} -{th_s}z"/>'
                    "</g>"
                )
            else:
                half_s = _fmt_num(tile_w * 0.48)
                rect_s = _fmt_num(tile_w * 0.96)
                face_cls = tc if proj == "top" else (lc if proj == "front" else rc)
                def_elems.append(
                    f'<g id="{gid}"{extra}>'
                    f'<rect class="{face_cls}" x="-{half_s}" y="-{half_s}" width="{rect_s}" height="{rect_s}" rx="1.5"/>'
                    "</g>"
                )
        return gid

    face_elems: List[str] = []
    dir_elems: List[str] = []
    label_elems: List[str] = []
    top_centers: Dict[Tuple[int, int, int], Tuple[float, float]] = {}
    pos_to_blk: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    has_b36 = False

    for it in transformed:
        b = it["b"]
        pos = it["pos"]
        pos_to_blk[pos] = b
        btype = str(b.get("type") or "")
        is_b36 = btype in ("moving_piston", "b36")
        if is_b36:
            has_b36 = True

        top_c, left_c, right_c = _svg_heatmap_block_colors(b) if power_heatmap else _svg_block_colors(b)
        gid = _glyph_for(it["hf"], top_c, left_c, right_c, is_b36=is_b36)
        if proj == "iso":
            sx = cx + (it["rx"] - it["rz"]) * tile_w
            sy = cy + (it["rx"] + it["rz"]) * tile_h - it["ry"] * block_h
            bh = block_h * it["hf"]
            face_elems.append(f'<use href="#{gid}" x="{_fmt_num(sx)}" y="{_fmt_num(sy)}"/>')
            top_cx = sx
            top_cy = sy + tile_h - bh
        else:
            top_cx, top_cy = _project_point(float(pos[0]), float(pos[1]), float(pos[2]), it["hf"])
            face_elems.append(f'<use href="#{gid}" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy)}"/>')
        top_centers[pos] = (top_cx, top_cy)

        # Directional facing chevrons on pistons, observers, hoppers, repeaters, comparators, droppers, dispensers
        if btype in _DIRECTIONAL_SVG_TYPES and tile_w >= 7.0:
            facing = str(b.get("facing") or ("down" if btype == "hopper" else "east")).lower()
            vx, vy = _dir_screen_vec(facing)
            chev_sz = max(2.8, min(5.2, tile_w * 0.24))
            mag = math.hypot(vx, vy)
            if mag > 1e-6:
                shift = chev_sz * 0.65 if btype in ("repeater", "comparator") else 0.0
                ch_x = top_cx + (vx / mag) * shift
                ch_y = top_cy + (vy / mag) * shift
                dir_cls = "dirw" if btype in ("observer", "hopper", "dropper", "dispenser") else "dir"
                dir_elems.append(_chevron_svg(ch_x, ch_y, vx, vy, chev_sz, cls=dir_cls))

        if show_labels and tile_w >= 8.0:
            if btype == "dust" and int(b.get("power") or 0) > 0:
                label_elems.append(
                    f'<text class="lbl lw" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">{int(b["power"])}</text>'
                )
            elif btype == "repeater":
                delay = int(b.get("delay") or 1)
                label_elems.append(
                    f'<text class="lbl ld" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">R{delay}</text>'
                )
            elif btype == "comparator":
                txt = "C-" if b.get("mode") == "subtract" else "C="
                label_elems.append(
                    f'<text class="lbl ld" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">{txt}</text>'
                )
            elif is_b36:
                label_elems.append(
                    f'<text class="lbl lw" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">B36</text>'
                )

    # Dashed Java QC/BUD links: bright cyan (#22d3ee) when live QC-powered, muted slate (#64748b) when unpowered BUD-potential
    qc_live_elems: List[str] = []
    qc_bud_elems: List[str] = []
    if qc_links and version.lower() != "bedrock_1_21":
        qc_pairs: Dict[Tuple[Tuple[int, int, int], Tuple[int, int, int]], bool] = {}
        qc_offsets = ((0, 1, 0), (0, 2, 0), (1, 1, 0), (-1, 1, 0), (0, 1, 1), (0, 1, -1))
        adj6 = ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))
        for dst_pos, dst_blk in pos_to_blk.items():
            if str(dst_blk.get("type") or "") not in _QC_TARGET_TYPES:
                continue
            dx0, dy0, dz0 = dst_pos
            for ox, oy, oz in qc_offsets:
                src_pos = (dx0 + ox, dy0 + oy, dz0 + oz)
                src_blk = pos_to_blk.get(src_pos)
                if src_blk is None:
                    continue
                st = str(src_blk.get("type") or "")
                is_qc_src = st in _QC_SOURCE_TYPES
                is_live = _is_block_actively_powered(src_blk) if is_qc_src else False
                if not is_qc_src and st in ("solid", "stone", "smooth_stone", "cobblestone", "deepslate"):
                    # Solid block above piston that itself touches a redstone power component
                    for ax, ay, az in adj6:
                        nb = pos_to_blk.get((src_pos[0] + ax, src_pos[1] + ay, src_pos[2] + az))
                        if nb is not None and str(nb.get("type") or "") in _QC_SOURCE_TYPES:
                            is_qc_src = True
                            if _is_block_actively_powered(nb):
                                is_live = True
                if is_qc_src:
                    pair = (src_pos, dst_pos)
                    qc_pairs[pair] = qc_pairs.get(pair, False) or is_live
        if subticks:
            for ev in subticks:
                detail = f"{ev.get('kind', '')} {ev.get('detail', '')}".lower()
                if "qc" in detail or "bud" in detail:
                    ep = ev.get("pos")
                    if ep and len(ep) == 3:
                        dst_p = (int(ep[0]), int(ep[1]), int(ep[2]))
                        for cp in ev.get("causes") or []:
                            if cp and len(cp) == 3:
                                qc_pairs[((int(cp[0]), int(cp[1]), int(cp[2])), dst_p)] = True
        for (src_pos, dst_pos), is_live in sorted(qc_pairs.items()):
            p1 = top_centers.get(src_pos) or _project_point(float(src_pos[0]), float(src_pos[1]), float(src_pos[2]), 0.8)
            p2 = top_centers.get(dst_pos) or _project_point(float(dst_pos[0]), float(dst_pos[1]), float(dst_pos[2]), 0.8)
            mx = (p1[0] + p2[0]) * 0.5
            my = (p1[1] + p2[1]) * 0.5
            line_svg = f'<line x1="{_fmt_num(p1[0])}" y1="{_fmt_num(p1[1])}" x2="{_fmt_num(p2[0])}" y2="{_fmt_num(p2[1])}"/>'
            if is_live:
                qc_live_elems.append(line_svg)
                if show_labels:
                    qc_live_elems.append(
                        f'<text class="qcl" x="{_fmt_num(mx)}" y="{_fmt_num(my - 2)}">QC</text>'
                    )
            else:
                qc_bud_elems.append(line_svg)
                if show_labels:
                    qc_bud_elems.append(
                        f'<text class="budl" x="{_fmt_num(mx)}" y="{_fmt_num(my - 2)}">BUD</text>'
                    )

    # Optional light / mob-spawn cell overlay (from world.analyze)
    overlay_elems: List[str] = []
    overlay_cells = _extract_overlay_cells(light_overlay, spawn_cells)
    has_leak_overlay = False
    has_spawn_overlay = False
    for cell in overlay_cells[:160]:
        cp = cell.get("pos")
        if not cp or len(cp) < 3:
            continue
        cx0, cy0, cz0 = int(cp[0]), int(cp[1]), int(cp[2])
        if layer_min_y is not None and cy0 < int(layer_min_y):
            continue
        if layer_max_y is not None and cy0 > int(layer_max_y):
            continue
        ox_s, oy_s = _project_point(float(cx0), float(cy0), float(cz0), 0.25)
        is_leak = bool(cell.get("is_leak") or cell.get("leak"))
        s_classes = [str(s).lower() for s in (cell.get("spawn_classes") or [])]
        is_creeper_only = bool(cell.get("creeper_only")) or (s_classes == ["creeper"])
        if is_leak:
            has_leak_overlay = True
            col_o = "#ef4444"
            tag_o = f"L{int(cell.get('block_light', 0))}"
        elif is_creeper_only:
            has_spawn_overlay = True
            col_o = "#f59e0b"
            tag_o = "Cr"
        else:
            has_spawn_overlay = True
            col_o = "#a855f7"
            tag_o = f"S{int(cell.get('block_light', 0))}"
        r_o = max(3.2, min(5.5, tile_w * 0.22))
        overlay_elems.append(
            f'<circle cx="{_fmt_num(ox_s)}" cy="{_fmt_num(oy_s)}" r="{_fmt_num(r_o)}" fill="{col_o}" fill-opacity="0.78" stroke="#0b101b" stroke-width="0.8"/>'
        )
        if show_labels and tile_w >= 10.0:
            overlay_elems.append(
                f'<text class="ovl" x="{_fmt_num(ox_s)}" y="{_fmt_num(oy_s + 2.5)}">{html.escape(tag_o)}</text>'
            )

    # Port badges (IN / OUT)
    badge_elems: List[str] = []
    if show_labels:
        for role, pkey, fill_c in (("IN", "inputs", "#059669"), ("OUT", "outputs", "#d97706")):
            for port in circuit.get(pkey) or []:
                pos = port.get("pos")
                if not pos or len(pos) < 3:
                    continue
                ptup = (int(pos[0]), int(pos[1]), int(pos[2]))
                if layer_min_y is not None and ptup[1] < int(layer_min_y):
                    continue
                if layer_max_y is not None and ptup[1] > int(layer_max_y):
                    continue
                tc_pt = top_centers.get(ptup)
                if tc_pt is None:
                    px_p, py_p = _project_point(float(ptup[0]), float(ptup[1]), float(ptup[2]), 0.5)
                    bx, by = px_p, py_p - 12.0
                else:
                    bx, by = tc_pt[0], tc_pt[1] - 12.0
                tag = f"{role}:{port.get('name', '?')}"
                bw = max(24.0, len(tag) * 5.6 + 8.0)
                badge_elems.append(
                    f'<rect x="{_fmt_num(bx - bw * 0.5)}" y="{_fmt_num(by - 8)}" width="{_fmt_num(bw)}" height="12" rx="3" fill="{fill_c}" stroke="#0b101b" stroke-width="0.8"/>'
                    f'<text class="pb" x="{_fmt_num(bx)}" y="{_fmt_num(by + 1)}">{html.escape(tag)}</text>'
                )

    # Entity markers
    entity_elems: List[str] = []
    for ent in all_entities:
        epos = ent.get("pos")
        if not epos or len(epos) < 3:
            continue
        ex, ey, ez = float(epos[0]), float(epos[1]), float(epos[2])
        if layer_min_y is not None and ey < float(layer_min_y):
            continue
        if layer_max_y is not None and ey > float(layer_max_y) + 1.0:
            continue
        sx_e, ey_scr = _project_point(ex - 0.5, ey, ez - 0.5, 0.5)
        ename = str(ent.get("mob") or ent.get("type") or "entity")
        entity_elems.append(
            f'<circle cx="{_fmt_num(sx_e)}" cy="{_fmt_num(ey_scr)}" r="4.5" fill="#ec4899" stroke="#fff" stroke-width="1"/>'
        )
        if show_labels:
            entity_elems.append(
                f'<text class="ent" x="{_fmt_num(sx_e)}" y="{_fmt_num(ey_scr - 7)}">{html.escape(ename)}</text>'
            )

    # Numbered sub-tick execution badges (1, 2, 3... colored by Phase 0-5)
    subtick_elems: List[str] = []
    used_phases: Set[int] = set()
    if subticks:
        pos_hits: Dict[Tuple[int, int, int], int] = {}
        for idx, ev in enumerate(subticks[:24], start=1):
            ep = ev.get("pos")
            if not ep or len(ep) < 3:
                continue
            ptup = (int(ep[0]), int(ep[1]), int(ep[2]))
            if layer_min_y is not None and ptup[1] < int(layer_min_y):
                continue
            if layer_max_y is not None and ptup[1] > int(layer_max_y):
                continue
            phase = int(ev.get("phase") or 1)
            used_phases.add(phase)
            pcol = _PHASE_COLORS.get(phase, "#38bdf8")
            hit = pos_hits.get(ptup, 0)
            pos_hits[ptup] = hit + 1
            tc_pt = top_centers.get(ptup)
            if tc_pt is None:
                cx_b, cy_b = _project_point(float(ptup[0]), float(ptup[1]), float(ptup[2]), 0.8)
            else:
                cx_b, cy_b = tc_pt
            cx_b += hit * 11.5
            cy_b -= 4.0
            subtick_elems.append(
                f'<circle cx="{_fmt_num(cx_b)}" cy="{_fmt_num(cy_b)}" r="6.5" fill="{pcol}" stroke="#0b101b" stroke-width="1.2"/>'
                f'<text class="sb" x="{_fmt_num(cx_b)}" y="{_fmt_num(cy_b + 3)}">{idx}</text>'
            )

    # Build deduplicated CSS block
    css_parts = [
        ".bg{fill:#0b101b}",
        ".hdr{fill:#131a29;stroke:#1e293b}",
        ".t1{fill:#f1f5f9;font:700 13px system-ui,sans-serif}",
        ".t2{fill:#94a3b8;font:10.5px ui-monospace,monospace}",
        ".f{stroke:rgba(0,0,0,.35);stroke-width:.7;stroke-linejoin:round}",
        ".b36{stroke:#e879f9;stroke-dasharray:3 2;stroke-width:1.1}",
        ".dir{fill:none;stroke:#0f172a;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round}",
        ".dirw{fill:none;stroke:#f8fafc;stroke-width:1.5;stroke-linecap:round;stroke-linejoin:round}",
        ".lbl{font:700 8.5px ui-monospace,monospace;text-anchor:middle}",
        ".lw{fill:#fff}.ld{fill:#0f172a}",
        ".ovl{fill:#0b101b;font:700 7px ui-monospace,monospace;text-anchor:middle}",
        ".pb{fill:#fff;font:700 8px ui-monospace,monospace;text-anchor:middle}",
        ".sb{fill:#0b101b;font:700 8px ui-monospace,monospace;text-anchor:middle}",
        ".ent{fill:#f9a8d4;font:600 8.5px ui-monospace,monospace;text-anchor:middle}",
        ".qcl{fill:#22d3ee;font:700 8px ui-monospace,monospace;text-anchor:middle;stroke:none}",
        ".budl{fill:#94a3b8;font:700 7.5px ui-monospace,monospace;text-anchor:middle;stroke:none}",
        ".cmp{fill:#cbd5e1;font:700 8.5px ui-monospace,monospace;text-anchor:middle}",
        ".cmpn{fill:#fb7185;font:700 9.5px ui-monospace,monospace;text-anchor:middle}",
        ".leg{fill:#94a3b8;font:9.5px ui-monospace,monospace}",
    ]
    for color, cname in color_classes.items():
        css_parts.append(f".{cname}{{fill:{color}}}")

    meta_text = f"{span_x}x{span_y}x{span_z} | {len(visible_blocks)} blocks | {version} | GT {gt_val}"
    if proj != "iso":
        meta_text += f" | {proj.upper()}"
    elif rot != 0:
        meta_text += f" | ROT {rot * 90}deg"
    if layer_min_y is not None and layer_max_y is not None:
        meta_text += f" | Y={int(layer_min_y)}" if int(layer_min_y) == int(layer_max_y) else f" | Y={int(layer_min_y)}..{int(layer_max_y)}"
    elif layer_min_y is not None:
        meta_text += f" | Y>={int(layer_min_y)}"
    elif layer_max_y is not None:
        meta_text += f" | Y<={int(layer_max_y)}"
    if power_heatmap:
        meta_text += " | HEATMAP"

    # Compact footer legend
    leg_items: List[str] = []
    lx_cur = 12.0
    ly_base = h - 8.0
    if power_heatmap:
        legend_swatches: List[Tuple[str, str]] = [
            (_HEATMAP_SS_HEX[0], "SS0"),
            (_HEATMAP_SS_HEX[4], "SS4"),
            (_HEATMAP_SS_HEX[8], "SS8"),
            (_HEATMAP_SS_HEX[12], "SS12"),
            (_HEATMAP_SS_HEX[15], "SS15"),
            ("#475569", "Struct"),
        ]
    else:
        legend_swatches = [
            ("#ef4444", "Dust/Torch"),
            ("#fb923c", "Repeater"),
            ("#38bdf8", "Comparator"),
            ("#86efac", "Piston"),
            ("#facc15", "Lamp"),
        ]
    if has_b36:
        legend_swatches.append(("#c084fc", "B36"))
    if qc_live_elems:
        legend_swatches.append(("#22d3ee", "QC Live"))
    if qc_bud_elems:
        legend_swatches.append(("#64748b", "BUD"))
    if has_leak_overlay:
        legend_swatches.append(("#ef4444", "Leak"))
    if has_spawn_overlay:
        legend_swatches.append(("#f59e0b", "Spawn"))
    for pnum in sorted(used_phases):
        legend_swatches.append((_PHASE_COLORS.get(pnum, "#38bdf8"), _PHASE_LABELS.get(pnum, f"P{pnum}")))

    for col, lab in legend_swatches:
        if lx_cur > w - 64:
            break
        leg_items.append(
            f'<rect x="{_fmt_num(lx_cur)}" y="{_fmt_num(ly_base - 7)}" width="8" height="8" rx="1.5" fill="{col}"/>'
            f'<text class="leg" x="{_fmt_num(lx_cur + 11)}" y="{_fmt_num(ly_base)}">{html.escape(lab)}</text>'
        )
        lx_cur += 18.0 + len(lab) * 5.8

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
        f"<style>{''.join(css_parts)}</style>",
    ]
    if def_elems:
        parts.append("<defs>" + "".join(def_elems) + "</defs>")
    parts.extend(
        [
            f'<rect class="bg" width="{w}" height="{h}" rx="8"/>',
            f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="38" rx="7"/>',
            f'<text class="t1" x="14" y="18">{html.escape(name)}</text>',
            f'<text class="t2" x="14" y="32">{html.escape(meta_text)}</text>',
            '<g class="f">' + "".join(face_elems) + "</g>",
        ]
    )
    if dir_elems:
        parts.append("<g>" + "".join(dir_elems) + "</g>")
    if label_elems:
        parts.append("<g>" + "".join(label_elems) + "</g>")
    if overlay_elems:
        parts.append("<g>" + "".join(overlay_elems) + "</g>")
    if qc_bud_elems:
        parts.append(
            '<g stroke="#64748b" stroke-dasharray="3 3" stroke-width="1.1" opacity="0.72" fill="none" stroke-linecap="round">'
            + "".join(qc_bud_elems)
            + "</g>"
        )
    if qc_live_elems:
        parts.append(
            '<g stroke="#22d3ee" stroke-dasharray="4 3" stroke-width="1.6" fill="none" stroke-linecap="round">'
            + "".join(qc_live_elems)
            + "</g>"
        )
    if entity_elems:
        parts.append("<g>" + "".join(entity_elems) + "</g>")
    if badge_elems:
        parts.append("<g>" + "".join(badge_elems) + "</g>")
    if subtick_elems:
        parts.append("<g>" + "".join(subtick_elems) + "</g>")
    compass_svg = _compass_rose_svg(w, h, _dir_screen_vec, proj)
    if compass_svg:
        parts.append(compass_svg)
    parts.append("<g>" + "".join(leg_items) + "</g>")
    parts.append("</svg>")
    return "\n".join(parts)


def render_diff_svg(
    circuit_a: Any,
    circuit_b: Any,
    *,
    rotation: int = 0,
    layer_min_y: Optional[int] = None,
    layer_max_y: Optional[int] = None,
    width: int = 760,
    height: int = 480,
    show_labels: bool = True,
    title: Optional[str] = None,
    projection: str = "iso",
) -> str:
    """Render an isometric/ortho diff SVG highlighting added (green), removed (translucent red ghost) & modified (amber) blocks."""
    ca = circuit_a.to_dict() if hasattr(circuit_a, "to_dict") and callable(circuit_a.to_dict) else dict(circuit_a or {})
    cb = circuit_b.to_dict() if hasattr(circuit_b, "to_dict") and callable(circuit_b.to_dict) else dict(circuit_b or {})

    w = max(220, int(width))
    h = max(180, int(height))
    rot = int(rotation) % 4
    proj = str(projection or "iso").strip().lower()
    if proj not in ("iso", "top", "front", "side"):
        raise ValueError(f"Unsupported projection '{projection}'; expected 'iso', 'top', 'front', or 'side'.")

    def _sig(blk: Dict[str, Any]) -> Dict[str, Any]:
        return {k: v for k, v in blk.items() if k != "pos"}

    map_a: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    map_b: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for b in ca.get("blocks") or []:
        p = b.get("pos")
        if p and len(p) >= 3:
            map_a[(int(p[0]), int(p[1]), int(p[2]))] = b
    for b in cb.get("blocks") or []:
        p = b.get("pos")
        if p and len(p) >= 3:
            map_b[(int(p[0]), int(p[1]), int(p[2]))] = b

    all_coords = sorted(set(map_a.keys()) | set(map_b.keys()))
    if all_coords:
        min_x = min(p[0] for p in all_coords)
        max_x = max(p[0] for p in all_coords)
        min_y = min(p[1] for p in all_coords)
        max_y = max(p[1] for p in all_coords)
        min_z = min(p[2] for p in all_coords)
        max_z = max(p[2] for p in all_coords)
    else:
        min_x = max_x = min_y = max_y = min_z = max_z = 0
    span_x = max_x - min_x + 1
    span_y = max_y - min_y + 1
    span_z = max_z - min_z + 1

    entries: List[Dict[str, Any]] = []
    n_add = n_rem = n_mod = n_unch = 0
    for pos in all_coords:
        ba = map_a.get(pos)
        bb = map_b.get(pos)
        if ba is None and bb is not None:
            status = "added"
            blk = bb
            n_add += 1
        elif bb is None and ba is not None:
            status = "removed"
            blk = ba
            n_rem += 1
        elif ba is not None and bb is not None:
            if _sig(ba) != _sig(bb):
                status = "modified"
                blk = bb
                n_mod += 1
            else:
                status = "unchanged"
                blk = bb
                n_unch += 1
        else:
            continue
        if layer_min_y is not None and pos[1] < int(layer_min_y):
            continue
        if layer_max_y is not None and pos[1] > int(layer_max_y):
            continue
        entries.append({"pos": pos, "b": blk, "status": status})

    def _rot_coords(px: float, py: float, pz: float) -> Tuple[float, float, float]:
        rx, ry, rz = px - min_x, py - min_y, pz - min_z
        if rot == 1:
            rx, rz = (span_z - 1) - rz, rx
        elif rot == 2:
            rx, rz = (span_x - 1) - rx, (span_z - 1) - rz
        elif rot == 3:
            rx, rz = rz, (span_x - 1) - rx
        return rx, ry, rz

    def _rot_dir_vec(dx: float, dy: float, dz: float) -> Tuple[float, float, float]:
        if rot == 1:
            return (-dz, dy, dx)
        if rot == 2:
            return (-dx, dy, -dz)
        if rot == 3:
            return (dz, dy, -dx)
        return (dx, dy, dz)

    unit_th = 0.52
    unit_bh = 0.62
    header_h = 40.0
    footer_h = 24.0
    pad_x = 24.0
    pad_y = 20.0
    avail_w = max(80.0, w - 2.0 * pad_x)
    avail_h = max(80.0, h - header_h - footer_h - 2.0 * pad_y)

    transformed: List[Dict[str, Any]] = []
    ux_min = uy_min = float("inf")
    ux_max = uy_max = float("-inf")
    for item in entries:
        px, py, pz = item["pos"]
        rx, ry, rz = _rot_coords(float(px), float(py), float(pz))
        hf = _block_height_factor(item["b"])
        if proj == "iso":
            ux = rx - rz
            uy = (rx + rz) * unit_th - ry * unit_bh
            ux_min = min(ux_min, ux - 1.0)
            ux_max = max(ux_max, ux + 1.0)
            uy_min = min(uy_min, uy - hf * unit_bh - 0.35)
            uy_max = max(uy_max, uy + 2.0 * unit_th)
        elif proj == "top":
            ux, uy = rx, rz
            ux_min, ux_max = min(ux_min, ux - 0.5), max(ux_max, ux + 0.5)
            uy_min, uy_max = min(uy_min, uy - 0.5), max(uy_max, uy + 0.5)
        elif proj == "front":
            ux, uy = rx, -ry
            ux_min, ux_max = min(ux_min, ux - 0.5), max(ux_max, ux + 0.5)
            uy_min, uy_max = min(uy_min, uy - 0.5), max(uy_max, uy + 0.5)
        else:
            ux, uy = rz, -ry
            ux_min, ux_max = min(ux_min, ux - 0.5), max(ux_max, ux + 0.5)
            uy_min, uy_max = min(uy_min, uy - 0.5), max(uy_max, uy + 0.5)
        transformed.append({**item, "rx": rx, "ry": ry, "rz": rz, "hf": hf})

    if not transformed:
        ux_min, ux_max, uy_min, uy_max = -2.0, 2.0, -2.0, 2.0

    unit_w = max(2.0, ux_max - ux_min)
    unit_h = max(2.0, uy_max - uy_min)
    max_tw = 34.0 if proj == "iso" else 42.0
    tile_w = max(4.0, min(max_tw, avail_w / unit_w, avail_h / unit_h))
    tile_h = tile_w * unit_th
    block_h = tile_w * unit_bh
    cx = (w * 0.5) - ((ux_min + ux_max) * 0.5) * tile_w
    cy = header_h + pad_y + (avail_h * 0.5) - ((uy_min + uy_max) * 0.5) * tile_w

    def _dir_screen_vec(facing: str) -> Tuple[float, float]:
        dv = _DIR_VECTORS.get(facing.lower())
        if dv is None:
            return (0.0, 0.0)
        rdx, rdy, rdz = _rot_dir_vec(*dv)
        if proj == "iso":
            return ((rdx - rdz) * tile_w, (rdx + rdz) * tile_h - rdy * block_h)
        if proj == "top":
            return (rdx, rdz) if (abs(rdx) > 1e-6 or abs(rdz) > 1e-6) else (0.0, -rdy)
        if proj == "front":
            return (rdx, -rdy) if (abs(rdx) > 1e-6 or abs(rdy) > 1e-6) else (rdz * 0.5, rdz * 0.5)
        return (rdz, -rdy) if (abs(rdz) > 1e-6 or abs(rdy) > 1e-6) else (rdx * 0.5, rdx * 0.5)

    if proj == "iso":
        transformed.sort(key=lambda it: (it["ry"], it["rx"] + it["rz"], it["rx"]))
    elif proj == "top":
        transformed.sort(key=lambda it: (it["ry"], it["rz"], it["rx"]))
    elif proj == "front":
        transformed.sort(key=lambda it: (it["rz"], it["ry"], it["rx"]))
    else:
        transformed.sort(key=lambda it: (it["rx"], it["ry"], it["rz"]))

    tw_s = _fmt_num(tile_w)
    th_s = _fmt_num(tile_h)
    face_elems: List[str] = []
    badge_elems: List[str] = []

    _DIFF_PALETTE: Dict[str, Tuple[str, str, str, str]] = {
        "added": ("#4ade80", "#22c55e", "#15803d", "dadd"),
        "removed": ("rgba(248,113,113,0.44)", "rgba(239,68,68,0.36)", "rgba(185,28,28,0.32)", "drem"),
        "modified": ("#fde047", "#f59e0b", "#d97706", "dmod"),
        "unchanged": ("rgba(100,116,139,0.38)", "rgba(71,85,105,0.32)", "rgba(51,65,85,0.28)", "dunc"),
    }

    for it in transformed:
        status = it["status"]
        tc, lc, rc, cls = _DIFF_PALETTE[status]
        bh_val = block_h * it["hf"]
        bh_s = _fmt_num(bh_val)
        if proj == "iso":
            sx = cx + (it["rx"] - it["rz"]) * tile_w
            sy = cy + (it["rx"] + it["rz"]) * tile_h - it["ry"] * block_h
            ly_s = _fmt_num(tile_h - bh_val)
            face_elems.append(
                f'<g class="{cls}" transform="translate({_fmt_num(sx)},{_fmt_num(sy)})">'
                f'<path fill="{tc}" d="M0 -{bh_s}l{tw_s} {th_s} -{tw_s} {th_s} -{tw_s} -{th_s}z"/>'
                f'<path fill="{lc}" d="M-{tw_s} {ly_s}l{tw_s} {th_s}v{bh_s}l-{tw_s} -{th_s}z"/>'
                f'<path fill="{rc}" d="M{tw_s} {ly_s}l-{tw_s} {th_s}v{bh_s}l{tw_s} -{th_s}z"/>'
                "</g>"
            )
            top_cx, top_cy = sx, sy + tile_h - bh_val
        else:
            if proj == "top":
                top_cx, top_cy = cx + it["rx"] * tile_w, cy + it["rz"] * tile_w
            elif proj == "front":
                top_cx, top_cy = cx + it["rx"] * tile_w, cy - it["ry"] * tile_w
            else:
                top_cx, top_cy = cx + it["rz"] * tile_w, cy - it["ry"] * tile_w
            half_s = _fmt_num(tile_w * 0.48)
            rect_s = _fmt_num(tile_w * 0.96)
            fc = tc if proj == "top" else (lc if proj == "front" else rc)
            face_elems.append(
                f'<rect class="{cls}" fill="{fc}" x="{_fmt_num(top_cx - tile_w * 0.48)}" y="{_fmt_num(top_cy - tile_w * 0.48)}" width="{rect_s}" height="{rect_s}" rx="1.5"/>'
            )

        if show_labels and tile_w >= 8.0 and status != "unchanged":
            sym = "+" if status == "added" else ("-" if status == "removed" else "~")
            lcls = "lw" if status == "removed" else "ld"
            badge_elems.append(
                f'<text class="lbl {lcls}" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">{sym}</text>'
            )

    name_a = str(ca.get("name") or "circuit_a")
    name_b = str(cb.get("name") or "circuit_b")
    hdr_title = str(title or f"Circuit Diff: {name_a} -> {name_b}")
    meta_text = f"+{n_add} added | -{n_rem} removed | ~{n_mod} modified | {n_unch} unchanged | {span_x}x{span_y}x{span_z}"
    if proj != "iso":
        meta_text += f" | {proj.upper()}"
    elif rot != 0:
        meta_text += f" | ROT {rot * 90}deg"
    if layer_min_y is not None and layer_max_y is not None:
        meta_text += f" | Y={int(layer_min_y)}" if int(layer_min_y) == int(layer_max_y) else f" | Y={int(layer_min_y)}..{int(layer_max_y)}"
    elif layer_min_y is not None:
        meta_text += f" | Y>={int(layer_min_y)}"
    elif layer_max_y is not None:
        meta_text += f" | Y<={int(layer_max_y)}"

    leg_items: List[str] = []
    lx_cur = 12.0
    ly_base = h - 8.0
    for col, lab in (
        ("#22c55e", f"Added (+{n_add})"),
        ("#ef4444", f"Removed (-{n_rem})"),
        ("#f59e0b", f"Modified (~{n_mod})"),
        ("#64748b", f"Unchanged ({n_unch})"),
    ):
        leg_items.append(
            f'<rect x="{_fmt_num(lx_cur)}" y="{_fmt_num(ly_base - 7)}" width="8" height="8" rx="1.5" fill="{col}"/>'
            f'<text class="leg" x="{_fmt_num(lx_cur + 11)}" y="{_fmt_num(ly_base)}">{html.escape(lab)}</text>'
        )
        lx_cur += 20.0 + len(lab) * 5.8

    css = (
        ".bg{fill:#0b101b}.hdr{fill:#131a29;stroke:#1e293b}"
        ".t1{fill:#f1f5f9;font:700 13px system-ui,sans-serif}"
        ".t2{fill:#94a3b8;font:10.5px ui-monospace,monospace}"
        ".dadd{stroke:#14532d;stroke-width:.9;stroke-linejoin:round}"
        ".drem{stroke:#f87171;stroke-width:1.0;stroke-dasharray:3 2;stroke-linejoin:round}"
        ".dmod{stroke:#78350f;stroke-width:.9;stroke-linejoin:round}"
        ".dunc{stroke:rgba(15,23,42,.35);stroke-width:.6;stroke-linejoin:round}"
        ".lbl{font:700 9.5px ui-monospace,monospace;text-anchor:middle}"
        ".lw{fill:#fee2e2}.ld{fill:#0f172a}"
        ".cmp{fill:#cbd5e1;font:700 8.5px ui-monospace,monospace;text-anchor:middle}"
        ".cmpn{fill:#fb7185;font:700 9.5px ui-monospace,monospace;text-anchor:middle}"
        ".leg{fill:#94a3b8;font:9.5px ui-monospace,monospace}"
    )

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
        f"<style>{css}</style>",
        f'<rect class="bg" width="{w}" height="{h}" rx="8"/>',
        f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="38" rx="7"/>',
        f'<text class="t1" x="14" y="18">{html.escape(hdr_title)}</text>',
        f'<text class="t2" x="14" y="32">{html.escape(meta_text)}</text>',
        "<g>" + "".join(face_elems) + "</g>",
    ]
    if badge_elems:
        parts.append("<g>" + "".join(badge_elems) + "</g>")
    compass_svg = _compass_rose_svg(w, h, _dir_screen_vec, proj)
    if compass_svg:
        parts.append(compass_svg)
    parts.append("<g>" + "".join(leg_items) + "</g>")
    parts.append("</svg>")
    return "\n".join(parts)


def render_contact_sheet_svg(
    circuit: Dict[str, Any],
    *,
    blocks: Optional[List[Dict[str, Any]]] = None,
    entities: Optional[List[Dict[str, Any]]] = None,
    subticks: Optional[List[Dict[str, Any]]] = None,
    qc_links: bool = True,
    angles: Sequence[int] = (0, 1, 2, 3),
    projections: Optional[Sequence[str]] = None,
    layer_min_y: Optional[int] = None,
    layer_max_y: Optional[int] = None,
    light_overlay: Optional[Any] = None,
    spawn_cells: Optional[List[Dict[str, Any]]] = None,
    power_heatmap: bool = False,
    width: int = 960,
    height: int = 640,
    show_labels: bool = True,
    title: Optional[str] = None,
    gt: Optional[int] = None,
) -> str:
    """Compose a multi-angle (default 2x2) contact-sheet SVG combining multiple isometric or ortho views."""
    views: List[Tuple[str, int, str]] = []
    if projections:
        for pr in projections:
            views.append((str(pr), 0, f"{str(pr).upper()} view"))
    else:
        for ang in angles:
            r = int(ang) % 4
            views.append(("iso", r, f"Iso {r * 90}deg (rot={r})"))
    if not views:
        views = [("iso", 0, "Iso 0deg (rot=0)")]

    n = len(views)
    cols = 1 if n == 1 else 2
    rows = (n + cols - 1) // cols
    w = max(320, int(width))
    h = max(240, int(height))
    top_bar = 30
    gap = 6
    cell_w = max(200, (w - gap * (cols + 1)) // cols)
    cell_h = max(160, (h - top_bar - gap * (rows + 1)) // rows)
    total_w = cols * cell_w + gap * (cols + 1)
    total_h = top_bar + rows * cell_h + gap * (rows + 1)

    base_name = str(title or circuit.get("name") or "Circuit")
    gt_str = f"GT {int(gt)}" if gt is not None else "Static"
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total_w} {total_h}" width="{total_w}" height="{total_h}">',
        f'<rect width="{total_w}" height="{total_h}" rx="10" fill="#070b14"/>',
        f'<text x="14" y="20" fill="#f1f5f9" font-family="system-ui,sans-serif" font-size="13" font-weight="700">'
        f'{html.escape(base_name)} — {n}-View Contact Sheet ({html.escape(gt_str)})</text>',
    ]
    for idx, (proj_name, rot_val, label) in enumerate(views):
        r_idx = idx // cols
        c_idx = idx % cols
        vx = gap + c_idx * (cell_w + gap)
        vy = top_bar + gap + r_idx * (cell_h + gap)
        panel_svg = render_isometric_svg(
            circuit,
            blocks=blocks,
            entities=entities,
            subticks=subticks,
            qc_links=qc_links,
            rotation=rot_val,
            layer_min_y=layer_min_y,
            layer_max_y=layer_max_y,
            width=cell_w,
            height=cell_h,
            show_labels=show_labels,
            title=label,
            gt=gt,
            projection=proj_name,
            light_overlay=light_overlay,
            spawn_cells=spawn_cells,
            power_heatmap=power_heatmap,
            id_prefix=f"p{idx}_",
        )
        inner = panel_svg.replace(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {cell_w} {cell_h}" width="{cell_w}" height="{cell_h}">',
            f'<svg x="{vx}" y="{vy}" viewBox="0 0 {cell_w} {cell_h}" width="{cell_w}" height="{cell_h}">',
            1,
        )
        parts.append(inner)
    parts.append("</svg>")
    return "\n".join(parts)


_SIX_VIEW_SPECS: Tuple[Tuple[str, int, str], ...] = (
    ("top", 0, "Top (+Y)"),
    ("front", 0, "Front (South)"),
    ("side", 0, "Right (East)"),
    ("side", 2, "Left (West)"),
    ("iso", 0, "Iso 0° (NE)"),
    ("iso", 2, "Iso 180° (SW)"),
)


def render_six_view_svg(
    circuit: Dict[str, Any],
    *,
    blocks: Optional[List[Dict[str, Any]]] = None,
    entities: Optional[List[Dict[str, Any]]] = None,
    subticks: Optional[List[Dict[str, Any]]] = None,
    qc_links: bool = True,
    layer_min_y: Optional[int] = None,
    layer_max_y: Optional[int] = None,
    light_overlay: Optional[Any] = None,
    spawn_cells: Optional[List[Dict[str, Any]]] = None,
    power_heatmap: bool = False,
    width: int = 1200,
    height: int = 760,
    show_labels: bool = True,
    title: Optional[str] = None,
    gt: Optional[int] = None,
) -> str:
    """Compose a crisp 3x2 orthographic + isometric 6-view verification sheet SVG.

    Panels: Top (+Y), Front (South), Right (East), Left (West), Iso 0° (NE), Iso 180° (SW).
    Includes shared title bar, bounding dimensions, block/entity counts, port legend,
    and optional `light_overlay`, `qc_links`, `subticks`, and `power_heatmap` overlays.
    """
    c_dict = circuit.to_dict() if hasattr(circuit, "to_dict") and callable(circuit.to_dict) else dict(circuit or {})
    all_blocks = list(blocks if blocks is not None else (c_dict.get("blocks") or []))
    all_entities = list(entities if entities is not None else (c_dict.get("entities") or []))
    version = str(c_dict.get("version") or "java_1_21_4")
    base_name = str(title or c_dict.get("name") or "Circuit")

    if all_blocks:
        xs = [int(b["pos"][0]) for b in all_blocks if b.get("pos")]
        ys = [int(b["pos"][1]) for b in all_blocks if b.get("pos")]
        zs = [int(b["pos"][2]) for b in all_blocks if b.get("pos")]
        span_x = (max(xs) - min(xs) + 1) if xs else 0
        span_y = (max(ys) - min(ys) + 1) if ys else 0
        span_z = (max(zs) - min(zs) + 1) if zs else 0
    else:
        span_x = span_y = span_z = 0
    vol = span_x * span_y * span_z

    cols, rows = 3, 2
    w = max(660, int(width))
    h = max(420, int(height))
    top_bar = 44
    bottom_bar = 28
    gap = 6
    cell_w = max(210, (w - gap * (cols + 1)) // cols)
    cell_h = max(170, (h - top_bar - bottom_bar - gap * (rows + 1)) // rows)
    total_w = cols * cell_w + gap * (cols + 1)
    total_h = top_bar + bottom_bar + rows * cell_h + gap * (rows + 1)

    gt_str = f"GT {int(gt)}" if gt is not None else "Static"
    meta_parts = [
        f"Bounds: {span_x}x{span_y}x{span_z} (vol={vol})",
        f"Blocks: {len(all_blocks)}",
        f"Entities: {len(all_entities)}",
        version,
        gt_str,
    ]
    if power_heatmap:
        meta_parts.append("POWER HEATMAP")
    if light_overlay:
        meta_parts.append("LIGHT OVERLAY")
    if subticks:
        meta_parts.append(f"SUBTICKS ({len(subticks)})")
    meta_line = " | ".join(meta_parts)

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total_w} {total_h}" width="{total_w}" height="{total_h}">',
        f'<rect width="{total_w}" height="{total_h}" rx="10" fill="#070b14"/>',
        f'<rect x="6" y="4" width="{total_w - 12}" height="{top_bar - 8}" rx="7" fill="#131a29" stroke="#1e293b"/>',
        f'<text x="16" y="20" fill="#f1f5f9" font-family="system-ui,sans-serif" font-size="13.5" font-weight="700">'
        f'{html.escape(base_name)} — 6-View Verification Sheet</text>',
        f'<text x="16" y="34" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="10.5">'
        f'{html.escape(meta_line)}</text>',
    ]

    for idx, (proj_name, rot_val, label) in enumerate(_SIX_VIEW_SPECS):
        r_idx = idx // cols
        c_idx = idx % cols
        vx = gap + c_idx * (cell_w + gap)
        vy = top_bar + gap + r_idx * (cell_h + gap)
        panel_svg = render_isometric_svg(
            c_dict,
            blocks=blocks,
            entities=entities,
            subticks=subticks,
            qc_links=qc_links,
            rotation=rot_val,
            layer_min_y=layer_min_y,
            layer_max_y=layer_max_y,
            width=cell_w,
            height=cell_h,
            show_labels=show_labels,
            title=label,
            gt=gt,
            projection=proj_name,
            light_overlay=light_overlay,
            spawn_cells=spawn_cells,
            power_heatmap=power_heatmap,
            id_prefix=f"sv{idx}_",
        )
        inner = panel_svg.replace(
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {cell_w} {cell_h}" width="{cell_w}" height="{cell_h}">',
            f'<svg x="{vx}" y="{vy}" viewBox="0 0 {cell_w} {cell_h}" width="{cell_w}" height="{cell_h}">',
            1,
        )
        parts.append(inner)

    # Shared bottom port & heatmap legend bar
    bar_y = total_h - bottom_bar + 4
    parts.append(
        f'<rect x="6" y="{bar_y}" width="{total_w - 12}" height="{bottom_bar - 8}" rx="5" fill="#101726" stroke="#1e293b"/>'
    )
    lx = 16.0
    ly = float(bar_y + 13)
    in_ports = [p for p in (c_dict.get("inputs") or []) if isinstance(p, dict)]
    out_ports = [p for p in (c_dict.get("outputs") or []) if isinstance(p, dict)]
    legend_elems: List[str] = []
    if in_ports:
        in_str = ", ".join(f"{p.get('name', '?')}@{p.get('pos', [])}" for p in in_ports[:6])
        lbl = f"IN: {in_str}"
        legend_elems.append(
            f'<rect x="{_fmt_num(lx)}" y="{_fmt_num(ly - 8)}" width="8" height="8" rx="2" fill="#059669"/>'
            f'<text x="{_fmt_num(lx + 12)}" y="{_fmt_num(ly)}" fill="#cbd5e1" font-family="ui-monospace,monospace" font-size="9.5">{html.escape(lbl)}</text>'
        )
        lx += 22.0 + len(lbl) * 5.8
    if out_ports and lx < total_w - 160:
        out_str = ", ".join(f"{p.get('name', '?')}@{p.get('pos', [])}" for p in out_ports[:6])
        lbl = f"OUT: {out_str}"
        legend_elems.append(
            f'<rect x="{_fmt_num(lx)}" y="{_fmt_num(ly - 8)}" width="8" height="8" rx="2" fill="#d97706"/>'
            f'<text x="{_fmt_num(lx + 12)}" y="{_fmt_num(ly)}" fill="#cbd5e1" font-family="ui-monospace,monospace" font-size="9.5">{html.escape(lbl)}</text>'
        )
        lx += 22.0 + len(lbl) * 5.8
    if not in_ports and not out_ports:
        legend_elems.append(
            f'<text x="{_fmt_num(lx)}" y="{_fmt_num(ly)}" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="9.5">Ports: none</text>'
        )
        lx += 90.0
    if power_heatmap and lx < total_w - 180:
        hx_start = float(total_w - 178)
        legend_elems.append(
            f'<text x="{_fmt_num(hx_start - 36)}" y="{_fmt_num(ly)}" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="9">SS 0</text>'
        )
        for ss_i, hx_col in enumerate(_HEATMAP_SS_HEX):
            legend_elems.append(
                f'<rect x="{_fmt_num(hx_start + ss_i * 8.5)}" y="{_fmt_num(ly - 8)}" width="8" height="8" fill="{hx_col}"/>'
            )
        legend_elems.append(
            f'<text x="{_fmt_num(hx_start + 16 * 8.5 + 4)}" y="{_fmt_num(ly)}" fill="#94a3b8" font-family="ui-monospace,monospace" font-size="9">15</text>'
        )
    parts.append('<g class="six-view-legend">' + "".join(legend_elems) + "</g>")
    parts.append("</svg>")
    return "\n".join(parts)


def format_waveform_ascii(
    channels: Dict[str, Sequence[int]],
    ticks: int,
    analog_channels: Optional[Iterable[str]] = None,
) -> str:
    """Format digital (`_`/`#`) and analog (`0..F` hex) redstone waveforms for compact LLM text output."""
    if not channels:
        return "(no channels)"

    analog_set: Set[str] = set(analog_channels) if analog_channels is not None else set()
    sample_len = max((len(v) for v in channels.values()), default=max(0, int(ticks)) + 1)
    if sample_len <= 0:
        sample_len = max(1, int(ticks) + 1)

    # Auto-detect analog channels if not explicitly specified
    if analog_channels is None:
        for ch, vals in channels.items():
            if any(int(v) > 1 or int(v) < 0 for v in vals):
                analog_set.add(ch)

    name_w = max(4, max(len(str(ch)) for ch in channels.keys()))
    step = 5 if sample_len <= 60 else 10
    ruler_chars = [" "] * sample_len
    for t in range(0, sample_len, step):
        lbl = str(t)
        for j, ch_c in enumerate(lbl):
            if t + j < sample_len:
                ruler_chars[t + j] = ch_c
    lines = [f"{'GT'.ljust(name_w)} |{''.join(ruler_chars).rstrip()}"]
    lines.append(f"{'-' * name_w}-+{'-' * sample_len}")

    for ch, vals in channels.items():
        is_analog = ch in analog_set or any(int(v) > 1 for v in vals)
        row: List[str] = []
        for v in vals:
            iv = int(v)
            if is_analog:
                row.append(f"{max(0, min(15, iv)):X}")
            else:
                row.append("#" if iv > 0 else "_")
        lines.append(f"{str(ch).ljust(name_w)} |{''.join(row)}")
    return "\n".join(lines)


def render_waveform_svg(
    waveform_data: Dict[str, Any],
    *,
    width: int = 760,
    row_height: int = 28,
    title: Optional[str] = None,
) -> str:
    """Render a crisp dark-theme vector SVG logic-analyzer timing diagram."""
    w = max(320, int(width))
    rh = max(20, int(row_height))
    channels: Dict[str, Sequence[int]] = waveform_data.get("channels") or {}
    ch_names = list(channels.keys())
    ticks = int(waveform_data.get("ticks") or max((len(v) - 1 for v in channels.values()), default=0))
    gt_range = waveform_data.get("gt_range") or [0, ticks]
    gt_start = int(gt_range[0])
    sample_count = max((len(v) for v in channels.values()), default=max(1, ticks + 1))
    span_ticks = max(1, sample_count - 1)

    explicit_analog = waveform_data.get("analog_channels")
    analog_set: Set[str] = set(explicit_analog) if explicit_analog is not None else set()
    for ch, vals in channels.items():
        if any(int(v) > 1 for v in vals):
            analog_set.add(ch)

    subtick_phases = waveform_data.get("subtick_phases") or {}
    has_subticks = bool(subtick_phases)

    longest_lbl = max((len(str(n)) for n in ch_names), default=6)
    pad_l = float(max(92, min(165, longest_lbl * 7 + 22)))
    pad_r = 18.0
    header_h = 34.0
    axis_h = 20.0
    subtick_h = 16.0 if has_subticks else 0.0
    footer_h = 24.0
    plot_w = max(100.0, w - pad_l - pad_r)
    rows_h = max(1, len(ch_names)) * rh
    total_h = int(math.ceil(header_h + axis_h + subtick_h + rows_h + footer_h))
    plot_top = header_h + axis_h + subtick_h

    def _x_at(idx: int) -> float:
        return pad_l + (float(idx) / float(max(1, sample_count))) * plot_w

    # Gridlines & GT axis labels
    grid_elems: List[str] = []
    tick_step = 1 if sample_count <= 21 else (2 if sample_count <= 45 else (5 if sample_count <= 105 else 10))
    for i in range(sample_count):
        x = _x_at(i)
        is_major = (i % tick_step) == 0 or i == sample_count - 1
        cls = "gm" if is_major else "gn"
        grid_elems.append(
            f'<line class="{cls}" x1="{_fmt_num(x)}" y1="{_fmt_num(header_h + axis_h)}" x2="{_fmt_num(x)}" y2="{_fmt_num(plot_top + rows_h)}"/>'
        )
        if is_major:
            grid_elems.append(
                f'<text class="ax" x="{_fmt_num(x)}" y="{_fmt_num(header_h + 13)}">{gt_start + i}</text>'
            )

    # Sub-tick phase activity strip (Phase 1-5 colored pips)
    pip_elems: List[str] = []
    if has_subticks:
        strip_y = header_h + axis_h + subtick_h * 0.5
        pip_elems.append(
            f'<text class="sublbl" x="10" y="{_fmt_num(strip_y + 3)}">Sub-ticks</text>'
        )
        phase_items: List[Tuple[int, Dict[str, Any]]] = []
        if isinstance(subtick_phases, dict):
            for gk, pmap in subtick_phases.items():
                if isinstance(pmap, dict):
                    phase_items.append((int(gk), pmap))
        elif isinstance(subtick_phases, list):
            for item in subtick_phases:
                if isinstance(item, dict) and "gt" in item:
                    phase_items.append((int(item["gt"]), item.get("phases") or {}))
        for gt_k, pmap in sorted(phase_items):
            idx = gt_k - gt_start
            if idx < 0 or idx >= sample_count:
                continue
            bx = _x_at(idx)
            active_phases = sorted(int(pk) for pk, cnt in pmap.items() if int(cnt) > 0)
            for j, pnum in enumerate(active_phases[:6]):
                pcol = _PHASE_COLORS.get(pnum, "#38bdf8")
                px_pip = bx + 2.5 + j * 4.0
                pip_elems.append(
                    f'<circle cx="{_fmt_num(px_pip)}" cy="{_fmt_num(strip_y)}" r="2.1" fill="{pcol}"/>'
                )

    # Channel rows
    lane_elems: List[str] = []
    for r_idx, ch_name in enumerate(ch_names):
        vals = [int(v) for v in channels[ch_name]]
        y0 = plot_top + r_idx * rh
        y_hi = y0 + 5.0
        y_lo = y0 + rh - 5.0
        col = _WAVE_LANE_COLORS[r_idx % len(_WAVE_LANE_COLORS)]
        is_analog = ch_name in analog_set

        if r_idx % 2 == 1:
            lane_elems.append(
                f'<rect class="band" x="0" y="{_fmt_num(y0)}" width="{w}" height="{rh}"/>'
            )
        lane_elems.append(
            f'<line class="sep" x1="0" y1="{_fmt_num(y0 + rh)}" x2="{w}" y2="{_fmt_num(y0 + rh)}"/>'
        )
        lane_elems.append(
            f'<text class="ch" x="10" y="{_fmt_num(y0 + rh * 0.62)}" fill="{col}">{html.escape(str(ch_name))}</text>'
        )
        if not vals:
            continue

        # Build orthogonal step path
        def _val_y(v: int) -> float:
            if is_analog:
                frac = max(0.0, min(1.0, float(v) / 15.0))
                return y_lo - frac * (y_lo - y_hi)
            return y_hi if v > 0 else y_lo

        path_cmds: List[str] = []
        fill_rects: List[str] = []
        val_labels: List[str] = []

        for i, v in enumerate(vals):
            x_cur = _x_at(i)
            x_next = _x_at(i + 1)
            y_cur = _val_y(v)
            if i == 0:
                path_cmds.append(f"M{_fmt_num(x_cur)} {_fmt_num(y_cur)}H{_fmt_num(x_next)}")
            else:
                if y_cur != _val_y(vals[i - 1]):
                    path_cmds.append(f"V{_fmt_num(y_cur)}")
                path_cmds.append(f"H{_fmt_num(x_next)}")
            if (not is_analog and v > 0) or (is_analog and v > 0):
                bar_h = max(0.5, y_lo - y_cur)
                fill_rects.append(
                    f'<rect x="{_fmt_num(x_cur)}" y="{_fmt_num(y_cur)}" width="{_fmt_num(max(1.0, x_next - x_cur))}" height="{_fmt_num(bar_h)}" fill="{col}" opacity="0.14"/>'
                )
            if is_analog and (i == 0 or v != vals[i - 1]):
                val_labels.append(
                    f'<text class="av" x="{_fmt_num(x_cur + 2.5)}" y="{_fmt_num(max(y0 + 9.0, y_cur - 2.0))}">{v}</text>'
                )

        lane_elems.extend(fill_rects)
        lane_elems.append(
            f'<path class="tr" stroke="{col}" d="{"".join(path_cmds)}"/>'
        )
        lane_elems.extend(val_labels)

    if not ch_names:
        lane_elems.append(
            f'<text class="t2" x="{_fmt_num(pad_l)}" y="{_fmt_num(plot_top + 18)}">No channels recorded</text>'
        )

    # Footer Phase 0-5 legend
    leg_elems: List[str] = []
    lx = 12.0
    ly = total_h - 8.0
    for pnum in (0, 1, 2, 3, 4, 5):
        pcol = _PHASE_COLORS[pnum]
        plbl = _PHASE_LABELS[pnum]
        leg_elems.append(
            f'<circle cx="{_fmt_num(lx + 4)}" cy="{_fmt_num(ly - 3)}" r="3" fill="{pcol}"/>'
            f'<text class="leg" x="{_fmt_num(lx + 10)}" y="{_fmt_num(ly)}">{plbl}</text>'
        )
        lx += 16.0 + len(plbl) * 5.6

    hdr_title = str(title or "Redstone Logic Analyzer Waveform")
    hdr_meta = f"GT {gt_start}..{gt_start + span_ticks} | {len(ch_names)} channels"

    css = (
        ".bg{fill:#0b101b}.hdr{fill:#131a29;stroke:#1e293b}"
        ".t1{fill:#f1f5f9;font:700 12.5px system-ui,sans-serif}"
        ".t2{fill:#94a3b8;font:10px ui-monospace,monospace}"
        ".gm{stroke:#243044;stroke-width:1}.gn{stroke:#161e2e;stroke-width:.7}"
        ".ax{fill:#94a3b8;font:9px ui-monospace,monospace;text-anchor:middle}"
        ".band{fill:#101726}.sep{stroke:#1b2436;stroke-width:.8}"
        ".ch{font:700 10.5px ui-monospace,monospace}"
        ".sublbl{fill:#64748b;font:600 9px ui-monospace,monospace}"
        ".tr{fill:none;stroke-width:2;stroke-linejoin:miter}"
        ".av{fill:#e2e8f0;font:700 8.5px ui-monospace,monospace}"
        ".leg{fill:#94a3b8;font:9.5px ui-monospace,monospace}"
    )

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {total_h}" width="{w}" height="{total_h}">',
        f"<style>{css}</style>",
        f'<rect class="bg" width="{w}" height="{total_h}" rx="8"/>',
        f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="32" rx="7"/>',
        f'<text class="t1" x="12" y="20">{html.escape(hdr_title)}</text>',
        f'<text class="t2" x="{w - 12}" y="20" text-anchor="end">{html.escape(hdr_meta)}</text>',
        "<g>" + "".join(grid_elems) + "</g>",
    ]
    if pip_elems:
        parts.append("<g>" + "".join(pip_elems) + "</g>")
    parts.append("<g>" + "".join(lane_elems) + "</g>")
    parts.append("<g>" + "".join(leg_elems) + "</g>")
    parts.append("</svg>")
    return "\n".join(parts)


_DIR_ARROW: Dict[str, str] = {
    "north": "^",
    "south": "v",
    "east": ">",
    "west": "<",
    "up": "^",
    "down": "v",
}


def _block_slice_token(blk: Dict[str, Any], *, waterlogged: bool = False, show_state: bool = True) -> Tuple[str, str]:
    """Return `(compact_token, legend_description)` for a block in `render_slice_ascii`."""
    t = str(blk.get("type") or "")
    facing = str(blk.get("facing") or "")
    arrow = _DIR_ARROW.get(facing, "")

    if t == "dust":
        p = max(0, min(15, int(blk.get("power") or 0)))
        tok = f"D{p:X}" if show_state else "DU"
        desc = "redstone_dust (D0..DF power)" if show_state else "redstone_dust"
    elif t == "repeater":
        delay = max(1, min(4, int(blk.get("delay") or 1)))
        tok = f"R{delay}{arrow or '>'}"
        desc = "repeater (R<delay><dir>)"
    elif t == "comparator":
        out = max(0, min(15, int(blk.get("output") or 0)))
        if show_state and out > 0:
            tok = f"C{out:X}"
        else:
            tok = "C-" if blk.get("mode") == "subtract" else "C="
        desc = "comparator (C=/C-/C1..CF)"
    elif t in ("piston", "sticky_piston"):
        ext = bool(blk.get("extended"))
        if show_state and ext:
            tok = f"P{arrow or '^'}"
            desc = "extended_piston (P<dir>)"
        elif t == "sticky_piston":
            tok = f"S{arrow or '^'}"
            desc = "sticky_piston (S<dir>)"
        else:
            tok = f"p{arrow or '^'}"
            desc = "piston (p<dir>)"
    elif t == "piston_head":
        tok, desc = "PH", "piston_head"
    elif t in ("moving_piston", "b36"):
        tok, desc = "B36", "moving_piston (Block 36)"
    elif t == "observer":
        tok = "O*" if (show_state and blk.get("powered")) else "OB"
        desc = "observer (OB / O* powered)"
    elif t == "torch":
        tok = "T*" if (not show_state or blk.get("lit", True)) else "T."
        desc = "redstone_torch (T* lit / T. off)"
    elif t == "hopper":
        tok = f"H{arrow or 'v'}"
        desc = "hopper (H<dir>)"
    elif t == "dropper":
        tok, desc = "DR", "dropper"
    elif t == "dispenser":
        tok, desc = "DS", "dispenser"
    elif t == "lever":
        tok = "L*" if (show_state and blk.get("powered")) else "LV"
        desc = "lever (LV / L* on)"
    elif t == "button" or t.endswith("_button"):
        tok = "B*" if (show_state and blk.get("powered")) else "BT"
        desc = "button (BT / B* pressed)"
    elif t == "lamp":
        tok = "L#" if (show_state and blk.get("lit")) else "LM"
        desc = "redstone_lamp (LM / L# lit)"
    elif t == "copper_bulb":
        tok = "K#" if (show_state and blk.get("lit")) else "KB"
        desc = "copper_bulb (KB / K# lit)"
    elif t == "redstone_block":
        tok, desc = "RB", "redstone_block"
    elif t in ("slime", "slime_block"):
        tok, desc = "SL", "slime_block"
    elif t in ("honey", "honey_block"):
        tok, desc = "HN", "honey_block"
    elif t == "obsidian":
        tok, desc = "OX", "obsidian"
    elif t == "glazed_terracotta":
        tok, desc = "GT", "glazed_terracotta"
    elif t == "target":
        tok, desc = "TG", "target"
    elif t == "glowstone":
        tok, desc = "GL", "glowstone"
    elif t == "glass":
        tok, desc = "GS", "glass"
    elif t == "top_slab" or t.endswith("_slab"):
        tok, desc = "TS", "top_slab"
    elif t == "trapdoor" or t.endswith("_trapdoor"):
        tok = "To" if (show_state and blk.get("open")) else "TD"
        desc = "trapdoor (TD closed / To open)"
    elif t == "rail" or t.endswith("_rail"):
        tok = "R*" if (show_state and blk.get("powered")) else "RL"
        desc = "rail (RL / R* powered)"
    elif t == "note_block":
        tok, desc = "NB", "note_block"
    elif t == "tnt":
        tok, desc = "TN", "tnt"
    elif t == "water":
        tok, desc = "WT", "water"
    elif t == "bubble_column":
        tok, desc = "BC", "bubble_column"
    elif t == "lava":
        tok, desc = "LA", "lava"
    elif t in ("sand", "red_sand"):
        tok, desc = "SD", "sand"
    elif t == "gravel":
        tok, desc = "GV", "gravel"
    elif t in ("sculk_sensor", "calibrated_sculk_sensor"):
        tok, desc = "SC", t
    elif t == "daylight_detector":
        tok, desc = "DD", "daylight_detector"
    elif t == "container":
        ck = str(blk.get("kind") or "")
        if "shulker" in ck:
            tok, desc = "SB", "shulker_box"
        elif "chest" in ck:
            tok, desc = "CH", ck
        elif "furnace" in ck or ck == "smoker":
            tok, desc = "FN", ck
        elif ck == "crafter":
            tok, desc = "CR", "crafter"
        elif ck == "shelf":
            tok, desc = "SH", "shelf"
        elif ck == "lectern":
            tok, desc = "LC", "lectern"
        else:
            tok, desc = "CN", ck or "container"
    elif t in ("solid", "stone", "smooth_stone", "cobblestone", "deepslate") or t.endswith("_wool") or t.endswith("_planks"):
        tok, desc = "##", "solid_block"
    elif "shulker" in t:
        tok, desc = "SB", t
    elif "chest" in t:
        tok, desc = "CH", t
    elif "furnace" in t:
        tok, desc = "FN", t
    else:
        clean = t.replace("minecraft:", "")
        tok = (clean[:2].upper() if clean else "??")
        desc = clean or "unknown"

    if waterlogged:
        tok = (tok[:2] + "~") if len(tok) >= 2 else (tok + "~")
        desc = f"{desc} (WL/~ waterlogged)"
    return tok, desc


def render_slice_ascii(
    circuit_or_state: Any,
    axis: str = "y",
    layers: Optional[Sequence[int]] = None,
    bounds: Optional[Any] = None,
    show_state: bool = True,
) -> Dict[str, Any]:
    """Slice a 3D circuit or live simulation/timeline state along `'y'`, `'x'`, or `'z'` into crisp LLM-friendly ASCII + structured cells."""
    if hasattr(circuit_or_state, "to_dict") and callable(circuit_or_state.to_dict):
        data = circuit_or_state.to_dict()
    elif isinstance(circuit_or_state, dict):
        data = circuit_or_state
    else:
        raise TypeError(f"Expected circuit/state dict or CircuitBuilder, got {type(circuit_or_state).__name__}")

    ax = str(axis or "y").strip().lower()
    if ax not in ("x", "y", "z"):
        raise ValueError(f"Invalid slice axis '{axis}'; expected 'x', 'y', or 'z'.")

    # Support circuit dict, simulate() output (final_circuit), or timeline state (blocks at top level)
    if "blocks" in data:
        raw_blocks = list(data.get("blocks") or [])
        wl_raw = list(data.get("waterlogged") or [])
    elif isinstance(data.get("final_circuit"), dict):
        fc = data["final_circuit"]
        raw_blocks = list(fc.get("blocks") or [])
        wl_raw = list(fc.get("waterlogged") or [])
    elif isinstance(data.get("state"), dict):
        st = data["state"]
        raw_blocks = list(st.get("blocks") or [])
        wl_raw = list(st.get("waterlogged") or [])
    else:
        raw_blocks = []
        wl_raw = []

    wl_set: Set[Tuple[int, int, int]] = set()
    for wp in wl_raw:
        if wp and len(wp) >= 3:
            wl_set.add((int(wp[0]), int(wp[1]), int(wp[2])))

    bmin: Optional[Tuple[int, int, int]] = None
    bmax: Optional[Tuple[int, int, int]] = None
    if bounds is not None:
        if isinstance(bounds, dict) and "min" in bounds and "max" in bounds:
            p0, p1 = bounds["min"], bounds["max"]
        else:
            p0, p1 = bounds[0], bounds[1]
        bmin = (min(int(p0[0]), int(p1[0])), min(int(p0[1]), int(p1[1])), min(int(p0[2]), int(p1[2])))
        bmax = (max(int(p0[0]), int(p1[0])), max(int(p0[1]), int(p1[1])), max(int(p0[2]), int(p1[2])))

    bmap: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for b in raw_blocks:
        pos = b.get("pos")
        if not pos or len(pos) < 3:
            continue
        pt = (int(pos[0]), int(pos[1]), int(pos[2]))
        if bmin is not None and bmax is not None:
            if not (bmin[0] <= pt[0] <= bmax[0] and bmin[1] <= pt[1] <= bmax[1] and bmin[2] <= pt[2] <= bmax[2]):
                continue
        if b.get("waterlogged") is True or (isinstance(b.get("props"), dict) and b["props"].get("waterlogged") == "true"):
            wl_set.add(pt)
        bmap[pt] = b

    if not bmap:
        return {
            "axis": ax,
            "bounds": {"min": [0, 0, 0], "max": [0, 0, 0]},
            "layers": [],
            "legend": {},
            "cells": [],
            "ascii": f"(empty slice on axis={ax})",
        }

    xs = [p[0] for p in bmap]
    ys = [p[1] for p in bmap]
    zs = [p[2] for p in bmap]
    min_x, max_x = min(xs), max(xs)
    min_y, max_y = min(ys), max(ys)
    min_z, max_z = min(zs), max(zs)

    if ax == "y":
        avail_layers = sorted(set(ys))
        col_axis, row_axis = "X", "Z"
        col_vals = list(range(min_x, max_x + 1))
        row_vals = list(range(min_z, max_z + 1))
    elif ax == "x":
        avail_layers = sorted(set(xs))
        col_axis, row_axis = "Z", "Y"
        col_vals = list(range(min_z, max_z + 1))
        row_vals = list(range(max_y, min_y - 1, -1))
    else:
        avail_layers = sorted(set(zs))
        col_axis, row_axis = "X", "Y"
        col_vals = list(range(min_x, max_x + 1))
        row_vals = list(range(max_y, min_y - 1, -1))

    if layers is not None:
        layer_list = [int(lv) for lv in layers]
    else:
        layer_list = avail_layers

    used_legend: Dict[str, str] = {}
    cells: List[Dict[str, Any]] = []
    out_lines: List[str] = []
    has_any_wl = False

    col_hdr = " ".join(f"{c:>3}" for c in col_vals)
    row_lbl_w = max(3, max((len(str(r)) for r in row_vals), default=2) + 2)

    for lv in layer_list:
        out_lines.append(f"=== {ax.upper()}={lv} ({col_axis} cols, {row_axis} rows) ===")
        out_lines.append(f"{' ' * row_lbl_w} {col_hdr}")
        for rv in row_vals:
            row_toks: List[str] = []
            for cv in col_vals:
                if ax == "y":
                    pt = (cv, lv, rv)
                elif ax == "x":
                    pt = (lv, rv, cv)
                else:
                    pt = (cv, rv, lv)
                blk = bmap.get(pt)
                if blk is None:
                    row_toks.append("  .")
                    continue
                is_wl = pt in wl_set
                if is_wl:
                    has_any_wl = True
                tok, desc = _block_slice_token(blk, waterlogged=is_wl, show_state=show_state)
                used_legend.setdefault(tok, desc)
                row_toks.append(f"{tok:>3}")
                cell: Dict[str, Any] = {"pos": [pt[0], pt[1], pt[2]], "token": tok, "type": blk.get("type")}
                if is_wl:
                    cell["waterlogged"] = True
                if show_state:
                    st_info = {
                        k: v
                        for k, v in blk.items()
                        if k not in ("pos", "type") and v not in (False, 0, None, "")
                    }
                    if st_info:
                        cell["state"] = st_info
                cells.append(cell)
            rlbl = f"{row_axis}{rv}".rjust(row_lbl_w)
            out_lines.append(f"{rlbl} {' '.join(row_toks)}")

    if has_any_wl:
        used_legend.setdefault("WL", "~ suffix marks waterlogged block")

    if used_legend:
        leg_str = ", ".join(f"{k}={v}" for k, v in list(used_legend.items())[:18])
        out_lines.append(f"Legend: {leg_str}")

    return {
        "axis": ax,
        "bounds": {"min": [min_x, min_y, min_z], "max": [max_x, max_y, max_z]},
        "layers": layer_list,
        "legend": used_legend,
        "cells": cells,
        "ascii": "\n".join(out_lines),
    }
