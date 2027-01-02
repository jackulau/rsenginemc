"""Self-contained interactive 2.5D Isometric + Layer Slicer + Waveform + Hill-Climb HTML & Vector SVG Visualizer."""

from __future__ import annotations
import csv
from datetime import datetime, timezone
import html
import io
import json
import math
import re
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
        "title": title or circuit.get("name", "RSEngineMC Circuit"),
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
  if (t === "trial_spawner") {{
    const om = b.ominous === true || (b.props && String(b.props.ominous).toLowerCase() === "true");
    return om ? ["#22d3ee", "#164e63", "#083344"] : ["#fb923c", "#334155", "#1e293b"];
  }}
  if (t === "vault") {{
    const om = b.ominous === true || (b.props && String(b.props.ominous).toLowerCase() === "true");
    return om ? ["#38bdf8", "#1e3a5f", "#0f172a"] : ["#f59e0b", "#475569", "#334155"];
  }}
  if (t === "creaking_heart") {{
    const st = String(b.creaking_heart_state || (b.props && b.props.creaking_heart_state) || "uprooted").toLowerCase();
    return st === "awake" ? ["#fb923c", "#4b5563", "#27272a"] : ["#6b7280", "#4b5563", "#374151"];
  }}
  if (t === "pale_oak_log") return ["#9ca3af", "#6b7280", "#4b5563"];
  if (t === "pale_oak_planks") return ["#e5e7eb", "#cbd5e1", "#94a3b8"];
  if (t === "pale_oak_leaves") return ["#a1aca5", "#7d8982", "#5e6963"];
  if (t === "pale_hanging_moss") return ["#a8b5ab", "#7e8d82", "#5c6a60"];
  if (t === "open_eyeblossom") return ["#fb923c", "#f97316", "#64748b"];
  if (t === "closed_eyeblossom") return ["#64748b", "#475569", "#334155"];
  if (t === "resin_block") return ["#f97316", "#ea580c", "#c2410c"];
  if (t === "resin_bricks") return ["#ea580c", "#c2410c", "#9a3412"];
  if (t === "resin_clump") return ["#fb923c", "#f97316", "#c2410c"];
  if (t === "copper_golem_statue" || (t && t.endsWith("_copper_golem_statue"))) {{
    const src = mcId || t;
    if (src.includes("oxidized")) return ["#5eead4", "#14b8a6", "#0f766e"];
    if (src.includes("weathered")) return ["#6ee7b7", "#10b981", "#047857"];
    if (src.includes("exposed")) return ["#d69e7a", "#b07655", "#8a563b"];
    return ["#e07a3f", "#b45309", "#92400e"];
  }}
  if (t === "copper_chest" || (t && t.endsWith("_copper_chest")) || (t === "container" && b.kind === "copper_chest")) {{
    const src = mcId || t;
    if (src.includes("oxidized")) return ["#5eead4", "#0d9488", "#115e59"];
    if (src.includes("weathered")) return ["#6ee7b7", "#059669", "#065f46"];
    if (src.includes("exposed")) return ["#d69e7a", "#a16244", "#7c472d"];
    return ["#ea8c42", "#c26227", "#9a4a1a"];
  }}
  if (t === "shelf" || (t && t.endsWith("_shelf")) || (t === "container" && b.kind === "shelf")) {{
    const src = mcId || t;
    if (src.includes("pale_oak")) return ["#e2e8f0", "#cbd5e1", "#94a3b8"];
    return ["#c89b6e", "#a17548", "#7c5630"];
  }}
  if (t === "anvil" || t === "chipped_anvil" || t === "damaged_anvil") return ["#52525b", "#3f3f46", "#27272a"];
  if (t === "grindstone") return ["#a8a29e", "#78716c", "#57534e"];
  if (t === "bell") return ["#facc15", "#ca8a04", "#a16207"];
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
    if t == "beacon":
        return ("#67e8f9", "#22d3ee", "#0e7490")
    if t == "conduit":
        return ("#5eead4", "#0d9488", "#115e59")
    if t == "lightning_rod" or t.endswith("_lightning_rod"):
        is_pw = bool(b.get("powered")) or str(props.get("powered", "")).lower() == "true"
        if is_pw:
            return ("#fef08a", "#fb923c", "#ea580c")
        if "oxidized" in t:
            return ("#5eead4", "#14b8a6", "#0f766e")
        if "weathered" in t:
            return ("#6ee7b7", "#10b981", "#047857")
        if "exposed" in t:
            return ("#d69e7a", "#b07655", "#8a563b")
        return ("#f59e0b", "#d97706", "#b45309")
    if t == "sponge":
        return ("#fde047", "#eab308", "#ca8a04")
    if t == "wet_sponge":
        return ("#a3e635", "#84cc16", "#4d7c0f")
    if t == "redstone_ore":
        is_lit = bool(b.get("lit")) or str(props.get("lit", "")).lower() == "true"
        return ("#f87171", "#dc2626", "#7f1d1d") if is_lit else ("#94a3b8", "#991b1b", "#475569")
    if t == "deepslate_redstone_ore":
        is_lit = bool(b.get("lit")) or str(props.get("lit", "")).lower() == "true"
        return ("#f87171", "#b91c1c", "#450a0a") if is_lit else ("#64748b", "#7f1d1d", "#1e293b")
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
    if t == "trial_spawner":
        is_om = bool(b.get("ominous")) or str(props.get("ominous", "")).lower() == "true"
        return ("#22d3ee", "#164e63", "#083344") if is_om else ("#fb923c", "#334155", "#1e293b")
    if t == "vault":
        is_om = bool(b.get("ominous")) or str(props.get("ominous", "")).lower() == "true"
        return ("#38bdf8", "#1e3a5f", "#0f172a") if is_om else ("#f59e0b", "#475569", "#334155")
    if t == "creaking_heart":
        ch_st = str(b.get("creaking_heart_state") or props.get("creaking_heart_state") or "uprooted").lower()
        return ("#fb923c", "#4b5563", "#27272a") if ch_st == "awake" else ("#6b7280", "#4b5563", "#374151")
    if t == "pale_oak_log":
        return ("#9ca3af", "#6b7280", "#4b5563")
    if t == "pale_oak_planks":
        return ("#e5e7eb", "#cbd5e1", "#94a3b8")
    if t == "pale_oak_leaves":
        return ("#a1aca5", "#7d8982", "#5e6963")
    if t == "pale_hanging_moss":
        return ("#a8b5ab", "#7e8d82", "#5c6a60")
    if t == "open_eyeblossom":
        return ("#fb923c", "#f97316", "#64748b")
    if t == "closed_eyeblossom":
        return ("#64748b", "#475569", "#334155")
    if t == "resin_block":
        return ("#f97316", "#ea580c", "#c2410c")
    if t == "resin_bricks":
        return ("#ea580c", "#c2410c", "#9a3412")
    if t == "resin_clump":
        return ("#fb923c", "#f97316", "#c2410c")
    if t == "copper_golem_statue" or t.endswith("_copper_golem_statue"):
        src_cg = (mc_id or t).lower()
        if "oxidized" in src_cg:
            return ("#5eead4", "#14b8a6", "#0f766e")
        if "weathered" in src_cg:
            return ("#6ee7b7", "#10b981", "#047857")
        if "exposed" in src_cg:
            return ("#d69e7a", "#b07655", "#8a563b")
        return ("#e07a3f", "#b45309", "#92400e")
    if t == "copper_chest" or t.endswith("_copper_chest") or (t == "container" and str(b.get("kind") or "") == "copper_chest"):
        src_cc = (mc_id or t).lower()
        if "oxidized" in src_cc:
            return ("#5eead4", "#0d9488", "#115e59")
        if "weathered" in src_cc:
            return ("#6ee7b7", "#059669", "#065f46")
        if "exposed" in src_cc:
            return ("#d69e7a", "#a16244", "#7c472d")
        return ("#ea8c42", "#c26227", "#9a4a1a")
    if t == "shelf" or t.endswith("_shelf") or (t == "container" and str(b.get("kind") or "") == "shelf"):
        src_sh = (mc_id or t).lower()
        if "pale_oak" in src_sh:
            return ("#e2e8f0", "#cbd5e1", "#94a3b8")
        return ("#c89b6e", "#a17548", "#7c5630")
    if t in ("lever", "button"):
        return ("#34d399", "#059669", "#047857") if b.get("powered") else ("#9ca3af", "#6b7280", "#4b5563")
    if t == "rail":
        return ("#f97316", "#b45309", "#78350f") if b.get("powered") else ("#cbd5e1", "#94a3b8", "#64748b")
    if t == "note_block":
        return ("#a16207", "#854d0e", "#713f12")
    if t in ("anvil", "chipped_anvil", "damaged_anvil"):
        return ("#52525b", "#3f3f46", "#27272a")
    if t == "grindstone":
        return ("#a8a29e", "#78716c", "#57534e")
    if t == "bell":
        return ("#facc15", "#ca8a04", "#a16207")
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
    if t in ("note_block", "tripwire", "lightning_rod") or t.endswith("_lightning_rod"):
        props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        is_pw = bool(blk.get("powered")) or bool(blk.get("triggered")) or str(props.get("powered", "")).lower() == "true"
        return 15 if is_pw else 0
    if t in ("redstone_ore", "deepslate_redstone_ore"):
        props = blk.get("props") if isinstance(blk.get("props"), dict) else {}
        is_lit = bool(blk.get("lit")) or str(props.get("lit", "")).lower() == "true"
        return 9 if is_lit else 0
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


def _extract_beacons_conduits(
    world_report: Optional[Dict[str, Any]],
    light_overlay: Any,
    visible_blocks: Sequence[Dict[str, Any]],
) -> Tuple[List[Dict[str, Any]], List[Dict[str, Any]]]:
    """Collect Beacon & Conduit descriptors from `world_report` / `light_overlay` with fallback scan over `visible_blocks`."""
    rep = world_report if isinstance(world_report, dict) else (light_overlay if isinstance(light_overlay, dict) else {})
    beacons: List[Dict[str, Any]] = []
    conduits: List[Dict[str, Any]] = []
    seen_b: Set[Tuple[int, int, int]] = set()
    seen_c: Set[Tuple[int, int, int]] = set()

    for b in rep.get("beacons") or []:
        if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3:
            pt = (int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2]))
            seen_b.add(pt)
            beacons.append(dict(b))
    for c in rep.get("conduits") or []:
        if isinstance(c, dict) and c.get("pos") and len(c["pos"]) >= 3:
            pt = (int(c["pos"][0]), int(c["pos"][1]), int(c["pos"][2]))
            seen_c.add(pt)
            conduits.append(dict(c))

    # Index stained glass / opaque blocks by column for fallback beacon tint & beam_clear inference
    col_blocks: Dict[Tuple[int, int], List[Tuple[int, str]]] = {}
    for blk in visible_blocks:
        bp = blk.get("pos")
        if not bp or len(bp) < 3:
            continue
        bx, by, bz = int(bp[0]), int(bp[1]), int(bp[2])
        bt = str(blk.get("type") or "").lower()
        col_blocks.setdefault((bx, bz), []).append((by, bt))

    for blk in visible_blocks:
        bp = blk.get("pos")
        if not bp or len(bp) < 3:
            continue
        pt = (int(bp[0]), int(bp[1]), int(bp[2]))
        bt = str(blk.get("type") or "").lower()
        if bt == "beacon" and pt not in seen_b:
            seen_b.add(pt)
            above = sorted((y, t) for y, t in col_blocks.get((pt[0], pt[2]), []) if y > pt[1])
            tint: Optional[str] = None
            beam_clear = True
            for _ay, at in above:
                if at.endswith("_stained_glass") or at.endswith("_stained_glass_pane"):
                    tint = _extract_dye_name(at)
                elif at not in ("air", "glass", "tinted_glass", "bedrock", "water", "beacon", "glass_pane"):
                    beam_clear = False
            beacons.append(
                {
                    "pos": [pt[0], pt[1], pt[2]],
                    "level": 0,
                    "beam_clear": beam_clear,
                    "tint": tint,
                    "range": 0,
                }
            )
        elif bt == "conduit" and pt not in seen_c:
            seen_c.add(pt)
            conduits.append(
                {
                    "pos": [pt[0], pt[1], pt[2]],
                    "water_cube_ok": False,
                    "frame_blocks": 0,
                    "active": False,
                    "range": 0,
                    "attacks_hostiles": False,
                }
            )
    return beacons, conduits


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
    world_report: Optional[Dict[str, Any]] = None,
    id_prefix: str = "",
    group_by_y: bool = False,
    chunk_grid: bool = False,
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
    name = str(title or circuit.get("name") or "RSEngineMC Circuit")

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
    layer_faces: Dict[int, List[str]] = {}
    layer_dirs: Dict[int, List[str]] = {}
    layer_labels: Dict[int, List[str]] = {}
    top_centers: Dict[Tuple[int, int, int], Tuple[float, float]] = {}
    pos_to_blk: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    has_b36 = False

    for it in transformed:
        b = it["b"]
        pos = it["pos"]
        ly_key = int(pos[1])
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
            use_el = f'<use href="#{gid}" x="{_fmt_num(sx)}" y="{_fmt_num(sy)}"/>'
            face_elems.append(use_el)
            if group_by_y:
                layer_faces.setdefault(ly_key, []).append(use_el)
            top_cx = sx
            top_cy = sy + tile_h - bh
        else:
            top_cx, top_cy = _project_point(float(pos[0]), float(pos[1]), float(pos[2]), it["hf"])
            use_el = f'<use href="#{gid}" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy)}"/>'
            face_elems.append(use_el)
            if group_by_y:
                layer_faces.setdefault(ly_key, []).append(use_el)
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
                chev_el = _chevron_svg(ch_x, ch_y, vx, vy, chev_sz, cls=dir_cls)
                dir_elems.append(chev_el)
                if group_by_y:
                    layer_dirs.setdefault(ly_key, []).append(chev_el)

        if show_labels and tile_w >= 8.0:
            lbl_el: Optional[str] = None
            if btype == "dust" and int(b.get("power") or 0) > 0:
                lbl_el = f'<text class="lbl lw" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">{int(b["power"])}</text>'
            elif btype == "repeater":
                delay = int(b.get("delay") or 1)
                lbl_el = f'<text class="lbl ld" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">R{delay}</text>'
            elif btype == "comparator":
                txt = "C-" if b.get("mode") == "subtract" else "C="
                lbl_el = f'<text class="lbl ld" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">{txt}</text>'
            elif is_b36:
                lbl_el = f'<text class="lbl lw" x="{_fmt_num(top_cx)}" y="{_fmt_num(top_cy + 3)}">B36</text>'
            if lbl_el is not None:
                label_elems.append(lbl_el)
                if group_by_y:
                    layer_labels.setdefault(ly_key, []).append(lbl_el)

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

    # Beacon beams & Conduit activation rings (from world_report, light_overlay, or visible blocks)
    beacon_conduit_elems: List[str] = []
    bc_beacons, bc_conduits = _extract_beacons_conduits(world_report, light_overlay, visible_blocks)
    for b_info in bc_beacons:
        bp = b_info.get("pos")
        if not bp or len(bp) < 3:
            continue
        bx0, by0, bz0 = int(bp[0]), int(bp[1]), int(bp[2])
        if layer_min_y is not None and by0 < int(layer_min_y):
            continue
        if layer_max_y is not None and by0 > int(layer_max_y):
            continue
        b_level = int(b_info.get("level") or 0)
        b_range = int(b_info.get("range") or 0)
        beam_clear = bool(b_info.get("beam_clear", True))
        tint_raw = b_info.get("tint")
        tint_dye = _extract_dye_name(tint_raw) if tint_raw else None
        beam_col = _DYE_HEX.get(tint_dye, "#e0f2fe") if tint_dye else "#e0f2fe"
        base_pt = top_centers.get((bx0, by0, bz0)) or _project_point(float(bx0), float(by0), float(bz0), 1.0)
        top_y_world = float(max(max_y + 2, by0 + 3))
        top_pt = _project_point(float(bx0), top_y_world, float(bz0), 1.0)
        if beam_clear:
            if proj == "top":
                r_beam = max(5.0, min(11.0, tile_w * 0.42))
                beacon_conduit_elems.append(
                    f'<circle class="bbeam" cx="{_fmt_num(base_pt[0])}" cy="{_fmt_num(base_pt[1])}" '
                    f'r="{_fmt_num(r_beam)}" fill="{beam_col}" fill-opacity="0.34" stroke="{beam_col}" stroke-width="2"/>'
                )
            else:
                ty_clamped = max(header_h + 6.0, min(base_pt[1] - 18.0, top_pt[1]))
                beacon_conduit_elems.append(
                    f'<line class="bbeam" x1="{_fmt_num(base_pt[0])}" y1="{_fmt_num(base_pt[1])}" '
                    f'x2="{_fmt_num(top_pt[0])}" y2="{_fmt_num(ty_clamped)}" '
                    f'stroke="{beam_col}" stroke-width="7" stroke-opacity="0.26" stroke-linecap="round"/>'
                    f'<line class="bbeam" x1="{_fmt_num(base_pt[0])}" y1="{_fmt_num(base_pt[1])}" '
                    f'x2="{_fmt_num(top_pt[0])}" y2="{_fmt_num(ty_clamped)}" '
                    f'stroke="{beam_col}" stroke-width="2.4" stroke-opacity="0.88" stroke-linecap="round"/>'
                )
        else:
            cx_x, cy_x = base_pt[0], base_pt[1] - (10.0 if proj != "top" else 0.0)
            beacon_conduit_elems.append(
                f'<g class="bblocked" stroke="#ef4444" stroke-dasharray="3 2" stroke-width="1.8" stroke-linecap="round">'
                f'<line x1="{_fmt_num(cx_x - 7)}" y1="{_fmt_num(cy_x - 7)}" x2="{_fmt_num(cx_x + 7)}" y2="{_fmt_num(cy_x + 7)}"/>'
                f'<line x1="{_fmt_num(cx_x + 7)}" y1="{_fmt_num(cy_x - 7)}" x2="{_fmt_num(cx_x - 7)}" y2="{_fmt_num(cy_x + 7)}"/>'
                "</g>"
            )
        if show_labels:
            b_tag = f"B{b_level} r{b_range}" if beam_clear else f"B{b_level} BLK"
            bw_b = max(32.0, len(b_tag) * 5.2 + 8.0)
            by_b = max(header_h + 14.0, base_pt[1] - 18.0)
            fill_b = "#0e7490" if beam_clear else "#991b1b"
            beacon_conduit_elems.append(
                f'<rect x="{_fmt_num(base_pt[0] - bw_b * 0.5)}" y="{_fmt_num(by_b - 8)}" '
                f'width="{_fmt_num(bw_b)}" height="12" rx="3" fill="{fill_b}" stroke="#0b101b" stroke-width="0.8"/>'
                f'<text class="pb" x="{_fmt_num(base_pt[0])}" y="{_fmt_num(by_b + 1)}">{html.escape(b_tag)}</text>'
            )

    for c_info in bc_conduits:
        cp = c_info.get("pos")
        if not cp or len(cp) < 3:
            continue
        cx0, cy0, cz0 = int(cp[0]), int(cp[1]), int(cp[2])
        if layer_min_y is not None and cy0 < int(layer_min_y):
            continue
        if layer_max_y is not None and cy0 > int(layer_max_y):
            continue
        c_frames = int(c_info.get("frame_blocks") or 0)
        c_range = int(c_info.get("range") or 0)
        c_active = bool(c_info.get("active", False))
        c_atk = bool(c_info.get("attacks_hostiles", False))
        cpt = top_centers.get((cx0, cy0, cz0)) or _project_point(float(cx0), float(cy0), float(cz0), 0.7)
        r_ring = max(9.0, min(20.0, tile_w * 0.72))
        ring_col = "#22d3ee" if c_active else "#64748b"
        fill_op = "0.18" if c_active else "0.06"
        beacon_conduit_elems.append(
            f'<circle class="cring" cx="{_fmt_num(cpt[0])}" cy="{_fmt_num(cpt[1])}" '
            f'r="{_fmt_num(r_ring)}" fill="{ring_col}" fill-opacity="{fill_op}" '
            f'stroke="{ring_col}" stroke-dasharray="4 2.5" stroke-width="1.6"/>'
        )
        if show_labels:
            c_tag = f"C{c_frames}/42 r{c_range}" + (" ATK" if c_atk else "")
            cw_b = max(36.0, len(c_tag) * 5.0 + 8.0)
            cy_b = max(header_h + 14.0, cpt[1] - r_ring - 6.0)
            fill_c = "#0f766e" if c_active else "#334155"
            beacon_conduit_elems.append(
                f'<rect x="{_fmt_num(cpt[0] - cw_b * 0.5)}" y="{_fmt_num(cy_b - 8)}" '
                f'width="{_fmt_num(cw_b)}" height="12" rx="3" fill="{fill_c}" stroke="#0b101b" stroke-width="0.8"/>'
                f'<text class="pb" x="{_fmt_num(cpt[0])}" y="{_fmt_num(cy_b + 1)}">{html.escape(c_tag)}</text>'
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
    if bc_beacons:
        legend_swatches.append(("#67e8f9", "Beacon"))
    if bc_conduits:
        legend_swatches.append(("#22d3ee", "Conduit"))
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
        ]
    )
    if group_by_y:
        all_ys = sorted(set(layer_faces.keys()) | set(layer_dirs.keys()) | set(layer_labels.keys()))
        for ly_k in all_ys:
            l_parts: List[str] = []
            if layer_faces.get(ly_k):
                l_parts.append('<g class="f">' + "".join(layer_faces[ly_k]) + "</g>")
            if layer_dirs.get(ly_k):
                l_parts.append("<g>" + "".join(layer_dirs[ly_k]) + "</g>")
            if layer_labels.get(ly_k):
                l_parts.append("<g>" + "".join(layer_labels[ly_k]) + "</g>")
            parts.append(f'<g data-layer-y="{ly_k}">' + "".join(l_parts) + "</g>")
    else:
        parts.append('<g class="f">' + "".join(face_elems) + "</g>")
        if dir_elems:
            parts.append("<g>" + "".join(dir_elems) + "</g>")
        if label_elems:
            parts.append("<g>" + "".join(label_elems) + "</g>")
    if overlay_elems:
        parts.append("<g>" + "".join(overlay_elems) + "</g>")
    if chunk_grid:
        raw_we_off = circuit.get("we_offset")
        if isinstance(raw_we_off, (list, tuple)) and len(raw_we_off) >= 3:
            cg_ox, cg_oz = int(raw_we_off[0]), int(raw_we_off[2])
        else:
            cg_ox = cg_oz = 0
        min_cx_g = (min_x + cg_ox) // 16
        max_cx_g = (max_x + cg_ox) // 16
        min_cz_g = (min_z + cg_oz) // 16
        max_cz_g = (max_z + cg_oz) // 16
        x_borders = [
            float(16 * k - cg_ox) - 0.5
            for k in range(min_cx_g, max_cx_g + 2)
            if (min_x - 0.5) <= (float(16 * k - cg_ox) - 0.5) <= (max_x + 0.5)
        ]
        z_borders = [
            float(16 * k - cg_oz) - 0.5
            for k in range(min_cz_g, max_cz_g + 2)
            if (min_z - 0.5) <= (float(16 * k - cg_oz) - 0.5) <= (max_z + 0.5)
        ]
        if not x_borders and not z_borders:
            x_borders = [float(min_x) - 0.5, float(max_x) + 0.5]
            z_borders = [float(min_z) - 0.5, float(max_z) + 0.5]
        cg_elems: List[str] = []
        if proj in ("iso", "top"):
            y_base = float(min_y)
            for lx_b in x_borders:
                p0 = _project_point(lx_b, y_base, float(min_z) - 0.5, 0.0)
                p1 = _project_point(lx_b, y_base, float(max_z) + 0.5, 0.0)
                cg_elems.append(
                    f'<line x1="{_fmt_num(p0[0])}" y1="{_fmt_num(p0[1])}" '
                    f'x2="{_fmt_num(p1[0])}" y2="{_fmt_num(p1[1])}"/>'
                )
            for lz_b in z_borders:
                p0 = _project_point(float(min_x) - 0.5, y_base, lz_b, 0.0)
                p1 = _project_point(float(max_x) + 0.5, y_base, lz_b, 0.0)
                cg_elems.append(
                    f'<line x1="{_fmt_num(p0[0])}" y1="{_fmt_num(p0[1])}" '
                    f'x2="{_fmt_num(p1[0])}" y2="{_fmt_num(p1[1])}"/>'
                )
        elif proj == "front":
            for lx_b in x_borders:
                p0 = _project_point(lx_b, float(min_y) - 0.5, float(min_z), 0.0)
                p1 = _project_point(lx_b, float(max_y) + 0.5, float(min_z), 0.0)
                cg_elems.append(
                    f'<line x1="{_fmt_num(p0[0])}" y1="{_fmt_num(p0[1])}" '
                    f'x2="{_fmt_num(p1[0])}" y2="{_fmt_num(p1[1])}"/>'
                )
        else:  # side
            for lz_b in z_borders:
                p0 = _project_point(float(min_x), float(min_y) - 0.5, lz_b, 0.0)
                p1 = _project_point(float(min_x), float(max_y) + 0.5, lz_b, 0.0)
                cg_elems.append(
                    f'<line x1="{_fmt_num(p0[0])}" y1="{_fmt_num(p0[1])}" '
                    f'x2="{_fmt_num(p1[0])}" y2="{_fmt_num(p1[1])}"/>'
                )
        if cg_elems:
            parts.append(
                '<g class="chunk-grid" stroke="#38bdf8" stroke-opacity="0.58" '
                'stroke-width="1.2" stroke-dasharray="4 3" fill="none">'
                + "".join(cg_elems)
                + "</g>"
            )
    if beacon_conduit_elems:
        parts.append('<g class="beacons-conduits">' + "".join(beacon_conduit_elems) + "</g>")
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
    world_report: Optional[Dict[str, Any]] = None,
    width: int = 960,
    height: int = 640,
    show_labels: bool = True,
    title: Optional[str] = None,
    gt: Optional[int] = None,
    chunk_grid: bool = False,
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
            world_report=world_report,
            id_prefix=f"p{idx}_",
            chunk_grid=chunk_grid,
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
    world_report: Optional[Dict[str, Any]] = None,
    width: int = 1200,
    height: int = 760,
    show_labels: bool = True,
    title: Optional[str] = None,
    gt: Optional[int] = None,
    chunk_grid: bool = False,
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
    if chunk_grid:
        meta_parts.append("CHUNK GRID")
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
            world_report=world_report,
            id_prefix=f"sv{idx}_",
            chunk_grid=chunk_grid,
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
    sv_beacons, sv_conduits = _extract_beacons_conduits(world_report, light_overlay, all_blocks)
    if sv_beacons and lx < total_w - 220:
        act_b = sum(1 for b in sv_beacons if int(b.get("level") or 0) > 0 and bool(b.get("beam_clear", False)))
        b_lbl = f"Beacons: {act_b}/{len(sv_beacons)}"
        bw_p = 18.0 + len(b_lbl) * 5.6
        legend_elems.append(
            f'<rect x="{_fmt_num(lx)}" y="{_fmt_num(ly - 9)}" width="{_fmt_num(bw_p)}" height="12" rx="3" fill="#0e7490" stroke="#22d3ee" stroke-width="0.7"/>'
            f'<text x="{_fmt_num(lx + 6)}" y="{_fmt_num(ly)}" fill="#ecfeff" font-family="ui-monospace,monospace" font-size="9">{html.escape(b_lbl)}</text>'
        )
        lx += bw_p + 10.0
    if sv_conduits and lx < total_w - 220:
        act_c = sum(1 for c in sv_conduits if bool(c.get("active", False)))
        c_lbl = f"Conduits: {act_c}/{len(sv_conduits)}"
        cw_p = 18.0 + len(c_lbl) * 5.6
        legend_elems.append(
            f'<rect x="{_fmt_num(lx)}" y="{_fmt_num(ly - 9)}" width="{_fmt_num(cw_p)}" height="12" rx="3" fill="#0f766e" stroke="#2dd4bf" stroke-width="0.7"/>'
            f'<text x="{_fmt_num(lx + 6)}" y="{_fmt_num(ly)}" fill="#f0fdfa" font-family="ui-monospace,monospace" font-size="9">{html.escape(c_lbl)}</text>'
        )
        lx += cw_p + 10.0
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
    bookmarks: Optional[List[Dict[str, Any]]] = None,
) -> str:
    """Render a crisp dark-theme vector SVG logic-analyzer timing diagram with optional GT bookmarks."""
    w = max(320, int(width))
    rh = max(20, int(row_height))
    channels: Dict[str, Sequence[int]] = waveform_data.get("channels") or {}
    ch_names = list(channels.keys())
    ticks = int(waveform_data.get("ticks") or max((len(v) - 1 for v in channels.values()), default=0))
    gt_range = waveform_data.get("gt_range") or [0, ticks]
    gt_start = int(gt_range[0])
    sample_count = max((len(v) for v in channels.values()), default=max(1, ticks + 1))
    span_ticks = max(1, sample_count - 1)

    raw_bms = bookmarks if bookmarks is not None else waveform_data.get("bookmarks")
    norm_bms: List[Dict[str, Any]] = []
    if isinstance(raw_bms, list):
        for bm in raw_bms:
            if isinstance(bm, dict) and "gt" in bm:
                try:
                    b_gt = int(bm["gt"])
                except (TypeError, ValueError):
                    continue
                if gt_start <= b_gt <= gt_start + sample_count:
                    norm_bms.append(
                        {
                            "gt": b_gt,
                            "label": str(bm.get("label") or f"GT {b_gt}"),
                            "color": str(bm.get("color") or "#f59e0b"),
                        }
                    )
    norm_bms.sort(key=lambda item: item["gt"])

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
    bookmark_h = 18.0 if norm_bms else 0.0
    subtick_h = 16.0 if has_subticks else 0.0
    footer_h = 24.0
    plot_w = max(100.0, w - pad_l - pad_r)
    rows_h = max(1, len(ch_names)) * rh
    total_h = int(math.ceil(header_h + axis_h + bookmark_h + subtick_h + rows_h + footer_h))
    plot_top = header_h + axis_h + bookmark_h + subtick_h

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
        strip_y = header_h + axis_h + bookmark_h + subtick_h * 0.5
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

    # Bookmark vertical dashed reference lines & crisp labels
    bm_elems: List[str] = []
    if norm_bms:
        bm_top = header_h + axis_h
        bm_bot = plot_top + rows_h
        bm_elems.append(
            f'<text class="sublbl" x="10" y="{_fmt_num(bm_top + 12)}">Markers</text>'
        )
        for bm in norm_bms:
            bx = _x_at(bm["gt"] - gt_start)
            bcol = html.escape(bm["color"])
            blbl = f'GT {bm["gt"]}: {bm["label"]}' if f'{bm["gt"]}' not in bm["label"] else bm["label"]
            pill_w = max(36.0, len(blbl) * 5.6 + 10.0)
            pill_x = max(pad_l, min(w - pad_r - pill_w, bx - pill_w * 0.5))
            bm_elems.append(
                f'<line class="bm-line" x1="{_fmt_num(bx)}" y1="{_fmt_num(bm_top + 14)}" x2="{_fmt_num(bx)}" y2="{_fmt_num(bm_bot)}" stroke="{bcol}"/>'
            )
            bm_elems.append(
                f'<rect class="bm-pill" x="{_fmt_num(pill_x)}" y="{_fmt_num(bm_top + 2)}" width="{_fmt_num(pill_w)}" height="13" rx="3" stroke="{bcol}"/>'
            )
            bm_elems.append(
                f'<text class="bm-lbl" x="{_fmt_num(pill_x + 5)}" y="{_fmt_num(bm_top + 11.5)}" fill="{bcol}">{html.escape(blbl)}</text>'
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
        ".bm-line{stroke-width:1.25;stroke-dasharray:4 3;opacity:0.9}"
        ".bm-pill{fill:#131a29;stroke-width:1}"
        ".bm-lbl{font:700 8.5px ui-monospace,monospace}"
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
    if bm_elems:
        parts.append('<g class="waveform-bookmarks">' + "".join(bm_elems) + "</g>")
    parts.append("<g>" + "".join(leg_elems) + "</g>")
    parts.append("</svg>")
    return "\n".join(parts)


def render_waveform_diff_svg(
    expected: Any,
    actual: Any,
    tol_gt: int = 0,
    *,
    width: int = 820,
    row_height: int = 34,
    title: Optional[str] = None,
) -> str:
    """Render a flat-CAD dark-theme SVG comparing expected (dashed cyan) vs actual (solid green) waveforms.

    Shades mismatch columns beyond `tol_gt` in crimson, includes a PASS/FAIL summary strip,
    and uses zero emojis and pure stdlib.
    """
    from .dsl import _coerce_waveform_channels, diff_waveforms

    tol = max(0, int(tol_gt))
    diff_rep = diff_waveforms(expected, actual, tolerance_gt=tol)
    exp_chs, exp_t0 = _coerce_waveform_channels(expected)
    act_chs, act_t0 = _coerce_waveform_channels(actual)
    gt_start = min(exp_t0, act_t0)

    ch_names: List[str] = list(diff_rep.get("channels_compared") or [])
    for ch in list(exp_chs.keys()) + list(act_chs.keys()):
        if ch not in ch_names:
            ch_names.append(ch)

    mismatch_by_ch: Dict[str, Set[int]] = {ch: set() for ch in ch_names}
    for mm in diff_rep.get("mismatches") or []:
        ch_m = str(mm.get("channel") or "")
        gt_m = int(mm.get("gt", 0))
        mismatch_by_ch.setdefault(ch_m, set()).add(gt_m)

    sample_count = max(
        [len(exp_chs.get(ch) or []) for ch in ch_names]
        + [len(act_chs.get(ch) or []) for ch in ch_names]
        + [1]
    )
    analog_set: Set[str] = set()
    for ch in ch_names:
        if any(int(v) > 1 for v in (exp_chs.get(ch) or [])) or any(int(v) > 1 for v in (act_chs.get(ch) or [])):
            analog_set.add(ch)

    w = max(380, int(width))
    rh = max(24, int(row_height))
    longest_lbl = max((len(str(n)) for n in ch_names), default=6)
    pad_l = float(max(122, min(195, longest_lbl * 7 + 52)))
    pad_r = 18.0
    header_h = 34.0
    strip_h = 22.0
    axis_h = 18.0
    footer_h = 24.0
    plot_w = max(120.0, w - pad_l - pad_r)
    rows_h = max(1, len(ch_names)) * rh
    plot_top = header_h + strip_h + axis_h
    total_h = int(math.ceil(plot_top + rows_h + footer_h))

    def _x_at(idx: int) -> float:
        return pad_l + (float(idx) / float(max(1, sample_count))) * plot_w

    is_match = bool(diff_rep.get("match", False))
    mm_cnt = int(diff_rep.get("mismatch_count", 0))
    first_mm = diff_rep.get("first_mismatch")

    grid_elems: List[str] = []
    tick_step = 1 if sample_count <= 21 else (2 if sample_count <= 45 else (5 if sample_count <= 105 else 10))
    for i in range(sample_count):
        x = _x_at(i)
        is_major = (i % tick_step) == 0 or i == sample_count - 1
        cls = "gm" if is_major else "gn"
        grid_elems.append(
            f'<line class="{cls}" x1="{_fmt_num(x)}" y1="{_fmt_num(header_h + strip_h + axis_h)}" '
            f'x2="{_fmt_num(x)}" y2="{_fmt_num(plot_top + rows_h)}"/>'
        )
        if is_major:
            grid_elems.append(
                f'<text class="ax" x="{_fmt_num(x)}" y="{_fmt_num(header_h + strip_h + 13)}">{gt_start + i}</text>'
            )

    def _step_path(vals: Sequence[int], y_hi: float, y_lo: float, is_analog: bool) -> str:
        if not vals:
            return ""
        def _vy(v: int) -> float:
            if is_analog:
                frac = max(0.0, min(1.0, float(v) / 15.0))
                return y_lo - frac * (y_lo - y_hi)
            return y_hi if v > 0 else y_lo
        cmds: List[str] = []
        for idx_v, v in enumerate(vals):
            xc = _x_at(idx_v)
            xn = _x_at(idx_v + 1)
            yc = _vy(int(v))
            if idx_v == 0:
                cmds.append(f"M{_fmt_num(xc)} {_fmt_num(yc)}H{_fmt_num(xn)}")
            else:
                if yc != _vy(int(vals[idx_v - 1])):
                    cmds.append(f"V{_fmt_num(yc)}")
                cmds.append(f"H{_fmt_num(xn)}")
        return "".join(cmds)

    lane_elems: List[str] = []
    for r_idx, ch in enumerate(ch_names):
        y0 = plot_top + r_idx * rh
        y_hi = y0 + 6.0
        y_lo = y0 + rh - 6.0
        e_vals = [int(v) for v in (exp_chs.get(ch) or [])]
        a_vals = [int(v) for v in (act_chs.get(ch) or [])]
        is_analog = ch in analog_set
        ch_mms = mismatch_by_ch.get(ch, set())
        ch_ok = len(ch_mms) == 0

        if r_idx % 2 == 1:
            lane_elems.append(f'<rect class="band" x="0" y="{_fmt_num(y0)}" width="{w}" height="{rh}"/>')
        lane_elems.append(f'<line class="sep" x1="0" y1="{_fmt_num(y0 + rh)}" x2="{w}" y2="{_fmt_num(y0 + rh)}"/>')

        # Shaded crimson mismatch columns
        for i in range(sample_count):
            if (gt_start + i) in ch_mms:
                xc = _x_at(i)
                xn = _x_at(i + 1)
                lane_elems.append(
                    f'<rect class="mm-col" x="{_fmt_num(xc)}" y="{_fmt_num(y0 + 1)}" '
                    f'width="{_fmt_num(max(2.0, xn - xc))}" height="{_fmt_num(rh - 2)}"/>'
                )

        # Channel name + OK/DIFF tag
        st_col = "#10b981" if ch_ok else "#ef4444"
        st_txt = "OK" if ch_ok else f"DIFF({len(ch_mms)})"
        lane_elems.append(
            f'<text class="ch" x="10" y="{_fmt_num(y0 + rh * 0.62)}">{html.escape(str(ch))}</text>'
        )
        lane_elems.append(
            f'<text class="ch-st" x="{_fmt_num(pad_l - 8)}" y="{_fmt_num(y0 + rh * 0.62)}" '
            f'text-anchor="end" fill="{st_col}">{html.escape(st_txt)}</text>'
        )

        # Expected trace (dashed cyan) & Actual trace (solid green)
        d_exp = _step_path(e_vals, y_hi, y_lo, is_analog)
        d_act = _step_path(a_vals, y_hi, y_lo, is_analog)
        if d_exp:
            lane_elems.append(f'<path class="tr-exp" d="{d_exp}"/>')
        if d_act:
            lane_elems.append(f'<path class="tr-act" d="{d_act}"/>')

    if not ch_names:
        lane_elems.append(
            f'<text class="t2" x="{_fmt_num(pad_l)}" y="{_fmt_num(plot_top + 18)}">No channels to compare</text>'
        )

    status_badge_txt = "PASS" if is_match else "FAIL"
    status_col = "#10b981" if is_match else "#ef4444"
    status_bg = "#0d281e" if is_match else "#2d1216"
    if is_match:
        strip_msg = f"PASS // 0 mismatches across {len(ch_names)} channel(s), {sample_count} tick(s) (tol={tol} GT)"
    elif isinstance(first_mm, dict):
        strip_msg = (
            f"FAIL // {mm_cnt} mismatch(es) (tol={tol} GT) | "
            f"First @ GT {first_mm.get('gt')} on {first_mm.get('channel')}: "
            f"expected={first_mm.get('expected')} actual={first_mm.get('actual')}"
        )
    else:
        strip_msg = f"FAIL // {mm_cnt} mismatch(es) across {len(ch_names)} channel(s) (tol={tol} GT)"

    hdr_title = str(title or "Waveform Comparison Diff")
    hdr_meta = f"GT {gt_start}..{gt_start + max(0, sample_count - 1)} | tol={tol} GT | {len(ch_names)} ch"
    ly = total_h - 8.0

    css = (
        ".bg{fill:#0b101b}.hdr{fill:#131a29;stroke:#1e293b}"
        ".t1{fill:#f1f5f9;font:700 12.5px ui-monospace,monospace}"
        ".t2{fill:#94a3b8;font:10px ui-monospace,monospace}"
        ".gm{stroke:#243044;stroke-width:1}.gn{stroke:#161e2e;stroke-width:.7}"
        ".ax{fill:#94a3b8;font:9px ui-monospace,monospace;text-anchor:middle}"
        ".band{fill:#101726}.sep{stroke:#1b2436;stroke-width:.8}"
        ".ch{fill:#e2e8f0;font:700 10.5px ui-monospace,monospace}"
        ".ch-st{font:700 9px ui-monospace,monospace}"
        ".mm-col{fill:#ef4444;fill-opacity:0.26;stroke:#ef4444;stroke-opacity:0.5;stroke-width:0.6}"
        ".tr-exp{fill:none;stroke:#22d3ee;stroke-width:1.8;stroke-dasharray:5 3;stroke-linejoin:miter}"
        ".tr-act{fill:none;stroke:#22c55e;stroke-width:2.0;stroke-linejoin:miter}"
        ".leg{fill:#94a3b8;font:9.5px ui-monospace,monospace}"
        ".badge-txt{fill:#ffffff;font:700 9.5px ui-monospace,monospace;text-anchor:middle}"
        ".strip-txt{font:700 10px ui-monospace,monospace}"
    )

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {total_h}" width="{w}" height="{total_h}">',
        f"<style>{css}</style>",
        f'<rect class="bg" width="{w}" height="{total_h}"/>',
        f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="32"/>',
        f'<text class="t1" x="12" y="21">{html.escape(hdr_title)}</text>',
        f'<rect x="{w - 58}" y="8" width="46" height="17" fill="{status_col}"/>',
        f'<text class="badge-txt" x="{w - 35}" y="20">{status_badge_txt}</text>',
        f'<text class="t2" x="{w - 68}" y="20" text-anchor="end">{html.escape(hdr_meta)}</text>',
        f'<rect x="0.5" y="{_fmt_num(header_h)}" width="{w - 1}" height="{_fmt_num(strip_h)}" fill="{status_bg}" stroke="{status_col}" stroke-width="0.8"/>',
        f'<text class="strip-txt" x="12" y="{_fmt_num(header_h + 15)}" fill="{status_col}">{html.escape(strip_msg)}</text>',
        "<g>" + "".join(grid_elems) + "</g>",
        '<g class="waveform-diff-lanes">' + "".join(lane_elems) + "</g>",
        f'<g class="waveform-diff-legend">'
        f'<line x1="12" y1="{_fmt_num(ly - 3)}" x2="34" y2="{_fmt_num(ly - 3)}" stroke="#22d3ee" stroke-width="2" stroke-dasharray="5 3"/>'
        f'<text class="leg" x="40" y="{_fmt_num(ly)}">Expected (dashed cyan)</text>'
        f'<line x1="192" y1="{_fmt_num(ly - 3)}" x2="214" y2="{_fmt_num(ly - 3)}" stroke="#22c55e" stroke-width="2"/>'
        f'<text class="leg" x="220" y="{_fmt_num(ly)}">Actual (solid green)</text>'
        f'<rect x="356" y="{_fmt_num(ly - 8)}" width="12" height="9" fill="#ef4444" fill-opacity="0.35" stroke="#ef4444" stroke-width="0.8"/>'
        f'<text class="leg" x="374" y="{_fmt_num(ly)}">Mismatch (&gt; {tol} GT)</text>'
        "</g>",
        "</svg>",
    ]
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


# =============================================================================
# WAVE 12 EDA-STYLE 2D WIRING SCHEMATIC DIAGRAM (`render_wiring_schematic_svg`)
# =============================================================================

_SCHEM_ACTIVE_TYPES: Set[str] = {
    "dust",
    "torch",
    "repeater",
    "comparator",
    "observer",
    "piston",
    "sticky_piston",
    "piston_head",
    "moving_piston",
    "b36",
    "lamp",
    "copper_bulb",
    "lever",
    "button",
    "note_block",
    "rail",
    "hopper",
    "dropper",
    "dispenser",
    "container",
    "chest",
    "trapped_chest",
    "barrel",
    "lectern",
    "composter",
    "crafter",
    "sculk_sensor",
    "calibrated_sculk_sensor",
    "end_portal_frame",
    "cauldron",
    "water_cauldron",
    "lava_cauldron",
    "powder_snow_cauldron",
    "crafter",
    "shulker_box",
    "furnace",
    "blast_furnace",
    "smoker",
    "brewing_stand",
    "chiseled_bookshelf",
    "jukebox",
    "decorated_pot",
    "beehive",
    "bee_nest",
    "target",
    "sculk_sensor",
    "calibrated_sculk_sensor",
    "daylight_detector",
    "tripwire",
    "oak_pressure_plate",
    "stone_pressure_plate",
    "light_weighted_pressure_plate",
    "heavy_weighted_pressure_plate",
    "redstone_block",
    "slime",
    "honey",
    "trapdoor",
    "iron_door",
    "oak_door",
    "oak_fence_gate",
    "lightning_rod",
    "beacon",
    "conduit",
    "bell",
    "anvil",
    "chipped_anvil",
    "damaged_anvil",
    "grindstone",
    "tnt",
}

_SCHEM_WIRE_HEX: Tuple[str, ...] = (
    "#475569",  # SS 0 (off)
    "#7f1d1d",
    "#991b1b",
    "#b91c1c",
    "#dc2626",
    "#ef4444",
    "#f87171",
    "#f97316",
    "#fb923c",
    "#f59e0b",
    "#eab308",
    "#facc15",
    "#fde047",
    "#bef264",
    "#4ade80",
    "#ff3b30",  # SS 15 (full power)
)

_SCHEM_FACING_ANGLE: Dict[str, float] = {
    "east": 0.0,
    "south": 90.0,
    "west": 180.0,
    "north": 270.0,
    "up": 270.0,
    "down": 90.0,
}


def _is_schem_active_block(blk: Dict[str, Any]) -> bool:
    t = str(blk.get("type") or "").lower()
    if t in _SCHEM_ACTIVE_TYPES:
        return True
    if t.endswith(("_button", "_pressure_plate", "_trapdoor", "_door", "_fence_gate", "_shulker_box", "_rail", "_lightning_rod", "_copper_bulb", "_shelf", "_copper_chest")):
        return True
    return False


def _schem_wire_color(ss: int) -> str:
    return _SCHEM_WIRE_HEX[max(0, min(15, int(ss)))]


def _schem_container_abbr(blk: Dict[str, Any]) -> str:
    t = str(blk.get("type") or "").lower()
    ck = str(blk.get("kind") or "").lower() if t == "container" else t
    return {
        "hopper": "HOP",
        "dropper": "DRP",
        "dispenser": "DSP",
        "chest": "CH",
        "trapped_chest": "TCH",
        "copper_chest": "CCH",
        "barrel": "BAR",
        "lectern": "LEC",
        "composter": "CMP",
        "cauldron": "CLD",
        "crafter": "CRF",
        "furnace": "FRN",
        "blast_furnace": "BFR",
        "smoker": "SMK",
        "shulker_box": "SHK",
        "brewing_stand": "BRW",
        "chiseled_bookshelf": "BKS",
        "jukebox": "JUK",
        "decorated_pot": "POT",
        "beehive": "HIV",
        "bee_nest": "HIV",
        "shelf": "SHF",
        "anvil": "ANV",
        "chipped_anvil": "ANV",
        "damaged_anvil": "ANV",
        "grindstone": "GRN",
        "bell": "BEL",
    }.get(ck, ck[:3].upper() or "CNT")


def render_wiring_schematic_svg(
    circuit: Any,
    *,
    width: int = 960,
    height: int = 560,
    title: Optional[str] = None,
    show_coords: bool = True,
    timing: Optional[Any] = None,
) -> str:
    """Render a pure-Python EDA-style 2D redstone wiring schematic diagram as crisp vector SVG.

    Projects active redstone components & ports (dimming conductive solid bridges and omitting
    non-conducting structural clutter), draws standard EDA vector symbols (inputs, outputs,
    repeater diodes + delay ticks, comparator op-amps `=`/`-`, torch inverter bubbles, pistons,
    observers, lamps, containers), routes signal-colored Manhattan wires (`SS 0..15`), annotates
    `(x,y,z)` coordinates, optionally overlays Static Timing Analysis (`timing=True` or
    `analyze_timing_paths(...)` dict highlighting critical-path edges in amber `#f59e0b` with
    cumulative `+N GT` labels and skew badges), and renders a clean symbol legend.
    """
    from .dsl import analyze_redstone_nets, analyze_timing_paths

    c_dict = circuit.to_dict() if hasattr(circuit, "to_dict") and callable(circuit.to_dict) else dict(circuit or {})
    timing_rep: Optional[Dict[str, Any]] = None
    if timing is True:
        timing_rep = analyze_timing_paths(c_dict)
    elif isinstance(timing, dict):
        timing_rep = timing

    # Build position -> net_id map for interactive net highlighting & critical-path edge shading
    pos_to_net_id: Dict[Tuple[int, int, int], str] = {}
    net_rep_ws = analyze_redstone_nets(c_dict)
    for n_ws in net_rep_ws.get("nets") or []:
        nid_ws = str(n_ws.get("net_id") or "")
        if not nid_ws:
            continue
        for dp_ws in n_ws.get("dust_positions") or []:
            pos_to_net_id[(int(dp_ws[0]), int(dp_ws[1]), int(dp_ws[2]))] = nid_ws
        for d_ws in n_ws.get("drivers") or []:
            pt_d = (int(d_ws["pos"][0]), int(d_ws["pos"][1]), int(d_ws["pos"][2]))
            pos_to_net_id.setdefault(pt_d, nid_ws)
        for s_ws in n_ws.get("sinks") or []:
            pt_s = (int(s_ws["pos"][0]), int(s_ws["pos"][1]), int(s_ws["pos"][2]))
            pos_to_net_id.setdefault(pt_s, nid_ws)

    crit_node_arrival: Dict[Tuple[int, int, int], int] = {}
    crit_net_ids: Set[str] = set()
    crit_direct_pairs: Set[Tuple[Tuple[int, int, int], Tuple[int, int, int]]] = set()
    skew_by_pos: Dict[Tuple[int, int, int], int] = {}
    if timing_rep is not None:
        for cn in timing_rep.get("critical_path_nodes") or []:
            cp = cn.get("pos")
            if cp and len(cp) >= 3:
                crit_node_arrival[(int(cp[0]), int(cp[1]), int(cp[2]))] = int(cn.get("arrival_gt", 0))
        for ce in timing_rep.get("critical_path_edges") or []:
            if ce.get("net_id"):
                crit_net_ids.add(str(ce["net_id"]))
            u_p = ce.get("from")
            v_p = ce.get("to")
            if u_p and v_p and len(u_p) >= 3 and len(v_p) >= 3:
                pu = (int(u_p[0]), int(u_p[1]), int(u_p[2]))
                pv = (int(v_p[0]), int(v_p[1]), int(v_p[2]))
                crit_direct_pairs.add((pu, pv) if pu < pv else (pv, pu))
        for sw_w in timing_rep.get("reconvergent_skew_warnings") or []:
            cp = sw_w.get("converge_pos")
            if cp and len(cp) >= 3:
                pt_sw = (int(cp[0]), int(cp[1]), int(cp[2]))
                sk_v = int(sw_w.get("skew_gt", 0))
                if sk_v > skew_by_pos.get(pt_sw, 0):
                    skew_by_pos[pt_sw] = sk_v
    w = max(360, int(width))
    h = max(240, int(height))
    name = str(title or c_dict.get("name") or "Redstone Wiring Schematic")
    version = str(c_dict.get("version") or "java_1_21_4")

    all_blocks: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for b in c_dict.get("blocks") or []:
        if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3:
            pt = (int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2]))
            all_blocks[pt] = b

    in_by_pos: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    out_by_pos: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for p in c_dict.get("inputs") or []:
        if isinstance(p, dict) and p.get("pos") and len(p["pos"]) >= 3:
            in_by_pos[(int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))] = p
    for p in c_dict.get("outputs") or []:
        if isinstance(p, dict) and p.get("pos") and len(p["pos"]) >= 3:
            out_by_pos[(int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))] = p

    port_positions = set(in_by_pos.keys()) | set(out_by_pos.keys())

    # Identify active redstone components + conductive solid bridges touching active components
    active_nodes: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for pos, blk in all_blocks.items():
        if _is_schem_active_block(blk) or pos in port_positions:
            active_nodes[pos] = blk

    adj6 = ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))
    bridge_nodes: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    if active_nodes:
        for pos, blk in all_blocks.items():
            if pos in active_nodes:
                continue
            bt = str(blk.get("type") or "").lower()
            if bt in ("air", "glass", "tinted_glass", "water", "lava", "top_slab", "slab"):
                continue
            # Keep solid block if it touches >= 2 active components OR holds a torch/dust/diode directly above
            touch_cnt = 0
            above_blk = active_nodes.get((pos[0], pos[1] + 1, pos[2]))
            has_top_comp = above_blk is not None and str(above_blk.get("type") or "") in ("torch", "lever", "button", "lamp", "copper_bulb", "dust", "repeater", "comparator")
            for dx, dy, dz in adj6:
                if (pos[0] + dx, pos[1] + dy, pos[2] + dz) in active_nodes:
                    touch_cnt += 1
            if touch_cnt >= 2 or (touch_cnt >= 1 and has_top_comp):
                bridge_nodes[pos] = blk
    else:
        # Fallback if build has no redstone components at all
        active_nodes = dict(all_blocks)

    drawn_nodes: Dict[Tuple[int, int, int], Tuple[Dict[str, Any], bool]] = {}
    for pos, blk in bridge_nodes.items():
        drawn_nodes[pos] = (blk, True)  # is_bridge=True
    for pos, blk in active_nodes.items():
        drawn_nodes[pos] = (blk, False)

    # Group by (X, Z) column to compute multi-Y stagger offsets cleanly
    col_ys: Dict[Tuple[int, int], List[int]] = {}
    for px, py, pz in drawn_nodes:
        col_ys.setdefault((px, pz), []).append(py)
    for ys_list in col_ys.values():
        ys_list.sort()

    header_h = 44.0
    footer_h = 34.0
    pad_x = 64.0
    pad_y = 40.0
    avail_w = max(120.0, w - 2.0 * pad_x)
    avail_h = max(100.0, h - header_h - footer_h - 2.0 * pad_y)

    if drawn_nodes:
        xs = [p[0] for p in drawn_nodes]
        zs = [p[2] for p in drawn_nodes]
        min_x, max_x = min(xs), max(xs)
        min_z, max_z = min(zs), max(zs)
    else:
        min_x = max_x = min_z = max_z = 0

    span_x = max(1, max_x - min_x + 1)
    span_z = max(1, max_z - min_z + 1)
    cell = max(24.0, min(68.0, avail_w / max(1.0, float(span_x)), avail_h / max(1.0, float(span_z))))
    origin_x = (w * 0.5) - ((max_x - min_x) * 0.5) * cell
    origin_z = header_h + pad_y + (avail_h * 0.5) - ((max_z - min_z) * 0.5) * cell

    node_xy: Dict[Tuple[int, int, int], Tuple[float, float]] = {}
    node_sig: Dict[Tuple[int, int, int], int] = {}
    for pos, (blk, is_bridge) in drawn_nodes.items():
        px, py, pz = pos
        ys_col = col_ys[(px, pz)]
        rank = ys_col.index(py)
        mid = (len(ys_col) - 1) * 0.5
        stagger = (rank - mid) * min(12.0, cell * 0.22)
        sx = origin_x + (px - min_x) * cell + stagger
        sy = origin_z + (pz - min_z) * cell - stagger
        node_xy[pos] = (sx, sy)
        ss = _block_heatmap_signal(blk)
        node_sig[pos] = int(ss) if ss is not None else 0

    # Background schematic grid lines
    grid_elems: List[str] = []
    gx0 = origin_x - cell * 0.5
    gz0 = origin_z - cell * 0.5
    for ix in range(span_x + 1):
        gx = gx0 + ix * cell
        grid_elems.append(
            f'<line x1="{_fmt_num(gx)}" y1="{_fmt_num(gz0)}" x2="{_fmt_num(gx)}" y2="{_fmt_num(gz0 + span_z * cell)}"/>'
        )
    for iz in range(span_z + 1):
        gz = gz0 + iz * cell
        grid_elems.append(
            f'<line x1="{_fmt_num(gx0)}" y1="{_fmt_num(gz)}" x2="{_fmt_num(gx0 + span_x * cell)}" y2="{_fmt_num(gz)}"/>'
        )

    # Route Manhattan wires between adjacent nodes (horizontal +-1 with |dy|<=1, or vertical |dy|==1)
    wire_elems: List[str] = []
    junction_pts: Set[Tuple[float, float, str]] = set()
    seen_edges: Set[Tuple[Tuple[int, int, int], Tuple[int, int, int]]] = set()
    sorted_positions = sorted(drawn_nodes.keys(), key=lambda p: (p[1], p[2], p[0]))

    for pos in sorted_positions:
        blk_a, br_a = drawn_nodes[pos]
        ax, ay = node_xy[pos]
        sig_a = node_sig[pos]
        px, py, pz = pos
        neighbors: List[Tuple[int, int, int]] = [
            (px + 1, py, pz),
            (px - 1, py, pz),
            (px, py, pz + 1),
            (px, py, pz - 1),
            (px, py + 1, pz),
            (px, py - 1, pz),
            (px + 1, py + 1, pz),
            (px - 1, py + 1, pz),
            (px, py + 1, pz + 1),
            (px, py + 1, pz - 1),
        ]
        for nb in neighbors:
            if nb not in drawn_nodes:
                continue
            edge = (pos, nb) if pos < nb else (nb, pos)
            if edge in seen_edges:
                continue
            blk_b, br_b = drawn_nodes[nb]
            # Do not connect two bridges directly to each other
            if br_a and br_b:
                continue
            # Diagonal step-up only applies to dust / rails climbing blocks
            if nb[1] != py and (nb[0] != px or nb[2] != pz):
                ta = str(blk_a.get("type") or "").lower()
                tb = str(blk_b.get("type") or "").lower()
                if not (ta in ("dust", "rail") and tb in ("dust", "rail")):
                    continue
            seen_edges.add(edge)
            bx, by = node_xy[nb]
            edge_ss = max(sig_a, node_sig[nb])
            net_a = pos_to_net_id.get(pos)
            net_b = pos_to_net_id.get(nb)
            edge_net = net_a if (net_a and net_a == net_b) else (net_a or net_b or "")
            is_crit_edge = (
                timing_rep is not None
                and (
                    edge in crit_direct_pairs
                    or (edge_net != "" and edge_net in crit_net_ids)
                    or (pos in crit_node_arrival and nb in crit_node_arrival)
                )
            )
            wcol = "#f59e0b" if is_crit_edge else _schem_wire_color(edge_ss)
            sw = "3.2" if is_crit_edge else ("2.6" if edge_ss > 0 else "1.5")
            dash = ' stroke-dasharray="3 2"' if ((br_a or br_b or nb[1] != py) and not is_crit_edge) else ""
            net_attr = f' data-net-id="{html.escape(edge_net)}"' if edge_net else ""
            cls_attr = ' class="crit-edge wire-seg"' if is_crit_edge else ' class="wire-seg"'
            if abs(ax - bx) < 0.5 or abs(ay - by) < 0.5:
                wire_elems.append(
                    f'<line{cls_attr}{net_attr} x1="{_fmt_num(ax)}" y1="{_fmt_num(ay)}" x2="{_fmt_num(bx)}" y2="{_fmt_num(by)}" '
                    f'stroke="{wcol}" stroke-width="{sw}"{dash} stroke-linecap="round"/>'
                )
            else:
                mx = bx
                my = ay
                wire_elems.append(
                    f'<path{cls_attr}{net_attr} d="M{_fmt_num(ax)} {_fmt_num(ay)} L{_fmt_num(mx)} {_fmt_num(my)} L{_fmt_num(bx)} {_fmt_num(by)}" '
                    f'fill="none" stroke="{wcol}" stroke-width="{sw}"{dash} stroke-linecap="round" stroke-linejoin="round"/>'
                )
            if not br_a and str(blk_a.get("type") or "") == "dust":
                junction_pts.add((ax, ay, wcol))
            if not br_b and str(blk_b.get("type") or "") == "dust":
                junction_pts.add((bx, by, wcol))

    # Draw dimmed conductive bridges first, then crisp EDA component symbols
    bridge_elems: List[str] = []
    symbol_elems: List[str] = []
    coord_elems: List[str] = []
    port_elems: List[str] = []
    sym_r = max(8.5, min(16.0, cell * 0.30))

    for pos in sorted_positions:
        blk, is_bridge = drawn_nodes[pos]
        sx, sy = node_xy[pos]
        btype = str(blk.get("type") or "").lower()
        ss = node_sig[pos]
        scol = _schem_wire_color(ss)
        active = ss > 0

        if is_bridge:
            bsz = sym_r * 1.15
            bridge_elems.append(
                f'<rect x="{_fmt_num(sx - bsz * 0.5)}" y="{_fmt_num(sy - bsz * 0.5)}" '
                f'width="{_fmt_num(bsz)}" height="{_fmt_num(bsz)}" rx="2" '
                f'fill="#1e293b" fill-opacity="0.55" stroke="#475569" stroke-width="0.9" stroke-dasharray="2 2"/>'
            )
            continue

        need_coord = False
        if btype == "dust":
            r_dot = 4.2 if active else 3.2
            symbol_elems.append(
                f'<circle cx="{_fmt_num(sx)}" cy="{_fmt_num(sy)}" r="{_fmt_num(r_dot)}" '
                f'fill="{scol}" stroke="#0b101b" stroke-width="1"/>'
            )
            if active:
                symbol_elems.append(
                    f'<text class="val" x="{_fmt_num(sx)}" y="{_fmt_num(sy - 6.5)}">{ss}</text>'
                )
        elif btype == "torch":
            lit = bool(blk.get("lit", True))
            fill_t = "#ef4444" if lit else "#334155"
            ring_t = "#fca5a5" if lit else "#64748b"
            symbol_elems.append(
                f'<g class="sym-torch">'
                f'<circle cx="{_fmt_num(sx)}" cy="{_fmt_num(sy)}" r="{_fmt_num(sym_r * 0.62)}" '
                f'fill="#0f172a" stroke="{ring_t}" stroke-width="2"/>'
                f'<circle cx="{_fmt_num(sx)}" cy="{_fmt_num(sy)}" r="{_fmt_num(sym_r * 0.32)}" fill="{fill_t}"/>'
                f'<circle cx="{_fmt_num(sx + sym_r * 0.72)}" cy="{_fmt_num(sy)}" r="2.6" fill="#0f172a" stroke="{ring_t}" stroke-width="1.3"/>'
                "</g>"
            )
            need_coord = True
        elif btype == "repeater":
            ang = _SCHEM_FACING_ANGLE.get(str(blk.get("facing") or "east").lower(), 0.0)
            delay = int(blk.get("delay") or 1)
            locked = bool(blk.get("locked", False))
            fill_r = "#fb923c" if active else "#1e293b"
            stroke_r = "#fed7aa" if active else "#94a3b8"
            r_tri = sym_r * 0.85
            lock_svg = (
                f'<line x1="-{_fmt_num(r_tri * 0.4)}" y1="-{_fmt_num(r_tri * 0.75)}" x2="-{_fmt_num(r_tri * 0.4)}" y2="{_fmt_num(r_tri * 0.75)}" stroke="#38bdf8" stroke-width="2.4"/>'
                if locked
                else ""
            )
            symbol_elems.append(
                f'<g class="sym-repeater" transform="translate({_fmt_num(sx)},{_fmt_num(sy)}) rotate({_fmt_num(ang)})">'
                f'<polygon points="-{_fmt_num(r_tri)},-{_fmt_num(r_tri * 0.72)} {_fmt_num(r_tri * 0.85)},0 -{_fmt_num(r_tri)},{_fmt_num(r_tri * 0.72)}" '
                f'fill="{fill_r}" stroke="{stroke_r}" stroke-width="1.6" stroke-linejoin="round"/>'
                f'<line x1="{_fmt_num(r_tri * 0.88)}" y1="-{_fmt_num(r_tri * 0.72)}" x2="{_fmt_num(r_tri * 0.88)}" y2="{_fmt_num(r_tri * 0.72)}" stroke="{stroke_r}" stroke-width="2"/>'
                f"{lock_svg}</g>"
                f'<text class="slbl" x="{_fmt_num(sx)}" y="{_fmt_num(sy - sym_r - 2)}">R{delay}</text>'
            )
            need_coord = True
        elif btype == "comparator":
            ang = _SCHEM_FACING_ANGLE.get(str(blk.get("facing") or "east").lower(), 0.0)
            is_sub = str(blk.get("mode") or "compare").lower() == "subtract"
            fill_c = "#0284c7" if active else "#1e293b"
            stroke_c = "#7dd3fc" if active else "#94a3b8"
            r_tri = sym_r * 0.90
            sym_ch = "-" if is_sub else "="
            symbol_elems.append(
                f'<g class="sym-comparator" transform="translate({_fmt_num(sx)},{_fmt_num(sy)}) rotate({_fmt_num(ang)})">'
                f'<polygon points="-{_fmt_num(r_tri)},-{_fmt_num(r_tri * 0.8)} {_fmt_num(r_tri)},0 -{_fmt_num(r_tri)},{_fmt_num(r_tri * 0.8)}" '
                f'fill="{fill_c}" stroke="{stroke_c}" stroke-width="1.6" stroke-linejoin="round"/>'
                "</g>"
                f'<text class="ic" x="{_fmt_num(sx)}" y="{_fmt_num(sy + 3.2)}">{sym_ch}</text>'
                f'<text class="slbl" x="{_fmt_num(sx)}" y="{_fmt_num(sy - sym_r - 2)}">C{sym_ch}{ss if active else ""}</text>'
            )
            need_coord = True
        elif btype in ("piston", "sticky_piston", "piston_head"):
            ang = _SCHEM_FACING_ANGLE.get(str(blk.get("facing") or "east").lower(), 0.0)
            is_sticky = btype == "sticky_piston" or bool(blk.get("sticky"))
            head_c = "#4ade80" if is_sticky else "#e2e8f0"
            body_c = "#b45309" if active else "#475569"
            r_p = sym_r * 0.82
            symbol_elems.append(
                f'<g class="sym-piston" transform="translate({_fmt_num(sx)},{_fmt_num(sy)}) rotate({_fmt_num(ang)})">'
                f'<rect x="-{_fmt_num(r_p)}" y="-{_fmt_num(r_p * 0.72)}" width="{_fmt_num(r_p * 1.25)}" height="{_fmt_num(r_p * 1.44)}" rx="2" '
                f'fill="{body_c}" stroke="#cbd5e1" stroke-width="1.3"/>'
                f'<line x1="{_fmt_num(r_p * 0.25)}" y1="0" x2="{_fmt_num(r_p * 0.95)}" y2="0" stroke="{head_c}" stroke-width="2.4"/>'
                f'<line x1="{_fmt_num(r_p * 0.95)}" y1="-{_fmt_num(r_p * 0.78)}" x2="{_fmt_num(r_p * 0.95)}" y2="{_fmt_num(r_p * 0.78)}" stroke="{head_c}" stroke-width="3"/>'
                "</g>"
            )
            need_coord = True
        elif btype == "observer":
            ang = _SCHEM_FACING_ANGLE.get(str(blk.get("facing") or "west").lower(), 180.0)
            r_o = sym_r * 0.78
            symbol_elems.append(
                f'<g class="sym-observer" transform="translate({_fmt_num(sx)},{_fmt_num(sy)}) rotate({_fmt_num(ang)})">'
                f'<rect x="-{_fmt_num(r_o)}" y="-{_fmt_num(r_o)}" width="{_fmt_num(r_o * 2)}" height="{_fmt_num(r_o * 2)}" rx="2.5" '
                f'fill="#334155" stroke="{"#f43f5e" if active else "#94a3b8"}" stroke-width="1.6"/>'
                f'<polygon points="-{_fmt_num(r_o * 0.45)},-{_fmt_num(r_o * 0.45)} {_fmt_num(r_o * 0.55)},0 -{_fmt_num(r_o * 0.45)},{_fmt_num(r_o * 0.45)}" fill="#e2e8f0"/>'
                f'<circle cx="-{_fmt_num(r_o * 0.72)}" cy="0" r="2.2" fill="{"#ff3b30" if active else "#991b1b"}"/>'
                "</g>"
            )
            need_coord = True
        elif btype == "lamp":
            lit = bool(blk.get("lit"))
            fill_l = "#fde047" if lit else "#3f2e1d"
            stroke_l = "#fef08a" if lit else "#a16207"
            r_l = sym_r * 0.78
            d = r_l * 0.62
            symbol_elems.append(
                f'<g class="sym-lamp">'
                f'<circle cx="{_fmt_num(sx)}" cy="{_fmt_num(sy)}" r="{_fmt_num(r_l)}" fill="{fill_l}" stroke="{stroke_l}" stroke-width="1.8"/>'
                f'<line x1="{_fmt_num(sx - d)}" y1="{_fmt_num(sy - d)}" x2="{_fmt_num(sx + d)}" y2="{_fmt_num(sy + d)}" stroke="#0f172a" stroke-width="1.2"/>'
                f'<line x1="{_fmt_num(sx + d)}" y1="{_fmt_num(sy - d)}" x2="{_fmt_num(sx - d)}" y2="{_fmt_num(sy + d)}" stroke="#0f172a" stroke-width="1.2"/>'
                "</g>"
            )
            need_coord = True
        elif btype == "copper_bulb" or btype.endswith("_copper_bulb"):
            lit = bool(blk.get("lit"))
            pw_cb = bool(blk.get("powered"))
            r_cb = sym_r * 0.84
            k_oct = r_cb * 0.45
            oct_pts = (
                f"{_fmt_num(sx - k_oct)},{_fmt_num(sy - r_cb)} {_fmt_num(sx + k_oct)},{_fmt_num(sy - r_cb)} "
                f"{_fmt_num(sx + r_cb)},{_fmt_num(sy - k_oct)} {_fmt_num(sx + r_cb)},{_fmt_num(sy + k_oct)} "
                f"{_fmt_num(sx + k_oct)},{_fmt_num(sy + r_cb)} {_fmt_num(sx - k_oct)},{_fmt_num(sy + r_cb)} "
                f"{_fmt_num(sx - r_cb)},{_fmt_num(sy + k_oct)} {_fmt_num(sx - r_cb)},{_fmt_num(sy - k_oct)}"
            )
            fill_cb = "#f59e0b" if lit else "#7c2d12"
            stroke_cb = "#fde68a" if lit else "#ea580c"
            core_cb = "#fef9c3" if lit else "#431407"
            dot_pw = (
                f'<circle cx="{_fmt_num(sx + r_cb * 0.55)}" cy="{_fmt_num(sy - r_cb * 0.55)}" r="2.3" fill="#ff3b30"/>'
                if pw_cb
                else ""
            )
            symbol_elems.append(
                f'<g class="sym-copper-bulb">'
                f'<polygon points="{oct_pts}" fill="{fill_cb}" stroke="{stroke_cb}" stroke-width="1.6"/>'
                f'<polygon points="{_fmt_num(sx)},{_fmt_num(sy - r_cb * 0.52)} {_fmt_num(sx + r_cb * 0.52)},{_fmt_num(sy)} '
                f'{_fmt_num(sx)},{_fmt_num(sy + r_cb * 0.52)} {_fmt_num(sx - r_cb * 0.52)},{_fmt_num(sy)}" fill="{core_cb}"/>'
                f"{dot_pw}"
                f'<text class="slbl" x="{_fmt_num(sx)}" y="{_fmt_num(sy - sym_r - 2)}">TFF</text>'
                "</g>"
            )
            need_coord = True
        elif btype in ("sculk_sensor", "calibrated_sculk_sensor"):
            r_sc = sym_r * 0.80
            wave_c = "#2dd4bf" if active else "#5eead4"
            body_c = "#0f766e" if active else "#134e4a"
            cal_cryst = (
                f'<polygon points="{_fmt_num(sx)},{_fmt_num(sy - r_sc * 1.15)} '
                f'{_fmt_num(sx + r_sc * 0.35)},{_fmt_num(sy - r_sc * 0.55)} '
                f'{_fmt_num(sx - r_sc * 0.35)},{_fmt_num(sy - r_sc * 0.55)}" fill="#c084fc" stroke="#f3e8ff" stroke-width="0.9"/>'
                if btype == "calibrated_sculk_sensor"
                else ""
            )
            symbol_elems.append(
                f'<g class="sym-sculk-sensor">'
                f'<rect x="{_fmt_num(sx - r_sc)}" y="{_fmt_num(sy - r_sc * 0.45)}" width="{_fmt_num(r_sc * 2)}" height="{_fmt_num(r_sc * 0.9)}" rx="2.5" '
                f'fill="{body_c}" stroke="{wave_c}" stroke-width="1.4"/>'
                f'<path d="M{_fmt_num(sx - r_sc * 0.55)} {_fmt_num(sy - r_sc * 0.6)} Q{_fmt_num(sx)} {_fmt_num(sy - r_sc * 1.05)} {_fmt_num(sx + r_sc * 0.55)} {_fmt_num(sy - r_sc * 0.6)}" '
                f'fill="none" stroke="{wave_c}" stroke-width="1.4" stroke-linecap="round"/>'
                f'<path d="M{_fmt_num(sx - r_sc * 0.85)} {_fmt_num(sy - r_sc * 0.82)} Q{_fmt_num(sx)} {_fmt_num(sy - r_sc * 1.4)} {_fmt_num(sx + r_sc * 0.85)} {_fmt_num(sy - r_sc * 0.82)}" '
                f'fill="none" stroke="{wave_c}" stroke-width="1.1" stroke-opacity="0.7" stroke-linecap="round"/>'
                f"{cal_cryst}"
                f'<circle cx="{_fmt_num(sx)}" cy="{_fmt_num(sy)}" r="2.6" fill="{wave_c}"/>'
                "</g>"
            )
            need_coord = True
        elif btype == "crafter" or (btype == "container" and str(blk.get("kind") or "").lower() == "crafter"):
            r_cr = sym_r * 0.86
            step_g = (r_cr * 1.6) / 3.0
            x0_g = sx - r_cr * 0.8
            y0_g = sy - r_cr * 0.8
            grid_cells: List[str] = []
            locked_raw = blk.get("locked_slots") or []
            locked_set = set(locked_raw) if isinstance(locked_raw, (list, tuple, set)) else set()
            for gi in range(3):
                for gj in range(3):
                    slot_i = gi * 3 + gj
                    cfill = "#475569" if slot_i in locked_set else "#0f172a"
                    grid_cells.append(
                        f'<rect x="{_fmt_num(x0_g + gj * step_g + 0.6)}" y="{_fmt_num(y0_g + gi * step_g + 0.6)}" '
                        f'width="{_fmt_num(step_g - 1.2)}" height="{_fmt_num(step_g - 1.2)}" fill="{cfill}" stroke="#94a3b8" stroke-width="0.6"/>'
                    )
            trig_cr = str((blk.get("props") or {}).get("triggered", "")).lower() == "true" or active
            symbol_elems.append(
                f'<g class="sym-crafter">'
                f'<rect x="{_fmt_num(sx - r_cr)}" y="{_fmt_num(sy - r_cr)}" width="{_fmt_num(r_cr * 2)}" height="{_fmt_num(r_cr * 2)}" rx="2.5" '
                f'fill="#334155" stroke="{"#f43f5e" if trig_cr else "#cbd5e1"}" stroke-width="1.5"/>'
                f'{"".join(grid_cells)}'
                f'<text class="slbl" x="{_fmt_num(sx)}" y="{_fmt_num(sy - sym_r - 2)}">CRF</text>'
                "</g>"
            )
            need_coord = True
        elif btype == "lectern" or (btype == "container" and str(blk.get("kind") or "").lower() == "lectern"):
            r_lc = sym_r * 0.84
            sig_lc = int(blk.get("signal", ss) or 0)
            has_bk = sig_lc > 0 or blk.get("page") is not None or str((blk.get("props") or {}).get("has_book", "")).lower() == "true"
            page_c = "#fde68a" if has_bk else "#64748b"
            symbol_elems.append(
                f'<g class="sym-lectern">'
                f'<rect x="{_fmt_num(sx - r_lc * 0.9)}" y="{_fmt_num(sy - r_lc * 0.65)}" width="{_fmt_num(r_lc * 1.8)}" height="{_fmt_num(r_lc * 1.35)}" rx="2" '
                f'fill="#78350f" stroke="#d97706" stroke-width="1.4"/>'
                f'<polygon points="{_fmt_num(sx - r_lc * 0.72)},{_fmt_num(sy - r_lc * 0.42)} {_fmt_num(sx)},{_fmt_num(sy - r_lc * 0.22)} '
                f'{_fmt_num(sx)},{_fmt_num(sy + r_lc * 0.46)} {_fmt_num(sx - r_lc * 0.72)},{_fmt_num(sy + r_lc * 0.26)}" fill="{page_c}" stroke="#451a03" stroke-width="0.8"/>'
                f'<polygon points="{_fmt_num(sx + r_lc * 0.72)},{_fmt_num(sy - r_lc * 0.42)} {_fmt_num(sx)},{_fmt_num(sy - r_lc * 0.22)} '
                f'{_fmt_num(sx)},{_fmt_num(sy + r_lc * 0.46)} {_fmt_num(sx + r_lc * 0.72)},{_fmt_num(sy + r_lc * 0.26)}" fill="{page_c}" stroke="#451a03" stroke-width="0.8"/>'
                f'<text class="slbl" x="{_fmt_num(sx)}" y="{_fmt_num(sy - sym_r - 2)}">LEC{sig_lc if sig_lc > 0 else ""}</text>'
                "</g>"
            )
            need_coord = True
        elif btype == "end_portal_frame":
            r_ep = sym_r * 0.84
            has_eye = str((blk.get("props") or {}).get("eye", "")).lower() == "true" or bool(blk.get("eye"))
            eye_el = (
                f'<circle cx="{_fmt_num(sx)}" cy="{_fmt_num(sy)}" r="{_fmt_num(r_ep * 0.42)}" fill="#10b981" stroke="#a7f3d0" stroke-width="1.2"/>'
                f'<ellipse cx="{_fmt_num(sx)}" cy="{_fmt_num(sy)}" rx="{_fmt_num(r_ep * 0.14)}" ry="{_fmt_num(r_ep * 0.30)}" fill="#022c22"/>'
                if has_eye
                else f'<circle cx="{_fmt_num(sx)}" cy="{_fmt_num(sy)}" r="{_fmt_num(r_ep * 0.38)}" fill="#0f172a" stroke="#14b8a6" stroke-width="1"/>'
            )
            symbol_elems.append(
                f'<g class="sym-end-portal-frame">'
                f'<rect x="{_fmt_num(sx - r_ep)}" y="{_fmt_num(sy - r_ep)}" width="{_fmt_num(r_ep * 2)}" height="{_fmt_num(r_ep * 2)}" rx="2.5" '
                f'fill="#d6d3a1" stroke="#115e59" stroke-width="2"/>'
                f'<rect x="{_fmt_num(sx - r_ep * 0.65)}" y="{_fmt_num(sy - r_ep * 0.65)}" width="{_fmt_num(r_ep * 1.3)}" height="{_fmt_num(r_ep * 1.3)}" rx="1.5" '
                f'fill="#115e59"/>'
                f"{eye_el}"
                f'<text class="slbl" x="{_fmt_num(sx)}" y="{_fmt_num(sy - sym_r - 2)}">EPF{"*" if has_eye else ""}</text>'
                "</g>"
            )
            need_coord = True
        elif btype in ("lever", "button") or btype.endswith("_button") or btype.endswith("_pressure_plate"):
            col_sw = "#34d399" if active else "#94a3b8"
            r_sw = sym_r * 0.72
            symbol_elems.append(
                f'<g class="sym-switch">'
                f'<circle cx="{_fmt_num(sx - r_sw * 0.6)}" cy="{_fmt_num(sy)}" r="2.6" fill="{col_sw}"/>'
                f'<circle cx="{_fmt_num(sx + r_sw * 0.6)}" cy="{_fmt_num(sy)}" r="2.6" fill="{col_sw}"/>'
                f'<line x1="{_fmt_num(sx - r_sw * 0.6)}" y1="{_fmt_num(sy)}" '
                f'x2="{_fmt_num(sx + r_sw * 0.6)}" y2="{_fmt_num(sy if active else sy - r_sw * 0.75)}" '
                f'stroke="{col_sw}" stroke-width="2.2" stroke-linecap="round"/>'
                "</g>"
            )
            need_coord = True
        elif btype == "redstone_block":
            r_rb = sym_r * 0.78
            symbol_elems.append(
                f'<g class="sym-vcc">'
                f'<polygon points="{_fmt_num(sx)},{_fmt_num(sy - r_rb)} {_fmt_num(sx + r_rb)},{_fmt_num(sy)} '
                f'{_fmt_num(sx)},{_fmt_num(sy + r_rb)} {_fmt_num(sx - r_rb)},{_fmt_num(sy)}" '
                f'fill="#dc2626" stroke="#fca5a5" stroke-width="1.5"/>'
                f'<text class="ic" x="{_fmt_num(sx)}" y="{_fmt_num(sy + 3)}">15</text>'
                "</g>"
            )
            need_coord = True
        else:
            # Containers, hoppers, droppers, dispensers, beacons, conduits, note blocks, rails, etc.
            abbr = _schem_container_abbr(blk)
            bw = sym_r * 1.8
            bh = sym_r * 1.4
            fill_ic = "#4c1d95" if btype in ("hopper", "dropper", "dispenser", "container") else (
                "#0e7490" if btype == "beacon" else ("#0f766e" if btype == "conduit" else "#1e293b")
            )
            stroke_ic = "#c4b5fd" if btype in ("hopper", "dropper", "dispenser", "container") else (
                "#67e8f9" if btype in ("beacon", "conduit") else "#94a3b8"
            )
            symbol_elems.append(
                f'<g class="sym-container">'
                f'<rect x="{_fmt_num(sx - bw * 0.5)}" y="{_fmt_num(sy - bh * 0.5)}" '
                f'width="{_fmt_num(bw)}" height="{_fmt_num(bh)}" rx="3" '
                f'fill="{fill_ic}" stroke="{stroke_ic}" stroke-width="1.4"/>'
                f'<text class="ic" x="{_fmt_num(sx)}" y="{_fmt_num(sy + 3)}">{html.escape(abbr)}</text>'
                "</g>"
            )
            need_coord = True

        # Port flags (IN / OUT)
        if pos in in_by_pos:
            pname = str(in_by_pos[pos].get("name") or "IN")
            tag = f"IN:{pname}"
            fw = max(34.0, len(tag) * 5.6 + 10.0)
            fx = sx - sym_r - fw - 4.0
            fy = sy - 7.0
            port_elems.append(
                f'<g class="port-in">'
                f'<polygon points="{_fmt_num(fx)},{_fmt_num(fy)} {_fmt_num(fx + fw - 5)},{_fmt_num(fy)} '
                f'{_fmt_num(fx + fw)},{_fmt_num(sy)} {_fmt_num(fx + fw - 5)},{_fmt_num(fy + 14)} {_fmt_num(fx)},{_fmt_num(fy + 14)}" '
                f'fill="#059669" stroke="#6ee7b7" stroke-width="1"/>'
                f'<text class="pt" x="{_fmt_num(fx + (fw - 4) * 0.5)}" y="{_fmt_num(sy + 3)}">{html.escape(tag)}</text>'
                "</g>"
            )
            need_coord = True
        if pos in out_by_pos:
            pname = str(out_by_pos[pos].get("name") or "OUT")
            tag = f"OUT:{pname}"
            fw = max(38.0, len(tag) * 5.6 + 10.0)
            fx = sx + sym_r + 4.0
            fy = sy - 7.0
            port_elems.append(
                f'<g class="port-out">'
                f'<polygon points="{_fmt_num(fx + 5)},{_fmt_num(fy)} {_fmt_num(fx + fw)},{_fmt_num(fy)} '
                f'{_fmt_num(fx + fw)},{_fmt_num(fy + 14)} {_fmt_num(fx + 5)},{_fmt_num(fy + 14)} {_fmt_num(fx)},{_fmt_num(sy)}" '
                f'fill="#d97706" stroke="#fde68a" stroke-width="1"/>'
                f'<text class="pt" x="{_fmt_num(fx + 4 + (fw - 4) * 0.5)}" y="{_fmt_num(sy + 3)}">{html.escape(tag)}</text>'
                "</g>"
            )
            need_coord = True

        if show_coords and need_coord:
            coord_elems.append(
                f'<text class="crd" x="{_fmt_num(sx)}" y="{_fmt_num(sy + sym_r + 9.5)}">({pos[0]},{pos[1]},{pos[2]})</text>'
            )

    # Solder junction dots
    junc_elems = [
        f'<circle cx="{_fmt_num(jx)}" cy="{_fmt_num(jy)}" r="2.2" fill="{jc}"/>'
        for jx, jy, jc in sorted(junction_pts)
    ]

    # Optional Static Timing Analysis (STA) overlay: critical-path edges, +N GT labels & skew badges
    timing_elems: List[str] = []
    if timing_rep is not None:
        # Draw amber critical-path polyline connectors between consecutive critical path nodes that exist in node_xy
        crit_seq_pts = [
            (int(n["pos"][0]), int(n["pos"][1]), int(n["pos"][2]))
            for n in (timing_rep.get("critical_path_nodes") or [])
            if n.get("pos") and len(n["pos"]) >= 3
        ]
        for idx_c in range(len(crit_seq_pts) - 1):
            p1, p2 = crit_seq_pts[idx_c], crit_seq_pts[idx_c + 1]
            if p1 in node_xy and p2 in node_xy:
                x1, y1 = node_xy[p1]
                x2, y2 = node_xy[p2]
                timing_elems.append(
                    f'<line class="crit-edge" x1="{_fmt_num(x1)}" y1="{_fmt_num(y1)}" '
                    f'x2="{_fmt_num(x2)}" y2="{_fmt_num(y2)}" '
                    f'stroke="#f59e0b" stroke-width="2.4" stroke-opacity="0.75" stroke-dasharray="6 3"/>'
                )
        for pt_c, arr_gt in sorted(crit_node_arrival.items()):
            if pt_c not in node_xy:
                continue
            cx_t, cy_t = node_xy[pt_c]
            lbl_t = f"+{arr_gt} GT"
            pw_t = max(34.0, len(lbl_t) * 5.6 + 8.0)
            px_t = cx_t - pw_t * 0.5
            py_t = cy_t - sym_r - 16.0
            timing_elems.append(
                f'<rect class="sta-pill" x="{_fmt_num(px_t)}" y="{_fmt_num(py_t)}" '
                f'width="{_fmt_num(pw_t)}" height="12" rx="2"/>'
                f'<text class="sta-txt" x="{_fmt_num(cx_t)}" y="{_fmt_num(py_t + 9)}">{html.escape(lbl_t)}</text>'
            )
        for pt_sk, sk_gt in sorted(skew_by_pos.items()):
            if pt_sk not in node_xy:
                continue
            cx_s, cy_s = node_xy[pt_sk]
            lbl_s = f"SKEW +{sk_gt} GT"
            pw_s = max(56.0, len(lbl_s) * 5.4 + 10.0)
            px_s = cx_s - pw_s * 0.5
            py_s = cy_s + sym_r + 12.0
            timing_elems.append(
                f'<rect class="skew-pill" x="{_fmt_num(px_s)}" y="{_fmt_num(py_s)}" '
                f'width="{_fmt_num(pw_s)}" height="12" rx="2"/>'
                f'<text class="skew-txt" x="{_fmt_num(cx_s)}" y="{_fmt_num(py_s + 9)}">{html.escape(lbl_s)}</text>'
            )

    # Bottom EDA symbol legend
    leg_y = h - 12.0
    lx = 16.0
    leg_elems: List[str] = []
    leg_items: List[Tuple[str, str]] = [
        ("#059669", "Input"),
        ("#d97706", "Output"),
        ("#fb923c", "Repeater"),
        ("#0284c7", "Comparator"),
        ("#ef4444", "Torch/Wire"),
        ("#4ade80", "Piston"),
        ("#f43f5e", "Observer"),
        ("#7c3aed", "Container"),
        ("#475569", "SS 0"),
        ("#ff3b30", "SS 15"),
    ]
    if timing_rep is not None:
        leg_items.insert(0, ("#f59e0b", "CritPath"))
    for col, lab in leg_items:
        if lx > w - 68:
            break
        leg_elems.append(
            f'<rect x="{_fmt_num(lx)}" y="{_fmt_num(leg_y - 8)}" width="9" height="9" rx="2" fill="{col}"/>'
            f'<text class="leg" x="{_fmt_num(lx + 13)}" y="{_fmt_num(leg_y)}">{html.escape(lab)}</text>'
        )
        lx += 22.0 + len(lab) * 5.6

    meta = (
        f"{len(active_nodes)} redstone nodes | {len(bridge_nodes)} conductive bridges | "
        f"{len(seen_edges)} wires | IN={len(in_by_pos)} OUT={len(out_by_pos)} | {version}"
    )
    if timing_rep is not None:
        meta += f" | CritPath {int(timing_rep.get('critical_path_gt', 0))} GT | Skew {len(skew_by_pos)}"

    css = (
        ".bg{fill:#090e1a}.hdr{fill:#111827;stroke:#1e293b}.ftr{fill:#111827;stroke:#1e293b}"
        ".grd{stroke:#162033;stroke-width:.8}"
        ".t1{fill:#f1f5f9;font:700 13.5px system-ui,sans-serif}"
        ".t2{fill:#94a3b8;font:10.5px ui-monospace,monospace}"
        ".ic{fill:#f8fafc;font:700 8.5px ui-monospace,monospace;text-anchor:middle}"
        ".slbl{fill:#cbd5e1;font:700 8px ui-monospace,monospace;text-anchor:middle}"
        ".val{fill:#fca5a5;font:700 8px ui-monospace,monospace;text-anchor:middle}"
        ".crd{fill:#64748b;font:7.5px ui-monospace,monospace;text-anchor:middle}"
        ".pt{fill:#fff;font:700 8.5px ui-monospace,monospace;text-anchor:middle}"
        ".leg{fill:#94a3b8;font:9.5px ui-monospace,monospace}"
        ".sta-pill{fill:#451a03;stroke:#f59e0b;stroke-width:1}"
        ".sta-txt{fill:#fcd34d;font:700 8px ui-monospace,monospace;text-anchor:middle}"
        ".skew-pill{fill:#450a0a;stroke:#ef4444;stroke-width:1}"
        ".skew-txt{fill:#fca5a5;font:700 8px ui-monospace,monospace;text-anchor:middle}"
    )

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
        f"<style>{css}</style>",
        f'<rect class="bg" width="{w}" height="{h}" rx="8"/>',
        f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="40" rx="7"/>',
        f'<text class="t1" x="14" y="18">{html.escape(name)} - Wiring Schematic</text>',
        f'<text class="t2" x="14" y="33">{html.escape(meta)}</text>',
        '<g class="grd">' + "".join(grid_elems) + "</g>",
        '<g class="bridges">' + "".join(bridge_elems) + "</g>",
        '<g class="wires">' + "".join(wire_elems) + "</g>",
        '<g class="junctions">' + "".join(junc_elems) + "</g>",
        '<g class="symbols">' + "".join(symbol_elems) + "</g>",
        '<g class="ports">' + "".join(port_elems) + "</g>",
        '<g class="coords">' + "".join(coord_elems) + "</g>",
    ]
    if timing_elems:
        parts.append('<g class="timing-overlay">' + "".join(timing_elems) + "</g>")
    parts.extend(
        [
            f'<rect class="ftr" x="0.5" y="{h - 28.5}" width="{w - 1}" height="28" rx="6"/>',
            '<g class="legend">' + "".join(leg_elems) + "</g>",
            "</svg>",
        ]
    )
    return "\n".join(parts)


# =============================================================================
# WAVE 13 STANDALONE SELF-CONTAINED OFFLINE HTML ENGINEERING REPORT
# =============================================================================

_STYLE_BLOCK_RE = re.compile(r"<style>(.*?)</style>", re.DOTALL)
_CSS_RULE_RE = re.compile(r"([^{}]+)\{([^{}]*)\}")
_SVG_XMLNS_RE = re.compile(r'\s+xmlns\s*=\s*["\']https?://[^"\']*["\']', re.IGNORECASE)


def _embed_svg_scoped(svg_text: str, scope_id: str) -> str:
    """Embed an SVG cleanly into HTML5 with zero `http://` xmlns URLs and scoped CSS selectors."""
    cleaned = _SVG_XMLNS_RE.sub("", svg_text)

    def _scope_style(match: re.Match[str]) -> str:
        raw_css = match.group(1)

        def _prefix_rule(rm: re.Match[str]) -> str:
            sel_part = rm.group(1).strip()
            body_part = rm.group(2)
            if not sel_part or sel_part.startswith("@"):
                return rm.group(0)
            sels = [f"#{scope_id} {s.strip()}" for s in sel_part.split(",") if s.strip()]
            return ",".join(sels) + "{" + body_part + "}"

        return "<style>" + _CSS_RULE_RE.sub(_prefix_rule, raw_css) + "</style>"

    cleaned = _STYLE_BLOCK_RE.sub(_scope_style, cleaned)
    return f'<div id="{html.escape(scope_id)}" class="svg-frame">{cleaned}</div>'


def _report_sample_block_signal(blk: Optional[Dict[str, Any]]) -> int:
    if not isinstance(blk, dict):
        return 0
    t = str(blk.get("type") or "")
    if t == "dust":
        return int(blk.get("power") or 0)
    if t == "comparator":
        return int(blk.get("output") or 0)
    if t in ("target", "sculk_sensor", "calibrated_sculk_sensor", "daylight_detector", "light_weighted_pressure_plate", "heavy_weighted_pressure_plate"):
        return int(blk.get("power") or 0)
    if t == "container":
        return int(blk.get("signal") or 0)
    if t == "torch":
        return 15 if blk.get("lit", True) else 0
    if t in ("lamp", "copper_bulb"):
        return 15 if blk.get("lit") else 0
    if t in ("lever", "button", "repeater", "observer", "rail") or t.endswith("_pressure_plate") or t.endswith("_button"):
        return 15 if (blk.get("powered") or int(blk.get("power") or 0) > 0) else 0
    if t in ("piston", "sticky_piston"):
        return 15 if blk.get("extended") else 0
    if t == "redstone_block":
        return 15
    return 0


def _report_collect_waveform(
    c_dict: Dict[str, Any],
    *,
    engine: Optional[Any],
    version: str,
    ticks: int,
    actions: Optional[List[Dict[str, Any]]],
) -> Optional[Dict[str, Any]]:
    """Collect real (via engine) or static preview waveform data when ports or actions exist."""
    in_ports = [p for p in (c_dict.get("inputs") or []) if isinstance(p, dict) and p.get("name")]
    out_ports = [p for p in (c_dict.get("outputs") or []) if isinstance(p, dict) and p.get("name")]
    act_list = list(actions) if actions is not None else None
    if not in_ports and not out_ports and not act_list:
        return None

    total_ticks = max(4, int(ticks))
    in_names = {str(p["name"]) for p in in_ports}
    out_names = {str(p["name"]) for p in out_ports}
    colliding = in_names & out_names

    channel_specs: List[Tuple[str, str, Any, bool]] = []
    for p in in_ports:
        pname = str(p["name"])
        ch_name = f"IN:{pname}" if pname in colliding else pname
        pos = p.get("pos")
        ptup = (int(pos[0]), int(pos[1]), int(pos[2])) if pos and len(pos) >= 3 else None
        channel_specs.append((ch_name, "input", (pname, ptup), str(p.get("kind", "")) == "analog"))
    for p in out_ports:
        pname = str(p["name"])
        ch_name = f"OUT:{pname}" if pname in colliding else pname
        pos = p.get("pos")
        ptup = (int(pos[0]), int(pos[1]), int(pos[2])) if pos and len(pos) >= 3 else None
        channel_specs.append((ch_name, "output", (pname, ptup), str(p.get("kind", "")) == "analog"))

    if not channel_specs:
        return None

    eff_actions: List[Dict[str, Any]]
    if act_list is not None:
        eff_actions = act_list
    elif in_ports:
        p0 = in_ports[0]
        p0_name = str(p0["name"])
        p0_val = 15 if str(p0.get("kind", "")) == "analog" else 1
        off_gt = max(2, total_ticks // 2)
        eff_actions = [
            {"gt": 1, "type": "set_input", "port": p0_name, "value": p0_val},
            {"gt": off_gt, "type": "set_input", "port": p0_name, "value": 0},
        ]
    else:
        eff_actions = []

    channels: Dict[str, List[int]] = {spec[0]: [] for spec in channel_specs}
    analog_set: Set[str] = {spec[0] for spec in channel_specs if spec[3]}
    subtick_phases: Dict[str, Dict[str, int]] = {}

    if engine is not None:
        try:
            tl = engine.timeline_open(
                c_dict,
                version=version,
                keyframe_interval=max(4, min(16, total_ticks)),
                actions=eff_actions,
            )
            tid = int(tl["timeline_id"])
            try:
                st0 = tl.get("state") or engine.timeline_state(tid)
                block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
                for b in st0.get("blocks") or []:
                    bp = b.get("pos")
                    if bp and len(bp) >= 3:
                        block_map[(int(bp[0]), int(bp[1]), int(bp[2]))] = b

                def _rec(gt_v: int, outs: Dict[str, Any]) -> None:
                    for ch_name, kind, ref, _hint in channel_specs:
                        if kind == "output":
                            pname, ptup = ref
                            if pname in outs:
                                val = int(outs[pname])
                            else:
                                val = _report_sample_block_signal(block_map.get(ptup) if ptup else None)
                        else:
                            _pname, ptup = ref
                            val = _report_sample_block_signal(block_map.get(ptup) if ptup else None)
                        channels[ch_name].append(val)
                        if val > 1:
                            analog_set.add(ch_name)
                    sub_rep = engine.timeline_subticks(tid, gt_v)
                    evs = sub_rep.get("events") or []
                    if evs:
                        counts: Dict[str, int] = {}
                        for ev in evs:
                            pk = str(int(ev.get("phase") or 1))
                            counts[pk] = counts.get(pk, 0) + 1
                        subtick_phases[str(gt_v)] = counts

                _rec(0, st0.get("outputs") or {})
                for gt_v in range(1, total_ticks + 1):
                    delta = engine.timeline_step_delta(tid, 1)
                    for rpos in delta.get("removed_positions") or []:
                        if rpos and len(rpos) >= 3:
                            block_map.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
                    for cb in delta.get("changed_blocks") or []:
                        cp = cb.get("pos")
                        if cp and len(cp) >= 3:
                            block_map[(int(cp[0]), int(cp[1]), int(cp[2]))] = cb
                    _rec(gt_v, delta.get("outputs") or {})
            finally:
                engine.timeline_close(tid)
        except Exception:
            for k in channels:
                channels[k].clear()
            subtick_phases.clear()

    if not any(channels.values()):
        bmap0 = {
            (int(b["pos"][0]), int(b["pos"][1]), int(b["pos"][2])): b
            for b in (c_dict.get("blocks") or [])
            if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3
        }
        cur_vals: Dict[str, int] = {}
        for ch_name, _kind, ref, _hint in channel_specs:
            _pname, ptup = ref
            cur_vals[ch_name] = _report_sample_block_signal(bmap0.get(ptup) if ptup else None)
        by_gt: Dict[int, List[Dict[str, Any]]] = {}
        for a in eff_actions:
            if isinstance(a, dict) and str(a.get("type") or "") == "set_input":
                by_gt.setdefault(int(a.get("gt", 0)), []).append(a)
        for gt_v in range(total_ticks + 1):
            for a in by_gt.get(gt_v, []):
                ap = str(a.get("port") or "")
                av = int(a.get("value", 0))
                for ch_name, kind, ref, _hint in channel_specs:
                    if kind == "input" and ref[0] == ap:
                        cur_vals[ch_name] = av
            for ch_name, _kind, _ref, _hint in channel_specs:
                v = cur_vals[ch_name]
                channels[ch_name].append(v)
                if v > 1:
                    analog_set.add(ch_name)

    transitions: List[Dict[str, Any]] = []
    for ch_name, vals in channels.items():
        for i in range(1, len(vals)):
            if vals[i] != vals[i - 1]:
                transitions.append({"gt": i, "channel": ch_name, "from": vals[i - 1], "to": vals[i]})
    transitions.sort(key=lambda t: (int(t["gt"]), str(t["channel"])))
    return {
        "ticks": total_ticks,
        "gt_range": [0, total_ticks],
        "channels": channels,
        "analog_channels": sorted(analog_set),
        "transitions": transitions,
        "subtick_phases": subtick_phases,
    }


def _report_static_portability_checks(c_dict: Dict[str, Any]) -> List[Dict[str, str]]:
    """Lightweight static portability & port-wiring findings for the HTML report."""
    findings: List[Dict[str, str]] = []
    blocks = c_dict.get("blocks") or []
    bmap: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
    for b in blocks:
        bp = b.get("pos")
        if bp and len(bp) >= 3:
            bmap[(int(bp[0]), int(bp[1]), int(bp[2]))] = b

    for pkey, role in (("inputs", "input"), ("outputs", "output")):
        for p in c_dict.get(pkey) or []:
            if not isinstance(p, dict) or not p.get("pos") or len(p["pos"]) < 3:
                continue
            pt = (int(p["pos"][0]), int(p["pos"][1]), int(p["pos"][2]))
            if pt not in bmap:
                findings.append(
                    {
                        "severity": "WARN",
                        "code": "PORT_MISSING_BLOCK",
                        "message": f"{role.upper()} port '{p.get('name', '?')}' at {list(pt)} has no block.",
                    }
                )

    qc_count = 0
    has_sticky = False
    has_bulb = False
    has_crafter = False
    has_shelf = False
    for (x, y, z), blk in bmap.items():
        t = str(blk.get("type") or "").lower()
        ck = str(blk.get("kind") or "").lower() if t == "container" else t
        if t == "sticky_piston":
            has_sticky = True
        if t == "copper_bulb" or t.endswith("_copper_bulb"):
            has_bulb = True
        if ck == "crafter":
            has_crafter = True
        if ck == "shelf" or t.endswith("_shelf") or ck == "copper_chest" or t.endswith("_copper_chest"):
            has_shelf = True
        if t in _QC_TARGET_TYPES:
            for ox, oy, oz in ((0, 1, 0), (0, 2, 0), (1, 1, 0), (-1, 1, 0), (0, 1, 1), (0, 1, -1)):
                nb = bmap.get((x + ox, y + oy, z + oz))
                if nb is not None and str(nb.get("type") or "").lower() in _QC_SOURCE_TYPES:
                    qc_count += 1
                    break
    if qc_count > 0:
        findings.append(
            {
                "severity": "PORT",
                "code": "JAVA_QUASI_CONNECTIVITY",
                "message": f"{qc_count} piston/dropper/dispenser component(s) have adjacent/above QC-capable power sources (Java QC only; inactive on Bedrock).",
            }
        )
    if has_sticky:
        findings.append(
            {
                "severity": "PORT",
                "code": "STICKY_PISTON_SPIT",
                "message": "Uses sticky pistons; 1-tick block-dropping pulse behavior differs between Java and Bedrock/Beta.",
            }
        )
    if has_bulb or has_crafter:
        findings.append(
            {
                "severity": "PORT",
                "code": "ERA_1_21_BLOCKS",
                "message": "Uses 1.21+ Copper Bulb / Crafter blocks (unavailable on pre-1.21 Minecraft versions).",
            }
        )
    if has_shelf:
        findings.append(
            {
                "severity": "PORT",
                "code": "ERA_26_1_BLOCKS",
                "message": "Uses Copper Age Shelf / Copper Chest blocks (requires Java 26.1 / 1.21.9+).",
            }
        )
    return findings


def _report_run_version_matrix(
    c_dict: Dict[str, Any],
    *,
    engine: Any,
    baseline_version: str,
    versions: Any,
    spec: Optional[str],
    ticks: int,
    actions: Optional[List[Dict[str, Any]]],
) -> Tuple[List[Dict[str, Any]], Dict[str, Any]]:
    """Run DRC + multi-version compatibility matrix (behavioral diff + optional formal spec)."""
    drc_rep = engine.drc(c_dict, version=baseline_version)
    all_ver_meta: List[Dict[str, Any]] = engine.list_versions()
    meta_by_ver = {str(v.get("version")): v for v in all_ver_meta if isinstance(v, dict) and v.get("version")}
    all_ver_names = [str(v["version"]) for v in all_ver_meta if isinstance(v, dict) and v.get("version")]

    ver_list: List[str] = []
    if versions is None or versions == "none" or versions == "" or versions is False:
        ver_list = []
    elif versions == "all":
        ver_list = list(all_ver_names)
    elif versions == "core":
        ver_list = [v for v in ("java_1_21_4", "java_26_1", "bedrock_1_21") if v in meta_by_ver]
    elif isinstance(versions, str):
        ver_list = [v.strip() for v in versions.split(",") if v.strip()]
    elif isinstance(versions, (list, tuple)):
        ver_list = [str(v).strip() for v in versions if str(v).strip()]

    if not ver_list:
        return [], drc_rep

    spec_by_ver: Dict[str, Dict[str, Any]] = {}
    if spec:
        try:
            cv = engine.verify_cross_version(c_dict, spec=spec, versions=ver_list, require_drc=False)
            for entry in cv.get("entries") or []:
                if isinstance(entry, dict) and entry.get("version"):
                    spec_by_ver[str(entry["version"])] = entry
        except Exception:
            pass

    base_ver = baseline_version if baseline_version in ver_list else ver_list[0]
    diff_ticks = max(4, min(int(ticks), 40))
    act_list = list(actions or [])

    def _trace_ver(vname: str) -> Tuple[Optional[List[Dict[str, Any]]], Optional[str]]:
        try:
            tl = engine.timeline_open(c_dict, version=vname, keyframe_interval=max(8, diff_ticks), actions=act_list)
            tid = int(tl["timeline_id"])
            try:
                st0 = tl.get("state") or engine.timeline_state(tid)
                bmap: Dict[Tuple[int, int, int], str] = {}
                for b in st0.get("blocks") or []:
                    bp = b.get("pos")
                    if bp and len(bp) >= 3:
                        bmap[(int(bp[0]), int(bp[1]), int(bp[2]))] = json.dumps(
                            {k: val for k, val in b.items() if k != "pos"}, sort_keys=True
                        )
                snaps: List[Dict[str, Any]] = [
                    {"outputs": dict(st0.get("outputs") or {}), "blocks": dict(bmap), "ents": len(st0.get("entities") or [])}
                ]
                for _t in range(1, diff_ticks + 1):
                    d = engine.timeline_step_delta(tid, 1)
                    for rpos in d.get("removed_positions") or []:
                        if rpos and len(rpos) >= 3:
                            bmap.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
                    for cb in d.get("changed_blocks") or []:
                        cp = cb.get("pos")
                        if cp and len(cp) >= 3:
                            bmap[(int(cp[0]), int(cp[1]), int(cp[2]))] = json.dumps(
                                {k: val for k, val in cb.items() if k != "pos"}, sort_keys=True
                            )
                    snaps.append(
                        {
                            "outputs": dict(d.get("outputs") or {}),
                            "blocks": dict(bmap),
                            "ents": len(d.get("entities") or []) if "entities" in d else snaps[-1]["ents"],
                        }
                    )
                return snaps, None
            finally:
                engine.timeline_close(tid)
        except Exception as exc:
            return None, str(exc)

    base_trace, base_err = _trace_ver(base_ver)
    base_meta = meta_by_ver.get(base_ver, {})
    rows: List[Dict[str, Any]] = []
    for vname in ver_list:
        v_meta = meta_by_ver.get(vname, {})
        v_drc = drc_rep if vname == baseline_version else engine.drc(c_dict, version=vname)
        s_entry = spec_by_ver.get(vname)
        if vname == base_ver:
            identical = base_err is None
            first_diff_gt: Optional[int] = None
            note = "Baseline profile" if base_err is None else f"Sim error: {base_err}"
        else:
            tr, err = _trace_ver(vname)
            if err is not None or base_trace is None or tr is None:
                identical = False
                first_diff_gt = 0
                note = f"Sim error: {err or base_err}"
            else:
                first_diff_gt = None
                for gt_i in range(min(len(base_trace), len(tr))):
                    if base_trace[gt_i] != tr[gt_i]:
                        first_diff_gt = gt_i
                        break
                identical = first_diff_gt is None
                if identical:
                    note = "Bit-identical to baseline"
                else:
                    diff_flags = [
                        k
                        for k in ("quasi_connectivity", "sticky_piston_spit", "movable_tile_entities", "has_copper_bulb", "has_shelf_and_copper_golem")
                        if base_meta.get(k) != v_meta.get(k)
                    ]
                    flag_s = ", ".join(diff_flags[:3]) if diff_flags else "update-order/mechanics"
                    note = f"Diverged at GT {first_diff_gt} ({flag_s})"

        rows.append(
            {
                "version": vname,
                "is_baseline": vname == base_ver,
                "identical": identical,
                "first_diff_gt": first_diff_gt,
                "drc_valid": bool(v_drc.get("valid", True)),
                "drc_errors": int(v_drc.get("error_count", 0)),
                "spec_verified": s_entry.get("verified") if s_entry else None,
                "worst_latency_gt": s_entry.get("worst_latency_gt") if s_entry else None,
                "note": (s_entry.get("reason") if (s_entry and not s_entry.get("verified")) else note),
            }
        )
    return rows, drc_rep


def _collect_subtick_phase_counts(
    trace_events: Any = None,
    wf_data: Optional[Dict[str, Any]] = None,
) -> Dict[int, int]:
    """Aggregate sub-tick event counts into phases 0..5 from explicit `trace_events` or waveform `subtick_phases`."""
    counts: Dict[int, int] = {p: 0 for p in range(6)}

    def _add_phase(raw_ph: Any, delta: int = 1) -> None:
        try:
            ph = int(raw_ph)
        except (TypeError, ValueError):
            return
        if 0 <= ph <= 5:
            counts[ph] += int(delta)

    if trace_events is not None:
        if isinstance(trace_events, list):
            for ev in trace_events:
                if isinstance(ev, dict):
                    raw_ph = ev.get("phase")
                    if raw_ph is None:
                        raw_ph = ev.get("phase_num")
                    if raw_ph is not None:
                        _add_phase(raw_ph, 1)
        elif isinstance(trace_events, dict):
            if isinstance(trace_events.get("events"), list):
                for ev in trace_events["events"]:
                    if isinstance(ev, dict):
                        raw_ph = ev.get("phase")
                        if raw_ph is None:
                            raw_ph = ev.get("phase_num")
                        if raw_ph is not None:
                            _add_phase(raw_ph, 1)
            elif isinstance(trace_events.get("subtick_phases"), dict):
                for gt_map in trace_events["subtick_phases"].values():
                    if isinstance(gt_map, dict):
                        for pk, pv in gt_map.items():
                            _add_phase(pk, int(pv))
            elif isinstance(trace_events.get("phase_counts"), dict):
                for pk, pv in trace_events["phase_counts"].items():
                    _add_phase(pk, int(pv))
            else:
                for pk, pv in trace_events.items():
                    if isinstance(pv, (int, float)) and not isinstance(pv, bool):
                        _add_phase(pk, int(pv))
    elif isinstance(wf_data, dict) and isinstance(wf_data.get("subtick_phases"), dict):
        for gt_map in wf_data["subtick_phases"].values():
            if isinstance(gt_map, dict):
                for pk, pv in gt_map.items():
                    _add_phase(pk, int(pv))

    return counts


def _render_subtick_phase_summary_svg(
    phase_counts: Dict[int, int],
    *,
    width: int = 1060,
) -> str:
    """Render a compact, zero-dependency P0-P5 sub-tick phase breakdown SVG bar chart."""
    w = max(480, int(width))
    h = 166
    total = sum(max(0, int(phase_counts.get(p, 0))) for p in range(6))
    bar_x = 16.0
    bar_y = 38.0
    bar_w = float(w - 32)
    bar_h = 18.0

    elems: List[str] = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
        "<style>"
        ".pbg{fill:#0b101b}.phdr{fill:#131a29;stroke:#1e293b}"
        ".pt1{fill:#e2e8f0;font:700 11px ui-monospace,monospace}"
        ".pt2{fill:#94a3b8;font:10px ui-monospace,monospace}"
        ".plbl{fill:#cbd5e1;font:600 10.5px ui-monospace,monospace}"
        ".pval{fill:#f8fafc;font:700 10.5px ui-monospace,monospace;text-anchor:end}"
        ".ptrack{fill:#162033;stroke:#253247;stroke-width:0.8}"
        "</style>",
        f'<rect class="pbg" width="{w}" height="{h}" rx="6"/>',
        f'<rect class="phdr" x="0.5" y="0.5" width="{w - 1}" height="28" rx="5"/>',
        f'<text class="pt1" x="14" y="18">SUB-TICK PHASE SUMMARY (P0-P5)</text>',
        f'<text class="pt2" x="{w - 14}" y="18" text-anchor="end">{total} total event(s)</text>',
        f'<rect class="ptrack" x="{_fmt_num(bar_x)}" y="{_fmt_num(bar_y)}" width="{_fmt_num(bar_w)}" height="{_fmt_num(bar_h)}" rx="3"/>',
    ]

    if total > 0:
        cur_x = bar_x
        for p in range(6):
            cnt = max(0, int(phase_counts.get(p, 0)))
            if cnt <= 0:
                continue
            seg_w = max(2.0, bar_w * (float(cnt) / float(total)))
            if cur_x + seg_w > bar_x + bar_w:
                seg_w = max(0.0, (bar_x + bar_w) - cur_x)
            col = PHASE_META.get(p, (f"P{p}", "#38bdf8"))[1]
            elems.append(
                f'<rect x="{_fmt_num(cur_x)}" y="{_fmt_num(bar_y)}" width="{_fmt_num(seg_w)}" height="{_fmt_num(bar_h)}" fill="{col}"/>'
            )
            cur_x += seg_w

    # 2 columns x 3 rows for P0..P5 breakdown bars
    col_gap = 28.0
    col_w = (bar_w - col_gap) * 0.5
    row_top = 72.0
    row_h = 28.0
    for p in range(6):
        col_i = p // 3
        row_i = p % 3
        rx = bar_x + col_i * (col_w + col_gap)
        ry = row_top + row_i * row_h
        label, col = PHASE_META.get(p, (f"P{p}", "#38bdf8"))
        cnt = max(0, int(phase_counts.get(p, 0)))
        pct = (100.0 * cnt / total) if total > 0 else 0.0
        track_x = rx + 114.0
        track_w = max(60.0, col_w - 204.0)
        fill_w = track_w * (float(cnt) / float(total)) if total > 0 else 0.0
        elems.append(
            f'<rect x="{_fmt_num(rx)}" y="{_fmt_num(ry + 3)}" width="9" height="9" rx="2" fill="{col}"/>'
            f'<text class="plbl" x="{_fmt_num(rx + 15)}" y="{_fmt_num(ry + 11)}">{html.escape(label)}</text>'
            f'<rect class="ptrack" x="{_fmt_num(track_x)}" y="{_fmt_num(ry + 3)}" width="{_fmt_num(track_w)}" height="10" rx="2"/>'
            + (
                f'<rect x="{_fmt_num(track_x)}" y="{_fmt_num(ry + 3)}" width="{_fmt_num(max(2.0, fill_w))}" height="10" rx="2" fill="{col}"/>'
                if cnt > 0
                else ""
            )
            + f'<text class="pval" x="{_fmt_num(rx + col_w)}" y="{_fmt_num(ry + 11)}">{cnt} ({pct:.1f}%)</text>'
        )

    elems.append("</svg>")
    return "".join(elems)


# =============================================================================
# WAVE 18 FLAT-CAD CHUNK-FOOTPRINT & REDSTONE-NETLIST VECTOR SVGS
# =============================================================================

_NETLIST_ATTEN_HEX: Tuple[str, ...] = (
    "#475569",  # 0 (dead/off)
    "#64748b",  # 1
    "#7f1d1d",  # 2
    "#991b1b",  # 3
    "#b91c1c",  # 4
    "#dc2626",  # 5
    "#ef4444",  # 6
    "#f97316",  # 7
    "#fb923c",  # 8
    "#f59e0b",  # 9
    "#eab308",  # 10
    "#facc15",  # 11
    "#84cc16",  # 12
    "#22c55e",  # 13
    "#38bdf8",  # 14
    "#0ea5e9",  # 15 (full strength)
)


def _netlist_ss_color(ss: int) -> str:
    return _NETLIST_ATTEN_HEX[max(0, min(15, int(ss)))]


def render_chunk_footprint_svg(
    circuit: Any,
    *,
    world_seed: int = 0,
    width: int = 640,
    height: int = 420,
    title: Optional[str] = None,
    version: Optional[str] = None,
) -> str:
    """Render a flat-CAD top-down 16x16 chunk-footprint vector SVG (zero emojis, pure stdlib).

    Displays 16x16 chunk boundaries, Java-LCG slime-chunk shading, top-down block footprint
    (highlighting redstone components vs structural blocks), and red cross-boundary markers.
    """
    from .dsl import circuit_footprint

    c_dict = circuit.to_dict() if hasattr(circuit, "to_dict") and callable(circuit.to_dict) else dict(circuit or {})
    eff_ver = str(version or c_dict.get("version") or "java_1_21_4")
    fp = circuit_footprint(c_dict, world_seed=int(world_seed), version=eff_ver)
    w = max(360, int(width))
    h = max(240, int(height))
    cname = str(title or c_dict.get("name") or "Chunk Footprint")

    header_h = 38.0
    footer_h = 28.0
    pad_x = 34.0
    pad_y = 22.0
    plot_w = max(120.0, w - 2.0 * pad_x)
    plot_h = max(100.0, h - header_h - footer_h - 2.0 * pad_y)

    ch_bounds = fp.get("chunk_bounds") or {"min_cx": 0, "max_cx": 0, "min_cz": 0, "max_cz": 0}
    min_cx = int(ch_bounds.get("min_cx", 0))
    max_cx = int(ch_bounds.get("max_cx", 0))
    min_cz = int(ch_bounds.get("min_cz", 0))
    max_cz = int(ch_bounds.get("max_cz", 0))
    cx_span = max(1, max_cx - min_cx + 1)
    cz_span = max(1, max_cz - min_cz + 1)

    world_x0 = min_cx * 16
    world_z0 = min_cz * 16
    total_bx = cx_span * 16
    total_bz = cz_span * 16

    scale = min(plot_w / float(total_bx), plot_h / float(total_bz))
    draw_w = total_bx * scale
    draw_h = total_bz * scale
    ox_px = (w - draw_w) * 0.5
    oy_px = header_h + pad_y + (plot_h - draw_h) * 0.5

    def _wx_to_px(wx: float) -> float:
        return ox_px + (wx - world_x0) * scale

    def _wz_to_px(wz: float) -> float:
        return oy_px + (wz - world_z0) * scale

    chunk_meta_map: Dict[Tuple[int, int], Dict[str, Any]] = {}
    for ch in fp.get("chunks") or []:
        chunk_meta_map[(int(ch["cx"]), int(ch["cz"]))] = ch

    # Chunk rectangles & slime shading
    chunk_elems: List[str] = []
    for cz in range(min_cz, max_cz + 1):
        for cx in range(min_cx, max_cx + 1):
            x_px = _wx_to_px(cx * 16)
            y_px = _wz_to_px(cz * 16)
            cw_px = 16.0 * scale
            ch_px = 16.0 * scale
            cinfo = chunk_meta_map.get((cx, cz))
            is_slime = bool(cinfo.get("slime_chunk")) if cinfo else False
            if not cinfo:
                from .dsl import is_slime_chunk as _is_slime

                is_slime = _is_slime(cx, cz, seed=int(world_seed), version=eff_ver)
            fill_cls = "ch-slime" if is_slime else "ch-norm"
            chunk_elems.append(
                f'<rect class="{fill_cls}" x="{_fmt_num(x_px)}" y="{_fmt_num(y_px)}" '
                f'width="{_fmt_num(cw_px)}" height="{_fmt_num(ch_px)}"/>'
            )
            if is_slime:
                chunk_elems.append(
                    f'<rect x="{_fmt_num(x_px)}" y="{_fmt_num(y_px)}" width="{_fmt_num(cw_px)}" '
                    f'height="{_fmt_num(ch_px)}" fill="url(#fp_slime_hatch)" pointer-events="none"/>'
                )
            blk_cnt = int(cinfo["block_count"]) if cinfo else 0
            lbl = f"({cx},{cz})" + (f" [{blk_cnt}]" if blk_cnt > 0 else "")
            chunk_elems.append(
                f'<text class="ch-lbl" x="{_fmt_num(x_px + 4)}" y="{_fmt_num(y_px + 11)}">{html.escape(lbl)}</text>'
            )
            if is_slime:
                chunk_elems.append(
                    f'<text class="sl-lbl" x="{_fmt_num(x_px + cw_px - 4)}" y="{_fmt_num(y_px + 11)}" text-anchor="end">SLIME</text>'
                )

    # Fine 4-block subgrid inside chunks (subtle CAD reference)
    grid_elems: List[str] = []
    if scale >= 4.0:
        for gx in range(0, total_bx + 1, 4):
            if gx % 16 == 0:
                continue
            px = _wx_to_px(world_x0 + gx)
            grid_elems.append(
                f'<line class="subgrid" x1="{_fmt_num(px)}" y1="{_fmt_num(oy_px)}" x2="{_fmt_num(px)}" y2="{_fmt_num(oy_px + draw_h)}"/>'
            )
        for gz in range(0, total_bz + 1, 4):
            if gz % 16 == 0:
                continue
            py = _wz_to_px(world_z0 + gz)
            grid_elems.append(
                f'<line class="subgrid" x1="{_fmt_num(ox_px)}" y1="{_fmt_num(py)}" x2="{_fmt_num(ox_px + draw_w)}" y2="{_fmt_num(py)}"/>'
            )

    # Bold 16x16 chunk boundary gridlines
    for ix in range(cx_span + 1):
        px = _wx_to_px((min_cx + ix) * 16)
        grid_elems.append(
            f'<line class="ch-grid" x1="{_fmt_num(px)}" y1="{_fmt_num(oy_px)}" x2="{_fmt_num(px)}" y2="{_fmt_num(oy_px + draw_h)}"/>'
        )
    for iz in range(cz_span + 1):
        py = _wz_to_px((min_cz + iz) * 16)
        grid_elems.append(
            f'<line class="ch-grid" x1="{_fmt_num(ox_px)}" y1="{_fmt_num(py)}" x2="{_fmt_num(ox_px + draw_w)}" y2="{_fmt_num(py)}"/>'
        )

    # Top-down block footprint projection (respecting we_offset)
    we_off = fp.get("we_offset") or [0, 0, 0]
    wox, woz = int(we_off[0]), int(we_off[2])
    # Map (wx, wz) -> highest priority block type for crisp color coding
    col_cat: Dict[Tuple[int, int], int] = {}  # 1=solid, 2=redstone, 3=piston/hopper
    for b in c_dict.get("blocks") or []:
        if not isinstance(b, dict) or not b.get("pos") or len(b["pos"]) < 3:
            continue
        wx = int(b["pos"][0]) + wox
        wz = int(b["pos"][2]) + woz
        bt = str(b.get("type") or "").lower()
        if bt in ("piston", "sticky_piston", "slime", "honey", "hopper", "dropper", "dispenser", "observer"):
            pri = 3
        elif _is_schem_active_block(b):
            pri = 2
        else:
            pri = 1
        if pri > col_cat.get((wx, wz), 0):
            col_cat[(wx, wz)] = pri

    block_elems: List[str] = []
    inset = max(0.3, min(1.2, scale * 0.08))
    cell_sz = max(1.0, scale - 2.0 * inset)
    for (wx, wz), pri in sorted(col_cat.items()):
        bx_px = _wx_to_px(wx) + inset
        bz_px = _wz_to_px(wz) + inset
        bcls = "blk-mech" if pri == 3 else ("blk-rs" if pri == 2 else "blk-solid")
        block_elems.append(
            f'<rect class="{bcls}" x="{_fmt_num(bx_px)}" y="{_fmt_num(bz_px)}" '
            f'width="{_fmt_num(cell_sz)}" height="{_fmt_num(cell_sz)}"/>'
        )

    # Red cross-boundary wire/piston/hopper/rail markers
    cross_elems: List[str] = []
    crossings = list(fp.get("boundary_crossings") or [])
    seen_cross_2d: Set[Tuple[int, int, int, int]] = set()
    for cr in crossings:
        fp0 = cr.get("from_pos")
        fp1 = cr.get("to_pos")
        if not (isinstance(fp0, (list, tuple)) and isinstance(fp1, (list, tuple)) and len(fp0) >= 3 and len(fp1) >= 3):
            continue
        key2d = (int(fp0[0]), int(fp0[2]), int(fp1[0]), int(fp1[2]))
        if key2d in seen_cross_2d:
            continue
        seen_cross_2d.add(key2d)
        x1 = _wx_to_px(int(fp0[0]) + 0.5)
        z1 = _wz_to_px(int(fp0[2]) + 0.5)
        x2 = _wx_to_px(int(fp1[0]) + 0.5)
        z2 = _wz_to_px(int(fp1[2]) + 0.5)
        mx = (x1 + x2) * 0.5
        mz = (z1 + z2) * 0.5
        mr = max(2.8, min(5.5, scale * 0.32))
        cross_elems.append(
            f'<line class="cross-line" x1="{_fmt_num(x1)}" y1="{_fmt_num(z1)}" x2="{_fmt_num(x2)}" y2="{_fmt_num(z2)}"/>'
        )
        cross_elems.append(
            f'<polygon class="cross-mark" points="{_fmt_num(mx)},{_fmt_num(mz - mr)} '
            f'{_fmt_num(mx + mr)},{_fmt_num(mz)} {_fmt_num(mx)},{_fmt_num(mz + mr)} {_fmt_num(mx - mr)},{_fmt_num(mz)}"/>'
        )

    # Header & footer legend (zero emojis)
    slime_cnt = len(fp.get("slime_chunks") or [])
    cross_cnt = int(fp.get("crossing_count", len(crossings)))
    meta_s = (
        f"Span {fp.get('chunk_span_str', '0x0')} | Seed {int(world_seed)} | "
        f"Slime {slime_cnt}/{len(fp.get('chunks') or [])} | Crossings {cross_cnt}"
    )

    css = (
        ".bg{fill:#0d0f14}.hdr{fill:#131722;stroke:#243044}"
        ".t1{fill:#38bdf8;font:700 12px ui-monospace,monospace;letter-spacing:.04em}"
        ".t2{fill:#94a3b8;font:10px ui-monospace,monospace}"
        ".ch-norm{fill:#141925;stroke:none}"
        ".ch-slime{fill:#102920;stroke:none}"
        ".subgrid{stroke:#1c2536;stroke-width:.6}"
        ".ch-grid{stroke:#38bdf8;stroke-width:1.2;stroke-dasharray:4 3;opacity:.72}"
        ".ch-lbl{fill:#94a3b8;font:700 9px ui-monospace,monospace}"
        ".sl-lbl{fill:#4ade80;font:700 8.5px ui-monospace,monospace}"
        ".blk-solid{fill:#475569;opacity:.82}"
        ".blk-rs{fill:#38bdf8;opacity:.95}"
        ".blk-mech{fill:#f59e0b;opacity:.95}"
        ".cross-line{stroke:#ef4444;stroke-width:2.2;stroke-linecap:round}"
        ".cross-mark{fill:#ef4444;stroke:#0d0f14;stroke-width:.9}"
        ".leg{fill:#94a3b8;font:9.5px ui-monospace,monospace}"
    )

    ly = h - 9.0
    legend = (
        f'<rect x="12" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#141925" stroke="#38bdf8" stroke-width=".8"/>'
        f'<text class="leg" x="25" y="{_fmt_num(ly)}">16x16 Chunk</text>'
        f'<rect x="110" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#102920" stroke="#4ade80" stroke-width=".8"/>'
        f'<text class="leg" x="123" y="{_fmt_num(ly)}">Slime Chunk</text>'
        f'<rect x="208" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#475569"/>'
        f'<text class="leg" x="221" y="{_fmt_num(ly)}">Solid</text>'
        f'<rect x="266" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#38bdf8"/>'
        f'<text class="leg" x="279" y="{_fmt_num(ly)}">Redstone</text>'
        f'<rect x="344" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#f59e0b"/>'
        f'<text class="leg" x="357" y="{_fmt_num(ly)}">Piston/Mech</text>'
        f'<polygon class="cross-mark" points="444,{_fmt_num(ly - 8)} 449,{_fmt_num(ly - 3.5)} 444,{_fmt_num(ly + 1)} 439,{_fmt_num(ly - 3.5)}"/>'
        f'<text class="leg" x="454" y="{_fmt_num(ly)}">Border Crossing</text>'
    )

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
        "<defs>"
        '<pattern id="fp_slime_hatch" width="8" height="8" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">'
        '<line x1="0" y1="0" x2="0" y2="8" stroke="#22c55e" stroke-width="1" opacity="0.28"/>'
        "</pattern>"
        "</defs>",
        f"<style>{css}</style>",
        f'<rect class="bg" width="{w}" height="{h}"/>',
        f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="34"/>',
        f'<text class="t1" x="12" y="21">CHUNK FOOTPRINT // {html.escape(cname.upper())}</text>',
        f'<text class="t2" x="{w - 12}" y="21" text-anchor="end">{html.escape(meta_s)}</text>',
        '<g class="fp-chunks">' + "".join(chunk_elems) + "</g>",
        '<g class="fp-grid">' + "".join(grid_elems) + "</g>",
        '<g class="fp-blocks">' + "".join(block_elems) + "</g>",
        '<g class="fp-crossings">' + "".join(cross_elems) + "</g>",
        '<g class="fp-legend">' + legend + "</g>",
        "</svg>",
    ]
    return "\n".join(parts)


def render_netlist_svg(
    circuit: Any,
    *,
    width: int = 720,
    height: int = 440,
    title: Optional[str] = None,
    timing: Optional[Any] = None,
) -> str:
    """Render a flat-CAD layered DAG/grid SVG of `analyze_redstone_nets()` (zero emojis, pure stdlib).

    Shows Drivers (left), wire segments colored by attenuation 15..0 (center) with red dead-wire
    `> 15` callouts, and downstream Sinks (right). When `timing=True` or an `analyze_timing_paths()`
    dict is supplied, highlights critical-path edges in amber (`#f59e0b`) with cumulative `+N GT`
    arrival badges and reconvergent skew badges.
    """
    from .dsl import analyze_redstone_nets, analyze_timing_paths

    c_dict = circuit.to_dict() if hasattr(circuit, "to_dict") and callable(circuit.to_dict) else dict(circuit or {})
    net_rep = analyze_redstone_nets(c_dict)
    timing_rep: Optional[Dict[str, Any]] = None
    if timing is True:
        timing_rep = analyze_timing_paths(c_dict)
    elif isinstance(timing, dict):
        timing_rep = timing

    crit_net_ids: Set[str] = set()
    crit_edges_set: Set[Tuple[Tuple[int, int, int], Tuple[int, int, int]]] = set()
    crit_arrival_by_pos: Dict[Tuple[int, int, int], int] = {}
    skew_by_pos: Dict[Tuple[int, int, int], int] = {}
    if timing_rep is not None:
        for cn in timing_rep.get("critical_path_nodes") or []:
            cp = cn.get("pos")
            if cp and len(cp) >= 3:
                crit_arrival_by_pos[(int(cp[0]), int(cp[1]), int(cp[2]))] = int(cn.get("arrival_gt", 0))
        for ce in timing_rep.get("critical_path_edges") or []:
            if ce.get("net_id"):
                crit_net_ids.add(str(ce["net_id"]))
            fp, tp = ce.get("from"), ce.get("to")
            if fp and tp and len(fp) >= 3 and len(tp) >= 3:
                crit_edges_set.add(
                    ((int(fp[0]), int(fp[1]), int(fp[2])), (int(tp[0]), int(tp[1]), int(tp[2])))
                )
        for sw_w in timing_rep.get("reconvergent_skew_warnings") or []:
            cp = sw_w.get("converge_pos")
            if cp and len(cp) >= 3:
                pt_sw = (int(cp[0]), int(cp[1]), int(cp[2]))
                sk_v = int(sw_w.get("skew_gt", 0))
                if sk_v > skew_by_pos.get(pt_sw, 0):
                    skew_by_pos[pt_sw] = sk_v
    stats = net_rep.get("stats") or {}
    all_nets = list(net_rep.get("nets") or [])
    cname = str(title or net_rep.get("circuit") or c_dict.get("name") or "Redstone Netlist")

    w = max(480, int(width))
    max_display_nets = 20
    nets = all_nets[:max_display_nets]
    truncated = max(0, len(all_nets) - len(nets))

    header_h = 38.0
    col_hdr_h = 22.0
    footer_h = 32.0
    row_h = max(32.0, min(52.0, (max(240, int(height)) - header_h - col_hdr_h - footer_h - 16.0) / max(1, len(nets))))
    total_h = max(int(height), int(header_h + col_hdr_h + footer_h + 18.0 + len(nets) * row_h))

    pad_l = 16.0
    pad_r = 16.0
    col_gap = 28.0
    inner_w = w - pad_l - pad_r - 2.0 * col_gap
    drv_w = inner_w * 0.27
    net_w = inner_w * 0.44
    snk_w = inner_w * 0.29

    x_drv = pad_l
    x_net = x_drv + drv_w + col_gap
    x_snk = x_net + net_w + col_gap

    def _short_node(d: Dict[str, Any]) -> str:
        pos = d.get("pos") or [0, 0, 0]
        base = f"{d['port']}:{d['type']}" if d.get("port") else str(d.get("type") or "node")
        return f"{base} ({pos[0]},{pos[1]},{pos[2]})"

    elems: List[str] = []
    # Column headers
    cy_hdr = header_h + 15.0
    elems.append(f'<text class="col-h" x="{_fmt_num(x_drv)}" y="{_fmt_num(cy_hdr)}">DRIVERS</text>')
    elems.append(f'<text class="col-h" x="{_fmt_num(x_net)}" y="{_fmt_num(cy_hdr)}">WIRE NETS (ATTENUATION 15..0)</text>')
    elems.append(f'<text class="col-h" x="{_fmt_num(x_snk)}" y="{_fmt_num(cy_hdr)}">SINKS</text>')
    elems.append(
        f'<line class="sep" x1="{_fmt_num(pad_l)}" y1="{_fmt_num(header_h + col_hdr_h)}" '
        f'x2="{_fmt_num(w - pad_r)}" y2="{_fmt_num(header_h + col_hdr_h)}"/>'
    )

    if not nets:
        elems.append(
            f'<text class="t2" x="{_fmt_num(w * 0.5)}" y="{_fmt_num(total_h * 0.5)}" text-anchor="middle">'
            "No redstone electrical nets detected in circuit.</text>"
        )
    else:
        top_y = header_h + col_hdr_h + 8.0
        for idx, n in enumerate(nets):
            ry = top_y + idx * row_h
            box_h = max(22.0, row_h - 8.0)
            mid_y = ry + box_h * 0.5

            drvs = list(n.get("drivers") or [])
            snks = list(n.get("sinks") or [])
            is_dead = bool(n.get("dead_wire"))
            is_undriven = bool(n.get("undriven"))
            wlen = int(n.get("wire_length", 0))
            max_ss = int(n.get("max_signal", 0))
            min_ss = int(n.get("min_signal", 0))
            kind = str(n.get("kind") or "wire")
            nid_s = str(n.get("net_id") or f"net_{idx}")

            # Check if this net lies on the STA critical path or feeds a skewed gate
            drv_pts = [
                (int(d["pos"][0]), int(d["pos"][1]), int(d["pos"][2]))
                for d in drvs
                if isinstance(d, dict) and d.get("pos") and len(d["pos"]) >= 3
            ]
            snk_pts = [
                (int(s["pos"][0]), int(s["pos"][1]), int(s["pos"][2]))
                for s in snks
                if isinstance(s, dict) and s.get("pos") and len(s["pos"]) >= 3
            ]
            is_crit_net = False
            crit_arr_gt: Optional[int] = None
            row_skew_gt = 0
            if timing_rep is not None:
                if nid_s in crit_net_ids:
                    is_crit_net = True
                for dp in drv_pts:
                    for sp in snk_pts:
                        if (dp, sp) in crit_edges_set:
                            is_crit_net = True
                            if sp in crit_arrival_by_pos:
                                crit_arr_gt = crit_arrival_by_pos[sp]
                if is_crit_net and crit_arr_gt is None:
                    arrs = [crit_arrival_by_pos[p] for p in snk_pts + drv_pts if p in crit_arrival_by_pos]
                    if arrs:
                        crit_arr_gt = max(arrs)
                for sp in snk_pts:
                    if sp in skew_by_pos and skew_by_pos[sp] > row_skew_gt:
                        row_skew_gt = skew_by_pos[sp]

            elems.append(f'<g class="net-row{" crit-row" if is_crit_net else ""}" data-net-id="{html.escape(nid_s)}">')

            # Driver box
            drv_txt = _short_node(drvs[0]) if drvs else "UNDRIVEN"
            if len(drvs) > 1:
                drv_txt += f" (+{len(drvs) - 1})"
            drv_cls = "box-warn" if not drvs else ("box-crit" if is_crit_net else "box-drv")
            elems.append(
                f'<rect class="{drv_cls}" x="{_fmt_num(x_drv)}" y="{_fmt_num(ry)}" '
                f'width="{_fmt_num(drv_w)}" height="{_fmt_num(box_h)}"/>'
            )
            elems.append(
                f'<text class="node-lbl" x="{_fmt_num(x_drv + 6)}" y="{_fmt_num(mid_y + 3.5)}">'
                f'{html.escape(drv_txt[:28])}</text>'
            )

            # Trace driver -> net
            tr_col = "#f59e0b" if is_crit_net else (_netlist_ss_color(max_ss) if not is_undriven else "#f59e0b")
            tr_w = "3.0" if is_crit_net else "2"
            elems.append(
                f'<line{" class=\"crit-edge\"" if is_crit_net else ""} x1="{_fmt_num(x_drv + drv_w)}" y1="{_fmt_num(mid_y)}" '
                f'x2="{_fmt_num(x_net)}" y2="{_fmt_num(mid_y)}" stroke="{tr_col}" stroke-width="{tr_w}"/>'
            )

            # Net container box + segmented attenuation strip (15..0)
            net_cls = "box-dead" if is_dead else ("box-crit" if is_crit_net else ("box-warn" if is_undriven else "box-net"))
            elems.append(
                f'<rect class="{net_cls}" x="{_fmt_num(x_net)}" y="{_fmt_num(ry)}" '
                f'width="{_fmt_num(net_w)}" height="{_fmt_num(box_h)}"/>'
            )

            # Draw attenuation segments along bottom strip of net box
            strip_x = x_net + 4.0
            strip_w = max(24.0, net_w - 8.0)
            strip_y = ry + box_h - 6.0
            if kind == "wire" and wlen > 0:
                seg_n = min(max(wlen, 1), 20)
                seg_w = strip_w / float(seg_n)
                for si in range(seg_n):
                    dist_step = int(round((si / float(max(1, seg_n - 1))) * max(0, wlen - 1))) if seg_n > 1 else 0
                    ss_val = 0 if is_undriven else max(0, max_ss - dist_step)
                    scol = "#ef4444" if (is_dead and ss_val == 0 and not is_undriven) else _netlist_ss_color(ss_val)
                    elems.append(
                        f'<rect x="{_fmt_num(strip_x + si * seg_w)}" y="{_fmt_num(strip_y)}" '
                        f'width="{_fmt_num(max(1.0, seg_w - 0.8))}" height="4" fill="{scol}"/>'
                    )
            else:
                elems.append(
                    f'<rect x="{_fmt_num(strip_x)}" y="{_fmt_num(strip_y)}" '
                    f'width="{_fmt_num(strip_w)}" height="4" fill="{("#f59e0b" if is_crit_net else _netlist_ss_color(max_ss))}"/>'
                )

            net_lbl = (
                f"{nid_s} | len={wlen} | SS {max_ss}..{min_ss}"
                if kind == "wire"
                else f"{nid_s} | direct | SS {max_ss}"
            )
            elems.append(
                f'<text class="node-lbl" x="{_fmt_num(x_net + 6)}" y="{_fmt_num(ry + 12.5)}">'
                f'{html.escape(net_lbl)}</text>'
            )
            badge_right = x_net + net_w - 4.0
            if is_dead:
                dead_cnt = len(n.get("dead_positions") or [])
                badge_txt = f"DEAD >15 ({dead_cnt})" if dead_cnt else f"DEAD LEN={wlen}"
                bw = len(badge_txt) * 5.8 + 10.0
                elems.append(
                    f'<rect class="dead-pill" x="{_fmt_num(badge_right - bw)}" y="{_fmt_num(ry + 3)}" '
                    f'width="{_fmt_num(bw)}" height="12"/>'
                )
                elems.append(
                    f'<text class="dead-txt" x="{_fmt_num(badge_right - bw * 0.5)}" y="{_fmt_num(ry + 11.5)}" text-anchor="middle">'
                    f'{html.escape(badge_txt)}</text>'
                )
                badge_right -= bw + 4.0
            elif is_undriven:
                bw = 56.0
                elems.append(
                    f'<rect class="warn-pill" x="{_fmt_num(badge_right - bw)}" y="{_fmt_num(ry + 3)}" '
                    f'width="{_fmt_num(bw)}" height="12"/>'
                )
                elems.append(
                    f'<text class="warn-txt" x="{_fmt_num(badge_right - bw * 0.5)}" y="{_fmt_num(ry + 11.5)}" text-anchor="middle">'
                    "UNDRIVEN</text>"
                )
                badge_right -= bw + 4.0

            if is_crit_net and crit_arr_gt is not None:
                c_txt = f"+{crit_arr_gt} GT"
                cw = max(36.0, len(c_txt) * 5.6 + 8.0)
                elems.append(
                    f'<rect class="sta-pill" x="{_fmt_num(badge_right - cw)}" y="{_fmt_num(ry + 3)}" '
                    f'width="{_fmt_num(cw)}" height="12"/>'
                )
                elems.append(
                    f'<text class="sta-txt" x="{_fmt_num(badge_right - cw * 0.5)}" y="{_fmt_num(ry + 11.5)}" text-anchor="middle">'
                    f'{html.escape(c_txt)}</text>'
                )
                badge_right -= cw + 4.0

            if row_skew_gt > 0:
                sk_txt = f"SKEW +{row_skew_gt} GT"
                sw_b = max(56.0, len(sk_txt) * 5.2 + 8.0)
                elems.append(
                    f'<rect class="skew-pill" x="{_fmt_num(badge_right - sw_b)}" y="{_fmt_num(ry + 3)}" '
                    f'width="{_fmt_num(sw_b)}" height="12"/>'
                )
                elems.append(
                    f'<text class="skew-txt" x="{_fmt_num(badge_right - sw_b * 0.5)}" y="{_fmt_num(ry + 11.5)}" text-anchor="middle">'
                    f'{html.escape(sk_txt)}</text>'
                )

            # Trace net -> sink
            out_col = "#ef4444" if is_dead else ("#f59e0b" if is_crit_net else _netlist_ss_color(min_ss if kind == "wire" else max_ss))
            out_w = "3.0" if is_crit_net else "2"
            dash_attr = ' stroke-dasharray="4 2"' if is_dead else ""
            elems.append(
                f'<line{" class=\"crit-edge\"" if is_crit_net else ""} x1="{_fmt_num(x_net + net_w)}" y1="{_fmt_num(mid_y)}" '
                f'x2="{_fmt_num(x_snk)}" y2="{_fmt_num(mid_y)}" stroke="{out_col}" stroke-width="{out_w}"{dash_attr}/>'
            )

            # Sink box
            snk_txt = _short_node(snks[0]) if snks else "OPEN (fanout 0)"
            if len(snks) > 1:
                snk_txt += f" (+{len(snks) - 1})"
            snk_cls = "box-crit" if (is_crit_net and snks) else ("box-snk" if snks else "box-open")
            elems.append(
                f'<rect class="{snk_cls}" x="{_fmt_num(x_snk)}" y="{_fmt_num(ry)}" '
                f'width="{_fmt_num(snk_w)}" height="{_fmt_num(box_h)}"/>'
            )
            elems.append(
                f'<text class="node-lbl" x="{_fmt_num(x_snk + 6)}" y="{_fmt_num(mid_y + 3.5)}">'
                f'{html.escape(snk_txt[:30])}</text>'
            )
            elems.append("</g>")

        if truncated > 0:
            elems.append(
                f'<text class="t2" x="{_fmt_num(w * 0.5)}" y="{_fmt_num(total_h - footer_h - 4)}" text-anchor="middle">'
                f"... +{truncated} additional net(s) omitted for display clarity</text>"
            )

    # Footer attenuation legend (15..0) + dead wire indicator (zero emojis)
    ly = total_h - 10.0
    leg_elems: List[str] = [
        f'<text class="leg" x="14" y="{_fmt_num(ly)}">SS 15</text>',
    ]
    rx0 = 52.0
    for step_i, ss_v in enumerate(range(15, -1, -1)):
        leg_elems.append(
            f'<rect x="{_fmt_num(rx0 + step_i * 9)}" y="{_fmt_num(ly - 8)}" width="8" height="8" fill="{_netlist_ss_color(ss_v)}"/>'
        )
    leg_elems.append(f'<text class="leg" x="{_fmt_num(rx0 + 16 * 9 + 4)}" y="{_fmt_num(ly)}">0</text>')
    leg_elems.append(
        f'<rect x="228" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#13251f" stroke="#22c55e" stroke-width="1"/>'
        f'<text class="leg" x="242" y="{_fmt_num(ly)}">Driver</text>'
        f'<rect x="294" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#111d2e" stroke="#38bdf8" stroke-width="1"/>'
        f'<text class="leg" x="308" y="{_fmt_num(ly)}">Sink</text>'
        f'<rect x="352" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#2a1215" stroke="#ef4444" stroke-width="1"/>'
        f'<text class="leg" x="366" y="{_fmt_num(ly)}">Dead Wire (&gt;15)</text>'
    )
    if timing_rep is not None:
        leg_elems.append(
            f'<rect x="478" y="{_fmt_num(ly - 8)}" width="9" height="9" fill="#451a03" stroke="#f59e0b" stroke-width="1.4"/>'
            f'<text class="leg" x="492" y="{_fmt_num(ly)}">Critical Path</text>'
        )

    meta_s = (
        f"Nets {int(stats.get('net_count', 0))} | Dust {int(stats.get('total_dust', 0))} | "
        f"MaxLen {int(stats.get('max_wire_length', 0))} | Dead {int(stats.get('dead_wire_count', 0))}"
    )
    if timing_rep is not None:
        meta_s += f" | CritPath {int(timing_rep.get('critical_path_gt', 0))} GT"

    css = (
        ".bg{fill:#0d0f14}.hdr{fill:#131722;stroke:#243044}"
        ".t1{fill:#38bdf8;font:700 12px ui-monospace,monospace;letter-spacing:.04em}"
        ".t2{fill:#94a3b8;font:10px ui-monospace,monospace}"
        ".col-h{fill:#38bdf8;font:700 9.5px ui-monospace,monospace;letter-spacing:.06em}"
        ".sep{stroke:#243044;stroke-width:1}"
        ".box-drv{fill:#11221c;stroke:#22c55e;stroke-width:1.1}"
        ".box-net{fill:#131824;stroke:#38bdf8;stroke-width:1.1}"
        ".box-crit{fill:#261b0c;stroke:#f59e0b;stroke-width:1.7}"
        ".box-dead{fill:#261216;stroke:#ef4444;stroke-width:1.5}"
        ".box-warn{fill:#241c10;stroke:#f59e0b;stroke-width:1.2}"
        ".box-snk{fill:#111d2e;stroke:#38bdf8;stroke-width:1.1}"
        ".box-open{fill:#141821;stroke:#475569;stroke-width:1;stroke-dasharray:3 2}"
        ".node-lbl{fill:#e2e8f0;font:600 9.5px ui-monospace,monospace}"
        ".dead-pill{fill:#dc2626;stroke:#fca5a5;stroke-width:.6}"
        ".dead-txt{fill:#ffffff;font:700 8px ui-monospace,monospace}"
        ".warn-pill{fill:#b45309;stroke:#fcd34d;stroke-width:.6}"
        ".warn-txt{fill:#ffffff;font:700 8px ui-monospace,monospace}"
        ".sta-pill{fill:#451a03;stroke:#f59e0b;stroke-width:.8}"
        ".sta-txt{fill:#fcd34d;font:700 8px ui-monospace,monospace}"
        ".skew-pill{fill:#450a0a;stroke:#ef4444;stroke-width:.8}"
        ".skew-txt{fill:#fca5a5;font:700 7.8px ui-monospace,monospace}"
        ".leg{fill:#94a3b8;font:9.5px ui-monospace,monospace}"
    )

    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {total_h}" width="{w}" height="{total_h}">',
        f"<style>{css}</style>",
        f'<rect class="bg" width="{w}" height="{total_h}"/>',
        f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="34"/>',
        f'<text class="t1" x="12" y="21">REDSTONE NETLIST // {html.escape(cname.upper())}</text>',
        f'<text class="t2" x="{w - 12}" y="21" text-anchor="end">{html.escape(meta_s)}</text>',
        '<g class="netlist-graph">' + "".join(elems) + "</g>",
        '<g class="netlist-legend">' + "".join(leg_elems) + "</g>",
        "</svg>",
    ]
    return "\n".join(parts)


def format_cannon_report(res: Dict[str, Any]) -> str:
    """Format an `optimize_tnt_cannon` result dict as crisp Markdown/ASCII telemetry (zero emojis)."""
    init_d = float(res.get("initial_dist", 0.0))
    best_d = float(res.get("best_dist", 0.0))
    imp = res.get("best_impact_pos") or [0.0, 0.0, 0.0]
    self_dmg = int(res.get("self_damage", 0))
    evals = int(res.get("evaluations", 0))
    exh = bool(res.get("exhaustive_used", False))
    oor = bool(res.get("out_of_reach", False))
    oor_reason = res.get("out_of_reach_reason")
    f_imp = res.get("furthest_impact_pos")
    f_rng = res.get("furthest_range")
    changes = list(res.get("changes") or [])
    shots = list(res.get("shots") or [])

    lines: List[str] = ["### TNT Cannon Ballistic Optimization", ""]
    mode_lbl = "exhaustive" if exh else "hill-climb"
    lines.append(
        f"**Miss Distance:** `{init_d:.2f} b -> {best_d:.2f} b` | "
        f"**Best Impact:** `({float(imp[0]):.2f}, {float(imp[1]):.2f}, {float(imp[2]):.2f})` | "
        f"**Self-Damage:** `{self_dmg}` | **Evaluations:** `{evals}` ({mode_lbl})"
    )
    if f_rng is not None and isinstance(f_imp, (list, tuple)) and len(f_imp) >= 3:
        lines.append(
            f"**Max Observed Range:** `{float(f_rng):.2f} b` at "
            f"`({float(f_imp[0]):.2f}, {float(f_imp[1]):.2f}, {float(f_imp[2]):.2f})`"
        )
    lines.append("")

    if oor:
        reason_txt = str(oor_reason or "Target distance exceeds maximum observed cannon reach.")
        lines.append(f"> **[OUT OF REACH]** {reason_txt}")
        lines.append("")

    lines.append(f"#### Block Changes ({len(changes)})")
    lines.append("")
    if changes:
        lines.append("| Pos (X, Y, Z) | Before | After |")
        lines.append("| --- | --- | --- |")
        for ch in changes:
            cp = ch.get("pos") or [0, 0, 0]
            lines.append(
                f"| `({int(cp[0])}, {int(cp[1])}, {int(cp[2])})` | `{ch.get('before', 'air')}` | `{ch.get('after', 'air')}` |"
            )
    else:
        lines.append("No block changes applied.")
    lines.append("")

    if shots:
        shown = shots[:24]
        lines.append(f"#### Logged Shots ({len(shots)} total, showing {len(shown)})")
        lines.append("")
        lines.append("| Eval | Impact (X, Y, Z) | Miss (b) | Self-Dmg | Accepted |")
        lines.append("| ---: | --- | ---: | ---: | --- |")
        for sh in shown:
            sp = sh.get("impact_pos") or [0.0, 0.0, 0.0]
            acc = "YES" if sh.get("accepted") else "NO"
            lines.append(
                f"| {int(sh.get('evaluation', 0))} | "
                f"`({float(sp[0]):.2f}, {float(sp[1]):.2f}, {float(sp[2]):.2f})` | "
                f"{float(sh.get('miss', 0.0)):.2f} | {int(sh.get('self_damage', 0))} | {acc} |"
            )
        lines.append("")
    return "\n".join(lines)


def format_mace_report(res: Dict[str, Any]) -> str:
    """Format an `optimize_mace_loadout` result dict as crisp Markdown/ASCII telemetry (zero emojis)."""
    hp = float(res.get("target_health", 20.0))
    armor = float(res.get("armor", 20.0))
    tough = float(res.get("toughness", 12.0))
    prot = int(res.get("protection_points", res.get("protection", 16)))
    crit = bool(res.get("critical", True))
    max_h = int(res.get("max_height", 64))
    best_choice = str(res.get("best_choice") or "none")
    best_h = res.get("best_min_one_shot_height")
    loadouts = list(res.get("loadouts") or [])
    curve = list(res.get("damage_curve") or [])

    lines: List[str] = ["### Mace Enchantment Loadout Analysis", ""]
    lines.append(
        f"**Target:** `{hp:.1f} HP` | **Armor:** `{armor:.1f}` | **Toughness:** `{tough:.1f}` | "
        f"**Protection:** `{prot}` | **Crit:** `{'YES' if crit else 'NO'}` | **Max Height:** `{max_h} b`"
    )
    h_txt = f"`{int(best_h)} blocks`" if best_h is not None else f"`N/A (>{max_h} blocks)`"
    lines.append(f"**Recommended Loadout:** `{best_choice}` | **Min 1-Shot Height:** {h_txt}")
    lines.append("")

    if loadouts:
        lines.append("#### Survival Loadout Comparison")
        lines.append("")
        lines.append("| Loadout | Density | Breach | Min 1-Shot H | Fall Dist | Dmg @ Min H | Dmg @ Max H |")
        lines.append("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
        for lo in loadouts:
            mh = lo.get("min_one_shot_height")
            fd = lo.get("min_one_shot_fall_distance")
            dm = lo.get("damage_at_min_height")
            mh_s = f"{int(mh)} b" if mh is not None else "--"
            fd_s = f"{float(fd):.2f}" if fd is not None else "--"
            dm_s = f"{float(dm):.2f}" if dm is not None else "--"
            lines.append(
                f"| `{lo.get('name', '?')}` | {int(lo.get('density_level', 0))} | {int(lo.get('breach_level', 0))} | "
                f"{mh_s} | {fd_s} | {dm_s} | {float(lo.get('damage_at_max_height', 0.0)):.2f} |"
            )
        lines.append("")

    if curve:
        n_c = len(curve)
        sample_idxs = sorted(set([0, n_c - 1] + [int(round(i * (n_c - 1) / 5)) for i in range(6)]))
        if best_h is not None:
            for ci, pt in enumerate(curve):
                if int(pt.get("height", -1)) == int(best_h):
                    if ci not in sample_idxs:
                        sample_idxs.append(ci)
                    break
            sample_idxs.sort()
        lines.append("#### Damage Curve Samples")
        lines.append("")
        lines.append("| Height (b) | Fall Dist | None | Breach IV | Density V | Best Dmg |")
        lines.append("| ---: | ---: | ---: | ---: | ---: | ---: |")
        for ci in sample_idxs:
            pt = curve[ci]
            lines.append(
                f"| {int(pt.get('height', 0))} | {float(pt.get('airborne_fall_distance', 0.0)):.2f} | "
                f"{float(pt.get('none', 0.0)):.2f} | {float(pt.get('breach_4', 0.0)):.2f} | "
                f"{float(pt.get('density_5', 0.0)):.2f} | {float(pt.get('best_damage', 0.0)):.2f} |"
            )
        lines.append("")
    return "\n".join(lines)


def _render_cannon_svg(res: Dict[str, Any], width: int = 1040, height: int = 290) -> str:
    """Flat-CAD dual-panel SVG: XZ impact scatter + miss-distance convergence sparkline (zero emojis)."""
    w = max(640, int(width))
    h = max(220, int(height))
    shots = list(res.get("shots") or [])
    best_imp = res.get("best_impact_pos") or [0.0, 0.0, 0.0]
    furthest_imp = res.get("furthest_impact_pos")
    best_dist = float(res.get("best_dist", 0.0))
    init_dist = float(res.get("initial_dist", best_dist))
    oor = bool(res.get("out_of_reach", False))

    pad_t = 44
    pad_b = 30
    gap = 24
    panel_w = (w - 36 - gap) // 2
    p1_x0, p1_y0 = 18, pad_t
    p2_x0, p2_y0 = p1_x0 + panel_w + gap, pad_t
    ph = h - pad_t - pad_b

    # Left panel: XZ impact scatter
    pts_xz: List[Tuple[float, float]] = [(float(best_imp[0]), float(best_imp[2]))]
    if isinstance(furthest_imp, (list, tuple)) and len(furthest_imp) >= 3:
        pts_xz.append((float(furthest_imp[0]), float(furthest_imp[2])))
    for sh in shots:
        sp = sh.get("impact_pos")
        if isinstance(sp, (list, tuple)) and len(sp) >= 3:
            pts_xz.append((float(sp[0]), float(sp[2])))
    xs = [p[0] for p in pts_xz] or [0.0, 1.0]
    zs = [p[1] for p in pts_xz] or [0.0, 1.0]
    min_x, max_x = min(xs), max(xs)
    min_z, max_z = min(zs), max(zs)
    span_x = max(2.0, max_x - min_x)
    span_z = max(2.0, max_z - min_z)
    pad_in = 28

    def _sx(vx: float) -> float:
        return p1_x0 + pad_in + ((vx - min_x) / span_x) * (panel_w - 2 * pad_in)

    def _sz(vz: float) -> float:
        return p1_y0 + pad_in + ((vz - min_z) / span_z) * (ph - 2 * pad_in)

    left_elems: List[str] = [
        f'<rect class="pane" x="{p1_x0}" y="{p1_y0}" width="{panel_w}" height="{ph}"/>',
        f'<text class="sub" x="{p1_x0 + 10}" y="{p1_y0 + 16}">XZ IMPACT SCATTER ({len(shots)} SHOT(S))</text>',
    ]
    for g_i in range(1, 4):
        gy = p1_y0 + (ph * g_i / 4.0)
        gx = p1_x0 + (panel_w * g_i / 4.0)
        left_elems.append(f'<line class="grid" x1="{p1_x0}" y1="{gy:.1f}" x2="{p1_x0 + panel_w}" y2="{gy:.1f}"/>')
        left_elems.append(f'<line class="grid" x1="{gx:.1f}" y1="{p1_y0}" x2="{gx:.1f}" y2="{p1_y0 + ph}"/>')
    for sh in shots:
        sp = sh.get("impact_pos")
        if isinstance(sp, (list, tuple)) and len(sp) >= 3:
            cx, cy = _sx(float(sp[0])), _sz(float(sp[2]))
            cls = "dot-acc" if sh.get("accepted") else "dot-rej"
            r = "4.0" if sh.get("accepted") else "2.5"
            left_elems.append(f'<circle class="{cls}" cx="{cx:.1f}" cy="{cy:.1f}" r="{r}"/>')
    if isinstance(furthest_imp, (list, tuple)) and len(furthest_imp) >= 3:
        fx, fz = _sx(float(furthest_imp[0])), _sz(float(furthest_imp[2]))
        left_elems.append(f'<circle class="dot-far" cx="{fx:.1f}" cy="{fz:.1f}" r="6.5"/>')
    bx, bz = _sx(float(best_imp[0])), _sz(float(best_imp[2]))
    left_elems.append(f'<line class="xhair" x1="{bx - 8:.1f}" y1="{bz:.1f}" x2="{bx + 8:.1f}" y2="{bz:.1f}"/>')
    left_elems.append(f'<line class="xhair" x1="{bx:.1f}" y1="{bz - 8:.1f}" x2="{bx:.1f}" y2="{bz + 8:.1f}"/>')
    left_elems.append(f'<circle class="dot-best" cx="{bx:.1f}" cy="{bz:.1f}" r="4.5"/>')
    left_elems.append(
        f'<text class="axis" x="{p1_x0 + 10}" y="{p1_y0 + ph - 8}">X: {min_x:.1f}..{max_x:.1f} | Z: {min_z:.1f}..{max_z:.1f}</text>'
    )

    # Right panel: Convergence sparkline (evaluation vs miss distance)
    right_elems: List[str] = [
        f'<rect class="pane" x="{p2_x0}" y="{p2_y0}" width="{panel_w}" height="{ph}"/>',
        f'<text class="sub" x="{p2_x0 + 10}" y="{p2_y0 + 16}">MISS DISTANCE CONVERGENCE (BLOCKS)</text>',
    ]
    if shots:
        evs = [int(sh.get("evaluation", idx + 1)) for idx, sh in enumerate(shots)]
        misses = [float(sh.get("miss", 0.0)) for sh in shots]
    else:
        evs = [0, max(1, int(res.get("evaluations", 1)))]
        misses = [init_dist, best_dist]
    ev_min, ev_max = min(evs), max(evs)
    ev_span = max(1, ev_max - ev_min)
    m_max = max(max(misses) if misses else 1.0, init_dist, best_dist, 1.0)
    pad_l, pad_r, pad_pt, pad_pb = 44, 16, 26, 24

    def _cx(ev_v: int) -> float:
        return p2_x0 + pad_l + ((ev_v - ev_min) / ev_span) * (panel_w - pad_l - pad_r)

    def _cy(mv: float) -> float:
        return p2_y0 + pad_pt + (1.0 - max(0.0, min(1.0, mv / m_max))) * (ph - pad_pt - pad_pb)

    for g_i in range(5):
        fv = m_max * (1.0 - g_i / 4.0)
        gy = _cy(fv)
        right_elems.append(f'<line class="grid" x1="{p2_x0 + pad_l}" y1="{gy:.1f}" x2="{p2_x0 + panel_w - pad_r}" y2="{gy:.1f}"/>')
        right_elems.append(f'<text class="axis" x="{p2_x0 + pad_l - 6}" y="{gy + 3:.1f}" text-anchor="end">{fv:.1f}</text>')

    best_y = _cy(best_dist)
    right_elems.append(
        f'<line class="ref-best" x1="{p2_x0 + pad_l}" y1="{best_y:.1f}" x2="{p2_x0 + panel_w - pad_r}" y2="{best_y:.1f}"/>'
    )
    poly_pts = " ".join(f"{_cx(e):.1f},{_cy(m):.1f}" for e, m in zip(evs, misses))
    right_elems.append(f'<polyline class="spark" points="{poly_pts}"/>')
    for idx, (e, m) in enumerate(zip(evs, misses)):
        is_acc = bool(shots[idx].get("accepted")) if idx < len(shots) else (idx == len(evs) - 1)
        if is_acc:
            right_elems.append(f'<circle class="dot-best" cx="{_cx(e):.1f}" cy="{_cy(m):.1f}" r="3.4"/>')
    right_elems.append(
        f'<text class="axis" x="{p2_x0 + pad_l}" y="{p2_y0 + ph - 6}">Eval {ev_min}..{ev_max} | Best {best_dist:.2f} b</text>'
    )

    badge_txt = "OUT OF REACH" if oor else f"BEST MISS {best_dist:.2f} B"
    css = (
        ".bg{fill:#070b14}.hdr{fill:#111827;stroke:#253247;stroke-width:1}"
        ".t1{fill:#38bdf8;font:700 11.5px ui-monospace,monospace}"
        ".t2{fill:#cbd5e1;font:700 10.5px ui-monospace,monospace}"
        ".pane{fill:#0d1422;stroke:#253247;stroke-width:1}"
        ".sub{fill:#94a3b8;font:700 9.5px ui-monospace,monospace}"
        ".axis{fill:#8fa1ba;font:9px ui-monospace,monospace}"
        ".grid{stroke:#1e293b;stroke-width:.8}"
        ".spark{fill:none;stroke:#38bdf8;stroke-width:1.8}"
        ".ref-best{stroke:#22c55e;stroke-width:1;stroke-dasharray:4 3}"
        ".dot-rej{fill:#475569}.dot-acc{fill:#38bdf8}.dot-best{fill:#22c55e;stroke:#052e16;stroke-width:1}"
        ".dot-far{fill:none;stroke:#f59e0b;stroke-width:1.6}.xhair{stroke:#22c55e;stroke-width:1.2}"
    )
    return "\n".join(
        [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
            f"<style>{css}</style>",
            f'<rect class="bg" width="{w}" height="{h}"/>',
            f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="32"/>',
            '<text class="t1" x="12" y="20">TNT CANNON BALLISTIC TELEMETRY</text>',
            f'<text class="t2" x="{w - 12}" y="20" text-anchor="end">{html.escape(badge_txt)}</text>',
            "".join(left_elems),
            "".join(right_elems),
            "</svg>",
        ]
    )


def _render_mace_curve_svg(res: Dict[str, Any], width: int = 1040, height: int = 310) -> str:
    """Flat-CAD SVG plotting Mace damage-vs-drop-height curves and 1-shot threshold (zero emojis)."""
    w = max(640, int(width))
    h = max(240, int(height))
    curve = list(res.get("damage_curve") or [])
    hp = max(1.0, float(res.get("target_health", 20.0)))
    best_h = res.get("best_min_one_shot_height")
    best_choice = str(res.get("best_choice") or "none")

    pad_l, pad_r, pad_t, pad_b = 58, 22, 46, 36
    pw = w - pad_l - pad_r
    ph = h - pad_t - pad_b

    heights = [int(pt.get("height", i + 2)) for i, pt in enumerate(curve)] if curve else [2, int(res.get("max_height", 64))]
    h_min, h_max = min(heights), max(heights)
    h_span = max(1, h_max - h_min)
    max_dmg = max(
        [hp * 1.25] + [float(pt.get("best_damage", 0.0)) for pt in curve]
    )
    max_dmg = max(max_dmg, 10.0)

    def _px(hv: float) -> float:
        return pad_l + ((hv - h_min) / h_span) * pw

    def _py(dv: float) -> float:
        return pad_t + (1.0 - max(0.0, min(1.0, dv / max_dmg))) * ph

    elems: List[str] = [f'<rect class="pane" x="{pad_l}" y="{pad_t}" width="{pw}" height="{ph}"/>']
    for g_i in range(6):
        dv = max_dmg * (1.0 - g_i / 5.0)
        gy = _py(dv)
        elems.append(f'<line class="grid" x1="{pad_l}" y1="{gy:.1f}" x2="{pad_l + pw}" y2="{gy:.1f}"/>')
        elems.append(f'<text class="axis" x="{pad_l - 8}" y="{gy + 3:.1f}" text-anchor="end">{dv:.1f}</text>')
    for g_i in range(7):
        hv = h_min + h_span * (g_i / 6.0)
        gx = _px(hv)
        elems.append(f'<line class="grid" x1="{gx:.1f}" y1="{pad_t}" x2="{gx:.1f}" y2="{pad_t + ph}"/>')
        elems.append(f'<text class="axis" x="{gx:.1f}" y="{pad_t + ph + 16}" text-anchor="middle">{int(round(hv))}b</text>')

    # 1-shot threshold line
    ty = _py(hp)
    elems.append(f'<line class="thresh" x1="{pad_l}" y1="{ty:.1f}" x2="{pad_l + pw}" y2="{ty:.1f}"/>')
    elems.append(
        f'<text class="thresh-lbl" x="{pad_l + pw - 6}" y="{max(pad_t + 12, ty - 5):.1f}" text-anchor="end">1-SHOT THRESHOLD ({hp:.1f} HP)</text>'
    )

    series = (
        ("none", "curve-none", "Unenchanted"),
        ("breach_4", "curve-breach", "Breach IV"),
        ("density_5", "curve-density", "Density V"),
        ("best_damage", "curve-best", "Best Envelope"),
    )
    if curve:
        for key, cls, _lbl in series:
            pts = " ".join(f"{_px(int(pt.get('height', 0))):.1f},{_py(float(pt.get(key, 0.0))):.1f}" for pt in curve)
            elems.append(f'<polyline class="{cls}" points="{pts}"/>')

    if best_h is not None and h_min <= int(best_h) <= h_max:
        mx = _px(int(best_h))
        elems.append(f'<line class="marker-v" x1="{mx:.1f}" y1="{pad_t}" x2="{mx:.1f}" y2="{pad_t + ph}"/>')
        elems.append(f'<circle class="marker-dot" cx="{mx:.1f}" cy="{ty:.1f}" r="5"/>')
        elems.append(
            f'<text class="marker-lbl" x="{min(pad_l + pw - 110, mx + 8):.1f}" y="{pad_t + 16}">1-SHOT @ H={int(best_h)}b ({html.escape(best_choice)})</text>'
        )

    # Legend
    lx = pad_l + 10
    ly = pad_t + 14
    for idx, (_key, cls, lbl) in enumerate(series):
        ox = lx + idx * 126
        elems.append(f'<line class="{cls}" x1="{ox}" y1="{ly}" x2="{ox + 18}" y2="{ly}"/>')
        elems.append(f'<text class="leg" x="{ox + 24}" y="{ly + 3}">{lbl}</text>')

    css = (
        ".bg{fill:#070b14}.hdr{fill:#111827;stroke:#253247;stroke-width:1}"
        ".t1{fill:#38bdf8;font:700 11.5px ui-monospace,monospace}"
        ".t2{fill:#cbd5e1;font:700 10.5px ui-monospace,monospace}"
        ".pane{fill:#0d1422;stroke:#253247;stroke-width:1}"
        ".axis{fill:#8fa1ba;font:9.5px ui-monospace,monospace}"
        ".leg{fill:#cbd5e1;font:9.5px ui-monospace,monospace}"
        ".grid{stroke:#1e293b;stroke-width:.8}"
        ".thresh{stroke:#ef4444;stroke-width:1.4;stroke-dasharray:6 4}"
        ".thresh-lbl{fill:#fca5a5;font:700 9.5px ui-monospace,monospace}"
        ".curve-none{fill:none;stroke:#94a3b8;stroke-width:1.4}"
        ".curve-breach{fill:none;stroke:#f59e0b;stroke-width:1.8}"
        ".curve-density{fill:none;stroke:#38bdf8;stroke-width:1.8}"
        ".curve-best{fill:none;stroke:#22c55e;stroke-width:2.3}"
        ".marker-v{stroke:#22c55e;stroke-width:1.1;stroke-dasharray:3 3}"
        ".marker-dot{fill:#22c55e;stroke:#052e16;stroke-width:1.4}"
        ".marker-lbl{fill:#86efac;font:700 9.5px ui-monospace,monospace}"
    )
    meta_txt = f"BEST: {best_choice} | MIN H: {best_h if best_h is not None else 'N/A'}"
    return "\n".join(
        [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
            f"<style>{css}</style>",
            f'<rect class="bg" width="{w}" height="{h}"/>',
            f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="32"/>',
            '<text class="t1" x="12" y="20">MACE DAMAGE VS DROP HEIGHT CURVE</text>',
            f'<text class="t2" x="{w - 12}" y="20" text-anchor="end">{html.escape(meta_txt)}</text>',
            "".join(elems),
            "</svg>",
        ]
    )


def _render_world_opt_sparkline_svg(res: Dict[str, Any], width: int = 1040, height: int = 230) -> str:
    """Flat-CAD SVG sparkline of World-Logic optimization history checkpoints (zero emojis)."""
    w = max(640, int(width))
    h = max(180, int(height))
    hist = list(res.get("history") or [])
    obj = str(res.get("objective") or "spawn_proof")
    pad_l, pad_r, pad_t, pad_b = 58, 22, 42, 32
    pw = w - pad_l - pad_r
    ph = h - pad_t - pad_b

    if hist:
        evs = [int(pt.get("evaluation", i)) for i, pt in enumerate(hist)]
        vals = [float(pt.get("metric", pt.get("score", 0.0))) for pt in hist]
    else:
        evs = [0, max(1, int(res.get("evaluations", 1)))]
        vals = [0.0, 0.0]
    ev_min, ev_max = min(evs), max(evs)
    ev_span = max(1, ev_max - ev_min)
    v_min, v_max = min(vals), max(vals)
    v_span = max(1e-6, v_max - v_min) if v_max > v_min else 1.0

    def _px(e: int) -> float:
        return pad_l + ((e - ev_min) / ev_span) * pw

    def _py(v: float) -> float:
        return pad_t + (1.0 - ((v - v_min) / v_span)) * ph

    elems: List[str] = [f'<rect class="pane" x="{pad_l}" y="{pad_t}" width="{pw}" height="{ph}"/>']
    for g_i in range(5):
        v = v_min + v_span * (1.0 - g_i / 4.0)
        gy = _py(v)
        elems.append(f'<line class="grid" x1="{pad_l}" y1="{gy:.1f}" x2="{pad_l + pw}" y2="{gy:.1f}"/>')
        elems.append(f'<text class="axis" x="{pad_l - 8}" y="{gy + 3:.1f}" text-anchor="end">{v:.1f}</text>')
    poly = " ".join(f"{_px(e):.1f},{_py(v):.1f}" for e, v in zip(evs, vals))
    elems.append(f'<polyline class="spark" points="{poly}"/>')
    for e, v in zip(evs, vals):
        elems.append(f'<circle class="pt" cx="{_px(e):.1f}" cy="{_py(v):.1f}" r="3.4"/>')
    elems.append(
        f'<text class="axis" x="{pad_l}" y="{pad_t + ph + 18}">Evaluations {ev_min}..{ev_max} ({len(hist)} checkpoint(s))</text>'
    )

    css = (
        ".bg{fill:#070b14}.hdr{fill:#111827;stroke:#253247;stroke-width:1}"
        ".t1{fill:#38bdf8;font:700 11.5px ui-monospace,monospace}"
        ".t2{fill:#cbd5e1;font:700 10.5px ui-monospace,monospace}"
        ".pane{fill:#0d1422;stroke:#253247;stroke-width:1}"
        ".axis{fill:#8fa1ba;font:9.5px ui-monospace,monospace}"
        ".grid{stroke:#1e293b;stroke-width:.8}"
        ".spark{fill:none;stroke:#22c55e;stroke-width:2}"
        ".pt{fill:#38bdf8;stroke:#082f49;stroke-width:1}"
    )
    return "\n".join(
        [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">',
            f"<style>{css}</style>",
            f'<rect class="bg" width="{w}" height="{h}"/>',
            f'<rect class="hdr" x="0.5" y="0.5" width="{w - 1}" height="32"/>',
            f'<text class="t1" x="12" y="20">WORLD-LOGIC OPTIMIZATION CONVERGENCE // {html.escape(obj.upper())}</text>',
            f'<text class="t2" x="{w - 12}" y="20" text-anchor="end">EVALS {int(res.get("evaluations", 0))} | DELTA {int(res.get("blocks_changed", 0))} BLOCKS</text>',
            "".join(elems),
            "</svg>",
        ]
    )


def render_html_report(
    circuit: Any,
    *,
    engine: Optional[Any] = None,
    version: str = "java_1_21_4",
    spec: Optional[str] = None,
    ticks: int = 20,
    actions: Optional[List[Dict[str, Any]]] = None,
    versions: Any = "all",
    include_world_logic: bool = False,
    title: Optional[str] = None,
    circuit_b: Optional[Any] = None,
    power_heatmap: bool = False,
    bookmarks: Optional[List[Dict[str, Any]]] = None,
    delay_matrix: Optional[Dict[str, Any]] = None,
    include_delay_matrix: bool = False,
    delay_matrix_max_inputs: int = 6,
    trace_events: Optional[Any] = None,
    include_footprint: bool = True,
    world_seed: int = 0,
    chunk_grid: bool = False,
    cannon_result: Optional[Dict[str, Any]] = None,
    mace_result: Optional[Dict[str, Any]] = None,
    world_opt_result: Optional[Dict[str, Any]] = None,
) -> str:
    """Render a standalone, 100% offline, self-contained flat-CAD HTML engineering report.

    Zero external URLs/fonts/CDNs (`http://`/`https://` absent), zero emojis, dark/light theme toggle,
    `@media print` pagination, embedding:
      1. Engineering Title Block (bounds, volume, counts, ports, UTC timestamp)
      2. 6-View Orthographic & Isometric Blueprint SVG (`render_six_view_svg`) + optional Power Heatmap tab
         + Interactive Offline Y-Layer Slicer (`<input type="range">` toggling embedded `<g data-layer-y="...">` SVG groups)
      3. 2D EDA Redstone Wiring Schematic SVG (`render_wiring_schematic_svg`)
      4. Survival BOM & Y-Layer Breakdown Table (`circuit_bom`, Total/By-Layer tabs, inline Copy CSV) + Entity Roster
      5. Logic-Analyzer Timing Waveform SVG (`render_waveform_svg` with optional `bookmarks`) + offline Download .vcd button + P0-P5 Sub-Tick Phase Summary SVG
      6. 12-Version Compatibility & DRC/Lint Matrix + optional World-Logic & Beacon/Conduit summary
      7. Optional A/B Schematic & BOM Diff (`circuit_b` -> `render_diff_svg` + `diff_bom` + copyable `.mcfunction` patch)
      8. Optional Truth-Table & Propagation-Delay Matrix (`delay_matrix` or `include_delay_matrix=True` for `<= delay_matrix_max_inputs`, default 6)
      9. Chunk Footprint & Redstone Netlist (`include_footprint=True`: chunk span, boundary crossings, slime-chunk status, net/dead-wire table)
    """
    from .dsl import (
        analyze_redstone_nets,
        analyze_timing_paths,
        check_piston_push_chains,
        circuit_bom,
        circuit_footprint,
        detect_combinational_loops,
        diff_bom,
        diff_mcfunction_patch,
        export_vcd,
        measure_propagation_matrix,
    )

    c_dict = circuit.to_dict() if hasattr(circuit, "to_dict") and callable(circuit.to_dict) else dict(circuit or {})
    eff_ver = str(version or c_dict.get("version") or "java_1_21_4")
    c_render = dict(c_dict)
    c_render["version"] = eff_ver
    report_title = str(title or c_dict.get("name") or "RSEngineMC Circuit")

    blocks = list(c_dict.get("blocks") or [])
    entities = list(c_dict.get("entities") or [])
    in_ports = [p for p in (c_dict.get("inputs") or []) if isinstance(p, dict)]
    out_ports = [p for p in (c_dict.get("outputs") or []) if isinstance(p, dict)]

    if blocks:
        xs = [int(b["pos"][0]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
        ys = [int(b["pos"][1]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
        zs = [int(b["pos"][2]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
        span_x = (max(xs) - min(xs) + 1) if xs else 0
        span_y = (max(ys) - min(ys) + 1) if ys else 0
        span_z = (max(zs) - min(zs) + 1) if zs else 0
        min_y_val = min(ys) if ys else 0
        max_y_val = max(ys) if ys else 0
        unique_ys = sorted(set(ys))
    else:
        span_x = span_y = span_z = 0
        min_y_val = max_y_val = 0
        unique_ys = []
    volume = span_x * span_y * span_z
    ts_utc = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")

    world_rep: Optional[Dict[str, Any]] = None
    bc_rep: Optional[Dict[str, Any]] = None
    if engine is not None and include_world_logic:
        try:
            world_rep = engine.analyze_world_logic(c_render, version=eff_ver)
            bc_rep = engine.analyze_beacons_conduits(c_render, version=eff_ver)
        except Exception:
            world_rep = None
            bc_rep = None

    six_view_svg = render_six_view_svg(
        c_render,
        world_report=world_rep,
        width=1140,
        height=700,
        title=report_title,
        chunk_grid=bool(chunk_grid),
    )
    six_view_heatmap_svg: Optional[str] = None
    if power_heatmap:
        six_view_heatmap_svg = render_six_view_svg(
            c_render,
            world_report=world_rep,
            power_heatmap=True,
            width=1140,
            height=700,
            title=f"{report_title} (Power Heatmap)",
            chunk_grid=bool(chunk_grid),
        )
    sta_rep = analyze_timing_paths(c_dict)
    loops_rep = detect_combinational_loops(c_dict)
    push_rep = check_piston_push_chains(c_dict)

    wiring_svg = render_wiring_schematic_svg(
        c_render,
        width=1060,
        height=520,
        title=report_title,
        show_coords=True,
        timing=sta_rep,
    )

    bom = circuit_bom(c_dict, by_layer=True)
    csv_buf = io.StringIO()
    csv_writer = csv.writer(csv_buf)
    csv_writer.writerow(["category", "item", "count", "max_stack", "stacks", "formatted"])
    for r in bom.get("items") or []:
        csv_writer.writerow(["block", r["item"], r["count"], r["max_stack"], r["stacks"], r["formatted"]])
    for r in bom.get("container_items") or []:
        csv_writer.writerow(["container_cargo", r["item"], r["count"], r["max_stack"], r["stacks"], r["formatted"]])
    bom_csv_json = json.dumps(csv_buf.getvalue()).replace("</", "<\\/")

    wf_data = _report_collect_waveform(
        c_render,
        engine=engine,
        version=eff_ver,
        ticks=int(ticks),
        actions=actions,
    )
    wf_svg: Optional[str] = None
    if wf_data is not None:
        wf_svg = render_waveform_svg(
            wf_data,
            width=1060,
            row_height=28,
            title=f"{report_title} Timing Waveform",
            bookmarks=bookmarks,
        )

    ver_rows: List[Dict[str, Any]] = []
    drc_rep: Optional[Dict[str, Any]] = None
    portability_findings = _report_static_portability_checks(c_dict)
    if engine is not None:
        ver_rows, drc_rep = _report_run_version_matrix(
            c_render,
            engine=engine,
            baseline_version=eff_ver,
            versions=versions,
            spec=spec,
            ticks=int(ticks),
            actions=actions,
        )

    if drc_rep is not None:
        drc_ok = bool(drc_rep.get("valid", True))
        spec_ok = all(r["spec_verified"] is not False for r in ver_rows) if spec else True
        if drc_ok and spec_ok:
            hdr_badge_cls, hdr_badge_txt = "badge-ok", "DRC PASS" + (" / SPEC PASS" if spec else "")
        else:
            hdr_badge_cls, hdr_badge_txt = "badge-fail", "CHECK ISSUES"
    else:
        hdr_badge_cls, hdr_badge_txt = "badge-neutral", "STATIC SNAPSHOT"

    in_names_s = ", ".join(str(p.get("name", "?")) for p in in_ports) or "none"
    out_names_s = ", ".join(str(p.get("name", "?")) for p in out_ports) or "none"

    bom_total_rows_html: List[str] = []
    for r in bom.get("items") or []:
        bom_total_rows_html.append(
            f'<tr data-item="{html.escape(str(r["item"]).lower())}">'
            f"<td><code>{html.escape(str(r['item']))}</code></td>"
            f'<td class="num">{int(r["count"])}</td>'
            f'<td class="num">{int(r["max_stack"])}</td>'
            f'<td class="num">{int(r["stacks"])}</td>'
            f'<td class="mono">{html.escape(str(r["formatted"]))}</td>'
            "</tr>"
        )
    if not bom_total_rows_html:
        bom_total_rows_html.append('<tr><td colspan="5" class="muted">No blocks in circuit.</td></tr>')

    bom_cargo_rows_html: List[str] = []
    for r in bom.get("container_items") or []:
        bom_cargo_rows_html.append(
            f'<tr data-item="{html.escape(str(r["item"]).lower())}">'
            f"<td><code>{html.escape(str(r['item']))}</code></td>"
            f'<td class="num">{int(r["count"])}</td>'
            f'<td class="num">{int(r["max_stack"])}</td>'
            f'<td class="num">{int(r["stacks"])}</td>'
            f'<td class="mono">{html.escape(str(r["formatted"]))}</td>'
            "</tr>"
        )

    bom_layer_rows_html: List[str] = []
    bom_layer_options_html: List[str] = ['<option value="all">All Y Layers</option>']
    for lay in bom.get("layers") or []:
        ly_i = int(lay["y"])
        mat_summary = ", ".join(f"{it['item']} x{it['count']}" for it in (lay.get("items") or []))
        bom_layer_options_html.append(f'<option value="{ly_i}">Y={ly_i} ({int(lay["total_blocks"])} blocks)</option>')
        bom_layer_rows_html.append(
            f'<tr data-y="{ly_i}" data-item="{html.escape(mat_summary.lower())}">'
            f'<td class="mono">Y={ly_i}</td>'
            f'<td class="num">{int(lay["total_blocks"])}</td>'
            f'<td class="num">{int(lay["total_stacks"])}</td>'
            f'<td class="mono">{html.escape(mat_summary)}</td>'
            "</tr>"
        )
    if not bom_layer_rows_html:
        bom_layer_rows_html.append('<tr><td colspan="4" class="muted">No Y layers.</td></tr>')

    entity_roster_html = ""
    if entities:
        ent_rows: List[str] = []
        for e_idx, e in enumerate(entities):
            if not isinstance(e, dict):
                continue
            et = str(e.get("type") or "entity")
            kind_lbl = f"mob:{e.get('mob')}" if et == "mob" and e.get("mob") else et
            ep = e.get("pos") or [0.0, 0.0, 0.0]
            pos_txt = f"({float(ep[0]):.2f}, {float(ep[1]):.2f}, {float(ep[2]):.2f})" if len(ep) >= 3 else "--"
            ev = e.get("vel") or [0.0, 0.0, 0.0]
            vel_txt = f"({float(ev[0]):.2f}, {float(ev[1]):.2f}, {float(ev[2]):.2f})" if len(ev) >= 3 else "--"
            attrs: List[str] = []
            for ak in (
                "custom_name", "health", "variant", "mooshroom_brown", "villager_profession", "profession",
                "helmet", "helmet_durability", "glowing", "glowing_ticks", "potion_effect", "potion",
                "warden_anger", "wither_invuln_ticks", "crackiness", "guardian_beam_ticks",
                "is_immune_to_zombification", "charged", "powered", "sheared", "baby", "no_ai",
                "item", "block", "wood", "flight_duration",
                "allay_dancing", "parrot_tamed", "parrot_dancing", "parrot_mimic_kind",
                "axolotl_variant", "rabbit_variant", "shield_raised_ticks", "shield_disabled_ticks",
                "arrow_piercing", "arrow_is_spectral", "trident_impaling", "trident_loyalty", "trident_channeling",
                "tamed", "saddled", "has_chest", "horse_variant", "horse_armor", "horse_jump_strength", "horse_speed",
                "camel_sitting", "camel_dash_cooldown", "pet_sitting", "owner_offline", "passenger", "passenger2", "tadpole_age", "frog_variant",
                "trader_despawn_ticks", "drinking_item", "invisibility_ticks", "vindicator_johnny", "door_break_ticks",
                "fishing_lure", "fishing_luck", "fishing_open_water", "fishing_wait_ticks", "fishing_hook_ticks",
                "fishing_bite_ticks",
            ):
                av = e.get(ak)
                if av is not None and av is not False and av != "":
                    attrs.append(f"{ak}={av}")
            if isinstance(e.get("items"), list) and e["items"]:
                attrs.append(f"items={len(e['items'])}")
            chest = e.get("mob_inventory")
            if isinstance(chest, dict) and chest.get("slots"):
                attrs.append(f"chest_slots={len(chest['slots'])}/15")
            attr_s = ", ".join(attrs) if attrs else "--"
            ent_rows.append(
                "<tr>"
                f'<td class="num">{e_idx + 1}</td>'
                f'<td><code>{html.escape(kind_lbl)}</code></td>'
                f'<td class="mono">{html.escape(pos_txt)}</td>'
                f'<td class="mono">{html.escape(vel_txt)}</td>'
                f'<td class="mono">{html.escape(attr_s)}</td>'
                "</tr>"
            )
        if ent_rows:
            entity_roster_html = (
                '<div class="sub-block" id="entity-roster">'
                f'<div class="sub-title">Entity Roster ({len(ent_rows)} entities)</div>'
                '<table class="cad-table compact"><thead><tr>'
                '<th class="num">#</th><th>Type / Mob</th><th>Position (X, Y, Z)</th>'
                '<th>Velocity</th><th>Metadata</th></tr></thead>'
                f'<tbody>{"".join(ent_rows)}</tbody></table></div>'
            )

    diff_section_html = ""
    diff_patch_json = '""'
    if circuit_b is not None:
        cb_dict = circuit_b.to_dict() if hasattr(circuit_b, "to_dict") and callable(circuit_b.to_dict) else dict(circuit_b or {})
        name_b = str(cb_dict.get("name") or "circuit_b")
        ab_diff_svg = render_diff_svg(
            c_dict,
            cb_dict,
            width=1060,
            height=520,
            title=f"A/B Diff: {report_title} -> {name_b}",
        )
        bom_d = diff_bom(c_dict, cb_dict)
        patch_mcf = diff_mcfunction_patch(c_dict, cb_dict, include_nbt=True)
        diff_patch_json = json.dumps(patch_mcf).replace("</", "<\\/")
        patch_cmd_cnt = sum(1 for ln in patch_mcf.splitlines() if ln.strip() and not ln.strip().startswith("#"))
        d_rows: List[str] = []
        for cat_lbl, cls_b, rows_l in (
            ("ADDED", "badge-ok", bom_d.get("added") or []),
            ("CHANGED", "badge-info", bom_d.get("changed") or []),
            ("REMOVED", "badge-fail", bom_d.get("removed") or []),
        ):
            for r in rows_l:
                dl = int(r.get("delta", 0))
                d_rows.append(
                    "<tr>"
                    f'<td><span class="badge {cls_b}">{cat_lbl}</span></td>'
                    f'<td><code>{html.escape(str(r.get("item", "")))}</code></td>'
                    f'<td class="num">{int(r.get("before", 0))}</td>'
                    f'<td class="num">{int(r.get("after", 0))}</td>'
                    f'<td class="num">{"+" if dl > 0 else ""}{dl}</td>'
                    "</tr>"
                )
        if not d_rows:
            d_rows.append('<tr><td colspan="5" class="muted">Identical Bill of Materials (0 item deltas).</td></tr>')
        diff_section_html = (
            '<section class="cad-section page-break" id="sec-abdiff">'
            '<div class="sec-hdr"><h2>07 // A/B SCHEMATIC &amp; BOM DIFF</h2>'
            f'<span class="sec-meta">{html.escape(report_title)} -&gt; {html.escape(name_b)} | Net delta: {int(bom_d.get("net_block_delta", 0)):+d} blocks | {patch_cmd_cnt} patch cmds</span></div>'
            '<div class="kpi-grid">'
            f'<div class="kpi"><div class="kpi-k">Added Types</div><div class="kpi-v">{len(bom_d.get("added") or [])}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Removed Types</div><div class="kpi-v">{len(bom_d.get("removed") or [])}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Changed Types</div><div class="kpi-v">{len(bom_d.get("changed") or [])}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Net Block Delta</div><div class="kpi-v">{int(bom_d.get("net_block_delta", 0)):+d}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Target Blocks</div><div class="kpi-v">{len(cb_dict.get("blocks") or [])}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Patch Commands</div><div class="kpi-v">{patch_cmd_cnt}</div></div>'
            "</div>"
            f'{_embed_svg_scoped(ab_diff_svg, "svg-abdiff")}'
            '<div class="sub-block"><div class="sub-title">BOM Material Delta Table</div>'
            '<table class="cad-table compact"><thead><tr>'
            '<th>Status</th><th>Item</th><th class="num">Before</th><th class="num">After</th><th class="num">Delta</th>'
            f'</tr></thead><tbody>{"".join(d_rows)}</tbody></table></div>'
            '<div class="sub-block">'
            '<div class="toolbar-row"><div class="sub-title">Incremental .mcfunction Patch</div>'
            '<button type="button" id="btn-copy-patch" class="no-print">Copy Patch</button></div>'
            f'<pre class="code-box" id="diff-patch-preview">{html.escape(patch_mcf)}</pre>'
            "</div>"
            "</section>"
        )

    sixview_body_html = _embed_svg_scoped(six_view_svg, "svg-sixview")
    if six_view_heatmap_svg is not None:
        sixview_body_html = (
            '<div class="toolbar-row no-print">'
            '<div class="tabs">'
            '<button type="button" class="tab-btn active" data-tab="sixview-standard">Standard Blueprint</button>'
            '<button type="button" class="tab-btn" data-tab="sixview-heatmap">Power Heatmap (SS 0..15)</button>'
            "</div>"
            '<span class="sec-meta">Offline Vector Blueprint &amp; Redstone Signal Strength Overlay</span>'
            "</div>"
            f'<div class="tab-panel" id="sixview-standard">{_embed_svg_scoped(six_view_svg, "svg-sixview")}</div>'
            f'<div class="tab-panel" id="sixview-heatmap" hidden>{_embed_svg_scoped(six_view_heatmap_svg, "svg-sixview-heatmap")}</div>'
        )

    y_slicer_html = ""
    if blocks:
        y_slicer_svg = render_isometric_svg(
            c_render,
            world_report=world_rep,
            width=1060,
            height=420,
            title=f"{report_title} - Interactive Y-Layer Slicer",
            id_prefix="ys_",
            group_by_y=True,
        )
        y_slicer_html = (
            '<div class="sub-block" id="y-layer-slicer">'
            '<div class="toolbar-row no-print">'
            f'<div class="sub-title">Interactive Offline Y-Layer Slicer (Y={min_y_val}..{max_y_val})</div>'
            '<div class="slicer-controls">'
            '<label class="slicer-lbl" for="y-slicer-mode">Mode</label>'
            '<select id="y-slicer-mode" class="bom-select" aria-label="Y-Layer Slicer Mode">'
            '<option value="cumulative">Cumulative (&lt;= Y)</option>'
            '<option value="single">Single Layer (= Y)</option>'
            "</select>"
            f'<input type="range" id="y-slicer-range" class="slicer-range" min="{min_y_val}" max="{max_y_val}" value="{max_y_val}" step="1" aria-label="Y-Layer Cutoff" />'
            f'<span id="y-slicer-label" class="mono sec-meta">Y &lt;= {max_y_val} ({len(unique_ys)}/{len(unique_ys)} layers)</span>'
            "</div>"
            "</div>"
            f'{_embed_svg_scoped(y_slicer_svg, "svg-y-slicer")}'
            "</div>"
        )

    cargo_tab_btn = '<button type="button" class="tab-btn" data-tab="bom-cargo">Container Cargo</button>' if bom_cargo_rows_html else ""
    cargo_panel_html = ""
    if bom_cargo_rows_html:
        cargo_panel_html = (
            '<div class="tab-panel" id="bom-cargo" hidden>'
            '<table class="cad-table"><thead><tr><th>Cargo Item</th><th class="num">Count</th>'
            '<th class="num">Stack Size</th><th class="num">Stacks</th><th>Survival Stacks</th></tr></thead>'
            f'<tbody>{"".join(bom_cargo_rows_html)}</tbody></table></div>'
        )

    phase_counts = _collect_subtick_phase_counts(trace_events=trace_events, wf_data=wf_data)
    phase_total = sum(phase_counts.values())
    phase_summary_block_html = ""
    if phase_total > 0:
        phase_svg = _render_subtick_phase_summary_svg(phase_counts, width=1060)
        phase_summary_block_html = (
            '<div class="sub-block" id="subtick-phase-summary">'
            f'<div class="sub-title">Sub-Tick Phase Breakdown (P0-P5 | {phase_total} events)</div>'
            f'{_embed_svg_scoped(phase_svg, "svg-phase-summary")}'
            "</div>"
        )

    waveform_section_html = ""
    standalone_phase_section_html = ""
    waveform_vcd_json = '""'
    vcd_filename = "".join(ch if (ch.isalnum() or ch in "_-") else "_" for ch in report_title.lower()).strip("_") or "waveform"
    vcd_filename_json = json.dumps(f"{vcd_filename}.vcd").replace("</", "<\\/")
    if wf_svg is not None and wf_data is not None:
        vcd_text = export_vcd(wf_data)
        waveform_vcd_json = json.dumps(vcd_text).replace("</", "<\\/")
        trans = wf_data.get("transitions") or []
        trans_rows: List[str] = []
        for tr in trans[:16]:
            trans_rows.append(
                "<tr>"
                f'<td class="num">GT {int(tr["gt"])}</td>'
                f'<td class="mono">{html.escape(str(tr["channel"]))}</td>'
                f'<td class="num">{int(tr["from"])} -&gt; {int(tr["to"])}</td>'
                "</tr>"
            )
        trans_table = ""
        if trans_rows:
            trans_table = (
                '<div class="sub-block"><div class="sub-title">Recorded Signal Transitions '
                f'({len(trans)} total)</div><table class="cad-table compact"><thead><tr>'
                '<th class="num">Tick</th><th>Channel</th><th class="num">Transition</th></tr></thead>'
                f'<tbody>{"".join(trans_rows)}</tbody></table></div>'
            )
        waveform_section_html = (
            '<section class="cad-section page-break" id="sec-waveform">'
            '<div class="sec-hdr"><h2>05 // LOGIC-ANALYZER TIMING WAVEFORM</h2>'
            '<div class="toolbar-row no-print" style="margin:0;gap:10px">'
            f'<span class="sec-meta">GT 0..{int(wf_data["ticks"])} | {len(wf_data["channels"])} channels</span>'
            '<button type="button" id="btn-download-vcd" class="no-print">Download .vcd</button>'
            "</div></div>"
            f'{_embed_svg_scoped(wf_svg, "svg-waveform")}'
            f"{phase_summary_block_html}"
            f"{trans_table}"
            "</section>"
        )
    elif phase_summary_block_html:
        standalone_phase_section_html = (
            '<section class="cad-section" id="sec-phase-summary">'
            '<div class="sec-hdr"><h2>05 // SUB-TICK PHASE SUMMARY (P0-P5)</h2>'
            f'<span class="sec-meta">{phase_total} recorded sub-tick event(s)</span></div>'
            f"{phase_summary_block_html}"
            "</section>"
        )

    dm_cap = max(1, int(delay_matrix_max_inputs))
    dm_rep: Optional[Dict[str, Any]] = delay_matrix if isinstance(delay_matrix, dict) else None
    if dm_rep is None and include_delay_matrix and engine is not None and 0 < len(in_ports) <= dm_cap:
        try:
            dm_rep = measure_propagation_matrix(
                engine,
                c_render,
                max_inputs=dm_cap,
                settle_ticks=max(24, int(ticks)),
                version=eff_ver,
            )
        except Exception:
            dm_rep = None

    delay_matrix_section_html = ""
    if isinstance(dm_rep, dict):
        dm_in_names = list(dm_rep.get("input_names") or [str(p.get("name", "")) for p in in_ports])
        dm_out_names = list(dm_rep.get("output_names") or [str(p.get("name", "")) for p in out_ports])
        dm_vecs = list(dm_rep.get("vectors") or [])
        dm_crit = int(dm_rep.get("critical_path_gt", 0))
        dm_min = int(dm_rep.get("min_latency_gt", 0))
        dm_total = int(dm_rep.get("total_vectors", len(dm_vecs)))
        dm_glitches = int(dm_rep.get("glitch_vectors", sum(1 for v in dm_vecs if v.get("hazards"))))
        dm_settle_win = int(dm_rep.get("settle_ticks", max(24, int(ticks))))
        dm_ver = str(dm_rep.get("version") or eff_ver)
        haz_badge = (
            '<span class="badge badge-ok">GLITCH-FREE</span>'
            if dm_glitches == 0
            else f'<span class="badge badge-fail">HAZARDS ({dm_glitches})</span>'
        )
        hdr_cells = (
            ['<th class="num">#</th>']
            + [f'<th class="num">IN:{html.escape(str(n))}</th>' for n in dm_in_names]
            + [f'<th class="num">OUT:{html.escape(str(n))}</th>' for n in dm_out_names]
            + ['<th class="num">Settle (GT)</th>', "<th>Status</th>"]
        )
        dm_rows_html: List[str] = []
        for vi, vec in enumerate(dm_vecs):
            if not isinstance(vec, dict):
                continue
            vin = vec.get("inputs") or {}
            vout = vec.get("outputs") or {}
            vsgt = int(vec.get("settle_gt", 0))
            vhaz = list(vec.get("hazards") or [])
            vquiesc = bool(vec.get("quiescent", True))
            is_crit = dm_crit > 0 and vsgt == dm_crit
            if vhaz:
                st_cell = f'<span class="badge badge-fail">GLITCH ({len(vhaz)})</span>'
            elif not vquiesc:
                st_cell = '<span class="badge badge-warn">UNSETTLED</span>'
            elif is_crit:
                st_cell = '<span class="badge badge-info">CRITICAL</span>'
            else:
                st_cell = '<span class="badge badge-ok">CLEAN</span>'
            row_cls = ' class="crit-row"' if is_crit else ""
            cells = (
                [f'<td class="num">{vi}</td>']
                + [f'<td class="num">{int(vin.get(n, 0))}</td>' for n in dm_in_names]
                + [f'<td class="num">{int(vout.get(n, 0))}</td>' for n in dm_out_names]
                + [f'<td class="num">{vsgt} GT</td>', f"<td>{st_cell}</td>"]
            )
            dm_rows_html.append(f"<tr{row_cls}>" + "".join(cells) + "</tr>")
        if not dm_rows_html:
            colspan = len(hdr_cells)
            dm_rows_html.append(f'<tr><td colspan="{colspan}" class="muted">No input vectors evaluated.</td></tr>')
        tm_obj = dm_rep.get("transition_matrix") if isinstance(dm_rep.get("transition_matrix"), dict) else None
        tm_html = ""
        tm_kpis_html = ""
        if tm_obj is not None:
            t_plh_v = int(tm_obj.get("t_PLH", dm_rep.get("t_PLH", 0)))
            t_phl_v = int(tm_obj.get("t_PHL", dm_rep.get("t_PHL", 0)))
            tr_total = int(tm_obj.get("total_transitions", len(tm_obj.get("transitions") or [])))
            tr_haz = int(tm_obj.get("transition_hazard_count", 0))
            tm_kpis_html = (
                f'<div class="kpi"><div class="kpi-k">t_PLH (Rise)</div><div class="kpi-v">{t_plh_v} GT</div></div>'
                f'<div class="kpi"><div class="kpi-k">t_PHL (Fall)</div><div class="kpi-v">{t_phl_v} GT</div></div>'
            )
            tr_rows_html: List[str] = []
            for ti, tr in enumerate((tm_obj.get("transitions") or [])[:64]):
                if not isinstance(tr, dict):
                    continue
                fr_in = ",".join(f"{n}={int((tr.get('from_inputs') or {}).get(n, 0))}" for n in dm_in_names)
                to_in = ",".join(f"{n}={int((tr.get('to_inputs') or {}).get(n, 0))}" for n in dm_in_names)
                out_ch = ", ".join(
                    f"{o}:{int((tr.get('from_outputs') or {}).get(o, 0))}->{int((tr.get('to_outputs') or {}).get(o, 0))}"
                    for o in dm_out_names
                ) or "--"
                thaz = list(tr.get("hazards") or [])
                hz_b = '<span class="badge badge-ok">CLEAN</span>' if not thaz else f'<span class="badge badge-fail">HAZARD ({len(thaz)})</span>'
                tr_rows_html.append(
                    "<tr>"
                    f'<td class="num">{ti}</td>'
                    f'<td class="mono">{html.escape(fr_in)} -&gt; {html.escape(to_in)}</td>'
                    f'<td class="mono">{html.escape(str(tr.get("changed_port", "")))} ({html.escape(str(tr.get("input_edge", "")))})</td>'
                    f'<td class="mono">{html.escape(out_ch)}</td>'
                    f'<td class="num">{int(tr.get("settle_gt", 0))} GT</td>'
                    f"<td>{hz_b}</td>"
                    "</tr>"
                )
            if tr_rows_html:
                tm_html = (
                    f'<div class="sub-block"><div class="sub-title">Hamming-1 Rise/Fall Transition Timings '
                    f'(t_PLH={t_plh_v} GT | t_PHL={t_phl_v} GT | {tr_total} edges | {tr_haz} hazard(s))</div>'
                    '<table class="cad-table compact mono"><thead><tr>'
                    '<th class="num">#</th><th>Transition</th><th>Input Edge</th><th>Output Change</th>'
                    '<th class="num">Delay (GT)</th><th>Hazards</th>'
                    f'</tr></thead><tbody>{"".join(tr_rows_html)}</tbody></table></div>'
                )

        delay_matrix_section_html = (
            '<section class="cad-section page-break" id="sec-delay-matrix">'
            '<div class="sec-hdr"><h2>08 // TRUTH-TABLE &amp; PROPAGATION-DELAY MATRIX</h2>'
            f'<span class="sec-meta">{dm_total} vector(s) | Settle window: {dm_settle_win} GT | {html.escape(dm_ver)}</span></div>'
            '<div class="kpi-grid">'
            f'<div class="kpi"><div class="kpi-k">Critical Path</div><div class="kpi-v">{dm_crit} GT</div></div>'
            f'<div class="kpi"><div class="kpi-k">Min Latency</div><div class="kpi-v">{dm_min} GT</div></div>'
            f'<div class="kpi"><div class="kpi-k">Total Vectors</div><div class="kpi-v">{dm_total}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Glitch Vectors</div><div class="kpi-v">{dm_glitches}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Hazard Status</div><div class="kpi-v">{haz_badge}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Settle Window</div><div class="kpi-v">{dm_settle_win} GT</div></div>'
            f"{tm_kpis_html}"
            "</div>"
            '<table class="cad-table compact mono"><thead><tr>'
            f'{"".join(hdr_cells)}</tr></thead><tbody>{"".join(dm_rows_html)}</tbody></table>'
            f"{tm_html}"
            "</section>"
        )

    footprint_section_html = ""
    if include_footprint:
        fp_rep = circuit_footprint(c_dict, world_seed=int(world_seed), version=eff_ver)
        net_rep = analyze_redstone_nets(c_dict)
        net_stats = net_rep.get("stats") or {}
        fp_crossings = list(fp_rep.get("boundary_crossings") or [])
        fp_chunks = list(fp_rep.get("chunks") or [])
        fp_slime_cnt = len(fp_rep.get("slime_chunks") or [])
        dead_cnt = int(net_stats.get("dead_wire_count", 0))

        cross_badge = (
            '<span class="badge badge-ok">NONE</span>'
            if not fp_crossings
            else f'<span class="badge badge-warn">{len(fp_crossings)} BORDER</span>'
        )
        dead_badge = (
            '<span class="badge badge-ok">CLEAN</span>'
            if dead_cnt == 0
            else f'<span class="badge badge-fail">{dead_cnt} DEAD WIRE</span>'
        )

        chunk_rows_html: List[str] = []
        for ch_d in fp_chunks[:32]:
            sl_b = (
                '<span class="badge badge-ok">SLIME CHUNK</span>'
                if ch_d.get("slime_chunk")
                else '<span class="muted">Normal</span>'
            )
            chunk_rows_html.append(
                "<tr>"
                f'<td class="mono">({int(ch_d["cx"])}, {int(ch_d["cz"])})</td>'
                f'<td class="num">{int(ch_d["block_count"])}</td>'
                f"<td>{sl_b}</td>"
                "</tr>"
            )
        if not chunk_rows_html:
            chunk_rows_html.append('<tr><td colspan="3" class="muted">No chunks touched.</td></tr>')

        crossing_block_html = ""
        if fp_crossings:
            cr_items = "".join(
                f'<li><span class="badge badge-warn">{html.escape(str(cr.get("category", "border")).upper())}</span> '
                f'<span class="mono">{html.escape(str(cr.get("warning", "")))}</span></li>'
                for cr in fp_crossings[:32]
            )
            crossing_block_html = (
                f'<div class="sub-block"><div class="sub-title">Chunk-Boundary Crossings ({len(fp_crossings)})</div>'
                f'<ul class="findings-list">{cr_items}</ul></div>'
            )
        else:
            crossing_block_html = (
                '<div class="sub-block"><div class="sub-title">Chunk-Boundary Crossings</div>'
                '<p class="muted">Zero sensitive redstone/piston/hopper/rail chunk-boundary crossings detected.</p></div>'
            )

        net_rows_html: List[str] = []
        for nd in (net_rep.get("nets") or [])[:48]:
            drvs = ", ".join(
                (f"{d['port']}:{d['type']}" if d.get("port") else f"{d['type']}@{tuple(d['pos'])}")
                for d in (nd.get("drivers") or [])[:3]
            ) or "none"
            snks = ", ".join(
                (f"{s['port']}:{s['type']}" if s.get("port") else f"{s['type']}@{tuple(s['pos'])}")
                for s in (nd.get("sinks") or [])[:3]
            ) or "none"
            if nd.get("dead_wire"):
                nst = '<span class="badge badge-fail">DEAD_WIRE</span>'
            elif nd.get("undriven"):
                nst = '<span class="badge badge-warn">UNDRIVEN</span>'
            else:
                nst = '<span class="badge badge-ok">OK</span>'
            net_rows_html.append(
                f'<tr class="net-table-row" data-net-id="{html.escape(str(nd["net_id"]))}">'
                f'<td class="mono">{html.escape(str(nd["net_id"]))}</td>'
                f'<td class="mono">{html.escape(str(nd["kind"]))}</td>'
                f'<td class="mono">{html.escape(drvs)}</td>'
                f'<td class="num">{int(nd.get("wire_length", 0))}</td>'
                f'<td class="num">{int(nd.get("max_signal", 0))}..{int(nd.get("min_signal", 0))}</td>'
                f'<td class="mono">{html.escape(snks)}</td>'
                f'<td class="num">{int(nd.get("fanout", 0))}</td>'
                f"<td>{nst}</td>"
                "</tr>"
            )
        if not net_rows_html:
            net_rows_html.append('<tr><td colspan="8" class="muted">No redstone nets detected.</td></tr>')

        dead_warn_html = ""
        if net_rep.get("dead_wire_warnings"):
            dw_lis = "".join(
                f'<li><span class="badge badge-fail">DEAD_WIRE</span> '
                f'<span class="mono">{html.escape(str(dw.get("message", "")))}</span></li>'
                for dw in net_rep["dead_wire_warnings"]
            )
            dead_warn_html = (
                f'<div class="sub-block"><div class="sub-title">Dead-Wire Warnings ({len(net_rep["dead_wire_warnings"])})</div>'
                f'<ul class="findings-list">{dw_lis}</ul></div>'
            )

        fp_svg = render_chunk_footprint_svg(
            c_dict,
            world_seed=int(world_seed),
            width=640,
            height=380,
            title=report_title,
            version=eff_ver,
        )
        net_svg = render_netlist_svg(
            c_dict,
            width=720,
            height=380,
            title=report_title,
            timing=sta_rep,
        )
        footprint_section_html = (
            '<section class="cad-section page-break" id="sec-footprint">'
            '<div class="sec-hdr"><h2>09 // CHUNK FOOTPRINT &amp; REDSTONE NETLIST</h2>'
            f'<span class="sec-meta">Span: {html.escape(str(fp_rep["chunk_span_str"]))} chunks | Seed: {int(world_seed)} | '
            f'{int(net_stats.get("net_count", 0))} redstone net(s)</span></div>'
            '<div class="kpi-grid">'
            f'<div class="kpi"><div class="kpi-k">Chunk Span</div><div class="kpi-v">{html.escape(str(fp_rep["chunk_span_str"]))}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Touched Chunks</div><div class="kpi-v">{len(fp_chunks)}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Boundary Crossings</div><div class="kpi-v">{cross_badge}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Slime Chunks</div><div class="kpi-v">{fp_slime_cnt} / {len(fp_chunks)}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Redstone Nets</div><div class="kpi-v">{int(net_stats.get("net_count", 0))}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Wire Reach Status</div><div class="kpi-v">{dead_badge}</div></div>'
            "</div>"
            '<div class="svg-pair">'
            f'<div><div class="sub-title">Chunk Footprint Diagram (16x16 Grid &amp; Slime Chunks)</div>{_embed_svg_scoped(fp_svg, "svg-chunk-footprint")}</div>'
            f'<div><div class="sub-title">Redstone Electrical Netlist Diagram</div>'
            f'<div class="svg-viewport" data-viewport="netlist">'
            '<div class="vp-toolbar no-print">'
            '<button type="button" class="vp-btn" data-vp-action="out">-</button>'
            '<span class="vp-zoom">100%</span>'
            '<button type="button" class="vp-btn" data-vp-action="in">+</button>'
            '<button type="button" class="vp-btn" data-vp-action="reset">Reset</button>'
            '<span class="vp-hint">Scroll to zoom | Drag to pan | Click net to highlight</span>'
            '</div>'
            f'<div class="vp-stage">{_embed_svg_scoped(net_svg, "svg-netlist")}</div></div></div>'
            "</div>"
            '<div class="sub-block"><div class="sub-title">Touched 16x16 Chunks &amp; Slime-Chunk Membership</div>'
            '<table class="cad-table compact"><thead><tr><th>Chunk (CX, CZ)</th><th class="num">Blocks</th><th>Slime Status</th></tr></thead>'
            f'<tbody>{"".join(chunk_rows_html)}</tbody></table></div>'
            f"{crossing_block_html}"
            '<div class="sub-block"><div class="sub-title">Redstone Electrical Netlist</div>'
            '<table class="cad-table compact"><thead><tr>'
            '<th>Net</th><th>Kind</th><th>Drivers</th><th class="num">Wire Len</th>'
            '<th class="num">SS Range</th><th>Sinks</th><th class="num">Fanout</th><th>Status</th>'
            f'</tr></thead><tbody>{"".join(net_rows_html)}</tbody></table></div>'
            f"{dead_warn_html}"
            "</section>"
        )

    compat_section_html = ""
    if engine is not None:
        matrix_html = ""
        if ver_rows:
            m_rows: List[str] = []
            for r in ver_rows:
                if r["is_baseline"]:
                    beh_badge = '<span class="badge badge-info">BASELINE</span>'
                elif r["identical"]:
                    beh_badge = '<span class="badge badge-ok">MATCH</span>'
                else:
                    beh_badge = '<span class="badge badge-warn">DIVERGED</span>'
                fdiff = f'GT {r["first_diff_gt"]}' if r["first_diff_gt"] is not None else "--"
                if r["spec_verified"] is True:
                    sp_badge = '<span class="badge badge-ok">PASS</span>'
                elif r["spec_verified"] is False:
                    sp_badge = '<span class="badge badge-fail">FAIL</span>'
                else:
                    sp_badge = '<span class="muted">--</span>'
                lat_s = f'{r["worst_latency_gt"]} GT' if r["worst_latency_gt"] is not None else "--"
                drc_b = '<span class="badge badge-ok">OK</span>' if r["drc_valid"] else f'<span class="badge badge-fail">ERR({r["drc_errors"]})</span>'
                m_rows.append(
                    "<tr>"
                    f'<td class="mono">{html.escape(str(r["version"]))}</td>'
                    f"<td>{beh_badge}</td>"
                    f'<td class="num">{fdiff}</td>'
                    f"<td>{sp_badge}</td>"
                    f'<td class="num">{lat_s}</td>'
                    f"<td>{drc_b}</td>"
                    f'<td class="mono">{html.escape(str(r["note"] or ""))}</td>'
                    "</tr>"
                )
            matrix_html = (
                '<table class="cad-table"><thead><tr>'
                '<th>Minecraft Version</th><th>Behavior</th><th class="num">First Diff</th>'
                '<th>Spec Proof</th><th class="num">Latency</th><th>DRC</th><th>Diagnostic Note</th>'
                f'</tr></thead><tbody>{"".join(m_rows)}</tbody></table>'
            )

        findings_rows: List[str] = []
        if isinstance(drc_rep, dict):
            for iss in drc_rep.get("issues") or []:
                if not isinstance(iss, dict):
                    continue
                sev = str(iss.get("severity") or "WARN").upper()
                cls_f = "badge-fail" if sev == "ERROR" else "badge-warn"
                pos_s = str(iss.get("pos") or "")
                findings_rows.append(
                    f'<li><span class="badge {cls_f}">{html.escape(sev)}</span> '
                    f'<code>{html.escape(str(iss.get("code") or "DRC"))}</code> '
                    f'{html.escape(str(iss.get("message") or ""))} '
                    f'<span class="muted">{html.escape(pos_s)}</span></li>'
                )
        for pf in portability_findings:
            cls_p = "badge-info" if pf["severity"] == "PORT" else "badge-warn"
            findings_rows.append(
                f'<li><span class="badge {cls_p}">{html.escape(pf["severity"])}</span> '
                f'<code>{html.escape(pf["code"])}</code> {html.escape(pf["message"])}</li>'
            )
        findings_html = (
            '<div class="sub-block"><div class="sub-title">DRC &amp; Portability Findings</div>'
            + (
                f'<ul class="findings-list">{"".join(findings_rows)}</ul>'
                if findings_rows
                else '<p class="muted">Zero DRC errors or portability warnings detected.</p>'
            )
            + "</div>"
        )

        wl_html = ""
        if isinstance(world_rep, dict):
            wl_kpis = (
                '<div class="kpi-grid">'
                f'<div class="kpi"><div class="kpi-k">Spawnable Cells</div><div class="kpi-v">{int(world_rep.get("total_spawnable_cells", 0))}</div></div>'
                f'<div class="kpi"><div class="kpi-k">Interior / Leaks</div><div class="kpi-v">{int(world_rep.get("interior_spawn_cells", 0))} / {int(world_rep.get("leak_spawn_cells", 0))}</div></div>'
                f'<div class="kpi"><div class="kpi-k">Creeper-Only Cells</div><div class="kpi-v">{int(world_rep.get("creeper_only_cells", 0))}</div></div>'
                f'<div class="kpi"><div class="kpi-k">Est. Spawns/hr</div><div class="kpi-v">{float(world_rep.get("estimated_spawns_per_hour", 0.0)):.1f}</div></div>'
                f'<div class="kpi"><div class="kpi-k">Avg LC Span</div><div class="kpi-v">{float(world_rep.get("avg_heightmap_span", 0.0)):.2f}</div></div>'
                f'<div class="kpi"><div class="kpi-k">Ice-Melt Risks</div><div class="kpi-v">{len(world_rep.get("ice_melt_risks") or [])}</div></div>'
                "</div>"
            )
            bc_html = ""
            if isinstance(bc_rep, dict) and (bc_rep.get("beacon_count", 0) > 0 or bc_rep.get("conduit_count", 0) > 0):
                bc_html = (
                    '<div class="sub-block"><div class="sub-title">Beacons &amp; Conduits</div>'
                    f'<p class="mono">{html.escape(str(bc_rep.get("summary") or ""))}</p></div>'
                )
            wl_html = (
                '<div class="sub-block"><div class="sub-title">World-Logic Light, Spawning &amp; Mechanics Summary</div>'
                f"{wl_kpis}{bc_html}</div>"
            )

        ver_meta_s = f"{len(ver_rows)} versions evaluated" if ver_rows else "DRC / Lint only"
        if spec:
            ver_meta_s += f" | Spec: {spec}"
        compat_section_html = (
            '<section class="cad-section page-break" id="sec-compat">'
            '<div class="sec-hdr"><h2>06 // MULTI-VERSION COMPATIBILITY &amp; DRC MATRIX</h2>'
            f'<span class="sec-meta">{html.escape(ver_meta_s)}</span></div>'
            f"{matrix_html}{findings_html}{wl_html}"
            "</section>"
        )
    elif portability_findings:
        pf_items = "".join(
            f'<li><span class="badge badge-info">{html.escape(pf["severity"])}</span> '
            f'<code>{html.escape(pf["code"])}</code> {html.escape(pf["message"])}</li>'
            for pf in portability_findings
        )
        compat_section_html = (
            '<section class="cad-section" id="sec-compat">'
            '<div class="sec-hdr"><h2>06 // STATIC PORTABILITY NOTES</h2>'
            '<span class="sec-meta">Offline mode (pass engine=... for 12-version matrix)</span></div>'
            f'<ul class="findings-list">{pf_items}</ul>'
            "</section>"
        )

    # Section 10: Collapsible STA + Combinational Loops + Piston Push-Chain DRC cards (zero emojis, pure offline)
    sta_crit_gt = int(sta_rep.get("critical_path_gt", 0))
    sta_nodes = list(sta_rep.get("critical_path_nodes") or [])
    sta_skews = list(sta_rep.get("reconvergent_skew_warnings") or [])
    sta_chain_txt = " -> ".join(
        f"{(n['port'] + ':' if n.get('port') else '')}{n['type']}(+{int(n.get('arrival_gt', 0))} GT)"
        for n in sta_nodes
    ) or "None (no active timing paths)"
    sta_out_rows: List[str] = []
    for oname_s, max_gt_s in sorted((sta_rep.get("max_arrival_gt") or {}).items()):
        min_gt_s = int((sta_rep.get("min_arrival_gt") or {}).get(oname_s, max_gt_s))
        sta_out_rows.append(
            f'<tr><td class="mono">{html.escape(str(oname_s))}</td>'
            f'<td class="num">{min_gt_s} GT</td><td class="num">{int(max_gt_s)} GT</td>'
            f'<td class="num">{int(max_gt_s) - min_gt_s} GT</td></tr>'
        )
    if not sta_out_rows:
        sta_out_rows.append('<tr><td colspan="4" class="muted">No output ports reached by timing DAG.</td></tr>')
    sta_skew_html = (
        '<ul class="findings-list">'
        + "".join(
            f'<li><span class="badge badge-warn">SKEW +{int(sw.get("skew_gt", 0))} GT</span> '
            f'<span class="mono">{html.escape(str(sw.get("message", "")))}</span></li>'
            for sw in sta_skews[:24]
        )
        + "</ul>"
        if sta_skews
        else '<p class="muted">PASS: 0 reconvergent skew warnings detected.</p>'
    )
    sta_badge = (
        f'<span class="badge badge-warn">{len(sta_skews)} SKEW</span>'
        if sta_skews
        else '<span class="badge badge-ok">BALANCED</span>'
    )

    loop_cnt = int(loops_rep.get("loop_count", 0))
    loop_badge = (
        f'<span class="badge badge-warn">{loop_cnt} LOOP(S)</span>'
        if loop_cnt > 0
        else '<span class="badge badge-ok">ACYCLIC</span>'
    )
    loop_rows: List[str] = []
    for l_idx, lp in enumerate(loops_rep.get("loops") or []):
        lnodes = " -> ".join(f"{n['type']}@{tuple(n['pos'])}" for n in (lp.get("nodes") or []))
        loop_rows.append(
            f'<tr><td class="num">#{l_idx + 1}</td><td class="num">{int(lp.get("period_gt", 0))} GT</td>'
            f'<td class="num">{int(lp.get("inversions", 0))}</td><td class="mono">{html.escape(lnodes)}</td></tr>'
        )
    loop_body_html = (
        '<table class="cad-table compact"><thead><tr><th class="num">Loop</th><th class="num">Period</th>'
        '<th class="num">Inversions</th><th>Cycle Nodes</th></tr></thead>'
        f'<tbody>{"".join(loop_rows)}</tbody></table>'
        if loop_rows
        else '<p class="muted">PASS: 0 combinational loops or oscillators detected.</p>'
    )

    push_viols = list(push_rep.get("violations") or [])
    push_badge = (
        f'<span class="badge badge-fail">{len(push_viols)} VIOLATION(S)</span>'
        if push_viols
        else '<span class="badge badge-ok">CLEAN</span>'
    )
    push_body_html = (
        '<ul class="findings-list">'
        + "".join(
            f'<li><span class="badge badge-fail">{html.escape(str(pv.get("code", "push")).upper())}</span> '
            f'<span class="mono">{html.escape(str(pv.get("message", "")))}</span></li>'
            for pv in push_viols[:32]
        )
        + "</ul>"
        if push_viols
        else (
            f'<p class="muted">PASS: {int(push_rep.get("piston_count", 0))} piston(s) checked, '
            f'max chain {int(push_rep.get("max_push_count", 0))}/{int(push_rep.get("push_limit", 12))} blocks.</p>'
        )
    )

    sta_drc_section_html = (
        '<section class="cad-section page-break" id="sec-sta-drc">'
        '<div class="sec-hdr"><h2>10 // STATIC TIMING ANALYSIS (STA) &amp; STRUCTURAL DRC</h2>'
        f'<span class="sec-meta">CritPath {sta_crit_gt} GT | Loops {loop_cnt} | Push Violations {len(push_viols)}</span></div>'
        '<details class="cad-card" id="card-sta" open>'
        f'<summary class="cad-card-summary"><span>Static Timing Analysis (STA) - Critical Path: {sta_crit_gt} GT</span>{sta_badge}</summary>'
        '<div class="cad-card-body">'
        f'<div class="sub-title">Critical Path Chain</div><p class="mono">{html.escape(sta_chain_txt)}</p>'
        '<div class="sub-title">Per-Output Arrival Times</div>'
        '<table class="cad-table compact"><thead><tr><th>Output Port</th><th class="num">Min Arrival</th>'
        f'<th class="num">Max Arrival</th><th class="num">Window Skew</th></tr></thead><tbody>{"".join(sta_out_rows)}</tbody></table>'
        f'<div class="sub-block"><div class="sub-title">Reconvergent Skew Warnings</div>{sta_skew_html}</div>'
        "</div></details>"
        '<details class="cad-card" id="card-loops" open>'
        f'<summary class="cad-card-summary"><span>Combinational Loop &amp; Oscillator DRC ({loop_cnt} detected)</span>{loop_badge}</summary>'
        f'<div class="cad-card-body">{loop_body_html}</div></details>'
        '<details class="cad-card" id="card-push-chains" open>'
        f'<summary class="cad-card-summary"><span>Piston Push-Chain DRC ({int(push_rep.get("piston_count", 0))} piston(s), max {int(push_rep.get("max_push_count", 0))}/{int(push_rep.get("push_limit", 12))})</span>{push_badge}</summary>'
        f'<div class="cad-card-body">{push_body_html}</div></details>'
        "</section>"
    )

    # Optional Wave 20 Engineering Analysis Sections (TNT Cannon, Mace Loadout, World-Logic Optimization)
    cannon_section_html = ""
    if isinstance(cannon_result, dict):
        c_init = float(cannon_result.get("initial_dist", 0.0))
        c_best = float(cannon_result.get("best_dist", 0.0))
        c_imp = cannon_result.get("best_impact_pos") or [0.0, 0.0, 0.0]
        c_sd = int(cannon_result.get("self_damage", 0))
        c_ev = int(cannon_result.get("evaluations", 0))
        c_oor = bool(cannon_result.get("out_of_reach", False))
        c_oor_reason = str(cannon_result.get("out_of_reach_reason") or "Target exceeds maximum observed cannon reach.")
        c_rng = float(cannon_result.get("furthest_range", 0.0))
        c_exh = bool(cannon_result.get("exhaustive_used", False))
        c_changes = list(cannon_result.get("changes") or [])
        c_shots = list(cannon_result.get("shots") or [])
        c_svg = _render_cannon_svg(cannon_result, width=1040, height=290)
        oor_callout = (
            '<div class="sub-block" id="cannon-out-of-reach" style="border:1px solid var(--warn);padding:10px 12px;background:var(--panel-alt)">'
            '<span class="badge badge-warn">OUT OF REACH</span> '
            f'<span class="mono">{html.escape(c_oor_reason)}</span></div>'
            if c_oor
            else ""
        )
        ch_rows = "".join(
            "<tr>"
            f'<td class="mono">({int(ch["pos"][0])}, {int(ch["pos"][1])}, {int(ch["pos"][2])})</td>'
            f'<td><code>{html.escape(str(ch.get("before", "air")))}</code></td>'
            f'<td><code>{html.escape(str(ch.get("after", "air")))}</code></td>'
            "</tr>"
            for ch in c_changes
            if isinstance(ch, dict) and isinstance(ch.get("pos"), (list, tuple)) and len(ch["pos"]) >= 3
        ) or '<tr><td colspan="3" class="muted">No block changes applied.</td></tr>'
        sh_rows = "".join(
            "<tr>"
            f'<td class="num">{int(sh.get("evaluation", 0))}</td>'
            f'<td class="mono">({float(sh["impact_pos"][0]):.2f}, {float(sh["impact_pos"][1]):.2f}, {float(sh["impact_pos"][2]):.2f})</td>'
            f'<td class="num">{float(sh.get("miss", 0.0)):.2f} b</td>'
            f'<td class="num">{int(sh.get("self_damage", 0))}</td>'
            f'<td><span class="badge {"badge-ok" if sh.get("accepted") else "badge-neutral"}">{"ACCEPTED" if sh.get("accepted") else "REJECTED"}</span></td>'
            "</tr>"
            for sh in c_shots[:32]
            if isinstance(sh, dict) and isinstance(sh.get("impact_pos"), (list, tuple)) and len(sh["impact_pos"]) >= 3
        ) or '<tr><td colspan="5" class="muted">No shots logged.</td></tr>'
        cannon_section_html = (
            '<section class="cad-section page-break" id="sec-cannon">'
            '<div class="sec-hdr"><h2>11 // TNT CANNON BALLISTIC OPTIMIZATION</h2>'
            f'<span class="sec-meta">{"EXHAUSTIVE" if c_exh else "HILL-CLIMB"} | {c_ev} eval(s) | {len(c_changes)} block change(s)</span></div>'
            '<div class="kpi-grid">'
            f'<div class="kpi"><div class="kpi-k">Initial Miss</div><div class="kpi-v">{c_init:.2f} b</div></div>'
            f'<div class="kpi"><div class="kpi-k">Best Miss</div><div class="kpi-v">{c_best:.2f} b</div></div>'
            f'<div class="kpi"><div class="kpi-k">Best Impact</div><div class="kpi-v">({float(c_imp[0]):.1f}, {float(c_imp[1]):.1f}, {float(c_imp[2]):.1f})</div></div>'
            f'<div class="kpi"><div class="kpi-k">Max Range</div><div class="kpi-v">{c_rng:.2f} b</div></div>'
            f'<div class="kpi"><div class="kpi-k">Self-Damage</div><div class="kpi-v">{c_sd}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Reach Status</div><div class="kpi-v"><span class="badge {"badge-warn" if c_oor else "badge-ok"}">{"OUT OF REACH" if c_oor else "REACHABLE"}</span></div></div>'
            "</div>"
            f"{oor_callout}"
            f'{_embed_svg_scoped(c_svg, "svg-cannon")}'
            '<div class="sub-block"><div class="sub-title">Cannon Block Changes</div>'
            '<table class="cad-table compact"><thead><tr><th>Pos (X, Y, Z)</th><th>Before</th><th>After</th></tr></thead>'
            f'<tbody>{ch_rows}</tbody></table></div>'
            f'<div class="sub-block"><div class="sub-title">Logged Ballistic Shots ({len(c_shots)} total)</div>'
            '<table class="cad-table compact"><thead><tr><th class="num">Eval</th><th>Impact (X, Y, Z)</th>'
            '<th class="num">Miss</th><th class="num">Self-Dmg</th><th>Status</th></tr></thead>'
            f'<tbody>{sh_rows}</tbody></table></div>'
            "</section>"
        )

    mace_section_html = ""
    if isinstance(mace_result, dict):
        m_hp = float(mace_result.get("target_health", 20.0))
        m_arm = float(mace_result.get("armor", 20.0))
        m_tgh = float(mace_result.get("toughness", 12.0))
        m_prt = int(mace_result.get("protection_points", mace_result.get("protection", 16)))
        m_crit = bool(mace_result.get("critical", True))
        m_maxh = int(mace_result.get("max_height", 64))
        m_best = str(mace_result.get("best_choice") or "none")
        m_besth = mace_result.get("best_min_one_shot_height")
        m_svg = _render_mace_curve_svg(mace_result, width=1040, height=310)
        lo_rows_list: List[str] = []
        for lo in mace_result.get("loadouts") or []:
            if not isinstance(lo, dict):
                continue
            row_cls = ' class="crit-row"' if str(lo.get("name")) == m_best else ""
            mh_v = lo.get("min_one_shot_height")
            fd_v = lo.get("min_one_shot_fall_distance")
            dm_v = lo.get("damage_at_min_height")
            mh_txt = f"{int(mh_v)} b" if mh_v is not None else "--"
            fd_txt = f"{float(fd_v):.2f}" if fd_v is not None else "--"
            dm_txt = f"{float(dm_v):.2f}" if dm_v is not None else "--"
            lo_rows_list.append(
                f"<tr{row_cls}>"
                f'<td><code>{html.escape(str(lo.get("name", "?")))}</code></td>'
                f'<td class="num">{int(lo.get("density_level", 0))}</td>'
                f'<td class="num">{int(lo.get("breach_level", 0))}</td>'
                f'<td class="num">{mh_txt}</td>'
                f'<td class="num">{fd_txt}</td>'
                f'<td class="num">{dm_txt}</td>'
                f'<td class="num">{float(lo.get("damage_at_max_height", 0.0)):.2f}</td>'
                "</tr>"
            )
        lo_rows = "".join(lo_rows_list) or '<tr><td colspan="7" class="muted">No loadouts evaluated.</td></tr>'
        mace_section_html = (
            '<section class="cad-section page-break" id="sec-mace">'
            '<div class="sec-hdr"><h2>12 // MACE ENCHANTMENT LOADOUT OPTIMIZATION</h2>'
            f'<span class="sec-meta">HP {m_hp:.1f} | Armor {m_arm:.1f} | Toughness {m_tgh:.1f} | Prot {m_prt} | Crit {"ON" if m_crit else "OFF"}</span></div>'
            '<div class="kpi-grid">'
            f'<div class="kpi"><div class="kpi-k">Best Loadout</div><div class="kpi-v">{html.escape(m_best)}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Min 1-Shot Height</div><div class="kpi-v">{f"{int(m_besth)} b" if m_besth is not None else "N/A"}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Target Health</div><div class="kpi-v">{m_hp:.1f} HP</div></div>'
            f'<div class="kpi"><div class="kpi-k">Armor / Tough</div><div class="kpi-v">{m_arm:.0f} / {m_tgh:.0f}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Protection EPF</div><div class="kpi-v">{m_prt}</div></div>'
            f'<div class="kpi"><div class="kpi-k">Max Height</div><div class="kpi-v">{m_maxh} b</div></div>'
            "</div>"
            f'{_embed_svg_scoped(m_svg, "svg-mace")}'
            '<div class="sub-block"><div class="sub-title">Survival Mace Loadout Table</div>'
            '<table class="cad-table compact"><thead><tr>'
            '<th>Loadout</th><th class="num">Density</th><th class="num">Breach</th>'
            '<th class="num">Min 1-Shot H</th><th class="num">Fall Dist</th>'
            '<th class="num">Dmg @ Min H</th><th class="num">Dmg @ Max H</th>'
            f'</tr></thead><tbody>{lo_rows}</tbody></table></div>'
            "</section>"
        )

    world_opt_section_html = ""
    if isinstance(world_opt_result, dict):
        wo_obj = str(world_opt_result.get("objective") or "spawn_proof")
        wo_ev = int(world_opt_result.get("evaluations", 0))
        wo_chg = int(world_opt_result.get("blocks_changed", 0))
        wo_hist = list(world_opt_result.get("history") or [])
        wo_svg = _render_world_opt_sparkline_svg(world_opt_result, width=1040, height=230)

        wo_kpis: List[str] = [
            f'<div class="kpi"><div class="kpi-k">Objective</div><div class="kpi-v">{html.escape(wo_obj)}</div></div>',
            f'<div class="kpi"><div class="kpi-k">Evaluations</div><div class="kpi-v">{wo_ev}</div></div>',
            f'<div class="kpi"><div class="kpi-k">Blocks Changed</div><div class="kpi-v">{wo_chg}</div></div>',
        ]
        icl = world_opt_result.get("initial_crop_layout")
        bcl = world_opt_result.get("best_crop_layout")
        iml = world_opt_result.get("initial_min_lights")
        bml = world_opt_result.get("best_min_lights")
        isp = world_opt_result.get("initial_spawn_proof")
        bsp = world_opt_result.get("best_spawn_proof")
        imf = world_opt_result.get("initial_mob_farm")
        bmf = world_opt_result.get("best_mob_farm")
        if isinstance(icl, dict) and isinstance(bcl, dict):
            wo_kpis.extend([
                f'<div class="kpi"><div class="kpi-k">Ripe Crops/hr</div><div class="kpi-v">{float(icl.get("ripe_crops_per_hour", 0)):.1f} -&gt; {float(bcl.get("ripe_crops_per_hour", 0)):.1f}</div></div>',
                f'<div class="kpi"><div class="kpi-k">Planted Crops</div><div class="kpi-v">{int(icl.get("planted_crops", 0))} -&gt; {int(bcl.get("planted_crops", 0))}</div></div>',
                f'<div class="kpi"><div class="kpi-k">Hydrated / Penalized</div><div class="kpi-v">{int(bcl.get("hydrated_crops", 0))} / {int(bcl.get("penalized_crops", 0))}</div></div>',
            ])
        elif isinstance(iml, dict) and isinstance(bml, dict):
            wo_kpis.extend([
                f'<div class="kpi"><div class="kpi-k">Dark Cells</div><div class="kpi-v">{int(iml.get("spawnable_dark_cells", 0))} -&gt; {int(bml.get("spawnable_dark_cells", 0))}</div></div>',
                f'<div class="kpi"><div class="kpi-k">Lanterns Placed</div><div class="kpi-v">{int(bml.get("lanterns_placed", 0))}</div></div>',
                f'<div class="kpi"><div class="kpi-k">Spawn-Proof</div><div class="kpi-v"><span class="badge {"badge-ok" if bml.get("is_spawn_proof") else "badge-fail"}">{"PASS" if bml.get("is_spawn_proof") else "DARK"}</span></div></div>',
            ])
        elif wo_obj in ("mob_farm", "mob_farm_patch") and isinstance(imf, dict) and isinstance(bmf, dict):
            wo_kpis.extend([
                f'<div class="kpi"><div class="kpi-k">Spawns/hr</div><div class="kpi-v">{float(imf.get("estimated_spawns_per_hour", 0)):.1f} -&gt; {float(bmf.get("estimated_spawns_per_hour", 0)):.1f}</div></div>',
                f'<div class="kpi"><div class="kpi-k">Interior Cells</div><div class="kpi-v">{int(imf.get("interior_spawn_cells", 0))} -&gt; {int(bmf.get("interior_spawn_cells", 0))}</div></div>',
                f'<div class="kpi"><div class="kpi-k">Exterior Leaks</div><div class="kpi-v">{int(imf.get("exterior_leak_cells", 0))} -&gt; {int(bmf.get("exterior_leak_cells", 0))}</div></div>',
            ])
        elif isinstance(isp, dict) and isinstance(bsp, dict):
            wo_kpis.extend([
                f'<div class="kpi"><div class="kpi-k">Dark Cells</div><div class="kpi-v">{int(isp.get("spawnable_dark_cells", 0))} -&gt; {int(bsp.get("spawnable_dark_cells", 0))}</div></div>',
                f'<div class="kpi"><div class="kpi-k">Proof Blocks</div><div class="kpi-v">{int(bsp.get("proof_blocks_used", 0))}</div></div>',
                f'<div class="kpi"><div class="kpi-k">Spawn-Proof</div><div class="kpi-v"><span class="badge {"badge-ok" if bsp.get("is_spawn_proof") else "badge-fail"}">{"PASS" if bsp.get("is_spawn_proof") else "DARK"}</span></div></div>',
            ])
        hist_rows = "".join(
            "<tr>"
            f'<td class="num">{int(pt.get("evaluation", 0))}</td>'
            f'<td class="num">{float(pt.get("score", 0.0)):.2f}</td>'
            f'<td class="num">{float(pt.get("metric", 0.0)):.2f}</td>'
            f'<td class="mono">{html.escape(str(pt.get("note", "")))}</td>'
            "</tr>"
            for pt in wo_hist[:32]
            if isinstance(pt, dict)
        ) or '<tr><td colspan="4" class="muted">No optimization history checkpoints recorded.</td></tr>'
        world_opt_section_html = (
            '<section class="cad-section page-break" id="sec-world-opt">'
            '<div class="sec-hdr"><h2>13 // WORLD-LOGIC OPTIMIZATION SUMMARY</h2>'
            f'<span class="sec-meta">Objective: {html.escape(wo_obj)} | {wo_ev} eval(s) | {wo_chg} block(s) changed</span></div>'
            f'<div class="kpi-grid">{"".join(wo_kpis)}</div>'
            f'{_embed_svg_scoped(wo_svg, "svg-world-opt")}'
            f'<div class="sub-block"><div class="sub-title">Optimization History ({len(wo_hist)} checkpoint(s))</div>'
            '<table class="cad-table compact"><thead><tr><th class="num">Eval</th><th class="num">Score</th>'
            '<th class="num">Metric</th><th>Note</th></tr></thead>'
            f'<tbody>{hist_rows}</tbody></table></div>'
            "</section>"
        )

    def _wrap_viewport(inner_html: str, vp_id: str) -> str:
        return (
            f'<div class="svg-viewport" data-viewport="{html.escape(vp_id)}">'
            '<div class="vp-toolbar no-print">'
            '<button type="button" class="vp-btn" data-vp-action="out">-</button>'
            '<span class="vp-zoom">100%</span>'
            '<button type="button" class="vp-btn" data-vp-action="in">+</button>'
            '<button type="button" class="vp-btn" data-vp-action="reset">Reset</button>'
            '<span class="vp-hint">Scroll to zoom | Drag to pan | Click net to highlight</span>'
            "</div>"
            f'<div class="vp-stage">{inner_html}</div>'
            "</div>"
        )

    return f"""<!DOCTYPE html>
<html lang="en" data-theme="dark">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{html.escape(report_title)} - RSEngineMC Engineering Report</title>
<style>
  :root, [data-theme="dark"] {{
    --bg: #0a0f1a;
    --panel: #111827;
    --panel-alt: #0d1422;
    --fg: #e5edf8;
    --muted: #8fa1ba;
    --border: #253247;
    --border-strong: #3a4f6e;
    --accent: #38bdf8;
    --ok: #22c55e;
    --warn: #f59e0b;
    --fail: #ef4444;
    --code-bg: #162033;
    --sans: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
    --mono: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  }}
  [data-theme="light"] {{
    --bg: #f4f6fa;
    --panel: #ffffff;
    --panel-alt: #f8fafc;
    --fg: #0f172a;
    --muted: #475569;
    --border: #cbd5e1;
    --border-strong: #64748b;
    --accent: #0284c7;
    --ok: #15803d;
    --warn: #b45309;
    --fail: #b91c1c;
    --code-bg: #e2e8f0;
  }}
  * {{ box-sizing: border-box; }}
  html, body {{
    margin: 0;
    padding: 0;
    background: var(--bg);
    color: var(--fg);
    font-family: var(--sans);
    font-size: 13px;
    line-height: 1.45;
  }}
  .page {{
    max-width: 1220px;
    margin: 0 auto;
    padding: 18px 20px 36px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }}
  .title-block {{
    background: var(--panel);
    border: 2px solid var(--border-strong);
    padding: 0;
  }}
  .tb-top {{
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border);
  }}
  .tb-kicker {{
    font-family: var(--mono);
    font-size: 10px;
    letter-spacing: 0.12em;
    color: var(--accent);
    text-transform: uppercase;
    margin-bottom: 3px;
  }}
  .tb-title {{
    margin: 0;
    font-size: 20px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }}
  .tb-actions {{
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }}
  .tb-grid {{
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    border-top: 0;
  }}
  .tb-cell {{
    padding: 9px 12px;
    border-right: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
  }}
  .tb-cell:last-child {{ border-right: 0; }}
  .tb-k {{
    font-family: var(--mono);
    font-size: 9.5px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }}
  .tb-v {{
    font-family: var(--mono);
    font-size: 12.5px;
    font-weight: 700;
    margin-top: 2px;
    word-break: break-word;
  }}
  .tb-ports {{
    padding: 8px 14px;
    font-family: var(--mono);
    font-size: 11px;
    color: var(--muted);
    background: var(--panel-alt);
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 10px;
  }}
  .cad-section {{
    background: var(--panel);
    border: 1px solid var(--border);
    padding: 14px 16px;
  }}
  .sec-hdr {{
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
    border-bottom: 1px solid var(--border);
    padding-bottom: 8px;
    margin-bottom: 12px;
  }}
  .sec-hdr h2 {{
    margin: 0;
    font-family: var(--mono);
    font-size: 12.5px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--accent);
  }}
  .sec-meta {{
    font-family: var(--mono);
    font-size: 11px;
    color: var(--muted);
  }}
  .svg-frame {{
    width: 100%;
    overflow-x: auto;
    border: 1px solid var(--border);
    background: #070b14;
  }}
  .svg-frame svg {{
    width: 100%;
    height: auto;
    display: block;
  }}
  .svg-pair {{
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 12px;
    margin-bottom: 12px;
  }}
  @media (max-width: 900px) {{
    .svg-pair {{ grid-template-columns: 1fr; }}
  }}
  .kpi-grid {{
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 8px;
    margin-bottom: 12px;
  }}
  .kpi {{
    background: var(--panel-alt);
    border: 1px solid var(--border);
    padding: 8px 10px;
  }}
  .kpi-k {{
    font-family: var(--mono);
    font-size: 9.5px;
    text-transform: uppercase;
    color: var(--muted);
  }}
  .kpi-v {{
    font-family: var(--mono);
    font-size: 15px;
    font-weight: 700;
    margin-top: 2px;
  }}
  .toolbar-row {{
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
  }}
  .tabs {{
    display: flex;
    gap: 6px;
  }}
  .bom-controls {{
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }}
  .bom-input, .bom-select {{
    background: var(--panel-alt);
    color: var(--fg);
    border: 1px solid var(--border-strong);
    padding: 5px 9px;
    font-family: var(--mono);
    font-size: 11px;
  }}
  .bom-input {{ min-width: 170px; }}
  .bom-input:focus, .bom-select:focus {{
    outline: none;
    border-color: var(--accent);
  }}
  .bom-filter-status {{
    font-family: var(--mono);
    font-size: 10.5px;
    color: var(--muted);
  }}
  .slicer-controls {{
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }}
  .slicer-lbl {{
    font-family: var(--mono);
    font-size: 10.5px;
    color: var(--muted);
    text-transform: uppercase;
  }}
  .slicer-range {{
    width: 180px;
    accent-color: var(--accent);
    cursor: pointer;
  }}
  .crit-row td {{
    background: rgba(56, 189, 248, 0.08);
  }}
  button {{
    background: var(--panel-alt);
    color: var(--fg);
    border: 1px solid var(--border-strong);
    padding: 5px 11px;
    font-family: var(--mono);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
  }}
  button:hover {{
    border-color: var(--accent);
    color: var(--accent);
  }}
  button.active {{
    background: var(--accent);
    color: #07101d;
    border-color: var(--accent);
  }}
  .cad-table {{
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }}
  .cad-table th, .cad-table td {{
    border: 1px solid var(--border);
    padding: 6px 9px;
    text-align: left;
    vertical-align: top;
  }}
  .cad-table th {{
    background: var(--panel-alt);
    font-family: var(--mono);
    font-size: 10.5px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
  }}
  .cad-table.compact td, .cad-table.compact th {{
    padding: 4px 8px;
    font-size: 11.5px;
  }}
  .num {{
    text-align: right;
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
  }}
  .mono {{ font-family: var(--mono); }}
  .muted {{ color: var(--muted); }}
  code {{
    font-family: var(--mono);
    font-size: 11.5px;
    background: var(--code-bg);
    padding: 1px 5px;
  }}
  .badge {{
    display: inline-block;
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 700;
    padding: 2px 7px;
    border: 1px solid var(--border-strong);
    letter-spacing: 0.04em;
  }}
  .badge-ok {{ color: var(--ok); border-color: var(--ok); }}
  .badge-warn {{ color: var(--warn); border-color: var(--warn); }}
  .badge-fail {{ color: var(--fail); border-color: var(--fail); }}
  .badge-info {{ color: var(--accent); border-color: var(--accent); }}
  .badge-neutral {{ color: var(--muted); border-color: var(--border-strong); }}
  .sub-block {{ margin-top: 12px; }}
  .sub-title {{
    font-family: var(--mono);
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    color: var(--muted);
    margin-bottom: 6px;
  }}
  .findings-list {{
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 12px;
  }}
  .code-box {{
    margin: 0;
    padding: 10px 12px;
    background: var(--panel-alt);
    border: 1px solid var(--border);
    font-family: var(--mono);
    font-size: 11px;
    line-height: 1.45;
    max-height: 280px;
    overflow: auto;
    white-space: pre;
  }}
  .report-footer {{
    font-family: var(--mono);
    font-size: 10.5px;
    color: var(--muted);
    text-align: right;
    padding-top: 4px;
  }}
  .svg-viewport {{
    position: relative;
    border: 1px solid var(--border);
    background: var(--panel-alt);
    overflow: hidden;
  }}
  .vp-toolbar {{
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
    font-family: var(--mono);
    font-size: 10.5px;
  }}
  .vp-btn {{
    padding: 2px 7px;
    font-size: 10.5px;
  }}
  .vp-zoom {{
    min-width: 40px;
    text-align: center;
    color: var(--accent);
    font-weight: 700;
  }}
  .vp-hint {{
    margin-left: auto;
    color: var(--muted);
    font-size: 10px;
  }}
  .vp-stage {{
    overflow: hidden;
    cursor: grab;
    transform-origin: 0 0;
  }}
  .vp-stage.dragging {{ cursor: grabbing; }}
  .vp-stage > svg {{
    display: block;
    width: 100%;
    height: auto;
    transform-origin: 0 0;
  }}
  .cad-card {{
    border: 1px solid var(--border);
    background: var(--panel-alt);
    margin-top: 10px;
  }}
  .cad-card-summary {{
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 8px 12px;
    cursor: pointer;
    font-family: var(--mono);
    font-size: 11.5px;
    font-weight: 700;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
    user-select: none;
  }}
  .cad-card-body {{ padding: 10px 12px; }}
  [data-net-id] {{ cursor: pointer; }}
  .net-highlighted {{
    outline: 2px solid #f59e0b;
    filter: drop-shadow(0 0 4px #f59e0b);
    opacity: 1 !important;
  }}
  tr.net-highlighted {{
    background: rgba(245, 158, 11, 0.18) !important;
    outline: none;
  }}
  .net-dimmed {{ opacity: 0.25; }}
  @media (max-width: 820px) {{
    .tb-grid, .kpi-grid {{ grid-template-columns: repeat(2, 1fr); }}
  }}
  @media print {{
    :root, [data-theme="dark"], [data-theme="light"] {{
      --bg: #ffffff;
      --panel: #ffffff;
      --panel-alt: #f8fafc;
      --fg: #0f172a;
      --muted: #475569;
      --border: #94a3b8;
      --border-strong: #334155;
      --code-bg: #e2e8f0;
    }}
    body {{ background: #ffffff; color: #0f172a; }}
    .no-print {{ display: none !important; }}
    .page {{ max-width: 100%; padding: 0; gap: 12px; }}
    .cad-section, .title-block {{ break-inside: avoid; page-break-inside: avoid; }}
    .page-break {{ break-before: page; page-break-before: always; }}
  }}
</style>
</head>
<body>
<div class="page">
  <header class="title-block">
    <div class="tb-top">
      <div>
        <div class="tb-kicker">RSEngineMC // Offline CAD Engineering Datasheet</div>
        <h1 class="tb-title">{html.escape(report_title)}</h1>
      </div>
      <div class="tb-actions">
        <span class="badge badge-info">{html.escape(eff_ver)}</span>
        <span class="badge {hdr_badge_cls}">{html.escape(hdr_badge_txt)}</span>
        <button type="button" id="btn-theme" class="no-print">Light Theme</button>
        <button type="button" id="btn-print" class="no-print">Print / PDF</button>
      </div>
    </div>
    <div class="tb-grid">
      <div class="tb-cell"><div class="tb-k">Dimensions (WxHxD)</div><div class="tb-v">{span_x}x{span_y}x{span_z}</div></div>
      <div class="tb-cell"><div class="tb-k">Bounding Volume</div><div class="tb-v">{volume} b^3</div></div>
      <div class="tb-cell"><div class="tb-k">Blocks</div><div class="tb-v">{len(blocks)}</div></div>
      <div class="tb-cell"><div class="tb-k">Entities</div><div class="tb-v">{len(entities)}</div></div>
      <div class="tb-cell"><div class="tb-k">Ports (IN / OUT)</div><div class="tb-v">{len(in_ports)} / {len(out_ports)}</div></div>
      <div class="tb-cell"><div class="tb-k">Generated (UTC)</div><div class="tb-v">{html.escape(ts_utc)}</div></div>
    </div>
    <div class="tb-ports">
      <span>INPUTS: {html.escape(in_names_s)}</span>
      <span>OUTPUTS: {html.escape(out_names_s)}</span>
    </div>
  </header>

  <section class="cad-section" id="sec-sixview">
    <div class="sec-hdr">
      <h2>02 // 6-VIEW ORTHOGRAPHIC &amp; ISOMETRIC BLUEPRINT</h2>
      <span class="sec-meta">Top (+Y) | Front (South) | Right (East) | Left (West) | Iso NE | Iso SW</span>
    </div>
    {sixview_body_html}
    {y_slicer_html}
  </section>

  <section class="cad-section page-break" id="sec-wiring">
    <div class="sec-hdr">
      <h2>03 // 2D EDA REDSTONE WIRING SCHEMATIC</h2>
      <span class="sec-meta">Vector Component Symbols | Manhattan Signal Nets (SS 0..15) | STA CritPath {sta_crit_gt} GT</span>
    </div>
    {_wrap_viewport(_embed_svg_scoped(wiring_svg, "svg-wiring"), "wiring")}
  </section>

  <section class="cad-section page-break" id="sec-bom">
    <div class="sec-hdr">
      <h2>04 // SURVIVAL BILL OF MATERIALS &amp; Y-LAYER BREAKDOWN</h2>
      <span class="sec-meta">{int(bom["total_blocks"])} blocks | {int(bom["total_stacks"])} stacks | {int(bom["total_shulker_boxes"])} Shulker Box(es)</span>
    </div>
    <div class="kpi-grid">
      <div class="kpi"><div class="kpi-k">Total Blocks</div><div class="kpi-v">{int(bom["total_blocks"])}</div></div>
      <div class="kpi"><div class="kpi-k">Unique Types</div><div class="kpi-v">{int(bom["unique_blocks"])}</div></div>
      <div class="kpi"><div class="kpi-k">Block Stacks</div><div class="kpi-v">{int(bom["total_stacks"])}</div></div>
      <div class="kpi"><div class="kpi-k">Shulkers (Blocks)</div><div class="kpi-v">{int(bom["shulker_boxes"])}</div></div>
      <div class="kpi"><div class="kpi-k">Container Cargo</div><div class="kpi-v">{int(bom["total_container_items"])}</div></div>
      <div class="kpi"><div class="kpi-k">Total Shulkers</div><div class="kpi-v">{int(bom["total_shulker_boxes"])}</div></div>
    </div>
    <div class="toolbar-row no-print">
      <div class="tabs">
        <button type="button" class="tab-btn active" data-tab="bom-total">Total Materials</button>
        <button type="button" class="tab-btn" data-tab="bom-layers">By Y-Layer</button>
        {cargo_tab_btn}
      </div>
      <div class="bom-controls">
        <input type="search" id="bom-search" class="bom-input" placeholder="Search BOM materials..." aria-label="Filter BOM materials" />
        <select id="bom-layer-filter" class="bom-select" aria-label="Filter by Y layer">{"".join(bom_layer_options_html)}</select>
        <span id="bom-filter-status" class="bom-filter-status"></span>
        <button type="button" id="btn-copy-csv">Copy CSV</button>
      </div>
    </div>
    <div class="tab-panel" id="bom-total">
      <table class="cad-table">
        <thead><tr><th>Block</th><th class="num">Count</th><th class="num">Stack Size</th><th class="num">Stacks</th><th>Survival Format</th></tr></thead>
        <tbody>{"".join(bom_total_rows_html)}</tbody>
      </table>
    </div>
    <div class="tab-panel" id="bom-layers" hidden>
      <table class="cad-table">
        <thead><tr><th>Layer</th><th class="num">Blocks</th><th class="num">Stacks</th><th>Materials</th></tr></thead>
        <tbody>{"".join(bom_layer_rows_html)}</tbody>
      </table>
    </div>
    {cargo_panel_html}
    {entity_roster_html}
  </section>

  {waveform_section_html}
  {standalone_phase_section_html}
  {compat_section_html}
  {diff_section_html}
  {delay_matrix_section_html}
  {footprint_section_html}
  {sta_drc_section_html}
  {cannon_section_html}
  {mace_section_html}
  {world_opt_section_html}

  <footer class="report-footer">
    RSEngineMC Offline Engineering Report | Target: {html.escape(eff_ver)} | Generated {html.escape(ts_utc)}
  </footer>
</div>
<script type="application/json" id="bom-csv-data">{bom_csv_json}</script>
<script type="application/json" id="diff-patch-data">{diff_patch_json}</script>
<script type="application/json" id="waveform-vcd-data">{waveform_vcd_json}</script>
<script type="application/json" id="waveform-vcd-filename">{vcd_filename_json}</script>
<script>
(function() {{
  var root = document.documentElement;
  var themeBtn = document.getElementById("btn-theme");
  if (themeBtn) {{
    themeBtn.addEventListener("click", function() {{
      var cur = root.getAttribute("data-theme") === "light" ? "dark" : "light";
      root.setAttribute("data-theme", cur);
      themeBtn.textContent = cur === "light" ? "Dark Theme" : "Light Theme";
    }});
  }}
  var printBtn = document.getElementById("btn-print");
  if (printBtn) {{
    printBtn.addEventListener("click", function() {{ window.print(); }});
  }}
  function selectTabInScope(scopeEl, target) {{
    var sBtns = scopeEl.querySelectorAll(".tab-btn");
    var sPanels = scopeEl.querySelectorAll(".tab-panel");
    sBtns.forEach(function(b) {{ b.classList.toggle("active", b.getAttribute("data-tab") === target); }});
    sPanels.forEach(function(p) {{ p.hidden = (p.id !== target); }});
  }}
  var tabBtns = document.querySelectorAll(".tab-btn");
  tabBtns.forEach(function(btn) {{
    btn.addEventListener("click", function() {{
      var scopeEl = btn.closest(".cad-section") || document;
      selectTabInScope(scopeEl, btn.getAttribute("data-tab"));
      if (scopeEl.id === "sec-bom") {{
        applyBomFilters();
      }}
    }});
  }});
  var bomSec = document.getElementById("sec-bom");
  var bomPanels = bomSec ? bomSec.querySelectorAll(".tab-panel") : [];
  var bomSearch = document.getElementById("bom-search");
  var bomLayerSel = document.getElementById("bom-layer-filter");
  var bomStatus = document.getElementById("bom-filter-status");
  function applyBomFilters() {{
    var q = (bomSearch ? bomSearch.value : "").trim().toLowerCase();
    var yVal = bomLayerSel ? bomLayerSel.value : "all";
    var activePanel = null;
    bomPanels.forEach(function(p) {{ if (!p.hidden) activePanel = p; }});
    var shown = 0, total = 0;
    bomPanels.forEach(function(p) {{
      var isLayers = p.id === "bom-layers";
      var rows = p.querySelectorAll("tbody tr[data-item]");
      rows.forEach(function(tr) {{
        var txt = (tr.getAttribute("data-item") || "").toLowerCase();
        var ry = tr.getAttribute("data-y");
        var okText = !q || txt.indexOf(q) !== -1;
        var okLayer = !isLayers || yVal === "all" || ry === yVal;
        var vis = okText && okLayer;
        tr.hidden = !vis;
        if (p === activePanel) {{
          total += 1;
          if (vis) shown += 1;
        }}
      }});
    }});
    if (bomStatus) {{
      bomStatus.textContent = (q || yVal !== "all") ? (shown + "/" + total + " rows") : "";
    }}
  }}
  if (bomSearch) {{
    bomSearch.addEventListener("input", applyBomFilters);
  }}
  if (bomLayerSel) {{
    bomLayerSel.addEventListener("change", function() {{
      if (bomLayerSel.value !== "all" && bomSec) {{
        selectTabInScope(bomSec, "bom-layers");
      }}
      applyBomFilters();
    }});
  }}
  function wireCopyButton(btnId, dataId, idleLabel, doneLabel) {{
    var btn = document.getElementById(btnId);
    var el = document.getElementById(dataId);
    if (!btn || !el) return;
    var textVal = JSON.parse(el.textContent || '""');
    btn.addEventListener("click", function() {{
      function done() {{
        btn.textContent = doneLabel;
        setTimeout(function() {{ btn.textContent = idleLabel; }}, 1500);
      }}
      if (navigator.clipboard && navigator.clipboard.writeText) {{
        navigator.clipboard.writeText(textVal).then(done, function() {{
          var ta = document.createElement("textarea");
          ta.value = textVal;
          document.body.appendChild(ta);
          ta.select();
          document.execCommand("copy");
          document.body.removeChild(ta);
          done();
        }});
      }} else {{
        var ta = document.createElement("textarea");
        ta.value = textVal;
        document.body.appendChild(ta);
        ta.select();
        document.execCommand("copy");
        document.body.removeChild(ta);
        done();
      }}
    }});
  }}
  wireCopyButton("btn-copy-csv", "bom-csv-data", "Copy CSV", "Copied CSV");
  wireCopyButton("btn-copy-patch", "diff-patch-data", "Copy Patch", "Copied Patch");
  var vcdBtn = document.getElementById("btn-download-vcd");
  var vcdEl = document.getElementById("waveform-vcd-data");
  var vcdFnEl = document.getElementById("waveform-vcd-filename");
  if (vcdBtn && vcdEl) {{
    vcdBtn.addEventListener("click", function() {{
      var vcdTxt = JSON.parse(vcdEl.textContent || '""');
      var vcdName = vcdFnEl ? JSON.parse(vcdFnEl.textContent || '"waveform.vcd"') : "waveform.vcd";
      var blob = new Blob([vcdTxt], {{type: "text/plain;charset=utf-8"}});
      var url = URL.createObjectURL(blob);
      var a = document.createElement("a");
      a.href = url;
      a.download = vcdName;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      setTimeout(function() {{ URL.revokeObjectURL(url); }}, 1000);
    }});
  }}
  var ySlider = document.getElementById("y-slicer-range");
  var yMode = document.getElementById("y-slicer-mode");
  var yLabel = document.getElementById("y-slicer-label");
  var yWrap = document.getElementById("svg-y-slicer");
  function updateYSlicer() {{
    if (!ySlider || !yWrap) return;
    var curY = parseInt(ySlider.value, 10);
    var single = !!(yMode && yMode.value === "single");
    var groups = yWrap.querySelectorAll("g[data-layer-y]");
    var shown = 0;
    groups.forEach(function(g) {{
      var ly = parseInt(g.getAttribute("data-layer-y"), 10);
      var vis = single ? (ly === curY) : (ly <= curY);
      g.style.display = vis ? "" : "none";
      if (vis) shown += 1;
    }});
    if (yLabel) {{
      yLabel.textContent = (single ? ("Y = " + curY) : ("Y <= " + curY)) + " (" + shown + "/" + groups.length + " layers)";
    }}
  }}
  if (ySlider) {{
    ySlider.addEventListener("input", updateYSlicer);
    if (yMode) yMode.addEventListener("change", updateYSlicer);
    updateYSlicer();
  }}
  // Interactive offline wheel-zoom + drag-pan on SVG viewports
  var viewports = document.querySelectorAll(".svg-viewport");
  viewports.forEach(function(vp) {{
    var stage = vp.querySelector(".vp-stage");
    var svgEl = stage ? stage.querySelector("svg") : null;
    var zoomReadout = vp.querySelector(".vp-zoom");
    if (!stage || !svgEl) return;
    var scale = 1.0, tx = 0.0, ty = 0.0;
    var dragging = false, startX = 0, startY = 0;
    function applyTransform() {{
      svgEl.style.transform = "translate(" + tx.toFixed(1) + "px, " + ty.toFixed(1) + "px) scale(" + scale.toFixed(3) + ")";
      if (zoomReadout) zoomReadout.textContent = Math.round(scale * 100) + "%";
    }}
    function zoomBy(factor, cx, cy) {{
      var next = Math.max(0.5, Math.min(5.0, scale * factor));
      var ratio = next / scale;
      tx = cx - (cx - tx) * ratio;
      ty = cy - (cy - ty) * ratio;
      scale = next;
      applyTransform();
    }}
    stage.addEventListener("wheel", function(ev) {{
      ev.preventDefault();
      var rect = stage.getBoundingClientRect();
      var cx = ev.clientX - rect.left;
      var cy = ev.clientY - rect.top;
      zoomBy(ev.deltaY < 0 ? 1.15 : (1.0 / 1.15), cx, cy);
    }}, {{ passive: false }});
    stage.addEventListener("mousedown", function(ev) {{
      if (ev.button !== 0) return;
      dragging = true;
      startX = ev.clientX - tx;
      startY = ev.clientY - ty;
      stage.classList.add("dragging");
    }});
    window.addEventListener("mousemove", function(ev) {{
      if (!dragging) return;
      tx = ev.clientX - startX;
      ty = ev.clientY - startY;
      applyTransform();
    }});
    window.addEventListener("mouseup", function() {{
      if (!dragging) return;
      dragging = false;
      stage.classList.remove("dragging");
    }});
    stage.addEventListener("dblclick", function() {{
      scale = 1.0; tx = 0.0; ty = 0.0; applyTransform();
    }});
    vp.querySelectorAll(".vp-btn").forEach(function(btn) {{
      btn.addEventListener("click", function() {{
        var act = btn.getAttribute("data-vp-action");
        var rect = stage.getBoundingClientRect();
        if (act === "in") zoomBy(1.25, rect.width * 0.5, rect.height * 0.5);
        else if (act === "out") zoomBy(0.8, rect.width * 0.5, rect.height * 0.5);
        else {{ scale = 1.0; tx = 0.0; ty = 0.0; applyTransform(); }}
      }});
    }});
  }});
  // Click-to-highlight connected nets across SVGs and Netlist tables
  var activeNetId = null;
  function setHighlightedNet(netId) {{
    activeNetId = (activeNetId === netId) ? null : netId;
    var allNetEls = document.querySelectorAll("[data-net-id]");
    allNetEls.forEach(function(el) {{
      if (!activeNetId) {{
        el.classList.remove("net-highlighted", "net-dimmed");
      }} else if (el.getAttribute("data-net-id") === activeNetId) {{
        el.classList.add("net-highlighted");
        el.classList.remove("net-dimmed");
      }} else {{
        el.classList.remove("net-highlighted");
        el.classList.add("net-dimmed");
      }}
    }});
  }}
  document.addEventListener("click", function(ev) {{
    var target = ev.target && ev.target.closest ? ev.target.closest("[data-net-id]") : null;
    if (target) {{
      setHighlightedNet(target.getAttribute("data-net-id"));
    }} else if (activeNetId && ev.target && ev.target.closest && !ev.target.closest(".vp-toolbar")) {{
      setHighlightedNet(null);
    }}
  }});
}})();
</script>
</body>
</html>"""
