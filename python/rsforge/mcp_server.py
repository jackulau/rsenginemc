"""Zero-dependency Model Context Protocol (MCP) server for RSEngineMC (Code Mode + Full Legacy + HTTP).

Default Code-Mode architecture exposes only 3 composable tools (`search`, `describe`, `execute`)
plus MCP resources (`rsenginemc://...`), reducing schema token overhead by ~95% while enabling
single-roundtrip multi-step Python pipelines over a persistent circuit store.

Run via:
    python -m rsforge.mcp_server                          # stdio Code Mode (default)
    python -m rsforge.mcp_server --mode full              # stdio Legacy full rs_* tool list
    python -m rsforge.mcp_server --http 127.0.0.1:4312    # loopback Streamable HTTP MCP endpoint
"""

from __future__ import annotations

import argparse
import ast
import base64
import collections
import copy
import difflib
import errno
import fnmatch
import glob as _glob
import io
import itertools
import json
import math
import queue
import re
import statistics
import sys
import threading
import time
import traceback
import uuid
import xml.etree.ElementTree as _ET
import zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any, Dict, Iterable, List, Optional, Sequence, Tuple
from urllib.parse import urlparse

from .bench import run_benchmarks
from .client import RedstoneEngine
from .dsl import (
    CircuitBuilder,
    align_to_chunk,
    analyze_redstone_nets,
    analyze_timing_paths,
    apply_mcfunction_patch,
    auto_ports,
    check_piston_push_chains,
    circuit_bom,
    circuit_footprint,
    compose_circuits,
    crop_circuit,
    detect_combinational_loops,
    diff_bom,
    diff_mcfunction_patch,
    diff_waveforms,
    export_vcd,
    find_blocks,
    find_slime_seeds,
    is_slime_chunk,
    items_for_signal_strength,
    measure_propagation_matrix,
    mirror_circuit,
    normalize_origin,
    parse_vcd,
    patch_circuit_blocks,
    replace_blocks,
    rotate_circuit,
    tile_circuit,
    transform_circuit_dict,
    vcd_to_actions,
)
from .export import (
    decode_studio_url,
    export_datapack,
    export_html_report,
    export_mcfunction,
    export_sponge_schem,
    resolve_datapack_pack_format,
    studio_url,
)
from .schematics import (
    export_litematic,
    extract_region_mca,
    inject_region_mca,
    inspect_region_mca,
    inspect_schematic,
    load_any_schematic,
    load_datapack,
    save_mcstructure,
    save_structure_nbt,
    write_region_mca,
)
from .visualizer import (
    PHASE_META,
    format_waveform_ascii,
    render_chunk_footprint_svg,
    render_waveform_diff_svg,
    render_contact_sheet_svg,
    render_diff_svg,
    render_html_report,
    render_html_viewer,
    render_isometric_svg,
    render_netlist_svg,
    render_six_view_svg,
    render_slice_ascii,
    render_waveform_svg,
    render_wiring_schematic_svg,
)


_SUPPORTED_PROTOCOL_VERSIONS = ("2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05")
_MAX_HTTP_BODY_BYTES = 10 * 1024 * 1024

_VALID_VERSION_PROFILES: Tuple[str, ...] = (
    "java_beta_1_7",
    "java_1_5",
    "java_1_8",
    "java_1_11",
    "java_1_13",
    "java_1_16",
    "java_1_18",
    "java_1_21",
    "java_1_21_4",
    "java_1_21_exp",
    "java_26_1",
    "bedrock_1_21",
)

_VERSION_ALIAS_TO_CANONICAL: Dict[str, str] = {
    "java_beta_1_7": "java_beta_1_7",
    "beta_1_7_3": "java_beta_1_7",
    "beta_1_7": "java_beta_1_7",
    "b1_7_3": "java_beta_1_7",
    "beta": "java_beta_1_7",
    "java_1_5": "java_1_5",
    "1_5": "java_1_5",
    "1_6": "java_1_5",
    "1_7": "java_1_5",
    "1_7_10": "java_1_5",
    "java_1_7": "java_1_5",
    "java_1_8": "java_1_8",
    "1_8": "java_1_8",
    "1_8_9": "java_1_8",
    "1_9": "java_1_8",
    "1_10": "java_1_8",
    "java_1_11": "java_1_11",
    "1_11": "java_1_11",
    "1_12": "java_1_11",
    "1_12_2": "java_1_11",
    "java_1_12": "java_1_11",
    "java_1_13": "java_1_13",
    "1_13": "java_1_13",
    "1_14": "java_1_13",
    "1_14_4": "java_1_13",
    "1_15": "java_1_13",
    "1_15_2": "java_1_13",
    "java_1_14": "java_1_13",
    "java_1_15": "java_1_13",
    "java_1_16": "java_1_16",
    "1_16": "java_1_16",
    "1_16_5": "java_1_16",
    "1_17": "java_1_16",
    "1_17_1": "java_1_16",
    "java_1_17": "java_1_16",
    "java_1_18": "java_1_18",
    "1_18": "java_1_18",
    "1_18_2": "java_1_18",
    "1_19": "java_1_18",
    "1_19_4": "java_1_18",
    "1_20": "java_1_18",
    "1_20_4": "java_1_18",
    "java_1_19": "java_1_18",
    "java_1_20": "java_1_18",
    "java_1_21": "java_1_21",
    "1_21": "java_1_21",
    "1_21_0": "java_1_21",
    "1_21_1": "java_1_21",
    "java_1_21_1": "java_1_21",
    "java_1_21_4": "java_1_21_4",
    "1_21_2": "java_1_21_4",
    "1_21_3": "java_1_21_4",
    "1_21_4": "java_1_21_4",
    "1_21_5": "java_1_21_4",
    "1_21_6": "java_1_21_4",
    "1_21_7": "java_1_21_4",
    "1_21_8": "java_1_21_4",
    "java_1_21_2": "java_1_21_4",
    "java_1_21_5": "java_1_21_4",
    "java_1_21_6": "java_1_21_4",
    "java_1_21_exp": "java_1_21_exp",
    "java_1_21_experimental": "java_1_21_exp",
    "experimental": "java_1_21_exp",
    "redstone_experiments": "java_1_21_exp",
    "java_26_1": "java_26_1",
    "26_1": "java_26_1",
    "26_2": "java_26_1",
    "java_26": "java_26_1",
    "1_21_9": "java_26_1",
    "1_21_10": "java_26_1",
    "1_21_11": "java_26_1",
    "java_1_21_9": "java_26_1",
    "java_1_21_11": "java_26_1",
    "copper_age": "java_26_1",
    "tiny_takeover": "java_26_1",
    "java": "java_26_1",
    "latest": "java_26_1",
    "bedrock_1_21": "bedrock_1_21",
    "bedrock": "bedrock_1_21",
    "mcbe": "bedrock_1_21",
    "pe": "bedrock_1_21",
    "be": "bedrock_1_21",
}


def _validate_version_id(version: Optional[str]) -> Optional[str]:
    if version is None:
        return None
    raw = str(version).strip()
    norm = raw.lower().replace("-", "_").replace(".", "_")
    if norm in _VERSION_ALIAS_TO_CANONICAL:
        return _VERSION_ALIAS_TO_CANONICAL[norm]
    close = difflib.get_close_matches(norm, list(_VALID_VERSION_PROFILES), n=3, cutoff=0.4)
    did_you_mean = f" Did you mean: {', '.join(close)}?" if close else ""
    raise ValueError(
        f"Invalid version '{raw}'.{did_you_mean} Valid profiles ({len(_VALID_VERSION_PROFILES)}): {', '.join(_VALID_VERSION_PROFILES)}."
    )


class _ResourceNotFoundError(Exception):
    """Raised when a requested MCP resource URI does not exist (-32002)."""


# =============================================================================
# 1. CODE-MODE TOOLS (3 ultra-lean composable tools)
# =============================================================================

CODE_MODE_TOOLS: List[Dict[str, Any]] = [
    {
        "name": "search",
        "description": (
            "Progressive discovery across RSEngineMC namespaces "
            "(templates, versions, circuit, sim, viz, verify, trials, world, optimize, timeline, jit, bench, io, mc, store, dsl). "
            "Returns matching methods with concise 1-line summaries."
        ),
        "annotations": {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Optional case-insensitive keyword filter across names, namespaces, tags, and summaries.",
                },
                "namespace": {
                    "type": "string",
                    "description": "Optional namespace filter (e.g. 'world', 'verify', 'sim', 'optimize', 'bench', 'templates', 'dsl').",
                },
            },
        },
    },
    {
        "name": "describe",
        "description": (
            "Return exact typed signature, parameter docs, return structure, and a concise Python snippet "
            "for any method or namespace (e.g. 'world.analyze', 'optimize.hill_climb', 'bench.run', 'world', 'dsl')."
        ),
        "annotations": {
            "readOnlyHint": True,
            "destructiveHint": False,
            "idempotentHint": True,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "required": ["name"],
            "properties": {
                "name": {
                    "type": "string",
                    "description": "Method name (e.g. 'world.analyze') or namespace name (e.g. 'world', 'bench', 'dsl', 'store').",
                },
            },
        },
    },
    {
        "name": "execute",
        "description": (
            "Run a sandboxed Python pipeline inside the persistent MCP server with pre-bound `rs` API, "
            "`Circuit` / `CircuitBuilder`, persistent `rs.store` dict, `copy`/`deepcopy`, `json`, `math`, `statistics`, "
            "`collections`, `itertools`, `re`, and `perf_counter`. Supports MCP SVG image attachments via "
            "`rs.viz.attach_svg(svg)` or returning `{'_mcp_image_svg': svg}`. "
            "Returns compact JSON `{ok, result, stdout, store_keys}` safely truncated to `max_output_chars`."
        ),
        "annotations": {
            "readOnlyHint": False,
            "destructiveHint": False,
            "idempotentHint": False,
            "openWorldHint": False,
        },
        "inputSchema": {
            "type": "object",
            "required": ["code"],
            "properties": {
                "code": {
                    "type": "string",
                    "description": "Python script to execute; assign `result` or end with an expression to return structured output.",
                },
                "max_output_chars": {
                    "type": "integer",
                    "default": 16000,
                    "description": "Maximum JSON response character budget before safe structural truncation (default 16000).",
                },
            },
        },
    },
]


# =============================================================================
# 2. PROGRESSIVE DISCLOSURE API CATALOG (search + describe)
# =============================================================================

NAMESPACE_DOCS: Dict[str, Dict[str, Any]] = {
    "templates": {
        "summary": "Built-in catalog of verified Minecraft redstone, storage-tech, farm, contraption, and Copper-Age templates.",
        "example": "tpls = rs.templates.list()\nc = rs.templates.get('creeper_trapdoor_farm')",
    },
    "versions": {
        "summary": "Inspect all 12 supported Minecraft eras (Beta 1.7.3 through Java 26.1 + Bedrock 1.21) and exact rule flags.",
        "example": "vers = rs.versions.list()\n[v['version'] for v in vers]",
    },
    "circuit": {
        "summary": "Direct 3D circuit manipulation, diff/patch & static audit: patch_blocks, diff_patch / apply_patch closed-loop .mcfunction patching, 1-call static lint (DRC + ports + fluids + Java/Bedrock portability), exact 3D geometric transform (rotate/mirror/translate/crop), BOM & diff_bom.",
        "example": "rs.circuit.lint(c, version='java_1_21_4')\np = rs.circuit.diff_patch(a, b, data_merge=True)['patch']\nrs.circuit.apply_patch(a, p, save_as='patched')",
    },
    "sim": {
        "summary": "3D tick-exact Minecraft redstone + physics simulation, stateful sessions, circuit diffing, static DRC, SVG snapshots, and ASCII rendering.",
        "example": "out = rs.sim.run(c, ticks=40, inputs={'A': 1}, version='java_1_21_4')",
    },
    "viz": {
        "summary": "Visual inspection for AI agents: 3D axis ASCII slices, isometric/6-view/power-heatmap/diff/wiring SVGs, bookmarked waveforms, offline HTML CAD reports (with A/B diff & entity roster), and Code-Mode MCP image attachment.",
        "example": "sl = rs.viz.slice(c, axis='y', gt=4, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}])",
    },
    "verify": {
        "summary": "Formal verification: Truth Table, DPLL SAT miter, Hazards, Tileability, 12-Version Matrix, Bedrock Determinism, Parallel Trials, FSM, Temporal, Physics.",
        "example": "rs.verify.cross_version(c, 'Y = A ^ B')",
    },
    "trials": {
        "summary": "Parallel multi-core trial execution and deterministic RNG seed sweeps for flakiness analysis.",
        "example": "rs.trials.sweep_seeds(c, {'name': 'farm', 'total_ticks': 40, 'actions': [], 'assertions': [{'type': 'no_item_loss'}]}, range(1, 17))",
    },
    "world": {
        "summary": "Mojang-exact light propagation, mob spawning, heightmap LC rates, crops, fluids, copper oxidation, and world-logic hill-climbing.",
        "example": "rep = rs.world.analyze(c)\nopt = rs.world.optimize(c, objective='spawn_proof')",
    },
    "optimize": {
        "summary": "Formal proof-preserving circuit hill-climbing/compaction and 3D TNT cannon ballistic optimization (alias: rs.opt).",
        "example": "opt = rs.optimize.hill_climb(c, 'Y = A ^ B', objective='balanced', steps=400)",
    },
    "timeline": {
        "summary": "Deterministic time-travel simulation, branching, delta stepping, filtered P0..P5 sub-tick inspection, causal backtracing, and live world/mob interactions (ignite_block, repair_iron_golem, equip_mob, set_mob_immunity, throw_potion, vault, bell, curing).",
        "example": "rs.timeline.causal_backtrace(c, pos=(5, 1, 1), gt=20)",
    },
    "jit": {
        "summary": "Flat signal-graph compiled redstone JIT stepping, active-toggle benchmarking, and native TPS profiling.",
        "example": "rs.jit.bench_active(rs.templates.get('cpu_pipeline_32'), ticks=1000000)",
    },
    "bench": {
        "summary": "Unified single-call RSEngineMC benchmark suite across JIT, Formal Verify, Hill-Climb, Parallel Trials, Physics, and World Logic.",
        "example": "rs.bench.run(suite='native', quick=True)",
    },
    "io": {
        "summary": "Inspect/load/export all 7 Minecraft schematic formats (.litematic, .schem v2/v3, legacy .schematic, Bedrock .mcstructure, .nbt, .mcfunction, .json), offline HTML reports, Studio permalinks (with seed & bookmarks), and decompile builds.",
        "example": "rs.io.export(c, 'litematic', 'out/farm.litematic')",
    },
    "mc": {
        "summary": "Live Minecraft Java 1.21.4 RCON deployment and headed ground-truth differential verification.",
        "example": "rs.mc.deploy(c, origin=(0, -59, 0))",
    },
    "store": {
        "summary": "Persistent dict (`rs.store[circuit_id] = circuit`) keeping builds in server RAM across execute calls and legacy rs_* tools.",
        "example": "rs.store['farm'] = rs.templates.get('creeper_trapdoor_farm')\nrs.world.analyze('farm')",
    },
    "dsl": {
        "summary": "Fluent 3D voxel, entity & environment builder bound as `Circuit` / `CircuitBuilder`.",
        "example": (
            "b = Circuit('room', version='java_1_21_4').set_environment(time_of_day=18000)\n"
            "b.fill_box((0,0,0), (4,0,4), 'stone').fill_box((0,4,0), (4,4,4), 'stone')\n"
            "c = b.to_dict()"
        ),
    },
}

API_CATALOG: List[Dict[str, Any]] = [
    # templates
    {
        "name": "templates.list",
        "namespace": "templates",
        "summary": "List all built-in verified redstone, storage-tech, farm, contraption, and world-logic templates.",
        "signature": "rs.templates.list() -> list[dict]",
        "params": {},
        "returns": "List of {'name': str, 'description': str}.",
        "tags": ["catalog", "library", "builtin", "farms"],
        "example": "names = [t['name'] for t in rs.templates.list()]",
    },
    {
        "name": "templates.get",
        "namespace": "templates",
        "summary": "Fetch a built-in template circuit dict by name.",
        "signature": "rs.templates.get(name: str) -> dict",
        "params": {"name": "Template identifier (e.g. 'xor_gate', 'creeper_trapdoor_farm', 'ender_pearl_stasis_chamber')."},
        "returns": "Circuit JSON dict with blocks, inputs, outputs, optional entities/inventories/environment.",
        "tags": ["load", "template", "circuit"],
        "example": "c = rs.templates.get('creeper_trapdoor_farm')\nrs.store['creeper'] = c",
    },
    # versions
    {
        "name": "versions.list",
        "namespace": "versions",
        "summary": "List all 12 supported Minecraft versions & exact mechanical rule flags.",
        "signature": "rs.versions.list() -> list[dict]",
        "params": {},
        "returns": "List of 12 version rule dicts (java_beta_1_7 .. java_26_1 + bedrock_1_21).",
        "tags": ["editions", "java", "bedrock", "rules", "26.1"],
        "example": "rs.versions.list()",
    },
    # circuit
    {
        "name": "circuit.patch_blocks",
        "namespace": "circuit",
        "summary": "Incrementally patch or delete blocks on a circuit, returning updated circuit + concise added/modified/removed diff.",
        "signature": "rs.circuit.patch_blocks(circuit, edits, save_as=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "edits": "List of edit dicts each with 'pos': [x,y,z] and block fields (use 'type': 'air' or 'delete': True to remove).",
            "save_as": "Optional rs.store key to persist the updated circuit.",
        },
        "returns": "Dict with circuit, saved_as, block_count, counts, added, modified, removed, summary.",
        "tags": ["edit", "patch", "modify", "delete", "blocks", "diff"],
        "example": "rs.circuit.patch_blocks('my_build', [{'pos': [1, 1, 0], 'type': 'glass'}, {'pos': [2, 1, 0], 'type': 'air'}], save_as='my_build_v2')",
    },
    {
        "name": "circuit.lint",
        "namespace": "circuit",
        "summary": "1-call static audit combining engine DRC + disconnected ports + fluid/waterlog leak checks + Java/Bedrock portability warnings (QC, 1-tick sticky piston spit, honey/slime, version-gated blocks).",
        "signature": "rs.circuit.lint(circuit, version='java_1_21_4') -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "version": "Target Minecraft version profile (default 'java_1_21_4').",
        },
        "returns": "Dict with valid, drc, error_count, warning_count, portability_warning_count, errors, warnings, portability_warnings, disconnected_ports, fluid_risks, summary.",
        "tags": ["lint", "drc", "audit", "ports", "fluid", "waterlog", "portability", "qc", "bedrock"],
        "example": "rs.circuit.lint(rs.templates.get('sticky_piston_tff'), version='java_1_21_4')",
    },
    {
        "name": "circuit.transform",
        "namespace": "circuit",
        "summary": "Exact 3D geometric transforms (rotate_y, mirror, translate, crop_bounds) updating coords, facings, attached, axes, props, ports, inventories, waterlogged coords & entity positions/velocities.",
        "signature": "rs.circuit.transform(circuit, rotate_y=0, mirror=None, translate=(0, 0, 0), crop_bounds=None, save_as=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "rotate_y": "Clockwise Y-axis rotation in degrees (multiple of 90: 0, 90, 180, 270).",
            "mirror": "Optional mirror axis string ('x', 'y', 'z', 'xz').",
            "translate": "Optional (dx, dy, dz) integer offset applied after rotation/mirror.",
            "crop_bounds": "Optional ((x0,y0,z0), (x1,y1,z1)) or {'min':..., 'max':...} crop region.",
            "save_as": "Optional rs.store key to persist the transformed circuit.",
        },
        "returns": "Dict with circuit, saved_as, transform, block_count, bounds.",
        "tags": ["rotate", "mirror", "translate", "crop", "geometry", "transform"],
        "example": "rs.circuit.transform('xor', rotate_y=90, mirror='x', translate=(4, 0, 0), save_as='xor_rot')",
    },
    {
        "name": "circuit.stats",
        "namespace": "circuit",
        "summary": "Return compact bounds, volume, block palette histogram, and component/entity/inventory/port/waterlogged counts.",
        "signature": "rs.circuit.stats(circuit) -> dict",
        "params": {"circuit": "Circuit dict, CircuitBuilder, or rs.store key."},
        "returns": "Dict with name, version, block_count, volume, bounds, unique_block_types, palette, component_count, ports, entity_count, entity_types, inventory_count, total_stored_items, waterlogged_count.",
        "tags": ["stats", "bounds", "volume", "palette", "histogram", "counts"],
        "example": "rs.circuit.stats(rs.templates.get('creeper_trapdoor_farm'))",
    },
    {
        "name": "circuit.bom",
        "namespace": "circuit",
        "summary": "Compute Minecraft survival Bill of Materials: total & per-Y-layer stack-aware (64/16/1) block counts, Shulker Box count, container items, and Markdown table.",
        "signature": "rs.circuit.bom(circuit, by_layer=True) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "by_layer": "Include per-Y-layer material breakdown (default True).",
        },
        "returns": "Dict with total_blocks, unique_blocks, total_stacks, shulker_boxes, items, container_items, layers, markdown.",
        "tags": ["bom", "materials", "stacks", "shulker", "survival", "layers", "markdown"],
        "example": "rs.circuit.bom(rs.templates.get('shulker_box_unloader_1wide'))['markdown']",
    },
    {
        "name": "circuit.compose",
        "namespace": "circuit",
        "summary": "Compose an incoming circuit onto a base circuit at integer `(dx, dy, dz)` offset, shifting blocks, ports (disambiguated `_1`, `_2`), inventories, waterlogged coords & entities.",
        "signature": "rs.circuit.compose(base, incoming, offset=(0, 0, 0), save_as=None) -> dict",
        "params": {
            "base": "Base circuit dict, CircuitBuilder, or rs.store key.",
            "incoming": "Circuit dict, CircuitBuilder, or rs.store key to merge in.",
            "offset": "3-tuple integer offset (dx, dy, dz) applied to incoming.",
            "save_as": "Optional rs.store key to persist the composed circuit.",
        },
        "returns": "Dict with circuit, saved_as, block_count, bounds, ports.",
        "tags": ["compose", "merge", "combine", "module", "shift"],
        "example": "rs.circuit.compose('xor_a', 'xor_b', offset=(8, 0, 0), save_as='dual_xor')",
    },
    {
        "name": "circuit.tile",
        "namespace": "circuit",
        "summary": "Tile a circuit `count` times along `stride=(dx, dy, dz)` with automatic port disambiguation (`_1`, `_2`, ...).",
        "signature": "rs.circuit.tile(circuit, count=2, stride=(0, 0, 1), save_as=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "count": "Number of tiled copies (>= 1, default 2).",
            "stride": "3-tuple integer stride (dx, dy, dz) between slices (default (0, 0, 1)).",
            "save_as": "Optional rs.store key to persist the tiled circuit.",
        },
        "returns": "Dict with circuit, saved_as, count, stride, block_count, bounds, ports.",
        "tags": ["tile", "array", "1-wide", "slice", "repeat"],
        "example": "rs.circuit.tile(rs.templates.get('tileable_1wide_not'), count=4, stride=(0, 0, 1), save_as='not_bus4')",
    },
    {
        "name": "circuit.diff_bom",
        "namespace": "circuit",
        "summary": "Compute Minecraft survival Bill-of-Materials delta between two circuits (added/removed/changed items, net block/stack/Shulker Box deltas, Markdown table).",
        "signature": "rs.circuit.diff_bom(circuit_a, circuit_b) -> dict",
        "params": {
            "circuit_a": "Baseline circuit dict, CircuitBuilder, or rs.store key.",
            "circuit_b": "Target circuit dict, CircuitBuilder, or rs.store key.",
        },
        "returns": "Dict with added, removed, changed, net_block_delta, net_stack_delta, shulker_boxes_delta, markdown.",
        "tags": ["bom", "diff", "materials", "stacks", "shulker", "delta"],
        "example": "rs.circuit.diff_bom('before', 'after')['markdown']",
    },
    {
        "name": "circuit.diff_patch",
        "namespace": "circuit",
        "summary": "Generate a minimal incremental `.mcfunction` diff patch emitting `setblock`/`fill`/`data merge block`/`summon`/`kill` ONLY for +added, -removed (`minecraft:air`), and ~modified blocks/entities.",
        "signature": "rs.circuit.diff_patch(circuit_a, circuit_b, output_path=None, include_nbt=True, origin=(0, 0, 0), data_merge=False, include_entities=False, compress_fill=False, remove_entities=False) -> dict",
        "params": {
            "circuit_a": "Baseline circuit dict, CircuitBuilder, or rs.store key.",
            "circuit_b": "Target circuit dict, CircuitBuilder, or rs.store key.",
            "output_path": "Optional `.mcfunction` file path to save the patch.",
            "include_nbt": "Include BlockEntity SNBT in added/modified commands (default True).",
            "origin": "Optional relative `(ox, oy, oz)` coordinate offset (default `(0, 0, 0)`).",
            "data_merge": "Emit `data merge block` when ONLY container/BlockEntity NBT changed (default False).",
            "include_entities": "Emit `summon` commands for newly added entities present in `circuit_b` (default False).",
            "compress_fill": "Apply 3D greedy cuboid `/fill` compression with <= 32,768-block chunking (default False).",
            "remove_entities": "Emit targeted `kill @e[...]` commands for deleted entities (default False).",
        },
        "returns": "Dict with patch (str), command_count, bytes, saved_to, include_nbt, data_merge, include_entities, compress_fill, remove_entities, origin.",
        "tags": ["diff", "patch", "mcfunction", "incremental", "setblock", "fill", "compress_fill", "data_merge", "delta"],
        "example": "rs.circuit.diff_patch('before', 'after', compress_fill=True, data_merge=True, include_entities=True, remove_entities=True)['command_count']",
    },
    {
        "name": "circuit.apply_patch",
        "namespace": "circuit",
        "summary": "Apply a `.mcfunction` patch (`setblock`, `fill`, `data merge block`, `summon`, `kill`, `execute positioned`) onto a circuit copy (closed loop with `rs.circuit.diff_patch`).",
        "signature": "rs.circuit.apply_patch(circuit, patch_text: str, origin=(0, 0, 0), save_as=None) -> dict",
        "params": {
            "circuit": "Baseline circuit dict, CircuitBuilder, or rs.store key.",
            "patch_text": "`.mcfunction` patch text string.",
            "origin": "Relative `(ox, oy, oz)` coordinate offset used when generating the patch (default `(0, 0, 0)`).",
            "save_as": "Optional rs.store key to persist the patched circuit.",
        },
        "returns": "Dict with circuit, saved_to_store, block_count, entity_count, inventory_count, bounds.",
        "tags": ["patch", "apply", "mcfunction", "closed_loop", "setblock", "data_merge", "summon"],
        "example": "rs.circuit.apply_patch('before', patch_str, origin=(0, 0, 0), save_as='after_patched')",
    },
    {
        "name": "circuit.replace_blocks",
        "namespace": "circuit",
        "summary": "Bounded or whole-circuit block palette swap preserving compatible blockstate props, inventories, entities, ports, and pending ticks.",
        "signature": "rs.circuit.replace_blocks(circuit_id, mapping, bounds=None, save_as=None, *, new_type=None, preserve_props=True) -> dict",
        "params": {
            "circuit_id": "Circuit dict, CircuitBuilder, or rs.store key.",
            "mapping": "Dict `{old_block: new_block}` (or old block string when `new_type` is supplied).",
            "bounds": "Optional 3D bounds `((x0,y0,z0), (x1,y1,z1))` or `{'min': ..., 'max': ...}`.",
            "save_as": "Optional rs.store key to persist the updated circuit.",
            "preserve_props": "Preserve compatible blockstate properties and waterlogging (default True).",
        },
        "returns": "Dict with circuit, saved_as, replaced_count, block_count, bounds.",
        "tags": ["replace", "palette", "swap", "transform", "blocks", "recolor"],
        "example": "rs.circuit.replace_blocks('my_build', {'smooth_stone': 'deepslate', 'oak_stairs': 'deepslate_brick_stairs'}, save_as='deepslate_build')",
    },
    {
        "name": "circuit.normalize_origin",
        "namespace": "circuit",
        "summary": "Translate a circuit's bounding-box min corner to `target` (default `[0, 0, 0]`), shifting blocks, inventories, entities, ports, pending ticks, and updating `we_offset`.",
        "signature": "rs.circuit.normalize_origin(circuit_id, target=[0, 0, 0], save_as=None) -> dict",
        "params": {
            "circuit_id": "Circuit dict, CircuitBuilder, or rs.store key.",
            "target": "Destination `[x, y, z]` coordinate for the bounding-box min corner (default `[0, 0, 0]`).",
            "save_as": "Optional rs.store key to persist the normalized circuit.",
        },
        "returns": "Dict with circuit, saved_as, target, we_offset, block_count, bounds.",
        "tags": ["normalize", "origin", "translate", "we_offset", "geometry", "transform"],
        "example": "rs.circuit.normalize_origin('shifted', target=[0, 0, 0], save_as='normalized')",
    },
    {
        "name": "circuit.analyze_nets",
        "namespace": "circuit",
        "summary": "Pure-Python BFS redstone electrical netlist analyzer extracting drivers, wire segments, dust reach (15->0), dead-wire warnings (>15 without repeater), sinks, fanout stats, Graphviz DOT & Markdown table.",
        "signature": "rs.circuit.analyze_nets(circuit_id) -> dict",
        "params": {
            "circuit_id": "Circuit dict, CircuitBuilder, or rs.store key.",
        },
        "returns": "Dict with circuit, nets, dead_wire_warnings, warnings, stats, dot, markdown.",
        "tags": ["nets", "netlist", "dead_wire", "fanout", "graphviz", "dot", "bfs", "eda"],
        "example": "rs.circuit.analyze_nets(rs.templates.get('xor_gate'))",
    },
    {
        "name": "circuit.footprint",
        "namespace": "circuit",
        "summary": "Analyze 16x16 chunk footprint, touched chunks, chunk span, slime-chunk membership, and sensitive redstone/piston/hopper/rail chunk-boundary crossings.",
        "signature": "rs.circuit.footprint(circuit_id, world_seed=0, version=None) -> dict",
        "params": {
            "circuit_id": "Circuit dict, CircuitBuilder, or rs.store key.",
            "world_seed": "64-bit world seed for slime-chunk check (default 0).",
            "version": "Optional Minecraft version string (default circuit version or 'java_1_21_4').",
        },
        "returns": "Dict with touched_chunks, chunks, slime_chunks, chunk_span, boundary_crossings, crossing_count, fits_single_chunk, in_single_chunk.",
        "tags": ["chunk", "footprint", "slime_chunk", "boundary", "border", "alignment"],
        "example": "rs.circuit.footprint('my_build', world_seed=12345)",
    },
    {
        "name": "circuit.align_to_chunk",
        "namespace": "circuit",
        "summary": "Align a circuit flush with a target 16x16 chunk corner (`mode='we_offset'` or `'translate'`) so builds <= 16x16 fit inside one chunk with zero boundary crossings.",
        "signature": "rs.circuit.align_to_chunk(circuit_id, target_chunk=(0, 0), mode='we_offset', save_as=None) -> dict",
        "params": {
            "circuit_id": "Circuit dict, CircuitBuilder, or rs.store key.",
            "target_chunk": "Target `[cx, cz]` chunk coordinate (default `[0, 0]`).",
            "mode": "'we_offset' (preserve local coords, update we_offset) or 'translate' (shift coords directly).",
            "save_as": "Optional rs.store key to persist the aligned circuit.",
        },
        "returns": "Dict with circuit, saved_as, target_chunk, mode, we_offset, footprint.",
        "tags": ["chunk", "align", "we_offset", "translate", "footprint", "transform"],
        "example": "rs.circuit.align_to_chunk('straddling', target_chunk=[0, 0], mode='we_offset', save_as='aligned')",
    },
    {
        "name": "circuit.rotate",
        "namespace": "circuit",
        "summary": "Rotate a circuit clockwise around +Y by `degrees` (0, 90, 180, or 270), updating coords, facings, props, ports, inventories & entities.",
        "signature": "rs.circuit.rotate(circuit, degrees=90, save_as=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "degrees": "Clockwise Y rotation: 0, 90, 180, or 270 (default 90).",
            "save_as": "Optional rs.store key to persist the rotated circuit.",
        },
        "returns": "Dict with circuit, saved_as, degrees, block_count, bounds.",
        "tags": ["rotate", "geometry", "transform", "orientation"],
        "example": "rs.circuit.rotate('xor', degrees=90, save_as='xor_90')",
    },
    {
        "name": "circuit.mirror",
        "namespace": "circuit",
        "summary": "Mirror a circuit across axis ('x', 'y', 'z', or 'xz'), flipping facings, hinges, double-chest halves & entity positions.",
        "signature": "rs.circuit.mirror(circuit, axis='x', save_as=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "axis": "Mirror axis: 'x', 'y', 'z', or 'xz' (default 'x').",
            "save_as": "Optional rs.store key to persist the mirrored circuit.",
        },
        "returns": "Dict with circuit, saved_as, axis, block_count, bounds.",
        "tags": ["mirror", "flip", "symmetry", "geometry", "transform"],
        "example": "rs.circuit.mirror('xor', axis='x', save_as='xor_mx')",
    },
    {
        "name": "circuit.crop",
        "namespace": "circuit",
        "summary": "Crop blocks, waterlogged coords, block_entities/inventories, entities & ports to `[min_pos..max_pos]`, optionally normalizing origin to (0,0,0).",
        "signature": "rs.circuit.crop(circuit, min_pos, max_pos, normalize_origin=False, save_as=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "min_pos": "3-tuple minimum corner (x0, y0, z0).",
            "max_pos": "3-tuple maximum corner (x1, y1, z1).",
            "normalize_origin": "When True, shift cropped bounding-box min corner to (0, 0, 0).",
            "save_as": "Optional rs.store key to persist the cropped circuit.",
        },
        "returns": "Dict with circuit, saved_as, crop_bounds, normalize_origin, block_count, bounds.",
        "tags": ["crop", "slice", "subregion", "bounds", "geometry"],
        "example": "rs.circuit.crop('farm', (0, 0, 0), (4, 3, 4), normalize_origin=True, save_as='farm_crop')",
    },
    {
        "name": "circuit.items_for_ss",
        "namespace": "circuit",
        "summary": "Compute exact Mojang inverse-comparator item counts & `set_inventory` slot_entries for signal strength `ss` (0..15).",
        "signature": "rs.circuit.items_for_ss(ss: int, slots=27, max_stack=64, item='minecraft:redstone') -> dict",
        "params": {
            "ss": "Target comparator signal strength (0..15).",
            "slots": "Container slot count (5=hopper, 9=dropper/dispenser, 27=barrel/chest/shulker, 54=double chest).",
            "max_stack": "Item stack size (64, 16, or 1; default 64).",
            "item": "Minecraft item ID (default 'minecraft:redstone').",
        },
        "returns": "Dict with signal_strength, total_items, slots, slot_entries ready for Circuit.set_inventory(...).",
        "tags": ["comparator", "signal_strength", "ss", "container", "inventory", "items"],
        "example": "rs.circuit.items_for_ss(11, slots=5)",
    },
    {
        "name": "circuit.find_blocks",
        "namespace": "circuit",
        "summary": "Query blocks (and optionally entities) by kind/glob (`'*piston*'`, `'*chest*'`), property subset, 3D bounds, or Python predicate.",
        "signature": "rs.circuit.find_blocks(circuit, kind=None, props=None, bounds=None, predicate=None, include_entities=False) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "kind": "Exact kind, list/set of kinds, or fnmatch glob matching type/_mc_id/container.kind.",
            "props": "Optional dict of required block/props fields.",
            "bounds": "Optional ((x0,y0,z0), (x1,y1,z1)) or {min, max} inclusive 3D filter.",
            "predicate": "Optional callable predicate(blk) -> bool.",
            "include_entities": "When True, also searches entities and returns entity_matches.",
        },
        "returns": "Dict with count, matches ([{pos, type, mc_id, kind, state}]), types_found, bounds, entity_matches.",
        "tags": ["find", "search", "query", "blocks", "entities", "glob", "inspect"],
        "example": "rs.circuit.find_blocks('my_build', kind='*piston*', props={'facing': 'east'})",
    },
    {
        "name": "circuit.auto_ports",
        "namespace": "circuit",
        "summary": "Auto-detect Input (lever, button, lectern, pressure plate, target, daylight_detector) and Output (lamp, copper_bulb, note_block, optional containers/dust) ports on a circuit.",
        "signature": "rs.circuit.auto_ports(circuit, replace=False, include_containers=False, include_dust=False, save_as=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "replace": "When True, replace existing ports instead of merging.",
            "include_containers": "Also register non-lectern containers as analog outputs.",
            "include_dust": "Also register redstone dust as analog outputs.",
            "save_as": "Optional rs.store key to persist the updated circuit.",
        },
        "returns": "Dict with circuit, saved_as, inputs, outputs, added_inputs, added_outputs.",
        "tags": ["ports", "inputs", "outputs", "auto_ports", "detect"],
        "example": "rs.circuit.auto_ports('imported', save_as='imported_ports')",
    },
    {
        "name": "circuit.detect_combinational_loops",
        "namespace": "circuit",
        "summary": "Static directed cycle detector across repeater, comparator, torch, observer, and dust nets returning detected feedback loops and minimum oscillation period in GT.",
        "signature": "rs.circuit.detect_combinational_loops(circuit) -> dict",
        "params": {"circuit": "Circuit dict, CircuitBuilder, or rs.store key."},
        "returns": "Dict with has_loops, loop_count, loops, min_period_gt.",
        "tags": ["loops", "cycles", "oscillator", "clock", "static", "lint", "feedback"],
        "example": "rs.circuit.detect_combinational_loops(rs.templates.get('observer_clock'))",
    },
    {
        "name": "circuit.check_piston_push_chains",
        "namespace": "circuit",
        "summary": "Static Mojang-exact BFS over slime/honey/solid push chains ahead of every piston flagging >12 block push-limit violations and immovable-block jams.",
        "signature": "rs.circuit.check_piston_push_chains(circuit, push_limit=12) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "push_limit": "Maximum movable block count per push chain (default 12).",
        },
        "returns": "Dict with ok, piston_count, max_push_count, violation_count, violations, pistons.",
        "tags": ["piston", "slime", "honey", "push_limit", "immovable", "static", "drc"],
        "example": "rs.circuit.check_piston_push_chains('my_flying_machine')",
    },
    {
        "name": "circuit.analyze_timing_paths",
        "namespace": "circuit",
        "summary": "Java 1.21.4 Static Timing Analysis (STA) walking the redstone netlist DAG to compute critical_path_gt, critical_path_nodes, min/max arrival per output, slack_by_path, and reconvergent_skew_warnings.",
        "signature": "rs.circuit.analyze_timing_paths(circuit, target_gt=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "target_gt": "Optional target timing budget in Game Ticks to compute slack_by_path.",
        },
        "returns": "Dict with critical_path_gt, critical_path_nodes, min_arrival_gt, max_arrival_gt, slack_by_path, reconvergent_skew_warnings.",
        "tags": ["sta", "timing", "critical_path", "skew", "slack", "delay"],
        "example": "rs.circuit.analyze_timing_paths('alu', target_gt=12)",
    },
    {
        "name": "circuit.vcd_to_actions",
        "namespace": "circuit",
        "summary": "Convert a parsed `.vcd` (or raw VCD text/path) into an RSEngineMC `actions` list (`set_input`) for stimulus replay.",
        "signature": "rs.circuit.vcd_to_actions(vcd_or_path, input_ports=None, scale_gt=1) -> list[dict]",
        "params": {
            "vcd_or_path": "Parsed VCD dict, raw VCD text, or path to `.vcd` file.",
            "input_ports": "Optional list of input port names or circuit dict to filter input channels.",
            "scale_gt": "Integer timestamp scale multiplier (default 1).",
        },
        "returns": "Sorted list of {'gt', 'type': 'set_input', 'port', 'value'} action dicts.",
        "tags": ["vcd", "actions", "stimulus", "replay", "waveform"],
        "example": "acts = rs.circuit.vcd_to_actions('stim.vcd', input_ports=['A', 'B'])",
    },
    {
        "name": "store.snapshot",
        "namespace": "store",
        "summary": "Save a named deep-copy snapshot of a circuit in rs.store for safe experimentation and rollback.",
        "signature": "rs.store.snapshot(id: str, label=None) -> dict",
        "params": {"id": "Stored circuit key.", "label": "Optional snapshot label (auto-generated v1, v2... if omitted)."},
        "returns": "Dict with id, label, blocks, snapshot_count.",
        "tags": ["store", "snapshot", "checkpoint", "undo"],
        "example": "rs.store.snapshot('alu', 'before_compaction')",
    },
    {
        "name": "store.rollback",
        "namespace": "store",
        "summary": "Restore a stored circuit in rs.store to a previously saved snapshot label (or 'latest').",
        "signature": "rs.store.rollback(id: str, label: str) -> dict",
        "params": {"id": "Stored circuit key.", "label": "Snapshot label or 'latest'."},
        "returns": "Dict with id, rolled_back_to, blocks.",
        "tags": ["store", "rollback", "restore", "undo"],
        "example": "rs.store.rollback('alu', 'before_compaction')",
    },
    {
        "name": "store.history",
        "namespace": "store",
        "summary": "List recorded snapshot history metadata for a circuit in rs.store.",
        "signature": "rs.store.history(id: str) -> dict",
        "params": {"id": "Stored circuit key."},
        "returns": "Dict with id, count, snapshots.",
        "tags": ["store", "history", "snapshots"],
        "example": "rs.store.history('alu')",
    },
    # sim
    {
        "name": "sim.run_until",
        "namespace": "sim",
        "summary": "Conditional breakpoint runner: steps 1 GT at a time via timeline_step_delta until a callable predicate or declarative condition dict matches (or max_ticks elapses), capturing trigger sub-ticks.",
        "signature": "rs.sim.run_until(circuit, condition, max_ticks=200, actions=None, version=None, world_seed=None, include_subticks=True) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "condition": "Callable condition(snapshot)->bool OR declarative dict ({type: 'port'|'block_change'|'block_state'|'container_items'|'entity_count', ...}).",
            "max_ticks": "Maximum game ticks to run (default 200).",
            "actions": "Optional timed timeline actions.",
            "version": "Optional Minecraft version string.",
            "world_seed": "Optional deterministic world RNG seed.",
            "include_subticks": "Capture P0-P5 sub-tick events at trigger_gt (default True).",
        },
        "returns": "Dict with matched, trigger_gt, ticks_run, max_ticks, reason, outputs, matched_detail, subticks, entity_count.",
        "tags": ["breakpoint", "run_until", "condition", "watch", "debug", "timeline", "subticks"],
        "example": "rs.sim.run_until('xor', {'type': 'port', 'port': 'Y', 'op': '==', 'value': 1}, max_ticks=20, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}])",
    },
    {
        "name": "sim.run",
        "namespace": "sim",
        "summary": "Simulate a circuit for N game ticks with optional inputs, schedule, version, environment, and deterministic world_seed.",
        "signature": "rs.sim.run(circuit, ticks=20, inputs=None, schedule=None, version=None, environment=None, record_frames=False, world_time=None, world_seed=None, silent_inputs=False) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or circuit_id key in rs.store.",
            "ticks": "Game ticks to advance (20 GT = 1 sec, default 20).",
            "inputs": "Optional initial input map {'PORT': value}.",
            "schedule": "Optional list of {'tick': int, 'port': str, 'value': int}.",
            "version": "Optional Minecraft version string (e.g. 'java_1_21_4', 'java_26_1', 'bedrock_1_21').",
            "environment": "Optional WorldEnvironment dict (time_of_day, weather, dimension, player_pos, slime_chunk, nether_fortress, random_tick_speed, movable_block_entities).",
            "world_seed": "Optional deterministic world RNG seed (int).",
            "silent_inputs": "Change input levers the way a command block does, so sculk sensors do not hear them (default False).",
        },
        "returns": "Dict with gt, version, outputs, trace, entities, explosions, pearl_teleports, loaded_chunks_count, burnout_count, items_lost, final_circuit.",
        "tags": ["simulate", "tick", "physics", "pearl", "wind_charge", "seed", "rng"],
        "example": "out = rs.sim.run('stasis', ticks=30, version='java_1_21_4', world_seed=42)\n(out['loaded_chunks_count'], out['outputs'])",
    },
    {
        "name": "sim.drc",
        "namespace": "sim",
        "summary": "Run static Design Rule Check (floating blocks, support rules, version feature availability).",
        "signature": "rs.sim.drc(circuit, version=None) -> dict",
        "params": {"circuit": "Circuit dict, CircuitBuilder, or store key.", "version": "Optional version rules."},
        "returns": "Dict with valid: bool, error_count: int, warning_count: int, issues: list.",
        "tags": ["lint", "rules", "validate"],
        "example": "rs.sim.drc(c, version='java_26_1')",
    },
    {
        "name": "sim.ascii",
        "namespace": "sim",
        "summary": "Render layer-by-layer ASCII map and bounding-box volume/block metrics.",
        "signature": "rs.sim.ascii(circuit) -> dict",
        "params": {"circuit": "Circuit dict, CircuitBuilder, or store key."},
        "returns": "Dict with ascii: str, volume: int, block_count: int, component_count: int, resource_cost: int.",
        "tags": ["render", "visualize", "layout"],
        "example": "print(rs.sim.ascii(c)['ascii'])",
    },
    {
        "name": "sim.open",
        "namespace": "sim",
        "summary": "Open a persistent interactive simulator session for step-by-step stepping.",
        "signature": "rs.sim.open(circuit, version=None, settle_ticks=0, world_time=None, environment=None) -> dict",
        "params": {
            "circuit": "Circuit dict/builder/store key.",
            "version": "Optional version string.",
            "settle_ticks": "Optional initial settle ticks (default 0).",
        },
        "returns": "Dict with session_id, outputs.",
        "tags": ["session", "step", "interactive"],
        "example": "s = rs.sim.open(c); out = rs.sim.step(s['session_id'], ticks=10); rs.sim.close(s['session_id'])",
    },
    {
        "name": "sim.step",
        "namespace": "sim",
        "summary": "Advance a stateful simulator session by N game ticks with optional live input overrides.",
        "signature": "rs.sim.step(session_id: int, ticks=1, inputs=None) -> dict",
        "params": {"session_id": "Session id from rs.sim.open.", "ticks": "Ticks to advance.", "inputs": "Optional input map."},
        "returns": "Dict with gt, outputs.",
        "tags": ["session", "step", "tick"],
        "example": "rs.sim.step(sid, ticks=4, inputs={'A': 1})",
    },
    {
        "name": "sim.close",
        "namespace": "sim",
        "summary": "Close a stateful simulator session and free engine memory.",
        "signature": "rs.sim.close(session_id: int) -> dict",
        "params": {"session_id": "Session id from rs.sim.open."},
        "returns": "Dict with closed: bool.",
        "tags": ["session", "cleanup"],
        "example": "rs.sim.close(sid)",
    },
    {
        "name": "sim.render_svg",
        "namespace": "sim",
        "summary": "Render a compact 2.5D isometric or orthographic ('top'|'front'|'side') SVG snapshot with directional chevrons, sub-tick badges, QC/BUD links, and optional light/spawn overlay.",
        "signature": "rs.sim.render_svg(circuit, gt=None, actions=None, rotation=0, layer_max_y=None, show_subticks=False, qc_links=True, output_path=None, version=None, world_seed=None, width=720, height=460, show_labels=True, title=None, projection='iso', light_overlay=False) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "gt": "Optional target game tick to simulate before rendering.",
            "actions": "Optional timed timeline actions.",
            "rotation": "Quarter-turn rotation 0..3 (default 0).",
            "layer_max_y": "Optional Y-slice cutoff.",
            "show_subticks": "Overlay numbered P0-P5 sub-tick execution badges (default False).",
            "qc_links": "Overlay bright cyan live QC & muted slate BUD-potential links (default True).",
            "output_path": "Optional destination .svg file path.",
            "version": "Optional Minecraft version string.",
            "world_seed": "Optional deterministic world RNG seed.",
            "width": "SVG viewport width in px (default 720).",
            "height": "SVG viewport height in px (default 460).",
            "show_labels": "Show component power/delay/port/QC labels (default True).",
            "title": "Optional custom header title.",
            "projection": "'iso' | 'top' | 'front' | 'side' (default 'iso').",
            "light_overlay": "Pass True (auto-runs world.analyze) or a world.analyze report dict to overlay spawn/leak cells.",
        },
        "returns": "Dict with svg, svg_bytes, width, height, blocks, gt, saved_to.",
        "tags": ["svg", "render", "isometric", "ortho", "visualize", "qc", "bud", "subtick", "light"],
        "example": "snap = rs.sim.render_svg(c, gt=2, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}], show_subticks=True)",
    },
    {
        "name": "sim.decompile",
        "namespace": "sim",
        "summary": "Alias for rs.io.decompile: convert any 3D Minecraft build into pseudocode, Python, JavaScript, Verilog, or Build DSL.",
        "signature": "rs.sim.decompile(circuit, version=None, lang='all') -> dict",
        "params": {"circuit": "Circuit dict/builder/store key.", "version": "Optional version.", "lang": "'all'|'pseudocode'|'python'|'javascript'|'verilog'|'dsl'."},
        "returns": "DecompileReport dict with kind, headline, latency_gt, equations, code.",
        "tags": ["decompile", "verilog", "dsl", "reverse_engineer"],
        "example": "rs.sim.decompile(c, lang='dsl')['code']",
    },
    {
        "name": "sim.diff_circuits",
        "namespace": "sim",
        "summary": "Compute exact block-by-block, port, waterlogged, and metadata diff between two 3D circuits.",
        "signature": "rs.sim.diff_circuits(circuit_a, circuit_b) -> dict",
        "params": {"circuit_a": "Baseline circuit dict/builder/store key.", "circuit_b": "Target circuit dict/builder/store key."},
        "returns": "Dict with identical, summary, added, removed, modified, ports_diff, waterlogged_diff, metadata_diff.",
        "tags": ["diff", "compare", "blocks", "ports", "waterlogged"],
        "example": "rs.sim.diff_circuits('orig', 'edited')['summary']",
    },
    # viz
    {
        "name": "viz.slice",
        "namespace": "viz",
        "summary": "Render crisp 2-char compact ASCII slices along 'y', 'x', or 'z' (optionally simulating live state at `gt` with `actions`).",
        "signature": "rs.viz.slice(circuit, axis='y', layers=None, bounds=None, gt=None, actions=None, version=None, show_state=True) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "axis": "Slice normal axis: 'y' (horizontal layers), 'x', or 'z' (cross-sections).",
            "layers": "Optional list of layer indices along axis.",
            "bounds": "Optional ((x0,y0,z0), (x1,y1,z1)) or {min, max} filter.",
            "gt": "Optional game tick to simulate before slicing.",
            "actions": "Optional timed timeline actions.",
            "version": "Optional Minecraft version string (defaults to circuit['version'] or 'java_1_21_4').",
            "show_state": "Include live power/delay/lit/extended tokens (default True).",
        },
        "returns": "Dict with axis, gt, version, bounds, layers, legend, cells, ascii.",
        "tags": ["slice", "ascii", "layer", "cross_section", "inspect", "debug"],
        "example": "sl = rs.viz.slice(c, axis='y', gt=4, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}])",
    },
    {
        "name": "viz.inspect_bundle",
        "namespace": "viz",
        "summary": "One-shot visual inspection: renders a 2x2 multi-angle isometric contact-sheet SVG + multi-axis ASCII slices + port/entity summary in a single call.",
        "signature": "rs.viz.inspect_bundle(circuit, gt=None, actions=None, angles=(0,1,2,3), axes=('y','x'), light_overlay=False, attach=True, version=None, world_seed=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "gt": "Optional target game tick to simulate before capturing.",
            "actions": "Optional timed timeline actions.",
            "angles": "Isometric rotation angles 0..3 for contact sheet (default (0,1,2,3)).",
            "axes": "Axes to include in ASCII slice bundle (default ('y', 'x')).",
            "light_overlay": "When True, runs world.analyze and overlays spawn/leak cells on contact sheet.",
            "attach": "When True (default), attaches contact-sheet SVG as MCP image/svg+xml block without bloating JSON.",
        },
        "returns": "Dict with svg_bytes, image_attached (or svg), slices, ascii, ports, entities, bounds, gt, version.",
        "tags": ["inspect", "bundle", "contact_sheet", "multi_angle", "slice", "svg", "image", "light"],
        "example": "rs.viz.inspect_bundle('my_farm', light_overlay=True, attach=True)",
    },
    {
        "name": "viz.attach_svg",
        "namespace": "viz",
        "summary": "Attach a vector SVG string as a real MCP `image/svg+xml` image block on the current execute() response.",
        "signature": "rs.viz.attach_svg(svg: str, title=None) -> dict",
        "params": {"svg": "Valid `<svg>...</svg>` string (e.g. from rs.sim.render_svg or rs.timeline.waveform).", "title": "Optional caption."},
        "returns": "Dict with attached: True, svg_bytes, title.",
        "tags": ["svg", "image", "mcp", "attach", "visual"],
        "example": "snap = rs.sim.render_svg(c)\nrs.viz.attach_svg(snap['svg'], title='Snapshot')",
    },
    {
        "name": "viz.render_svg",
        "namespace": "viz",
        "summary": "Render isometric SVG snapshot (alias for rs.sim.render_svg; pass attach=True to also attach as MCP image).",
        "signature": "rs.viz.render_svg(circuit, ..., attach=False) -> dict",
        "params": {"circuit": "Circuit.", "attach": "When True, automatically calls rs.viz.attach_svg(svg)."},
        "returns": "Dict with svg, svg_bytes, width, height, blocks, gt, saved_to.",
        "tags": ["svg", "isometric", "attach", "image"],
        "example": "rs.viz.render_svg(c, show_subticks=True, attach=True)",
    },
    {
        "name": "viz.waveform",
        "namespace": "viz",
        "summary": "Alias for rs.timeline.waveform (pass attach=True with svg=True to attach waveform SVG as MCP image).",
        "signature": "rs.viz.waveform(circuit, ticks=20, ..., svg=False, attach=False) -> dict",
        "params": {"circuit": "Circuit.", "attach": "When True, generates & attaches waveform SVG as MCP image."},
        "returns": "Waveform dict with channels, transitions, subtick_phases, ascii, optional svg.",
        "tags": ["waveform", "svg", "attach", "timing"],
        "example": "rs.viz.waveform(c, ticks=20, svg=True, attach=True)",
    },
    {
        "name": "viz.diff_svg",
        "namespace": "viz",
        "summary": "Render an isometric/ortho diff SVG highlighting added blocks (green), removed blocks (translucent red ghost), and modified blocks (amber) with summary counts.",
        "signature": "rs.viz.diff_svg(circuit_a, circuit_b, rotation=0, layer_min_y=None, layer_max_y=None, projection='iso', width=760, height=480, show_labels=True, title=None, output_path=None, attach=False) -> dict",
        "params": {
            "circuit_a": "Baseline circuit dict, CircuitBuilder, or rs.store key.",
            "circuit_b": "Target circuit dict, CircuitBuilder, or rs.store key.",
            "rotation": "Quarter-turn rotation 0..3 (default 0).",
            "layer_min_y": "Optional minimum Y-slice filter.",
            "layer_max_y": "Optional maximum Y-slice filter.",
            "projection": "'iso' | 'top' | 'front' | 'side' (default 'iso').",
            "output_path": "Optional destination .svg file path.",
            "attach": "When True, attaches diff SVG as MCP image/svg+xml block.",
        },
        "returns": "Dict with identical, counts, summary, added, removed, modified, svg_bytes, saved_to, svg (or image_attached).",
        "tags": ["diff", "svg", "visual", "compare", "added", "removed", "modified"],
        "example": "rs.viz.diff_svg('before', 'after', attach=True)",
    },
    {
        "name": "viz.six_view",
        "namespace": "viz",
        "summary": "Render a crisp 3x2 6-view orthographic + isometric verification sheet SVG (Top, Front, Right, Left, Iso NE, Iso SW) with optional power_heatmap, light_overlay, Beacon/Conduit annotations, qc_links & subticks.",
        "signature": "rs.viz.six_view(circuit, gt=None, actions=None, light_overlay=False, power_heatmap=False, attach=True, output_path=None, version=None, world_seed=None, qc_links=True, show_subticks=False) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "gt": "Optional target game tick to simulate before rendering.",
            "actions": "Optional timed timeline actions.",
            "light_overlay": "When True, runs world.analyze and overlays spawn/leak cells plus Beacon/Conduit beams & rings.",
            "power_heatmap": "When True, fades structural blocks to muted slate and tints redstone along SS 0..15 cold-to-hot gradient.",
            "attach": "When True (default), attaches 6-view SVG as MCP image/svg+xml block.",
            "output_path": "Optional destination .svg file path.",
        },
        "returns": "Dict with views, block_count, entity_count, power_heatmap, svg_bytes, saved_to, image_attached (or svg).",
        "tags": ["six_view", "6view", "ortho", "isometric", "heatmap", "power_heatmap", "beacon", "conduit", "svg", "verify", "sheet"],
        "example": "rs.viz.six_view('xor', gt=6, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}], power_heatmap=True, attach=True)",
    },
    {
        "name": "viz.wiring_schematic",
        "namespace": "viz",
        "summary": "Render a pure-Python EDA-style 2D redstone wiring schematic SVG with crisp vector component symbols, signal-colored Manhattan wires (SS 0..15), coordinates, and legend (alias: rs.viz.render_wiring_schematic_svg).",
        "signature": "rs.viz.wiring_schematic(circuit, gt=None, actions=None, width=960, height=560, title=None, show_coords=True, version=None, world_seed=None, output_path=None, attach=True) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "gt": "Optional target game tick to simulate before drawing live wire signals.",
            "actions": "Optional timed timeline actions.",
            "width": "SVG width in px (default 960).",
            "height": "SVG height in px (default 560).",
            "title": "Optional custom diagram title.",
            "show_coords": "Annotate (x,y,z) coordinates beneath key components (default True).",
            "output_path": "Optional destination .svg file path.",
            "attach": "When True (default), attaches schematic SVG as MCP image/svg+xml block.",
        },
        "returns": "Dict with circuit, gt, block_count, width, height, svg_bytes, saved_to, image_attached (or svg).",
        "tags": ["wiring", "schematic", "eda", "2d", "diagram", "svg", "wires", "symbols"],
        "example": "rs.viz.wiring_schematic('xor', gt=6, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}], attach=True)",
    },
    {
        "name": "viz.chunk_footprint_svg",
        "namespace": "viz",
        "summary": "Render a pure-stdlib flat-CAD top-down 16x16 chunk-footprint vector SVG showing chunk borders, Java-LCG slime-chunk shading, block footprint, and red cross-boundary markers.",
        "signature": "rs.viz.chunk_footprint_svg(circuit, world_seed=0, width=640, height=420, title=None, version=None, output_path=None, attach=False) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "world_seed": "64-bit world seed for Java-LCG slime-chunk shading (default 0).",
            "width": "SVG width in px (default 640).",
            "height": "SVG height in px (default 420).",
            "output_path": "Optional destination `.svg` file path.",
            "attach": "When True, attaches SVG as MCP `image/svg+xml` block.",
        },
        "returns": "Dict with circuit, svg_bytes, saved_to, svg (or image_attached).",
        "tags": ["chunk", "footprint", "slime_chunk", "svg", "cad", "boundary", "viz"],
        "example": "rs.viz.chunk_footprint_svg('my_build', world_seed=12345, attach=True)",
    },
    {
        "name": "viz.netlist_svg",
        "namespace": "viz",
        "summary": "Render a pure-stdlib flat-CAD layered DAG/grid SVG of `analyze_redstone_nets()` showing Drivers, signal-attenuation wire strips (15..0), red dead-wire >15 callouts, and Sinks.",
        "signature": "rs.viz.netlist_svg(circuit, width=720, height=440, title=None, output_path=None, attach=False) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "width": "SVG width in px (default 720).",
            "height": "SVG height in px (default 440).",
            "output_path": "Optional destination `.svg` file path.",
            "attach": "When True, attaches SVG as MCP `image/svg+xml` block.",
        },
        "returns": "Dict with circuit, svg_bytes, saved_to, svg (or image_attached).",
        "tags": ["netlist", "nets", "dead_wire", "attenuation", "svg", "cad", "viz"],
        "example": "rs.viz.netlist_svg('xor_gate', attach=True)",
    },
    {
        "name": "viz.html_report",
        "namespace": "viz",
        "summary": "Generate a standalone 100% offline flat-CAD HTML engineering report embedding Title Block, 6-View Blueprint SVG (+ optional Power Heatmap tab & Interactive Offline Y-Layer Slicer), 2D EDA Wiring Schematic SVG, Survival BOM + Y-Layer tabs + Entity Roster, Bookmarked Timing Waveform SVG + P0-P5 Phase Summary, 12-Version Compatibility & DRC/Lint Matrix, optional Section 07 A/B Diff, and optional Section 08 Truth-Table & Propagation-Delay Matrix.",
        "signature": "rs.viz.html_report(circuit, version='java_1_21_4', spec=None, ticks=20, actions=None, versions='all', include_world_logic=False, title=None, output_path=None, circuit_b=None, power_heatmap=False, bookmarks=None, delay_matrix=None, include_delay_matrix=False, trace_events=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "version": "Target Minecraft version profile (default 'java_1_21_4').",
            "spec": "Optional formal Boolean/analog spec verified across selected versions.",
            "ticks": "Game ticks for waveform & cross-version behavioral diff (default 20).",
            "actions": "Optional timed timeline actions.",
            "versions": "'all' (12 versions), 'core' (java_1_21_4/java_26_1/bedrock_1_21), 'none', or list/comma-str.",
            "include_world_logic": "Include light/mob-spawning & Beacon/Conduit summary (default False).",
            "title": "Optional custom report title.",
            "output_path": "Optional destination .html file path.",
            "circuit_b": "Optional target circuit for Section 07 A/B Schematic & BOM Diff + inline copyable `.mcfunction` patch.",
            "power_heatmap": "Include offline 6-View Power Heatmap (SS 0..15) tab in Section 02 (default False).",
            "bookmarks": "Optional list of `{'gt': int, 'label': str, 'color': str?}` markers rendered onto the timing waveform.",
            "delay_matrix": "Optional precomputed propagation-delay matrix dict for Section 08.",
            "include_delay_matrix": "Auto-compute Section 08 Truth-Table & Propagation-Delay Matrix for circuits with <= 4 inputs (default False).",
            "trace_events": "Optional list/dict of sub-tick trace events for P0-P5 phase summary bar chart.",
        },
        "returns": "Dict with circuit, version, title, html_bytes, saved_to, html.",
        "tags": ["html", "report", "datasheet", "cad", "offline", "print", "bom", "six_view", "heatmap", "ab_diff", "bookmarks", "delay_matrix", "slicer", "wiring", "waveform", "matrix"],
        "example": "rs.viz.html_report('xor_a', include_delay_matrix=True, power_heatmap=True, output_path='out/report.html')",
    },
    # verify
    {
        "name": "verify.truth_table",
        "namespace": "verify",
        "summary": "Exhaustively verify a Boolean or 0..15 Analog spec against the 3D simulator.",
        "signature": "rs.verify.truth_table(circuit, spec, version=None, settle_ticks=None, require_drc=True, vectors=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "spec": "Spec expression, e.g. 'Y = A ^ B', 'S = A ^ B; C = A & B', 'Y = sub(A, B)'.",
            "version": "Optional Minecraft version string.",
            "settle_ticks": "Optional settle ticks per vector (default None = engine auto).",
            "vectors": "Optional explicit list of test vector dicts.",
        },
        "returns": "Dict with verified: bool, accuracy: float, worst_latency_gt: int, counterexamples: list.",
        "tags": ["proof", "boolean", "analog", "spec"],
        "example": "rs.verify.truth_table(rs.templates.get('xor_gate'), 'Y = A ^ B')",
    },
    {
        "name": "verify.sat",
        "namespace": "verify",
        "summary": "Formally prove Boolean equivalence over all 2^N inputs via netlist extraction + DPLL SAT miter.",
        "signature": "rs.verify.sat(circuit, spec, version=None, settle_ticks=None) -> dict",
        "params": {"circuit": "Circuit dict/builder/store key.", "spec": "Boolean spec string.", "version": "Optional version string."},
        "returns": "Dict with status ('proven_equivalent' | ...), verified: bool, cnf_vars, cnf_clauses, counterexample.",
        "tags": ["formal", "sat", "miter", "equivalence"],
        "example": "rs.verify.sat(c, 'Y = A ^ B')",
    },
    {
        "name": "verify.hazards",
        "namespace": "verify",
        "summary": "Exhaustively test input transitions for static-0, static-1, and dynamic output glitches.",
        "signature": "rs.verify.hazards(circuit, version=None, settle_ticks=None, all_pairs=False) -> dict",
        "params": {"circuit": "Circuit dict/builder/store key.", "version": "Optional version.", "settle_ticks": "Optional settle ticks.", "all_pairs": "Test multi-bit transitions."},
        "returns": "Dict with glitch_free: bool, transitions_tested: int, hazard_count: int, hazards: list.",
        "tags": ["glitch", "timing", "waveform"],
        "example": "rs.verify.hazards(c)",
    },
    {
        "name": "verify.bedrock_determinism",
        "namespace": "verify",
        "summary": "Test a Bedrock Edition circuit across randomized simultaneous piston update orders to prove race-freedom.",
        "signature": "rs.verify.bedrock_determinism(circuit, spec, trials=16, settle_ticks=None) -> dict",
        "params": {"circuit": "Circuit dict/builder/store key.", "spec": "Boolean/analog spec.", "trials": "Randomized order trials (default 16)."},
        "returns": "Dict with deterministic: bool, trials: int, failures: list.",
        "tags": ["bedrock", "race", "determinism", "pistons"],
        "example": "rs.verify.bedrock_determinism(rs.templates.get('xor_gate'), 'Y = A ^ B')",
    },
    {
        "name": "verify.tileable",
        "namespace": "verify",
        "summary": "Prove 1-wide or k-wide side-by-side tileability across 3 adjacent slices with zero crosstalk.",
        "signature": "rs.verify.tileable(circuit, stride=(0, 0, 1), settle_ticks=20) -> dict",
        "params": {"circuit": "Circuit dict/builder/store key.", "stride": "3-tuple slice offset (default (0, 0, 1))."},
        "returns": "Dict with tileable: bool, crosstalk_detected: bool, geometric_collisions: list.",
        "tags": ["slice", "1-wide", "crosstalk"],
        "example": "rs.verify.tileable(rs.templates.get('tileable_1wide_not'), stride=(0, 0, 1))",
    },
    {
        "name": "verify.cross_version",
        "namespace": "verify",
        "summary": "Verify a circuit simultaneously across all 12 Minecraft versions (Java Beta 1.7.3..26.1 + Bedrock 1.21).",
        "signature": "rs.verify.cross_version(circuit, spec, versions=None, settle_ticks=None, require_drc=True) -> dict",
        "params": {"circuit": "Circuit dict/builder/store key.", "spec": "Boolean/analog spec.", "versions": "Optional subset of version strings."},
        "returns": "Dict with all_verified: bool, entries: [{version, verified, drc_valid, worst_latency_gt, reason}].",
        "tags": ["compatibility", "matrix", "bedrock", "java"],
        "example": "rs.verify.cross_version(rs.templates.get('not_gate'), 'Y = !A')",
    },
    {
        "name": "verify.diff_versions",
        "namespace": "verify",
        "summary": "Spec-free multi-version behavioral diff: find first_diff_gt, diverged blocks/outputs/entities, and explain differing Minecraft rule flags.",
        "signature": "rs.verify.diff_versions(circuit, versions=['java_1_21_4','java_26_1','bedrock_1_21'], ticks=40, actions=None, seed=0) -> dict",
        "params": {
            "circuit": "Circuit dict/builder/store key.",
            "versions": "List of versions to compare against versions[0] baseline.",
            "ticks": "Game ticks to simulate identically on each version (default 40).",
            "actions": "Optional timed timeline actions.",
            "seed": "Deterministic RNG / Bedrock tie-break seed (default 0).",
        },
        "returns": "Dict with baseline, versions, ticks, all_identical, diffs ([{version, identical, first_diff_gt, changed_blocks, output_deltas, entity_count_delta, divergent_rule_flags, rule_explanation}]).",
        "tags": ["diff", "versions", "java", "bedrock", "parity", "qc", "spit"],
        "example": "rs.verify.diff_versions(rs.templates.get('sticky_piston_tff'), ['java_1_21_4', 'bedrock_1_21'], ticks=16, actions=[{'gt': 0, 'type': 'set_input', 'port': 'PULSE', 'value': 1}])",
    },
    {
        "name": "verify.parity_matrix",
        "namespace": "verify",
        "summary": "Unified cross-edition parity audit combining spec-free `diff_versions`, optional `cross_version` formal proof, and `circuit.lint` portability findings in one matrix report.",
        "signature": "rs.verify.parity_matrix(circuit, spec=None, versions=None, ticks=40, actions=None, seed=0) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "spec": "Optional Boolean/analog formal specification for cross-version verification.",
            "versions": "Optional list of Minecraft versions (default ['java_1_21_4', 'java_26_1', 'bedrock_1_21']).",
            "ticks": "Game ticks for spec-free behavioral comparison (default 40).",
            "actions": "Optional timed timeline actions.",
            "seed": "Deterministic RNG / Bedrock seed (default 0).",
        },
        "returns": "Unified matrix dict with baseline, versions, all_identical_behavior, all_spec_verified, matrix, portability_findings, diff_versions, cross_version, summary.",
        "tags": ["parity", "matrix", "cross_version", "lint", "portability", "java", "bedrock"],
        "example": "rs.verify.parity_matrix(rs.templates.get('xor_gate'), spec='Y = A ^ B', versions=['java_1_21_4', 'java_26_1', 'bedrock_1_21'])",
    },
    {
        "name": "verify.delay_matrix",
        "namespace": "verify",
        "summary": "Exhaustively simulate input vectors to measure truth table, settle latency (GT), critical path, combinational hazards, optional Hamming-1 transition delays (`t_PLH`/`t_PHL`), analog sweeps, and custom vectors.",
        "signature": "rs.verify.delay_matrix(circuit_id, settle_ticks=32, version=None, max_inputs=6, transition_matrix=False, analog_levels=None, custom_vectors=None) -> dict",
        "params": {
            "circuit_id": "Circuit dict, CircuitBuilder, or rs.store key.",
            "settle_ticks": "Simulation settle window in game ticks (default 32).",
            "version": "Optional Minecraft version string.",
            "max_inputs": "Maximum allowed input ports (default 6 -> 64 vectors).",
            "transition_matrix": "When True, measure single-bit Hamming-1 rising/falling delays (`t_PLH`, `t_PHL`, transition hazards).",
            "analog_levels": "Optional sequence of signal strengths (e.g. `[0, 5, 10, 15]`) swept for analog inputs.",
            "custom_vectors": "Optional explicit list of `{port: val}` input dicts to simulate.",
        },
        "returns": "Dict with critical_path_gt, min_latency_gt, total_vectors, glitch_vectors, hazard_free, vectors, markdown, and optional transition_matrix/t_PLH/t_PHL.",
        "tags": ["delay", "latency", "critical_path", "truth_table", "hazards", "timing", "matrix", "transitions", "tplh", "tphl"],
        "example": "rs.verify.delay_matrix(rs.templates.get('xor_gate'), settle_ticks=24, transition_matrix=True)",
    },
    {
        "name": "verify.golden_vcd",
        "namespace": "verify",
        "summary": "Simulate a circuit and compare its recorded port waveform cycle-by-cycle against a golden IEEE 1364 `.vcd` file or VCD string.",
        "signature": "rs.verify.golden_vcd(circuit, vcd_path, ticks=None, actions=None, version=None, ports=None, world_seed=None, tolerance_gt=0) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "vcd_path": "Path to golden `.vcd` file or raw VCD string.",
            "ticks": "Optional tick count override (defaults to golden VCD duration).",
            "actions": "Optional timed timeline actions.",
            "version": "Optional Minecraft version string.",
            "tolerance_gt": "Allowed timing slack in GT (default 0 = cycle-exact).",
        },
        "returns": "Dict with verified, match, mismatch_count, first_mismatch, mismatches, summary, ticks.",
        "tags": ["vcd", "golden", "waveform", "diff", "regression", "verify"],
        "example": "rs.verify.golden_vcd('xor_gate', 'golden/xor.vcd', actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}])",
    },
    {
        "name": "verify.trials",
        "namespace": "verify",
        "summary": "Run automated redstone, storage-tech, entity & farm trials in parallel across CPU cores.",
        "signature": "rs.verify.trials(circuit, trials, version=None, max_threads=16, world_seed=None) -> dict",
        "params": {
            "circuit": "Circuit dict/builder/store key.",
            "trials": "List of trial dicts: {name, total_ticks, actions, assertions}.",
            "version": "Optional Minecraft version string.",
            "max_threads": "Worker thread cap (default 16).",
            "world_seed": "Optional default deterministic world RNG seed.",
        },
        "returns": "Dict with total, passed, failed, threads_used, elapsed_ms, outcomes.",
        "tags": ["parallel", "storage", "farms", "assertions", "seed", "rng"],
        "example": "rs.verify.trials(c, [{'name': 't1', 'total_ticks': 40, 'actions': [], 'assertions': [{'type': 'no_item_loss'}]}])",
    },
    # trials
    {
        "name": "trials.run",
        "namespace": "trials",
        "summary": "Run automated redstone, storage-tech, entity & farm trials in parallel across CPU cores with optional world_seed.",
        "signature": "rs.trials.run(circuit, trials, version=None, max_threads=16, world_seed=None) -> dict",
        "params": {
            "circuit": "Circuit dict/builder/store key.",
            "trials": "List of trial dicts: {name, total_ticks, seed?, world_seed?, actions, assertions}.",
            "version": "Optional Minecraft version string.",
            "max_threads": "Worker thread cap (default 16).",
            "world_seed": "Optional default deterministic world RNG seed.",
        },
        "returns": "Dict with total, passed, failed, threads_used, elapsed_ms, outcomes.",
        "tags": ["parallel", "trials", "storage", "farms", "assertions", "seed", "rng"],
        "example": "rs.trials.run(c, [{'name': 't1', 'total_ticks': 40, 'actions': [], 'assertions': [{'type': 'no_item_loss'}]}], world_seed=42)",
    },
    {
        "name": "trials.sweep_seeds",
        "namespace": "trials",
        "summary": "Sweep a single trial across a list/range of RNG seeds (setting both seed & world_seed) to detect RNG flakiness in 1 call.",
        "signature": "rs.trials.sweep_seeds(circuit, trial, seeds, version='java_1_21_4', max_threads=None) -> dict",
        "params": {
            "circuit": "Circuit dict/builder/store key.",
            "trial": "Base trial dict: {name, total_ticks, actions, assertions}.",
            "seeds": "List, tuple, or range of integer RNG seeds to sweep.",
            "version": "Minecraft version string (default 'java_1_21_4').",
            "max_threads": "Optional worker thread cap (default None -> 16).",
        },
        "returns": "Dict with total, passed, failed, pass_rate, failing_seeds, results.",
        "tags": ["rng", "seed", "sweep", "flakiness", "determinism", "trials", "parallel"],
        "example": "rs.trials.sweep_seeds(c, {'name': 'farm', 'total_ticks': 40, 'actions': [], 'assertions': [{'type': 'no_item_loss'}]}, range(1, 17))",
    },
    {
        "name": "trials.batch_files",
        "namespace": "trials",
        "summary": "Batch CI test runner across a directory, glob, or list of schematic/circuit files (.litematic, .schem, .schematic, .mcstructure, .nbt, .mcfunction, .json) running DRC/lint, inline/sidecar specs & trials, and optional cross-version verification.",
        "signature": "rs.trials.batch_files(paths_or_dir, pattern='*', recursive=True, version='java_1_21_4', run_lint=True, cross_version=False, trials_suffix='.trials.json', max_threads=8, fail_fast=False) -> dict",
        "params": {
            "paths_or_dir": "Directory path, file path, glob string, or sequence of paths.",
            "pattern": "Filename glob filter when scanning directories (default '*').",
            "recursive": "Recurse into subdirectories (default True).",
            "version": "Default target Minecraft version profile (default 'java_1_21_4').",
            "run_lint": "Run DRC/lint check on every file (default True).",
            "cross_version": "Run cross-version verification/behavioral diff (default False).",
            "trials_suffix": "Sidecar trials filename suffix (default '.trials.json').",
            "max_threads": "Parallel worker thread cap per trial run (default 8).",
            "fail_fast": "Stop immediately after the first failing file (default False).",
        },
        "returns": "CI report dict with passed, total, passed_count, failed_count, skipped_count, elapsed_ms, results, summary.",
        "tags": ["batch", "ci", "directory", "junit", "schematics", "trials", "lint", "regression"],
        "example": "rs.trials.batch_files('builds/', pattern='*.litematic', run_lint=True)",
    },
    {
        "name": "verify.fsm",
        "namespace": "verify",
        "summary": "Explicit-state BFS model checker for sequential circuits (T-flip-flops, latches, counters).",
        "signature": "rs.verify.fsm(circuit, fsm, max_states=256) -> dict",
        "params": {"circuit": "Circuit dict/builder/store key.", "fsm": "FSM specification dict.", "max_states": "State limit."},
        "returns": "Dict with verified, explored_states, checked_transitions, counterexample_path.",
        "tags": ["sequential", "latch", "tff"],
        "example": "rs.verify.fsm(c, fsm_spec)",
    },
    {
        "name": "verify.temporal",
        "namespace": "verify",
        "summary": "Verify bounded LTL temporal properties, clock periods, and burnout safety.",
        "signature": "rs.verify.temporal(circuit, schedule, total_ticks, properties) -> dict",
        "params": {"circuit": "Circuit.", "schedule": "Input events.", "total_ticks": "Horizon GT.", "properties": "LTL property list."},
        "returns": "Dict with verified, total_ticks, results, trace.",
        "tags": ["ltl", "clock", "burnout"],
        "example": "rs.verify.temporal(rs.templates.get('observer_clock'), [], 40, [{'type': 'no_burnout'}])",
    },
    {
        "name": "verify.physics",
        "namespace": "verify",
        "summary": "Verify 3D Minecraft physics assertions (gravity, fluids, TNT explosions, Sculk, items).",
        "signature": "rs.verify.physics(circuit, assertions, schedule=None, total_ticks=120, version=None, world_seed=None, environment=None) -> dict",
        "params": {
            "circuit": "Circuit.",
            "assertions": "Physics assertion list.",
            "schedule": "Optional input schedule.",
            "total_ticks": "Ticks.",
            "version": "Optional Minecraft version string.",
            "world_seed": "Optional deterministic RNG seed.",
            "environment": "Optional WorldEnvironment dict.",
        },
        "returns": "Dict with verified, explosions, water_floods, results.",
        "tags": ["tnt", "fluid", "gravity", "sculk", "seed", "environment"],
        "example": "rs.verify.physics(c, [{'type': 'no_water_flood'}])",
    },
    # world
    {
        "name": "world.analyze",
        "namespace": "world",
        "summary": "Run Mojang-exact light BFS, hostile/creeper/spider spawning, heightmap LC rates, crops, fluids, copper oxidation, Beacon pyramids & Conduit frame analysis.",
        "signature": "rs.world.analyze(circuit, version=None, environment=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "version": "Optional Minecraft version (e.g. 'java_1_16' uses block_light<=7; 'java_1_18'+ uses block_light==0).",
            "environment": "Optional WorldEnvironment dict (time_of_day, weather, dimension, player_pos, slime_chunk, nether_fortress, light_floor_y).",
        },
        "returns": "WorldLogicReport with total_spawnable_cells, interior_spawn_cells, leak_spawn_cells, creeper_only_cells, spider_allowed_cells, estimated_spawns_per_hour, spawn_cells, daylight_detectors, crops, plants, fluid_generators, ice_melt_risks, copper_oxidation, beacons, conduits, warnings.",
        "tags": ["light", "spawning", "creeper", "mob_farm", "spawn_proof", "crops", "daylight", "copper", "beacons", "conduits"],
        "example": "rep = rs.world.analyze(rs.templates.get('creeper_trapdoor_farm'))\n{'creeper': rep['creeper_only_cells'], 'leaks': rep['leak_spawn_cells']}",
    },
    {
        "name": "world.analyze_beacons_conduits",
        "namespace": "world",
        "summary": "Summarize Beacon pyramids (level 0..4, sky beam clearance, stained-glass tint, range, effect duration) and Conduit frames (3x3x3 water cube, frame blocks, active/hostile-attack status, range).",
        "signature": "rs.world.analyze_beacons_conduits(circuit, version=None, environment=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "version": "Optional Minecraft version string.",
            "environment": "Optional WorldEnvironment dict.",
        },
        "returns": "Dict with beacon_count, active_beacons, max_beacon_level, beacons, conduit_count, active_conduits, attacking_conduits, conduits, warnings, summary.",
        "tags": ["beacon", "conduit", "pyramid", "prismarine", "beam", "world", "analyze"],
        "example": "rs.world.analyze_beacons_conduits('beacon_pyramid')",
    },
    {
        "name": "world.optimize",
        "namespace": "world",
        "summary": "Optimize Minecraft world-logic objectives (`spawn_proof`, `min_lights`, `mob_farm`, `mob_farm_patch`, `crop_layout`) with minimal block changes.",
        "signature": "rs.world.optimize(circuit, objective='spawn_proof', version=None, environment=None, steps=None, seed=42, allow_replace_blocks=False) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "objective": "'spawn_proof' | 'min_lights' | 'mob_farm' | 'mob_farm_patch' | 'crop_layout'.",
            "version": "Optional Minecraft version.",
            "environment": "Optional WorldEnvironment dict.",
            "steps": "Optional search steps (None = objective-aware engine default: 200 spawn_proof, 1500 crop_layout, 8000 mob_farm, 15000 min_lights).",
            "seed": "Deterministic RNG seed (default 42).",
            "allow_replace_blocks": "For `min_lights`, allow replacing non-protected blocks with lanterns (default False).",
        },
        "returns": "Dict with objective, evaluations, blocks_changed, initial_spawn_proof, best_spawn_proof, initial_mob_farm, best_mob_farm, initial_crop_layout, best_crop_layout, initial_min_lights, best_min_lights, history, best_circuit.",
        "tags": ["spawn_proof", "min_lights", "lighting", "mob_farm", "mob_farm_patch", "crop_layout", "hill_climb"],
        "example": "opt = rs.world.optimize(room, objective='min_lights')\nrs.store['lit'] = opt['best_circuit']\nopt['best_min_lights']",
    },
    {
        "name": "world.spawn_proof",
        "namespace": "world",
        "summary": "1-call convenience wrapper combining world.analyze + world.optimize(objective='spawn_proof'), returning before/after hostile/leak counts + block diff + optional rs.store save.",
        "signature": "rs.world.spawn_proof(circuit, steps=200, version=None, environment=None, save_as=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "steps": "Optimization steps (default 200).",
            "version": "Optional Minecraft version string.",
            "environment": "Optional WorldEnvironment dict.",
            "save_as": "Optional rs.store key to persist the spawn-proofed circuit.",
        },
        "returns": "Dict with saved_as, is_spawn_proof, before, after, blocks_changed, evaluations, diff, best_spawn_proof, best_circuit.",
        "tags": ["spawn_proof", "lighting", "world", "leaks", "optimize"],
        "example": "rs.world.spawn_proof('dark_room', steps=160, save_as='lit_room')",
    },
    {
        "name": "world.is_slime_chunk",
        "namespace": "world",
        "summary": "Exact Mojang Java (`WorldgenRandom.seedSlimeChunk` 48-bit LCG) & Bedrock MT19937 Slime Chunk test for chunk `(cx, cz)` and world `seed`.",
        "signature": "rs.world.is_slime_chunk(cx: int, cz: int, seed: int = 0, version='java_1_21_4') -> bool",
        "params": {
            "cx": "Chunk X coordinate (`block_x >> 4`).",
            "cz": "Chunk Z coordinate (`block_z >> 4`).",
            "seed": "64-bit Minecraft world seed (ignored on Bedrock, which is seed-independent).",
            "version": "Minecraft version profile (default 'java_1_21_4').",
        },
        "returns": "Boolean True if chunk (cx, cz) is a Slime Chunk, False otherwise.",
        "tags": ["slime", "slime_chunk", "seed", "world", "chunk", "bedrock", "java"],
        "example": "rs.world.is_slime_chunk(0, 0, 7)",
    },
    {
        "name": "world.find_slime_seeds",
        "namespace": "world",
        "summary": "Find `count` Minecraft world seeds >= `start_seed` where chunk `(cx, cz)` is a Slime Chunk.",
        "signature": "rs.world.find_slime_seeds(cx=0, cz=0, start_seed=0, count=5, version='java_1_21_4') -> list[int]",
        "params": {
            "cx": "Chunk X coordinate (default 0).",
            "cz": "Chunk Z coordinate (default 0).",
            "start_seed": "First seed to test (default 0).",
            "count": "Number of matching seeds to return (default 5).",
            "version": "Minecraft version profile (default 'java_1_21_4').",
        },
        "returns": "List of integer world seeds where (cx, cz) is a Slime Chunk.",
        "tags": ["slime", "slime_chunk", "seed", "search", "world"],
        "example": "rs.world.find_slime_seeds(0, 0, start_seed=0, count=5)",
    },
    # optimize
    {
        "name": "optimize.hill_climb",
        "namespace": "optimize",
        "summary": "Synthesize or compact/speed-up a redstone circuit under formal equivalence proof.",
        "signature": "rs.optimize.hill_climb(circuit, spec=None, objective='balanced', strategy='hybrid', steps=1200, restarts=2, seed=42, versions=None, version=None, tile_stride=None, editable_bounds=None, vectors=None, settle_ticks=None) -> dict",
        "params": {
            "circuit": "Circuit dict/builder/store key.",
            "spec": "Target Boolean/analog spec (or pass vectors).",
            "objective": "'balanced' | 'volume' | 'latency' | 'components' | 'glitch_free' | 'spawn_proof' | 'mob_farm'.",
            "strategy": "'hybrid' | 'hill_climb' | 'anneal'.",
            "steps": "Search steps.",
            "restarts": "Multi-start count.",
            "seed": "RNG seed.",
            "versions": "Optional list of Minecraft versions that must all remain verified.",
            "settle_ticks": "Optional settle ticks per vector (default None = engine dynamic default_settle_ticks).",
        },
        "returns": "Dict with elapsed_ms, evaluations, pruned_blocks, initial_metrics, best_metrics, pareto_front, best_circuit.",
        "tags": ["compact", "synthesize", "anneal", "pareto"],
        "example": "opt = rs.optimize.hill_climb(rs.templates.get('xor_bulky'), 'Y = A ^ B', steps=300)\nopt['best_metrics']",
    },
    {
        "name": "optimize.tnt_cannon",
        "namespace": "optimize",
        "summary": "Optimize a TNT cannon's repeater delays & propellant TNT charges (with restarts, exhaustive search, out-of-reach diagnostics, block diff & shot log) under hard zero self-damage.",
        "signature": "rs.optimize.tnt_cannon(circuit, target, steps=40, fire_port='FIRE', total_ticks=140, seed=42, max_charge_tnt=None, min_charge_tnt=1, restarts=3, exhaustive=False, max_shots_logged=64, reach_tolerance=3.0) -> dict",
        "params": {
            "circuit": "Cannon circuit dict/builder/store key.",
            "target": "3-tuple `(x, y, z)` impact coordinate.",
            "steps": "Optimization steps per restart (default 40).",
            "fire_port": "Trigger input port name (default `'FIRE'`).",
            "total_ticks": "Ballistic flight simulation horizon in GT (default 140).",
            "seed": "Deterministic RNG seed (default 42).",
            "max_charge_tnt": "Optional maximum charge TNT blocks allowed in the barrel.",
            "min_charge_tnt": "Minimum charge TNT blocks in the barrel (default 1).",
            "restarts": "Number of stochastic random restarts (default 3).",
            "exhaustive": "Enumerate all distinct charge/repeater settings when small enough (default False).",
            "max_shots_logged": "Maximum shot telemetry records returned in `shots` (default 64).",
            "reach_tolerance": "Miss-distance threshold in blocks below which target is reachable (default 3.0).",
        },
        "returns": "Dict with initial_dist, best_dist, best_impact_pos, self_damage, evaluations, out_of_reach, out_of_reach_reason, furthest_impact_pos, furthest_range, exhaustive_used, changes, shots, best_circuit.",
        "tags": ["ballistics", "cannon", "tnt", "physics", "exhaustive"],
        "example": "rs.optimize.tnt_cannon(rs.templates.get('tnt_cannon'), (24.0, 2.0, 1.5), steps=25, exhaustive=True)",
    },
    {
        "name": "optimize.mace_loadout",
        "namespace": "optimize",
        "summary": "Compute smallest one-shot drop heights, best enchantment choice, and damage-vs-height curves across unenchanted, Breach I-IV, and Density I-V Maces.",
        "signature": "rs.optimize.mace_loadout(target_health=20.0, armor=20.0, armor_toughness=12.0, protection=16, max_height=64, allow_crit=True) -> dict",
        "params": {
            "target_health": "Target mob/player health in half-hearts (default 20.0).",
            "armor": "Target armor points 0..30 (default 20.0 = full diamond/netherite).",
            "armor_toughness": "Target armor toughness 0..20 (alias `toughness`, default 12.0 = full netherite).",
            "protection": "Total Protection EPF points 0..20 (default 16 = Prot IV x4).",
            "max_height": "Maximum drop height in blocks 2..512 (default 64).",
            "allow_crit": "Include 1.5x falling critical hit multiplier (alias `critical`, default True).",
        },
        "returns": "Dict with target_health, armor, toughness, protection_points, critical, max_height, best_choice, best_min_one_shot_height, loadouts, damage_curve.",
        "tags": ["mace", "breach", "density", "combat", "loadout", "damage", "optimize"],
        "example": "rs.optimize.mace_loadout(target_health=20.0, armor=20.0, armor_toughness=12.0, protection=16, max_height=64, allow_crit=True)",
    },
    # timeline
    {
        "name": "timeline.causal_backtrace",
        "namespace": "timeline",
        "summary": "Trace exact sub-tick causal chain explaining why block `pos` changed at tick `gt`.",
        "signature": "rs.timeline.causal_backtrace(circuit, pos, gt=20, actions=None, window_gt=24, max_depth=16, version=None, world_seed=None) -> dict",
        "params": {
            "circuit": "Circuit.",
            "pos": "(x, y, z) target block.",
            "gt": "Target game tick.",
            "actions": "Optional timed input actions.",
            "window_gt": "Lookback window in GT (default 24).",
            "max_depth": "Maximum causal graph traversal depth (default 16).",
            "version": "Optional Minecraft version string.",
            "world_seed": "Optional deterministic world RNG seed.",
        },
        "returns": "CausalTrace dict with target_gt, target_pos, events, edges, root_causes.",
        "tags": ["debug", "subtick", "backtrace", "why"],
        "example": "rs.timeline.causal_backtrace(c, pos=(5, 1, 1), gt=20, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}])",
    },
    {
        "name": "timeline.causal_trace",
        "namespace": "timeline",
        "summary": "Trace the sub-tick causal chain behind a change at `pos` on an already open timeline.",
        "signature": "rs.timeline.causal_trace(timeline_id: int, pos, gt=None, window_gt=24, max_depth=16) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "(x, y, z) target block.",
            "gt": "Target game tick (default: current tick).",
            "window_gt": "Lookback window in GT (default 24).",
            "max_depth": "Maximum causal graph traversal depth (default 16).",
        },
        "returns": "CausalTrace dict with target_gt, target_pos, events, edges, root_causes.",
        "tags": ["debug", "subtick", "backtrace", "causal", "why"],
        "example": "rs.timeline.causal_trace(tid, pos=(5, 1, 1))",
    },
    {
        "name": "timeline.explain",
        "namespace": "timeline",
        "summary": "Auto-locate and explain in plain English (P0..P5 sub-tick phases) why block `pos` changed, including 3x3x3 neighborhood before/after.",
        "signature": "rs.timeline.explain(circuit, pos, gt=None, actions=None, max_depth=8, version='java_1_21_4') -> dict",
        "params": {
            "circuit": "Circuit dict/builder/store key.",
            "pos": "(x, y, z) block coordinate to explain.",
            "gt": "Optional target GT (if None, auto-scans up to 40 GT for the latest tick where `pos` changed).",
            "actions": "Optional timed timeline actions.",
            "max_depth": "Causal backtrace depth limit (default 8).",
            "version": "Minecraft version string (default 'java_1_21_4').",
        },
        "returns": "Dict with pos, target_gt, version, changed, before_block, after_block, neighborhood_before, neighborhood_after, root_causes, subtick_events, causal_events, causal_edges, explanation.",
        "tags": ["debug", "explain", "subtick", "causal", "p0", "p5", "why"],
        "example": "rs.timeline.explain(c, pos=(5, 1, 1), actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}])['explanation']",
    },
    {
        "name": "timeline.open",
        "namespace": "timeline",
        "summary": "Open a stateful time-travel timeline session supporting branching, seek, and delta/sub-tick stepping.",
        "signature": "rs.timeline.open(circuit, version=None, keyframe_interval=10, actions=None, world_seed=None, bedrock_seed=0) -> dict",
        "params": {
            "circuit": "Circuit.",
            "version": "Optional version.",
            "keyframe_interval": "Keyframe interval GT.",
            "actions": "Optional initial actions.",
            "world_seed": "Optional deterministic world RNG seed.",
            "bedrock_seed": "Optional Bedrock piston tie-break seed (default 0).",
        },
        "returns": "Dict with timeline_id, state.",
        "tags": ["time_travel", "branch", "session", "seed"],
        "example": "tl = rs.timeline.open(c); tid = tl['timeline_id']; rs.timeline.step(tid, 10); rs.timeline.close(tid)",
    },
    {
        "name": "timeline.step",
        "namespace": "timeline",
        "summary": "Step an open timeline session forward by N ticks (returns full snapshot).",
        "signature": "rs.timeline.step(timeline_id: int, ticks=1) -> dict",
        "params": {"timeline_id": "Timeline id.", "ticks": "Ticks to step."},
        "returns": "TimelineState snapshot. On Bedrock with `villages`: [{center, min, max, golems_from, golems_to, villagers, claimed, unclaimed, golems_made, no_golem_because}].",
        "tags": ["time_travel", "step"],
        "example": "rs.timeline.step(tid, 20)",
    },
    {
        "name": "timeline.step_delta",
        "namespace": "timeline",
        "summary": "Step an open timeline forward and return only changed/removed blocks (ultra-low bandwidth).",
        "signature": "rs.timeline.step_delta(timeline_id: int, ticks=1) -> dict",
        "params": {"timeline_id": "Timeline id.", "ticks": "Ticks to step."},
        "returns": "Dict with gt, outputs, changed_blocks, removed_positions, entities.",
        "tags": ["time_travel", "delta", "fast"],
        "example": "rs.timeline.step_delta(tid, 4)",
    },
    {
        "name": "timeline.step_subtick",
        "namespace": "timeline",
        "summary": "Step an open timeline forward by a single Mojang sub-tick micro-phase (TileTick -> BlockEvent -> Entity/Update).",
        "signature": "rs.timeline.step_subtick(timeline_id: int) -> dict",
        "params": {"timeline_id": "Timeline id from rs.timeline.open."},
        "returns": "TimelineState snapshot with subtick_step ({gt, phase, phase_name, label, pos, finished_gt, remaining_in_phase, stage_after, new_events}).",
        "tags": ["time_travel", "subtick", "microstep", "0tick", "update_order", "debug"],
        "example": "st = rs.timeline.step_subtick(tid); st['subtick_step']",
    },
    {
        "name": "timeline.waveform",
        "namespace": "timeline",
        "summary": "Capture a multi-channel digital/analog logic-analyzer waveform across ticks with transitions, sub-tick phase counts, ASCII art, and optional SVG.",
        "signature": "rs.timeline.waveform(circuit, ticks=20, actions=None, ports=None, probes=None, include_subticks=True, svg=False, output_path=None, version=None, world_seed=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "ticks": "Number of game ticks to record (default 20).",
            "actions": "Optional timed timeline actions.",
            "ports": "Optional list of port names to include.",
            "probes": "Optional block coordinates `[x,y,z]` or `{name, pos}` probes to trace.",
            "include_subticks": "Record Phase 1-5 sub-tick event counts per tick (default True).",
            "svg": "Include vector SVG timing diagram string in response (default False).",
            "output_path": "Optional destination .svg file path.",
            "version": "Optional Minecraft version string.",
            "world_seed": "Optional deterministic world RNG seed.",
        },
        "returns": "Dict with ticks, gt_range, channels, analog_channels, transitions, subtick_phases, ascii, optional svg and saved_to.",
        "tags": ["waveform", "logic_analyzer", "timing", "svg", "ascii", "subtick", "analog"],
        "example": "wf = rs.timeline.waveform(c, ticks=20, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}], svg=True)",
    },
    {
        "name": "timeline.seek",
        "namespace": "timeline",
        "summary": "Jump an open timeline deterministically to any past or future game tick.",
        "signature": "rs.timeline.seek(timeline_id: int, gt: int) -> dict",
        "params": {"timeline_id": "Timeline id.", "gt": "Target game tick."},
        "returns": "TimelineState snapshot at gt.",
        "tags": ["time_travel", "rewind", "seek"],
        "example": "rs.timeline.seek(tid, 0)",
    },
    {
        "name": "timeline.edit_at",
        "namespace": "timeline",
        "summary": "Inject an action at tick `gt` (auto-forks a new timeline branch if editing the past).",
        "signature": "rs.timeline.edit_at(timeline_id: int, gt: int, action: dict) -> dict",
        "params": {"timeline_id": "Timeline id.", "gt": "Tick.", "action": "Action dict."},
        "returns": "Updated TimelineState (with new branch_id if forked).",
        "tags": ["time_travel", "branch", "fork"],
        "example": "rs.timeline.edit_at(tid, 0, {'type': 'set_input', 'port': 'A', 'value': 1})",
    },
    {
        "name": "timeline.switch_branch",
        "namespace": "timeline",
        "summary": "Switch between forked timeline branches at an optional target tick.",
        "signature": "rs.timeline.switch_branch(timeline_id: int, branch_id: int, gt=None) -> dict",
        "params": {"timeline_id": "Timeline id.", "branch_id": "Branch index.", "gt": "Optional target tick."},
        "returns": "TimelineState on selected branch.",
        "tags": ["time_travel", "branch"],
        "example": "rs.timeline.switch_branch(tid, 0, gt=20)",
    },
    {
        "name": "timeline.state",
        "namespace": "timeline",
        "summary": "Fetch current state snapshot of an open timeline.",
        "signature": "rs.timeline.state(timeline_id: int) -> dict",
        "params": {"timeline_id": "Timeline id."},
        "returns": "TimelineState snapshot.",
        "tags": ["time_travel", "inspect"],
        "example": "rs.timeline.state(tid)",
    },
    {
        "name": "timeline.subticks",
        "namespace": "timeline",
        "summary": "List sub-tick execution phase events recorded at tick `gt`.",
        "signature": "rs.timeline.subticks(timeline_id: int, gt: int) -> dict",
        "params": {"timeline_id": "Timeline id.", "gt": "Game tick."},
        "returns": "Dict with gt and subtick events.",
        "tags": ["subtick", "debug", "phases"],
        "example": "rs.timeline.subticks(tid, 4)",
    },
    {
        "name": "timeline.close",
        "namespace": "timeline",
        "summary": "Close an open timeline session and free memory.",
        "signature": "rs.timeline.close(timeline_id: int) -> dict",
        "params": {"timeline_id": "Timeline id."},
        "returns": "Dict with closed: bool.",
        "tags": ["time_travel", "cleanup"],
        "example": "rs.timeline.close(tid)",
    },
    {
        "name": "timeline.strike_lightning",
        "namespace": "timeline",
        "summary": "Strike lightning at integer voxel `pos` on an open timeline (redirects to lightning rods, charges creepers, de-oxidizes copper, transforms villagers/pigs/mooshrooms).",
        "signature": "rs.timeline.strike_lightning(timeline_id: int, pos: Sequence[int]) -> dict",
        "params": {"timeline_id": "Open timeline id.", "pos": "3-tuple/list integer [x, y, z] strike coordinate."},
        "returns": "Updated TimelineState snapshot.",
        "tags": ["lightning", "storm", "lightning_rod", "copper", "creeper", "timeline"],
        "example": "rs.timeline.strike_lightning(tid, [5, 3, 2])",
    },
    {
        "name": "timeline.give_allay_item",
        "namespace": "timeline",
        "summary": "Give (or clear with item=None) an Allay's held filter item on an open timeline.",
        "signature": "rs.timeline.give_allay_item(timeline_id: int, entity_id: int, item: Optional[str] = None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the target Allay.",
            "item": "Minecraft item ID string (e.g. 'diamond') or None to clear held item.",
        },
        "returns": "Dict with ok: bool and updated TimelineState under state.",
        "tags": ["allay", "sorter", "nonstackable", "item", "entity", "timeline"],
        "example": "rs.timeline.give_allay_item(tid, 1, 'iron_sword')",
    },
    {
        "name": "timeline.detonate_creeper",
        "namespace": "timeline",
        "summary": "Detonate a Creeper entity (normal or charged) on an open timeline.",
        "signature": "rs.timeline.detonate_creeper(timeline_id: int, entity_id: int) -> dict",
        "params": {"timeline_id": "Open timeline id.", "entity_id": "Entity ID of the target Creeper."},
        "returns": "Dict with ok: bool and updated TimelineState under state.",
        "tags": ["creeper", "explosion", "charged", "mob_head", "entity", "timeline"],
        "example": "rs.timeline.detonate_creeper(tid, 1)",
    },
    {
        "name": "timeline.interact_redstone_ore",
        "namespace": "timeline",
        "summary": "Interact with / step on Redstone Ore or Deepslate Redstone Ore at `pos`, lighting it and firing neighbor/observer updates.",
        "signature": "rs.timeline.interact_redstone_ore(timeline_id: int, pos: Sequence[int]) -> dict",
        "params": {"timeline_id": "Open timeline id.", "pos": "3-tuple/list integer [x, y, z] ore coordinate."},
        "returns": "Dict with ok: bool and updated TimelineState under state.",
        "tags": ["redstone_ore", "bud", "observer", "interact", "timeline"],
        "example": "rs.timeline.interact_redstone_ore(tid, [2, 1, 2])",
    },
    {
        "name": "timeline.interact_bed",
        "namespace": "timeline",
        "summary": "Interact with a Bed at `pos` on an open timeline (triggers Nether/End bed explosion or Overworld sleep/respawn interaction).",
        "signature": "rs.timeline.interact_bed(timeline_id: int, pos: Sequence[int]) -> dict",
        "params": {"timeline_id": "Open timeline id.", "pos": "3-tuple/list integer [x, y, z] bed coordinate."},
        "returns": "Dict with interaction outcome and updated TimelineState.",
        "tags": ["bed", "explosion", "nether", "end", "interact", "timeline"],
        "example": "rs.timeline.interact_bed(tid, [2, 1, 2])",
    },
    {
        "name": "timeline.interact_respawn_anchor",
        "namespace": "timeline",
        "summary": "Interact with a Respawn Anchor at `pos` on an open timeline (charges glowstone or detonates in Overworld/End).",
        "signature": "rs.timeline.interact_respawn_anchor(timeline_id: int, pos: Sequence[int]) -> dict",
        "params": {"timeline_id": "Open timeline id.", "pos": "3-tuple/list integer [x, y, z] anchor coordinate."},
        "returns": "Dict with interaction outcome and updated TimelineState.",
        "tags": ["respawn_anchor", "glowstone", "comparator", "explosion", "interact", "timeline"],
        "example": "rs.timeline.interact_respawn_anchor(tid, [2, 1, 2])",
    },
    {
        "name": "timeline.interact_dragon_egg",
        "namespace": "timeline",
        "summary": "Interact with a Dragon Egg at `pos` on an open timeline (teleports deterministically and triggers neighbor/observer updates).",
        "signature": "rs.timeline.interact_dragon_egg(timeline_id: int, pos: Sequence[int]) -> dict",
        "params": {"timeline_id": "Open timeline id.", "pos": "3-tuple/list integer [x, y, z] dragon egg coordinate."},
        "returns": "Dict with interaction outcome and updated TimelineState.",
        "tags": ["dragon_egg", "teleport", "rng", "observer", "interact", "timeline"],
        "example": "rs.timeline.interact_dragon_egg(tid, [2, 1, 2])",
    },
    {
        "name": "timeline.set_boat_input",
        "namespace": "timeline",
        "summary": "Apply 2D steering thrust `[forward, strafe]` to a Boat or Chest Boat entity on an open timeline (ice highways, water elevators).",
        "signature": "rs.timeline.set_boat_input(timeline_id: int, entity_id: int, thrust: Sequence[float]) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the Boat / Chest Boat.",
            "thrust": "2-tuple/list of floats [tx, tz] steering thrust.",
        },
        "returns": "Dict with outcome and updated TimelineState.",
        "tags": ["boat", "ice_highway", "blue_ice", "physics", "steering", "timeline"],
        "example": "rs.timeline.set_boat_input(tid, 1, [1.0, 0.0])",
    },
    {
        "name": "timeline.interact_vault",
        "namespace": "timeline",
        "summary": "Unlock a 1.21 Trial Chamber Vault at `pos` for `player` using `key_item` ('trial_key' or 'ominous_trial_key').",
        "signature": "rs.timeline.interact_vault(timeline_id: int, pos: Sequence[int], player='p1', key_item='trial_key') -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Integer [x, y, z] coordinates of the Vault block.",
            "player": "Player identifier tracking per-player loot lock (default 'p1').",
            "key_item": "'trial_key' or 'ominous_trial_key' (default 'trial_key').",
        },
        "returns": "Dict with unlock result, ejected loot, and updated TimelineState.",
        "tags": ["vault", "trial_chamber", "ominous", "key", "loot", "timeline"],
        "example": "rs.timeline.interact_vault(tid, [2, 1, 2], player='p1', key_item='ominous_trial_key')",
    },
    {
        "name": "timeline.cure_villager",
        "namespace": "timeline",
        "summary": "Start curing a Zombie Villager entity (Weakness + Golden Apple -> Villager with preserved profession).",
        "signature": "rs.timeline.cure_villager(timeline_id: int, entity_id: int, fast_ticks=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the Zombie Villager.",
            "fast_ticks": "Optional shortened conversion timer in GT for fast simulation tests.",
        },
        "returns": "Dict with cure initiation result and updated TimelineState.",
        "tags": ["villager", "zombie_villager", "curing", "trading", "timeline"],
        "example": "rs.timeline.cure_villager(tid, 1, fast_ticks=20)",
    },
    {
        "name": "timeline.apply_ominous_bottle",
        "namespace": "timeline",
        "summary": "Apply Bad Omen (Ominous Bottle I..V, amplifier 0..4) to trigger Trial Omen / Raid Omen on an open timeline.",
        "signature": "rs.timeline.apply_ominous_bottle(timeline_id: int, amplifier=0) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "amplifier": "Bad Omen amplifier 0..4 (Ominous Bottle I..V, default 0).",
        },
        "returns": "Dict with Bad Omen / Trial Omen / Raid Omen activation state.",
        "tags": ["ominous", "bad_omen", "trial_omen", "raid", "trial_spawner", "timeline"],
        "example": "rs.timeline.apply_ominous_bottle(tid, amplifier=2)",
    },
    {
        "name": "timeline.ring_bell",
        "namespace": "timeline",
        "summary": "Ring a Bell block at `pos` on an open timeline (emits vibration, alerts villagers; raiders within 48 blocks glow 45 GT later if one is within 32).",
        "signature": "rs.timeline.ring_bell(timeline_id: int, pos: Sequence[int]) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Integer [x, y, z] coordinates of the Bell block.",
        },
        "returns": "Dict with ok, glowing_raiders (how many will glow), reveal_in_gt (45 or None), state.",
        "tags": ["bell", "raid", "villager", "vibration", "sculk", "timeline"],
        "example": "rs.timeline.ring_bell(tid, [3, 2, 1])",
    },
    {
        "name": "timeline.reel_fishing_bobber",
        "namespace": "timeline",
        "summary": "Reel in a Fishing Bobber entity on an open timeline (harvests fish/treasure/junk catch or pulls hooked entity).",
        "signature": "rs.timeline.reel_fishing_bobber(timeline_id: int, entity_id: int) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the Fishing Bobber.",
        },
        "returns": "Dict with biting, in_open_water, caught_category (fish|junk|treasure|None), caught_item, xp_awarded, durability_cost (1 catch, 3 item, 5 entity, 2 stuck in ground, 0 nothing), state.",
        "tags": ["fishing", "bobber", "afk_fish", "loot", "timeline"],
        "example": "rs.timeline.reel_fishing_bobber(tid, 1)",
    },
    {
        "name": "timeline.damage_mob",
        "namespace": "timeline",
        "summary": "Deal `amount` damage to a mob entity on an open timeline (optional `is_axe=True` disables raised shields for 100 GT; triggers drops, Infested/Oozing/Weaving/Wind Charged, Creaking resin).",
        "signature": "rs.timeline.damage_mob(timeline_id: int, entity_id: int, amount=1.0, is_axe=None, attacker_id=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the target mob.",
            "amount": "Damage amount in half-hearts (default 1.0).",
            "is_axe": "Optional True for axe strike that disables a raised Shield for 100 GT.",
            "attacker_id": "Optional Entity ID of the mob that struck. A Warden turns on it at once.",
        },
        "returns": "Dict with damage/death/shield/resin/potion-effect result and updated TimelineState.",
        "tags": ["mob", "damage", "combat", "shield", "axe", "creaking", "resin", "infested", "oozing", "timeline"],
        "example": "rs.timeline.damage_mob(tid, 1, amount=4.0, is_axe=True)",
    },
    {
        "name": "timeline.subticks_filtered",
        "namespace": "timeline",
        "summary": "Fetch sub-tick P0..P5 events for `gt` filtered by phase numbers (`phases`) and/or voxel coordinate (`pos`).",
        "signature": "rs.timeline.subticks_filtered(timeline_id: int, gt=None, phases=None, pos=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "gt": "Target game tick (defaults to current timeline tick).",
            "phases": "Optional list of sub-tick phases (0..5) to keep.",
            "pos": "Optional `[x, y, z]` voxel coordinate filter.",
        },
        "returns": "Dict with filtered events, total_events, filtered_count, filters.",
        "tags": ["subtick", "phase", "filter", "debug", "timeline"],
        "example": "rs.timeline.subticks_filtered(tid, gt=4, phases=[1, 3], pos=[2, 1, 0])",
    },
    {
        "name": "timeline.ignite_block",
        "namespace": "timeline",
        "summary": "Ignite a block or Obsidian Nether Portal frame at `pos` using `flint_and_steel` or `fire_charge` on an open timeline.",
        "signature": "rs.timeline.ignite_block(timeline_id: int, pos: list[int], item='flint_and_steel') -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Target `[x, y, z]` block coordinate.",
            "item": "Ignition item (`'flint_and_steel'` or `'fire_charge'`).",
        },
        "returns": "Dict with ignition/portal outcome and updated TimelineState.",
        "tags": ["fire", "ignite", "nether_portal", "flint_and_steel", "tnt", "timeline"],
        "example": "rs.timeline.ignite_block(tid, [1, 1, 0], item='flint_and_steel')",
    },
    {
        "name": "timeline.repair_iron_golem",
        "namespace": "timeline",
        "summary": "Repair a damaged Iron Golem (+25 HP per Iron Ingot) on an open timeline, updating its crackiness tier.",
        "signature": "rs.timeline.repair_iron_golem(timeline_id: int, entity_id: int) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the Iron Golem.",
        },
        "returns": "Dict with updated health, crackiness tier, and TimelineState.",
        "tags": ["iron_golem", "repair", "crackiness", "mob", "timeline"],
        "example": "rs.timeline.repair_iron_golem(tid, 1)",
    },
    {
        "name": "timeline.equip_mob",
        "namespace": "timeline",
        "summary": "Equip an armor/helmet/boots/shield item (e.g. `iron_helmet`, `carved_pumpkin`, `diamond_boots`, `shield` with optional `shield_raised=True`) onto a living mob on an open timeline.",
        "signature": "rs.timeline.equip_mob(timeline_id: int, entity_id: int, item: str, frost_walker_level=None, shield_raised=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the target mob.",
            "item": "Minecraft item ID (e.g. `'iron_helmet'`, `'golden_helmet'`, `'diamond_boots'`, `'carved_pumpkin'`, `'shield'`).",
            "frost_walker_level": "Optional Frost Walker enchantment level (e.g. 1 or 2) when equipping boots.",
            "shield_raised": "Optional True/False to raise or lower an equipped Shield (5 GT warmup before blocking).",
        },
        "returns": "Dict with equipped armor/shield/durability and updated TimelineState.",
        "tags": ["mob", "equip", "helmet", "boots", "shield", "frost_walker", "armor", "sunlight", "timeline"],
        "example": "rs.timeline.equip_mob(tid, 1, 'shield', shield_raised=True)",
    },
    {
        "name": "timeline.set_mob_immunity",
        "namespace": "timeline",
        "summary": "Set `IsImmuneToZombification` on a Piglin, Piglin Brute, or Hoglin on an open timeline.",
        "signature": "rs.timeline.set_mob_immunity(timeline_id: int, entity_id: int, immune_to_zombification=True) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the Piglin/Piglin Brute/Hoglin.",
            "immune_to_zombification": "True to prevent Overworld zombification (default True).",
        },
        "returns": "Dict with updated immunity flag and TimelineState.",
        "tags": ["piglin", "hoglin", "zombification", "immunity", "mob", "timeline"],
        "example": "rs.timeline.set_mob_immunity(tid, 1, True)",
    },
    {
        "name": "timeline.throw_potion",
        "namespace": "timeline",
        "summary": "Throw a Splash Potion projectile from `pos` with velocity `vel` on an open timeline (`water`, `weakness`, `fire_resistance`, `wind_charged`, `oozing`, `weaving`, `infested`, etc.).",
        "signature": "rs.timeline.throw_potion(timeline_id: int, pos: list[float], vel: list[float], potion='water') -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Spawn `[x, y, z]` coordinates.",
            "vel": "Initial `[vx, vy, vz]` velocity vector.",
            "potion": "Potion type string (default `'water'`).",
        },
        "returns": "Dict with spawned potion entity id and updated TimelineState.",
        "tags": ["potion", "splash_potion", "projectile", "fire", "weakness", "timeline"],
        "example": "rs.timeline.throw_potion(tid, [1.5, 2.5, 1.5], [0.2, 0.0, 0.0], potion='water')",
    },
    {
        "name": "timeline.campfire_add_item",
        "namespace": "timeline",
        "summary": "Add a raw food item onto a lit Campfire at `pos` on an open timeline (up to 4 slots, 600 GT cook cycle).",
        "signature": "rs.timeline.campfire_add_item(timeline_id: int, pos: list[int], item: str) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Campfire integer `[x, y, z]` voxel position.",
            "item": "Raw food item ID (e.g. `'beef'`, `'porkchop'`, `'potato'`).",
        },
        "returns": "Dict with slot assignment and updated TimelineState.",
        "tags": ["campfire", "cooking", "food", "farm", "timeline"],
        "example": "rs.timeline.campfire_add_item(tid, [1, 1, 1], 'beef')",
    },
    {
        "name": "timeline.extinguish_campfire",
        "namespace": "timeline",
        "summary": "Extinguish a lit Campfire / Soul Campfire at `pos` on an open timeline (sets `lit=false`, drops cooking items & notifies observers).",
        "signature": "rs.timeline.extinguish_campfire(timeline_id: int, pos: list[int]) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Campfire integer `[x, y, z]` voxel position.",
        },
        "returns": "Dict with extinguished status and updated TimelineState.",
        "tags": ["campfire", "extinguish", "observer", "timeline"],
        "example": "rs.timeline.extinguish_campfire(tid, [1, 1, 1])",
    },
    {
        "name": "timeline.insert_ender_eye",
        "namespace": "timeline",
        "summary": "Insert an Eye of Ender into an End Portal Frame at `pos` (sets `eye=true`, emits comparator SS 15, and opens 3x3 End Portal when all 12 frames are filled).",
        "signature": "rs.timeline.insert_ender_eye(timeline_id: int, pos: list[int]) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "End Portal Frame integer `[x, y, z]` voxel position.",
        },
        "returns": "Dict with portal activation status and updated TimelineState.",
        "tags": ["end_portal", "ender_eye", "comparator", "timeline"],
        "example": "rs.timeline.insert_ender_eye(tid, [2, 1, 0])",
    },
    {
        "name": "timeline.break_tripwire",
        "namespace": "timeline",
        "summary": "Break a Tripwire block at `pos` (`with_shears=True` disarms silently; `False` pulses attached Tripwire Hooks for 10 GT).",
        "signature": "rs.timeline.break_tripwire(timeline_id: int, pos: list[int], with_shears=False) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Tripwire integer `[x, y, z]` voxel position.",
            "with_shears": "Disarm with shears without triggering hooks (default False).",
        },
        "returns": "Dict with disarm/trigger status and updated TimelineState.",
        "tags": ["tripwire", "shears", "hook", "trap", "timeline"],
        "example": "rs.timeline.break_tripwire(tid, [2, 1, 1], with_shears=True)",
    },
    {
        "name": "timeline.villager_trade",
        "namespace": "timeline",
        "summary": "Quote or execute a Villager trade on an open timeline (computes demand pricing, curing discounts, trade uses, and lock/restock state).",
        "signature": "rs.timeline.villager_trade(timeline_id: int, entity_id: int, base_price=32, price_multiplier=0.2, execute=True) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Target Villager entity id.",
            "base_price": "Base emerald price (default 32).",
            "price_multiplier": "Mojang trade demand multiplier (default 0.2).",
            "execute": "Execute trade and increment uses (default True; False to quote only).",
        },
        "returns": "Dict with effective price, trade_uses, locked status, and updated TimelineState.",
        "tags": ["villager", "trade", "trading_hall", "restock", "discount", "timeline"],
        "example": "rs.timeline.villager_trade(tid, vid, base_price=32, price_multiplier=0.2, execute=True)",
    },
    {
        "name": "timeline.set_spawner_mob",
        "namespace": "timeline",
        "summary": "Configure a Monster Spawner at `pos` with target `mob` and optional spawn `delay` ticks on an open timeline.",
        "signature": "rs.timeline.set_spawner_mob(timeline_id: int, pos, mob: str, delay=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Spawner voxel `[x, y, z]`.",
            "mob": "Target mob ID (e.g. `'zombie'`, `'skeleton'`, `'blaze'`).",
            "delay": "Optional initial spawn delay in game ticks.",
        },
        "returns": "Dict with spawner configuration and updated TimelineState.",
        "tags": ["spawner", "mob_spawner", "farm", "timeline"],
        "example": "rs.timeline.set_spawner_mob(tid, [2, 1, 2], 'blaze', delay=20)",
    },
    {
        "name": "timeline.scrape_copper",
        "namespace": "timeline",
        "summary": "Axe-scrape wax or one oxidation stage off a Copper block / Copper Bulb / Copper Chest at `pos` on an open timeline.",
        "signature": "rs.timeline.scrape_copper(timeline_id: int, pos) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Copper block voxel `[x, y, z]`.",
        },
        "returns": "Dict with scraped block state and updated TimelineState.",
        "tags": ["copper", "scrape", "wax", "oxidation", "copper_bulb", "timeline"],
        "example": "rs.timeline.scrape_copper(tid, [3, 1, 2])",
    },
    {
        "name": "timeline.brush_armadillo",
        "namespace": "timeline",
        "summary": "Brush an Armadillo entity on an open timeline to drop an Armadillo Scute and consume brush durability.",
        "signature": "rs.timeline.brush_armadillo(timeline_id: int, entity_id: int, brush_durability=64) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Target Armadillo entity id.",
            "brush_durability": "Remaining brush durability (default 64).",
        },
        "returns": "Dict with dropped scute, remaining brush durability, and updated TimelineState.",
        "tags": ["armadillo", "brush", "scute", "farm", "timeline"],
        "example": "rs.timeline.brush_armadillo(tid, aid, brush_durability=64)",
    },
    {
        "name": "timeline.reflect_fireball",
        "namespace": "timeline",
        "summary": "Deflect/reflect a Ghast Large Fireball projectile along optional 3D direction vector `dir` on an open timeline.",
        "signature": "rs.timeline.reflect_fireball(timeline_id: int, entity_id: int, dir=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Target Large Fireball entity id.",
            "dir": "Optional `[dx, dy, dz]` reflection direction vector.",
        },
        "returns": "Dict with reflected fireball velocity/state and updated TimelineState.",
        "tags": ["ghast", "fireball", "reflect", "projectile", "timeline"],
        "example": "rs.timeline.reflect_fireball(tid, fbid, dir=[1.0, 0.0, 0.0])",
    },
    {
        "name": "timeline.interact_piglin_trigger",
        "namespace": "timeline",
        "summary": "Trigger Piglin aggro (e.g. `open_container`, `break_gold`) at `pos` on an open timeline.",
        "signature": "rs.timeline.interact_piglin_trigger(timeline_id: int, pos, action='open_container') -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Interaction voxel `[x, y, z]`.",
            "action": "Trigger action (`'open_container'`, `'break_gold'`, etc.).",
        },
        "returns": "Dict with angered Piglin/Brute entities and updated TimelineState.",
        "tags": ["piglin", "piglin_brute", "aggro", "gold", "nether", "timeline"],
        "example": "rs.timeline.interact_piglin_trigger(tid, [4, 1, 2], action='open_container')",
    },
    {
        "name": "timeline.provoke_zombified_piglins",
        "namespace": "timeline",
        "summary": "Provoke a Zombified Piglin (and nearby pack) on an open timeline (`entity_id` and/or `pos`, `anger_ticks=600`).",
        "signature": "rs.timeline.provoke_zombified_piglins(timeline_id: int, entity_id=None, pos=None, anger_ticks=600) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Optional target Zombified Piglin entity id.",
            "pos": "Optional `[x, y, z]` provocation coordinate.",
            "anger_ticks": "Anger duration in game ticks (default 600).",
        },
        "returns": "Dict with angered Zombified Piglins and updated TimelineState.",
        "tags": ["zombified_piglin", "gold_farm", "aggro", "nether", "timeline"],
        "example": "rs.timeline.provoke_zombified_piglins(tid, entity_id=zpid, anger_ticks=600)",
    },
    {
        "name": "timeline.eat_cake",
        "namespace": "timeline",
        "summary": "Eat one slice of a Cake block at `pos` on an open timeline (`bites=0..6`, comparator SS `14..2`, breaks on bite 7).",
        "signature": "rs.timeline.eat_cake(timeline_id: int, pos) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Cake voxel `[x, y, z]`.",
        },
        "returns": "Dict with remaining slices, comparator SS, and updated TimelineState.",
        "tags": ["cake", "comparator", "signal_strength", "interact", "timeline"],
        "example": "rs.timeline.eat_cake(tid, [2, 1, 1])",
    },
    {
        "name": "timeline.set_shulker_peek",
        "namespace": "timeline",
        "summary": "Set a Shulker entity's shell peek opening (`0..100`) on an open timeline.",
        "signature": "rs.timeline.set_shulker_peek(timeline_id: int, entity_id: int, peek: int) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Target Shulker entity id.",
            "peek": "Shell peek opening `0..100`.",
        },
        "returns": "Dict with updated Shulker state and TimelineState.",
        "tags": ["shulker", "peek", "farm", "entity", "timeline"],
        "example": "rs.timeline.set_shulker_peek(tid, shulker_id, 30)",
    },
    {
        "name": "timeline.enderman_block",
        "namespace": "timeline",
        "summary": "Command an Enderman entity to `'pickup'` or `'place'` a carryable block at optional `pos` on an open timeline.",
        "signature": "rs.timeline.enderman_block(timeline_id: int, entity_id: int, action='pickup', pos=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Target Enderman entity id.",
            "action": "'pickup' or 'place' (default 'pickup').",
            "pos": "Optional target block voxel `[x, y, z]`.",
        },
        "returns": "Dict with carried block state and updated TimelineState.",
        "tags": ["enderman", "pickup", "place", "block", "timeline"],
        "example": "rs.timeline.enderman_block(tid, eid, action='pickup', pos=[2, 0, 1])",
    },
    {
        "name": "timeline.compost_item",
        "namespace": "timeline",
        "summary": "Attempt to compost `item` into a Composter at `pos` on an open timeline (steps level `0..8` -> bone meal).",
        "signature": "rs.timeline.compost_item(timeline_id: int, pos, item: str) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Composter voxel `[x, y, z]`.",
            "item": "Compostable item ID (e.g. `'wheat_seeds'`, `'pumpkin_pie'`, `'cake'`).",
        },
        "returns": "Dict with updated composter level, comparator SS, and TimelineState.",
        "tags": ["composter", "bonemeal", "farm", "comparator", "timeline"],
        "example": "rs.timeline.compost_item(tid, [3, 1, 1], 'pumpkin_pie')",
    },
    {
        "name": "timeline.launch_lingering",
        "namespace": "timeline",
        "summary": "Launch a Lingering Potion, Dragon Fireball, or AreaEffectCloud on an open timeline.",
        "signature": "rs.timeline.launch_lingering(timeline_id: int, action='throw', kind='lingering_potion', pos=(0.5, 1.0, 0.5), vel=None, potion=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "action": "Action mode (default 'throw').",
            "kind": "'lingering_potion', 'dragon_fireball', or 'area_effect_cloud'.",
            "pos": "Spawn 3D position `[x, y, z]`.",
            "vel": "Optional velocity `[vx, vy, vz]`.",
            "potion": "Optional potion effect name.",
        },
        "returns": "Dict with spawned entity info and TimelineState.",
        "tags": ["lingering", "dragon_fireball", "area_effect_cloud", "potion", "timeline"],
        "example": "rs.timeline.launch_lingering(tid, kind='lingering_potion', pos=[2.5, 2.0, 2.5], potion='poison')",
    },
    {
        "name": "timeline.interact_cauldron",
        "namespace": "timeline",
        "summary": "Fill, dip tipped arrows, or drain a Potion/Water/Lava Cauldron at `pos` on an open timeline.",
        "signature": "rs.timeline.interact_cauldron(timeline_id: int, pos, action='fill', potion=None, arrow_count=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Cauldron voxel `[x, y, z]`.",
            "action": "'fill', 'dip_arrows', 'drain', etc.",
            "potion": "Optional potion name for Bedrock potion cauldrons.",
            "arrow_count": "Optional arrow stack count when dipping arrows.",
        },
        "returns": "Dict with cauldron level, comparator SS, and dipped arrows.",
        "tags": ["cauldron", "potion_cauldron", "tipped_arrow", "bedrock", "timeline"],
        "example": "rs.timeline.interact_cauldron(tid, [2, 1, 2], action='fill', potion='healing')",
    },
    {
        "name": "timeline.harvest_beehive",
        "namespace": "timeline",
        "summary": "Harvest honeycomb or honey bottle from a Beehive / Bee Nest at `pos` (`tool`: shears/glass_bottle, `source`: player/dispenser).",
        "signature": "rs.timeline.harvest_beehive(timeline_id: int, pos, tool='shears', source='player') -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Beehive voxel `[x, y, z]`.",
            "tool": "'shears' or 'glass_bottle'.",
            "source": "'player' or 'dispenser'.",
        },
        "returns": "Dict with harvested item, honey_level, and bee anger state.",
        "tags": ["beehive", "bee", "honey", "campfire", "farm", "timeline"],
        "example": "rs.timeline.harvest_beehive(tid, [1, 2, 1], tool='shears', source='dispenser')",
    },
    {
        "name": "timeline.interact_bookshelf",
        "namespace": "timeline",
        "summary": "Insert/remove a book in a Chiseled Bookshelf slot or flip/place/take a Lectern book at `pos`.",
        "signature": "rs.timeline.interact_bookshelf(timeline_id: int, pos, slot=None, book=None, lectern_action=None, page=None, total_pages=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Bookshelf or Lectern voxel `[x, y, z]`.",
            "slot": "Chiseled Bookshelf slot `0..5`.",
            "book": "Optional book item ID.",
            "lectern_action": "Optional Lectern action ('place', 'take', 'turn_page').",
            "page": "Optional page index.",
            "total_pages": "Optional total page count.",
        },
        "returns": "Dict with updated slot/page state and comparator SS.",
        "tags": ["chiseled_bookshelf", "lectern", "comparator", "book", "timeline"],
        "example": "rs.timeline.interact_bookshelf(tid, [1, 1, 1], slot=2, book='written_book')",
    },
    {
        "name": "timeline.trigger_mob_combat",
        "namespace": "timeline",
        "summary": "Trigger Wave 19 mob combat mechanics (Evoker spells, Ravager shield-stun/roar, Goat ram, Creeper swell, Totem revive).",
        "signature": "rs.timeline.trigger_mob_combat(timeline_id: int, entity_id: int, action='attack', target_pos=None, spell=None, deterministic_stun=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Target mob entity ID.",
            "action": "Combat action ('attack', 'cast_spell', 'ram', 'shield_block', etc.).",
            "target_pos": "Optional 3D target coordinate `[x, y, z]`.",
            "spell": "Optional Evoker spell ('fangs', 'vex', 'wololo').",
            "deterministic_stun": "Optional deterministic Ravager shield stun override.",
        },
        "returns": "Dict with combat outcome, spawned entities, and mob state.",
        "tags": ["evoker", "ravager", "goat", "pufferfish", "combat", "timeline"],
        "example": "rs.timeline.trigger_mob_combat(tid, eid, action='cast_spell', spell='fangs', target_pos=[5.0, 1.0, 0.5])",
    },
    {
        "name": "timeline.feed_mob",
        "namespace": "timeline",
        "summary": "Feed `item` to a mob on an open timeline (dancing Allay + `amethyst_shard` duplication, Parrot + seeds tame or `cookie` fatal poison, every animal's breeding food, taming foods such as `bone` for wolves, tadpole + `slime_ball` growth).",
        "signature": "rs.timeline.feed_mob(timeline_id: int, entity_id: int, item: str) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Target mob entity ID.",
            "item": "Item ID (e.g. `'amethyst_shard'`, `'wheat_seeds'`, `'cookie'`).",
        },
        "returns": "Dict with ok, action (`in_love` when an animal is ready to breed, `tamed`, `fed` or `noop`), duplicated_entity_id?, parrot_tamed?, fatal_poison_ticks?, alive, state.",
        "tags": ["allay", "parrot", "horse", "llama", "cow", "wolf", "breed", "feed", "duplication", "tame", "cookie", "timeline"],
        "example": "rs.timeline.feed_mob(tid, allay_id, 'amethyst_shard')",
    },
    {
        "name": "timeline.bucket_mob",
        "namespace": "timeline",
        "summary": "Scoop an aquatic mob (Axolotl, Pufferfish, Tadpole, etc.) into a bucket or release it at `pos` preserving variant metadata.",
        "signature": "rs.timeline.bucket_mob(timeline_id: int, action='scoop', entity_id=None, pos=None, mob_type=None, variant=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "action": "'scoop' or 'release' (default 'scoop').",
            "entity_id": "Entity ID to scoop when action='scoop'.",
            "pos": "3D release position `[x, y, z]` when action='release'.",
            "mob_type": "Mob kind to release (e.g. `'axolotl'`, `'pufferfish'`, `'tadpole'`).",
            "variant": "Optional variant index (0..4 for Axolotl) or name (`'lucy'`, `'blue'`, etc.).",
        },
        "returns": "Dict with ok, item?, entity_id?, variant?, state.",
        "tags": ["axolotl", "bucket", "scoop", "release", "aquatic", "timeline"],
        "example": "rs.timeline.bucket_mob(tid, action='release', pos=[2.5, 1.0, 2.5], mob_type='axolotl', variant=4)",
    },
    {
        "name": "timeline.launch_trident",
        "namespace": "timeline",
        "summary": "Launch a thrown Trident projectile with optional Impaling I-V, Loyalty I-III, Channeling, and `owner_pos` return target.",
        "signature": "rs.timeline.launch_trident(timeline_id: int, pos, vel, impaling=None, loyalty=None, channeling=None, owner_pos=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "3D launch position `[x, y, z]`.",
            "vel": "3D initial velocity `[vx, vy, vz]`.",
            "impaling": "Optional Impaling enchantment level `1..5`.",
            "loyalty": "Optional Loyalty enchantment level `1..3`.",
            "channeling": "Optional Channeling flag during thunderstorms.",
            "owner_pos": "Optional `[x, y, z]` owner return coordinate for Loyalty tridents.",
        },
        "returns": "Dict with ok, entity_id, impaling, loyalty, state.",
        "tags": ["trident", "impaling", "loyalty", "channeling", "projectile", "combat", "timeline"],
        "example": "rs.timeline.launch_trident(tid, [0.5, 1.5, 0.5], [1.2, 0.1, 0.0], impaling=5, loyalty=3, owner_pos=[0.5, 1.5, 0.5])",
    },
    {
        "name": "timeline.shoot_crossbow",
        "namespace": "timeline",
        "summary": "Shoot a Crossbow bolt/arrow with optional Piercing I-IV, Spectral glowing outline, tipped `arrow_effect`, or `on_fire`.",
        "signature": "rs.timeline.shoot_crossbow(timeline_id: int, pos, vel, piercing=None, spectral=None, arrow_effect=None, on_fire=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "3D launch position `[x, y, z]`.",
            "vel": "3D initial velocity `[vx, vy, vz]`.",
            "piercing": "Optional Piercing enchantment level `1..4` (pierces shields and up to N+1 targets).",
            "spectral": "Optional True for Spectral Arrow (applies Glowing for 200 GT).",
            "arrow_effect": "Optional tipped arrow potion effect name.",
            "on_fire": "Optional True for flaming arrow.",
        },
        "returns": "Dict with ok, entity_id, piercing, spectral, state.",
        "tags": ["crossbow", "piercing", "spectral", "arrow", "shield", "projectile", "timeline"],
        "example": "rs.timeline.shoot_crossbow(tid, [0.5, 1.5, 0.5], [2.0, 0.0, 0.0], piercing=4, spectral=True)",
    },
    {
        "name": "timeline.set_environment",
        "namespace": "timeline",
        "summary": "Mutate live WorldEnvironment (`biome`, `moon_phase` 0..7, `weather`, `time_of_day`, `difficulty`, `witch_hut`, `pillager_outpost`, `player_pos`, `player_mending_damage`, `raid_active`, `trader_spawning`) on an open timeline.",
        "signature": "rs.timeline.set_environment(timeline_id: int, biome=None, moon_phase=None, weather=None, time_of_day=None, difficulty=None, witch_hut=None, pillager_outpost=None, player_pos=None, player_mending_damage=None, raid_active=None, trader_spawning=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "biome": "Optional biome (`plains`, `swamp`, `desert`, `snowy_plains`, `mushroom_fields`, `deep_dark`, `jungle`, `badlands`, `savanna`).",
            "moon_phase": "Optional moon phase `0..7` (0=full moon, 4=new moon).",
            "weather": "Optional weather (`clear`, `rain`, `thunder`).",
            "time_of_day": "Optional world tick `0..23999`.",
            "difficulty": "Optional difficulty (`peaceful`, `easy`, `normal`, `hard`).",
            "witch_hut": "Optional Swamp Witch Hut structure flag.",
            "pillager_outpost": "Optional Pillager Outpost structure flag.",
            "player_pos": "Optional `[x, y, z]` player position.",
            "player_mending_damage": "Optional player Mending gear damage counter.",
            "raid_active": "Optional raid flag (vindicators break doors only during a raid on Normal or Hard).",
            "trader_spawning": "Optional gamerule: with a `player_pos`, a trader with two llamas may arrive once a day.",
        },
        "returns": "Dict with ok, biome, moon_phase, weather, time_of_day, raid_active, trader_spawning, state.",
        "tags": ["environment", "biome", "moon_phase", "witch_hut", "pillager_outpost", "weather", "timeline"],
        "example": "rs.timeline.set_environment(tid, biome='swamp', moon_phase=0, witch_hut=True)",
    },
    {
        "name": "timeline.mount_action",
        "namespace": "timeline",
        "summary": "Tame, saddle, equip, ride, jump, dash or sit a horse, donkey, mule, camel or llama on an open timeline.",
        "signature": "rs.timeline.mount_action(timeline_id: int, entity_id: int, action: str, power=None, armor=None, yaw_deg=None, passenger_id=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Entity ID of the horse, donkey, mule, camel or llama.",
            "action": "'tame', 'try_tame' (one ride, odds grow with `temper` from feeding), 'saddle', 'equip_chest', 'equip_armor', 'equip_carpet', 'jump', 'dash', 'toggle_sit', 'mount' or 'dismount'.",
            "power": "Jump / dash charge `0..1` (default 1).",
            "armor": "Horse armor for 'equip_armor' (e.g. `'diamond_horse_armor'`) or a llama's carpet for 'equip_carpet' (`'red_carpet'`).",
            "yaw_deg": "Dash / jump heading in Minecraft yaw (default 0 = south/+Z, -90 = east/+X).",
            "passenger_id": "Entity ID of the rider for 'mount' / 'dismount'.",
        },
        "returns": "Dict with ok, mob_type, jumped_vy, dash_cooldown, tamed, saddled, has_chest, chest_slots, camel_sitting, horse_armor, temper, llama_strength?, llama_carpet?, passenger, passenger2, state.",
        "tags": ["horse", "donkey", "camel", "llama", "mount", "ride", "tame", "saddle", "jump", "dash", "timeline"],
        "example": "rs.timeline.mount_action(tid, camel_id, 'dash', power=1.0, yaw_deg=-90)",
    },
    {
        "name": "timeline.leash_mob",
        "namespace": "timeline",
        "summary": "Put a mob on a lead held by another entity or tied to a fence, or let it go. It pulls from 6 blocks and snaps beyond 10; llamas near a led llama form a caravan.",
        "signature": "rs.timeline.leash_mob(timeline_id: int, entity_id: int, holder_id=None, fence_pos=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Mob to lead.",
            "holder_id": "Entity that holds the lead.",
            "fence_pos": "Fence `[x, y, z]` to tie it to. Leave both out to take the lead off.",
        },
        "returns": "Dict with ok, reason?, entity_id, leash_holder, leash_knot, state.",
        "tags": ["lead", "leash", "llama", "caravan", "fence", "timeline"],
        "example": "rs.timeline.leash_mob(tid, llama_id, holder_id=trader_id)",
    },
    {
        "name": "timeline.pet_action",
        "namespace": "timeline",
        "summary": "Tell a tamed wolf, cat or parrot to sit or stand, or let its owner leave or return. Without their owner pets sit down and do not breed; with one, standing pets follow `player_pos`.",
        "signature": "rs.timeline.pet_action(timeline_id: int, entity_id: int, action: str) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Tamed wolf, cat or parrot.",
            "action": "'sit', 'stand', 'owner_leaves' or 'owner_returns' (the last two count for all pets of that owner).",
        },
        "returns": "Dict with ok, reason?, entity_id, pet_sitting, owner_offline, state.",
        "tags": ["pet", "wolf", "cat", "parrot", "sit", "owner", "breeding", "timeline"],
        "example": "rs.timeline.pet_action(tid, wolf_id, 'owner_leaves')",
    },
    {
        "name": "timeline.spawn_trader",
        "namespace": "timeline",
        "summary": "Let a Wandering Trader with two llamas on leads arrive as in the game: on open ground within 48 blocks of a bell, or of `pos` / `player_pos`.",
        "signature": "rs.timeline.spawn_trader(timeline_id: int, pos=None) -> dict",
        "params": {"timeline_id": "Open timeline id.", "pos": "Optional `[x, y, z]` to arrive near (default: the environment's player_pos)."},
        "returns": "Dict with ok, reason?, trader_id, llama_ids, state.",
        "tags": ["wandering_trader", "trader_llama", "spawn", "bell", "timeline"],
        "example": "rs.timeline.spawn_trader(tid, pos=[8, 1, 8])",
    },
    {
        "name": "world.enchanting_offers",
        "namespace": "world",
        "summary": "The three offers an enchanting table makes for an item: level, lapis, levels spent, the clue on screen and every enchantment you would get, from the player's XpSeed.",
        "signature": "rs.world.enchanting_offers(item: str, xp_seed=0, bookshelves=None, version=None, circuit=None, pos=None) -> dict",
        "params": {
            "item": "Item id such as `'diamond_pickaxe'` or `'book'`.",
            "xp_seed": "The player's XpSeed (32-bit).",
            "bookshelves": "Shelves that count, 0..15 (default 15).",
            "version": "Minecraft version; decides which enchantments exist and the costs.",
            "circuit": "Circuit whose shelves are counted around the table at `pos`, instead of `bookshelves`.",
            "pos": "Enchanting table `[x, y, z]` in `circuit`.",
        },
        "returns": "Dict with ok, offers ([{slot, level, lapis, levels_spent, clue, enchants}]), bookshelves, version, matches_game.",
        "tags": ["enchanting", "enchantment", "bookshelf", "xp", "seed", "lapis"],
        "example": "rs.world.enchanting_offers('diamond_pickaxe', xp_seed=1234, bookshelves=15)['offers'][2]",
    },
    {
        "name": "timeline.trader_offers",
        "namespace": "timeline",
        "summary": "List a Wandering Trader's offers on an open timeline (rolled once from the version's trade table, never restocked).",
        "signature": "rs.timeline.trader_offers(timeline_id: int, entity_id: int) -> dict",
        "params": {"timeline_id": "Open timeline id.", "entity_id": "Wandering Trader entity id."},
        "returns": "Dict with ok, offers ([{buy, sell, uses, max_uses, price_multiplier, sold_out}]), state.",
        "tags": ["wandering_trader", "trade", "offers", "emerald", "timeline"],
        "example": "rs.timeline.trader_offers(tid, trader_id)['offers']",
    },
    {
        "name": "timeline.trader_trade",
        "namespace": "timeline",
        "summary": "Use one Wandering Trader offer up to `times` times on an open timeline; every trade drops 3 to 6 XP.",
        "signature": "rs.timeline.trader_trade(timeline_id: int, entity_id: int, offer: int, times=1) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Wandering Trader entity id.",
            "offer": "Offer number, from 0.",
            "times": "How often to trade (default 1); stops when the offer is sold out.",
        },
        "returns": "Dict with ok, times, paid, received, xp_dropped, offer, state; ok=False and a reason when sold out.",
        "tags": ["wandering_trader", "trade", "buy", "xp", "emerald", "timeline"],
        "example": "rs.timeline.trader_trade(tid, trader_id, 0, times=2)",
    },
    {
        "name": "timeline.cast_fishing_rod",
        "namespace": "timeline",
        "summary": "Cast a fishing bobber with optional Lure / Luck of the Sea; reel it in with `timeline.reel_fishing_bobber`.",
        "signature": "rs.timeline.cast_fishing_rod(timeline_id: int, pos, vel=None, lure=None, luck_of_the_sea=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "3D start position `[x, y, z]` of the bobber.",
            "vel": "Optional 3D velocity `[vx, vy, vz]`.",
            "lure": "Optional Lure level `0..3` (shorter wait).",
            "luck_of_the_sea": "Optional Luck of the Sea level `0..3` (more treasure, open water only).",
        },
        "returns": "Dict with ok, entity_id, lure, luck_of_the_sea, state.",
        "tags": ["fishing", "bobber", "lure", "luck_of_the_sea", "open_water", "loot", "timeline"],
        "example": "rs.timeline.cast_fishing_rod(tid, [3.5, 3.0, 3.5], lure=3, luck_of_the_sea=3)",
    },
    {
        "name": "timeline.use_anvil",
        "namespace": "timeline",
        "summary": "Combine, repair, enchant or rename items in an anvil with vanilla level costs, prior-work penalty and a 12% chance to damage the anvil.",
        "signature": "rs.timeline.use_anvil(timeline_id: int, pos, left, right=None, rename=None, creative=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Integer [x, y, z] coordinates of the anvil.",
            "left": "Item id or `{item, count?, durability? (remaining), max_durability?, enchants?: [{id, level}], repair_cost?, name?}`.",
            "right": "Optional second item (same shape): same item, repair material or enchanted book.",
            "rename": "Optional new name.",
            "creative": "Optional True to ignore the 40-level limit and anvil wear.",
        },
        "returns": "Dict with ok, too_expensive, xp_level_cost, result_item, result_name, result_durability, result_enchants, new_repair_cost, materials_used, anvil_chipped, anvil_block_after, state.",
        "tags": ["anvil", "repair", "enchant", "rename", "xp", "workshop", "timeline"],
        "example": "rs.timeline.use_anvil(tid, [1, 1, 1], 'diamond_sword', {'item': 'enchanted_book', 'enchants': [{'id': 'sharpness', 'level': 5}]})",
    },
    {
        "name": "timeline.use_grindstone",
        "namespace": "timeline",
        "summary": "Strip enchantments (keeping curses) or combine two items in a grindstone, returning XP.",
        "signature": "rs.timeline.use_grindstone(timeline_id: int, pos, left, right=None) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "pos": "Integer [x, y, z] coordinates of the grindstone.",
            "left": "Item id or `{item, count?, durability? (remaining), max_durability?, enchants?: [{id, level}], repair_cost?, name?}`.",
            "right": "Optional second item of the same kind (durabilities add up, plus 5%).",
        },
        "returns": "Dict with ok, result_item, result_durability, preserved_curses, stripped_enchants, new_repair_cost, xp_dropped, state.",
        "tags": ["grindstone", "disenchant", "repair", "curse", "xp", "workshop", "timeline"],
        "example": "rs.timeline.use_grindstone(tid, [2, 1, 1], {'item': 'iron_sword', 'enchants': [{'id': 'sharpness', 'level': 3}]})",
    },
    {
        "name": "timeline.name_mob",
        "namespace": "timeline",
        "summary": "Use a name tag on a mob so it never despawns, including the `Johnny`, `jeb_`, `Toast` and `Dinnerbone` / `Grumm` names.",
        "signature": "rs.timeline.name_mob(timeline_id: int, entity_id: int, name: str) -> dict",
        "params": {
            "timeline_id": "Open timeline id.",
            "entity_id": "Target mob entity ID.",
            "name": "Name tag text (case-sensitive).",
        },
        "returns": "Dict with ok, entity_id, custom_name, easter_egg ('johnny'|'jeb_'|'toast'|'dinnerbone'|None), persistent, state.",
        "tags": ["name_tag", "johnny", "jeb_", "toast", "dinnerbone", "persistent", "timeline"],
        "example": "rs.timeline.name_mob(tid, vindicator_id, 'Johnny')",
    },
    {
        "name": "timeline.parse_vcd",
        "namespace": "timeline",
        "summary": "Parse an IEEE 1364 `.vcd` file or text string into structured `{timescale, ticks, channels, analog_channels, transitions}`.",
        "signature": "rs.timeline.parse_vcd(text_or_path: str) -> dict",
        "params": {"text_or_path": "Path to a `.vcd` file or raw VCD text."},
        "returns": "Dict with timescale, ticks, gt_range, channels, analog_channels, transitions, widths.",
        "tags": ["vcd", "parse", "waveform", "gtkwave", "ieee1364"],
        "example": "wf = rs.timeline.parse_vcd('golden/xor.vcd')",
    },
    {
        "name": "timeline.diff_waveforms",
        "namespace": "timeline",
        "summary": "Compare two waveforms (or `.vcd` files/strings) cycle-by-cycle with optional timing tolerance `tolerance_gt`.",
        "signature": "rs.timeline.diff_waveforms(expected, actual, tolerance_gt=0, strict_channels=False) -> dict",
        "params": {
            "expected": "Reference waveform dict, VCD string, or `.vcd` path.",
            "actual": "Actual waveform dict, VCD string, or `.vcd` path.",
            "tolerance_gt": "Allowed timing slack in GT (default 0).",
            "strict_channels": "When True, fail on extra channels in `actual`.",
        },
        "returns": "Dict with match, mismatch_count, first_mismatch, mismatches, summary.",
        "tags": ["vcd", "diff", "waveform", "compare", "regression"],
        "example": "rs.timeline.diff_waveforms('golden/xor.vcd', wf_actual)",
    },
    {
        "name": "timeline.export_vcd",
        "namespace": "timeline",
        "summary": "Export a digital/analog redstone waveform (or record one from a circuit) to IEEE 1364 `.vcd` (Value Change Dump) readable by GTKWave and Surfer.",
        "signature": "rs.timeline.export_vcd(waveform_or_circuit, output_path=None, timescale='50ms', ticks=20, actions=None, ports=None, version=None, world_seed=None) -> dict",
        "params": {
            "waveform_or_circuit": "Waveform dict from `rs.timeline.waveform(...)` OR a circuit/template/store key to record first.",
            "output_path": "Optional destination `.vcd` file path.",
            "timescale": "IEEE 1364 timescale string (default `'50ms'` = 1 Minecraft game tick).",
            "ticks": "Game ticks to record when given a circuit (default 20).",
            "actions": "Optional timed actions when given a circuit.",
            "ports": "Optional port filter when given a circuit.",
            "version": "Optional Minecraft version profile.",
            "world_seed": "Optional world seed.",
        },
        "returns": "Dict with vcd, saved_to, bytes, timescale, channels.",
        "tags": ["vcd", "waveform", "gtkwave", "surfer", "ieee1364", "export", "timing"],
        "example": "rs.timeline.export_vcd(wf, output_path='out/xor.vcd')",
    },
    # jit
    {
        "name": "jit.benchmark",
        "namespace": "jit",
        "summary": "Compile static circuit to flat signal-graph JIT, prove bit-exactness, and measure native TPS.",
        "signature": "rs.jit.benchmark(circuit, ticks=50000, version=None) -> dict",
        "params": {"circuit": "Circuit.", "ticks": "Ticks to benchmark (default 50000).", "version": "Optional version."},
        "returns": "Dict with compiled, bit_exact, voxel_tps, jit_tps, speedup_x, node_count, edge_count.",
        "tags": ["speed", "compiler", "tps"],
        "example": "rs.jit.benchmark(rs.templates.get('cpu_pipeline_32'), ticks=50000)",
    },
    {
        "name": "jit.bench_active",
        "namespace": "jit",
        "summary": "Benchmark active-toggling compiled JIT throughput (input toggled every 2 GT, zero quiescent skipping).",
        "signature": "rs.jit.bench_active(circuit, ticks=1000000, version=None) -> dict",
        "params": {"circuit": "Circuit.", "ticks": "Active ticks (default 1,000,000).", "version": "Optional version."},
        "returns": "Dict with compiled, bit_exact, jit_tps, elapsed_ms, checksum, node_count, collapsed_dust.",
        "tags": ["speed", "benchmark", "active", "tps"],
        "example": "rs.jit.bench_active(rs.templates.get('cpu_pipeline_32'), ticks=500000)",
    },
    {
        "name": "jit.compile",
        "namespace": "jit",
        "summary": "Compile a static circuit into a persistent JIT session handle for turbo stepping.",
        "signature": "rs.jit.compile(circuit, version=None) -> dict",
        "params": {"circuit": "Circuit.", "version": "Optional version."},
        "returns": "Dict with jit_id, compiled, node_count, edge_count, collapsed_dust.",
        "tags": ["compiler", "session"],
        "example": "j = rs.jit.compile(c); rs.jit.step(j['jit_id'], 1000, inputs={'A': 1}); rs.jit.close(j['jit_id'])",
    },
    {
        "name": "jit.step",
        "namespace": "jit",
        "summary": "Advance a compiled JIT session by N ticks with optional inputs.",
        "signature": "rs.jit.step(jit_id: int, ticks=1, inputs=None) -> dict",
        "params": {"jit_id": "JIT id.", "ticks": "Ticks to step.", "inputs": "Optional input map."},
        "returns": "Dict with gt, outputs.",
        "tags": ["compiler", "step", "turbo"],
        "example": "rs.jit.step(jid, 50000, inputs={'A': 1})",
    },
    {
        "name": "jit.set_input",
        "namespace": "jit",
        "summary": "Set a single input port on an open JIT session.",
        "signature": "rs.jit.set_input(jit_id: int, port: str, value: int) -> dict",
        "params": {"jit_id": "JIT id.", "port": "Input port name.", "value": "Signal strength 0..15."},
        "returns": "Updated JIT state.",
        "tags": ["compiler", "input"],
        "example": "rs.jit.set_input(jid, 'A', 1)",
    },
    {
        "name": "jit.close",
        "namespace": "jit",
        "summary": "Close a compiled JIT session and free memory.",
        "signature": "rs.jit.close(jit_id: int) -> dict",
        "params": {"jit_id": "JIT id."},
        "returns": "Dict with closed: bool.",
        "tags": ["compiler", "cleanup"],
        "example": "rs.jit.close(jid)",
    },
    # bench
    {
        "name": "bench.run",
        "namespace": "bench",
        "summary": "Run the unified RSEngineMC benchmark suite (JIT, Verify, Hill-Climb, Trials, Physics, World Logic) and return structured metrics.",
        "signature": "rs.bench.run(suite='native', quick=True, filter=None) -> dict",
        "params": {
            "suite": "'all' | 'native' | 'jit' | 'verify' | 'optimize' | 'trials' | 'physics' | 'world'.",
            "quick": "Use fast iteration counts (default True).",
            "filter": "Optional substring filter across benchmark names.",
        },
        "returns": "Structured report dict with engine, version, platform, total_elapsed_ms, and metrics list (name, category, value, unit, elapsed_ms, detail).",
        "tags": ["benchmark", "performance", "tps", "speedup", "profiling"],
        "example": "rep = rs.bench.run(suite='native', quick=True)\n[(m['name'], m['value'], m['unit']) for m in rep['metrics']]",
    },
    {
        "name": "bench.batch",
        "namespace": "bench",
        "summary": "Compare JIT/voxel throughput, bounding volume, and survival BOM across multiple circuits or templates in a single MCP call.",
        "signature": "rs.bench.batch(circuits, ticks=50000, version=None) -> dict",
        "params": {
            "circuits": "Sequence (or dict) of circuit dicts, CircuitBuilders, rs.store keys, or built-in template names.",
            "ticks": "Ticks to benchmark per circuit (default 50000).",
            "version": "Optional Minecraft version string.",
        },
        "returns": "Dict with count, ticks, version, entries ([{name, block_count, volume, bom_stacks, shulker_boxes, compiled, jit_tps, voxel_tps, speedup_x}]), fastest_jit, smallest_volume, markdown.",
        "tags": ["benchmark", "batch", "compare", "throughput", "volume", "bom", "tps"],
        "example": "rs.bench.batch(['not_gate', 'xor_gate', 'half_adder'], ticks=20000)",
    },
    # io
    {
        "name": "io.inspect",
        "namespace": "io",
        "summary": "Fast schematic header, bounds, palette, TileEntity, Entity & command summary for .litematic/.schem/.schematic/.mcstructure/.nbt/.mcfunction/.json without dumping raw blocks (alias: rs.schematics.inspect).",
        "signature": "rs.io.inspect(path: str) -> dict",
        "params": {"path": "Path to .litematic, .schem, .schematic, .mcstructure, .nbt, .mcfunction, or .json file."},
        "returns": "Dict with path, file_bytes, format, name, data_version, size, bounds, volume, block_count, palette_size, palette, tile_entity_count, tile_entities, entity_count, entities, optional commands.",
        "tags": ["inspect", "header", "schematic", "litematic", "schem", "mcstructure", "mcfunction", "nbt", "palette"],
        "example": "rs.io.inspect('builds/sorter.litematic')",
    },
    {
        "name": "io.load",
        "namespace": "io",
        "summary": "Load any real Minecraft schematic (.litematic, .schem, legacy .schematic, Bedrock .mcstructure, .nbt, .mcfunction, or .json) with full blockstates, waterlogging, SNBT/inventories & entities.",
        "signature": "rs.io.load(path: str) -> dict",
        "params": {"path": "Path to .litematic, .schem, .schematic, .mcstructure, .nbt, .mcfunction, or .json file."},
        "returns": "Circuit dict ready for simulation, analysis, or storing in rs.store.",
        "tags": ["litematic", "schem", "schematic", "mcstructure", "mcfunction", "bedrock", "import", "file"],
        "example": "rs.store['imported'] = rs.io.load('builds/sorter.mcfunction')",
    },
    {
        "name": "io.export",
        "namespace": "io",
        "summary": "Export a circuit to .litematic, .schem (v2 or schem_v3), Bedrock .mcstructure, vanilla structure .nbt, .mcfunction, .zip datapack ('datapack'/'zip'), IEEE 1364 .vcd ('vcd'), interactive .html, offline engineering report ('report'/'html_report'), vector .svg, or .json.",
        "signature": "rs.io.export(circuit, fmt: str, output_path: str, *, version=None, include_nbt=True, compress_fill=False, data_merge=False, absolute=False, positioned_origin=None, clear_area=True, namespace='rsforge', mc_version='1.21.4', load_tag=False, waveform=None, ticks=20, actions=None, timescale='50ms') -> dict",
        "params": {
            "circuit": "Circuit dict/builder/store key.",
            "fmt": "'litematic'|'schem'|'schem_v3'|'schem_v2'|'mcstructure'|'nbt'|'mcfunction'|'datapack'|'zip'|'vcd'|'html'|'report'|'html_report'|'svg'|'json'.",
            "output_path": "Destination path.",
            "version": "Optional Sponge schematic version (2 or 3) when fmt='schem', or Minecraft version for fmt='vcd'.",
            "include_nbt": "Include BlockEntity SNBT and entity summon commands in .mcfunction / datapack (default True).",
            "compress_fill": "Merge identical NBT-free structural blocks into chunked 3D fill commands (default False for mcfunction, True for datapack unless explicitly False).",
            "data_merge": "Emit SNBT-free `setblock`/`fill` followed by separate `data merge block` commands in .mcfunction (default False).",
            "absolute": "Emit integer `x y z` coordinates instead of relative `~x ~y ~z` in .mcfunction (default False).",
            "positioned_origin": "Optional `[x, y, z]` prefixing .mcfunction lines with `execute positioned X Y Z run `.",
            "clear_area": "Emit initial air-clearing `/fill` commands (default True; False to skip).",
            "namespace": "Datapack namespace when fmt in ('datapack', 'zip') (default 'rsforge').",
            "mc_version": "Datapack Minecraft version ('1.21', '1.21.2', '1.21.4', '1.21.5') mapping pack_format (default '1.21.4').",
            "load_tag": "Include `data/minecraft/tags/function/load.json` in datapack (default False).",
            "waveform": "Optional pre-recorded waveform dict when fmt='vcd'.",
            "ticks": "Ticks to record when fmt='vcd' and waveform is omitted (default 20).",
            "actions": "Optional timed actions when fmt='vcd' and waveform is omitted.",
            "timescale": "IEEE 1364 VCD timescale when fmt='vcd' (default '50ms').",
        },
        "returns": "Dict with exported: str, format: str, bytes: int.",
        "tags": ["save", "litematic", "mcstructure", "bedrock", "nbt", "structure", "mcfunction", "datapack", "zip", "vcd", "data_merge", "schem", "schem_v3", "html", "report", "svg"],
        "example": "rs.io.export('proofed', 'datapack', 'out/proofed.zip', mc_version='1.21.4', load_tag=True)",
    },
    {
        "name": "io.extract_region_mca",
        "namespace": "io",
        "summary": "Pure-stdlib Java 1.18–1.21.4 Anvil `.mca` region extractor reading `region/r.<rx>.<rz>.mca` and optional `entities/r.<rx>.<rz>.mca` inside `[x0,y0,z0]..[x1,y1,z1]` into an RSEngineMC circuit dict.",
        "signature": "rs.io.extract_region_mca(world_or_region_dir: str, bounds, include_entities=True, normalize_origin=True, save_as=None) -> dict",
        "params": {
            "world_or_region_dir": "Path to Minecraft world folder, `region/` folder, or single `.mca` file.",
            "bounds": "Inclusive 3D bounds `((x0,y0,z0), (x1,y1,z1))`, `[x0,y0,z0,x1,y1,z1]`, or `{'min':..., 'max':...}`.",
            "include_entities": "Include entities from chunk NBT and `entities/r.<rx>.<rz>.mca` (default True).",
            "normalize_origin": "Normalize min corner to `(0,0,0)` with `we_offset` set to `[min_x, min_y, min_z]` (default True).",
            "save_as": "Optional rs.store key to persist the extracted circuit.",
        },
        "returns": "Circuit dict with blocks, inputs, outputs, inventories, entities, region_bounds, chunks_read.",
        "tags": ["mca", "anvil", "region", "world", "extract", "import", "save"],
        "example": "rs.io.extract_region_mca('saves/RedstoneLab', ((0, -60, 0), (15, -50, 15)), save_as='lab_slice')",
    },
    {
        "name": "io.inspect_region_mca",
        "namespace": "io",
        "summary": "Fast pure-stdlib Anvil `.mca` region inspector reporting populated chunks, DataVersion, Y-section ranges, and block-entity/entity counts.",
        "signature": "rs.io.inspect_region_mca(path: str) -> dict",
        "params": {"path": "Path to `.mca` file, `region/` directory, or Minecraft world directory."},
        "returns": "Dict with populated_chunks, chunks, data_version, y_section_range, block_entity_count, entity_count, elapsed_ms.",
        "tags": ["mca", "anvil", "region", "inspect"],
        "example": "rs.io.inspect_region_mca('saves/Lab/region/r.0.0.mca')",
    },
    {
        "name": "io.write_region_mca",
        "namespace": "io",
        "summary": "Write an RSEngineMC circuit to a valid Java 1.21.4 Anvil `.mca` file (bit-packed block_states, block_entities, entities, 4 KiB sector headers).",
        "signature": "rs.io.write_region_mca(circuit, path: str, origin=(0, 64, 0), data_version=4189) -> dict",
        "params": {"circuit": "Circuit dict, CircuitBuilder, or rs.store key.", "path": "Output `.mca` path.", "origin": "World origin `(ox, oy, oz)`.", "data_version": "Minecraft DataVersion (default 4189)."},
        "returns": "Dict with path, origin, data_version, file_bytes.",
        "tags": ["mca", "anvil", "region", "export", "write"],
        "example": "rs.io.write_region_mca('alu', 'out/r.0.0.mca', origin=(0, 64, 0))",
    },
    {
        "name": "io.inject_region_mca",
        "namespace": "io",
        "summary": "Inject an RSEngineMC circuit directly into a Minecraft world or `region/` directory (preserving existing unmodified chunks/blocks when preserve_existing=True).",
        "signature": "rs.io.inject_region_mca(circuit, world_or_region_dir: str, origin=(0, 64, 0), preserve_existing=True, data_version=4189) -> dict",
        "params": {"circuit": "Circuit dict, CircuitBuilder, or rs.store key.", "world_or_region_dir": "World folder, `region/` folder, or `.mca` file.", "origin": "World origin `(ox, oy, oz)`.", "preserve_existing": "Preserve existing blocks/chunks (default True)."},
        "returns": "Dict with region_dir, files_written, chunks_written, bounds, block_count, block_entity_count, entity_count.",
        "tags": ["mca", "anvil", "region", "inject", "world"],
        "example": "rs.io.inject_region_mca('alu', 'saves/MyWorld', origin=(16, 64, 16))",
    },
    {
        "name": "viz.waveform_diff_svg",
        "namespace": "viz",
        "summary": "Render a flat-CAD SVG comparing expected (dashed cyan) vs actual (solid green) waveforms with crimson mismatch columns and pass/fail strip.",
        "signature": "rs.viz.waveform_diff_svg(expected, actual, tol_gt=0, width=820, row_height=34, title=None, output_path=None, attach=False) -> dict",
        "params": {"expected": "Golden waveform dict or `.vcd` path/text.", "actual": "Actual waveform dict or `.vcd` path/text.", "tol_gt": "Allowed GT phase tolerance (default 0)."},
        "returns": "Dict with svg_bytes, saved_to, and svg (or image_attached).",
        "tags": ["viz", "svg", "waveform", "diff", "vcd"],
        "example": "rs.viz.waveform_diff_svg('golden.vcd', 'actual.vcd', tol_gt=1, output_path='diff.svg')",
    },
    {
        "name": "io.diff_patch",
        "namespace": "io",
        "summary": "Generate a minimal incremental `.mcfunction` diff patch between two circuits (with optional 3D `compress_fill`, `data_merge`, `include_entities`, and `remove_entities`).",
        "signature": "rs.io.diff_patch(circuit_a, circuit_b, output_path=None, include_nbt=True, origin=(0, 0, 0), data_merge=False, include_entities=False, compress_fill=False, remove_entities=False) -> dict",
        "params": {
            "circuit_a": "Baseline circuit dict, CircuitBuilder, or rs.store key.",
            "circuit_b": "Target circuit dict, CircuitBuilder, or rs.store key.",
            "output_path": "Optional `.mcfunction` file path to save the patch.",
            "include_nbt": "Include BlockEntity SNBT (default True).",
            "origin": "Relative `(ox, oy, oz)` coordinate offset (default `(0, 0, 0)`).",
            "data_merge": "Emit `data merge block` when ONLY BlockEntity NBT changed (default False).",
            "include_entities": "Emit `summon` for newly added entities (default False).",
            "compress_fill": "Apply 3D greedy cuboid `/fill` compression with <= 32,768-block chunking (default False).",
            "remove_entities": "Emit targeted `kill @e[...]` for deleted entities (default False).",
        },
        "returns": "Dict with patch, command_count, bytes, saved_to, compress_fill, remove_entities, data_merge, origin.",
        "tags": ["diff", "patch", "mcfunction", "compress_fill", "fill", "io"],
        "example": "rs.io.diff_patch('base', 'updated', compress_fill=True, output_path='out/fix.mcfunction')",
    },
    {
        "name": "io.apply_patch_file",
        "namespace": "io",
        "summary": "Read a `.mcfunction` patch file from disk and apply it onto a circuit copy (closed loop with `rs.io.diff_patch`).",
        "signature": "rs.io.apply_patch_file(circuit_id, patch_path: str, origin=[0, 0, 0], save_as=None) -> dict",
        "params": {
            "circuit_id": "Baseline circuit dict, CircuitBuilder, or rs.store key.",
            "patch_path": "Path to `.mcfunction` patch file on disk.",
            "origin": "Origin `[ox, oy, oz]` matching patch generation (default `[0, 0, 0]`).",
            "save_as": "Optional rs.store key to persist the patched circuit.",
        },
        "returns": "Dict with circuit, saved_to_store, patch_path, block_count, entity_count, inventory_count, bounds, origin.",
        "tags": ["patch", "apply", "file", "mcfunction", "io", "closed_loop"],
        "example": "rs.io.apply_patch_file('base', 'out/fix.mcfunction', origin=[0, 0, 0], save_as='patched')",
    },
    {
        "name": "io.export_datapack",
        "namespace": "io",
        "summary": "Build a drop-in Minecraft Java 1.21.4 Datapack `.zip` (`pack_format: 61`, `build.mcfunction` with auto-split at 60k cmds, `clear.mcfunction`, `reset_inputs.mcfunction`, and Structure `.nbt`).",
        "signature": "rs.io.export_datapack(circuit, output_path: str, namespace='rsforge', origin=(0, 0, 0), include_nbt=True, compress_fill=True, clear_area=True, max_commands_per_file=60000) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "output_path": "Destination `.zip` path.",
            "namespace": "Datapack namespace (default `'rsforge'`).",
            "origin": "Relative `[ox, oy, oz]` origin offset (default `[0, 0, 0]`).",
            "include_nbt": "Include BlockEntity SNBT & entity summons (default True).",
            "compress_fill": "Greedy 3D `/fill` compression (default True).",
            "clear_area": "Emit initial air-clearing `/fill` (default True).",
            "max_commands_per_file": "Auto-split into `part_00.mcfunction`, ... above this limit (default 60000).",
        },
        "returns": "Dict with exported, format, namespace, pack_format, bytes, files.",
        "tags": ["datapack", "zip", "export", "mcfunction", "nbt", "minecraft"],
        "example": "rs.io.export_datapack('my_build', 'out/my_pack.zip', namespace='rsforge')",
    },
    {
        "name": "io.export_html_report",
        "namespace": "io",
        "summary": "Write a standalone self-contained offline flat-CAD HTML engineering report (6-view blueprint + optional power heatmap tab, 2D wiring schematic, BOM + entity roster, bookmarked waveform, 12-version compatibility & DRC matrix, optional Section 07 A/B diff) to disk.",
        "signature": "rs.io.export_html_report(circuit, output_path: str, *, version='java_1_21_4', spec=None, ticks=20, actions=None, versions='all', include_world_logic=False, title=None, circuit_b=None, power_heatmap=False, bookmarks=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or rs.store key.",
            "output_path": "Destination .html file path.",
            "version": "Target Minecraft version profile (default 'java_1_21_4').",
            "spec": "Optional Boolean/analog formal spec.",
            "ticks": "Game ticks for waveform & cross-version diff (default 20).",
            "actions": "Optional timed timeline actions.",
            "versions": "'all' | 'core' | 'none' | list of version profiles.",
            "include_world_logic": "Include world-logic light/spawning & Beacon/Conduit summary.",
            "title": "Optional custom report title.",
            "circuit_b": "Optional target circuit for Section 07 A/B diff.",
            "power_heatmap": "Include offline Power Heatmap tab in Section 02.",
            "bookmarks": "Optional waveform bookmarks list.",
        },
        "returns": "Dict with exported, format ('html_report'), bytes, circuit, version.",
        "tags": ["export", "html", "report", "datasheet", "cad", "offline", "print", "heatmap", "ab_diff", "bookmarks"],
        "example": "rs.io.export_html_report('xor_a', 'out/xor_report.html', circuit_b='xor_b', power_heatmap=True)",
    },
    {
        "name": "io.render_svg",
        "namespace": "io",
        "summary": "Alias for rs.sim.render_svg: render a compact 2.5D isometric vector SVG snapshot of a circuit.",
        "signature": "rs.io.render_svg(circuit, gt=None, actions=None, rotation=0, layer_max_y=None, show_subticks=False, qc_links=True, output_path=None, version=None, world_seed=None) -> dict",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, or store key.",
            "gt": "Optional target game tick.",
            "actions": "Optional timed timeline actions.",
            "rotation": "Quarter-turn rotation 0..3.",
            "layer_max_y": "Optional Y-slice cutoff.",
            "show_subticks": "Overlay Phase 1-5 sub-tick execution badges.",
            "qc_links": "Overlay dashed cyan Java QC/BUD links.",
            "output_path": "Optional .svg file path.",
        },
        "returns": "Dict with svg, width, height, blocks, gt, saved_to.",
        "tags": ["svg", "render", "isometric", "export"],
        "example": "rs.io.render_svg('my_build', output_path='out/snapshot.svg')",
    },
    {
        "name": "io.decompile",
        "namespace": "io",
        "summary": "Decompile any 3D Minecraft build into pseudocode, Python, JavaScript, Verilog HDL, and Build DSL.",
        "signature": "rs.io.decompile(circuit, version=None, lang='all') -> dict",
        "params": {"circuit": "Circuit.", "version": "Optional version.", "lang": "'all'|'pseudocode'|'python'|'javascript'|'verilog'|'dsl'."},
        "returns": "DecompileReport dict with kind, headline, latency_gt, equations, code.",
        "tags": ["verilog", "python", "pseudocode", "reverse_engineer"],
        "example": "rs.io.decompile(rs.templates.get('half_adder'), lang='verilog')['code']",
    },
    {
        "name": "io.studio_url",
        "namespace": "io",
        "summary": "Generate a shareable RSEngineMC 3D Studio permalink (`#c=<deflate-raw-b64url>` or `?tpl=<name>&v=<ver>`), 100% compatible with studio/app.js.",
        "signature": "rs.io.studio_url(circuit=None, version=None, base_url='https://jackulau.github.io/rsenginemc/', template=None) -> str",
        "params": {
            "circuit": "Circuit dict, CircuitBuilder, rs.store key, or template name string.",
            "version": "Optional Minecraft version profile.",
            "base_url": "Studio deployment base URL (default 'https://jackulau.github.io/rsenginemc/').",
            "template": "Optional built-in template name to emit a clean `?tpl=<name>&v=<ver>` link.",
        },
        "returns": "Shareable Studio URL string.",
        "tags": ["share", "url", "permalink", "studio", "deflate"],
        "example": "rs.io.studio_url(rs.templates.get('xor_gate'), version='java_1_21_4')",
    },
    # mc
    {
        "name": "mc.deploy",
        "namespace": "mc",
        "summary": "Paste a circuit directly into a live local Minecraft Java 1.21.4 server via RCON.",
        "signature": "rs.mc.deploy(circuit, origin=(0, -59, 0), rcon_port=25575, rcon_password='rsforge_rcon') -> dict",
        "params": {"circuit": "Circuit.", "origin": "World (x,y,z) origin.", "rcon_port": "RCON port.", "rcon_password": "RCON password."},
        "returns": "Dict with deployed, origin, offset, blocks.",
        "tags": ["rcon", "live", "minecraft"],
        "example": "rs.mc.deploy('xor', origin=(0, -59, 0))",
    },
    {
        "name": "mc.verify_ground_truth",
        "namespace": "mc",
        "summary": "Headed differential ground-truth verification LIVE inside a real rendered Minecraft Java 1.21.4 client.",
        "signature": "rs.mc.verify_ground_truth(circuit, spec, **kwargs) -> dict",
        "params": {"circuit": "Circuit.", "spec": "Boolean/analog spec.", "kwargs": "player, host, settle_ticks, dwell_s, wait_timeout, launch_client, rcon_port, mc_port, rcon_password."},
        "returns": "Differential ground-truth verification report.",
        "tags": ["headed", "ground_truth", "live"],
        "example": "rs.mc.verify_ground_truth('ha', 'S = A ^ B; C = A & B')",
    },
    # store
    {
        "name": "store",
        "namespace": "store",
        "summary": "Persistent dict mapping circuit_id -> circuit dict shared across execute() calls and legacy rs_* tools (with .summary() and .clone(src, dst)).",
        "signature": "rs.store: dict[str, dict]  (.summary() -> dict, .clone(src_key, dst_key) -> dict)",
        "params": {
            "summary()": "Return compact inventory of all stored circuits (id, version, blocks, ports, entities, waterlogged).",
            "clone(src_key, dst_key)": "Deep-copy stored circuit `src_key` into `dst_key`.",
        },
        "returns": "Standard Python dict (assigning a CircuitBuilder auto-serializes via .to_dict()).",
        "tags": ["memory", "workspace", "state", "persistence", "summary", "clone"],
        "example": "rs.store['my_build'] = b.to_dict()\nrs.store.clone('my_build', 'variant')\nrs.store.summary()",
    },
    {
        "name": "mc.verify",
        "namespace": "mc",
        "summary": "Alias for rs.mc.verify_ground_truth (live headed Minecraft Java 1.21.4 differential verification).",
        "signature": "rs.mc.verify(circuit, spec, **kwargs) -> dict",
        "params": {"circuit": "Circuit.", "spec": "Boolean/analog spec."},
        "returns": "Differential ground-truth verification report.",
        "tags": ["alias", "headed", "ground_truth"],
        "example": "rs.mc.verify('ha', 'S = A ^ B; C = A & B')",
    },
    {
        "name": "verify.bedrock",
        "namespace": "verify",
        "summary": "Alias for rs.verify.bedrock_determinism (randomized simultaneous Bedrock piston tie-break race detector).",
        "signature": "rs.verify.bedrock(circuit, spec, trials=16, settle_ticks=None) -> dict",
        "params": {"circuit": "Circuit.", "spec": "Spec.", "trials": "Randomized order trials."},
        "returns": "Bedrock determinism report.",
        "tags": ["alias", "bedrock", "determinism"],
        "example": "rs.verify.bedrock(c, 'Y = A ^ B')",
    },
    # dsl
    {
        "name": "dsl",
        "namespace": "dsl",
        "summary": "Fluent 3D voxel, entity & environment CircuitBuilder (pre-bound as `Circuit`).",
        "signature": "Circuit(name='circuit', version='java_1_21_4', world_time=6000)",
        "params": {
            "blocks": ".floor, .block, .fill_box, .solid, .glass, .top_slab, .slab, .stairs, .wall, .fence, .door, .fence_gate, .scaffolding(x, y, z, height=1), .end_rod, .lightning_rod, .glowstone, .dust, .wire_line, .torch, .repeater, .comparator, .observer, .piston, .sticky_piston, .lamp, .copper_bulb, .trapdoor, .hopper, .dropper, .dispenser, .barrel, .chest, .furnace, .blast_furnace, .smoker, .shulker_box, .lectern, .composter, .cauldron, .crafter, .shelf(pos, items=None), .copper_chest(pos, items=None), .trial_spawner, .vault, .creaking_heart, .pale_hanging_moss, .eyeblossom, .nether_portal(x, y, z, width=4, height=5, axis='x', lit=True), .chorus_tree(x, y, z, height=4, flower_age=0), .anvil(x, y, z, facing='north', damage=0), .turtle_egg(x, y, z, eggs=4, hatch=0), .fire(x, y, z, soul=False, age=0), .enchanting_table(x, y, z), .schedule_block_tick, .schedule_fluid_tick",
            "transforms": ".patch_blocks(edits), .translate(dx, dy, dz), .rotate_y(degrees=90), .mirror(axis='x'), .merge(other, offset)",
            "ports": ".input_lever, .input_analog, .input_port, .output_lamp, .output_dust, .output_port",
            "entities": ".item_frame, .ender_pearl, .wind_charge, .splash_potion, .lingering_potion, .firework_rocket, .wither_skull, .experience_bottle, .fishing_bobber, .wither, .ravager, .vex, .zombie_villager, .pillager, .vindicator, .evoker, .elder_guardian, .piglin_brute, .fox, .turtle, .axolotl, .strider, .wolf, .horse(pos, color=None, armor=None), .donkey(pos, chest=False, items=None), .camel(pos, sitting=False), .tadpole(pos, age=0), .wandering_trader, .frog, .parrot, .husk, .rabbit, .copper_golem, .allay, .spider, .blaze, .wither_skeleton, .slime_mob, .mob, .minecart, .armor_stand, .boat, .trident",
            "environment": ".set_environment(time_of_day=6000, weather='clear', dimension='overworld', player_pos=None, slime_chunk=False, nether_fortress=False, ocean_monument=False, light_floor_y=None, random_tick_speed=3, minecart_max_speed=None, movable_block_entities=None, world_seed=None, snowy=None)",
            "serialize": ".to_dict() / .build() / Circuit.from_dict(d)",
        },
        "returns": "CircuitBuilder instance (chainable; call .to_dict() or .build() for JSON dict).",
        "tags": ["builder", "circuit", "shelf", "copper_chest", "ender_pearl", "wind_charge", "environment", "transform"],
        "example": (
            "b = Circuit('stasis', version='java_1_21_4').set_environment(time_of_day=18000)\n"
            "b.floor(0, 0, 4, 4).soul_sand(2, 1, 2).water(2, 2, 2).ender_pearl((2.5, 2.7, 2.5))\n"
            "c = b.to_dict()"
        ),
    },
]

_CATALOG_BY_NAME: Dict[str, Dict[str, Any]] = {item["name"]: item for item in API_CATALOG}
_ALIAS_MAP: Dict[str, str] = {
    "opt": "optimize",
    "opt.hill_climb": "optimize.hill_climb",
    "opt.tnt_cannon": "optimize.tnt_cannon",
    "verify.bedrock": "verify.bedrock_determinism",
    "mc.verify": "mc.verify_ground_truth",
    "schematics": "io",
    "schematics.inspect": "io.inspect",
    "schematics.load": "io.load",
    "schematics.export": "io.export",
}


# =============================================================================
# 3. MCP RESOURCES
# =============================================================================

MCP_RESOURCES: List[Dict[str, Any]] = [
    {
        "uri": "rsenginemc://guide/code-mode",
        "name": "RSEngineMC Code-Mode Quickstart & Recipes",
        "description": "Concise quickstart + recipes for building, world-logic light/spawn analysis, 12-version cross-verify, hill-climb, and .litematic export.",
        "mimeType": "text/markdown",
    },
    {
        "uri": "rsenginemc://mechanics/versions",
        "name": "Minecraft 12-Version Redstone & World Mechanics Matrix",
        "description": "Live JSON summary of all 12 Minecraft versions (Beta 1.7.3 through Java 26.1 + Bedrock 1.21) & exact rule flags.",
        "mimeType": "application/json",
    },
    {
        "uri": "rsenginemc://mechanics/entities",
        "name": "Supported Minecraft Entities, Mobs & Copper-Age Blocks",
        "description": "Reference of Ender Pearls, Wind Charges, Splash/Lingering Potions, Fireworks, Minecarts, Armor Stands, Boats, Allay, Copper Golem, 56 Mobs, Shelf, Copper Chest, Trial Spawner, Vault, Creaking Heart, and Crafter.",
        "mimeType": "application/json",
    },
    {
        "uri": "rsenginemc://mechanics/formats",
        "name": "Supported Minecraft Schematic Formats & BlockEntity / Entity / Tick Matrix",
        "description": "Complete reference matrix for all 7 schematic formats (.litematic, .schem v2/v3, legacy .schematic, Bedrock .mcstructure, vanilla .nbt, .mcfunction, .json) covering BlockEntities, entities, pending ticks, waterlogging, and world offsets.",
        "mimeType": "application/json",
    },
]

MCP_RESOURCE_TEMPLATES: List[Dict[str, Any]] = [
    {
        "uriTemplate": "rsenginemc://templates/{name}",
        "name": "Built-in Minecraft Circuit Template",
        "description": "Fetch any built-in verified Minecraft redstone, farm, storage-tech, or contraption template as JSON.",
        "mimeType": "application/json",
    },
    {
        "uriTemplate": "rsenginemc://snapshot/{circuit_id}.svg",
        "name": "Isometric SVG Snapshot of a Circuit",
        "description": "Render a compact 2.5D isometric vector SVG snapshot for any circuit stored in rs.store (or built-in template fallback).",
        "mimeType": "image/svg+xml",
    },
    {
        "uriTemplate": "rsenginemc://analysis/{circuit_id}/nets",
        "name": "Redstone Electrical Netlist Analysis (JSON)",
        "description": "Read-only BFS electrical netlist analysis (drivers, wire reach 15..0, dead-wire warnings, sinks, fanout stats) for a stored circuit or template.",
        "mimeType": "application/json",
    },
    {
        "uriTemplate": "rsenginemc://analysis/{circuit_id}/nets.svg",
        "name": "Redstone Electrical Netlist Diagram (SVG)",
        "description": "Read-only flat-CAD vector SVG diagram of electrically connected redstone nets and dead-wire callouts.",
        "mimeType": "image/svg+xml",
    },
    {
        "uriTemplate": "rsenginemc://analysis/{circuit_id}/footprint",
        "name": "Chunk Footprint & Boundary Analysis (JSON)",
        "description": "Read-only 16x16 chunk footprint, slime-chunk membership, and cross-boundary redstone/piston/hopper warnings for a stored circuit or template.",
        "mimeType": "application/json",
    },
    {
        "uriTemplate": "rsenginemc://analysis/{circuit_id}/footprint.svg",
        "name": "Chunk Footprint Diagram (SVG)",
        "description": "Read-only flat-CAD top-down 16x16 chunk-footprint vector SVG with slime-chunk shading and red boundary-crossing markers.",
        "mimeType": "image/svg+xml",
    },
    {
        "uriTemplate": "rsenginemc://analysis/{circuit_id}/bom",
        "name": "Survival Bill of Materials (JSON)",
        "description": "Read-only Minecraft survival Bill of Materials (64/16/1 stack-aware counts, Shulker Boxes, container items, per-Y layers) for a stored circuit or template.",
        "mimeType": "application/json",
    },
    {
        "uriTemplate": "rsenginemc://analysis/{circuit_id}/timing",
        "name": "Static Timing Analysis (JSON)",
        "description": "Read-only Java 1.21.4 Static Timing Analysis (critical path GT, per-output min/max arrivals, reconvergent skew warnings) for a stored circuit or template.",
        "mimeType": "application/json",
    },
    {
        "uriTemplate": "rsenginemc://analysis/{circuit_id}/drc",
        "name": "Unified Structural & Engine DRC (JSON)",
        "description": "Read-only unified DRC report combining native Rust engine DRC, combinational loop detection, piston push-chain checks, and dead-wire netlist diagnostics.",
        "mimeType": "application/json",
    },
]

MCP_PROMPTS: List[Dict[str, Any]] = [
    {
        "name": "audit_farm",
        "description": "Analyze a Minecraft mob farm or crop farm for lighting leaks, heightmap LC rates, entity physics, and 1-click spawn-proofing.",
        "arguments": [
            {"name": "template", "description": "Built-in template name or store key (default: creeper_trapdoor_farm).", "required": False},
            {"name": "version", "description": "Target Minecraft version (default: java_1_21_4).", "required": False},
        ],
    },
    {
        "name": "optimize_circuit",
        "description": "Formally verify, hill-climb compact, cross-version check across all 12 Minecraft eras, and export a circuit.",
        "arguments": [
            {"name": "template", "description": "Template name or store key (default: xor_bulky).", "required": False},
            {"name": "spec", "description": "Boolean or analog specification (default: Y = A ^ B).", "required": False},
            {"name": "objective", "description": "balanced | volume | latency | glitch_free (default: balanced).", "required": False},
        ],
    },
    {
        "name": "run_benchmarks",
        "description": "Run RSEngineMC's unified native performance benchmark suite and summarize throughput vs vanilla 20 TPS.",
        "arguments": [
            {"name": "suite", "description": "all | native | jit | verify | optimize | trials | physics | world (default: native).", "required": False},
            {"name": "quick", "description": "true for fast sweep, false for full precision (default: true).", "required": False},
        ],
    },
    {
        "name": "debug_subtick",
        "description": "Inspect a 0-tick / update-order / QC redstone circuit using 3D slices, waveforms, P0..P5 causal explanations, and annotated isometric SVGs.",
        "arguments": [
            {"name": "template", "description": "Built-in template name or store key (default: zero_tick_update_order).", "required": False},
            {"name": "pos", "description": "Optional target block coordinate x,y,z to explain.", "required": False},
            {"name": "version", "description": "Minecraft version (default: java_1_21_4).", "required": False},
        ],
    },
]

CODE_MODE_GUIDE_MD = """# RSEngineMC Code-Mode MCP Quickstart

Use just **3 tools** (`search`, `describe`, `execute`) to compose multi-step Minecraft engineering pipelines in a single round-trip:

1. **Discover**: `search(query="world")` or `search(namespace="verify")`
2. **Inspect**: `describe(name="world.analyze")` or `describe(name="dsl")`
3. **Execute**: run Python with pre-bound `rs`, `Circuit`, `rs.store`, `json`, `math`, `statistics`.

## Recipe 1 — Build & Spawn-Proof a Dark Room
```python
b = Circuit("vault", version="java_1_21_4").set_environment(time_of_day=18000)
b.fill_box((0, 0, 0), (4, 0, 4), "stone").fill_box((0, 4, 0), (4, 4, 4), "stone")
rs.store["vault"] = b.to_dict()
before = rs.world.analyze("vault")
opt = rs.world.optimize("vault", objective="spawn_proof", steps=160)
rs.store["vault_proofed"] = opt["best_circuit"]
result = {"before_cells": before["total_spawnable_cells"], "after": opt["best_spawn_proof"]}
```

## Recipe 2 — Creeper Farm World-Logic Analysis
```python
farm = rs.templates.get("creeper_trapdoor_farm")
rs.store["creeper"] = farm
rep = rs.world.analyze(farm)
result = {
    "creeper_only": rep["creeper_only_cells"],
    "leaks": rep["leak_spawn_cells"],
    "spiders": rep["spider_allowed_cells"],
    "creeper_per_hr": round(rep["creeper_spawns_per_hour"], 1),
}
```

## Recipe 3 — 12-Version Cross-Verify, Hill-Climb & Export `.litematic`
```python
c = rs.templates.get("xor_bulky")
opt = rs.optimize.hill_climb(c, "Y = A ^ B", objective="balanced", steps=400)
best = opt["best_circuit"]
rs.store["xor_opt"] = best
cv = rs.verify.cross_version(best, "Y = A ^ B")
exp = rs.io.export(best, "litematic", "out/xor_opt.litematic")
result = {
    "volume": f"{opt['initial_metrics']['volume']} -> {opt['best_metrics']['volume']}",
    "passed_versions": sum(1 for e in cv["entries"] if e["verified"]),
    "exported": exp,
}
```

## Recipe 4 — Closed-Loop Diff/Patch & Live Timeline Interactions (Waves 14–15)
```python
# Emit minimal .mcfunction patch (supports data_merge=True & include_entities=True) and apply closed-loop!
patch = rs.circuit.diff_patch("before", "after", data_merge=True, include_entities=True, output_path="out/patch.mcfunction")
applied = rs.circuit.apply_patch("before", patch["patch"], save_as="reconstructed")
# Interactive Timeline RPCs (Waves 14–15):
# rs.timeline.ignite_block(tid, [x, y, z], item="flint_and_steel")
# rs.timeline.repair_iron_golem(tid, entity_id)
# rs.timeline.equip_mob(tid, entity_id, "iron_helmet")
# rs.timeline.set_mob_immunity(tid, entity_id, True)
# rs.timeline.throw_potion(tid, [x, y, z], [vx, vy, vz], potion="water")
# rs.timeline.subticks_filtered(tid, gt=4, phases=[1, 3], pos=[x, y, z])
# rs.timeline.interact_vault(tid, [x, y, z], player="p1", key_item="trial_key")
# rs.timeline.cure_villager(tid, entity_id, fast_ticks=20)
# rs.timeline.apply_ominous_bottle(tid, amplifier=0)
# rs.timeline.ring_bell(tid, [x, y, z])
# rs.timeline.reel_fishing_bobber(tid, entity_id)
# rs.timeline.damage_mob(tid, entity_id, amount=2.0)
result = {"commands": patch["command_count"], "blocks": applied["block_count"], "saved_to": patch["saved_to"]}
```
"""

FORMATS_MECHANICS_DOC: Dict[str, Any] = {
    "format_count": 7,
    "formats": {
        "litematic": {
            "extension": ".litematic",
            "edition": "Java (1.13–1.21.11+)",
            "direction": "read + write",
            "compression": "Gzipped big-endian NBT (bit-packed LongArray BlockStates)",
            "features": {
                "multi_region": True,
                "negative_region_size": True,
                "block_entities": True,
                "entities": True,
                "waterlogging": True,
                "pending_block_ticks": True,
                "pending_fluid_ticks": True,
                "we_offset": False,
            },
        },
        "schem": {
            "extension": ".schem",
            "edition": "Java Sponge Schematic v2 & v3 (WorldEdit / FAWE)",
            "direction": "read + write",
            "compression": "Gzipped big-endian NBT (varint BlockData / Blocks.Data)",
            "features": {
                "v2_and_v3": True,
                "block_entities": True,
                "entities": True,
                "waterlogging": True,
                "pending_block_ticks": True,
                "pending_fluid_ticks": True,
                "we_offset": True,
            },
        },
        "legacy_schematic": {
            "extension": ".schematic",
            "edition": "Java Legacy Alpha / MCEdit / WorldEdit 1.12.2",
            "direction": "read (auto-detected alongside .schem)",
            "compression": "Gzipped big-endian NBT (Blocks + Data + optional 12-bit AddBlocks)",
            "features": {
                "add_blocks_12bit": True,
                "block_entities": True,
                "entities": True,
                "waterlogging": False,
                "pending_block_ticks": False,
                "pending_fluid_ticks": False,
                "we_offset": True,
                "legacy_ids_note": "Includes redstone, crops (wheat/carrots/potatoes/beetroots/nether_wart/cactus/sugar_cane/chorus), command blocks (137/210/211), fire (51), spawner (52), farmland (60), redstone_ore (73/74), nether_portal (90), frosted_ice (212), bone_block (216).",
            },
        },
        "mcstructure": {
            "extension": ".mcstructure",
            "edition": "Bedrock Edition 1.21+",
            "direction": "read + write",
            "compression": "Uncompressed little-endian NBT (2-layer block_indices waterlogging)",
            "features": {
                "two_layer_waterlogging": True,
                "block_entities": True,
                "entities": True,
                "pending_block_ticks": False,
                "pending_fluid_ticks": False,
                "we_offset": False,
                "blockstate_parity_note": "Bidirectional Java<->Bedrock translation for redstone, pistons, copper, pale garden, trial chambers, fire/soul_fire, portal, scaffolding, anvil/chipped/damaged, turtle_egg, bell, campfire/soul_campfire, respawn_anchor, chorus_flower, sea_pickle, enchanting_table.",
            },
        },
        "structure_nbt": {
            "extension": ".nbt",
            "edition": "Vanilla Minecraft Java Structure Block",
            "direction": "read + write",
            "compression": "Gzipped big-endian NBT (palette + sparse blocks + entities)",
            "features": {
                "block_entities": True,
                "entities": True,
                "waterlogging": True,
                "pending_block_ticks": False,
                "pending_fluid_ticks": False,
                "we_offset": False,
            },
        },
        "mcfunction": {
            "extension": ".mcfunction",
            "edition": "Minecraft Java 1.21.4 Datapack / Command Script",
            "direction": "read + write + incremental diff/apply patch",
            "compression": "Plain UTF-8 text",
            "features": {
                "commands": ["setblock", "fill", "data merge block", "summon", "execute positioned ... run ..."],
                "vanilla_32768_fill_chunking": True,
                "compress_fill": True,
                "data_merge_mode": True,
                "closed_loop_patch": "apply_mcfunction_patch(A, diff_mcfunction_patch(A, B)) == B",
                "block_entities": True,
                "entities": True,
                "waterlogging": True,
            },
        },
        "json": {
            "extension": ".json",
            "edition": "RSEngineMC Native Circuit JSON",
            "direction": "read + write",
            "compression": "Plain UTF-8 JSON (or raw-deflate Studio permalink #c=...)",
            "features": {
                "lossless_full_state": True,
                "block_entities": True,
                "entities": True,
                "waterlogging": True,
                "pending_block_ticks": True,
                "pending_fluid_ticks": True,
                "we_offset": True,
                "environment_and_ports": True,
            },
        },
    },
    "supported_block_entities": [
        "chest", "trapped_chest", "barrel", "hopper", "dropper", "dispenser",
        "furnace", "blast_furnace", "smoker", "shulker_box (nested contents + custom_name)",
        "crafter (disabled_slots)", "lectern (Book/Page/title/author)", "brewing_stand (BrewTime/Fuel)",
        "chiseled_bookshelf (books_stored/last_interacted_slot)", "sign & hanging_sign (front/back/color/glow/waxed)",
        "jukebox (RecordItem/ticks_since_song_started)", "decorated_pot (sherds/item)", "beehive & bee_nest (bees/honey_level)",
        "banner (patterns/custom_name)", "beacon (primary/secondary/levels)", "command_block (Command/auto/TrackOutput)",
        "copper_chest", "shelf", "trial_spawner", "vault",
    ],
    "entity_metadata_parity": [
        "CustomName", "PersistenceRequired/Persistent", "NoAI", "Silent", "Invulnerable", "Glowing / glowing_ticks",
        "Health", "Sheared / Pumpkin", "Age (baby)", "Fire (on_fire)", "HandItems / Mainhand / Offhand / Inventory",
        "ArmorItems / Armor (helmet + helmet_durability)", "Passengers (recursive)", "VillagerData / villager_profession / ConversionTime",
        "mooshroom_brown / Type / Variant", "warden_anger / anger", "wither_invuln_ticks / Invul",
        "is_immune_to_zombification / IsImmuneToZombification", "potion_effect / active_effects",
        "crackiness", "guardian_beam_ticks", "Creeper powered/Fuse/ExplosionRadius", "Sheep Color", "Slime/MagmaCube Size",
        "Frog variant", "Copper Golem weather_state/oxidation",
        "allay_dancing / DuplicationCooldown", "parrot / axolotl / rabbit variants & timers", "shield_raised_ticks / shield_disabled_ticks",
        "arrow_piercing / PierceLevel", "trident impaling / loyalty / channeling / owner position",
        "Horse Variant / Tame / SaddleItem / body_armor_item / attributes", "Donkey ChestedHorse / Items (15 slots)", "Camel LastPoseTick (sitting)",
        "Llama Strength / Variant / Temper / ChestedHorse / carpet", "Bat BatFlags", "Turtle HasEgg / HomePos", "Lead tied to a fence",
        "Tadpole Age", "Wandering Trader DespawnDelay / invisibility", "Vindicator Johnny", "Fishing bobber lure / luck / timers",
        "passenger / passenger2 riders (as nested Passengers)",
    ],
}

ENTITIES_MECHANICS_DOC: Dict[str, Any] = {
    "projectiles": {
        "ender_pearl": {
            "dsl": "Circuit.ender_pearl(pos, vel=(0,0,0))",
            "mechanics": "Floats in Soul Sand bubble columns for stasis chambers; keeps a 3x3 chunk ticket loaded in Java 1.21.2+ (`java_1_21_4`, `java_1_21_exp`, `java_26_1`), NOT in `java_1_21` or Bedrock; teleports on solid/trapdoor collision.",
        },
        "wind_charge": {
            "dsl": "Circuit.wind_charge(pos, vel=(0,0,0))",
            "mechanics": "Java 1.21+ / Bedrock 1.21+ projectile; wind burst wirelessly toggles Copper Bulbs, Trapdoors, Doors, Fence Gates, Buttons, and Levers across air gaps.",
        },
        "splash_potion": {
            "dsl": "Circuit.splash_potion(pos, vel=None, potion='wind_charged')",
            "mechanics": "Thrown splash/lingering potion (`Item.components[\"minecraft:potion_contents\"].potion`); applies Infested, Oozing, Weaving, Wind Charged, Weakness, and Healing effects to mobs in blast radius.",
        },
        "lingering_potion": {
            "dsl": "Circuit.add_entity('lingering_potion', pos, vel=(0,0,0), potion='oozing')",
            "mechanics": "Creates an Area Effect Cloud applying status effects over time.",
        },
        "firework_rocket": {
            "dsl": "Circuit.add_entity('firework_rocket', pos, vel=(0,0,0), flight_duration=1, shot_at_angle=False)",
            "mechanics": "Dispensed or crossbow-fired rocket (`FireworksItem.components[\"minecraft:fireworks\"]`) with flight duration 1..3 and radial blast damage.",
        },
        "fishing_bobber": {
            "dsl": "Circuit.fishing_bobber(pos, lure=0, luck_of_the_sea=0)",
            "mechanics": "Floats on water, triggers wooden pressure plates and tripwires in AFK fish farms. Cast with `rs.timeline.cast_fishing_rod(tid, pos)`, reeled in via `rs.timeline.reel_fishing_bobber(tid, entity_id)`; treasure needs open water (5x4x5).",
        },
        "wither_skull": {
            "dsl": "Circuit.add_entity('wither_skull', pos, vel=(0,0,0), charged=False)",
            "mechanics": "Wither boss projectile; blue/charged skulls (`charged=True`, Java `dangerous=1b`) break high-blast-resistance blocks in automated wither cages & tree farms.",
        },
        "experience_bottle": {
            "dsl": "Circuit.add_entity('experience_bottle', pos, vel=(0,0,0))",
            "mechanics": "Dispensed Bottle o' Enchanting shattering into `xp_orb` entities for Sculk Catalyst & Mending stations.",
        },
        "trident": {"dsl": "Circuit.trident(pos, stuck=True, channeling=False)", "mechanics": "Piston-pushed trident killers damage mobs and drop player-kill loot + XP orbs."},
        "arrow": {"dsl": "Circuit.add_entity('arrow', pos, vel)", "mechanics": "Triggers wooden buttons/pressure plates and Target blocks."},
        "egg_and_snowball": {"dsl": "Circuit.add_entity('egg'|'snowball', pos, vel)", "mechanics": "Projectile knockback and dispenser farm triggers."},
    },
    "vehicles_and_props": {
        "minecarts": {
            "variants": ["minecart", "hopper_minecart", "chest_minecart", "tnt_minecart"],
            "dsl": "Circuit.minecart(variant, pos, vel, axis='east_west', items=None)",
            "mechanics": "Powered Rail boost/brake, Detector Rail output + comparator inventory read, Hopper Minecart sub-block item pickup through full blocks, Minecart Improvements speed in `java_1_21_exp`.",
        },
        "armor_stand": {"dsl": "Circuit.armor_stand(pos)", "mechanics": "Triggers Stone Pressure Plates (unlike items) and bounces on Slime Blocks."},
        "boat": {"dsl": "Circuit.boat(pos, wood='oak')", "mechanics": "Ultra-low friction over Ice/Packed Ice/Blue Ice highways."},
        "items_and_tnt": {
            "variants": ["item", "primed_tnt", "falling_block", "xp_orb"],
            "mechanics": "3D water flow transport, Blue Ice 0.989 slipperiness, item merging, TNT blast raycasting & cannon momentum, Sand/Gravel/Concrete Powder -0.04/GT gravity.",
        },
    },
    "mob_count": 36,
    "mobs_36": [
        {"mob": "sheep", "hp": 8, "height": 1.3, "notes": "Grazes Grass Block -> regrows wool; sheared by Dispenser shears."},
        {"mob": "chicken", "hp": 4, "height": 0.7, "notes": "Fall-damage immune; drops chicken + feather."},
        {"mob": "cow", "hp": 10, "height": 1.4, "notes": "Drops beef (cooked if on fire) + leather."},
        {"mob": "pig", "hp": 10, "height": 0.9, "notes": "Drops porkchop (cooked if on fire)."},
        {"mob": "iron_golem", "hp": 100, "height": 2.7, "notes": "Fall-damage immune; lava-blade kill yields 4 iron_ingot + 1 poppy."},
        {"mob": "villager", "hp": 20, "height": 1.95, "notes": "Trading/iron-farm anchor entity."},
        {"mob": "zombie", "hp": 20, "height": 1.95, "notes": "Undead (burns in clear daylight under open sky); blocked by 1.8125 ceiling trapdoors."},
        {"mob": "skeleton", "hp": 20, "height": 1.99, "notes": "Undead (burns in sunlight); blocked by 1.8125 ceiling trapdoors."},
        {"mob": "wither_skeleton", "hp": 20, "height": 2.4, "notes": "Nether Fortress spawn (block_light <= 7, clearance >= 2.4); fire immune."},
        {"mob": "creeper", "hp": 20, "height": 1.7, "notes": "Fits under 1.8125 ceiling trapdoors (Creeper-only farms!); drops gunpowder."},
        {"mob": "spider", "hp": 16, "height": 0.9, "notes": "Requires 3x3 clear footprint (blocked by carpets/buttons in 3x3 grid); drops string."},
        {"mob": "witch", "hp": 26, "height": 1.95, "notes": "Drops redstone + glowstone_dust."},
        {"mob": "piglin", "hp": 16, "height": 1.95, "notes": "Drops gold_nugget."},
        {"mob": "enderman", "hp": 40, "height": 2.9, "notes": "Requires 3-block clearance; drops ender_pearl."},
        {"mob": "allay", "hp": 20, "height": 0.6, "notes": "Fall-damage immune; collects dropped items & delivers near Note Blocks."},
        {"mob": "copper_golem", "hp": 12, "height": 1.0, "notes": "Java 1.21.9–26.1 Copper Age: sorts items from Copper Chests into matching Shelves/Chests."},
        {"mob": "blaze", "hp": 20, "height": 1.8, "notes": "Nether Fortress spawn (block_light <= 11); fire & fall immune; drops blaze_rod."},
        {"mob": "slime", "hp": 16, "height": 1.0, "notes": "Spawns in Slime Chunks at y < 40 regardless of light; splits 4->2->1 on death; drops slime_ball."},
        {"mob": "magma_cube", "hp": 16, "height": 1.0, "notes": "Light-independent Nether spawn; splits on death; tiny size eaten by Frog -> Froglight."},
        {"mob": "shulker", "hp": 30, "height": 1.0, "notes": "Zero gravity/knockback; drops shulker_shell."},
        {"mob": "cat", "hp": 10, "height": 0.7, "notes": "Scares Creepers within 6 blocks (Creeper farm flusher)."},
        {"mob": "snow_golem", "hp": 4, "height": 1.9, "notes": "Throws Snowballs at nearby hostiles (3 dmg to Blazes)."},
        {"mob": "zombified_piglin", "hp": 20, "height": 1.95, "notes": "Lured by Turtle Eggs; drops gold_nugget + rotten_flesh."},
        {"mob": "stray", "hp": 20, "height": 1.99, "notes": "Skeleton frozen 300 GT in Powder Snow converts to Stray."},
        {"mob": "bee", "hp": 10, "height": 0.6, "notes": "Pollinates flowers and fills nearby Beehive/Bee Nest honey_level 0..5."},
        {"mob": "endermite", "hp": 8, "height": 0.3, "notes": "Lures Endermen within 32 blocks (Enderman XP farms)."},
        {"mob": "frog", "hp": 10, "height": 0.5, "notes": "Eats tiny Magma Cubes -> ochre/verdant/pearlescent_froglight."},
        {"mob": "guardian", "hp": 30, "height": 0.85, "notes": "Ocean Monument water spawn (95% sky failure); drops prismarine."},
        {"mob": "breeze", "hp": 30, "height": 1.77, "notes": "Deflects projectiles and fires Wind Charges; drops breeze_rod."},
        {"mob": "silverfish", "hp": 8, "height": 0.3, "notes": "Spawned by Infested potion damage events (1.21 Infested XP farms)."},
        {"mob": "hoglin", "hp": 40, "height": 1.4, "notes": "Flees Warped Fungus within 8 blocks; drops porkchop + leather."},
        {"mob": "zoglin", "hp": 40, "height": 1.4, "notes": "Overworld zombified Hoglin; attacks nearby mobs; drops rotten_flesh."},
        {"mob": "drowned", "hp": 20, "height": 1.95, "notes": "Zombie submerged 600 GT converts to Drowned; drops copper_ingot."},
        {"mob": "warden", "hp": 500, "height": 2.9, "notes": "Summoned on 4th Sculk Shrieker warning; drops sculk_catalyst."},
        {"mob": "bogged", "hp": 16, "height": 1.99, "notes": "1.21 Swamp/Trial Chamber skeleton variant; drops bone + poison arrows; shearable mushrooms."},
        {"mob": "creaking", "hp": 1, "height": 2.7, "notes": "1.21.4 Pale Garden mob linked to a Creaking Heart block; freezes when watched."},
    ],
    "total_mob_count": 74,
    "wave14_mobs": [
        {"mob": "wither", "hp": 300, "height": 3.5, "notes": "Boss mob firing normal & blue charged `wither_skull` projectiles (used in bedrock wither cages & cobble/wood blast chambers); drops nether_star."},
        {"mob": "ravager", "hp": 100, "height": 2.2, "notes": "Raid beast with knockback roar & leaf-breaking charge; drops saddle."},
        {"mob": "vex", "hp": 14, "height": 0.8, "notes": "Flying phase-through-blocks mob summoned by Evokers in raid farms."},
        {"mob": "zombie_villager", "hp": 20, "height": 1.95, "notes": "Curable into a Villager via Weakness + Golden Apple (`rs.timeline.cure_villager`) preserving profession & giving trade discounts."},
        {"mob": "pillager", "hp": 24, "height": 1.95, "notes": "Crossbow raider; Raid Captain drops Ominous Bottle."},
        {"mob": "evoker", "hp": 24, "height": 1.95, "notes": "Summons Vexes & fangs; drops totem_of_undying + emerald."},
        {"mob": "vindicator", "hp": 24, "height": 1.95, "notes": "Melee raid illager; drops emerald."},
        {"mob": "cave_spider", "hp": 12, "height": 0.5, "notes": "Compact 0.7x0.5 venomous spider variant in mineshaft spawner farms."},
        {"mob": "husk", "hp": 20, "height": 1.95, "notes": "Desert zombie variant immune to sunlight; converts to Zombie when submerged."},
        {"mob": "phantom", "hp": 20, "height": 0.5, "notes": "Flying insomnia undead; drops phantom_membrane."},
        {"mob": "ender_dragon", "hp": 200, "height": 8.0, "notes": "End boss mob linked to End Crystals. Not simulated, so not part of `total_mob_count`."},
        {"mob": "piglin_brute", "hp": 50, "height": 1.95, "notes": "Bastion guardian immune to gold distractions."},
        {"mob": "elder_guardian", "hp": 80, "height": 1.9975, "notes": "Ocean Monument miniboss; drops wet_sponge + prismarine; supports guardian_beam_ticks."},
    ],
    "wave15_mobs": [
        {"mob": "fox", "hp": 10, "height": 0.7, "notes": "Berry-harvesting & chicken-hunting nocturnal mob; can hold items in mouth."},
        {"mob": "turtle", "hp": 30, "height": 0.4, "notes": "Amphibious beach mob laying turtle_egg clusters (used in zombie/piglin/wither-skeleton lure farms)."},
        {"mob": "axolotl", "hp": 14, "height": 0.42, "notes": "Aquatic predator attacking guardians, drowned, and fish; plays dead when damaged."},
        {"mob": "strider", "hp": 20, "height": 1.7, "notes": "Lava-walking Nether mob that shivers outside lava and takes damage from water/rain."},
        {"mob": "wolf", "hp": 8, "height": 0.85, "notes": "Tameable skeleton-chasing mob used in skeleton/wither-skeleton auto-kill & XP farms."},
    ],
    "wave17_to_20_mobs": [
        {"mob": "mooshroom", "hp": 10, "height": 1.4, "notes": "Red or brown Mushroom Cow; shearing turns it into a cow."},
        {"mob": "armadillo", "hp": 12, "height": 0.65, "notes": "Rolls up near threats; sheds armadillo_scute."},
        {"mob": "ghast", "hp": 10, "height": 4.0, "notes": "4x4x4 Nether flyer shooting reflectable fireballs."},
        {"mob": "dolphin", "hp": 10, "height": 0.6, "notes": "Grants Dolphin's Grace; dries out on land."},
        {"mob": "sniffer", "hp": 14, "height": 1.75, "notes": "Digs up torchflower_seeds and pitcher_pod."},
        {"mob": "squid", "hp": 10, "height": 0.8, "notes": "Drops ink_sac; suffocates on land."},
        {"mob": "glow_squid", "hp": 10, "height": 0.8, "notes": "Drops glow_ink_sac; spawns in dark deep water."},
        {"mob": "goat", "hp": 10, "height": 1.3, "notes": "Rams targets; drops goat_horn when it hits a hard block."},
        {"mob": "ocelot", "hp": 10, "height": 0.7, "notes": "Jungle cat that scares Creepers; fall-damage immune."},
        {"mob": "pufferfish", "hp": 3, "height": 0.35, "notes": "Inflates in three stages and poisons nearby mobs."},
        {"mob": "parrot", "hp": 6, "height": 0.9, "notes": "Tamed with seeds, dances to jukeboxes, dies from cookies."},
        {"mob": "rabbit", "hp": 3, "height": 0.5, "notes": "Six coats plus the killer bunny; eats carrot crops."},
    ],
    "wave21_mobs": [
        {"mob": "horse", "hp": "15..30", "height": 1.6, "notes": "Tameable mount with saddle and armor, 35 coats, jump strength 0.4..1.0; steps up 1 block, takes half fall damage."},
        {"mob": "donkey", "hp": "15..30", "height": 1.5, "notes": "Tameable mount with jump strength 0.5 and an optional 15-slot chest."},
        {"mob": "camel", "hp": 32, "height": 2.375, "notes": "Two-seat mount that dashes (55 GT cooldown), steps up 1.5 blocks and sits down to 0.945 blocks tall."},
        {"mob": "tadpole", "hp": 6, "height": 0.3, "notes": "Grows into a frog at age 24000; the biome picks the variant. Can be bucketed."},
        {"mob": "wandering_trader", "hp": 20, "height": 1.95, "notes": "Drinks invisibility at night and milk by day; despawns after 48000 GT; no loot table drops."},
    ],
    "wave22_mobs": [
        {"mob": "mule", "hp": "15..30", "height": 1.6, "notes": "Foal of a horse and a donkey; tameable mount with an optional 15-slot chest. Cannot breed."},
    ],
    "wave23_mobs": [
        {"mob": "llama", "hp": "15..30", "height": 1.87, "notes": "Carries 3 chest slots per point of strength (1..5) and a carpet, spits at attackers and wolves, and follows led llamas in caravans of up to 10. Cannot be steered."},
        {"mob": "trader_llama", "hp": "15..30", "height": 1.87, "notes": "Llama that leaves when its Wandering Trader does, unless it is tamed or someone else leads it; spits at zombies and illagers too."},
        {"mob": "bat", "hp": 6, "height": 0.9, "notes": "Hangs from blocks until someone is within 4 blocks. Never triggers pressure plates or tripwires."},
    ],
    "breeding": "`timeline.feed_mob` with an animal's own food: 600 GT of love, a baby about 60 GT after two meet, 6000 GT rest and 24000 GT to grow up. Turtles and frogs lay eggs that hatch; sniffers drop one.",
    "pale_garden_and_trial_blocks": {
        "trial_spawner": {
            "era": "java_1_21+ & bedrock_1_21",
            "dsl": "Circuit.trial_spawner(x, y, z, state='active', ominous=False)",
            "mechanics": "State machine (`inactive|waiting_for_players|active|waiting_for_reward_ejection|ejecting_reward|cooldown`); upgrades to ominous under Bad Omen (`rs.timeline.apply_ominous_bottle`).",
        },
        "vault": {
            "era": "java_1_21+ & bedrock_1_21",
            "dsl": "Circuit.vault(x, y, z, facing='north', state='active', ominous=False)",
            "mechanics": "Per-player loot vault unlocked via `rs.timeline.interact_vault(tid, pos, player='p1', key_item='trial_key'|'ominous_trial_key')`.",
        },
        "creaking_heart": {
            "era": "java_1_21_4+ & bedrock_1_21",
            "dsl": "Circuit.creaking_heart(x, y, z, state='awake', axis='y')",
            "mechanics": "1.21.4 Pale Garden block (`uprooted|dormant|awake`) outputting Comparator SS 1..15 inversely proportional to Creaking distance; generates `resin_clump` on adjacent Pale Oak Logs when linked Creaking is damaged.",
        },
        "pale_hanging_moss": {
            "era": "java_1_21_4+ & bedrock_1_21",
            "dsl": "Circuit.pale_hanging_moss(x, y, z, tip=False)",
            "mechanics": "Hanging Pale Garden vine block with `tip=true|false` state.",
        },
        "eyeblossom": {
            "era": "java_1_21_4+ & bedrock_1_21",
            "dsl": "Circuit.eyeblossom(x, y, z, open=True)",
            "mechanics": "Toggles between `open_eyeblossom` (night) and `closed_eyeblossom` (day), pulsing adjacent Observers.",
        },
        "resin_clump": {
            "era": "java_1_21_4+ & bedrock_1_21",
            "dsl": "Circuit.block(x, y, z, 'resin_clump', props={'north': 'true'})",
            "mechanics": "Multiface waterloggable resin drop generated on Pale Oak Logs near an active Creaking Heart.",
        },
    },
    "redstone_storage_blocks": {
        "shelf": {
            "era": "java_26_1 (Java 1.21.9–26.1 The Copper Age)",
            "dsl": "Circuit.shelf(pos, items=None)",
            "mechanics": "3-slot container whose Comparator outputs exact 3-bit binary bitmask 0..7 (slot0=1, slot1=2, slot2=4).",
        },
        "copper_chest": {
            "era": "java_26_1 (Java 1.21.9–26.1 The Copper Age)",
            "dsl": "Circuit.copper_chest(pos, items=None)",
            "mechanics": "27-slot oxidizable chest automatically emptied/sorted by nearby Copper Golems.",
        },
        "crafter": {
            "era": "java_1_21+ & bedrock_1_21",
            "dsl": "Circuit.crafter(x, y, z, locked_slots=0)",
            "mechanics": "9-slot auto-crafting container; Comparator signal 0..9 counts occupied + locked slots.",
        },
    },
}


# =============================================================================
# 4. LEGACY FULL TOOL LIST (exposed in --mode full; always callable via tools/call)
# =============================================================================

_TIMELINE_TARGET_SCHEMA: Dict[str, Any] = {
    "timeline_id": {"type": "integer", "description": "Open timeline to act on."},
    "circuit_id": {"type": "string", "description": "Workspace circuit_id (opens a temporary timeline if timeline_id is omitted)."},
    "gt": {"type": "integer", "default": 0, "description": "With circuit_id: game tick to advance to before acting."},
    "version": {"type": "string"},
    "world_seed": {"type": "integer"},
}
_WORKSHOP_ITEM_SCHEMA: Dict[str, Any] = {
    "description": "Item id, or an object with remaining `durability`, `enchants` and prior-work `repair_cost`.",
    "anyOf": [
        {"type": "string"},
        {
            "type": "object",
            "required": ["item"],
            "properties": {
                "item": {"type": "string"},
                "count": {"type": "integer", "default": 1},
                "durability": {"type": "integer", "description": "Remaining durability."},
                "max_durability": {"type": "integer"},
                "enchants": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "level"],
                        "properties": {"id": {"type": "string"}, "level": {"type": "integer"}},
                    },
                },
                "repair_cost": {"type": "integer", "default": 0},
                "name": {"type": "string"},
            },
        },
    ],
}
_VEC3_SCHEMA: Dict[str, Any] = {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3}
_BLOCK_POS_SCHEMA: Dict[str, Any] = {"type": "array", "items": {"type": "integer"}, "minItems": 3, "maxItems": 3}

LEGACY_TOOLS: List[Dict[str, Any]] = [
    {
        "name": "rs_list_templates",
        "description": "List all built-in verified Minecraft redstone, farm, storage-tech, and world-logic templates.",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "rs_load_template",
        "description": "Load a built-in template into the workspace under a circuit_id and return its ASCII layout and metrics.",
        "inputSchema": {
            "type": "object",
            "required": ["template", "circuit_id"],
            "properties": {
                "template": {"type": "string"},
                "circuit_id": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_create_circuit",
        "description": "Create or overwrite a 3D redstone circuit from blocks, inputs, and outputs.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "blocks": {"type": "array", "items": {"type": "object"}},
                "inputs": {"type": "array", "items": {"type": "object"}},
                "outputs": {"type": "array", "items": {"type": "object"}},
                "environment": {"type": "object"},
            },
        },
    },
    {
        "name": "rs_edit_blocks",
        "description": "Incrementally place or remove blocks on an existing workspace circuit.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "edits"],
            "properties": {
                "circuit_id": {"type": "string"},
                "edits": {
                    "type": "array",
                    "description": "List of block objects each with 'pos': [x,y,z] and 'type' (use 'air' to delete).",
                    "items": {"type": "object"},
                },
            },
        },
    },
    {
        "name": "rs_render_ascii",
        "description": "Render layer-by-layer ASCII map and bounding-box metrics of a workspace circuit.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {"circuit_id": {"type": "string"}},
        },
    },
    {
        "name": "rs_drc",
        "description": "Run static Design Rule Check (floating blocks, torch support, QC warnings, invalid facings).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_simulate",
        "description": "Simulate a circuit for N game ticks (20 GT/s) with optional input values, schedule, version, world environment, or world_seed.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "ticks": {"type": "integer", "default": 20},
                "inputs": {"type": "object"},
                "schedule": {"type": "array", "items": {"type": "object"}},
                "version": {"type": "string"},
                "environment": {"type": "object"},
                "world_seed": {"type": "integer"},
            },
        },
    },
    {
        "name": "rs_analyze_world_logic",
        "description": "Run Mojang-exact lighting BFS, mob spawning (creeper/spider/hostile/slime/nether), heightmap LC rates, crop growth, fluid generators, ice-melt & copper oxidation analysis.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "version": {"type": "string"},
                "environment": {"type": "object"},
            },
        },
    },
    {
        "name": "rs_optimize_world_logic",
        "description": "Optimize world-logic objectives (spawn_proof, min_lights, mob_farm, mob_farm_patch, crop_layout).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "objective": {
                    "type": "string",
                    "enum": ["spawn_proof", "min_lights", "mob_farm", "mob_farm_patch", "crop_layout"],
                    "default": "spawn_proof",
                },
                "version": {"type": "string"},
                "environment": {"type": "object"},
                "steps": {"type": "integer"},
                "seed": {"type": "integer", "default": 42},
                "allow_replace_blocks": {"type": "boolean", "default": False},
                "save_as": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_verify_truth_table",
        "description": "Exhaustively verify a Boolean or Analog (0..15) specification against the exact 3D simulator.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string", "description": "e.g. 'Y = A ^ B', 'S = A ^ B; C = A & B', 'Y = sub(A, B)'"},
                "settle_ticks": {"type": "integer", "description": "Optional settle ticks per vector (omit for dynamic engine default_settle_ticks)."},
                "require_drc": {"type": "boolean", "default": True},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_verify_symbolic_sat",
        "description": "Mathematically prove Boolean equivalence over all 2^N inputs using static netlist extraction + DPLL SAT miter.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string"},
                "settle_ticks": {"type": "integer", "description": "Optional settle ticks (omit for dynamic engine default_settle_ticks)."},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_verify_fsm",
        "description": "Explicit-state BFS model checker for sequential redstone circuits (T-flip-flops, latches, counters).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "fsm"],
            "properties": {
                "circuit_id": {"type": "string"},
                "fsm": {"type": "object"},
                "max_states": {"type": "integer", "default": 256},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_verify_temporal",
        "description": "Verify bounded LTL temporal properties, clock periods, burnout safety, and mechanical piston positions.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "properties"],
            "properties": {
                "circuit_id": {"type": "string"},
                "schedule": {"type": "array", "items": {"type": "object"}, "default": []},
                "total_ticks": {"type": "integer", "default": 60},
                "properties": {"type": "array", "items": {"type": "object"}},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_verify_hazards",
        "description": "Exhaustively test input transitions for static-0, static-1, and dynamic redstone output glitches.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "settle_ticks": {"type": "integer", "description": "Optional settle ticks (omit for dynamic engine default_settle_ticks)."},
                "all_pairs": {"type": "boolean", "default": False},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_verify_tileable",
        "description": "Formally verify 1-wide or k-wide side-by-side tileability across 3 adjacent slices (zero collision & crosstalk).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "stride": {"type": "array", "items": {"type": "integer"}, "default": [0, 0, 1]},
                "settle_ticks": {"type": "integer", "default": 20},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_hill_climb",
        "description": "Hill-climb / simulated-anneal / prune a circuit to synthesize from spec or minimize volume, latency, and block count while preserving formal equivalence.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "save_as": {"type": "string", "description": "Optional target circuit_id for best optimized circuit."},
                "spec": {"type": "string"},
                "strategy": {"type": "string", "enum": ["hybrid", "hill_climb", "anneal"], "default": "hybrid"},
                "objective": {
                    "type": "string",
                    "enum": ["balanced", "volume", "latency", "components", "glitch_free", "spawn_proof", "mob_farm"],
                    "default": "balanced",
                },
                "steps": {"type": "integer", "default": 1200},
                "restarts": {"type": "integer", "default": 2},
                "seed": {"type": "integer", "default": 42},
                "settle_ticks": {"type": "integer", "description": "Optional settle ticks per vector (omit for dynamic engine default_settle_ticks)."},
                "tile_stride": {"type": "array", "items": {"type": "integer"}},
                "editable_bounds": {"type": "object", "description": "Optional {'min': [x,y,z], 'max': [x,y,z]} or [[x0,y0,z0],[x1,y1,z1]]."},
                "version": {"type": "string"},
                "versions": {"type": "array", "items": {"type": "string"}},
            },
        },
    },
    {
        "name": "rs_list_versions",
        "description": "List all 12 supported Minecraft redstone versions & editions (Java Beta 1.7.3 through Java 26.1 + Bedrock 1.21) and their exact mechanical rule flags.",
        "inputSchema": {"type": "object", "properties": {}},
    },
    {
        "name": "rs_verify_cross_version",
        "description": "Formally verify a circuit simultaneously across all 12 Minecraft versions & editions (Java + Bedrock compatibility matrix).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string"},
                "versions": {"type": "array", "items": {"type": "string"}},
                "settle_ticks": {"type": "integer", "description": "Optional settle ticks per vector (omit for dynamic engine default_settle_ticks)."},
            },
        },
    },
    {
        "name": "rs_verify_bedrock_determinism",
        "description": "Test a Bedrock Edition circuit across randomized simultaneous piston update orders to prove race-freedom.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string"},
                "trials": {"type": "integer", "default": 16},
            },
        },
    },
    {
        "name": "rs_verify_physics",
        "description": "Run full 3D Minecraft physics (gravity, fluids, TNT explosions, items, minecarts, Sculk sensors) and verify assertions.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "assertions"],
            "properties": {
                "circuit_id": {"type": "string"},
                "schedule": {"type": "array", "items": {"type": "object"}, "default": []},
                "total_ticks": {"type": "integer", "default": 120},
                "assertions": {"type": "array", "items": {"type": "object"}},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_optimize_tnt_cannon",
        "description": "Search a Minecraft TNT cannon's repeater delays & propellant TNT charges (with add/remove limits, random restarts, exhaustive mode, out-of-reach reporting, and diff/shot logs) with hard zero self-damage.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "target"],
            "properties": {
                "circuit_id": {"type": "string"},
                "target": {"type": "array", "items": {"type": "number"}},
                "fire_port": {"type": "string", "default": "FIRE"},
                "total_ticks": {"type": "integer", "default": 140},
                "steps": {"type": "integer", "default": 40},
                "seed": {"type": "integer", "default": 42},
                "max_charge_tnt": {"type": "integer"},
                "min_charge_tnt": {"type": "integer", "default": 1},
                "restarts": {"type": "integer", "default": 3},
                "exhaustive": {"type": "boolean", "default": False},
                "max_shots_logged": {"type": "integer", "default": 64},
                "reach_tolerance": {"type": "number", "default": 3.0},
                "save_as": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_optimize_mace_loadout",
        "description": "Compute smallest one-shot drop heights, best enchantment choice, and damage curve across unenchanted, Breach I-IV, and Density I-V maces.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "target_health": {"type": "number", "default": 20.0},
                "armor": {"type": "number", "default": 20.0},
                "toughness": {"type": "number", "default": 12.0},
                "armor_toughness": {"type": "number", "description": "Alias for toughness."},
                "protection": {"type": "integer", "default": 16},
                "max_height": {"type": "integer", "default": 64},
                "critical": {"type": "boolean", "default": True},
                "allow_crit": {"type": "boolean", "description": "Alias for critical."},
            },
        },
    },
    {
        "name": "rs_load_schematic",
        "description": "Load a real Minecraft schematic (.litematic, .schem, legacy .schematic, Bedrock .mcstructure, .nbt, or .json) into the workspace under circuit_id with full blockstate and inventory fidelity.",
        "inputSchema": {
            "type": "object",
            "required": ["path", "circuit_id"],
            "properties": {
                "path": {"type": "string"},
                "circuit_id": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_jit_benchmark",
        "description": "Compile a static redstone circuit into the flat signal-graph JIT engine, verify bit-exact equivalence against the voxel simulator, and benchmark native TPS speedup.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "ticks": {"type": "integer", "default": 50000},
                "version": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_run_trials",
        "description": "Run hundreds of automated redstone & storage-tech test trials in parallel across CPU cores, returning exact pass/fail status and first failure game-tick.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "trials"],
            "properties": {
                "circuit_id": {"type": "string"},
                "trials": {"type": "array", "items": {"type": "object"}},
                "max_threads": {"type": "integer", "default": 16},
                "version": {"type": "string"},
                "world_seed": {"type": "integer"},
            },
        },
    },
    {
        "name": "rs_causal_backtrace",
        "description": "Run deterministic time-travel simulation on a circuit and trace the exact sub-tick causal dependency chain ('Why did block (x,y,z) fire at tick gt?').",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "pos"],
            "properties": {
                "circuit_id": {"type": "string"},
                "pos": {"type": "array", "items": {"type": "integer"}},
                "gt": {"type": "integer", "default": 20},
                "actions": {"type": "array", "items": {"type": "object"}, "default": []},
                "window_gt": {"type": "integer", "default": 24},
                "max_depth": {"type": "integer", "default": 16},
                "version": {"type": "string"},
                "world_seed": {"type": "integer"},
            },
        },
    },
    {
        "name": "rs_explain_change",
        "description": "Auto-locate and explain in plain English (P0..P5 sub-tick phases) why a block at `pos` changed, including 3x3x3 neighborhood state before/after.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "pos"],
            "properties": {
                "circuit_id": {"type": "string"},
                "pos": {"type": "array", "items": {"type": "integer"}},
                "gt": {"type": "integer"},
                "actions": {"type": "array", "items": {"type": "object"}, "default": []},
                "max_depth": {"type": "integer", "default": 8},
                "version": {"type": "string", "default": "java_1_21_4"},
            },
        },
    },
    {
        "name": "rs_slice_view",
        "description": "Slice a 3D workspace circuit (or live simulated state at `gt`) along 'y', 'x', or 'z' into crisp compact ASCII layers + structured cells.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "axis": {"type": "string", "enum": ["y", "x", "z"], "default": "y"},
                "layers": {"type": "array", "items": {"type": "integer"}},
                "bounds": {"type": "object"},
                "gt": {"type": "integer"},
                "actions": {"type": "array", "items": {"type": "object"}},
                "version": {"type": "string", "default": "java_1_21_4"},
                "show_state": {"type": "boolean", "default": True},
            },
        },
    },
    {
        "name": "rs_diff_versions",
        "description": "Spec-free multi-version behavioral diff across Minecraft editions (Java/Bedrock) reporting first_diff_gt, block/output/entity deltas, and divergent rule flags.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "versions": {"type": "array", "items": {"type": "string"}, "default": ["java_1_21_4", "java_26_1", "bedrock_1_21"]},
                "ticks": {"type": "integer", "default": 40},
                "actions": {"type": "array", "items": {"type": "object"}},
                "seed": {"type": "integer", "default": 0},
            },
        },
    },
    {
        "name": "rs_diff_circuits",
        "description": "Compute exact block-by-block, port, waterlogged, and metadata diff between two workspace circuits.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_a", "circuit_b"],
            "properties": {
                "circuit_a": {"type": "string"},
                "circuit_b": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_timeline_step_subtick",
        "description": "Advance a timeline by a single Mojang sub-tick micro-phase (timeline.step_subtick: TileTick -> BlockEvent -> Entity/Update) using an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "timeline_id": {"type": "integer", "description": "Existing open timeline_id to advance by one sub-tick."},
                "circuit_id": {"type": "string", "description": "Workspace circuit_id (opens a temporary timeline if timeline_id is omitted)."},
                "steps": {"type": "integer", "default": 1, "description": "Number of sub-tick micro-steps to execute."},
                "actions": {"type": "array", "items": {"type": "object"}, "default": []},
                "version": {"type": "string"},
                "world_seed": {"type": "integer"},
            },
        },
    },
    {
        "name": "rs_timeline_mount_action",
        "description": "Tame, saddle, equip, mount, jump, dash or sit a horse, donkey, mule, camel or llama on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["entity_id", "action"],
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "entity_id": {"type": "integer"},
                "action": {
                    "type": "string",
                    "enum": ["tame", "try_tame", "saddle", "equip_chest", "equip_armor", "equip_carpet", "jump", "dash", "toggle_sit", "mount", "dismount"],
                },
                "power": {"type": "number", "minimum": 0, "maximum": 1, "default": 1},
                "armor": {
                    "type": "string",
                    "description": "leather_, iron_, golden_ or diamond_horse_armor for equip_armor; a wool carpet such as red_carpet for equip_carpet.",
                },
                "yaw_deg": {"type": "number", "default": 0, "description": "Minecraft yaw: 0 = south (+Z), -90 = east (+X)."},
                "passenger_id": {"type": "integer", "description": "Rider for mount / dismount."},
            },
        },
    },
    {
        "name": "rs_timeline_leash_mob",
        "description": "Lead a mob with entity holder_id or tie it to the fence at fence_pos (neither: let it go) on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["entity_id"],
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "entity_id": {"type": "integer"},
                "holder_id": {"type": "integer"},
                "fence_pos": {"type": "array", "items": {"type": "integer"}, "minItems": 3, "maxItems": 3},
            },
        },
    },
    {
        "name": "rs_timeline_pet_action",
        "description": "Make a tamed wolf or cat sit or stand, or let its owner leave or return, on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["entity_id", "action"],
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "entity_id": {"type": "integer"},
                "action": {"type": "string", "enum": ["sit", "stand", "owner_leaves", "owner_returns"]},
            },
        },
    },
    {
        "name": "rs_timeline_spawn_trader",
        "description": "Let a Wandering Trader with two llamas arrive near a bell, pos or the player on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "pos": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
            },
        },
    },
    {
        "name": "rs_enchanting_offers",
        "description": "The three offers of an enchanting table for an item and the player's XpSeed, with `bookshelves` shelves or those around the table at `pos` in workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["item"],
            "properties": {
                "item": {"type": "string"},
                "xp_seed": {"type": "integer", "default": 0},
                "bookshelves": {"type": "integer", "minimum": 0, "default": 15},
                "version": {"type": "string"},
                "circuit_id": {"type": "string"},
                "pos": {"type": "array", "items": {"type": "integer"}, "minItems": 3, "maxItems": 3},
            },
        },
    },
    {
        "name": "rs_timeline_trader_offers",
        "description": "List a Wandering Trader's offers on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["entity_id"],
            "properties": {**_TIMELINE_TARGET_SCHEMA, "entity_id": {"type": "integer"}},
        },
    },
    {
        "name": "rs_timeline_trader_trade",
        "description": "Use one Wandering Trader offer (numbered from 0) up to `times` times on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["entity_id", "offer"],
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "entity_id": {"type": "integer"},
                "offer": {"type": "integer", "minimum": 0},
                "times": {"type": "integer", "minimum": 1, "maximum": 64, "default": 1},
            },
        },
    },
    {
        "name": "rs_timeline_cast_fishing_rod",
        "description": "Cast a fishing bobber with optional Lure and Luck of the Sea on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["pos"],
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "pos": _VEC3_SCHEMA,
                "vel": _VEC3_SCHEMA,
                "lure": {"type": "integer", "minimum": 0, "maximum": 3, "default": 0},
                "luck_of_the_sea": {"type": "integer", "minimum": 0, "maximum": 3, "default": 0},
            },
        },
    },
    {
        "name": "rs_timeline_use_anvil",
        "description": "Combine, repair, enchant or rename items in an anvil with vanilla XP costs on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["pos", "left"],
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "pos": _BLOCK_POS_SCHEMA,
                "left": _WORKSHOP_ITEM_SCHEMA,
                "right": _WORKSHOP_ITEM_SCHEMA,
                "rename": {"type": "string"},
                "creative": {"type": "boolean", "default": False},
            },
        },
    },
    {
        "name": "rs_timeline_use_grindstone",
        "description": "Strip enchantments (curses stay) or combine two items in a grindstone on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["pos", "left"],
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "pos": _BLOCK_POS_SCHEMA,
                "left": _WORKSHOP_ITEM_SCHEMA,
                "right": _WORKSHOP_ITEM_SCHEMA,
            },
        },
    },
    {
        "name": "rs_timeline_name_mob",
        "description": "Use a name tag on a mob (Johnny, jeb_, Toast, Dinnerbone and Grumm included) on an open timeline_id or workspace circuit_id.",
        "inputSchema": {
            "type": "object",
            "required": ["entity_id", "name"],
            "properties": {
                **_TIMELINE_TARGET_SCHEMA,
                "entity_id": {"type": "integer"},
                "name": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_timeline_waveform",
        "description": "Record a multi-channel digital/analog logic-analyzer waveform across ticks with transitions, sub-tick phase counts, ASCII art, and optional SVG image.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "ticks": {"type": "integer", "default": 20},
                "actions": {"type": "array", "items": {"type": "object"}, "default": []},
                "ports": {"type": "array", "items": {"type": "string"}},
                "probes": {"type": "array", "items": {}},
                "include_subticks": {"type": "boolean", "default": True},
                "svg": {"type": "boolean", "default": False},
                "include_svg_text": {"type": "boolean", "default": False, "description": "Include raw SVG string inside JSON text response (default False; visual is always delivered via MCP image block)."},
                "output_path": {"type": "string"},
                "version": {"type": "string"},
                "world_seed": {"type": "integer"},
            },
        },
    },
    {
        "name": "rs_render_svg",
        "description": "Render a compact 2.5D isometric vector SVG snapshot of a workspace circuit with optional live GT stepping, sub-tick badges, and Java QC/BUD links.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "gt": {"type": "integer"},
                "actions": {"type": "array", "items": {"type": "object"}, "default": []},
                "rotation": {"type": "integer", "default": 0},
                "layer_max_y": {"type": "integer"},
                "show_subticks": {"type": "boolean", "default": False},
                "qc_links": {"type": "boolean", "default": True},
                "include_svg_text": {"type": "boolean", "default": False, "description": "Include raw SVG string inside JSON text response (default False; visual is always delivered via MCP image block)."},
                "output_path": {"type": "string"},
                "version": {"type": "string"},
                "world_seed": {"type": "integer"},
                "width": {"type": "integer", "default": 720},
                "height": {"type": "integer", "default": 460},
                "show_labels": {"type": "boolean", "default": True},
                "title": {"type": "string"},
                "projection": {"type": "string", "enum": ["iso", "top", "front", "side"], "default": "iso"},
                "light_overlay": {"type": "boolean", "default": False},
                "power_heatmap": {"type": "boolean", "default": False},
            },
        },
    },
    {
        "name": "rs_six_view",
        "description": "Render a 3x2 6-view orthographic + isometric verification sheet SVG (Top, Front, Right, Left, Iso NE, Iso SW) with optional power_heatmap and light_overlay.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "gt": {"type": "integer"},
                "actions": {"type": "array", "items": {"type": "object"}},
                "light_overlay": {"type": "boolean", "default": False},
                "power_heatmap": {"type": "boolean", "default": False},
                "qc_links": {"type": "boolean", "default": True},
                "show_subticks": {"type": "boolean", "default": False},
                "include_svg_text": {"type": "boolean", "default": False},
                "version": {"type": "string"},
                "world_seed": {"type": "integer"},
                "output_path": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_inspect_bundle",
        "description": "One-shot visual inspection: renders a 2x2 multi-angle isometric contact-sheet SVG + multi-axis ASCII slices + port/entity summary.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "gt": {"type": "integer"},
                "actions": {"type": "array", "items": {"type": "object"}},
                "angles": {"type": "array", "items": {"type": "integer"}, "default": [0, 1, 2, 3]},
                "axes": {"type": "array", "items": {"type": "string"}, "default": ["y", "x"]},
                "light_overlay": {"type": "boolean", "default": False},
                "include_svg_text": {"type": "boolean", "default": False},
                "version": {"type": "string"},
                "world_seed": {"type": "integer"},
                "output_path": {"type": "string"},
            },
        },
    },
    {
        "name": "rs_export",
        "description": "Export a workspace circuit to .mcfunction (with NBT), .litematic, .schem (v2 or schem_v3), Bedrock .mcstructure, vanilla structure .nbt, HTML viewer, vector SVG, or JSON.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "format", "output_path"],
            "properties": {
                "circuit_id": {"type": "string"},
                "format": {"type": "string", "enum": ["mcfunction", "litematic", "schem", "schem_v2", "schem_v3", "mcstructure", "nbt", "html", "report", "html_report", "svg", "json"]},
                "output_path": {"type": "string"},
                "version": {"type": "integer", "enum": [2, 3]},
                "include_nbt": {"type": "boolean", "default": True},
                "compress_fill": {"type": "boolean", "default": False},
                "data_merge": {"type": "boolean", "default": False},
            },
        },
    },
    {
        "name": "rs_decompile_circuit",
        "description": "Convert any 3D Minecraft build or redstone circuit into human-readable code (plain-English pseudocode, executable Python, JavaScript, synthesizable Verilog HDL, and grouped CircuitBuilder Python DSL) with timing and signal-flow analysis.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "version": {"type": "string", "description": "Optional Minecraft edition rules (default java_1_21)."},
                "lang": {
                    "type": "string",
                    "enum": ["all", "pseudocode", "python", "javascript", "verilog", "dsl"],
                    "default": "all",
                },
            },
        },
    },
    {
        "name": "rs_mc_verify_ground_truth",
        "description": "Headed differential ground-truth verification LIVE inside a real rendered Minecraft Java 1.21.4 client window (requires a real Minecraft Java player connected; auto-frames Spectator camera + live HUD).",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "spec"],
            "properties": {
                "circuit_id": {"type": "string"},
                "spec": {"type": "string", "description": "e.g. 'Y = A ^ B', 'S = A ^ B; C = A & B', 'Y = sub(A, B)'"},
                "player": {"type": "string", "description": "Optional headed Minecraft player username; auto-detects first real player online if omitted."},
                "host": {"type": "string", "default": "127.0.0.1"},
                "settle_ticks": {"type": "integer", "default": 20},
                "dwell_s": {"type": "number", "default": 0.55},
                "wait_timeout": {"type": "number", "default": 180.0},
                "launch_client": {"type": "boolean", "default": False},
                "use_mineflayer": {"type": "boolean", "default": False},
                "auto_start_server": {"type": "boolean", "default": True},
                "rcon_port": {"type": "integer", "default": 25575},
                "mc_port": {"type": "integer", "default": 25565},
                "rcon_password": {"type": "string", "default": "rsforge_rcon"},
            },
        },
    },
    {
        "name": "rs_spawn_entity",
        "description": "Add a Minecraft entity (any of 74 supported mobs, minecart variants, ender_pearl, wind_charge, armor_stand, boat/chest_boat, item_frame, trident, item, primed_tnt) to a workspace circuit. See rsenginemc://mechanics/entities for the full list.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id", "entity"],
            "properties": {
                "circuit_id": {"type": "string"},
                "entity": {
                    "type": "object",
                    "description": "Entity dict with 'type' (e.g. 'ender_pearl', 'wind_charge', 'mob', 'hopper_minecart'), 'pos': [x,y,z], optional 'mob', 'vel', 'items', 'axis', 'count'.",
                },
            },
        },
    },
    {
        "name": "rs_mc_deploy",
        "description": "Paste a workspace circuit directly into a live local Minecraft Java 1.21.4 server via RCON at the given world origin.",
        "inputSchema": {
            "type": "object",
            "required": ["circuit_id"],
            "properties": {
                "circuit_id": {"type": "string"},
                "origin": {"type": "array", "items": {"type": "integer"}, "default": [0, -59, 0]},
                "rcon_port": {"type": "integer", "default": 25575},
                "rcon_password": {"type": "string", "default": "rsforge_rcon"},
            },
        },
    },
]

_LEGACY_TOOL_ANNOTATIONS: Dict[str, Dict[str, bool]] = {
    "rs_load_template": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": True},
    "rs_create_circuit": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": True},
    "rs_load_schematic": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": True},
    "rs_export": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": True},
    "rs_edit_blocks": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_optimize_world_logic": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_hill_climb": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_optimize_tnt_cannon": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_timeline_step_subtick": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_timeline_mount_action": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_timeline_leash_mob": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": True},
    "rs_timeline_pet_action": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": True},
    "rs_timeline_spawn_trader": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_timeline_trader_offers": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": True},
    "rs_timeline_trader_trade": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_timeline_cast_fishing_rod": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_timeline_use_anvil": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_timeline_use_grindstone": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_timeline_name_mob": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": True},
    "rs_spawn_entity": {"readOnlyHint": False, "destructiveHint": False, "idempotentHint": False},
    "rs_mc_deploy": {"readOnlyHint": False, "destructiveHint": True, "idempotentHint": False},
}
# Tools that forward to one engine timeline method: tool name -> (engine method, its arguments)
_TIMELINE_RPC_TOOLS: Dict[str, Tuple[str, Tuple[str, ...]]] = {
    "rs_timeline_mount_action": (
        "timeline_mount_action",
        ("entity_id", "action", "power", "armor", "yaw_deg", "passenger_id"),
    ),
    "rs_timeline_leash_mob": ("timeline_leash_mob", ("entity_id", "holder_id", "fence_pos")),
    "rs_timeline_pet_action": ("timeline_pet_action", ("entity_id", "action")),
    "rs_timeline_spawn_trader": ("timeline_spawn_trader", ("pos",)),
    "rs_timeline_trader_offers": ("timeline_trader_offers", ("entity_id",)),
    "rs_timeline_trader_trade": ("timeline_trader_trade", ("entity_id", "offer", "times")),
    "rs_timeline_cast_fishing_rod": ("timeline_cast_fishing_rod", ("pos", "vel", "lure", "luck_of_the_sea")),
    "rs_timeline_use_anvil": ("timeline_use_anvil", ("pos", "left", "right", "rename", "creative")),
    "rs_timeline_use_grindstone": ("timeline_use_grindstone", ("pos", "left", "right")),
    "rs_timeline_name_mob": ("timeline_name_mob", ("entity_id", "name")),
}
for _legacy_tool in LEGACY_TOOLS:
    _legacy_tool.setdefault(
        "annotations",
        dict(
            _LEGACY_TOOL_ANNOTATIONS.get(
                _legacy_tool["name"],
                {"readOnlyHint": True, "destructiveHint": False, "idempotentHint": True},
            )
        ),
    )

# Alias preserved for backwards compatibility
TOOLS: List[Dict[str, Any]] = LEGACY_TOOLS


# =============================================================================
# 5. SANDBOXED CODE-MODE RUNTIME & ERGONOMIC `rs` NAMESPACE
# =============================================================================

_FORBIDDEN_ATTRS = frozenset(
    {
        "__subclasses__",
        "__globals__",
        "__builtins__",
        "__code__",
        "__closure__",
        "__class__",
        "__bases__",
        "__mro__",
        "__dict__",
        "__loader__",
        "__spec__",
        "__import__",
        "__reduce__",
        "__reduce_ex__",
        "__getattribute__",
        "__setattr__",
        "__delattr__",
        "gi_frame",
        "gi_code",
        "cr_frame",
        "cr_code",
        "ag_frame",
        "f_globals",
        "f_locals",
        "f_builtins",
        "f_back",
        "tb_frame",
        "format",
        "format_map",
    }
)

_FORBIDDEN_NAMES = frozenset(
    {
        "__import__",
        "eval",
        "exec",
        "compile",
        "open",
        "__builtins__",
        "getattr",
        "setattr",
        "delattr",
        "globals",
        "locals",
        "vars",
        "breakpoint",
        "input",
        "format",
    }
)


def _validate_sandbox_ast(tree: ast.AST) -> None:
    for node in ast.walk(tree):
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            raise PermissionError(
                "Imports are disabled inside sandboxed execute(); `rs`, `Circuit`, `copy`, `deepcopy`, `json`, `math`, `statistics`, `collections`, `itertools`, `re`, and `perf_counter` are pre-bound."
            )
        if isinstance(node, ast.Attribute):
            if node.attr in ("format", "format_map"):
                raise PermissionError(
                    f"String .{node.attr}() is blocked in sandboxed execute() for security; use Python f-strings (e.g. f'{{val:.2f}}') instead."
                )
            if node.attr in _FORBIDDEN_ATTRS or (node.attr.startswith("__") and node.attr.endswith("__")):
                raise PermissionError(f"Access to attribute '{node.attr}' is blocked in sandboxed execute().")
        if isinstance(node, ast.Name) and node.id in _FORBIDDEN_NAMES:
            if node.id == "format":
                raise PermissionError(
                    "Builtin 'format' is disabled in sandboxed execute(); use Python f-strings (e.g. f'{val:.2f}') instead."
                )
            raise PermissionError(f"Builtin '{node.id}' is disabled in sandboxed execute(); use rs.io.load/rs.io.export for file I/O.")


def _make_safe_builtins(stdout_buf: io.StringIO) -> Dict[str, Any]:
    def _safe_print(*args: Any, sep: str = " ", end: str = "\n", **_kw: Any) -> None:
        stdout_buf.write(sep.join(str(a) for a in args) + end)

    def _safe_type(obj: Any) -> Any:
        return type(obj)

    return {
        "abs": abs,
        "all": all,
        "any": any,
        "ascii": ascii,
        "bin": bin,
        "bool": bool,
        "bytes": bytes,
        "callable": callable,
        "chr": chr,
        "complex": complex,
        "dict": dict,
        "dir": dir,
        "divmod": divmod,
        "enumerate": enumerate,
        "filter": filter,
        "float": float,
        "frozenset": frozenset,
        "hasattr": hasattr,
        "hash": hash,
        "hex": hex,
        "int": int,
        "isinstance": isinstance,
        "issubclass": issubclass,
        "iter": iter,
        "len": len,
        "list": list,
        "map": map,
        "max": max,
        "min": min,
        "next": next,
        "object": object,
        "oct": oct,
        "ord": ord,
        "pow": pow,
        "print": _safe_print,
        "range": range,
        "repr": repr,
        "reversed": reversed,
        "round": round,
        "set": set,
        "slice": slice,
        "sorted": sorted,
        "str": str,
        "sum": sum,
        "tuple": tuple,
        "type": _safe_type,
        "zip": zip,
        "Exception": Exception,
        "ValueError": ValueError,
        "TypeError": TypeError,
        "KeyError": KeyError,
        "IndexError": IndexError,
        "RuntimeError": RuntimeError,
        "AssertionError": AssertionError,
        "ZeroDivisionError": ZeroDivisionError,
        "AttributeError": AttributeError,
        "StopIteration": StopIteration,
        "PermissionError": PermissionError,
    }


def _to_jsonable(val: Any) -> Any:
    if val is None or isinstance(val, (bool, int, float, str)):
        return val
    if isinstance(val, CircuitBuilder):
        return val.to_dict()
    if isinstance(val, Path):
        return str(val)
    if isinstance(val, dict):
        return {str(k): _to_jsonable(v) for k, v in val.items()}
    if isinstance(val, (list, tuple, set, frozenset)):
        return [_to_jsonable(x) for x in val]
    return repr(val)


def _compact_value(
    val: Any,
    max_str: int,
    max_items: int,
    depth: int = 0,
    ascii_str_limit: Optional[int] = None,
) -> Any:
    if depth > 6:
        return "<nested>"
    if isinstance(val, str):
        if len(val) > max_str:
            keep = max(16, max_str - 24)
            return val[:keep] + f"...[+{len(val) - keep} chars]"
        return val
    if isinstance(val, list):
        if len(val) > max_items:
            head = [_compact_value(x, max_str, max_items, depth + 1, ascii_str_limit) for x in val[:max_items]]
            return {"_truncated_list": len(val), "shown": max_items, "head": head}
        return [_compact_value(x, max_str, max_items, depth + 1, ascii_str_limit) for x in val]
    if isinstance(val, dict):
        items = list(val.items())
        if len(items) > max_items * 2:
            trimmed = {}
            for k, v in items[: max_items * 2]:
                str_lim = max(max_str, ascii_str_limit) if (k == "ascii" and ascii_str_limit) else max_str
                trimmed[k] = _compact_value(v, str_lim, max_items, depth + 1, ascii_str_limit)
            trimmed["_truncated_keys"] = len(items) - max_items * 2
            return trimmed
        out_d = {}
        for k, v in items:
            str_lim = max(max_str, ascii_str_limit) if (k == "ascii" and ascii_str_limit) else max_str
            out_d[k] = _compact_value(v, str_lim, max_items, depth + 1, ascii_str_limit)
        return out_d
    return val


def _has_ascii_view(val: Any, depth: int = 0) -> bool:
    if depth > 4:
        return False
    if isinstance(val, dict):
        if isinstance(val.get("ascii"), str) and "\n" in val["ascii"]:
            return True
        for v in val.values():
            if isinstance(v, (dict, list)) and _has_ascii_view(v, depth + 1):
                return True
    elif isinstance(val, list):
        for x in val[:8]:
            if isinstance(x, (dict, list)) and _has_ascii_view(x, depth + 1):
                return True
    return False


def _extract_unwrapped_ascii(val: Any, depth: int = 0) -> Optional[str]:
    if depth > 4:
        return None
    if isinstance(val, dict):
        if isinstance(val.get("ascii"), str) and "\n" in val["ascii"]:
            return val["ascii"]
        parts: List[str] = []
        for k, v in val.items():
            if isinstance(v, (dict, list)):
                sub = _extract_unwrapped_ascii(v, depth + 1)
                if sub:
                    parts.append(f"[{k}]\n{sub}" if depth == 0 else sub)
        if parts:
            return "\n\n".join(parts)
    elif isinstance(val, list):
        parts = []
        for x in val[:4]:
            if isinstance(x, (dict, list)):
                sub = _extract_unwrapped_ascii(x, depth + 1)
                if sub:
                    parts.append(sub)
        if parts:
            return "\n\n".join(parts)
    return None


def _truncate_execute_payload(payload: Dict[str, Any], max_output_chars: int) -> Tuple[Dict[str, Any], str]:
    budget = max(256, int(max_output_chars))
    if budget == 16000 and _has_ascii_view(payload.get("result")):
        # Raise default cap gently for explicit ASCII slice/waveform diagrams so they don't clip prematurely
        budget = 32000
    raw = json.dumps(payload, separators=(",", ":"))
    if len(raw) <= budget:
        return payload, raw

    trimmed = dict(payload)
    trimmed["truncated"] = True

    # 1. Trim stdout first if large
    stdout = trimmed.get("stdout", "")
    if isinstance(stdout, str) and len(stdout) > budget // 4:
        keep = max(64, budget // 5)
        trimmed["stdout"] = stdout[:keep] + f"\n...[truncated {len(stdout) - keep} chars]"
        raw = json.dumps(trimmed, separators=(",", ":"))
        if len(raw) <= budget:
            return trimmed, raw

    # 2. Progressively compact result structure (preserving clean ASCII views longer than noisy lists)
    ascii_cap = max(4000, budget // 2)
    for max_str, max_items, a_lim in (
        (2400, 32, ascii_cap),
        (800, 12, ascii_cap),
        (300, 5, max(1200, budget // 3)),
        (120, 2, 600),
    ):
        trimmed["result"] = _compact_value(
            payload.get("result"),
            max_str=max_str,
            max_items=max_items,
            ascii_str_limit=a_lim,
        )
        raw = json.dumps(trimmed, separators=(",", ":"))
        if len(raw) <= budget:
            return trimmed, raw

    # 3. Hard final preview guarantee
    preview = json.dumps(payload.get("result"), separators=(",", ":"))
    head_len = max(48, budget - 160)
    trimmed["stdout"] = trimmed.get("stdout", "")[:64]
    trimmed["result"] = {"_truncated_preview": preview[:head_len] + "..."}
    raw = json.dumps(trimmed, separators=(",", ":"))
    return trimmed, raw


class _CircuitStore(dict):
    """Persistent dict shared between Code Mode `rs.store` and legacy `self.circuits`."""

    def __init__(self, *args: Any, **kwargs: Any) -> None:
        super().__init__(*args, **kwargs)
        self._snapshots: Dict[str, List[Dict[str, Any]]] = {}

    def __setitem__(self, key: str, value: Any) -> None:
        if isinstance(value, CircuitBuilder):
            value = value.to_dict()
        super().__setitem__(str(key), value)

    def snapshot(self, id: str, label: Optional[str] = None) -> Dict[str, Any]:
        """Save a named deep-copy snapshot of stored circuit `id` for later rollback."""
        cid = str(id)
        if cid not in self:
            raise KeyError(f"Unknown circuit_id '{cid}' in rs.store.")
        hist = self._snapshots.setdefault(cid, [])
        lbl = str(label).strip() if (label is not None and str(label).strip()) else f"v{len(hist) + 1}"
        snap_data = copy.deepcopy(self[cid])
        blk_cnt = len(snap_data.get("blocks") or []) if isinstance(snap_data, dict) else 0
        entry = {
            "label": lbl,
            "timestamp": round(time.time(), 3),
            "blocks": blk_cnt,
            "data": snap_data,
        }
        hist.append(entry)
        return {
            "id": cid,
            "label": lbl,
            "blocks": blk_cnt,
            "snapshot_count": len(hist),
        }

    def rollback(self, id: str, label: str) -> Dict[str, Any]:
        """Restore stored circuit `id` from a previously saved snapshot `label` (or `'latest'`)."""
        cid = str(id)
        hist = self._snapshots.get(cid) or []
        if not hist:
            raise KeyError(f"No snapshots recorded for circuit_id '{cid}' in rs.store.")
        target_lbl = str(label)
        chosen: Optional[Dict[str, Any]] = None
        if target_lbl == "latest":
            chosen = hist[-1]
        else:
            for entry in reversed(hist):
                if entry["label"] == target_lbl:
                    chosen = entry
                    break
        if chosen is None:
            avail = [e["label"] for e in hist]
            raise KeyError(f"Unknown snapshot label '{target_lbl}' for '{cid}'; available: {avail}")
        restored = copy.deepcopy(chosen["data"])
        super().__setitem__(cid, restored)
        blk_cnt = len(restored.get("blocks") or []) if isinstance(restored, dict) else 0
        return {
            "id": cid,
            "rolled_back_to": chosen["label"],
            "blocks": blk_cnt,
        }

    def history(self, id: str) -> Dict[str, Any]:
        """Return ordered snapshot history metadata for stored circuit `id`."""
        cid = str(id)
        hist = self._snapshots.get(cid) or []
        return {
            "id": cid,
            "count": len(hist),
            "snapshots": [
                {
                    "index": idx,
                    "label": e["label"],
                    "blocks": e["blocks"],
                    "timestamp": e["timestamp"],
                }
                for idx, e in enumerate(hist)
            ],
        }

    def summary(self) -> Dict[str, Any]:
        """Return compact inventory of all circuits currently in rs.store."""
        rows: List[Dict[str, Any]] = []
        for cid in sorted(self.keys()):
            c = self[cid]
            if not isinstance(c, dict):
                rows.append({"id": cid, "type": type(c).__name__})
                continue
            rows.append(
                {
                    "id": cid,
                    "name": c.get("name", cid),
                    "version": c.get("version", "java_1_21"),
                    "blocks": len(c.get("blocks") or []),
                    "inputs": [p.get("name") for p in (c.get("inputs") or [])],
                    "outputs": [p.get("name") for p in (c.get("outputs") or [])],
                    "entities": len(c.get("entities") or []),
                    "inventories": len(c.get("inventories") or []),
                    "waterlogged": len(c.get("waterlogged") or []),
                }
            )
        return {"count": len(rows), "circuits": rows}

    def clone(self, src_key: str, dst_key: str) -> Dict[str, Any]:
        """Deep-copy a stored circuit from `src_key` to `dst_key`."""
        src = str(src_key)
        dst = str(dst_key)
        if src not in self:
            raise KeyError(f"Unknown circuit_id '{src}' in rs.store.")
        cloned = copy.deepcopy(self[src])
        if isinstance(cloned, dict):
            cloned["name"] = dst
        super().__setitem__(dst, cloned)
        return {
            "cloned_from": src,
            "cloned_to": dst,
            "blocks": len(cloned.get("blocks") or []) if isinstance(cloned, dict) else 0,
        }


class _RsTemplatesNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def list(self) -> List[Dict[str, str]]:
        return self._srv.engine.list_templates()

    def get(self, name: str) -> Dict[str, Any]:
        return self._srv.engine.get_template(str(name))


class _RsVersionsNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def list(self) -> List[Dict[str, Any]]:
        return self._srv.engine.list_versions()


def _normalize_bounds_pair(
    bounds: Any,
) -> Optional[Tuple[Tuple[int, int, int], Tuple[int, int, int]]]:
    if bounds is None:
        return None
    if isinstance(bounds, dict) and "min" in bounds and "max" in bounds:
        p0, p1 = bounds["min"], bounds["max"]
    else:
        p0, p1 = bounds[0], bounds[1]
    return (
        (int(p0[0]), int(p0[1]), int(p0[2])),
        (int(p1[0]), int(p1[1]), int(p1[2])),
    )


def _block_state_sig(blk: Optional[Dict[str, Any]]) -> Optional[Dict[str, Any]]:
    if not blk:
        return None
    return {k: v for k, v in blk.items() if k != "pos"}


def _brief_block_desc(blk: Optional[Dict[str, Any]]) -> str:
    if not blk:
        return "air"
    btype = str(blk.get("type") or "unknown")
    extras: List[str] = []
    for k in ("facing", "delay", "mode", "power", "output", "signal", "lit", "powered", "extended", "open", "locked", "honey_level", "shape", "kind", "waterlogged"):
        if k in blk and blk[k] not in (None, ""):
            extras.append(f"{k}={blk[k]}")
    if extras:
        return f"{btype}({', '.join(extras)})"
    return btype


def _collect_returned_ints(val: Any, out: set, depth: int = 0) -> None:
    if depth > 8:
        return
    if isinstance(val, int) and not isinstance(val, bool):
        out.add(val)
    elif isinstance(val, dict):
        for v in val.values():
            _collect_returned_ints(v, out, depth + 1)
    elif isinstance(val, (list, tuple, set, frozenset)):
        for x in val:
            _collect_returned_ints(x, out, depth + 1)


def _extract_mcp_image_svgs(val: Any, attachments: List[Dict[str, Any]], depth: int = 0) -> Any:
    if depth > 8:
        return val
    if isinstance(val, dict):
        if isinstance(val.get("_mcp_image_svg"), str) and val["_mcp_image_svg"].strip():
            svg_str = val["_mcp_image_svg"]
            svg_bytes = len(svg_str.encode("utf-8"))
            title = val.get("title")
            attachments.append({"svg": svg_str, "title": str(title) if title is not None else None, "svg_bytes": svg_bytes})
            cleaned: Dict[str, Any] = {}
            for k, v in val.items():
                if k == "_mcp_image_svg":
                    cleaned["image_attached"] = True
                    cleaned["svg_bytes"] = svg_bytes
                else:
                    cleaned[k] = _extract_mcp_image_svgs(v, attachments, depth + 1)
            return cleaned
        return {k: _extract_mcp_image_svgs(v, attachments, depth + 1) for k, v in val.items()}
    if isinstance(val, list):
        return [_extract_mcp_image_svgs(x, attachments, depth + 1) for x in val]
    return val


_NS_CLASS_TO_PREFIX: Dict[str, str] = {
    "_RsTemplatesNs": "templates.",
    "_RsVersionsNs": "versions.",
    "_RsCircuitNs": "circuit.",
    "_RsSimNs": "sim.",
    "_RsVizNs": "viz.",
    "_RsVerifyNs": "verify.",
    "_RsTrialsNs": "trials.",
    "_RsWorldNs": "world.",
    "_RsOptimizeNs": "optimize.",
    "_RsTimelineNs": "timeline.",
    "_RsJitNs": "jit.",
    "_RsBenchNs": "bench.",
    "_RsIoNs": "io.",
    "_RsMcNs": "mc.",
    "_RsApiRoot": "",
}


def _entity_state_sig(entities: Any) -> List[Tuple[str, str, float, float, float, int]]:
    """Canonical sortable signature of all live entities (catches stalls/position & item count diffs)."""
    out: List[Tuple[str, str, float, float, float, int]] = []
    for e in entities or []:
        if not isinstance(e, dict):
            continue
        etype = str(e.get("type") or "")
        sub = str(e.get("mob") or e.get("item") or e.get("block") or "")
        pos = e.get("pos") or [0.0, 0.0, 0.0]
        px = round(float(pos[0]), 2) if len(pos) > 0 else 0.0
        py = round(float(pos[1]), 2) if len(pos) > 1 else 0.0
        pz = round(float(pos[2]), 2) if len(pos) > 2 else 0.0
        inv_total = 0
        if "count" in e and e["count"] is not None:
            try:
                inv_total += int(e["count"])
            except Exception:
                pass
        if isinstance(e.get("items"), list):
            for it in e["items"]:
                if isinstance(it, dict):
                    inv_total += int(it.get("count", 0))
        inv_obj = e.get("inventory")
        if isinstance(inv_obj, dict):
            if "total_items" in inv_obj and inv_obj["total_items"] is not None:
                inv_total += int(inv_obj["total_items"])
            elif isinstance(inv_obj.get("slots"), list):
                for s in inv_obj["slots"]:
                    if isinstance(s, dict):
                        inv_total += int(s.get("count", 0))
        out.append((etype, sub, px, py, pz, inv_total))
    out.sort()
    return out


def _inventory_state_sig(inventories: Any) -> Dict[Tuple[int, int, int], List[Tuple[int, str, int]]]:
    """Canonical coordinate -> sorted non-empty slot tuples map for container inventory diffing."""
    out: Dict[Tuple[int, int, int], List[Tuple[int, str, int]]] = {}
    for inv in inventories or []:
        if not isinstance(inv, dict):
            continue
        pos = inv.get("pos")
        if not pos or len(pos) < 3:
            continue
        pt = (int(pos[0]), int(pos[1]), int(pos[2]))
        slots: List[Tuple[int, str, int]] = []
        for idx, s in enumerate(inv.get("slots") or []):
            if not isinstance(s, dict):
                continue
            cnt = int(s.get("count", 0))
            if cnt > 0:
                slots.append((int(s.get("slot", idx)), str(s.get("item") or ""), cnt))
        slots.sort()
        out[pt] = slots
    return out


def _format_recovery_hint(
    exc: BaseException,
    code: Optional[str],
    tb_obj: Any,
    srv: "RedstoneMcpServer",
) -> Dict[str, Any]:
    """Extract failing `<rs-execute>` line + actionable recovery hints & fuzzy catalog suggestions."""
    line_no: Optional[int] = None
    src_line: Optional[str] = None
    if isinstance(exc, SyntaxError) and getattr(exc, "lineno", None):
        line_no = int(exc.lineno)  # type: ignore[arg-type]
        if code:
            lines = code.splitlines()
            if 1 <= line_no <= len(lines):
                src_line = lines[line_no - 1].strip()
    elif tb_obj is not None:
        frames = traceback.extract_tb(tb_obj)
        for fr in reversed(frames):
            if fr.filename == "<rs-execute>":
                line_no = int(fr.lineno) if fr.lineno is not None else None
                if code and line_no is not None:
                    lines = code.splitlines()
                    if 1 <= line_no <= len(lines):
                        src_line = lines[line_no - 1].strip()
                break

    msg = str(exc)
    hint: Optional[str] = None
    suggestions: List[str] = []
    all_catalog_names = sorted(_CATALOG_BY_NAME.keys())

    if isinstance(exc, AttributeError):
        m = re.search(r"'([^']+)' object has no attribute '([^']+)'", msg)
        if m:
            cls_name, missing_attr = m.group(1), m.group(2)
            ns_prefix = _NS_CLASS_TO_PREFIX.get(cls_name)
            candidates: List[str] = []
            if ns_prefix is not None:
                if ns_prefix:
                    ns_methods = [n for n in all_catalog_names if n.startswith(ns_prefix)]
                    short_map = {n[len(ns_prefix) :]: n for n in ns_methods}
                    close_short = difflib.get_close_matches(missing_attr, list(short_map.keys()), n=4, cutoff=0.35)
                    candidates.extend(short_map[s] for s in close_short)
                    # Substring match fallback within namespace
                    for sm, full in short_map.items():
                        if missing_attr.lower() in sm.lower() and full not in candidates:
                            candidates.append(full)
                else:
                    # Missing namespace/attr on rs root
                    ns_list = sorted(NAMESPACE_DOCS.keys())
                    close_ns = difflib.get_close_matches(missing_attr, ns_list, n=4, cutoff=0.35)
                    candidates.extend(close_ns)
            # Also search across the entire catalog by full or method name
            close_all = difflib.get_close_matches(
                f"{ns_prefix or ''}{missing_attr}", all_catalog_names, n=5, cutoff=0.45
            )
            for c_name in close_all:
                if c_name not in candidates:
                    candidates.append(c_name)
            if not candidates:
                for full in all_catalog_names:
                    short = full.split(".")[-1]
                    if missing_attr.lower() in short.lower() or short.lower() in missing_attr.lower():
                        candidates.append(full)
            suggestions = candidates[:5]
            if suggestions:
                top = suggestions[0]
                sig = _CATALOG_BY_NAME[top]["signature"] if top in _CATALOG_BY_NAME else f"rs.{top}"
                hint = f"Did you mean `rs.{top}`? Signature: {sig}"
            elif ns_prefix:
                ns_avail = [n for n in all_catalog_names if n.startswith(ns_prefix)]
                suggestions = ns_avail[:5]
                hint = f"Available methods on `rs.{ns_prefix[:-1]}`: {', '.join(ns_avail)}."

    elif isinstance(exc, TypeError):
        called_method: Optional[str] = None
        if src_line:
            mc = re.search(r"\brs\.([A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?)\s*\(", src_line)
            if mc:
                called_method = mc.group(1)
        if not called_method:
            mt = re.search(r"([A-Za-z_]\w*)\(\)\s+(?:got|missing|takes)", msg)
            if mt:
                m_short = mt.group(1)
                for cname in all_catalog_names:
                    if cname.endswith("." + m_short):
                        called_method = cname
                        break
        if called_method:
            resolved_name = _ALIAS_MAP.get(called_method, called_method)
            if resolved_name in _CATALOG_BY_NAME:
                item = _CATALOG_BY_NAME[resolved_name]
                suggestions = [resolved_name]
                hint = f"Signature for `rs.{resolved_name}`: {item['signature']}"
            else:
                close = difflib.get_close_matches(called_method, all_catalog_names, n=4, cutoff=0.4)
                if close:
                    suggestions = close
                    top = close[0]
                    hint = f"Check signature for `rs.{top}`: {_CATALOG_BY_NAME[top]['signature']}"

    elif isinstance(exc, FileNotFoundError) or (
        isinstance(exc, OSError) and getattr(exc, "errno", None) == errno.ENOENT
    ):
        missing_path = getattr(exc, "filename", None)
        if not missing_path:
            mp = re.search(r"not found:\s*(.+)$", msg, flags=re.IGNORECASE)
            if mp:
                missing_path = mp.group(1).strip().strip("'\"")
        close_files: List[str] = []
        if missing_path:
            try:
                p_obj = Path(str(missing_path))
                if p_obj.parent.exists() and p_obj.parent.is_dir():
                    siblings = sorted(entry.name for entry in p_obj.parent.iterdir() if entry.is_file())
                    close_files = difflib.get_close_matches(p_obj.name, siblings, n=4, cutoff=0.35)
                    if not close_files:
                        schem_sibs = [
                            s
                            for s in siblings
                            if Path(s).suffix.lower() in (".litematic", ".schem", ".schematic", ".mcstructure", ".nbt", ".json")
                        ]
                        close_files = schem_sibs[:4]
            except Exception:
                pass
        suggestions = close_files[:5]
        path_disp = f" '{missing_path}'" if missing_path else ""
        hint = (
            f"File not found:{path_disp}. Verify the file path exists, use `rs.io.inspect(path)` to check "
            "`.litematic`/`.schem`/`.nbt`/`.json` headers, or use `rs.templates.list()` for built-in templates."
        )
        if close_files:
            hint += f" Nearby matching files: {close_files}."

    elif isinstance(exc, (ValueError, KeyError, RuntimeError)):
        mk = re.search(r"Unknown circuit_id '([^']+)'", msg)
        mv = re.search(r"(?:Invalid|Unknown|Unsupported)\s+version\s+'([^']+)'", msg, flags=re.IGNORECASE)
        md = re.search(
            r"Invalid\s+(facing|attached|dir|wall side|fence side)\s+'([^']+)'",
            msg,
            flags=re.IGNORECASE,
        )
        mb = re.search(r"Invalid\s+block\s+type\s+'([^']*)'", msg, flags=re.IGNORECASE)
        mm = re.search(r"Invalid\s+comparator\s+mode\s+'([^']*)'", msg, flags=re.IGNORECASE)
        mr = re.search(r"Invalid\s+mirror\s+axis\s+'([^']*)'", msg, flags=re.IGNORECASE)
        if mk:
            missing_cid = mk.group(1)
            store_keys = sorted(srv.circuits.keys())
            tpl_names = srv._template_names()
            if missing_cid in tpl_names:
                suggestions = [f"rs.templates.get('{missing_cid}')"]
                hint = (
                    f"'{missing_cid}' is a built-in template not yet loaded into rs.store "
                    f"(current store_keys={store_keys}). Load it with "
                    f"`rs.store['{missing_cid}'] = rs.templates.get('{missing_cid}')` "
                    f"or pass `rs.templates.get('{missing_cid}')` directly."
                )
            else:
                close_store = difflib.get_close_matches(missing_cid, store_keys, n=3, cutoff=0.4)
                close_tpls = difflib.get_close_matches(missing_cid, sorted(tpl_names), n=3, cutoff=0.4)
                suggestions = close_store + [f"template:{t}" for t in close_tpls]
                hint = f"Unknown circuit_id '{missing_cid}'. Current rs.store keys: {store_keys}."
                if close_tpls:
                    hint += f" Similar built-in templates: {close_tpls} (load via rs.templates.get(...))."
        elif mv:
            bad_ver = mv.group(1)
            norm_bad = bad_ver.strip().lower().replace("-", "_").replace(".", "_")
            close_v = difflib.get_close_matches(norm_bad, list(_VALID_VERSION_PROFILES), n=4, cutoff=0.35)
            if not close_v:
                close_alias = difflib.get_close_matches(norm_bad, list(_VERSION_ALIAS_TO_CANONICAL.keys()), n=4, cutoff=0.35)
                for a in close_alias:
                    canon = _VERSION_ALIAS_TO_CANONICAL[a]
                    if canon not in close_v:
                        close_v.append(canon)
            suggestions = close_v[:4] if close_v else ["java_1_21_4", "java_26_1", "bedrock_1_21"]
            closest_str = f" Closest match: '{suggestions[0]}'." if suggestions else ""
            hint = (
                f"Invalid version '{bad_ver}'.{closest_str} "
                f"All 12 valid version profiles: {', '.join(_VALID_VERSION_PROFILES)}."
            )
        elif md:
            field_name, bad_dir = md.group(1).lower(), md.group(2)
            valid_dirs = ["north", "south", "east", "west", "up", "down"]
            close_d = difflib.get_close_matches(bad_dir.lower(), valid_dirs, n=3, cutoff=0.3)
            suggestions = close_d if close_d else valid_dirs[:4]
            hint = (
                f"Invalid {field_name} '{bad_dir}'. Use cardinal directions: north, south, east, west "
                "(plus up, down for 6-way components like pistons/observers/droppers/barrels/shulker_boxes)."
            )
            if close_d:
                hint = f"Did you mean '{close_d[0]}'? " + hint
        elif mb:
            bad_blk = mb.group(1)
            common_blks = [
                "stone", "smooth_stone", "cobblestone", "oak_planks", "glass", "glowstone",
                "obsidian", "redstone_block", "slime_block", "honey_block", "blue_ice", "tnt",
                "water", "lava", "sand", "gravel", "barrel", "chest", "hopper", "dropper",
                "dispenser", "crafter", "lectern", "shulker_box", "oak_stairs", "smooth_stone_slab",
            ]
            clean_q = bad_blk.strip().lower().replace(" ", "_").replace("-", "_")
            close_b = difflib.get_close_matches(clean_q, common_blks, n=4, cutoff=0.35)
            suggestions = close_b
            hint = (
                f"Invalid DSL block type '{bad_blk}'. Use snake_case Minecraft block IDs without spaces "
                "(e.g. 'smooth_stone', 'oak_planks', 'redstone_block')."
            )
            if close_b:
                hint += f" Did you mean: {', '.join(close_b)}?"
        elif mm:
            suggestions = ["compare", "subtract"]
            hint = f"Invalid comparator mode '{mm.group(1)}'. Expected 'compare' or 'subtract'."
        elif mr:
            suggestions = ["x", "y", "z", "xz"]
            hint = f"Invalid mirror axis '{mr.group(1)}'. Expected None or a combination of 'x', 'y', 'z'."
        elif "rotate_y" in msg:
            suggestions = ["0", "90", "180", "270"]
            hint = "rotate_y must be a multiple of 90 degrees: 0, 90, 180, or 270."
        elif "invalid rail" in msg.lower():
            suggestions = ["east_west", "north_south", "ascending_north", "ascending_south", "ascending_east", "ascending_west"]
            hint = "Invalid rail kind or shape. Kinds: normal, powered, activator, detector; shapes: east_west, north_south, ascending_*, north_east, etc."

    out: Dict[str, Any] = {}
    if line_no is not None:
        out["line"] = line_no
    if src_line:
        out["source_line"] = src_line
    if hint:
        out["hint"] = hint
    if suggestions:
        out["suggestions"] = suggestions
    return out


_VERSION_RULE_DESCRIPTIONS: Dict[str, str] = {
    "quasi_connectivity": "Java quasi-connectivity (BUD powering pistons/droppers/dispensers from 1 block above)",
    "qc": "Java quasi-connectivity (BUD powering pistons/droppers/dispensers from 1 block above)",
    "sticky_piston_spit": "Java 1-tick sticky piston block spitting (2-gt pulse drops block; Bedrock retracts it)",
    "piston_spit_block": "Java 1-tick sticky piston block spitting (0-tick/2-gt T-flip-flop pulse drops block)",
    "spit_block": "Java 1-tick sticky piston block spitting (0-tick/2-gt T-flip-flop pulse drops block)",
    "bedrock_random_order": "Bedrock randomized simultaneous piston/component update order",
    "random_update_order": "Bedrock randomized simultaneous piston/component update order",
    "copper_bulb_1gt": "Copper Bulb 1-game-tick toggle delay (1.21+)",
    "copper_bulb_cuts_wire": "Bedrock Copper Bulb cuts redstone dust wire connections",
    "dust_redirects_into_pistons": "Bedrock redstone dust auto-redirects into adjacent pistons",
    "glass_blocks_downward_dust": "Java glass/slabs block downward redstone dust signal transmission",
    "honey_is_conductor": "Bedrock Honey Block conducts redstone power as opaque block",
    "soft_inversion_piston_torch": "Bedrock soft-inversion piston-torch behavior",
    "comparator_side_redstone_block": "Java comparator reads Redstone Block on side input",
    "comparator_through_solid_override_15": "Java comparator reading container through solid block overridden by power 15",
    "movable_tile_entities": "Bedrock / Carpet movable block entities (pistons push chests/hoppers/dispensers)",
    "movable_block_entities": "Bedrock / Carpet movable block entities (pistons push chests/hoppers/dispensers)",
    "update_order": "Edition-specific redstone update ordering",
    "ender_pearl_loads_chunks": "Java 1.21.2+ Ender Pearl 3x3 chunk ticket loading",
    "nether_portal_loads_chunks": "Java Nether Portal 3x3 chunk ticket loading",
    "has_shelf_and_copper_golem": "Java 26.1 Copper Age Shelf + Copper Golem mechanics",
    "hostile_spawn_block_light_limit": "Hostile mob spawn block-light threshold (0 in 1.18+ vs 7 in <=1.16)",
    "water_light_opacity": "Water skylight attenuation per block (1 in 1.13+ vs 3 in <=1.11)",
    "minecart_improvements": "Java 1.21 experimental Minecart Improvements velocity/slope physics",
}


_REDSTONE_COMPONENT_TYPES = frozenset(
    {
        "dust",
        "torch",
        "repeater",
        "comparator",
        "observer",
        "piston",
        "sticky_piston",
        "piston_head",
        "moving_piston",
        "lamp",
        "copper_bulb",
        "lever",
        "button",
        "hopper",
        "dropper",
        "dispenser",
        "container",
        "barrel",
        "chest",
        "trapped_chest",
        "copper_chest",
        "furnace",
        "blast_furnace",
        "smoker",
        "lectern",
        "composter",
        "cauldron",
        "crafter",
        "shulker_box",
        "shelf",
        "rail",
        "note_block",
        "target",
        "redstone_block",
        "slime",
        "honey",
        "trapdoor",
        "iron_door",
        "oak_door",
        "oak_fence_gate",
        "sculk_sensor",
        "calibrated_sculk_sensor",
        "daylight_detector",
        "tripwire",
        "oak_pressure_plate",
        "stone_pressure_plate",
        "light_weighted_pressure_plate",
        "heavy_weighted_pressure_plate",
        "tnt",
        "lightning_rod",
    }
)

_LINT_POWER_SOURCES = frozenset(
    {
        "dust",
        "torch",
        "repeater",
        "comparator",
        "lever",
        "button",
        "redstone_block",
        "observer",
        "target",
        "daylight_detector",
        "sculk_sensor",
        "calibrated_sculk_sensor",
        "oak_pressure_plate",
        "stone_pressure_plate",
        "light_weighted_pressure_plate",
        "heavy_weighted_pressure_plate",
    }
)

_LINT_WASH_AWAY_TYPES = frozenset(
    {
        "dust",
        "torch",
        "repeater",
        "comparator",
        "button",
        "lever",
        "oak_pressure_plate",
        "stone_pressure_plate",
        "light_weighted_pressure_plate",
        "heavy_weighted_pressure_plate",
        "tripwire",
    }
)

_LINT_NON_WATERLOGGABLE_TYPES = frozenset(
    {
        "solid",
        "stone",
        "smooth_stone",
        "cobblestone",
        "deepslate",
        "dirt",
        "grass_block",
        "oak_planks",
        "glass",
        "glowstone",
        "obsidian",
        "redstone_block",
        "slime",
        "honey",
        "dust",
        "torch",
        "repeater",
        "comparator",
        "observer",
        "piston",
        "sticky_piston",
        "lamp",
        "copper_bulb",
        "lever",
        "button",
        "tnt",
        "sand",
        "gravel",
        "water",
        "lava",
        "barrel",
        "furnace",
        "blast_furnace",
        "smoker",
        "crafter",
        "dropper",
        "dispenser",
        "hopper",
        "target",
        "note_block",
    }
)

_LINT_CONTAINER_TYPES = frozenset(
    {
        "container",
        "barrel",
        "chest",
        "trapped_chest",
        "copper_chest",
        "furnace",
        "blast_furnace",
        "smoker",
        "lectern",
        "crafter",
        "shulker_box",
        "shelf",
        "hopper",
        "dropper",
        "dispenser",
    }
)

_DIR_OFFSET = {
    "north": (0, 0, -1),
    "south": (0, 0, 1),
    "east": (1, 0, 0),
    "west": (-1, 0, 0),
    "up": (0, 1, 0),
    "down": (0, -1, 0),
}


class _RsCircuitNs:
    """Direct 3D circuit editing, static lint auditing, geometric transforms, and compact stats."""

    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def patch_blocks(
        self,
        circuit: Any,
        edits: Sequence[Dict[str, Any]],
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        updated, diff = patch_circuit_blocks(c, edits)
        if save_as:
            updated["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = updated
        added = diff["added"]
        modified = diff["modified"]
        removed = diff["removed"]
        return {
            "circuit": updated,
            "saved_as": str(save_as) if save_as else None,
            "block_count": len(updated.get("blocks") or []),
            "counts": {
                "added": len(added),
                "modified": len(modified),
                "removed": len(removed),
            },
            "added": added,
            "modified": modified,
            "removed": removed,
            "summary": (
                f"+{len(added)} added, ~{len(modified)} modified, -{len(removed)} removed "
                f"(total={len(updated.get('blocks') or [])} blocks)"
            ),
        }

    def transform(
        self,
        circuit: Any,
        rotate_y: int = 0,
        mirror: Optional[str] = None,
        translate: Tuple[int, int, int] = (0, 0, 0),
        crop_bounds: Optional[Any] = None,
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        t_vec = (int(translate[0]), int(translate[1]), int(translate[2]))
        transformed = transform_circuit_dict(
            c,
            rotate_y=int(rotate_y),
            mirror=mirror,
            translate=t_vec,
            crop_bounds=crop_bounds,
        )
        if save_as:
            transformed["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = transformed
        blocks = transformed.get("blocks") or []
        if blocks:
            xs = [int(b["pos"][0]) for b in blocks]
            ys = [int(b["pos"][1]) for b in blocks]
            zs = [int(b["pos"][2]) for b in blocks]
            bmin = [min(xs), min(ys), min(zs)]
            bmax = [max(xs), max(ys), max(zs)]
            bsize = [bmax[0] - bmin[0] + 1, bmax[1] - bmin[1] + 1, bmax[2] - bmin[2] + 1]
        else:
            bmin, bmax, bsize = [0, 0, 0], [0, 0, 0], [0, 0, 0]
        return {
            "circuit": transformed,
            "saved_as": str(save_as) if save_as else None,
            "transform": {
                "rotate_y": int(rotate_y),
                "mirror": mirror,
                "translate": list(t_vec),
                "crop_bounds": crop_bounds,
            },
            "block_count": len(blocks),
            "bounds": {"min": bmin, "max": bmax, "size": bsize},
        }

    def stats(self, circuit: Any) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        blocks = c.get("blocks") or []
        palette: Dict[str, int] = {}
        comp_count = 0
        wl_set: set = {
            (int(p[0]), int(p[1]), int(p[2]))
            for p in (c.get("waterlogged") or [])
            if p and len(p) >= 3
        }
        xs: List[int] = []
        ys: List[int] = []
        zs: List[int] = []
        for b in blocks:
            pos = b.get("pos")
            if pos and len(pos) >= 3:
                px, py, pz = int(pos[0]), int(pos[1]), int(pos[2])
                xs.append(px)
                ys.append(py)
                zs.append(pz)
                if b.get("waterlogged") is True or (
                    isinstance(b.get("props"), dict) and str(b["props"].get("waterlogged", "")).lower() == "true"
                ):
                    wl_set.add((px, py, pz))
            bt = str(b.get("type") or "unknown")
            key = str(b.get("_mc_id") or (b.get("kind") if bt == "container" else bt))
            palette[key] = palette.get(key, 0) + 1
            if bt in _REDSTONE_COMPONENT_TYPES or key in _REDSTONE_COMPONENT_TYPES:
                comp_count += 1

        if xs:
            bmin = [min(xs), min(ys), min(zs)]
            bmax = [max(xs), max(ys), max(zs)]
            bsize = [bmax[0] - bmin[0] + 1, bmax[1] - bmin[1] + 1, bmax[2] - bmin[2] + 1]
            vol = bsize[0] * bsize[1] * bsize[2]
        else:
            bmin, bmax, bsize, vol = [0, 0, 0], [0, 0, 0], [0, 0, 0], 0

        ent_hist: Dict[str, int] = {}
        ents = c.get("entities") or []
        for e in ents:
            if isinstance(e, dict):
                ek = str(e.get("mob") if e.get("type") == "mob" else e.get("type") or "unknown")
                ent_hist[ek] = ent_hist.get(ek, 0) + 1

        invs = c.get("inventories") or []
        total_items = 0
        for inv in invs:
            if isinstance(inv, dict):
                for s in inv.get("slots") or []:
                    if isinstance(s, dict):
                        total_items += int(s.get("count", 0))

        in_ports = c.get("inputs") or []
        out_ports = c.get("outputs") or []
        return {
            "name": str(c.get("name") or "circuit"),
            "version": str(c.get("version") or "java_1_21_4"),
            "world_time": c.get("world_time"),
            "has_environment": isinstance(c.get("environment"), dict),
            "block_count": len(blocks),
            "volume": vol,
            "bounds": {"min": bmin, "max": bmax, "size": bsize},
            "unique_block_types": len(palette),
            "palette": dict(sorted(palette.items(), key=lambda kv: (-kv[1], kv[0]))),
            "component_count": comp_count,
            "ports": {
                "inputs": len(in_ports),
                "outputs": len(out_ports),
                "input_names": [str(p.get("name", "")) for p in in_ports if isinstance(p, dict)],
                "output_names": [str(p.get("name", "")) for p in out_ports if isinstance(p, dict)],
            },
            "entity_count": len(ents),
            "entity_types": dict(sorted(ent_hist.items(), key=lambda kv: (-kv[1], kv[0]))),
            "inventory_count": len(invs),
            "total_stored_items": total_items,
            "waterlogged_count": len(wl_set),
        }

    def lint(self, circuit: Any, version: str = "java_1_21_4") -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        eff_ver = _validate_version_id(version) if version is not None else _validate_version_id(c.get("version") or "java_1_21_4")
        assert eff_ver is not None

        # 1. Native Rust Engine DRC
        drc_rep = self._srv.engine.drc(c, version=eff_ver)
        errors: List[Dict[str, Any]] = []
        warnings: List[Dict[str, Any]] = []
        for iss in drc_rep.get("issues") or []:
            if not isinstance(iss, dict):
                continue
            entry = {
                "source": "drc",
                "code": str(iss.get("code") or "drc_issue"),
                "pos": iss.get("pos"),
                "message": str(iss.get("message") or iss),
            }
            if str(iss.get("severity") or "error").lower() == "error":
                errors.append(entry)
            else:
                warnings.append(entry)

        blocks = c.get("blocks") or []
        bmap: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
        wl_set: set = {
            (int(p[0]), int(p[1]), int(p[2]))
            for p in (c.get("waterlogged") or [])
            if p and len(p) >= 3
        }
        for b in blocks:
            pos = b.get("pos")
            if not pos or len(pos) < 3:
                continue
            pt = (int(pos[0]), int(pos[1]), int(pos[2]))
            bmap[pt] = b
            if b.get("waterlogged") is True or (
                isinstance(b.get("props"), dict) and str(b["props"].get("waterlogged", "")).lower() == "true"
            ):
                wl_set.add(pt)

        # 2. Disconnected / Missing / Duplicate Ports
        disconnected_ports: List[Dict[str, Any]] = []
        for direction, plist in (("input", c.get("inputs") or []), ("output", c.get("outputs") or [])):
            seen_names: set = set()
            for port in plist:
                if not isinstance(port, dict):
                    continue
                pname = str(port.get("name") or "")
                if pname in seen_names:
                    warnings.append(
                        {
                            "source": "ports",
                            "code": "duplicate_port_name",
                            "pos": port.get("pos"),
                            "message": f"Duplicate {direction} port name '{pname}'.",
                        }
                    )
                seen_names.add(pname)
                pos = port.get("pos")
                if not pos or len(pos) < 3:
                    continue
                pt = (int(pos[0]), int(pos[1]), int(pos[2]))
                if pt not in bmap:
                    issue = {
                        "source": "ports",
                        "code": "missing_port_block",
                        "port": pname,
                        "direction": direction,
                        "pos": [pt[0], pt[1], pt[2]],
                        "message": f"{direction.title()} port '{pname}' at {list(pt)} has no block at that coordinate.",
                    }
                    errors.append(issue)
                    disconnected_ports.append(issue)
                    continue
                # Check if any other active redstone block exists within Manhattan distance <= 2
                connected = False
                for dx in range(-2, 3):
                    rem1 = 2 - abs(dx)
                    for dy in range(-rem1, rem1 + 1):
                        rem2 = rem1 - abs(dy)
                        for dz in range(-rem2, rem2 + 1):
                            if dx == 0 and dy == 0 and dz == 0:
                                continue
                            nb = bmap.get((pt[0] + dx, pt[1] + dy, pt[2] + dz))
                            if nb is None:
                                continue
                            nt = str(nb.get("type") or "")
                            if nt in _REDSTONE_COMPONENT_TYPES:
                                connected = True
                                break
                        if connected:
                            break
                    if connected:
                        break
                if not connected and len(bmap) > 1:
                    issue = {
                        "source": "ports",
                        "code": "disconnected_port",
                        "port": pname,
                        "direction": direction,
                        "pos": [pt[0], pt[1], pt[2]],
                        "message": f"{direction.title()} port '{pname}' at {list(pt)} appears disconnected (no active redstone blocks within 2 blocks).",
                    }
                    warnings.append(issue)
                    disconnected_ports.append(issue)

        # 3. Fluid & Waterlog Leak Checks
        fluid_risks: List[Dict[str, Any]] = []
        horiz_offsets = ((1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1))
        for pt, blk in sorted(bmap.items()):
            bt = str(blk.get("type") or "")
            if bt in ("water", "lava"):
                # Wash-away check against horizontal & below redstone neighbors
                for dx, dy, dz in horiz_offsets + ((0, -1, 0),):
                    npt = (pt[0] + dx, pt[1] + dy, pt[2] + dz)
                    nb = bmap.get(npt)
                    if nb is not None and str(nb.get("type") or "") in _LINT_WASH_AWAY_TYPES:
                        risk = {
                            "source": "fluid",
                            "code": "fluid_washaway_risk",
                            "pos": [pt[0], pt[1], pt[2]],
                            "target_pos": [npt[0], npt[1], npt[2]],
                            "message": f"{bt} at {list(pt)} is adjacent to delicate redstone component '{nb.get('type')}' at {list(npt)} and may wash it away.",
                        }
                        fluid_risks.append(risk)
                        warnings.append(risk)
                # Open floor leak directly underneath fluid
                below = (pt[0], pt[1] - 1, pt[2])
                if below not in bmap:
                    risk = {
                        "source": "fluid",
                        "code": "uncontained_fluid_leak",
                        "pos": [pt[0], pt[1], pt[2]],
                        "message": f"{bt} at {list(pt)} has open air directly below at {list(below)} and will spill downward.",
                    }
                    fluid_risks.append(risk)
                    warnings.append(risk)
                else:
                    # Horizontal spill over edge (air side neighbor with air underneath)
                    for dx, dy, dz in horiz_offsets:
                        side = (pt[0] + dx, pt[1], pt[2] + dz)
                        side_below = (pt[0] + dx, pt[1] - 1, pt[2] + dz)
                        if side not in bmap and side_below not in bmap:
                            risk = {
                                "source": "fluid",
                                "code": "uncontained_fluid_leak",
                                "pos": [pt[0], pt[1], pt[2]],
                                "message": f"{bt} at {list(pt)} has an uncontained open edge toward {list(side)}.",
                            }
                            fluid_risks.append(risk)
                            warnings.append(risk)
                            break

        for pt in sorted(wl_set):
            blk = bmap.get(pt)
            bt = str(blk.get("type") or "") if blk else ""
            if blk is None or bt in _LINT_NON_WATERLOGGABLE_TYPES:
                risk = {
                    "source": "fluid",
                    "code": "invalid_waterlog_block",
                    "pos": [pt[0], pt[1], pt[2]],
                    "message": f"Waterlogged coordinate {list(pt)} holds '{bt or 'air'}' which cannot be waterlogged in vanilla Minecraft.",
                }
                fluid_risks.append(risk)
                warnings.append(risk)
            for dx, dy, dz in horiz_offsets + ((0, -1, 0),):
                npt = (pt[0] + dx, pt[1] + dy, pt[2] + dz)
                nb = bmap.get(npt)
                if nb is not None and str(nb.get("type") or "") in _LINT_WASH_AWAY_TYPES:
                    risk = {
                        "source": "fluid",
                        "code": "waterlog_washaway_risk",
                        "pos": [pt[0], pt[1], pt[2]],
                        "target_pos": [npt[0], npt[1], npt[2]],
                        "message": f"Waterlogged block at {list(pt)} can leak water onto '{nb.get('type')}' at {list(npt)}.",
                    }
                    fluid_risks.append(risk)
                    warnings.append(risk)

        # 4. Java / Bedrock Portability & Version-Gated Warnings
        portability_warnings: List[Dict[str, Any]] = []
        seen_port_keys: set = set()

        def _add_port_warn(code: str, pos: Optional[List[int]], message: str) -> None:
            dedup = (code, tuple(pos) if pos else None)
            if dedup not in seen_port_keys:
                seen_port_keys.add(dedup)
                portability_warnings.append({"source": "portability", "code": code, "pos": pos, "message": message})

        ver_rules: Dict[str, Any] = {}
        try:
            for vm in self._srv.engine.list_versions():
                if str(vm.get("version") or "") == eff_ver:
                    ver_rules = vm
                    break
        except Exception:
            pass

        qc_check_offsets = ((0, 1, 0), (1, 1, 0), (-1, 1, 0), (0, 1, 1), (0, 1, -1), (0, 2, 0))
        six_offsets = ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))
        for pt, blk in sorted(bmap.items()):
            bt = str(blk.get("type") or "").lower()
            ck = str(blk.get("kind") or "").lower() if bt == "container" else bt
            pos_list = [pt[0], pt[1], pt[2]]

            # QC dependency check (piston / sticky_piston / dropper / dispenser powered from Y+1 / Y+2)
            if bt in ("piston", "sticky_piston", "dropper", "dispenser"):
                for dx, dy, dz in qc_check_offsets:
                    nb = bmap.get((pt[0] + dx, pt[1] + dy, pt[2] + dz))
                    if nb is not None and str(nb.get("type") or "").lower() in _LINT_POWER_SOURCES:
                        _add_port_warn(
                            "java_qc_dependency",
                            pos_list,
                            f"{bt} at {pos_list} has power source '{nb.get('type')}' above at {[pt[0]+dx, pt[1]+dy, pt[2]+dz]}; Java Quasi-Connectivity (QC) does not work in Bedrock Edition.",
                        )
                        break

            # 1-tick sticky piston spit check (sticky_piston triggered by observer 2-GT pulse, or TFF spitting redstone_block)
            if bt == "sticky_piston":
                spit_flagged = False
                for dx, dy, dz in six_offsets + qc_check_offsets:
                    nb = bmap.get((pt[0] + dx, pt[1] + dy, pt[2] + dz))
                    if nb is not None and str(nb.get("type") or "").lower() == "observer":
                        _add_port_warn(
                            "java_sticky_piston_spit",
                            pos_list,
                            f"sticky_piston at {pos_list} is near observer at {[pt[0]+dx, pt[1]+dy, pt[2]+dz]}; 2-GT pulses cause block spitting in Java Edition but retract in Bedrock Edition.",
                        )
                        spit_flagged = True
                        break
                if not spit_flagged:
                    fdir_sp = str(blk.get("facing") or "east").lower()
                    sdx, sdy, sdz = _DIR_OFFSET.get(fdir_sp, (1, 0, 0))
                    front_sp = bmap.get((pt[0] + sdx, pt[1] + sdy, pt[2] + sdz))
                    if front_sp is not None and str(front_sp.get("type") or "").lower() == "redstone_block":
                        _add_port_warn(
                            "java_sticky_piston_spit",
                            pos_list,
                            f"sticky_piston at {pos_list} faces redstone_block at {[pt[0]+sdx, pt[1]+sdy, pt[2]+sdz]}; short-pulse block-spitting T-flip-flops work in Java Edition but retract in Bedrock Edition.",
                        )

            # Movable Tile Entities (piston pushing container)
            if bt in ("piston", "sticky_piston"):
                fdir = str(blk.get("facing") or "east").lower()
                dx, dy, dz = _DIR_OFFSET.get(fdir, (1, 0, 0))
                front = bmap.get((pt[0] + dx, pt[1] + dy, pt[2] + dz))
                if front is not None and str(front.get("type") or "").lower() in _LINT_CONTAINER_TYPES:
                    _add_port_warn(
                        "movable_tile_entity_parity",
                        pos_list,
                        f"{bt} at {pos_list} faces container '{front.get('type')}' at {[pt[0]+dx, pt[1]+dy, pt[2]+dz]}; movable tile entities work in Bedrock/Carpet MBE only, not vanilla Java.",
                    )

            # Honey / Slime mechanics & version-gating
            if bt in ("honey", "honey_block"):
                _add_port_warn(
                    "honey_conductor_parity",
                    pos_list,
                    f"Honey Block at {pos_list} is transparent (non-conductive) in Java Edition but conducts redstone power as an opaque block in Bedrock Edition.",
                )
            if bt in ("slime", "slime_block") and eff_ver in ("java_beta_1_7", "java_1_5"):
                _add_port_warn(
                    "version_gated_block",
                    pos_list,
                    f"Slime Block at {pos_list} requires Java 1.8+ (unavailable in {eff_ver}).",
                )
            if bt == "copper_bulb":
                if ver_rules and not ver_rules.get("has_copper_bulb", True):
                    _add_port_warn(
                        "version_gated_block",
                        pos_list,
                        f"Copper Bulb at {pos_list} requires Minecraft 1.21+ (unavailable in {eff_ver}).",
                    )
                else:
                    _add_port_warn(
                        "copper_bulb_parity",
                        pos_list,
                        f"Copper Bulb at {pos_list} cuts adjacent dust wire in Bedrock Edition (unlike Java Edition).",
                    )
            if ck == "crafter" and ver_rules and not ver_rules.get("has_crafter", True):
                _add_port_warn(
                    "version_gated_block",
                    pos_list,
                    f"Crafter at {pos_list} requires Minecraft 1.21+ (unavailable in {eff_ver}).",
                )
            if ck in ("shelf", "copper_chest") or bt.endswith("_shelf") or bt.endswith("_copper_chest"):
                if ver_rules and not ver_rules.get("has_shelf_and_copper_golem", False):
                    _add_port_warn(
                        "version_gated_block",
                        pos_list,
                        f"Copper-Age block '{ck}' at {pos_list} requires Java 26.1 / 1.21.9+ (`java_26_1`, unavailable in {eff_ver}).",
                    )
            if bt == "observer" and eff_ver in ("java_beta_1_7", "java_1_5", "java_1_8"):
                _add_port_warn(
                    "version_gated_block",
                    pos_list,
                    f"Observer at {pos_list} requires Minecraft 1.11+ (unavailable in {eff_ver}).",
                )
            if bt in ("sculk_sensor", "calibrated_sculk_sensor") and eff_ver in (
                "java_beta_1_7",
                "java_1_5",
                "java_1_8",
                "java_1_11",
                "java_1_13",
                "java_1_16",
            ):
                _add_port_warn(
                    "version_gated_block",
                    pos_list,
                    f"{bt} at {pos_list} requires Minecraft 1.19+/1.20+ (unavailable in {eff_ver}).",
                )

        # Entity version-gated check (e.g. Ender Pearl chunk loading, Copper Golem)
        for ent in c.get("entities") or []:
            if not isinstance(ent, dict):
                continue
            et = str(ent.get("type") or "").lower()
            mob = str(ent.get("mob") or "").lower()
            if et == "ender_pearl" and ver_rules and not ver_rules.get("ender_pearl_loads_chunks", False):
                _add_port_warn(
                    "version_gated_entity",
                    None,
                    f"Ender Pearl chunk loading requires Java 1.21.2+ (`java_1_21_4`/`java_26_1`); disabled in {eff_ver}.",
                )
            if et == "mob" and mob == "copper_golem" and ver_rules and not ver_rules.get("has_shelf_and_copper_golem", False):
                _add_port_warn(
                    "version_gated_entity",
                    None,
                    f"Copper Golem entity requires Java 26.1 / 1.21.9+ (`java_26_1`); unavailable in {eff_ver}.",
                )

        # 5. Wave 19 Static Structural Checks: Combinational Loops, Piston Push Chains, Static Timing Analysis (STA)
        loops_rep = detect_combinational_loops(c)
        for lp in loops_rep.get("loops") or []:
            first_pos = (lp.get("nodes") or [{}])[0].get("pos") if lp.get("nodes") else None
            warnings.append(
                {
                    "source": "loops",
                    "code": "combinational_loop",
                    "pos": first_pos,
                    "message": (
                        f"Combinational loop detected ({lp.get('length', 0)} node(s), "
                        f"period={lp.get('period_gt', 0)} GT, inversions={lp.get('inversions', 0)})."
                    ),
                }
            )
        push_rep = check_piston_push_chains(c)
        for pv in push_rep.get("violations") or []:
            warnings.append(
                {
                    "source": "piston_push",
                    "code": str(pv.get("code") or "piston_push_violation"),
                    "pos": pv.get("piston_pos"),
                    "message": str(pv.get("message") or "Piston push-chain violation."),
                }
            )
        timing_rep = analyze_timing_paths(c)
        for sw in timing_rep.get("reconvergent_skew_warnings") or []:
            warnings.append(
                {
                    "source": "timing",
                    "code": "reconvergent_skew",
                    "pos": sw.get("converge_pos"),
                    "message": str(sw.get("message") or "Reconvergent timing skew detected."),
                }
            )

        valid = bool(drc_rep.get("valid", True)) and len(errors) == 0
        summary = (
            f"Lint [{c.get('name', 'circuit')}] ({eff_ver}): "
            f"{'PASS' if valid else 'FAIL'} | "
            f"{len(errors)} error(s), {len(warnings)} warning(s), "
            f"{len(portability_warnings)} portability note(s), "
            f"{len(disconnected_ports)} port issue(s), {len(fluid_risks)} fluid risk(s), "
            f"crit_path={int(timing_rep.get('critical_path_gt', 0))} GT, "
            f"loops={int(loops_rep.get('loop_count', 0))}, "
            f"push_viols={int(push_rep.get('violation_count', 0))}."
        )
        return {
            "circuit": str(c.get("name") or "circuit"),
            "version": eff_ver,
            "valid": valid,
            "drc": drc_rep,
            "loops": loops_rep,
            "piston_push_chains": push_rep,
            "timing": timing_rep,
            "error_count": len(errors),
            "warning_count": len(warnings),
            "portability_warning_count": len(portability_warnings),
            "errors": errors,
            "warnings": warnings,
            "portability_warnings": portability_warnings,
            "disconnected_ports": disconnected_ports,
            "fluid_risks": fluid_risks,
            "summary": summary,
        }

    def bom(self, circuit: Any, by_layer: bool = True) -> Dict[str, Any]:
        """Compute Minecraft survival Bill of Materials (stack-aware 64/16/1 counts, Shulker Boxes, container items, per-Y layers & Markdown)."""
        c = self._srv._resolve_circuit(circuit)
        return circuit_bom(c, by_layer=bool(by_layer))

    def compose(
        self,
        base: Any,
        incoming: Any,
        offset: Tuple[int, int, int] = (0, 0, 0),
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Compose `incoming` onto `base` at integer `(dx, dy, dz)` offset with clean port disambiguation."""
        c_base = self._srv._resolve_circuit(base)
        c_inc = self._srv._resolve_circuit(incoming)
        off = (int(offset[0]), int(offset[1]), int(offset[2]))
        merged = compose_circuits(c_base, c_inc, offset=off, name=str(save_as) if save_as else None)
        if save_as:
            self._srv.circuits[str(save_as)] = merged
        blocks = merged.get("blocks") or []
        if blocks:
            xs = [int(b["pos"][0]) for b in blocks]
            ys = [int(b["pos"][1]) for b in blocks]
            zs = [int(b["pos"][2]) for b in blocks]
            bmin = [min(xs), min(ys), min(zs)]
            bmax = [max(xs), max(ys), max(zs)]
            bsize = [bmax[0] - bmin[0] + 1, bmax[1] - bmin[1] + 1, bmax[2] - bmin[2] + 1]
        else:
            bmin, bmax, bsize = [0, 0, 0], [0, 0, 0], [0, 0, 0]
        return {
            "circuit": merged,
            "saved_as": str(save_as) if save_as else None,
            "offset": list(off),
            "block_count": len(blocks),
            "bounds": {"min": bmin, "max": bmax, "size": bsize},
            "ports": {
                "inputs": [str(p.get("name", "")) for p in (merged.get("inputs") or []) if isinstance(p, dict)],
                "outputs": [str(p.get("name", "")) for p in (merged.get("outputs") or []) if isinstance(p, dict)],
            },
        }

    def tile(
        self,
        circuit: Any,
        count: int = 2,
        stride: Tuple[int, int, int] = (0, 0, 1),
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Tile a circuit `count` times along `stride=(dx, dy, dz)` with automatic port disambiguation."""
        c = self._srv._resolve_circuit(circuit)
        st = (int(stride[0]), int(stride[1]), int(stride[2]))
        tiled = tile_circuit(c, count=int(count), stride=st, name=str(save_as) if save_as else None)
        if save_as:
            self._srv.circuits[str(save_as)] = tiled
        blocks = tiled.get("blocks") or []
        if blocks:
            xs = [int(b["pos"][0]) for b in blocks]
            ys = [int(b["pos"][1]) for b in blocks]
            zs = [int(b["pos"][2]) for b in blocks]
            bmin = [min(xs), min(ys), min(zs)]
            bmax = [max(xs), max(ys), max(zs)]
            bsize = [bmax[0] - bmin[0] + 1, bmax[1] - bmin[1] + 1, bmax[2] - bmin[2] + 1]
        else:
            bmin, bmax, bsize = [0, 0, 0], [0, 0, 0], [0, 0, 0]
        return {
            "circuit": tiled,
            "saved_as": str(save_as) if save_as else None,
            "count": int(count),
            "stride": list(st),
            "block_count": len(blocks),
            "bounds": {"min": bmin, "max": bmax, "size": bsize},
            "ports": {
                "inputs": [str(p.get("name", "")) for p in (tiled.get("inputs") or []) if isinstance(p, dict)],
                "outputs": [str(p.get("name", "")) for p in (tiled.get("outputs") or []) if isinstance(p, dict)],
            },
        }

    def diff_bom(self, circuit_a: Any, circuit_b: Any) -> Dict[str, Any]:
        """Compute survival Bill-of-Materials delta between two circuits."""
        ca = self._srv._resolve_circuit(circuit_a)
        cb = self._srv._resolve_circuit(circuit_b)
        return diff_bom(ca, cb)

    def diff_patch(
        self,
        circuit_a: Any,
        circuit_b: Any,
        output_path: Optional[str] = None,
        include_nbt: bool = True,
        origin: Tuple[int, int, int] = (0, 0, 0),
        data_merge: bool = False,
        include_entities: bool = False,
        compress_fill: bool = False,
        remove_entities: bool = False,
    ) -> Dict[str, Any]:
        """Generate a minimal incremental `.mcfunction` diff patch (`setblock`/`fill`/`data merge block`/`summon`/`kill` only for changes)."""
        ca = self._srv._resolve_circuit(circuit_a)
        cb = self._srv._resolve_circuit(circuit_b)
        ox, oy, oz = int(origin[0]), int(origin[1]), int(origin[2])
        patch_text = diff_mcfunction_patch(
            ca,
            cb,
            origin=(ox, oy, oz),
            include_nbt=bool(include_nbt),
            data_merge=bool(data_merge),
            include_entities=bool(include_entities),
            compress_fill=bool(compress_fill),
            remove_entities=bool(remove_entities),
        )
        cmd_lines = [ln for ln in patch_text.splitlines() if ln.strip() and not ln.strip().startswith("#")]
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(patch_text, encoding="utf-8")
            saved_to = str(out_p.resolve())
        return {
            "patch": patch_text,
            "command_count": len(cmd_lines),
            "bytes": len(patch_text.encode("utf-8")),
            "saved_to": saved_to,
            "include_nbt": bool(include_nbt),
            "data_merge": bool(data_merge),
            "include_entities": bool(include_entities),
            "compress_fill": bool(compress_fill),
            "remove_entities": bool(remove_entities),
            "origin": [ox, oy, oz],
        }

    def apply_patch(
        self,
        circuit: Any,
        patch_text: str,
        origin: Tuple[int, int, int] = (0, 0, 0),
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Apply `.mcfunction` patch commands onto a copy of `circuit` (closed loop with `rs.circuit.diff_patch`)."""
        c = self._srv._resolve_circuit(circuit)
        ox, oy, oz = int(origin[0]), int(origin[1]), int(origin[2])
        patched = apply_mcfunction_patch(c, str(patch_text or ""), origin=(ox, oy, oz))
        if save_as:
            patched["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = patched
        blk_cnt, bounds = self._bounds_summary(patched)
        return {
            "circuit": patched,
            "saved_to_store": str(save_as) if save_as else None,
            "block_count": blk_cnt,
            "entity_count": len(patched.get("entities") or []),
            "inventory_count": len(patched.get("inventories") or []),
            "bounds": bounds,
            "origin": [ox, oy, oz],
        }

    def replace_blocks(
        self,
        circuit_id: Any,
        mapping: Any,
        bounds: Optional[Any] = None,
        save_as: Optional[str] = None,
        *,
        new_type: Optional[str] = None,
        preserve_props: bool = True,
    ) -> Dict[str, Any]:
        """Bounded or whole-circuit palette swap preserving compatible props, inventories, entities, ports & pending ticks."""
        c = self._srv._resolve_circuit(circuit_id)
        before_map = {
            tuple(int(v) for v in b["pos"][:3]): b
            for b in (c.get("blocks") or [])
            if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3
        }
        updated = replace_blocks(
            c,
            mapping,
            new_type,
            bounds=bounds,
            preserve_props=bool(preserve_props),
        )
        if save_as:
            updated["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = updated
        after_map = {
            tuple(int(v) for v in b["pos"][:3]): b
            for b in (updated.get("blocks") or [])
            if isinstance(b, dict) and b.get("pos") and len(b["pos"]) >= 3
        }
        replaced_cnt = sum(
            1 for p in set(before_map.keys()) | set(after_map.keys()) if before_map.get(p) != after_map.get(p)
        )
        bc, b_summary = self._bounds_summary(updated)
        return {
            "circuit": updated,
            "saved_as": str(save_as) if save_as else None,
            "replaced_count": replaced_cnt,
            "block_count": bc,
            "bounds": b_summary,
        }

    def normalize_origin(
        self,
        circuit_id: Any,
        target: Sequence[int] = (0, 0, 0),
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Translate bounding-box min corner to `target` (default `[0, 0, 0]`) and update `we_offset`."""
        c = self._srv._resolve_circuit(circuit_id)
        tgt = [int(target[0]), int(target[1]), int(target[2])]
        norm = normalize_origin(c, target=tgt)
        if save_as:
            norm["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = norm
        bc, b_summary = self._bounds_summary(norm)
        return {
            "circuit": norm,
            "saved_as": str(save_as) if save_as else None,
            "target": tgt,
            "we_offset": norm.get("we_offset"),
            "block_count": bc,
            "bounds": b_summary,
        }

    def analyze_nets(self, circuit_id: Any) -> Dict[str, Any]:
        """Run pure-Python BFS redstone netlist analysis (drivers, dust reach 15->0, dead-wire warnings, sinks, DOT & Markdown)."""
        c = self._srv._resolve_circuit(circuit_id)
        return analyze_redstone_nets(c)

    def footprint(
        self,
        circuit_id: Any,
        world_seed: int = 0,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Analyze 16x16 chunk footprint, slime-chunk membership, and sensitive chunk-boundary crossings."""
        c = self._srv._resolve_circuit(circuit_id)
        eff_ver = str(_validate_version_id(version) or c.get("version") or "java_1_21_4")
        return circuit_footprint(c, world_seed=int(world_seed), version=eff_ver)

    def align_to_chunk(
        self,
        circuit_id: Any,
        target_chunk: Sequence[int] = (0, 0),
        mode: str = "we_offset",
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Align a circuit flush with `target_chunk=(cx, cz)` via `mode='we_offset'` or `'translate'`."""
        c = self._srv._resolve_circuit(circuit_id)
        tc = (int(target_chunk[0]), int(target_chunk[1]))
        aligned = align_to_chunk(c, target_chunk=tc, mode=str(mode))
        if save_as:
            aligned["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = aligned
        fp = circuit_footprint(aligned, version=str(aligned.get("version") or "java_1_21_4"))
        return {
            "circuit": aligned,
            "saved_as": str(save_as) if save_as else None,
            "target_chunk": [tc[0], tc[1]],
            "mode": str(mode),
            "we_offset": aligned.get("we_offset"),
            "footprint": fp,
        }

    def _bounds_summary(self, circuit_dict: Dict[str, Any]) -> Tuple[int, Dict[str, List[int]]]:
        blocks = circuit_dict.get("blocks") or []
        if blocks:
            xs = [int(b["pos"][0]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
            ys = [int(b["pos"][1]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
            zs = [int(b["pos"][2]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
            if xs:
                bmin = [min(xs), min(ys), min(zs)]
                bmax = [max(xs), max(ys), max(zs)]
                bsize = [bmax[0] - bmin[0] + 1, bmax[1] - bmin[1] + 1, bmax[2] - bmin[2] + 1]
                return len(blocks), {"min": bmin, "max": bmax, "size": bsize}
        return len(blocks), {"min": [0, 0, 0], "max": [0, 0, 0], "size": [0, 0, 0]}

    def rotate(
        self,
        circuit: Any,
        degrees: int = 90,
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Rotate a circuit clockwise around +Y by `degrees` (0, 90, 180, or 270)."""
        c = self._srv._resolve_circuit(circuit)
        rotated = rotate_circuit(c, degrees=int(degrees))
        if save_as:
            rotated["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = rotated
        bc, bounds = self._bounds_summary(rotated)
        return {
            "circuit": rotated,
            "saved_as": str(save_as) if save_as else None,
            "degrees": int(degrees) % 360,
            "block_count": bc,
            "bounds": bounds,
        }

    def mirror(
        self,
        circuit: Any,
        axis: str = "x",
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Mirror a circuit across `axis` ('x', 'y', 'z', or 'xz')."""
        c = self._srv._resolve_circuit(circuit)
        mirrored = mirror_circuit(c, axis=str(axis))
        if save_as:
            mirrored["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = mirrored
        bc, bounds = self._bounds_summary(mirrored)
        return {
            "circuit": mirrored,
            "saved_as": str(save_as) if save_as else None,
            "axis": str(axis),
            "block_count": bc,
            "bounds": bounds,
        }

    def crop(
        self,
        circuit: Any,
        min_pos: Sequence[int],
        max_pos: Sequence[int],
        normalize_origin: bool = False,
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Crop blocks, waterlogged coords, block_entities/inventories, entities & ports to `[min_pos..max_pos]`."""
        c = self._srv._resolve_circuit(circuit)
        cropped = crop_circuit(c, min_pos, max_pos, normalize_origin=bool(normalize_origin))
        if save_as:
            cropped["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = cropped
        bc, bounds = self._bounds_summary(cropped)
        return {
            "circuit": cropped,
            "saved_as": str(save_as) if save_as else None,
            "crop_bounds": {
                "min": [int(min_pos[0]), int(min_pos[1]), int(min_pos[2])],
                "max": [int(max_pos[0]), int(max_pos[1]), int(max_pos[2])],
            },
            "normalize_origin": bool(normalize_origin),
            "block_count": bc,
            "bounds": bounds,
        }

    def items_for_ss(
        self,
        ss: int,
        slots: int = 27,
        max_stack: int = 64,
        item: str = "minecraft:redstone",
    ) -> Dict[str, Any]:
        """Compute exact Mojang inverse-comparator item counts & `set_inventory` slot_entries for signal strength `ss` (0..15)."""
        return items_for_signal_strength(int(ss), slots=int(slots), max_stack=int(max_stack), item=str(item))

    def find_blocks(
        self,
        circuit: Any,
        kind: Optional[Any] = None,
        props: Optional[Dict[str, Any]] = None,
        bounds: Optional[Any] = None,
        predicate: Optional[Any] = None,
        include_entities: bool = False,
    ) -> Dict[str, Any]:
        """Query blocks (and optionally entities) by kind/glob, property subset, 3D bounds, or predicate."""
        c = self._srv._resolve_circuit(circuit)
        return find_blocks(
            c,
            kind=kind,
            props=props,
            bounds=bounds,
            predicate=predicate,
            include_entities=bool(include_entities),
        )

    def auto_ports(
        self,
        circuit: Any,
        replace: bool = False,
        include_containers: bool = False,
        include_dust: bool = False,
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Auto-detect Input and Output ports on a circuit, optionally persisting to `rs.store[save_as]`."""
        c = self._srv._resolve_circuit(circuit)
        before_in = len(c.get("inputs") or [])
        before_out = len(c.get("outputs") or [])
        updated = auto_ports(
            c,
            replace=bool(replace),
            include_containers=bool(include_containers),
            include_dust=bool(include_dust),
        )
        if save_as:
            updated["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = updated
        ins = list(updated.get("inputs") or [])
        outs = list(updated.get("outputs") or [])
        return {
            "circuit": updated,
            "saved_as": str(save_as) if save_as else None,
            "inputs": ins,
            "outputs": outs,
            "added_inputs": len(ins) if replace else max(0, len(ins) - before_in),
            "added_outputs": len(outs) if replace else max(0, len(outs) - before_out),
        }

    def detect_combinational_loops(self, circuit: Any) -> Dict[str, Any]:
        """Static directed cycle detection across repeater, comparator, torch, observer, and dust nets."""
        return detect_combinational_loops(self._srv._resolve_circuit(circuit))

    detect_loops = detect_combinational_loops

    def check_piston_push_chains(self, circuit: Any, push_limit: int = 12) -> Dict[str, Any]:
        """Static Mojang-exact BFS over slime/honey/solid push chains flagging >12 block limits and immovable-block jams."""
        return check_piston_push_chains(self._srv._resolve_circuit(circuit), push_limit=int(push_limit))

    check_push_chains = check_piston_push_chains

    def analyze_timing_paths(self, circuit: Any, target_gt: Optional[int] = None) -> Dict[str, Any]:
        """Java 1.21.4 Static Timing Analysis (critical path GT, per-output arrival range, slack, reconvergent skew)."""
        return analyze_timing_paths(
            self._srv._resolve_circuit(circuit),
            target_gt=int(target_gt) if target_gt is not None else None,
        )

    timing = analyze_timing_paths

    def vcd_to_actions(
        self,
        vcd_or_path: Any,
        input_ports: Optional[Any] = None,
        scale_gt: int = 1,
    ) -> List[Dict[str, Any]]:
        """Convert parsed `.vcd` input transitions into an RSEngineMC `actions` stimulus list."""
        resolved_ports = (
            self._srv._resolve_circuit(input_ports)
            if isinstance(input_ports, str) and input_ports in self._srv.circuits
            else input_ports
        )
        return vcd_to_actions(vcd_or_path, input_ports=resolved_ports, scale_gt=int(scale_gt))


class _RsSimNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def run(
        self,
        circuit: Any,
        ticks: int = 20,
        inputs: Optional[Dict[str, int]] = None,
        schedule: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
        record_frames: bool = False,
        world_time: Optional[int] = None,
        world_seed: Optional[int] = None,
        silent_inputs: bool = False,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.simulate(
            self._srv._resolve_circuit(circuit),
            ticks=int(ticks),
            inputs=inputs,
            schedule=schedule,
            record_frames=bool(record_frames),
            version=eff_ver,
            world_time=world_time,
            environment=environment,
            world_seed=world_seed,
            silent_inputs=bool(silent_inputs),
        )

    def drc(self, circuit: Any, version: Optional[str] = None) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.drc(self._srv._resolve_circuit(circuit), version=eff_ver)

    def ascii(self, circuit: Any) -> Dict[str, Any]:
        return self._srv.engine.render_ascii(self._srv._resolve_circuit(circuit))

    def open(
        self,
        circuit: Any,
        version: Optional[str] = None,
        settle_ticks: int = 0,
        world_time: Optional[int] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        resolved = self._srv._resolve_circuit(circuit)
        res = self._srv.engine.sim_open(
            resolved,
            version=eff_ver,
            settle_ticks=int(settle_ticks),
            world_time=world_time,
            environment=environment,
        )
        if isinstance(res, dict) and "session_id" in res:
            self._srv._track_handle("sim", int(res["session_id"]))
        return res

    def step(
        self,
        session_id: int,
        ticks: int = 1,
        inputs: Optional[Dict[str, int]] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.sim_step(int(session_id), inputs=inputs, ticks=int(ticks))

    def close(self, session_id: int) -> Dict[str, Any]:
        self._srv._untrack_handle("sim", int(session_id))
        return self._srv.engine.sim_close(int(session_id))

    def render_svg(
        self,
        circuit: Any,
        gt: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        rotation: int = 0,
        layer_max_y: Optional[int] = None,
        show_subticks: bool = False,
        qc_links: bool = True,
        output_path: Optional[str] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        width: int = 720,
        height: int = 460,
        show_labels: bool = True,
        title: Optional[str] = None,
        projection: str = "iso",
        light_overlay: Any = False,
        layer_min_y: Optional[int] = None,
        power_heatmap: bool = False,
    ) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        eff_ver = _validate_version_id(version) or c.get("version") or "java_1_21_4"
        c_eff = dict(c)
        if version is not None:
            c_eff["version"] = eff_ver
        live_blocks: List[Dict[str, Any]] = list(c_eff.get("blocks") or [])
        live_entities: List[Dict[str, Any]] = list(c_eff.get("entities") or [])
        live_subticks: Optional[List[Dict[str, Any]]] = None
        effective_gt = int(gt) if gt is not None else 0

        if gt is not None or actions or show_subticks:
            tl = self._srv.engine.timeline_open(
                c_eff,
                version=eff_ver if version is not None else None,
                actions=actions or [],
                world_seed=world_seed,
            )
            tid = int(tl["timeline_id"])
            try:
                if effective_gt > 0:
                    st = self._srv.engine.timeline_seek(tid, effective_gt)
                else:
                    st = tl.get("state") or self._srv.engine.timeline_state(tid)
                live_blocks = list(st.get("blocks") or [])
                live_entities = list(st.get("entities") or [])
                if show_subticks:
                    sub_rep = self._srv.engine.timeline_subticks(tid, effective_gt)
                    live_subticks = list(sub_rep.get("events") or [])
                    if not live_subticks and gt is None and actions:
                        # Action at GT 0 often dispatches scheduled sub-tick events on GT 1
                        sub_rep1 = self._srv.engine.timeline_subticks(tid, 1)
                        evs1 = list(sub_rep1.get("events") or [])
                        if evs1:
                            live_subticks = evs1
            finally:
                self._srv.engine.timeline_close(tid)

        overlay_data: Any = None
        if light_overlay is True:
            state_for_wl = dict(c_eff)
            state_for_wl["blocks"] = live_blocks
            overlay_data = self._srv.engine.analyze_world_logic(state_for_wl, version=eff_ver)
        elif light_overlay:
            overlay_data = light_overlay

        svg_text = render_isometric_svg(
            c_eff,
            blocks=live_blocks,
            entities=live_entities,
            subticks=live_subticks,
            qc_links=bool(qc_links),
            rotation=int(rotation),
            layer_min_y=int(layer_min_y) if layer_min_y is not None else None,
            layer_max_y=int(layer_max_y) if layer_max_y is not None else None,
            width=int(width),
            height=int(height),
            show_labels=bool(show_labels),
            title=title,
            gt=effective_gt,
            projection=str(projection or "iso"),
            light_overlay=overlay_data,
            power_heatmap=bool(power_heatmap),
        )
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(svg_text, encoding="utf-8")
            saved_to = str(out_p.resolve())
        return {
            "svg": svg_text,
            "svg_bytes": len(svg_text.encode("utf-8")),
            "width": int(width),
            "height": int(height),
            "projection": str(projection or "iso"),
            "blocks": len(live_blocks),
            "gt": effective_gt,
            "saved_to": saved_to,
        }

    def diff_circuits(self, circuit_a: Any, circuit_b: Any) -> Dict[str, Any]:
        ca = self._srv._resolve_circuit(circuit_a)
        cb = self._srv._resolve_circuit(circuit_b)

        map_a: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
        for b in ca.get("blocks") or []:
            pos = b.get("pos")
            if pos and len(pos) >= 3:
                map_a[(int(pos[0]), int(pos[1]), int(pos[2]))] = _block_state_sig(b) or {}

        map_b: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
        for b in cb.get("blocks") or []:
            pos = b.get("pos")
            if pos and len(pos) >= 3:
                map_b[(int(pos[0]), int(pos[1]), int(pos[2]))] = _block_state_sig(b) or {}

        all_pos = sorted(set(map_a.keys()) | set(map_b.keys()))
        added: List[Dict[str, Any]] = []
        removed: List[Dict[str, Any]] = []
        modified: List[Dict[str, Any]] = []
        for p in all_pos:
            ba = map_a.get(p)
            bb = map_b.get(p)
            if ba is None and bb is not None:
                added.append({"pos": [p[0], p[1], p[2]], "block": bb})
            elif bb is None and ba is not None:
                removed.append({"pos": [p[0], p[1], p[2]], "block": ba})
            elif ba != bb and ba is not None and bb is not None:
                changed_fields = sorted(k for k in (set(ba.keys()) | set(bb.keys())) if ba.get(k) != bb.get(k))
                modified.append(
                    {
                        "pos": [p[0], p[1], p[2]],
                        "before": ba,
                        "after": bb,
                        "changed_fields": changed_fields,
                    }
                )

        def _diff_port_list(pa_list: Any, pb_list: Any) -> Dict[str, Any]:
            da = {str(p.get("name", f"#{i}")): p for i, p in enumerate(pa_list or [])}
            db = {str(p.get("name", f"#{i}")): p for i, p in enumerate(pb_list or [])}
            p_added = [db[k] for k in sorted(set(db) - set(da))]
            p_removed = [da[k] for k in sorted(set(da) - set(db))]
            p_mod = [
                {"name": k, "before": da[k], "after": db[k]}
                for k in sorted(set(da) & set(db))
                if da[k] != db[k]
            ]
            out_p: Dict[str, Any] = {}
            if p_added:
                out_p["added"] = p_added
            if p_removed:
                out_p["removed"] = p_removed
            if p_mod:
                out_p["modified"] = p_mod
            return out_p

        in_diff = _diff_port_list(ca.get("inputs"), cb.get("inputs"))
        out_diff = _diff_port_list(ca.get("outputs"), cb.get("outputs"))
        ports_diff: Dict[str, Any] = {}
        if in_diff:
            ports_diff["inputs"] = in_diff
        if out_diff:
            ports_diff["outputs"] = out_diff

        wl_a = {
            (int(p[0]), int(p[1]), int(p[2]))
            for p in (ca.get("waterlogged") or [])
            if p and len(p) >= 3
        }
        wl_b = {
            (int(p[0]), int(p[1]), int(p[2]))
            for p in (cb.get("waterlogged") or [])
            if p and len(p) >= 3
        }
        wl_diff = {
            "added": [[p[0], p[1], p[2]] for p in sorted(wl_b - wl_a)],
            "removed": [[p[0], p[1], p[2]] for p in sorted(wl_a - wl_b)],
        }

        meta_diff: Dict[str, Any] = {}
        for mkey in ("version", "world_time", "environment"):
            va = ca.get(mkey)
            vb = cb.get(mkey)
            if va != vb:
                meta_diff[mkey] = {"before": va, "after": vb}
        ent_a = len(ca.get("entities") or [])
        ent_b = len(cb.get("entities") or [])
        if ent_a != ent_b:
            meta_diff["entity_count"] = {"before": ent_a, "after": ent_b}
        inv_a = len(ca.get("inventories") or [])
        inv_b = len(cb.get("inventories") or [])
        if inv_a != inv_b:
            meta_diff["inventory_count"] = {"before": inv_a, "after": inv_b}

        identical = (
            not added
            and not removed
            and not modified
            and not ports_diff
            and not wl_diff["added"]
            and not wl_diff["removed"]
            and not meta_diff
        )
        summary = (
            "Circuits are structurally identical."
            if identical
            else (
                f"+{len(added)} added, -{len(removed)} removed, ~{len(modified)} modified blocks"
                + (f", port diffs ({', '.join(ports_diff.keys())})" if ports_diff else "")
                + (
                    f", waterlogged +{len(wl_diff['added'])}/-{len(wl_diff['removed'])}"
                    if (wl_diff["added"] or wl_diff["removed"])
                    else ""
                )
            )
        )
        return {
            "circuit_a": ca.get("name", "circuit_a"),
            "circuit_b": cb.get("name", "circuit_b"),
            "identical": identical,
            "counts": {
                "blocks_a": len(map_a),
                "blocks_b": len(map_b),
                "added": len(added),
                "removed": len(removed),
                "modified": len(modified),
            },
            "added": added,
            "removed": removed,
            "modified": modified,
            "ports_diff": ports_diff,
            "waterlogged_diff": wl_diff,
            "metadata_diff": meta_diff,
            "summary": summary,
        }

    def run_until(
        self,
        circuit: Any,
        condition: Any,
        max_ticks: int = 200,
        actions: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        include_subticks: bool = True,
    ) -> Dict[str, Any]:
        """Step a timeline until a callable predicate or declarative condition dict matches, capturing trigger sub-ticks."""
        eff_ver = _validate_version_id(version)
        return self._srv.engine.run_until(
            self._srv._resolve_circuit(circuit),
            condition=condition,
            max_ticks=int(max_ticks),
            actions=actions,
            version=eff_ver,
            world_seed=world_seed,
            include_subticks=bool(include_subticks),
        )

    def decompile(self, circuit: Any, version: Optional[str] = None, lang: str = "all") -> Dict[str, Any]:
        return self._srv._rs_api.io.decompile(circuit, version=version, lang=lang)


class _RsVizNs:
    """Visual inspection & MCP image attachment helpers (3D ASCII slices, isometric SVGs, waveforms)."""

    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def attach_svg(self, svg: str, title: Optional[str] = None) -> Dict[str, Any]:
        if not isinstance(svg, str) or not svg.strip():
            raise ValueError("attach_svg requires a non-empty SVG XML string.")
        svg_bytes = len(svg.encode("utf-8"))
        count = 0
        if self._srv._exec_svg_attachments is not None:
            self._srv._exec_svg_attachments.append(
                {"svg": svg, "title": str(title) if title is not None else None, "svg_bytes": svg_bytes}
            )
            count = len(self._srv._exec_svg_attachments)
        return {"attached": True, "title": title, "svg_bytes": svg_bytes, "attachments_count": count}

    def slice(
        self,
        circuit: Any,
        axis: str = "y",
        layers: Optional[Sequence[int]] = None,
        bounds: Optional[Any] = None,
        gt: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        show_state: bool = True,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        eff_ver = str(_validate_version_id(version) or c.get("version") or "java_1_21_4")
        live = gt is not None or bool(actions)
        effective_gt: Optional[int] = int(gt) if gt is not None else (0 if actions else None)
        live_outputs: Optional[Dict[str, Any]] = None
        state_obj: Dict[str, Any] = c

        if live:
            eff_gt = int(effective_gt or 0)
            tl = self._srv.engine.timeline_open(
                c,
                version=eff_ver,
                actions=actions or [],
                world_seed=world_seed,
            )
            tid = int(tl["timeline_id"])
            try:
                if eff_gt > 0:
                    st = self._srv.engine.timeline_seek(tid, eff_gt)
                else:
                    st = tl.get("state") or self._srv.engine.timeline_state(tid)
                live_outputs = dict(st.get("outputs") or {})
                state_obj = dict(c)
                state_obj["blocks"] = list(st.get("blocks") or [])
                if "waterlogged" in st:
                    state_obj["waterlogged"] = list(st.get("waterlogged") or [])
            finally:
                self._srv.engine.timeline_close(tid)

        rep = render_slice_ascii(
            state_obj,
            axis=axis,
            layers=layers,
            bounds=bounds,
            show_state=bool(show_state),
        )
        rep["circuit"] = c.get("name", "circuit")
        rep["version"] = eff_ver
        rep["live"] = live
        rep["gt"] = effective_gt
        if live_outputs is not None:
            rep["outputs"] = live_outputs
        return rep

    def render_svg(
        self,
        circuit: Any,
        gt: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        rotation: int = 0,
        layer_max_y: Optional[int] = None,
        show_subticks: bool = False,
        qc_links: bool = True,
        output_path: Optional[str] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        width: int = 720,
        height: int = 460,
        show_labels: bool = True,
        title: Optional[str] = None,
        projection: str = "iso",
        light_overlay: Any = False,
        attach: bool = False,
        layer_min_y: Optional[int] = None,
        power_heatmap: bool = False,
    ) -> Dict[str, Any]:
        res = self._srv._rs_api.sim.render_svg(
            circuit,
            gt=gt,
            actions=actions,
            rotation=rotation,
            layer_min_y=layer_min_y,
            layer_max_y=layer_max_y,
            show_subticks=show_subticks,
            qc_links=qc_links,
            output_path=output_path,
            version=version,
            world_seed=world_seed,
            width=width,
            height=height,
            show_labels=show_labels,
            title=title,
            projection=projection,
            light_overlay=light_overlay,
            power_heatmap=power_heatmap,
        )
        if attach and isinstance(res.get("svg"), str) and res["svg"]:
            self.attach_svg(res["svg"], title=title or f"Isometric GT {res.get('gt', 0)}")
            out = dict(res)
            out.pop("svg", None)
            out["image_attached"] = True
            return out
        return res

    isometric = render_svg

    def inspect_bundle(
        self,
        circuit: Any,
        gt: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        angles: Sequence[int] = (0, 1, 2, 3),
        axes: Sequence[str] = ("y", "x"),
        light_overlay: Any = False,
        attach: bool = True,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        qc_links: bool = True,
        show_subticks: bool = False,
        width: int = 960,
        height: int = 640,
        output_path: Optional[str] = None,
        power_heatmap: bool = False,
    ) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        eff_ver = str(_validate_version_id(version) or c.get("version") or "java_1_21_4")
        c_eff = dict(c)
        c_eff["version"] = eff_ver
        live = gt is not None or bool(actions) or bool(show_subticks)
        effective_gt = int(gt) if gt is not None else 0
        live_blocks: List[Dict[str, Any]] = list(c_eff.get("blocks") or [])
        live_entities: List[Dict[str, Any]] = list(c_eff.get("entities") or [])
        live_outputs: Dict[str, Any] = {}
        live_subticks: Optional[List[Dict[str, Any]]] = None

        if live:
            tl = self._srv.engine.timeline_open(
                c_eff,
                version=eff_ver,
                actions=actions or [],
                world_seed=world_seed,
            )
            tid = int(tl["timeline_id"])
            try:
                if effective_gt > 0:
                    st = self._srv.engine.timeline_seek(tid, effective_gt)
                else:
                    st = tl.get("state") or self._srv.engine.timeline_state(tid)
                live_blocks = list(st.get("blocks") or [])
                live_entities = list(st.get("entities") or [])
                live_outputs = dict(st.get("outputs") or {})
                if show_subticks:
                    sub_rep = self._srv.engine.timeline_subticks(tid, effective_gt)
                    live_subticks = list(sub_rep.get("events") or [])
            finally:
                self._srv.engine.timeline_close(tid)

        state_obj = dict(c_eff)
        state_obj["blocks"] = live_blocks
        state_obj["entities"] = live_entities

        world_rep: Any = None
        if light_overlay is True:
            world_rep = self._srv.engine.analyze_world_logic(state_obj, version=eff_ver)
        elif isinstance(light_overlay, dict):
            world_rep = light_overlay

        svg_text = render_contact_sheet_svg(
            c_eff,
            blocks=live_blocks,
            entities=live_entities,
            subticks=live_subticks,
            qc_links=bool(qc_links),
            angles=tuple(int(a) % 4 for a in angles),
            light_overlay=world_rep,
            power_heatmap=bool(power_heatmap),
            width=int(width),
            height=int(height),
            title=str(c_eff.get("name") or "Circuit"),
            gt=effective_gt if live else None,
        )
        svg_bytes = len(svg_text.encode("utf-8"))
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(svg_text, encoding="utf-8")
            saved_to = str(out_p.resolve())

        slices_out: Dict[str, Dict[str, Any]] = {}
        ascii_parts: List[str] = []
        bounds_out: Dict[str, Any] = {"min": [0, 0, 0], "max": [0, 0, 0]}
        for ax in axes:
            ax_clean = str(ax).strip().lower()
            sl = render_slice_ascii(state_obj, axis=ax_clean, show_state=True)
            bounds_out = sl.get("bounds", bounds_out)
            slices_out[ax_clean] = {
                "axis": ax_clean,
                "layers": sl["layers"],
                "legend": sl["legend"],
                "ascii": sl["ascii"],
            }
            ascii_parts.append(sl["ascii"])

        entity_summary = [
            {
                "type": e.get("type"),
                "mob": e.get("mob"),
                "item": e.get("item"),
                "pos": [round(float(v), 2) for v in (e.get("pos") or [])[:3]],
            }
            for e in live_entities[:24]
            if isinstance(e, dict)
        ]

        res: Dict[str, Any] = {
            "circuit": c_eff.get("name", "circuit"),
            "version": eff_ver,
            "gt": effective_gt if live else None,
            "block_count": len(live_blocks),
            "bounds": bounds_out,
            "angles": [int(a) % 4 for a in angles],
            "axes": [str(a).strip().lower() for a in axes],
            "ports": {
                "inputs": list(c_eff.get("inputs") or []),
                "outputs": list(c_eff.get("outputs") or []),
                "live_outputs": live_outputs,
            },
            "entities": entity_summary,
            "entity_count": len(live_entities),
            "slices": slices_out,
            "ascii": "\n\n".join(ascii_parts),
            "svg_bytes": svg_bytes,
            "saved_to": saved_to,
        }
        if isinstance(world_rep, dict):
            res["world_summary"] = {
                "total_spawnable_cells": world_rep.get("total_spawnable_cells"),
                "leak_spawn_cells": world_rep.get("leak_spawn_cells"),
                "creeper_only_cells": world_rep.get("creeper_only_cells"),
                "estimated_spawns_per_hour": world_rep.get("estimated_spawns_per_hour"),
                "beacon_count": len(world_rep.get("beacons") or []),
                "conduit_count": len(world_rep.get("conduits") or []),
            }
        if attach:
            self.attach_svg(svg_text, title=f"{c_eff.get('name', 'circuit')} Inspect Bundle")
            res["image_attached"] = True
        else:
            res["svg"] = svg_text
        return res

    def waveform(
        self,
        circuit: Any,
        ticks: int = 20,
        actions: Optional[List[Dict[str, Any]]] = None,
        ports: Optional[Sequence[str]] = None,
        probes: Optional[Any] = None,
        include_subticks: bool = True,
        svg: bool = False,
        output_path: Optional[str] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        attach: bool = False,
        bookmarks: Optional[List[Dict[str, Any]]] = None,
    ) -> Dict[str, Any]:
        res = self._srv._rs_api.timeline.waveform(
            circuit,
            ticks=ticks,
            actions=actions,
            ports=ports,
            probes=probes,
            include_subticks=include_subticks,
            svg=bool(svg) or bool(attach),
            output_path=output_path,
            version=version,
            world_seed=world_seed,
            bookmarks=bookmarks,
        )
        if attach and isinstance(res.get("svg"), str) and res["svg"]:
            self.attach_svg(res["svg"], title="Signal Waveform")
            out = dict(res)
            out.pop("svg", None)
            out["image_attached"] = True
            return out
        return res

    def diff_svg(
        self,
        circuit_a: Any,
        circuit_b: Any,
        rotation: int = 0,
        layer_min_y: Optional[int] = None,
        layer_max_y: Optional[int] = None,
        projection: str = "iso",
        width: int = 760,
        height: int = 480,
        show_labels: bool = True,
        title: Optional[str] = None,
        output_path: Optional[str] = None,
        attach: bool = False,
    ) -> Dict[str, Any]:
        """Render an isometric/ortho diff SVG highlighting added (green), removed (translucent red) & modified (amber) blocks."""
        ca = self._srv._resolve_circuit(circuit_a)
        cb = self._srv._resolve_circuit(circuit_b)
        diff_rep = self._srv._rs_api.sim.diff_circuits(ca, cb)
        svg_text = render_diff_svg(
            ca,
            cb,
            rotation=int(rotation),
            layer_min_y=int(layer_min_y) if layer_min_y is not None else None,
            layer_max_y=int(layer_max_y) if layer_max_y is not None else None,
            width=int(width),
            height=int(height),
            show_labels=bool(show_labels),
            title=title,
            projection=str(projection or "iso"),
        )
        svg_bytes = len(svg_text.encode("utf-8"))
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(svg_text, encoding="utf-8")
            saved_to = str(out_p.resolve())
        counts = dict(diff_rep.get("counts") or {})
        out: Dict[str, Any] = {
            "identical": bool(diff_rep.get("identical")),
            "counts": counts,
            "summary": str(diff_rep.get("summary") or ""),
            "added": diff_rep.get("added") or [],
            "removed": diff_rep.get("removed") or [],
            "modified": diff_rep.get("modified") or [],
            "projection": str(projection or "iso"),
            "width": int(width),
            "height": int(height),
            "svg_bytes": svg_bytes,
            "saved_to": saved_to,
        }
        if attach:
            self.attach_svg(svg_text, title=title or "Circuit Diff")
            out["image_attached"] = True
        else:
            out["svg"] = svg_text
        return out

    def six_view(
        self,
        circuit: Any,
        gt: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        light_overlay: Any = False,
        power_heatmap: bool = False,
        attach: bool = True,
        output_path: Optional[str] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        qc_links: bool = True,
        show_subticks: bool = False,
        layer_min_y: Optional[int] = None,
        layer_max_y: Optional[int] = None,
        width: int = 1200,
        height: int = 760,
        show_labels: bool = True,
        title: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Render a crisp 3x2 6-view orthographic + isometric verification sheet SVG (Top, Front, Right, Left, Iso NE, Iso SW)."""
        c = self._srv._resolve_circuit(circuit)
        eff_ver = str(_validate_version_id(version) or c.get("version") or "java_1_21_4")
        c_eff = dict(c)
        c_eff["version"] = eff_ver
        live = gt is not None or bool(actions) or bool(show_subticks)
        effective_gt = int(gt) if gt is not None else 0
        live_blocks: List[Dict[str, Any]] = list(c_eff.get("blocks") or [])
        live_entities: List[Dict[str, Any]] = list(c_eff.get("entities") or [])
        live_subticks: Optional[List[Dict[str, Any]]] = None

        if live:
            tl = self._srv.engine.timeline_open(
                c_eff,
                version=eff_ver,
                actions=actions or [],
                world_seed=world_seed,
            )
            tid = int(tl["timeline_id"])
            try:
                if effective_gt > 0:
                    st = self._srv.engine.timeline_seek(tid, effective_gt)
                else:
                    st = tl.get("state") or self._srv.engine.timeline_state(tid)
                live_blocks = list(st.get("blocks") or [])
                live_entities = list(st.get("entities") or [])
                if show_subticks:
                    sub_rep = self._srv.engine.timeline_subticks(tid, effective_gt)
                    live_subticks = list(sub_rep.get("events") or [])
                    if not live_subticks and gt is None and actions:
                        sub_rep1 = self._srv.engine.timeline_subticks(tid, 1)
                        evs1 = list(sub_rep1.get("events") or [])
                        if evs1:
                            live_subticks = evs1
            finally:
                self._srv.engine.timeline_close(tid)

        world_rep: Any = None
        if light_overlay is True:
            state_obj = dict(c_eff)
            state_obj["blocks"] = live_blocks
            state_obj["entities"] = live_entities
            world_rep = self._srv.engine.analyze_world_logic(state_obj, version=eff_ver)
        elif light_overlay:
            world_rep = light_overlay

        svg_text = render_six_view_svg(
            c_eff,
            blocks=live_blocks,
            entities=live_entities,
            subticks=live_subticks,
            qc_links=bool(qc_links),
            layer_min_y=int(layer_min_y) if layer_min_y is not None else None,
            layer_max_y=int(layer_max_y) if layer_max_y is not None else None,
            light_overlay=world_rep,
            power_heatmap=bool(power_heatmap),
            width=int(width),
            height=int(height),
            show_labels=bool(show_labels),
            title=title or str(c_eff.get("name") or "Circuit"),
            gt=effective_gt if live else None,
        )
        svg_bytes = len(svg_text.encode("utf-8"))
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(svg_text, encoding="utf-8")
            saved_to = str(out_p.resolve())

        res: Dict[str, Any] = {
            "circuit": c_eff.get("name", "circuit"),
            "version": eff_ver,
            "gt": effective_gt if live else None,
            "block_count": len(live_blocks),
            "entity_count": len(live_entities),
            "power_heatmap": bool(power_heatmap),
            "views": ["Top (+Y)", "Front (South)", "Right (East)", "Left (West)", "Iso 0° (NE)", "Iso 180° (SW)"],
            "width": int(width),
            "height": int(height),
            "svg_bytes": svg_bytes,
            "saved_to": saved_to,
        }
        if attach:
            self.attach_svg(svg_text, title=title or f"{c_eff.get('name', 'circuit')} 6-View Verification Sheet")
            res["image_attached"] = True
        else:
            res["svg"] = svg_text
        return res

    def wiring_schematic(
        self,
        circuit: Any,
        gt: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        width: int = 960,
        height: int = 560,
        title: Optional[str] = None,
        show_coords: bool = True,
        timing: Optional[Any] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        output_path: Optional[str] = None,
        attach: bool = True,
    ) -> Dict[str, Any]:
        """Render a crisp EDA-style 2D redstone wiring schematic SVG with optional live GT state & MCP image attachment."""
        c = self._srv._resolve_circuit(circuit)
        eff_ver = str(_validate_version_id(version) or c.get("version") or "java_1_21_4")
        c_eff = dict(c)
        c_eff["version"] = eff_ver
        live = gt is not None or bool(actions)
        effective_gt = int(gt) if gt is not None else 0
        if live:
            tl = self._srv.engine.timeline_open(
                c_eff,
                version=eff_ver,
                actions=actions or [],
                world_seed=world_seed,
            )
            tid = int(tl["timeline_id"])
            try:
                if effective_gt > 0:
                    st = self._srv.engine.timeline_seek(tid, effective_gt)
                else:
                    st = tl.get("state") or self._srv.engine.timeline_state(tid)
                c_eff["blocks"] = list(st.get("blocks") or [])
                c_eff["entities"] = list(st.get("entities") or [])
            finally:
                self._srv.engine.timeline_close(tid)

        svg_text = render_wiring_schematic_svg(
            c_eff,
            width=int(width),
            height=int(height),
            title=title or str(c_eff.get("name") or "Circuit"),
            show_coords=bool(show_coords),
            timing=timing,
        )
        svg_bytes = len(svg_text.encode("utf-8"))
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(svg_text, encoding="utf-8")
            saved_to = str(out_p.resolve())
        res: Dict[str, Any] = {
            "circuit": c_eff.get("name", "circuit"),
            "version": eff_ver,
            "gt": effective_gt if live else None,
            "block_count": len(c_eff.get("blocks") or []),
            "width": int(width),
            "height": int(height),
            "svg_bytes": svg_bytes,
            "saved_to": saved_to,
        }
        if attach:
            self.attach_svg(svg_text, title=title or f"{c_eff.get('name', 'circuit')} Wiring Schematic")
            res["image_attached"] = True
        else:
            res["svg"] = svg_text
        return res

    render_wiring_schematic_svg = wiring_schematic

    def html_report(
        self,
        circuit: Any,
        version: Optional[str] = None,
        spec: Optional[str] = None,
        ticks: int = 20,
        actions: Optional[List[Dict[str, Any]]] = None,
        versions: Any = "all",
        include_world_logic: bool = False,
        title: Optional[str] = None,
        output_path: Optional[str] = None,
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
    ) -> Dict[str, Any]:
        """Generate a standalone self-contained offline flat-CAD HTML engineering report."""
        c = self._srv._resolve_circuit(circuit)
        cb = self._srv._resolve_circuit(circuit_b) if circuit_b is not None else None
        eff_ver = str(_validate_version_id(version) or c.get("version") or "java_1_21_4")
        html_text = render_html_report(
            c,
            engine=self._srv.engine,
            version=eff_ver,
            spec=spec,
            ticks=int(ticks),
            actions=actions,
            versions=versions,
            include_world_logic=bool(include_world_logic),
            title=title,
            circuit_b=cb,
            power_heatmap=bool(power_heatmap),
            bookmarks=bookmarks,
            delay_matrix=delay_matrix,
            include_delay_matrix=bool(include_delay_matrix),
            delay_matrix_max_inputs=int(delay_matrix_max_inputs),
            trace_events=trace_events,
            include_footprint=bool(include_footprint),
            world_seed=int(world_seed),
            chunk_grid=bool(chunk_grid),
        )
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(html_text, encoding="utf-8")
            saved_to = str(out_p.resolve())
        return {
            "circuit": str(c.get("name") or "circuit"),
            "version": eff_ver,
            "title": str(title or c.get("name") or "RSEngineMC Circuit"),
            "html_bytes": len(html_text.encode("utf-8")),
            "saved_to": saved_to,
            "html": html_text,
        }

    def chunk_footprint_svg(
        self,
        circuit: Any,
        world_seed: int = 0,
        width: int = 640,
        height: int = 420,
        title: Optional[str] = None,
        version: Optional[str] = None,
        output_path: Optional[str] = None,
        attach: bool = False,
    ) -> Dict[str, Any]:
        """Render a flat-CAD top-down 16x16 chunk-footprint vector SVG."""
        c = self._srv._resolve_circuit(circuit)
        eff_ver = _validate_version_id(version) or str(c.get("version") or "java_1_21_4")
        svg_text = render_chunk_footprint_svg(
            c,
            world_seed=int(world_seed),
            width=int(width),
            height=int(height),
            title=title,
            version=eff_ver,
        )
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(svg_text, encoding="utf-8")
            saved_to = str(out_p.resolve())
        res: Dict[str, Any] = {
            "circuit": str(c.get("name") or "circuit"),
            "world_seed": int(world_seed),
            "version": eff_ver,
            "width": int(width),
            "height": int(height),
            "svg_bytes": len(svg_text.encode("utf-8")),
            "saved_to": saved_to,
        }
        if attach:
            self.attach_svg(svg_text, title=title or f"{res['circuit']} Chunk Footprint")
            res["image_attached"] = True
        else:
            res["svg"] = svg_text
        return res

    render_chunk_footprint_svg = chunk_footprint_svg

    def netlist_svg(
        self,
        circuit: Any,
        width: int = 720,
        height: int = 440,
        title: Optional[str] = None,
        timing: Optional[Any] = None,
        output_path: Optional[str] = None,
        attach: bool = False,
    ) -> Dict[str, Any]:
        """Render a flat-CAD layered DAG/grid SVG of `analyze_redstone_nets()` with optional STA timing overlay."""
        c = self._srv._resolve_circuit(circuit)
        svg_text = render_netlist_svg(c, width=int(width), height=int(height), title=title, timing=timing)
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(svg_text, encoding="utf-8")
            saved_to = str(out_p.resolve())
        res: Dict[str, Any] = {
            "circuit": str(c.get("name") or "circuit"),
            "width": int(width),
            "height": int(height),
            "svg_bytes": len(svg_text.encode("utf-8")),
            "saved_to": saved_to,
        }
        if attach:
            self.attach_svg(svg_text, title=title or f"{res['circuit']} Netlist")
            res["image_attached"] = True
        else:
            res["svg"] = svg_text
        return res

    render_netlist_svg = netlist_svg

    def waveform_diff_svg(
        self,
        expected: Any,
        actual: Any,
        tol_gt: int = 0,
        width: int = 820,
        row_height: int = 34,
        title: Optional[str] = None,
        output_path: Optional[str] = None,
        attach: bool = False,
    ) -> Dict[str, Any]:
        """Render a flat-CAD SVG comparing expected (dashed cyan) vs actual (solid green) waveforms with crimson mismatch columns."""
        svg_text = render_waveform_diff_svg(
            expected,
            actual,
            tol_gt=int(tol_gt),
            width=int(width),
            row_height=int(row_height),
            title=title,
        )
        saved_to: Optional[str] = None
        if output_path:
            out_p = Path(output_path)
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(svg_text, encoding="utf-8")
            saved_to = str(out_p.resolve())
        res: Dict[str, Any] = {
            "tol_gt": int(tol_gt),
            "width": int(width),
            "svg_bytes": len(svg_text.encode("utf-8")),
            "saved_to": saved_to,
        }
        if attach:
            self.attach_svg(svg_text, title=title or "Waveform Diff")
            res["image_attached"] = True
        else:
            res["svg"] = svg_text
        return res

    render_waveform_diff_svg = waveform_diff_svg


class _RsVerifyNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def truth_table(
        self,
        circuit: Any,
        spec: str,
        version: Optional[str] = None,
        settle_ticks: Optional[int] = None,
        require_drc: bool = True,
        vectors: Optional[List[Dict[str, Any]]] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.verify_truth_table(
            self._srv._resolve_circuit(circuit),
            spec=spec,
            version=eff_ver,
            settle_ticks=int(settle_ticks) if settle_ticks is not None else None,
            require_drc=bool(require_drc),
            vectors=vectors,
        )

    def sat(
        self,
        circuit: Any,
        spec: str,
        version: Optional[str] = None,
        settle_ticks: Optional[int] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.verify_symbolic_sat(
            self._srv._resolve_circuit(circuit),
            spec=spec,
            version=eff_ver,
            settle_ticks=int(settle_ticks) if settle_ticks is not None else None,
        )

    def golden_vcd(
        self,
        circuit: Any,
        vcd_path: str,
        ticks: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        ports: Optional[Sequence[str]] = None,
        world_seed: Optional[int] = None,
        tolerance_gt: int = 0,
    ) -> Dict[str, Any]:
        """Simulate `circuit` and compare its waveform cycle-by-cycle against a golden IEEE 1364 `.vcd` file/text."""
        eff_ver = _validate_version_id(version)
        return self._srv.engine.verify_golden_vcd(
            self._srv._resolve_circuit(circuit),
            vcd_path,
            ticks=int(ticks) if ticks is not None else None,
            actions=actions,
            version=eff_ver,
            ports=ports,
            world_seed=world_seed,
            tolerance_gt=int(tolerance_gt),
        )

    def diff_waveforms(
        self,
        expected: Any,
        actual: Any,
        tolerance_gt: int = 0,
        strict_channels: bool = False,
    ) -> Dict[str, Any]:
        """Compare two waveforms (or `.vcd` files/strings) cycle-by-cycle."""
        return diff_waveforms(expected, actual, tolerance_gt=int(tolerance_gt), strict_channels=bool(strict_channels))

    def hazards(
        self,
        circuit: Any,
        version: Optional[str] = None,
        settle_ticks: Optional[int] = None,
        all_pairs: bool = False,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.verify_hazards(
            self._srv._resolve_circuit(circuit),
            version=eff_ver,
            settle_ticks=int(settle_ticks) if settle_ticks is not None else None,
            all_pairs=bool(all_pairs),
        )

    def tileable(
        self,
        circuit: Any,
        stride: Tuple[int, int, int] = (0, 0, 1),
        settle_ticks: int = 20,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        st = (int(stride[0]), int(stride[1]), int(stride[2]))
        return self._srv.engine.verify_tileable(
            self._srv._resolve_circuit(circuit),
            stride=st,
            settle_ticks=int(settle_ticks),
            version=eff_ver,
        )

    def cross_version(
        self,
        circuit: Any,
        spec: str,
        versions: Optional[Sequence[str]] = None,
        settle_ticks: Optional[int] = None,
        require_drc: bool = True,
    ) -> Dict[str, Any]:
        eff_vers = (
            [_validate_version_id(str(v)) or str(v) for v in versions]
            if versions is not None
            else None
        )
        return self._srv.engine.verify_cross_version(
            self._srv._resolve_circuit(circuit),
            spec=spec,
            versions=eff_vers,
            settle_ticks=settle_ticks,
            require_drc=bool(require_drc),
        )

    def trials(
        self,
        circuit: Any,
        trials: List[Dict[str, Any]],
        version: Optional[str] = None,
        max_threads: Optional[int] = 16,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        total_tr = max(1, len(trials or []))
        self._srv.emit_progress(0, total_tr, f"run_trials starting ({total_tr} trial(s))")
        rep = self._srv.engine.run_trials(
            self._srv._resolve_circuit(circuit),
            trials=trials,
            version=eff_ver,
            max_threads=int(max_threads) if max_threads is not None else 16,
            world_seed=world_seed,
        )
        self._srv.emit_progress(total_tr, total_tr, f"run_trials complete ({rep.get('passed', 0)}/{total_tr} passed)")
        return rep

    def fsm(
        self,
        circuit: Any,
        fsm: Dict[str, Any],
        max_states: int = 256,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.verify_fsm(
            self._srv._resolve_circuit(circuit),
            fsm=fsm,
            max_states=int(max_states),
            version=eff_ver,
        )

    def temporal(
        self,
        circuit: Any,
        schedule: List[Dict[str, Any]],
        total_ticks: int,
        properties: List[Dict[str, Any]],
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.verify_temporal(
            self._srv._resolve_circuit(circuit),
            schedule=schedule,
            total_ticks=int(total_ticks),
            properties=properties,
            version=eff_ver,
        )

    def physics(
        self,
        circuit: Any,
        assertions: List[Dict[str, Any]],
        schedule: Optional[List[Dict[str, Any]]] = None,
        total_ticks: int = 120,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.verify_physics(
            self._srv._resolve_circuit(circuit),
            assertions=assertions,
            schedule=schedule,
            total_ticks=int(total_ticks),
            version=eff_ver,
            world_seed=world_seed,
            environment=environment,
        )

    def bedrock_determinism(
        self,
        circuit: Any,
        spec: str,
        trials: int = 16,
        settle_ticks: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.verify_bedrock_determinism(
            self._srv._resolve_circuit(circuit),
            spec=spec,
            trials=int(trials),
            settle_ticks=int(settle_ticks) if settle_ticks is not None else None,
        )

    bedrock = bedrock_determinism

    def diff_versions(
        self,
        circuit: Any,
        versions: Optional[Sequence[str]] = None,
        ticks: int = 40,
        actions: Optional[List[Dict[str, Any]]] = None,
        seed: int = 0,
    ) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        ver_list = [_validate_version_id(str(v)) or str(v) for v in (versions if versions else ["java_1_21_4", "java_26_1", "bedrock_1_21"])]
        if not ver_list:
            raise ValueError("diff_versions requires at least one Minecraft version.")
        total_ticks = max(0, int(ticks))
        seed_val = int(seed)
        baseline_ver = ver_list[0]

        ver_meta: Dict[str, Dict[str, Any]] = {}
        try:
            for vm in self._srv.engine.list_versions():
                vk = str(vm.get("version") or vm.get("id") or "")
                if vk:
                    ver_meta[vk] = vm
        except Exception:
            pass

        def _snap_from_state(st: Dict[str, Any]) -> Dict[str, Any]:
            bmap: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
            for b in st.get("blocks") or []:
                pos = b.get("pos")
                if pos and len(pos) >= 3:
                    bmap[(int(pos[0]), int(pos[1]), int(pos[2]))] = _block_state_sig(b) or {}
            ents = st.get("entities") or []
            return {
                "blocks": bmap,
                "outputs": dict(st.get("outputs") or {}),
                "entity_count": len(ents),
                "entity_sig": _entity_state_sig(ents),
                "inventory_sig": _inventory_state_sig(st.get("inventories") or []),
            }

        def _snaps_equal(a: Dict[str, Any], b: Dict[str, Any]) -> bool:
            return (
                a["blocks"] == b["blocks"]
                and a["outputs"] == b["outputs"]
                and a["entity_sig"] == b["entity_sig"]
                and a["inventory_sig"] == b["inventory_sig"]
            )

        tids: Dict[str, int] = {}
        snap_cache: Dict[str, Dict[int, Dict[str, Any]]] = {v: {} for v in ver_list}
        rpc_seeks = 0

        try:
            for ver in ver_list:
                tl = self._srv.engine.timeline_open(
                    c,
                    version=ver,
                    keyframe_interval=max(4, min(16, total_ticks or 4)),
                    bedrock_seed=seed_val,
                    actions=actions or [],
                    world_seed=seed_val,
                )
                tid = int(tl["timeline_id"])
                tids[ver] = tid
                st0 = tl.get("state") or self._srv.engine.timeline_state(tid)
                snap_cache[ver][0] = _snap_from_state(st0)

            def _get_snap(ver: str, gt_val: int) -> Dict[str, Any]:
                nonlocal rpc_seeks
                cached = snap_cache[ver].get(gt_val)
                if cached is not None:
                    return cached
                rpc_seeks += 1
                st = self._srv.engine.timeline_seek(tids[ver], gt_val)
                sn = _snap_from_state(st)
                snap_cache[ver][gt_val] = sn
                return sn

            # Step 1: Endpoint check at total_ticks (just 1 seek per version!)
            base_end = _get_snap(baseline_ver, total_ticks)
            base_meta = ver_meta.get(baseline_ver, {})
            meta_ignore = {"version", "id", "name", "display_name", "label", "description", "era", "release_year", "notes"}

            diffs: List[Dict[str, Any]] = []
            for ver in ver_list[1:]:
                var_end = _get_snap(ver, total_ticks)
                base0 = snap_cache[baseline_ver][0]
                var0 = snap_cache[ver][0]

                first_diff_gt: Optional[int] = None
                if not _snaps_equal(base0, var0):
                    first_diff_gt = 0
                elif not _snaps_equal(base_end, var_end):
                    # Binary search on (0, total_ticks] via timeline_seek (<= ceil(log2(ticks)) calls!)
                    lo, hi = 0, total_ticks
                    while lo + 1 < hi:
                        mid = (lo + hi) // 2
                        if _snaps_equal(_get_snap(baseline_ver, mid), _get_snap(ver, mid)):
                            lo = mid
                        else:
                            hi = mid
                    first_diff_gt = hi

                changed_blocks: List[Dict[str, Any]] = []
                total_changed_blocks = 0
                output_deltas: Dict[str, Dict[str, Any]] = {}
                ent_delta_at_first = 0
                entity_state_deltas: Dict[str, Any] = {}
                inventory_deltas: List[Dict[str, Any]] = []

                if first_diff_gt is not None:
                    bs = _get_snap(baseline_ver, first_diff_gt)
                    vs = _get_snap(ver, first_diff_gt)
                    all_coords = sorted(set(bs["blocks"].keys()) | set(vs["blocks"].keys()))
                    for p in all_coords:
                        bb = bs["blocks"].get(p)
                        vb = vs["blocks"].get(p)
                        if bb != vb:
                            total_changed_blocks += 1
                            if len(changed_blocks) < 32:
                                changed_blocks.append(
                                    {"pos": [p[0], p[1], p[2]], "baseline": bb, "variant": vb}
                                )
                    all_ports = sorted(set(bs["outputs"].keys()) | set(vs["outputs"].keys()))
                    for pk in all_ports:
                        if bs["outputs"].get(pk) != vs["outputs"].get(pk):
                            output_deltas[pk] = {
                                "baseline": bs["outputs"].get(pk),
                                "variant": vs["outputs"].get(pk),
                            }
                    ent_delta_at_first = int(vs["entity_count"]) - int(bs["entity_count"])
                    if bs["entity_sig"] != vs["entity_sig"]:
                        entity_state_deltas = {
                            "baseline": [list(t) for t in bs["entity_sig"][:16]],
                            "variant": [list(t) for t in vs["entity_sig"][:16]],
                        }
                    if bs["inventory_sig"] != vs["inventory_sig"]:
                        inv_coords = sorted(set(bs["inventory_sig"].keys()) | set(vs["inventory_sig"].keys()))
                        for ip in inv_coords:
                            ib = bs["inventory_sig"].get(ip, [])
                            iv = vs["inventory_sig"].get(ip, [])
                            if ib != iv and len(inventory_deltas) < 16:
                                inventory_deltas.append(
                                    {
                                        "pos": [ip[0], ip[1], ip[2]],
                                        "baseline": [list(s) for s in ib],
                                        "variant": [list(s) for s in iv],
                                    }
                                )

                final_output_deltas: Dict[str, Dict[str, Any]] = {}
                all_final_ports = sorted(set(base_end["outputs"].keys()) | set(var_end["outputs"].keys()))
                for pk in all_final_ports:
                    if base_end["outputs"].get(pk) != var_end["outputs"].get(pk):
                        final_output_deltas[pk] = {
                            "baseline": base_end["outputs"].get(pk),
                            "variant": var_end["outputs"].get(pk),
                        }
                final_ent_delta = int(var_end["entity_count"]) - int(base_end["entity_count"])

                var_meta = ver_meta.get(ver, {})
                divergent_flags: Dict[str, Dict[str, Any]] = {}
                rule_notes: List[str] = []
                for fk in sorted(set(base_meta.keys()) | set(var_meta.keys())):
                    if fk in meta_ignore:
                        continue
                    bv = base_meta.get(fk)
                    vv = var_meta.get(fk)
                    if bv != vv:
                        divergent_flags[fk] = {"baseline": bv, "variant": vv}
                        desc = _VERSION_RULE_DESCRIPTIONS.get(fk)
                        if desc:
                            rule_notes.append(f"{fk} ({bv} -> {vv}): {desc}")
                        else:
                            rule_notes.append(f"{fk}: {bv} -> {vv}")

                identical = (
                    first_diff_gt is None
                    and not final_output_deltas
                    and final_ent_delta == 0
                    and base_end["entity_sig"] == var_end["entity_sig"]
                    and base_end["inventory_sig"] == var_end["inventory_sig"]
                )
                if identical:
                    expl = f"{ver} matches {baseline_ver} across GT 0..{total_ticks}."
                else:
                    parts_e = [f"{ver} diverges from {baseline_ver} starting at GT {first_diff_gt}"]
                    if total_changed_blocks:
                        parts_e.append(f"{total_changed_blocks} block(s) differ")
                    if output_deltas or final_output_deltas:
                        parts_e.append(f"output deltas={output_deltas or final_output_deltas}")
                    if entity_state_deltas:
                        parts_e.append(f"entity state differs (count delta={final_ent_delta:+d})")
                    elif ent_delta_at_first or final_ent_delta:
                        parts_e.append(f"entity delta={final_ent_delta:+d}")
                    if inventory_deltas:
                        parts_e.append(f"{len(inventory_deltas)} container inventory diff(s)")
                    if rule_notes:
                        parts_e.append("differing rule flags: " + "; ".join(rule_notes[:5]))
                    expl = "; ".join(parts_e) + "."

                diffs.append(
                    {
                        "version": ver,
                        "identical": identical,
                        "first_diff_gt": first_diff_gt,
                        "total_changed_blocks": total_changed_blocks,
                        "changed_blocks": changed_blocks,
                        "output_deltas": output_deltas,
                        "final_output_deltas": final_output_deltas,
                        "entity_count_delta": ent_delta_at_first if first_diff_gt is not None else final_ent_delta,
                        "final_entity_count_delta": final_ent_delta,
                        "entity_state_deltas": entity_state_deltas,
                        "inventory_deltas": inventory_deltas,
                        "divergent_rule_flags": divergent_flags,
                        "explanation": expl,
                    }
                )
        finally:
            for tid in tids.values():
                try:
                    self._srv.engine.timeline_close(tid)
                except Exception:
                    pass

        all_identical = all(d["identical"] for d in diffs)
        divergent_vers = [d["version"] for d in diffs if not d["identical"]]
        summary = (
            f"All {len(ver_list)} versions match {baseline_ver} across GT 0..{total_ticks}."
            if all_identical
            else f"Behavioral divergence vs {baseline_ver} detected in: {', '.join(divergent_vers)}."
        )
        return {
            "circuit": c.get("name", "circuit"),
            "baseline": baseline_ver,
            "versions": ver_list,
            "ticks": total_ticks,
            "seed": seed_val,
            "rpc_seeks": rpc_seeks,
            "all_identical": all_identical,
            "baseline_final_outputs": base_end["outputs"],
            "baseline_final_entity_count": base_end["entity_count"],
            "diffs": diffs,
            "summary": summary,
        }

    def parity_matrix(
        self,
        circuit: Any,
        spec: Optional[str] = None,
        versions: Optional[Sequence[str]] = None,
        ticks: int = 40,
        actions: Optional[List[Dict[str, Any]]] = None,
        seed: int = 0,
    ) -> Dict[str, Any]:
        """Unified cross-version parity matrix combining spec-free `diff_versions`, optional `cross_version`, and `circuit.lint` portability findings."""
        c = self._srv._resolve_circuit(circuit)
        ver_list = [
            _validate_version_id(str(v)) or str(v)
            for v in (versions if versions else ["java_1_21_4", "java_26_1", "bedrock_1_21"])
        ]
        if not ver_list:
            raise ValueError("parity_matrix requires at least one Minecraft version.")
        baseline_ver = ver_list[0]
        total_steps = len(ver_list) + (2 if (spec is not None and str(spec).strip()) else 1)
        done_steps = 0
        self._srv.emit_progress(0, total_steps, f"parity_matrix starting ({len(ver_list)} versions)")

        diff_rep = self.diff_versions(c, versions=ver_list, ticks=int(ticks), actions=actions, seed=int(seed))
        done_steps += 1
        self._srv.emit_progress(done_steps, total_steps, "parity_matrix behavioral diff complete")
        cv_rep: Optional[Dict[str, Any]] = None
        cv_by_ver: Dict[str, Dict[str, Any]] = {}
        if spec is not None and str(spec).strip():
            cv_rep = self.cross_version(c, spec=str(spec), versions=ver_list)
            for ent in cv_rep.get("entries") or []:
                if isinstance(ent, dict) and ent.get("version"):
                    cv_by_ver[str(ent["version"])] = ent
            done_steps += 1
            self._srv.emit_progress(done_steps, total_steps, "parity_matrix cross_version proof complete")

        lint_by_ver: Dict[str, Dict[str, Any]] = {}
        for ver in ver_list:
            lint_by_ver[ver] = self._srv._rs_api.circuit.lint(c, version=ver)
            done_steps += 1
            self._srv.emit_progress(done_steps, total_steps, f"parity_matrix lint {ver}")
        baseline_lint = lint_by_ver[baseline_ver]

        diff_by_ver = {str(d["version"]): d for d in (diff_rep.get("diffs") or []) if isinstance(d, dict)}
        matrix_rows: List[Dict[str, Any]] = []
        for ver in ver_list:
            is_base = ver == baseline_ver
            d_row = diff_by_ver.get(ver)
            cv_row = cv_by_ver.get(ver)
            l_row = lint_by_ver[ver]
            matrix_rows.append(
                {
                    "version": ver,
                    "is_baseline": is_base,
                    "behavior_identical": True if is_base else bool(d_row["identical"]) if d_row else False,
                    "first_diff_gt": None if is_base else (d_row.get("first_diff_gt") if d_row else None),
                    "spec_verified": bool(cv_row.get("verified")) if cv_row is not None else None,
                    "worst_latency_gt": cv_row.get("worst_latency_gt") if cv_row is not None else None,
                    "drc_valid": bool(l_row.get("valid", True)),
                    "error_count": int(l_row.get("error_count", 0)),
                    "portability_warning_count": int(l_row.get("portability_warning_count", 0)),
                    "portability_warnings": list(l_row.get("portability_warnings") or []),
                    "divergent_rule_flags": {} if is_base else dict((d_row or {}).get("divergent_rule_flags") or {}),
                    "explanation": "Baseline reference." if is_base else str((d_row or {}).get("explanation") or ""),
                }
            )

        all_portability: List[Dict[str, Any]] = []
        port_by_key: Dict[Tuple[str, Optional[Tuple[int, ...]]], Dict[str, Any]] = {}
        for ver in ver_list:
            for pw in lint_by_ver[ver].get("portability_warnings") or []:
                if not isinstance(pw, dict):
                    continue
                pos_raw = pw.get("pos")
                pos_key = tuple(int(v) for v in pos_raw) if isinstance(pos_raw, (list, tuple)) else None
                key = (str(pw.get("code") or ""), pos_key)
                existing = port_by_key.get(key)
                if existing is None:
                    entry = dict(pw)
                    entry["versions"] = [ver]
                    port_by_key[key] = entry
                    all_portability.append(entry)
                elif ver not in existing["versions"]:
                    existing["versions"].append(ver)

        all_behavior = bool(diff_rep.get("all_identical", False))
        all_spec = bool(cv_rep.get("all_verified", False)) if cv_rep is not None else None
        all_drc = all(r["drc_valid"] for r in matrix_rows)
        summary_parts = [
            f"Parity Matrix [{c.get('name', 'circuit')}] across {', '.join(ver_list)}:",
            f"behavior={'IDENTICAL' if all_behavior else 'DIVERGENT'}",
        ]
        if all_spec is not None:
            summary_parts.append(f"spec={'PASS' if all_spec else 'PARTIAL/FAIL'}")
        summary_parts.append(f"drc={'PASS' if all_drc else 'ISSUES'}")
        summary_parts.append(f"portability_findings={len(all_portability)}")

        return {
            "circuit": c.get("name", "circuit"),
            "baseline": baseline_ver,
            "versions": ver_list,
            "spec": spec,
            "ticks": int(ticks),
            "seed": int(seed),
            "all_identical_behavior": all_behavior,
            "all_spec_verified": all_spec,
            "all_drc_valid": all_drc,
            "matrix": matrix_rows,
            "portability_findings": all_portability,
            "lint_summary": baseline_lint.get("summary", ""),
            "diff_versions": diff_rep,
            "cross_version": cv_rep,
            "summary": " | ".join(summary_parts),
        }

    def delay_matrix(
        self,
        circuit_id: Any,
        settle_ticks: int = 32,
        version: Optional[str] = None,
        max_inputs: int = 6,
        transition_matrix: bool = False,
        analog_levels: Optional[Sequence[int]] = None,
        custom_vectors: Optional[Sequence[Dict[str, int]]] = None,
    ) -> Dict[str, Any]:
        """Exhaustively simulate input vectors to measure truth table, critical-path GT latency, hazards, and optional Hamming-1 transition delays."""
        eff_ver = _validate_version_id(version)
        c = self._srv._resolve_circuit(circuit_id)
        return self._srv.engine.propagation_matrix(
            c,
            max_inputs=int(max_inputs),
            settle_ticks=int(settle_ticks),
            version=eff_ver,
            transition_matrix=bool(transition_matrix),
            analog_levels=analog_levels,
            custom_vectors=custom_vectors,
        )


_BATCH_SUPPORTED_EXTS = frozenset(
    {".litematic", ".schem", ".schematic", ".mcstructure", ".nbt", ".mcfunction", ".json", ".zip"}
)


def _discover_batch_files(
    paths_or_dir: Any,
    *,
    pattern: str = "*",
    recursive: bool = True,
    trials_suffix: str = ".trials.json",
) -> List[Path]:
    """Discover supported schematic & circuit files, excluding sidecar `.trials.json` and `.spec.json` files."""
    if isinstance(paths_or_dir, (str, Path)):
        raw_items: List[Any] = [paths_or_dir]
    elif isinstance(paths_or_dir, Iterable):
        raw_items = list(paths_or_dir)
    else:
        raise TypeError(f"Expected path, directory, glob string, or sequence of paths; got {type(paths_or_dir).__name__}")

    tsuf_low = str(trials_suffix or ".trials.json").lower()

    def _is_circuit_candidate(p: Path) -> bool:
        if not p.is_file():
            return False
        name_low = p.name.lower()
        if tsuf_low and name_low.endswith(tsuf_low):
            return False
        if name_low.endswith(".spec.json"):
            return False
        return p.suffix.lower() in _BATCH_SUPPORTED_EXTS

    discovered: List[Path] = []
    seen: set = set()

    def _add(p: Path) -> None:
        rp = p.resolve()
        if rp not in seen and _is_circuit_candidate(p):
            seen.add(rp)
            discovered.append(p)

    pat = str(pattern or "*")
    for item in raw_items:
        s = str(item)
        p = Path(s)
        if any(ch in s for ch in ("*", "?", "[")) and not p.exists():
            for match_s in sorted(_glob.glob(s, recursive=bool(recursive))):
                mp = Path(match_s)
                if mp.is_file():
                    _add(mp)
        elif p.is_file():
            _add(p)
        elif p.is_dir():
            it = p.rglob("*") if recursive else p.glob("*")
            for cand in sorted(it):
                if cand.is_file() and fnmatch.fnmatch(cand.name, pat):
                    _add(cand)
        else:
            raise FileNotFoundError(f"Batch test path not found: {item}")

    discovered.sort(key=lambda x: str(x.resolve()).lower())
    return discovered


def _load_sidecar_test_config(fpath: Path, trials_suffix: str) -> Dict[str, Any]:
    """Load optional sidecar `<stem>.trials.json` / `<stem>.spec.json` metadata alongside a schematic."""
    out: Dict[str, Any] = {}
    tsuf = str(trials_suffix or ".trials.json")
    candidates_trials = [
        fpath.with_name(fpath.stem + tsuf),
        fpath.with_name(fpath.name + tsuf),
    ]
    for tp in candidates_trials:
        if tp.exists() and tp.is_file():
            raw = json.loads(tp.read_text(encoding="utf-8"))
            if isinstance(raw, list):
                out["trials"] = raw
            elif isinstance(raw, dict):
                if isinstance(raw.get("trials"), list):
                    out["trials"] = raw["trials"]
                if isinstance(raw.get("spec"), str) and raw["spec"].strip():
                    out["spec"] = raw["spec"].strip()
                if raw.get("version"):
                    out["version"] = str(raw["version"])
                if raw.get("settle_ticks") is not None:
                    out["settle_ticks"] = int(raw["settle_ticks"])
                if isinstance(raw.get("versions"), list):
                    out["versions"] = [str(v) for v in raw["versions"]]
                if raw.get("ticks") is not None:
                    out["ticks"] = int(raw["ticks"])
                if isinstance(raw.get("actions"), list):
                    out["actions"] = raw["actions"]
                if raw.get("golden_vcd") is not None:
                    out["golden_vcd"] = raw["golden_vcd"]
                if raw.get("max_dead_wires") is not None:
                    out["max_dead_wires"] = int(raw["max_dead_wires"])
                if raw.get("max_chunk_crossings") is not None:
                    out["max_chunk_crossings"] = int(raw["max_chunk_crossings"])
                if raw.get("world_seed") is not None:
                    out["world_seed"] = int(raw["world_seed"])
                if raw.get("tolerance_gt") is not None:
                    out["tolerance_gt"] = int(raw["tolerance_gt"])
            out["trials_file"] = str(tp)
            break

    candidates_spec = [
        fpath.with_name(fpath.stem + ".spec.json"),
        fpath.with_name(fpath.name + ".spec.json"),
    ]
    for sp in candidates_spec:
        if sp.exists() and sp.is_file():
            raw_s = json.loads(sp.read_text(encoding="utf-8"))
            if isinstance(raw_s, dict):
                if isinstance(raw_s.get("spec"), str) and raw_s["spec"].strip() and "spec" not in out:
                    out["spec"] = raw_s["spec"].strip()
                if isinstance(raw_s.get("trials"), list) and "trials" not in out:
                    out["trials"] = raw_s["trials"]
                if raw_s.get("version") and "version" not in out:
                    out["version"] = str(raw_s["version"])
                if raw_s.get("settle_ticks") is not None and "settle_ticks" not in out:
                    out["settle_ticks"] = int(raw_s["settle_ticks"])
                if isinstance(raw_s.get("versions"), list) and "versions" not in out:
                    out["versions"] = [str(v) for v in raw_s["versions"]]
                if raw_s.get("ticks") is not None and "ticks" not in out:
                    out["ticks"] = int(raw_s["ticks"])
                if isinstance(raw_s.get("actions"), list) and "actions" not in out:
                    out["actions"] = raw_s["actions"]
                if raw_s.get("golden_vcd") is not None and "golden_vcd" not in out:
                    out["golden_vcd"] = raw_s["golden_vcd"]
                if raw_s.get("max_dead_wires") is not None and "max_dead_wires" not in out:
                    out["max_dead_wires"] = int(raw_s["max_dead_wires"])
                if raw_s.get("max_chunk_crossings") is not None and "max_chunk_crossings" not in out:
                    out["max_chunk_crossings"] = int(raw_s["max_chunk_crossings"])
                if raw_s.get("world_seed") is not None and "world_seed" not in out:
                    out["world_seed"] = int(raw_s["world_seed"])
                if raw_s.get("tolerance_gt") is not None and "tolerance_gt" not in out:
                    out["tolerance_gt"] = int(raw_s["tolerance_gt"])
            elif isinstance(raw_s, str) and raw_s.strip() and "spec" not in out:
                out["spec"] = raw_s.strip()
            out["spec_file"] = str(sp)
            break
    return out


def format_batch_junit_xml(report: Dict[str, Any]) -> str:
    """Serialize a `batch_test_files` CI report dict to JUnit XML using stdlib `xml.etree.ElementTree`."""
    results = list(report.get("results") or [])
    total = int(report.get("total", len(results)))
    failures = int(report.get("failed_count", sum(1 for r in results if not r.get("passed"))))
    total_s = float(report.get("elapsed_ms", 0.0)) / 1000.0

    root = _ET.Element(
        "testsuites",
        {
            "name": "rsforge-batch-ci",
            "tests": str(total),
            "failures": str(failures),
            "time": f"{total_s:.4f}",
        },
    )
    suite = _ET.SubElement(
        root,
        "testsuite",
        {
            "name": "rsforge.batch",
            "tests": str(total),
            "failures": str(failures),
            "time": f"{total_s:.4f}",
        },
    )
    for r in results:
        tc = _ET.SubElement(
            suite,
            "testcase",
            {
                "classname": "rsforge.batch",
                "name": str(r.get("name") or r.get("file") or "unnamed"),
                "time": f"{float(r.get('elapsed_ms', 0.0)) / 1000.0:.4f}",
            },
        )
        if not r.get("passed"):
            fail_msgs = [str(m) for m in (r.get("failures") or [])]
            msg = fail_msgs[0] if fail_msgs else "Verification failed"
            f_el = _ET.SubElement(tc, "failure", {"message": msg})
            f_el.text = "\n".join(fail_msgs) if fail_msgs else msg
    return '<?xml version="1.0" encoding="utf-8"?>\n' + _ET.tostring(root, encoding="unicode")


def batch_test_files(
    paths_or_dir: Any,
    *,
    engine: Optional[RedstoneEngine] = None,
    pattern: str = "*",
    recursive: bool = True,
    version: str = "java_1_21_4",
    run_lint: bool = True,
    cross_version: bool = False,
    trials_suffix: str = ".trials.json",
    max_threads: int = 8,
    fail_fast: bool = False,
    disallow_loops: bool = False,
    max_push_violations: Optional[int] = None,
    max_critical_path_gt: Optional[int] = None,
    progress_cb: Optional[Any] = None,
) -> Dict[str, Any]:
    """Discover and CI-test schematics/circuits across a directory, glob, or path list.

    Loads each file via `load_any_schematic`, runs DRC/portability lint (when `run_lint=True`),
    runs inline or sidecar (`<stem>.trials.json`, `<stem>.spec.json`) specs & parallel trials,
    enforces optional CI gates (`disallow_loops`, `max_push_violations`, `max_critical_path_gt`),
    and optionally runs cross-version verification or behavioral diff.
    """
    t0 = time.perf_counter()
    eff_default_ver = str(_validate_version_id(version) or "java_1_21_4")
    files = _discover_batch_files(
        paths_or_dir,
        pattern=pattern,
        recursive=recursive,
        trials_suffix=trials_suffix,
    )

    results: List[Dict[str, Any]] = []
    passed_count = 0
    failed_count = 0
    skipped_count = 0
    stopped_early = False

    if callable(progress_cb):
        progress_cb(0, max(1, len(files)), f"batch_test_files starting ({len(files)} file(s))")

    srv = RedstoneMcpServer(mode="code", engine=engine)
    try:
        for file_idx, fpath in enumerate(files, start=1):
            ft0 = time.perf_counter()
            file_failures: List[str] = []
            file_warnings: List[str] = []
            checks: Dict[str, Any] = {}
            circuit_name = fpath.stem
            block_count = 0
            file_ver = eff_default_ver

            try:
                circuit = load_any_schematic(fpath)
                if not isinstance(circuit, dict) or not isinstance(circuit.get("blocks"), list):
                    raise ValueError(f"Loaded object from {fpath.name} is not a valid circuit dict with 'blocks' list.")
                circuit_name = str(circuit.get("name") or fpath.stem)
                block_count = len(circuit.get("blocks") or [])
                sidecar = _load_sidecar_test_config(fpath, trials_suffix)
                file_ver = str(_validate_version_id(sidecar.get("version") or eff_default_ver) or eff_default_ver)

                # 1. DRC / Portability lint
                if run_lint:
                    lint_rep = srv._rs_api.circuit.lint(circuit, version=file_ver)
                    checks["lint"] = {
                        "valid": bool(lint_rep.get("valid", True)),
                        "error_count": int(lint_rep.get("error_count", 0)),
                        "warning_count": int(lint_rep.get("warning_count", 0)),
                        "portability_warning_count": int(lint_rep.get("portability_warning_count", 0)),
                        "summary": str(lint_rep.get("summary") or ""),
                    }
                    if not lint_rep.get("valid", True):
                        errs = lint_rep.get("errors") or []
                        msg = errs[0].get("message") if errs and isinstance(errs[0], dict) else lint_rep.get("summary", "DRC lint failed")
                        file_failures.append(f"lint: {msg}")
                    for w in lint_rep.get("warnings") or []:
                        if isinstance(w, dict) and w.get("message"):
                            file_warnings.append(str(w["message"]))

                # 2. Inline or sidecar spec
                spec_str = sidecar.get("spec")
                if not spec_str and isinstance(circuit.get("spec"), str) and circuit["spec"].strip():
                    spec_str = circuit["spec"].strip()
                settle_ticks = sidecar.get("settle_ticks", circuit.get("settle_ticks"))
                cv_versions = sidecar.get("versions")

                if spec_str:
                    if cross_version:
                        cv_rep = srv.engine.verify_cross_version(
                            circuit,
                            spec=spec_str,
                            versions=cv_versions,
                            settle_ticks=int(settle_ticks) if settle_ticks is not None else None,
                            require_drc=bool(run_lint),
                        )
                        checks["cross_version"] = {
                            "spec": spec_str,
                            "all_verified": bool(cv_rep.get("all_verified")),
                            "entries": len(cv_rep.get("entries") or []),
                        }
                        if not cv_rep.get("all_verified"):
                            bad = [e["version"] for e in (cv_rep.get("entries") or []) if not e.get("verified")]
                            file_failures.append(f"cross_version spec '{spec_str}' failed on: {', '.join(bad)}")
                    else:
                        tt_rep = srv.engine.verify_truth_table(
                            circuit,
                            spec=spec_str,
                            settle_ticks=int(settle_ticks) if settle_ticks is not None else None,
                            require_drc=bool(run_lint),
                            version=file_ver,
                        )
                        checks["spec"] = {
                            "spec": spec_str,
                            "verified": bool(tt_rep.get("verified")),
                            "accuracy": tt_rep.get("accuracy"),
                            "worst_latency_gt": tt_rep.get("worst_latency_gt"),
                        }
                        if not tt_rep.get("verified"):
                            file_failures.append(f"spec '{spec_str}' failed: {tt_rep.get('counterexamples') or 'mismatch'}")

                # 3. Inline or sidecar parallel trials
                trials_list = sidecar.get("trials")
                if not trials_list and isinstance(circuit.get("trials"), list):
                    trials_list = circuit["trials"]
                if trials_list:
                    tr_rep = srv.engine.run_trials(
                        circuit,
                        trials=trials_list,
                        version=file_ver,
                        max_threads=int(max_threads),
                    )
                    checks["trials"] = {
                        "total": int(tr_rep.get("total", len(trials_list))),
                        "passed": int(tr_rep.get("passed", 0)),
                        "failed": int(tr_rep.get("failed", 0)),
                    }
                    if int(tr_rep.get("failed", 0)) > 0:
                        failed_names = [
                            str(o.get("name") or "trial")
                            for o in (tr_rep.get("outcomes") or [])
                            if isinstance(o, dict) and not o.get("passed")
                        ]
                        file_failures.append(
                            f"trials failed ({tr_rep.get('failed')}/{tr_rep.get('total')}): {', '.join(failed_names)}"
                        )

                # 4. Spec-free cross-version behavioral diff when cross_version=True and no spec given
                if cross_version and not spec_str:
                    diff_vers = cv_versions or ["java_1_21_4", "java_26_1", "bedrock_1_21"]
                    dv_rep = srv._rs_api.verify.diff_versions(
                        circuit,
                        versions=diff_vers,
                        ticks=int(sidecar.get("ticks", 20)),
                        actions=sidecar.get("actions"),
                    )
                    checks["cross_version_diff"] = {
                        "baseline": dv_rep.get("baseline"),
                        "versions": dv_rep.get("versions"),
                        "all_identical": bool(dv_rep.get("all_identical")),
                        "summary": str(dv_rep.get("summary") or ""),
                    }
                    if not dv_rep.get("all_identical"):
                        div_v = [
                            f"{d['version']}@GT{d['first_diff_gt']}"
                            for d in (dv_rep.get("diffs") or [])
                            if not d.get("identical")
                        ]
                        file_failures.append(f"cross_version behavioral diff: {', '.join(div_v)}")

                # 5. Wave 18 CI Gate: optional golden_vcd waveform verification
                raw_gvcd = sidecar.get("golden_vcd")
                if raw_gvcd is not None:
                    if isinstance(raw_gvcd, dict):
                        vcd_rel = str(raw_gvcd.get("path") or raw_gvcd.get("vcd") or "")
                        vcd_ticks = int(raw_gvcd["ticks"]) if raw_gvcd.get("ticks") is not None else sidecar.get("ticks")
                        vcd_actions = raw_gvcd.get("actions") if raw_gvcd.get("actions") is not None else sidecar.get("actions")
                        vcd_ports = raw_gvcd.get("ports")
                        vcd_tol = int(raw_gvcd.get("tolerance_gt", sidecar.get("tolerance_gt", 0)))
                    else:
                        vcd_rel = str(raw_gvcd)
                        vcd_ticks = sidecar.get("ticks")
                        vcd_actions = sidecar.get("actions")
                        vcd_ports = None
                        vcd_tol = int(sidecar.get("tolerance_gt", 0))
                    vcd_p = Path(vcd_rel)
                    if not vcd_p.is_absolute():
                        vcd_p = fpath.parent / vcd_p
                    gv_rep = srv.engine.verify_golden_vcd(
                        circuit,
                        vcd_p,
                        ticks=int(vcd_ticks) if vcd_ticks is not None else None,
                        actions=vcd_actions,
                        version=file_ver,
                        ports=vcd_ports,
                        world_seed=sidecar.get("world_seed"),
                        tolerance_gt=vcd_tol,
                    )
                    checks["golden_vcd"] = {
                        "path": str(vcd_p),
                        "match": bool(gv_rep["match"]),
                        "mismatch_count": int(gv_rep["mismatch_count"]),
                        "first_mismatch": gv_rep["first_mismatch"],
                        "summary": str(gv_rep["summary"]),
                    }
                    if not gv_rep["match"]:
                        file_failures.append(f"golden_vcd: {gv_rep['summary']}")

                # 6. Wave 18 CI Gate: optional max_dead_wires netlist DRC gate
                if sidecar.get("max_dead_wires") is not None:
                    max_dw = int(sidecar["max_dead_wires"])
                    net_rep_ci = analyze_redstone_nets(circuit)
                    dw_cnt = int((net_rep_ci.get("stats") or {}).get("dead_wire_count", 0))
                    dw_ok = dw_cnt <= max_dw
                    checks["dead_wires"] = {"count": dw_cnt, "max": max_dw, "passed": dw_ok}
                    if not dw_ok:
                        file_failures.append(f"max_dead_wires: found {dw_cnt} dead wire(s), max allowed {max_dw}")

                # 7. Wave 18 CI Gate: optional max_chunk_crossings footprint DRC gate
                if sidecar.get("max_chunk_crossings") is not None:
                    max_cc = int(sidecar["max_chunk_crossings"])
                    fp_rep_ci = circuit_footprint(
                        circuit,
                        world_seed=int(sidecar.get("world_seed", 0)),
                        version=file_ver,
                    )
                    cc_cnt = int(fp_rep_ci.get("crossing_count", 0))
                    cc_ok = cc_cnt <= max_cc
                    checks["chunk_crossings"] = {"count": cc_cnt, "max": max_cc, "passed": cc_ok}
                    if not cc_ok:
                        file_failures.append(
                            f"max_chunk_crossings: found {cc_cnt} chunk-boundary crossing(s), max allowed {max_cc}"
                        )

                # 8. Wave 19 CI Gate: disallow_loops
                eff_disallow_loops = bool(disallow_loops or sidecar.get("disallow_loops", False))
                if eff_disallow_loops:
                    lp_rep_ci = detect_combinational_loops(circuit)
                    lp_cnt = int(lp_rep_ci.get("loop_count", 0))
                    lp_ok = lp_cnt == 0
                    checks["loops"] = {
                        "has_loops": bool(lp_rep_ci.get("has_loops", False)),
                        "loop_count": lp_cnt,
                        "min_period_gt": lp_rep_ci.get("min_period_gt"),
                        "passed": lp_ok,
                    }
                    if not lp_ok:
                        file_failures.append(
                            f"disallow_loops: found {lp_cnt} combinational loop(s) (min_period_gt={lp_rep_ci.get('min_period_gt')})"
                        )

                # 9. Wave 19 CI Gate: max_push_violations
                eff_max_push = (
                    int(max_push_violations)
                    if max_push_violations is not None
                    else (int(sidecar["max_push_violations"]) if sidecar.get("max_push_violations") is not None else None)
                )
                if eff_max_push is not None:
                    pc_rep_ci = check_piston_push_chains(circuit)
                    pv_cnt = int(pc_rep_ci.get("violation_count", 0))
                    pv_ok = pv_cnt <= eff_max_push
                    checks["piston_push_chains"] = {
                        "piston_count": int(pc_rep_ci.get("piston_count", 0)),
                        "violation_count": pv_cnt,
                        "max_allowed": eff_max_push,
                        "passed": pv_ok,
                    }
                    if not pv_ok:
                        file_failures.append(
                            f"max_push_violations: found {pv_cnt} piston push-chain violation(s), max allowed {eff_max_push}"
                        )

                # 10. Wave 19 CI Gate: max_critical_path_gt (STA)
                eff_max_crit = (
                    int(max_critical_path_gt)
                    if max_critical_path_gt is not None
                    else (int(sidecar["max_critical_path_gt"]) if sidecar.get("max_critical_path_gt") is not None else None)
                )
                if eff_max_crit is not None:
                    sta_rep_ci = analyze_timing_paths(circuit, target_gt=eff_max_crit)
                    cp_gt = int(sta_rep_ci.get("critical_path_gt", 0))
                    cp_ok = cp_gt <= eff_max_crit
                    checks["timing"] = {
                        "critical_path_gt": cp_gt,
                        "target_gt": eff_max_crit,
                        "worst_slack_gt": sta_rep_ci.get("worst_slack_gt"),
                        "skew_warning_count": int(sta_rep_ci.get("skew_warning_count", 0)),
                        "passed": cp_ok,
                    }
                    if not cp_ok:
                        file_failures.append(
                            f"max_critical_path_gt: critical path {cp_gt} GT exceeds max allowed {eff_max_crit} GT"
                        )

            except Exception as exc:
                file_failures.append(f"error: {exc}")

            file_passed = len(file_failures) == 0
            if file_passed:
                passed_count += 1
            else:
                failed_count += 1

            f_ms = (time.perf_counter() - ft0) * 1000.0
            results.append(
                {
                    "file": str(fpath.resolve()),
                    "name": fpath.name,
                    "circuit_name": circuit_name,
                    "format": fpath.suffix.lstrip(".").lower(),
                    "version": file_ver,
                    "passed": file_passed,
                    "elapsed_ms": round(f_ms, 2),
                    "block_count": block_count,
                    "checks": checks,
                    "failures": file_failures,
                    "warnings": file_warnings,
                }
            )
            if callable(progress_cb):
                progress_cb(file_idx, max(1, len(files)), f"tested {fpath.name} ({'PASS' if file_passed else 'FAIL'})")
            if fail_fast and not file_passed:
                stopped_early = True
                skipped_count = max(0, len(files) - len(results))
                break
    finally:
        srv.close()

    total_ms = (time.perf_counter() - t0) * 1000.0
    all_passed = (failed_count == 0)
    return {
        "passed": all_passed,
        "total": len(results),
        "discovered": len(files),
        "passed_count": passed_count,
        "failed_count": failed_count,
        "skipped_count": skipped_count,
        "version": eff_default_ver,
        "run_lint": bool(run_lint),
        "cross_version": bool(cross_version),
        "stopped_early": stopped_early,
        "elapsed_ms": round(total_ms, 2),
        "results": results,
        "summary": (
            f"Batch CI: {passed_count}/{len(results)} passed ({failed_count} failed"
            + (f", {skipped_count} skipped" if skipped_count else "")
            + f") in {total_ms:.1f} ms"
        ),
    }


class _RsTrialsNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def batch_files(
        self,
        paths_or_dir: Any,
        pattern: str = "*",
        recursive: bool = True,
        version: str = "java_1_21_4",
        run_lint: bool = True,
        cross_version: bool = False,
        trials_suffix: str = ".trials.json",
        max_threads: int = 8,
        fail_fast: bool = False,
        disallow_loops: bool = False,
        max_push_violations: Optional[int] = None,
        max_critical_path_gt: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Run batch schematic/circuit CI tests over a directory, glob, or file list."""
        return batch_test_files(
            paths_or_dir,
            engine=self._srv.engine,
            pattern=pattern,
            recursive=bool(recursive),
            version=version,
            run_lint=bool(run_lint),
            cross_version=bool(cross_version),
            trials_suffix=trials_suffix,
            max_threads=int(max_threads),
            fail_fast=bool(fail_fast),
            disallow_loops=bool(disallow_loops),
            max_push_violations=int(max_push_violations) if max_push_violations is not None else None,
            max_critical_path_gt=int(max_critical_path_gt) if max_critical_path_gt is not None else None,
            progress_cb=self._srv.emit_progress,
        )

    def run(
        self,
        circuit: Any,
        trials: List[Dict[str, Any]],
        version: Optional[str] = None,
        max_threads: Optional[int] = 16,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        total_tr = max(1, len(trials or []))
        self._srv.emit_progress(0, total_tr, f"run_trials starting ({total_tr} trial(s))")
        rep = self._srv.engine.run_trials(
            self._srv._resolve_circuit(circuit),
            trials=trials,
            version=eff_ver,
            max_threads=int(max_threads) if max_threads is not None else 16,
            world_seed=world_seed,
        )
        self._srv.emit_progress(total_tr, total_tr, f"run_trials complete ({rep.get('passed', 0)}/{total_tr} passed)")
        return rep

    def sweep_seeds(
        self,
        circuit: Any,
        trial: Dict[str, Any],
        seeds: Iterable[int],
        version: Optional[str] = "java_1_21_4",
        max_threads: Optional[int] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        seed_list = [int(s) for s in seeds]
        if not seed_list:
            return {
                "total": 0,
                "passed": 0,
                "failed": 0,
                "pass_rate": 0.0,
                "failing_seeds": [],
                "results": [],
            }
        base_name = str(trial.get("name") or "trial")
        replicas: List[Dict[str, Any]] = []
        for s in seed_list:
            replica = dict(trial)
            replica["name"] = f"{base_name}_seed_{s}"
            replica["seed"] = s
            replica["world_seed"] = s
            replicas.append(replica)
        rep = self._srv.engine.run_trials(
            self._srv._resolve_circuit(circuit),
            trials=replicas,
            version=eff_ver,
            max_threads=int(max_threads) if max_threads is not None else 16,
        )
        outcomes = list(rep.get("outcomes", []))
        total = int(rep.get("total", len(outcomes)))
        passed = int(rep.get("passed", sum(1 for o in outcomes if o.get("passed"))))
        failed = int(rep.get("failed", total - passed))
        pass_rate = (float(passed) / float(total)) if total > 0 else 0.0
        failing_seeds: List[int] = []
        for idx, o in enumerate(outcomes):
            if not o.get("passed"):
                raw_seed = o.get("seed", seed_list[idx] if idx < len(seed_list) else idx)
                failing_seeds.append(int(raw_seed))
        return {
            "total": total,
            "passed": passed,
            "failed": failed,
            "pass_rate": pass_rate,
            "failing_seeds": failing_seeds,
            "results": outcomes,
        }


class _RsWorldNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def enchanting_offers(
        self,
        item: str,
        xp_seed: int = 0,
        bookshelves: Optional[int] = None,
        version: Optional[str] = None,
        circuit: Any = None,
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.enchanting_offers(
            item,
            xp_seed=xp_seed,
            bookshelves=bookshelves,
            version=_validate_version_id(version) if version is not None else None,
            circuit=self._srv._resolve_circuit(circuit) if circuit is not None else None,
            pos=pos,
        )

    def analyze(
        self,
        circuit: Any,
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.analyze_world_logic(
            self._srv._resolve_circuit(circuit),
            version=eff_ver,
            environment=environment,
        )

    def optimize(
        self,
        circuit: Any,
        objective: str = "spawn_proof",
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
        steps: Optional[int] = None,
        seed: int = 42,
        allow_replace_blocks: bool = False,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.optimize_world_logic(
            self._srv._resolve_circuit(circuit),
            version=eff_ver,
            environment=environment,
            objective=objective,
            steps=int(steps) if steps is not None else None,
            seed=int(seed),
            allow_replace_blocks=bool(allow_replace_blocks),
        )

    def spawn_proof(
        self,
        circuit: Any,
        steps: int = 200,
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """1-call convenience wrapper combining world.analyze + world.optimize(objective='spawn_proof')."""
        c = self._srv._resolve_circuit(circuit)
        eff_ver = _validate_version_id(version)
        before_rep = self._srv.engine.analyze_world_logic(c, version=eff_ver, environment=environment)
        opt_rep = self._srv.engine.optimize_world_logic(
            c,
            version=eff_ver,
            environment=environment,
            objective="spawn_proof",
            steps=int(steps),
        )
        best = opt_rep["best_circuit"]
        after_rep = self._srv.engine.analyze_world_logic(best, version=eff_ver, environment=environment)
        diff = self._srv._rs_api.sim.diff_circuits(c, best)
        if save_as:
            best_saved = copy.deepcopy(best)
            best_saved["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = best_saved
            best = best_saved
        return {
            "saved_as": str(save_as) if save_as else None,
            "is_spawn_proof": int(after_rep.get("total_spawnable_cells", 0)) == 0,
            "before": {
                "total_spawnable_cells": int(before_rep.get("total_spawnable_cells", 0)),
                "interior_spawn_cells": int(before_rep.get("interior_spawn_cells", 0)),
                "leak_spawn_cells": int(before_rep.get("leak_spawn_cells", 0)),
            },
            "after": {
                "total_spawnable_cells": int(after_rep.get("total_spawnable_cells", 0)),
                "interior_spawn_cells": int(after_rep.get("interior_spawn_cells", 0)),
                "leak_spawn_cells": int(after_rep.get("leak_spawn_cells", 0)),
            },
            "blocks_changed": int(opt_rep.get("blocks_changed", 0)),
            "evaluations": int(opt_rep.get("evaluations", 0)),
            "diff": {
                "counts": diff["counts"],
                "added": diff["added"],
                "modified": diff["modified"],
                "removed": diff["removed"],
                "summary": diff["summary"],
            },
            "best_spawn_proof": opt_rep.get("best_spawn_proof"),
            "best_circuit": best,
        }

    def is_slime_chunk(
        self,
        cx: int,
        cz: int,
        seed: int = 0,
        version: str = "java_1_21_4",
    ) -> bool:
        """Exact Mojang Java (`WorldgenRandom.seedSlimeChunk`) & Bedrock MT19937 Slime Chunk test."""
        eff_ver = _validate_version_id(version) or "java_1_21_4"
        return is_slime_chunk(int(cx), int(cz), int(seed), version=eff_ver)

    def find_slime_seeds(
        self,
        cx: int = 0,
        cz: int = 0,
        start_seed: int = 0,
        count: int = 5,
        version: str = "java_1_21_4",
    ) -> List[int]:
        """Find `count` Minecraft world seeds >= `start_seed` where chunk `(cx, cz)` is a Slime Chunk."""
        eff_ver = _validate_version_id(version) or "java_1_21_4"
        return find_slime_seeds(int(cx), int(cz), start_seed=int(start_seed), count=int(count), version=eff_ver)

    def analyze_beacons_conduits(
        self,
        circuit: Any,
        version: Optional[str] = None,
        environment: Optional[Dict[str, Any]] = None,
    ) -> Dict[str, Any]:
        """Analyze Beacon pyramids (level 0..4, sky beam, tint, range) and Conduit frames (water cube, frame blocks, range, hostile attack)."""
        eff_ver = _validate_version_id(version)
        return self._srv.engine.analyze_beacons_conduits(
            self._srv._resolve_circuit(circuit),
            version=eff_ver,
            environment=environment,
        )


class _RsOptimizeNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def hill_climb(
        self,
        circuit: Any,
        spec: Optional[str] = None,
        objective: str = "balanced",
        strategy: str = "hybrid",
        steps: int = 1200,
        restarts: int = 2,
        seed: int = 42,
        versions: Optional[Sequence[str]] = None,
        version: Optional[str] = None,
        tile_stride: Optional[Tuple[int, int, int]] = None,
        editable_bounds: Optional[Tuple[Tuple[int, int, int], Tuple[int, int, int]]] = None,
        vectors: Optional[List[Dict[str, Any]]] = None,
        settle_ticks: Optional[int] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        eff_vers = (
            [_validate_version_id(str(v)) or str(v) for v in versions]
            if versions is not None
            else None
        )
        ts = tuple(int(v) for v in tile_stride) if tile_stride is not None else None
        eb = _normalize_bounds_pair(editable_bounds)
        total_steps = max(1, int(steps))
        self._srv.emit_progress(0, total_steps, f"hill_climb starting ({total_steps} steps, objective={objective})")
        rep = self._srv.engine.hill_climb(
            self._srv._resolve_circuit(circuit),
            spec=spec,
            objective=objective,
            strategy=strategy,
            steps=int(steps),
            restarts=int(restarts),
            seed=int(seed),
            versions=eff_vers,
            version=eff_ver,
            tile_stride=ts,
            editable_bounds=eb,
            vectors=vectors,
            settle_ticks=int(settle_ticks) if settle_ticks is not None else None,
        )
        self._srv.emit_progress(total_steps, total_steps, "hill_climb complete")
        return rep

    def tnt_cannon(
        self,
        circuit: Any,
        target: Tuple[float, float, float],
        steps: int = 40,
        fire_port: str = "FIRE",
        total_ticks: int = 140,
        seed: int = 42,
        max_charge_tnt: Optional[int] = None,
        min_charge_tnt: int = 1,
        restarts: int = 3,
        exhaustive: bool = False,
        max_shots_logged: int = 64,
        reach_tolerance: float = 3.0,
    ) -> Dict[str, Any]:
        tgt = (float(target[0]), float(target[1]), float(target[2]))
        return self._srv.engine.optimize_tnt_cannon(
            self._srv._resolve_circuit(circuit),
            target=tgt,
            fire_port=fire_port,
            total_ticks=int(total_ticks),
            steps=int(steps),
            seed=int(seed),
            max_charge_tnt=int(max_charge_tnt) if max_charge_tnt is not None else None,
            min_charge_tnt=int(min_charge_tnt),
            restarts=int(restarts),
            exhaustive=bool(exhaustive),
            max_shots_logged=int(max_shots_logged),
            reach_tolerance=float(reach_tolerance),
        )


    def mace_loadout(
        self,
        target_health: float = 20.0,
        armor: float = 20.0,
        toughness: float = 12.0,
        protection: int = 16,
        max_height: int = 64,
        critical: bool = True,
        *,
        armor_toughness: Optional[float] = None,
        allow_crit: Optional[bool] = None,
    ) -> Dict[str, Any]:
        eff_toughness = float(armor_toughness) if armor_toughness is not None else float(toughness)
        eff_crit = bool(allow_crit) if allow_crit is not None else bool(critical)
        return self._srv.engine.optimize_mace_loadout(
            target_health=float(target_health),
            armor=float(armor),
            toughness=eff_toughness,
            protection=int(protection),
            max_height=int(max_height),
            critical=eff_crit,
        )


class _RsJitNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def benchmark(self, circuit: Any, ticks: int = 50000, version: Optional[str] = None) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        return self._srv.engine.jit_benchmark(
            self._srv._resolve_circuit(circuit),
            version=eff_ver,
            ticks=int(ticks),
        )

    def bench_active(self, circuit_or_jit_id: Any, ticks: int = 1000000, version: Optional[str] = None) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        if isinstance(circuit_or_jit_id, int) and not isinstance(circuit_or_jit_id, bool):
            t0 = time.perf_counter()
            res = self._srv.engine.jit_bench_active(circuit_or_jit_id, ticks=int(ticks))
            dt = max(1e-9, time.perf_counter() - t0)
            return {**res, "elapsed_ms": dt * 1000.0, "jit_tps": float(ticks) / dt}
        c = self._srv._resolve_circuit(circuit_or_jit_id)
        comp = self._srv.engine.jit_compile(c, version=eff_ver)
        if not comp.get("compiled"):
            return comp
        jid = int(comp["jit_id"])
        try:
            t0 = time.perf_counter()
            res = self._srv.engine.jit_bench_active(jid, ticks=int(ticks))
            dt = max(1e-9, time.perf_counter() - t0)
            return {
                "compiled": True,
                "node_count": comp["node_count"],
                "edge_count": comp["edge_count"],
                "collapsed_dust": comp["collapsed_dust"],
                "ticks": int(ticks),
                "elapsed_ms": dt * 1000.0,
                "jit_tps": float(ticks) / dt,
                "checksum": res.get("checksum"),
                "outputs": res.get("outputs"),
            }
        finally:
            self._srv.engine.jit_close(jid)

    def compile(self, circuit: Any, version: Optional[str] = None) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        res = self._srv.engine.jit_compile(self._srv._resolve_circuit(circuit), version=eff_ver)
        if isinstance(res, dict) and res.get("compiled") and "jit_id" in res:
            self._srv._track_handle("jit", int(res["jit_id"]))
        return res

    def set_input(self, jit_id: int, port: str, value: int) -> Dict[str, Any]:
        return self._srv.engine.jit_set_input(int(jit_id), str(port), int(value))

    def step(
        self,
        jit_id: int,
        ticks: int = 1,
        inputs: Optional[Dict[str, int]] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.jit_step(int(jit_id), ticks=int(ticks), inputs=inputs)

    def close(self, jit_id: int) -> Dict[str, Any]:
        self._srv._untrack_handle("jit", int(jit_id))
        return self._srv.engine.jit_close(int(jit_id))


class _RsBenchNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def run(
        self,
        suite: str = "native",
        quick: bool = True,
        filter: Optional[str] = None,
    ) -> Dict[str, Any]:
        return run_benchmarks(
            self._srv.engine,
            suite=str(suite),
            quick=bool(quick),
            filter=filter,
            include_wasm=(str(suite).strip().lower() in ("all", "wasm")),
        )

    def batch(
        self,
        circuits: Any,
        ticks: int = 50000,
        version: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Compare JIT/voxel throughput, bounding volume, and survival BOM across multiple circuits/templates in 1 call."""
        eff_ver = _validate_version_id(version)
        n_ticks = max(1, int(ticks))
        if isinstance(circuits, dict):
            items_iter: List[Tuple[Optional[str], Any]] = [(str(k), v) for k, v in circuits.items()]
        elif isinstance(circuits, (list, tuple)):
            items_iter = [(None, item) for item in circuits]
        else:
            raise TypeError(f"bench.batch expects a list or dict of circuits/template names, got {type(circuits).__name__}")

        entries: List[Dict[str, Any]] = []
        total_items = max(1, len(items_iter))
        self._srv.emit_progress(0, total_items, f"bench.batch starting ({len(items_iter)} circuit(s))")
        for b_idx, (label_opt, item) in enumerate(items_iter, start=1):
            if isinstance(item, str):
                if item in self._srv.circuits:
                    c = self._srv.circuits[item]
                else:
                    c = self._srv.engine.get_template(item)
                cname = label_opt or item
            else:
                c = self._srv._resolve_circuit(item)
                cname = label_opt or str(c.get("name") or f"circuit_{len(entries)}")

            blocks = c.get("blocks") or []
            if blocks:
                xs = [int(b["pos"][0]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
                ys = [int(b["pos"][1]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
                zs = [int(b["pos"][2]) for b in blocks if b.get("pos") and len(b["pos"]) >= 3]
                sx = (max(xs) - min(xs) + 1) if xs else 0
                sy = (max(ys) - min(ys) + 1) if ys else 0
                sz = (max(zs) - min(zs) + 1) if zs else 0
            else:
                sx = sy = sz = 0
            vol = sx * sy * sz
            bom = circuit_bom(c, by_layer=False)

            t0 = time.perf_counter()
            jb = self._srv.engine.jit_benchmark(c, version=eff_ver, ticks=n_ticks)
            elapsed_ms = (time.perf_counter() - t0) * 1000.0
            entries.append(
                {
                    "name": cname,
                    "block_count": len(blocks),
                    "volume": vol,
                    "size": [sx, sy, sz],
                    "bom_blocks": int(bom["total_blocks"]),
                    "bom_unique": int(bom["unique_blocks"]),
                    "bom_stacks": int(bom["total_stacks"]),
                    "shulker_boxes": int(bom["shulker_boxes"]),
                    "compiled": bool(jb.get("compiled", False)),
                    "bit_exact": bool(jb.get("bit_exact", False)),
                    "jit_tps": float(jb.get("jit_tps", 0.0) or 0.0),
                    "voxel_tps": float(jb.get("voxel_tps", 0.0) or 0.0),
                    "speedup_x": float(jb.get("speedup_x", 0.0) or 0.0),
                    "node_count": int(jb.get("node_count", 0) or 0),
                    "edge_count": int(jb.get("edge_count", 0) or 0),
                    "elapsed_ms": round(elapsed_ms, 2),
                }
            )
            self._srv.emit_progress(b_idx, total_items, f"bench.batch {cname} complete")

        compiled_entries = [e for e in entries if e["compiled"] and e["jit_tps"] > 0]
        fastest = max(compiled_entries, key=lambda e: e["jit_tps"])["name"] if compiled_entries else None
        smallest = min(entries, key=lambda e: (e["volume"], e["block_count"]))["name"] if entries else None

        md_lines = [
            f"### Batch Benchmark ({len(entries)} circuits, {n_ticks:,} GT)",
            "",
            "| Circuit | Size | Vol | Blocks | BOM Stacks | Compiled | JIT TPS | Speedup |",
            "| --- | --- | ---: | ---: | ---: | :---: | ---: | ---: |",
        ]
        for e in entries:
            sz_s = f"{e['size'][0]}x{e['size'][1]}x{e['size'][2]}"
            tps_s = f"{e['jit_tps']:,.0f}" if e["compiled"] else "n/a"
            sp_s = f"{e['speedup_x']:.1f}x" if e["compiled"] else "n/a"
            md_lines.append(
                f"| `{e['name']}` | {sz_s} | {e['volume']} | {e['block_count']} | {e['bom_stacks']} | "
                f"{'yes' if e['compiled'] else 'no'} | {tps_s} | {sp_s} |"
            )

        return {
            "count": len(entries),
            "ticks": n_ticks,
            "version": eff_ver or "java_1_21_4",
            "entries": entries,
            "fastest_jit": fastest,
            "smallest_volume": smallest,
            "markdown": "\n".join(md_lines) + "\n",
        }


def _sample_block_signal(blk: Optional[Dict[str, Any]]) -> int:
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


class _RsTimelineNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def open(
        self,
        circuit: Any,
        version: Optional[str] = None,
        keyframe_interval: int = 10,
        actions: Optional[List[Dict[str, Any]]] = None,
        world_seed: Optional[int] = None,
        bedrock_seed: int = 0,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        res = self._srv.engine.timeline_open(
            self._srv._resolve_circuit(circuit),
            version=eff_ver,
            keyframe_interval=int(keyframe_interval),
            bedrock_seed=int(bedrock_seed),
            actions=actions,
            world_seed=world_seed,
        )
        if isinstance(res, dict) and "timeline_id" in res:
            self._srv._track_handle("timeline", int(res["timeline_id"]))
        return res

    def step(self, timeline_id: int, ticks: int = 1) -> Dict[str, Any]:
        return self._srv.engine.timeline_step(int(timeline_id), ticks=int(ticks))

    def step_delta(self, timeline_id: int, ticks: int = 1) -> Dict[str, Any]:
        return self._srv.engine.timeline_step_delta(int(timeline_id), ticks=int(ticks))

    def step_subtick(self, timeline_id: int) -> Dict[str, Any]:
        return self._srv.engine.timeline_step_subtick(int(timeline_id))

    def seek(self, timeline_id: int, gt: int) -> Dict[str, Any]:
        return self._srv.engine.timeline_seek(int(timeline_id), int(gt))

    def edit_at(self, timeline_id: int, gt: int, action: Dict[str, Any]) -> Dict[str, Any]:
        return self._srv.engine.timeline_edit_at(int(timeline_id), int(gt), action)

    def switch_branch(
        self,
        timeline_id: int,
        branch_id: int,
        gt: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_switch_branch(
            int(timeline_id),
            int(branch_id),
            gt=int(gt) if gt is not None else None,
        )

    def state(self, timeline_id: int) -> Dict[str, Any]:
        return self._srv.engine.timeline_state(int(timeline_id))

    def subticks(self, timeline_id: int, gt: int) -> Dict[str, Any]:
        return self._srv.engine.timeline_subticks(int(timeline_id), int(gt))

    def subticks_filtered(
        self,
        timeline_id: int,
        gt: Optional[int] = None,
        phases: Optional[Sequence[int]] = None,
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_subticks_filtered(
            int(timeline_id),
            gt=int(gt) if gt is not None else None,
            phases=phases,
            pos=pos,
        )

    def close(self, timeline_id: int) -> Dict[str, Any]:
        self._srv._untrack_handle("timeline", int(timeline_id))
        return self._srv.engine.timeline_close(int(timeline_id))

    def strike_lightning(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        return self._srv.engine.timeline_strike_lightning(int(timeline_id), pos)

    def give_allay_item(self, timeline_id: int, entity_id: int, item: Optional[str] = None) -> Dict[str, Any]:
        return self._srv.engine.timeline_give_allay_item(int(timeline_id), int(entity_id), item=item)

    def detonate_creeper(self, timeline_id: int, entity_id: int) -> Dict[str, Any]:
        return self._srv.engine.timeline_detonate_creeper(int(timeline_id), int(entity_id))

    def interact_redstone_ore(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        return self._srv.engine.timeline_interact_redstone_ore(int(timeline_id), pos)

    def interact_bed(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        return self._srv.engine.timeline_interact_bed(int(timeline_id), pos)

    def interact_respawn_anchor(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        return self._srv.engine.timeline_interact_respawn_anchor(int(timeline_id), pos)

    def interact_dragon_egg(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        return self._srv.engine.timeline_interact_dragon_egg(int(timeline_id), pos)

    def set_boat_input(self, timeline_id: int, entity_id: int, thrust: Sequence[float]) -> Dict[str, Any]:
        return self._srv.engine.timeline_set_boat_input(int(timeline_id), int(entity_id), thrust)

    def interact_vault(
        self,
        timeline_id: int,
        pos: Sequence[int],
        player: str = "p1",
        key_item: str = "trial_key",
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_interact_vault(
            int(timeline_id), pos, player=str(player), key_item=str(key_item)
        )

    def cure_villager(
        self,
        timeline_id: int,
        entity_id: int,
        fast_ticks: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_cure_villager(
            int(timeline_id), int(entity_id), fast_ticks=fast_ticks
        )

    def apply_ominous_bottle(self, timeline_id: int, amplifier: int = 0) -> Dict[str, Any]:
        return self._srv.engine.timeline_apply_ominous_bottle(int(timeline_id), amplifier=int(amplifier))

    def ring_bell(self, timeline_id: int, pos: Sequence[int]) -> Dict[str, Any]:
        return self._srv.engine.timeline_ring_bell(int(timeline_id), pos)

    def reel_fishing_bobber(self, timeline_id: int, entity_id: int) -> Dict[str, Any]:
        return self._srv.engine.timeline_reel_fishing_bobber(int(timeline_id), int(entity_id))

    def damage_mob(
        self,
        timeline_id: int,
        entity_id: int,
        amount: float = 1.0,
        is_axe: Optional[bool] = None,
        attacker_id: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_damage_mob(
            int(timeline_id), int(entity_id), amount=float(amount), is_axe=is_axe, attacker_id=attacker_id
        )

    def ignite_block(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str = "flint_and_steel",
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_ignite_block(int(timeline_id), pos, item=str(item))

    def repair_iron_golem(self, timeline_id: int, entity_id: int) -> Dict[str, Any]:
        return self._srv.engine.timeline_repair_iron_golem(int(timeline_id), int(entity_id))

    def equip_mob(
        self,
        timeline_id: int,
        entity_id: int,
        item: str,
        frost_walker_level: Optional[int] = None,
        shield_raised: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_equip_mob(
            int(timeline_id),
            int(entity_id),
            item=str(item),
            frost_walker_level=int(frost_walker_level) if frost_walker_level is not None else None,
            shield_raised=bool(shield_raised) if shield_raised is not None else None,
        )

    def set_mob_immunity(
        self,
        timeline_id: int,
        entity_id: int,
        immune_to_zombification: bool = True,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_set_mob_immunity(
            int(timeline_id), int(entity_id), immune_to_zombification=bool(immune_to_zombification)
        )

    def throw_potion(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Sequence[float],
        potion: str = "water",
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_throw_potion(int(timeline_id), pos, vel, potion=str(potion))

    def campfire_add_item(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_campfire_add_item(int(timeline_id), pos, item=str(item))

    def extinguish_campfire(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_extinguish_campfire(int(timeline_id), pos)

    def insert_ender_eye(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_insert_ender_eye(int(timeline_id), pos)

    def break_tripwire(
        self,
        timeline_id: int,
        pos: Sequence[int],
        with_shears: bool = False,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_break_tripwire(int(timeline_id), pos, with_shears=bool(with_shears))

    def villager_trade(
        self,
        timeline_id: int,
        entity_id: int,
        base_price: int = 32,
        price_multiplier: float = 0.2,
        execute: bool = True,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_villager_trade(
            int(timeline_id),
            int(entity_id),
            base_price=int(base_price),
            price_multiplier=float(price_multiplier),
            execute=bool(execute),
        )

    def set_spawner_mob(
        self,
        timeline_id: int,
        pos: Sequence[int],
        mob: str,
        delay: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_set_spawner_mob(
            int(timeline_id),
            pos,
            mob=str(mob),
            delay=int(delay) if delay is not None else None,
        )

    def scrape_copper(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_scrape_copper(int(timeline_id), pos)

    def brush_armadillo(
        self,
        timeline_id: int,
        entity_id: int,
        brush_durability: int = 64,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_brush_armadillo(
            int(timeline_id),
            int(entity_id),
            brush_durability=int(brush_durability),
        )

    def reflect_fireball(
        self,
        timeline_id: int,
        entity_id: int,
        dir: Optional[Sequence[float]] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_reflect_fireball(int(timeline_id), int(entity_id), dir=dir)

    def interact_piglin_trigger(
        self,
        timeline_id: int,
        pos: Sequence[int],
        action: str = "open_container",
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_interact_piglin_trigger(
            int(timeline_id),
            pos,
            action=str(action),
        )

    def provoke_zombified_piglins(
        self,
        timeline_id: int,
        entity_id: Optional[int] = None,
        pos: Optional[Sequence[Any]] = None,
        anger_ticks: int = 600,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_provoke_zombified_piglins(
            int(timeline_id),
            entity_id=int(entity_id) if entity_id is not None else None,
            pos=pos,
            anger_ticks=int(anger_ticks),
        )

    def eat_cake(
        self,
        timeline_id: int,
        pos: Sequence[int],
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_eat_cake(int(timeline_id), pos)

    def set_shulker_peek(
        self,
        timeline_id: int,
        entity_id: int,
        peek: int,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_set_shulker_peek(int(timeline_id), int(entity_id), int(peek))

    def enderman_block(
        self,
        timeline_id: int,
        entity_id: int,
        action: str = "pickup",
        pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_enderman_block(
            int(timeline_id),
            int(entity_id),
            action=str(action),
            pos=pos,
        )

    def compost_item(
        self,
        timeline_id: int,
        pos: Sequence[int],
        item: str,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_compost_item(int(timeline_id), pos, str(item))

    # --- Wave 19 Timeline RPCs ---

    def launch_lingering(
        self,
        timeline_id: int,
        action: str = "throw",
        kind: str = "lingering_potion",
        pos: Sequence[float] = (0.5, 1.0, 0.5),
        vel: Optional[Sequence[float]] = None,
        potion: Optional[str] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_launch_lingering(
            int(timeline_id),
            action=action,
            kind=kind,
            pos=pos,
            vel=vel,
            potion=potion,
        )

    def interact_cauldron(
        self,
        timeline_id: int,
        pos: Sequence[int],
        action: str = "fill",
        potion: Optional[str] = None,
        arrow_count: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_interact_cauldron(
            int(timeline_id),
            pos=pos,
            action=action,
            potion=potion,
            arrow_count=arrow_count,
        )

    def harvest_beehive(
        self,
        timeline_id: int,
        pos: Sequence[int],
        tool: str = "shears",
        source: str = "player",
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_harvest_beehive(
            int(timeline_id),
            pos=pos,
            tool=tool,
            source=source,
        )

    def interact_bookshelf(
        self,
        timeline_id: int,
        pos: Sequence[int],
        slot: Optional[int] = None,
        book: Optional[str] = None,
        lectern_action: Optional[str] = None,
        page: Optional[int] = None,
        total_pages: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_interact_bookshelf(
            int(timeline_id),
            pos=pos,
            slot=slot,
            book=book,
            lectern_action=lectern_action,
            page=page,
            total_pages=total_pages,
        )

    def trigger_mob_combat(
        self,
        timeline_id: int,
        entity_id: int,
        action: str = "attack",
        target_pos: Optional[Sequence[float]] = None,
        spell: Optional[str] = None,
        deterministic_stun: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_trigger_mob_combat(
            int(timeline_id),
            entity_id=entity_id,
            action=action,
            target_pos=target_pos,
            spell=spell,
            deterministic_stun=deterministic_stun,
        )

    # --- Wave 20 Timeline RPCs ---

    def feed_mob(self, timeline_id: int, entity_id: int, item: str) -> Dict[str, Any]:
        return self._srv.engine.timeline_feed_mob(int(timeline_id), int(entity_id), str(item))

    def bucket_mob(
        self,
        timeline_id: int,
        action: str = "scoop",
        entity_id: Optional[int] = None,
        pos: Optional[Sequence[float]] = None,
        mob_type: Optional[str] = None,
        variant: Optional[Any] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_bucket_mob(
            int(timeline_id),
            action=action,
            entity_id=entity_id,
            pos=pos,
            mob_type=mob_type,
            variant=variant,
        )

    def launch_trident(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Sequence[float],
        impaling: Optional[int] = None,
        loyalty: Optional[int] = None,
        channeling: Optional[bool] = None,
        owner_pos: Optional[Sequence[float]] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_launch_trident(
            int(timeline_id),
            pos=pos,
            vel=vel,
            impaling=impaling,
            loyalty=loyalty,
            channeling=channeling,
            owner_pos=owner_pos,
        )

    def shoot_crossbow(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Sequence[float],
        piercing: Optional[int] = None,
        spectral: Optional[bool] = None,
        arrow_effect: Optional[str] = None,
        on_fire: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_shoot_crossbow(
            int(timeline_id),
            pos=pos,
            vel=vel,
            piercing=piercing,
            spectral=spectral,
            arrow_effect=arrow_effect,
            on_fire=on_fire,
        )

    def set_environment(
        self,
        timeline_id: int,
        biome: Optional[str] = None,
        moon_phase: Optional[int] = None,
        weather: Optional[str] = None,
        time_of_day: Optional[int] = None,
        difficulty: Optional[str] = None,
        witch_hut: Optional[bool] = None,
        pillager_outpost: Optional[bool] = None,
        player_pos: Optional[Sequence[float]] = None,
        player_mending_damage: Optional[int] = None,
        raid_active: Optional[bool] = None,
        trader_spawning: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_set_environment(
            int(timeline_id),
            biome=biome,
            moon_phase=moon_phase,
            weather=weather,
            time_of_day=time_of_day,
            difficulty=difficulty,
            witch_hut=witch_hut,
            pillager_outpost=pillager_outpost,
            player_pos=player_pos,
            player_mending_damage=player_mending_damage,
            raid_active=raid_active,
            trader_spawning=trader_spawning,
        )

    # --- Wave 21 Timeline RPCs ---

    def mount_action(
        self,
        timeline_id: int,
        entity_id: int,
        action: str,
        power: Optional[float] = None,
        armor: Optional[str] = None,
        yaw_deg: Optional[float] = None,
        passenger_id: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_mount_action(
            int(timeline_id),
            entity_id=entity_id,
            action=action,
            power=power,
            armor=armor,
            yaw_deg=yaw_deg,
            passenger_id=passenger_id,
        )

    def leash_mob(
        self,
        timeline_id: int,
        entity_id: int,
        holder_id: Optional[int] = None,
        fence_pos: Optional[Sequence[int]] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_leash_mob(int(timeline_id), entity_id, holder_id=holder_id, fence_pos=fence_pos)

    def pet_action(self, timeline_id: int, entity_id: int, action: str) -> Dict[str, Any]:
        return self._srv.engine.timeline_pet_action(int(timeline_id), int(entity_id), action)

    def spawn_trader(self, timeline_id: int, pos: Optional[Sequence[float]] = None) -> Dict[str, Any]:
        return self._srv.engine.timeline_spawn_trader(int(timeline_id), pos=pos)

    def trader_offers(self, timeline_id: int, entity_id: int) -> Dict[str, Any]:
        return self._srv.engine.timeline_trader_offers(int(timeline_id), int(entity_id))

    def trader_trade(self, timeline_id: int, entity_id: int, offer: int, times: int = 1) -> Dict[str, Any]:
        return self._srv.engine.timeline_trader_trade(int(timeline_id), int(entity_id), int(offer), times=int(times))

    def cast_fishing_rod(
        self,
        timeline_id: int,
        pos: Sequence[float],
        vel: Optional[Sequence[float]] = None,
        lure: Optional[int] = None,
        luck_of_the_sea: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_cast_fishing_rod(
            int(timeline_id), pos=pos, vel=vel, lure=lure, luck_of_the_sea=luck_of_the_sea
        )

    def use_anvil(
        self,
        timeline_id: int,
        pos: Sequence[int],
        left: Any,
        right: Optional[Any] = None,
        rename: Optional[str] = None,
        creative: Optional[bool] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_use_anvil(
            int(timeline_id), pos=pos, left=left, right=right, rename=rename, creative=creative
        )

    def use_grindstone(
        self,
        timeline_id: int,
        pos: Sequence[int],
        left: Any,
        right: Optional[Any] = None,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_use_grindstone(int(timeline_id), pos=pos, left=left, right=right)

    def name_mob(self, timeline_id: int, entity_id: int, name: str) -> Dict[str, Any]:
        return self._srv.engine.timeline_name_mob(int(timeline_id), entity_id=entity_id, name=name)

    def causal_trace(
        self,
        timeline_id: int,
        pos: Sequence[int],
        gt: Optional[int] = None,
        window_gt: int = 24,
        max_depth: int = 16,
    ) -> Dict[str, Any]:
        return self._srv.engine.timeline_causal_trace(
            int(timeline_id),
            pos=(int(pos[0]), int(pos[1]), int(pos[2])),
            gt=gt,
            window_gt=int(window_gt),
            max_depth=int(max_depth),
        )

    def parse_vcd(self, text_or_path: str) -> Dict[str, Any]:
        """Parse an IEEE 1364 `.vcd` file path or VCD text into structured channels and transitions."""
        return parse_vcd(text_or_path)

    def diff_waveforms(
        self,
        expected: Any,
        actual: Any,
        tolerance_gt: int = 0,
        strict_channels: bool = False,
    ) -> Dict[str, Any]:
        """Compare two waveforms (or `.vcd` files/strings) cycle-by-cycle."""
        return diff_waveforms(expected, actual, tolerance_gt=int(tolerance_gt), strict_channels=bool(strict_channels))

    def export_vcd(
        self,
        waveform_or_circuit: Any,
        output_path: Optional[str] = None,
        timescale: str = "50ms",
        ticks: int = 20,
        actions: Optional[List[Dict[str, Any]]] = None,
        ports: Optional[Sequence[str]] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        """Export a waveform dict (or record one from a circuit) to IEEE 1364 `.vcd` (GTKWave / Surfer)."""
        if isinstance(waveform_or_circuit, dict) and isinstance(waveform_or_circuit.get("channels"), dict):
            wf = waveform_or_circuit
        else:
            wf = self.waveform(
                waveform_or_circuit,
                ticks=int(ticks),
                actions=actions,
                ports=ports,
                version=version,
                world_seed=world_seed,
            )
        vcd_text = export_vcd(wf, output_path=output_path, timescale=str(timescale))
        saved_to = str(Path(output_path).resolve()) if output_path else None
        return {
            "vcd": vcd_text,
            "saved_to": saved_to,
            "bytes": len(vcd_text.encode("utf-8")),
            "timescale": str(timescale),
            "channels": list((wf.get("channels") or {}).keys()),
        }

    def causal_backtrace(
        self,
        circuit: Any,
        pos: Tuple[int, int, int],
        gt: int = 20,
        actions: Optional[List[Dict[str, Any]]] = None,
        window_gt: int = 24,
        max_depth: int = 16,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        c = self._srv._resolve_circuit(circuit)
        tl = self._srv.engine.timeline_open(c, version=eff_ver, actions=actions or [], world_seed=world_seed)
        tid = int(tl["timeline_id"])
        try:
            self._srv.engine.timeline_seek(tid, int(gt))
            p = (int(pos[0]), int(pos[1]), int(pos[2]))
            return self._srv.engine.timeline_causal_trace(
                tid,
                pos=p,
                gt=int(gt),
                window_gt=int(window_gt),
                max_depth=int(max_depth),
            )
        finally:
            self._srv.engine.timeline_close(tid)

    def explain(
        self,
        circuit: Any,
        pos: Sequence[int],
        gt: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        max_depth: int = 8,
        version: str = "java_1_21_4",
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        eff_ver = _validate_version_id(version) or "java_1_21_4"
        version = eff_ver
        tx, ty, tz = int(pos[0]), int(pos[1]), int(pos[2])
        target_pos = (tx, ty, tz)
        target_list = [tx, ty, tz]
        auto_detected = gt is None

        tl = self._srv.engine.timeline_open(
            c,
            version=version,
            keyframe_interval=8,
            actions=actions or [],
            world_seed=world_seed,
        )
        tid = int(tl["timeline_id"])
        try:
            if gt is not None:
                target_gt = max(0, int(gt))
                if target_gt > 0:
                    self._srv.engine.timeline_seek(tid, target_gt)
            else:
                last_block_change_gt: Optional[int] = None
                last_event_gt: Optional[int] = None
                for cur_gt in range(1, 41):
                    delta = self._srv.engine.timeline_step_delta(tid, 1)
                    hit_change = False
                    for rpos in delta.get("removed_positions") or []:
                        if rpos and len(rpos) >= 3 and (int(rpos[0]), int(rpos[1]), int(rpos[2])) == target_pos:
                            hit_change = True
                            break
                    if not hit_change:
                        for cb in delta.get("changed_blocks") or []:
                            cpos = cb.get("pos")
                            if cpos and len(cpos) >= 3 and (int(cpos[0]), int(cpos[1]), int(cpos[2])) == target_pos:
                                hit_change = True
                                break
                    if hit_change:
                        last_block_change_gt = cur_gt
                    sub_scan = self._srv.engine.timeline_subticks(tid, cur_gt)
                    for ev in sub_scan.get("events") or []:
                        ep = ev.get("pos")
                        if ep and len(ep) >= 3 and (int(ep[0]), int(ep[1]), int(ep[2])) == target_pos:
                            last_event_gt = cur_gt
                            break
                if last_block_change_gt is not None:
                    target_gt = last_block_change_gt
                elif last_event_gt is not None:
                    target_gt = last_event_gt
                else:
                    target_gt = 0

            before_gt = max(0, target_gt - 1)
            st_before = self._srv.engine.timeline_seek(tid, before_gt) if before_gt > 0 else (
                self._srv.engine.timeline_seek(tid, 0)
            )
            st_after = self._srv.engine.timeline_seek(tid, target_gt) if target_gt != before_gt else st_before

            def _nb_map(st: Dict[str, Any]) -> Dict[Tuple[int, int, int], Dict[str, Any]]:
                out_m: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
                for b in st.get("blocks") or []:
                    bp = b.get("pos")
                    if not bp or len(bp) < 3:
                        continue
                    bx, by, bz = int(bp[0]), int(bp[1]), int(bp[2])
                    if abs(bx - tx) <= 1 and abs(by - ty) <= 1 and abs(bz - tz) <= 1:
                        out_m[(bx, by, bz)] = _block_state_sig(b) or {}
                return out_m

            nb_before_map = _nb_map(st_before)
            nb_after_map = _nb_map(st_after)
            block_before = nb_before_map.get(target_pos)
            block_after = nb_after_map.get(target_pos)
            changed_at_pos = block_before != block_after

            neighborhood_before = [
                {"pos": [p[0], p[1], p[2]], "offset": [p[0] - tx, p[1] - ty, p[2] - tz], "block": nb_before_map[p]}
                for p in sorted(nb_before_map.keys())
            ]
            neighborhood_after = [
                {"pos": [p[0], p[1], p[2]], "offset": [p[0] - tx, p[1] - ty, p[2] - tz], "block": nb_after_map[p]}
                for p in sorted(nb_after_map.keys())
            ]
            neighborhood_changes: List[Dict[str, Any]] = []
            for p in sorted(set(nb_before_map.keys()) | set(nb_after_map.keys())):
                if nb_before_map.get(p) != nb_after_map.get(p):
                    neighborhood_changes.append(
                        {
                            "pos": [p[0], p[1], p[2]],
                            "offset": [p[0] - tx, p[1] - ty, p[2] - tz],
                            "before": nb_before_map.get(p),
                            "after": nb_after_map.get(p),
                        }
                    )

            sub_rep = self._srv.engine.timeline_subticks(tid, target_gt)
            tick_events = list(sub_rep.get("events") or [])
            events_at_pos: List[Dict[str, Any]] = []
            phase_counts: Dict[int, int] = {}
            for ev in tick_events:
                ph = int(ev.get("phase") if ev.get("phase") is not None else 1)
                phase_counts[ph] = phase_counts.get(ph, 0) + 1
                ep = ev.get("pos")
                if ep and len(ep) >= 3 and (int(ep[0]), int(ep[1]), int(ep[2])) == target_pos:
                    ph_label = PHASE_META.get(ph, (f"P{ph}", "#38bdf8", ""))[0]
                    events_at_pos.append({**ev, "phase_label": ph_label})

            try:
                causal = self._srv.engine.timeline_causal_trace(
                    tid,
                    pos=target_pos,
                    gt=target_gt,
                    window_gt=max(24, target_gt + 4),
                    max_depth=int(max_depth),
                )
            except Exception as exc:
                causal = {"edges": [], "nodes": [], "error": str(exc)}
        finally:
            self._srv.engine.timeline_close(tid)

        phase_summary: Dict[str, int] = {}
        for ph in sorted(phase_counts.keys()):
            label = PHASE_META.get(ph, (f"P{ph}", "#38bdf8", ""))[0]
            phase_summary[label] = phase_counts[ph]

        narrative: List[str] = []
        if changed_at_pos:
            narrative.append(
                f"At GT {target_gt} ({version}), block at {target_list} changed from "
                f"{_brief_block_desc(block_before)} to {_brief_block_desc(block_after)}."
            )
        elif auto_detected and target_gt == 0:
            narrative.append(
                f"Block at {target_list} ({_brief_block_desc(block_after)}) did not change during GT 0..40 under {version}."
            )
        else:
            narrative.append(
                f"At GT {target_gt} ({version}), block at {target_list} remained {_brief_block_desc(block_after)}."
            )

        if phase_summary:
            ph_str = ", ".join(f"{k} ({v})" for k, v in phase_summary.items())
            narrative.append(f"Sub-tick phases active at GT {target_gt}: {ph_str}.")
        else:
            narrative.append(f"No P0..P5 sub-tick events were recorded at GT {target_gt}.")

        if events_at_pos:
            narrative.append(f"Direct events at {target_list}:")
            for ev in events_at_pos[:8]:
                ev_kind = ev.get("kind") or ev.get("event") or ev.get("type") or "update"
                ev_det = ev.get("detail") or ev.get("reason") or ev.get("summary") or ""
                tail = f" — {ev_det}" if ev_det else ""
                narrative.append(f"  - [{ev['phase_label']}] {ev_kind}{tail}")

        edges = list(causal.get("edges") or []) if isinstance(causal, dict) else []
        if edges:
            narrative.append(f"Causal backtrace ({len(edges)} edge(s), max_depth={int(max_depth)}):")
            for ed in edges[: max(1, int(max_depth))]:
                src = ed.get("from") or ed.get("from_pos") or ed.get("source")
                dst = ed.get("to") or ed.get("to_pos") or ed.get("target")
                egt = ed.get("gt", ed.get("from_gt", "?"))
                ep = ed.get("phase")
                plab = PHASE_META.get(int(ep), (f"P{ep}", "", ""))[0] if ep is not None else "Causal"
                reason = ed.get("reason") or ed.get("kind") or ed.get("label") or "propagated"
                narrative.append(f"  - GT {egt} [{plab}]: {src} -> {dst} ({reason})")

        if neighborhood_changes:
            nb_desc = ", ".join(
                f"{nc['pos']} ({_brief_block_desc(nc['before'])} -> {_brief_block_desc(nc['after'])})"
                for nc in neighborhood_changes[:6]
            )
            narrative.append(
                f"3x3x3 neighborhood changes between GT {before_gt} and GT {target_gt} "
                f"({len(neighborhood_changes)}): {nb_desc}."
            )

        return {
            "pos": target_list,
            "gt": target_gt,
            "before_gt": before_gt,
            "auto_detected_gt": auto_detected,
            "changed": changed_at_pos,
            "version": version,
            "block_before": block_before,
            "block_after": block_after,
            "phase_summary": phase_summary,
            "events_at_pos": events_at_pos,
            "tick_events_count": len(tick_events),
            "causal_trace": causal,
            "neighborhood_before": neighborhood_before,
            "neighborhood_after": neighborhood_after,
            "neighborhood_changes": neighborhood_changes,
            "explanation": "\n".join(narrative),
        }

    def waveform(
        self,
        circuit: Any,
        ticks: int = 20,
        actions: Optional[List[Dict[str, Any]]] = None,
        ports: Optional[Sequence[str]] = None,
        probes: Optional[Any] = None,
        include_subticks: bool = True,
        svg: bool = False,
        output_path: Optional[str] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        bookmarks: Optional[List[Dict[str, Any]]] = None,
    ) -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        c = self._srv._resolve_circuit(circuit)
        total_ticks = max(0, int(ticks))
        port_filter = {str(p) for p in ports} if ports is not None else None

        in_ports = list(c.get("inputs") or [])
        out_ports = list(c.get("outputs") or [])
        in_names = {str(p.get("name", "")) for p in in_ports}
        out_names = {str(p.get("name", "")) for p in out_ports}
        colliding = in_names & out_names

        # Channel descriptors: (channel_name, source_kind, ref, is_analog_hint)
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

        if probes:
            if isinstance(probes, dict):
                for k, v in probes.items():
                    ptup = (int(v[0]), int(v[1]), int(v[2]))
                    channel_specs.append((str(k), "probe", ptup, False))
            else:
                for entry in probes:
                    if isinstance(entry, dict):
                        pos = entry["pos"]
                        ptup = (int(pos[0]), int(pos[1]), int(pos[2]))
                        ch_name = str(entry.get("name") or f"@{ptup[0]},{ptup[1]},{ptup[2]}")
                        channel_specs.append((ch_name, "probe", ptup, bool(entry.get("analog", False))))
                    else:
                        ptup = (int(entry[0]), int(entry[1]), int(entry[2]))
                        channel_specs.append((f"@{ptup[0]},{ptup[1]},{ptup[2]}", "probe", ptup, False))

        channels: Dict[str, List[int]] = {spec[0]: [] for spec in channel_specs}
        analog_set = {spec[0] for spec in channel_specs if spec[3]}
        subtick_phases: Dict[str, Dict[str, int]] = {}

        tl = self._srv.engine.timeline_open(
            c,
            version=eff_ver,
            keyframe_interval=max(4, min(16, total_ticks or 4)),
            actions=actions or [],
            world_seed=world_seed,
        )
        tid = int(tl["timeline_id"])
        try:
            st0 = tl.get("state") or self._srv.engine.timeline_state(tid)
            block_map: Dict[Tuple[int, int, int], Dict[str, Any]] = {}
            for b in st0.get("blocks") or []:
                pos = b.get("pos")
                if pos and len(pos) >= 3:
                    block_map[(int(pos[0]), int(pos[1]), int(pos[2]))] = b

            def _record(gt_val: int, outs: Dict[str, Any]) -> None:
                for ch_name, kind, ref, _hint in channel_specs:
                    if kind == "output":
                        pname, ptup = ref
                        if pname in outs:
                            val = int(outs[pname])
                        else:
                            val = _sample_block_signal(block_map.get(ptup) if ptup is not None else None)
                    elif kind == "input":
                        _pname, ptup = ref
                        val = _sample_block_signal(block_map.get(ptup) if ptup is not None else None)
                    else:
                        val = _sample_block_signal(block_map.get(ref))
                    channels[ch_name].append(val)
                    if val > 1:
                        analog_set.add(ch_name)

                if include_subticks:
                    sub_rep = self._srv.engine.timeline_subticks(tid, gt_val)
                    evs = sub_rep.get("events") or []
                    if evs:
                        counts: Dict[str, int] = {}
                        for ev in evs:
                            pk = str(int(ev.get("phase") or 1))
                            counts[pk] = counts.get(pk, 0) + 1
                        subtick_phases[str(gt_val)] = counts

            _record(0, st0.get("outputs") or {})
            for gt_val in range(1, total_ticks + 1):
                delta = self._srv.engine.timeline_step_delta(tid, 1)
                for rpos in delta.get("removed_positions") or []:
                    if rpos and len(rpos) >= 3:
                        block_map.pop((int(rpos[0]), int(rpos[1]), int(rpos[2])), None)
                for cb in delta.get("changed_blocks") or []:
                    cpos = cb.get("pos")
                    if cpos and len(cpos) >= 3:
                        block_map[(int(cpos[0]), int(cpos[1]), int(cpos[2]))] = cb
                _record(gt_val, delta.get("outputs") or {})
        finally:
            self._srv.engine.timeline_close(tid)

        transitions: List[Dict[str, Any]] = []
        for ch_name, vals in channels.items():
            for idx in range(1, len(vals)):
                if vals[idx] != vals[idx - 1]:
                    transitions.append(
                        {"gt": idx, "channel": ch_name, "from": vals[idx - 1], "to": vals[idx]}
                    )
        transitions.sort(key=lambda t: (int(t["gt"]), str(t["channel"])))

        ascii_art = format_waveform_ascii(channels, total_ticks, analog_channels=analog_set)
        res: Dict[str, Any] = {
            "ticks": total_ticks,
            "gt_range": [0, total_ticks],
            "channels": channels,
            "analog_channels": sorted(analog_set),
            "transitions": transitions,
            "subtick_phases": subtick_phases,
            "ascii": ascii_art,
        }
        if svg or output_path:
            svg_text = render_waveform_svg(res, title=f"{c.get('name', 'circuit')} Waveform", bookmarks=bookmarks)
            res["svg_bytes"] = len(svg_text.encode("utf-8"))
            if svg:
                res["svg"] = svg_text
            if output_path:
                out_p = Path(output_path)
                out_p.parent.mkdir(parents=True, exist_ok=True)
                out_p.write_text(svg_text, encoding="utf-8")
                res["saved_to"] = str(out_p.resolve())
        return res


class _RsIoNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def inspect(self, path: str) -> Dict[str, Any]:
        """Fast schematic header, bounds, palette, TileEntity & Entity summary without dumping raw blocks."""
        return inspect_schematic(path)

    def load(self, path: str) -> Dict[str, Any]:
        return load_any_schematic(path)

    def load_datapack(
        self,
        path: str,
        *,
        prefer_structure: bool = True,
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Load a Minecraft Datapack `.zip` into an RSEngineMC circuit dict (optionally persisting to `rs.store[save_as]`)."""
        c = load_datapack(path, prefer_structure=bool(prefer_structure))
        if save_as:
            c["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = c
        return c

    def extract_region_mca(
        self,
        world_or_region_dir: str,
        bounds: Any,
        *,
        include_entities: bool = True,
        normalize_origin: bool = True,
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Pure-stdlib Java 1.18–1.21.4 Anvil `.mca` region extractor returning an RSEngineMC circuit dict."""
        c = extract_region_mca(
            world_or_region_dir,
            bounds,
            include_entities=bool(include_entities),
            normalize_origin=bool(normalize_origin),
        )
        if save_as:
            c["name"] = str(save_as)
            self._srv.circuits[str(save_as)] = c
        return c

    def parse_vcd(self, text_or_path: str) -> Dict[str, Any]:
        """Parse an IEEE 1364 `.vcd` file path or VCD text."""
        return parse_vcd(text_or_path)

    def inspect_region_mca(self, path: str) -> Dict[str, Any]:
        """Inspect an Anvil `.mca` region file or Minecraft world `region/` directory."""
        return inspect_region_mca(path)

    def write_region_mca(
        self,
        circuit: Any,
        path: str,
        origin: Sequence[int] = (0, 64, 0),
        data_version: int = 4189,
    ) -> Dict[str, Any]:
        """Write an RSEngineMC circuit to a valid Java 1.21.4 Anvil `.mca` region file."""
        c = self._srv._resolve_circuit(circuit)
        orig = (int(origin[0]), int(origin[1]), int(origin[2]))
        out_p = write_region_mca(c, path, origin=orig, data_version=int(data_version))
        return {
            "path": str(out_p.resolve()),
            "origin": list(orig),
            "data_version": int(data_version),
            "file_bytes": out_p.stat().st_size,
        }

    def inject_region_mca(
        self,
        circuit: Any,
        world_or_region_dir: str,
        origin: Sequence[int] = (0, 64, 0),
        preserve_existing: bool = True,
        data_version: int = 4189,
    ) -> Dict[str, Any]:
        """Inject an RSEngineMC circuit into a Minecraft world or `region/` directory."""
        c = self._srv._resolve_circuit(circuit)
        orig = (int(origin[0]), int(origin[1]), int(origin[2]))
        return inject_region_mca(
            c,
            world_or_region_dir,
            origin=orig,
            preserve_existing=bool(preserve_existing),
            data_version=int(data_version),
        )

    def export(
        self,
        circuit: Any,
        fmt: str,
        output_path: str,
        *,
        version: Optional[Any] = None,
        include_nbt: bool = True,
        compress_fill: Optional[bool] = None,
        data_merge: bool = False,
        absolute: bool = False,
        positioned_origin: Optional[Sequence[int]] = None,
        clear_area: bool = True,
        namespace: str = "rsforge",
        origin: Sequence[int] = (0, 0, 0),
        mc_version: str = "1.21.4",
        load_tag: bool = False,
        max_commands_per_file: int = 60000,
        waveform: Optional[Dict[str, Any]] = None,
        ticks: int = 20,
        actions: Optional[List[Dict[str, Any]]] = None,
        ports: Optional[Sequence[str]] = None,
        timescale: str = "50ms",
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        return self._srv._export_circuit(
            self._srv._resolve_circuit(circuit),
            fmt,
            output_path,
            version=version,
            include_nbt=bool(include_nbt),
            compress_fill=compress_fill,
            data_merge=bool(data_merge),
            absolute=bool(absolute),
            positioned_origin=positioned_origin,
            clear_area=bool(clear_area),
            namespace=str(namespace),
            origin=origin,
            mc_version=str(mc_version),
            load_tag=bool(load_tag),
            max_commands_per_file=int(max_commands_per_file),
            waveform=waveform,
            ticks=int(ticks),
            actions=actions,
            ports=ports,
            timescale=str(timescale),
            world_seed=world_seed,
        )

    def diff_patch(
        self,
        circuit_a: Any,
        circuit_b: Any,
        output_path: Optional[str] = None,
        include_nbt: bool = True,
        origin: Tuple[int, int, int] = (0, 0, 0),
        data_merge: bool = False,
        include_entities: bool = False,
        compress_fill: bool = False,
        remove_entities: bool = False,
    ) -> Dict[str, Any]:
        """Generate a minimal incremental `.mcfunction` diff patch (supporting 3D `compress_fill`, `data_merge`, `include_entities`, `remove_entities`)."""
        return self._srv._rs_api.circuit.diff_patch(
            circuit_a,
            circuit_b,
            output_path=output_path,
            include_nbt=bool(include_nbt),
            origin=origin,
            data_merge=bool(data_merge),
            include_entities=bool(include_entities),
            compress_fill=bool(compress_fill),
            remove_entities=bool(remove_entities),
        )

    def apply_patch_file(
        self,
        circuit_id: Any,
        patch_path: str,
        origin: Sequence[int] = (0, 0, 0),
        save_as: Optional[str] = None,
    ) -> Dict[str, Any]:
        """Read a `.mcfunction` patch file from disk and apply it onto a copy of `circuit_id`."""
        p = Path(patch_path)
        if not p.exists():
            raise FileNotFoundError(f"Patch file not found: {p}")
        patch_text = p.read_text(encoding="utf-8")
        res = self._srv._rs_api.circuit.apply_patch(
            circuit_id,
            patch_text,
            origin=(int(origin[0]), int(origin[1]), int(origin[2])),
            save_as=save_as,
        )
        res["patch_path"] = str(p.resolve())
        return res

    def render_svg(
        self,
        circuit: Any,
        gt: Optional[int] = None,
        actions: Optional[List[Dict[str, Any]]] = None,
        rotation: int = 0,
        layer_max_y: Optional[int] = None,
        show_subticks: bool = False,
        qc_links: bool = True,
        output_path: Optional[str] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        width: int = 720,
        height: int = 460,
        show_labels: bool = True,
        title: Optional[str] = None,
        projection: str = "iso",
        light_overlay: Any = False,
        layer_min_y: Optional[int] = None,
        power_heatmap: bool = False,
    ) -> Dict[str, Any]:
        return self._srv._rs_api.sim.render_svg(
            circuit,
            gt=gt,
            actions=actions,
            rotation=rotation,
            layer_min_y=layer_min_y,
            layer_max_y=layer_max_y,
            show_subticks=show_subticks,
            qc_links=qc_links,
            output_path=output_path,
            version=version,
            world_seed=world_seed,
            width=width,
            height=height,
            show_labels=show_labels,
            title=title,
            projection=projection,
            light_overlay=light_overlay,
            power_heatmap=power_heatmap,
        )

    def run_until(
        self,
        circuit: Any,
        condition: Any,
        max_ticks: int = 200,
        actions: Optional[List[Dict[str, Any]]] = None,
        version: Optional[str] = None,
        world_seed: Optional[int] = None,
        include_subticks: bool = True,
    ) -> Dict[str, Any]:
        """Step a timeline until a callable predicate or declarative condition dict matches, capturing trigger sub-ticks."""
        eff_ver = _validate_version_id(version)
        return self._srv.engine.run_until(
            self._srv._resolve_circuit(circuit),
            condition=condition,
            max_ticks=int(max_ticks),
            actions=actions,
            version=eff_ver,
            world_seed=world_seed,
            include_subticks=bool(include_subticks),
        )

    def decompile(self, circuit: Any, version: Optional[str] = None, lang: str = "all") -> Dict[str, Any]:
        eff_ver = _validate_version_id(version)
        rep = self._srv.engine.decompile_circuit(self._srv._resolve_circuit(circuit), version=eff_ver)
        if lang != "all" and lang in rep.get("code", {}):
            return {
                "name": rep["name"],
                "kind": rep["kind"],
                "kind_label": rep["kind_label"],
                "headline": rep["headline"],
                "latency_gt": rep["latency_gt"],
                "equations": rep["equations"],
                "lang": lang,
                "code": rep["code"][lang],
            }
        return rep

    def studio_url(
        self,
        circuit: Any = None,
        version: Optional[str] = None,
        base_url: str = "https://jackulau.github.io/rsenginemc/",
        template: Optional[str] = None,
        seed: Optional[int] = None,
        bookmarks: Optional[List[Dict[str, Any]]] = None,
    ) -> str:
        """Encode a circuit (or built-in template name) into a shareable RSEngineMC 3D Studio permalink."""
        eff_ver = _validate_version_id(version) if version is not None else None
        if template is not None:
            return studio_url(version=eff_ver, base_url=base_url, template=str(template), seed=seed, bookmarks=bookmarks)
        if isinstance(circuit, str):
            if circuit in self._srv.circuits:
                return studio_url(self._srv.circuits[circuit], version=eff_ver, base_url=base_url, seed=seed, bookmarks=bookmarks)
            return studio_url(version=eff_ver, base_url=base_url, template=circuit, seed=seed, bookmarks=bookmarks)
        return studio_url(self._srv._resolve_circuit(circuit), version=eff_ver, base_url=base_url, seed=seed, bookmarks=bookmarks)

    def decode_studio_url(self, url: str) -> Dict[str, Any]:
        """Decode an RSEngineMC Studio permalink back to its circuit/template payload."""
        return decode_studio_url(url)

    def export_datapack(
        self,
        circuit: Any,
        output_path: str,
        namespace: str = "rsforge",
        origin: Sequence[int] = (0, 0, 0),
        include_nbt: bool = True,
        compress_fill: bool = True,
        clear_area: bool = True,
        max_commands_per_file: int = 60000,
        structure_name: Optional[str] = None,
        mc_version: str = "1.21.4",
        load_tag: bool = False,
    ) -> Dict[str, Any]:
        """Export a drop-in Minecraft Java 1.21+ Datapack `.zip` (functions + Structure `.nbt` + optional load tag)."""
        c = self._srv._resolve_circuit(circuit)
        pack_fmt = resolve_datapack_pack_format(mc_version)
        out_p = export_datapack(
            c,
            output_path,
            namespace=str(namespace),
            origin=(int(origin[0]), int(origin[1]), int(origin[2])),
            include_nbt=bool(include_nbt),
            compress_fill=bool(compress_fill),
            clear_area=bool(clear_area),
            max_commands_per_file=int(max_commands_per_file),
            structure_name=structure_name,
            mc_version=str(mc_version),
            load_tag=bool(load_tag),
        )
        with zipfile.ZipFile(out_p, "r") as zf:
            files = sorted(zf.namelist())
        return {
            "exported": str(out_p.resolve()),
            "format": "datapack",
            "namespace": str(namespace),
            "mc_version": str(mc_version),
            "pack_format": pack_fmt,
            "load_tag": bool(load_tag),
            "bytes": out_p.stat().st_size,
            "files": files,
            "circuit": str(c.get("name") or "circuit"),
        }

    def export_html_report(
        self,
        circuit: Any,
        output_path: str,
        *,
        version: Optional[str] = None,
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
        trace_events: Optional[Any] = None,
    ) -> Dict[str, Any]:
        """Export a standalone self-contained offline flat-CAD HTML engineering report to `output_path`."""
        c = self._srv._resolve_circuit(circuit)
        cb = self._srv._resolve_circuit(circuit_b) if circuit_b is not None else None
        eff_ver = str(_validate_version_id(version) or c.get("version") or "java_1_21_4")
        out_p = export_html_report(
            c,
            output_path,
            engine=self._srv.engine,
            version=eff_ver,
            spec=spec,
            ticks=int(ticks),
            actions=actions,
            versions=versions,
            include_world_logic=bool(include_world_logic),
            title=title,
            circuit_b=cb,
            power_heatmap=bool(power_heatmap),
            bookmarks=bookmarks,
            delay_matrix=delay_matrix,
            include_delay_matrix=bool(include_delay_matrix),
            trace_events=trace_events,
        )
        return {
            "exported": str(out_p.resolve()),
            "format": "html_report",
            "bytes": out_p.stat().st_size,
            "circuit": str(c.get("name") or "circuit"),
            "version": eff_ver,
        }


class _RsMcNs:
    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv

    def deploy(
        self,
        circuit: Any,
        origin: Tuple[int, int, int] = (0, -59, 0),
        rcon_port: int = 25575,
        rcon_password: str = "rsforge_rcon",
    ) -> Dict[str, Any]:
        from .mc_server import RconClient, deploy_circuit

        c = self._srv._resolve_circuit(circuit)
        org = (int(origin[0]), int(origin[1]), int(origin[2]))
        with RconClient("127.0.0.1", int(rcon_port), str(rcon_password)) as rcon:
            off = deploy_circuit(rcon, c, origin=org)
        return {
            "deployed": c.get("name", "circuit"),
            "origin": list(org),
            "offset": list(off),
            "blocks": len(c.get("blocks", [])),
        }

    def verify_ground_truth(self, circuit: Any, spec: str, **kwargs: Any) -> Dict[str, Any]:
        c = self._srv._resolve_circuit(circuit)
        return self._srv._run_mc_verify_ground_truth(c, spec=spec, **kwargs)

    verify = verify_ground_truth


class _RsApiRoot:
    """Ergonomic pre-bound `rs` object exposed inside Code-Mode `execute()`."""

    def __init__(self, srv: "RedstoneMcpServer") -> None:
        self._srv = srv
        self.templates = _RsTemplatesNs(srv)
        self.versions = _RsVersionsNs(srv)
        self.circuit = _RsCircuitNs(srv)
        self.sim = _RsSimNs(srv)
        self.viz = _RsVizNs(srv)
        self.verify = _RsVerifyNs(srv)
        self.trials = _RsTrialsNs(srv)
        self.world = _RsWorldNs(srv)
        self.optimize = _RsOptimizeNs(srv)
        self.opt = self.optimize
        self.timeline = _RsTimelineNs(srv)
        self.jit = _RsJitNs(srv)
        self.bench = _RsBenchNs(srv)
        self.io = _RsIoNs(srv)
        self.schematics = self.io
        self.mc = _RsMcNs(srv)
        self.store = srv.circuits

    def ping(self) -> Dict[str, Any]:
        return self._srv.engine.ping()


# =============================================================================
# 6. MCP SERVER IMPLEMENTATION (stdio + Streamable HTTP)
# =============================================================================

class RedstoneMcpServer:
    def __init__(self, mode: str = "code", engine: Optional[RedstoneEngine] = None) -> None:
        if mode not in ("code", "full"):
            raise ValueError(f"Unsupported MCP mode '{mode}'. Use 'code' or 'full'.")
        self.mode = mode
        self._owns_engine = engine is None
        self.engine = engine if engine is not None else RedstoneEngine().start()
        self.circuits: Dict[str, Dict[str, Any]] = _CircuitStore()
        self._rs_api = _RsApiRoot(self)
        self._lock = threading.Lock()
        self._log_level = "info"
        self._exec_svg_attachments: Optional[List[Dict[str, Any]]] = None
        self._exec_handles: Optional[Dict[str, set]] = None
        self._open_handles: Dict[str, set] = {"sim": set(), "timeline": set(), "jit": set()}
        self._template_count_cache: Optional[int] = None
        self._template_names_cache: Optional[set] = None
        self._progress_local = threading.local()
        self._progress_callback: Optional[Any] = None
        self._recent_progress: List[Dict[str, Any]] = []

    def emit_progress(
        self,
        progress: float,
        total: Optional[float] = None,
        message: Optional[str] = None,
    ) -> None:
        """Emit an MCP `notifications/progress` event if the current call supplied `_meta.progressToken`."""
        token = getattr(self._progress_local, "progress_token", None)
        if token is None:
            return
        params_p: Dict[str, Any] = {
            "progressToken": token,
            "progress": int(progress) if float(progress).is_integer() else float(progress),
        }
        if total is not None:
            params_p["total"] = int(total) if float(total).is_integer() else float(total)
        if message is not None:
            params_p["message"] = str(message)
        notif = {
            "jsonrpc": "2.0",
            "method": "notifications/progress",
            "params": params_p,
        }
        self._recent_progress.append(notif)
        if len(self._recent_progress) > 256:
            self._recent_progress = self._recent_progress[-128:]
        cb = self._progress_callback
        if callable(cb):
            try:
                cb(notif)
            except Exception:
                pass

    def _track_handle(self, kind: str, hid: int) -> None:
        h = int(hid)
        if kind in self._open_handles:
            self._open_handles[kind].add(h)
        if self._exec_handles is not None and kind in self._exec_handles:
            self._exec_handles[kind].add(h)

    def _untrack_handle(self, kind: str, hid: int) -> None:
        h = int(hid)
        if kind in self._open_handles:
            self._open_handles[kind].discard(h)
        if self._exec_handles is not None and kind in self._exec_handles:
            self._exec_handles[kind].discard(h)

    def close_session_handles(self) -> Dict[str, List[int]]:
        """Close and release all tracked open sim, timeline, and JIT handles for this MCP session."""
        closed: Dict[str, List[int]] = {"sim": [], "timeline": [], "jit": []}
        with self._lock:
            for kind in ("sim", "timeline", "jit"):
                ids = sorted(self._open_handles.get(kind, set()))
                self._open_handles[kind] = set()
                for hid in ids:
                    try:
                        if kind == "sim":
                            self.engine.sim_close(hid)
                        elif kind == "timeline":
                            self.engine.timeline_close(hid)
                        elif kind == "jit":
                            self.engine.jit_close(hid)
                        closed[kind].append(hid)
                    except Exception:
                        pass
        return closed

    def _template_names(self) -> set:
        if self._template_names_cache is None:
            try:
                tpls = self.engine.list_templates()
                self._template_names_cache = {str(t["name"]) for t in tpls if isinstance(t, dict) and "name" in t}
                self._template_count_cache = len(tpls)
            except Exception:
                self._template_names_cache = set()
        return self._template_names_cache

    def _template_count(self) -> int:
        if self._template_count_cache is None:
            self._template_names()
        return int(self._template_count_cache or 0)

    def _dynamic_summary(self, name: str, summary: str) -> str:
        if name in ("templates", "templates.list"):
            cnt = self._template_count()
            if cnt > 0:
                return f"{summary} ({cnt} built-in templates currently registered.)"
        return summary

    def close(self) -> None:
        try:
            self.close_session_handles()
        except Exception:
            pass
        if self._owns_engine:
            self.engine.close()

    def __enter__(self) -> "RedstoneMcpServer":
        return self

    def __exit__(self, *_: Any) -> None:
        self.close()

    def _get(self, cid: str) -> Dict[str, Any]:
        if cid not in self.circuits:
            raise ValueError(f"Unknown circuit_id '{cid}'. Load a template or create a circuit first.")
        return self.circuits[cid]

    def _resolve_circuit(self, circuit: Any) -> Dict[str, Any]:
        if isinstance(circuit, CircuitBuilder):
            return circuit.to_dict()
        if isinstance(circuit, str):
            return self._get(circuit)
        if isinstance(circuit, dict):
            return circuit
        raise TypeError(f"Expected circuit dict, CircuitBuilder, or circuit_id string; got {type(circuit).__name__}")

    def _export_circuit(
        self,
        c: Dict[str, Any],
        fmt: str,
        output_path: str,
        *,
        version: Optional[Any] = None,
        include_nbt: bool = True,
        compress_fill: Optional[bool] = None,
        data_merge: bool = False,
        absolute: bool = False,
        positioned_origin: Optional[Sequence[int]] = None,
        clear_area: bool = True,
        namespace: str = "rsforge",
        origin: Sequence[int] = (0, 0, 0),
        mc_version: str = "1.21.4",
        load_tag: bool = False,
        max_commands_per_file: int = 60000,
        waveform: Optional[Dict[str, Any]] = None,
        ticks: int = 20,
        actions: Optional[List[Dict[str, Any]]] = None,
        ports: Optional[Sequence[str]] = None,
        timescale: str = "50ms",
        world_seed: Optional[int] = None,
    ) -> Dict[str, Any]:
        out = Path(output_path)
        out.parent.mkdir(parents=True, exist_ok=True)
        fmt_low = str(fmt).strip().lower()
        extra_meta: Dict[str, Any] = {}
        if fmt_low == "mcfunction":
            pos_o = (
                (int(positioned_origin[0]), int(positioned_origin[1]), int(positioned_origin[2]))
                if positioned_origin is not None
                else None
            )
            text = export_mcfunction(
                c,
                origin=(int(origin[0]), int(origin[1]), int(origin[2])),
                include_nbt=bool(include_nbt),
                compress_fill=bool(compress_fill) if compress_fill is not None else False,
                data_merge=bool(data_merge),
                absolute=bool(absolute),
                positioned_origin=pos_o,
                clear_area=bool(clear_area),
            )
            out.write_text(text, encoding="utf-8")
        elif fmt_low in ("datapack", "zip"):
            pack_fmt = resolve_datapack_pack_format(mc_version)
            export_datapack(
                c,
                out,
                namespace=str(namespace),
                origin=(int(origin[0]), int(origin[1]), int(origin[2])),
                include_nbt=bool(include_nbt),
                compress_fill=True if compress_fill is None else bool(compress_fill),
                clear_area=bool(clear_area),
                max_commands_per_file=int(max_commands_per_file),
                mc_version=str(mc_version),
                load_tag=bool(load_tag),
            )
            with zipfile.ZipFile(out, "r") as zf:
                dp_files = sorted(zf.namelist())
            extra_meta.update(
                {
                    "namespace": str(namespace),
                    "mc_version": str(mc_version),
                    "pack_format": pack_fmt,
                    "load_tag": bool(load_tag),
                    "files": dp_files,
                }
            )
        elif fmt_low == "vcd":
            if isinstance(waveform, dict) and isinstance(waveform.get("channels"), dict):
                wf = waveform
            else:
                ver_str = str(version) if isinstance(version, str) and version.strip() else None
                wf = self._rs_api.timeline.waveform(
                    c,
                    ticks=int(ticks),
                    actions=actions,
                    ports=ports,
                    include_subticks=False,
                    version=ver_str,
                    world_seed=world_seed,
                )
            export_vcd(wf, output_path=out, timescale=str(timescale))
            extra_meta.update(
                {
                    "timescale": str(timescale),
                    "channels": list((wf.get("channels") or {}).keys()),
                }
            )
        elif fmt_low == "litematic":
            export_litematic(c, out)
        elif fmt_low == "schem_v3":
            export_sponge_schem(c, out, version=3)
        elif fmt_low == "schem_v2":
            export_sponge_schem(c, out, version=2)
        elif fmt_low == "schem":
            ver = int(version) if version in (2, 3) else 2
            export_sponge_schem(c, out, version=ver)
        elif fmt_low in ("mcstructure", "bedrock"):
            save_mcstructure(c, out)
        elif fmt_low == "nbt":
            save_structure_nbt(c, out)
        elif fmt_low == "html":
            sim = self.engine.simulate(c, ticks=16, record_frames=True)
            html_out = render_html_viewer(c, frames=sim.get("frames"))
            out.write_text(html_out, encoding="utf-8")
        elif fmt_low in ("report", "html_report"):
            export_html_report(
                c,
                out,
                engine=self.engine,
                version=str(c.get("version") or "java_1_21_4"),
            )
        elif fmt_low == "svg":
            svg_text = render_isometric_svg(c)
            out.write_text(svg_text, encoding="utf-8")
        elif fmt_low == "json":
            out.write_text(json.dumps(c, indent=2), encoding="utf-8")
        else:
            raise ValueError(f"Unsupported format: {fmt}")
        return {"exported": str(out.resolve()), "format": fmt_low, "bytes": out.stat().st_size, **extra_meta}

    def _run_mc_verify_ground_truth(self, c: Dict[str, Any], spec: str, **args: Any) -> Dict[str, Any]:
        import time as _time
        from .mc_server import (
            MinecraftServer,
            MineflayerBot,
            RconClient,
            configure_headed_studio,
            differential_verify_truth_table,
            prep_lab_pad,
            wait_for_headed_client,
        )

        host = str(args.get("host", "127.0.0.1"))
        rcon_port = int(args.get("rcon_port", 25575))
        mc_port = int(args.get("mc_port", 25565))
        rcon_pw = str(args.get("rcon_password", "rsforge_rcon"))
        use_bot = bool(args.get("use_mineflayer", False))
        auto_start = bool(args.get("auto_start_server", True))
        settle = int(args.get("settle_ticks", 20))
        dwell_s = float(args.get("dwell_s", 0.55))
        wait_timeout = float(args.get("wait_timeout", 180.0))
        player_arg = args.get("player")
        launch_client = bool(args.get("launch_client", False))

        srv = None
        rcon = None
        bot = None
        try:
            try:
                rcon = RconClient(host, rcon_port, rcon_pw, timeout=2.0).connect()
                configure_headed_studio(rcon)
            except Exception:
                if not auto_start:
                    raise
                srv = MinecraftServer(mc_port=mc_port, rcon_port=rcon_port, rcon_password=rcon_pw)
                rcon = srv.start()
            if use_bot:
                bot = MineflayerBot(host, mc_port, username="RedstoneAgent")
                bot.start_and_connect()
                rcon.command("gamemode creative RedstoneAgent")
                rcon.command("tp RedstoneAgent 0 -58 -3")
                _time.sleep(0.4)
            headed_player = wait_for_headed_client(
                rcon,
                player=player_arg,
                timeout_s=wait_timeout,
                mc_host=host,
                mc_port=mc_port,
                launch_client=launch_client,
            )
            prep_lab_pad(rcon, (0, -59, 0))
            return differential_verify_truth_table(
                self.engine,
                rcon,
                bot,
                c,
                spec=spec,
                settle_ticks=settle,
                headed_player=headed_player,
                dwell_s=dwell_s,
            )
        finally:
            if bot is not None:
                bot.close()
            if rcon is not None:
                try:
                    rcon.command("tick rate 20")
                    rcon.command("tick unfreeze")
                except Exception:
                    pass
                rcon.close()
            if srv is not None:
                srv.stop()

    # --- Code-Mode Tool Handlers ---

    def _tool_search(self, query: Optional[str] = None, namespace: Optional[str] = None) -> Dict[str, Any]:
        q = (query or "").strip().lower()
        ns_filter = (namespace or "").strip().lower()
        if ns_filter in _ALIAS_MAP:
            ns_filter = _ALIAS_MAP[ns_filter].split(".", 1)[0].lower()
        matches: List[Dict[str, str]] = []
        for item in API_CATALOG:
            if ns_filter and item["namespace"].lower() != ns_filter:
                continue
            if q:
                haystack = " ".join(
                    [
                        item["name"],
                        item["namespace"],
                        item["summary"],
                        " ".join(item.get("tags", [])),
                    ]
                ).lower()
                if q not in haystack:
                    continue
            matches.append(
                {
                    "name": item["name"],
                    "namespace": item["namespace"],
                    "summary": self._dynamic_summary(item["name"], item["summary"]),
                }
            )
        return {
            "count": len(matches),
            "namespaces": list(NAMESPACE_DOCS.keys()),
            "matches": matches,
        }

    def _tool_describe(self, name: str) -> Dict[str, Any]:
        clean = name.strip()
        if clean.startswith("rs."):
            clean = clean[3:]
        alias_of: Optional[str] = None
        if clean in _ALIAS_MAP:
            alias_of = _ALIAS_MAP[clean]
            clean = alias_of
        elif clean.startswith("opt."):
            alias_of = "optimize." + clean[4:]
            clean = alias_of

        if clean in _CATALOG_BY_NAME:
            item = _CATALOG_BY_NAME[clean]
            out: Dict[str, Any] = {
                "kind": "method" if "." in clean else "object",
                "name": item["name"],
                "namespace": item["namespace"],
                "signature": item["signature"],
                "summary": self._dynamic_summary(item["name"], item["summary"]),
                "params": item["params"],
                "returns": item["returns"],
                "example": item["example"],
            }
            if alias_of is not None:
                out["alias_of"] = alias_of
            return out
        if clean in NAMESPACE_DOCS:
            ns_info = NAMESPACE_DOCS[clean]
            methods = [
                {
                    "name": it["name"],
                    "signature": it["signature"],
                    "summary": self._dynamic_summary(it["name"], it["summary"]),
                }
                for it in API_CATALOG
                if it["namespace"] == clean
            ]
            out_ns: Dict[str, Any] = {
                "kind": "namespace",
                "namespace": clean,
                "summary": self._dynamic_summary(clean, ns_info["summary"]),
                "methods": methods,
                "example": ns_info["example"],
            }
            if alias_of is not None:
                out_ns["alias_of"] = alias_of
            return out_ns
        suggestions = [
            it["name"]
            for it in API_CATALOG
            if clean.lower() in it["name"].lower() or clean.lower() in it["namespace"].lower()
        ][:8]
        raise ValueError(f"Unknown method or namespace '{name}'. Suggestions: {suggestions}")

    def _tool_execute_full(
        self,
        code: str,
        max_output_chars: int = 16000,
    ) -> Tuple[Dict[str, Any], str, List[Dict[str, Any]], Optional[str]]:
        stdout_buf = io.StringIO()
        attached_svgs: List[Dict[str, Any]] = []
        unwrapped_ascii: Optional[str] = None
        returned_ints: set = set()
        auto_closed: Dict[str, List[int]] = {}
        self._exec_svg_attachments = attached_svgs
        self._exec_handles = {"sim": set(), "timeline": set(), "jit": set()}
        try:
            tree = ast.parse(code, filename="<rs-execute>", mode="exec")
            _validate_sandbox_ast(tree)
            if tree.body and isinstance(tree.body[-1], ast.Expr):
                last_expr = tree.body[-1]
                tree.body[-1] = ast.Assign(
                    targets=[ast.Name(id="__rs_last_expr__", ctx=ast.Store())],
                    value=last_expr.value,
                )
                ast.fix_missing_locations(tree)

            compiled = compile(tree, "<rs-execute>", "exec")
            exec_globals: Dict[str, Any] = {
                "__builtins__": _make_safe_builtins(stdout_buf),
                "rs": self._rs_api,
                "Circuit": CircuitBuilder,
                "CircuitBuilder": CircuitBuilder,
                "copy": copy,
                "deepcopy": copy.deepcopy,
                "json": json,
                "math": math,
                "statistics": statistics,
                "collections": collections,
                "itertools": itertools,
                "re": re,
                "perf_counter": time.perf_counter,
            }
            exec(compiled, exec_globals, exec_globals)

            if "result" in exec_globals:
                res_val = exec_globals["result"]
            elif "__rs_last_expr__" in exec_globals:
                res_val = exec_globals["__rs_last_expr__"]
            else:
                res_val = None

            jsonable_res = _to_jsonable(res_val)
            _collect_returned_ints(jsonable_res, returned_ints)
            jsonable_res = _extract_mcp_image_svgs(jsonable_res, attached_svgs)
            unwrapped_ascii = _extract_unwrapped_ascii(jsonable_res)

            payload: Dict[str, Any] = {
                "ok": True,
                "result": jsonable_res,
                "stdout": stdout_buf.getvalue(),
                "store_keys": sorted(self.circuits.keys()),
            }
            if attached_svgs:
                payload["attached_images"] = [
                    {"title": a.get("title"), "svg_bytes": a.get("svg_bytes"), "mimeType": "image/svg+xml"}
                    for a in attached_svgs
                ]
        except Exception as e:
            recovery = _format_recovery_hint(e, code, e.__traceback__, self)
            payload = {
                "ok": False,
                "error": f"{type(e).__name__}: {e}",
                **recovery,
                "result": None,
                "stdout": stdout_buf.getvalue(),
                "store_keys": sorted(self.circuits.keys()),
            }
        finally:
            handles = self._exec_handles or {}
            self._exec_handles = None
            self._exec_svg_attachments = None
            for kind, ids in handles.items():
                leaked = sorted(hid for hid in ids if hid not in returned_ints)
                if not leaked:
                    continue
                closed_ids: List[int] = []
                for hid in leaked:
                    try:
                        if kind == "sim":
                            self.engine.sim_close(hid)
                        elif kind == "timeline":
                            self.engine.timeline_close(hid)
                        elif kind == "jit":
                            self.engine.jit_close(hid)
                        if kind in self._open_handles:
                            self._open_handles[kind].discard(hid)
                        closed_ids.append(hid)
                    except Exception:
                        pass
                if closed_ids:
                    auto_closed[kind] = closed_ids

        if auto_closed:
            payload["auto_closed_handles"] = auto_closed
        final_payload, compact_text = _truncate_execute_payload(payload, max_output_chars=max_output_chars)
        return final_payload, compact_text, attached_svgs, unwrapped_ascii

    def _tool_execute(self, code: str, max_output_chars: int = 16000) -> Tuple[Dict[str, Any], str]:
        payload, compact_text, _svgs, _ascii = self._tool_execute_full(code, max_output_chars=max_output_chars)
        return payload, compact_text

    # --- MCP Resources & Prompts ---

    def list_resources(self) -> List[Dict[str, Any]]:
        return list(MCP_RESOURCES)

    def list_resource_templates(self) -> List[Dict[str, Any]]:
        out: List[Dict[str, Any]] = []
        cnt = self._template_count()
        for tpl in MCP_RESOURCE_TEMPLATES:
            item = dict(tpl)
            if item.get("uriTemplate") == "rsenginemc://templates/{name}" and cnt > 0:
                item["description"] = (
                    f"Fetch any of the {cnt} built-in verified Minecraft redstone, farm, "
                    "storage-tech, or contraption templates as JSON."
                )
            out.append(item)
        return out

    def list_prompts(self) -> List[Dict[str, Any]]:
        return list(MCP_PROMPTS)

    def get_prompt(self, name: str, arguments: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        args = arguments or {}
        if name == "audit_farm":
            tpl = str(args.get("template") or "creeper_trapdoor_farm")
            ver = str(args.get("version") or "java_1_21_4")
            text = (
                f"Use RSEngineMC Code Mode `execute` to load `{tpl}` into `rs.store`, run "
                f"`rs.world.analyze('{tpl}', version='{ver}')` and check for roof spawn leaks, "
                f"heightmap LC spawn rates, and mob/item flow. If any leaks exist, run "
                f"`rs.world.optimize('{tpl}', objective='mob_farm', version='{ver}')` and summarize."
            )
            return {
                "description": f"Audit Minecraft farm '{tpl}' on {ver}",
                "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
            }
        if name == "optimize_circuit":
            tpl = str(args.get("template") or "xor_bulky")
            spec = str(args.get("spec") or "Y = A ^ B")
            obj = str(args.get("objective") or "balanced")
            text = (
                f"Use RSEngineMC Code Mode `execute` to load `{tpl}`, compact it with "
                f"`rs.optimize.hill_climb(c, '{spec}', objective='{obj}', steps=600)`, prove SAT "
                f"equivalence via `rs.verify.sat`, and run `rs.verify.cross_version` across all 12 eras."
            )
            return {
                "description": f"Compact and formally verify '{tpl}' against '{spec}'",
                "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
            }
        if name == "run_benchmarks":
            suite = str(args.get("suite") or "native")
            quick = str(args.get("quick", "true")).lower() != "false"
            text = (
                f"Run `rs.bench.run(suite='{suite}', quick={quick})` inside `execute` and present "
                f"a clean Markdown table comparing RSEngineMC rates to vanilla 20 TPS."
            )
            return {
                "description": f"Run RSEngineMC '{suite}' benchmark suite",
                "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
            }
        if name == "debug_subtick":
            tpl = str(args.get("template") or "zero_tick_update_order")
            pos = args.get("pos")
            ver = str(args.get("version") or "java_1_21_4")
            pos_hint = f" at coordinate [{pos}]" if pos else ""
            text = (
                f"Use RSEngineMC Code Mode `execute` to load `{tpl}` into `rs.store`, inspect its 3D layout "
                f"with `rs.viz.slice('{tpl}', axis='y', version='{ver}')`, capture timing with "
                f"`rs.timeline.waveform('{tpl}', ticks=20, include_subticks=True, version='{ver}')`, explain the "
                f"exact P0..P5 sub-tick root cause{pos_hint} via `rs.timeline.explain(...)`, and attach an "
                f"annotated isometric SVG via `rs.viz.render_svg('{tpl}', show_subticks=True, qc_links=True, attach=True)`."
            )
            return {
                "description": f"Debug P0..P5 sub-tick timing and QC behavior of '{tpl}' on {ver}",
                "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
            }
        raise ValueError(f"Unknown prompt: {name}")

    def read_resource(self, uri: str) -> Dict[str, Any]:
        if uri == "rsenginemc://guide/code-mode":
            return {"contents": [{"uri": uri, "mimeType": "text/markdown", "text": CODE_MODE_GUIDE_MD}]}
        if uri == "rsenginemc://mechanics/versions":
            versions = self.engine.list_versions()
            return {
                "contents": [
                    {
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": json.dumps({"count": len(versions), "versions": versions}, indent=2),
                    }
                ]
            }
        if uri == "rsenginemc://mechanics/entities":
            return {
                "contents": [
                    {
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": json.dumps(ENTITIES_MECHANICS_DOC, indent=2),
                    }
                ]
            }
        if uri == "rsenginemc://mechanics/formats":
            return {
                "contents": [
                    {
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": json.dumps(FORMATS_MECHANICS_DOC, indent=2),
                    }
                ]
            }
        if uri.startswith("rsenginemc://templates/"):
            tpl_name = uri[len("rsenginemc://templates/") :].strip("/")
            if not tpl_name:
                raise _ResourceNotFoundError(f"Missing template name in URI: {uri}")
            try:
                tpl = self.engine.get_template(tpl_name)
            except Exception as e:
                raise _ResourceNotFoundError(f"Unknown template '{tpl_name}': {e}") from e
            return {
                "contents": [
                    {
                        "uri": uri,
                        "mimeType": "application/json",
                        "text": json.dumps(tpl, indent=2),
                    }
                ]
            }
        if uri.startswith("rsenginemc://snapshot/") and uri.endswith(".svg"):
            cid = uri[len("rsenginemc://snapshot/") : -len(".svg")].strip("/")
            if not cid:
                raise _ResourceNotFoundError(f"Missing circuit_id in snapshot URI: {uri}")
            if cid in self.circuits:
                circuit = self.circuits[cid]
            else:
                try:
                    circuit = self.engine.get_template(cid)
                except Exception as e:
                    raise _ResourceNotFoundError(f"Unknown circuit_id '{cid}': {e}") from e
            svg_text = render_isometric_svg(circuit)
            return {
                "contents": [
                    {
                        "uri": uri,
                        "mimeType": "image/svg+xml",
                        "text": svg_text,
                    }
                ]
            }
        if uri.startswith("rsenginemc://analysis/"):
            tail = uri[len("rsenginemc://analysis/") :].strip("/")
            parts = tail.rsplit("/", 1)
            if len(parts) != 2 or not parts[0] or not parts[1]:
                raise _ResourceNotFoundError(
                    f"Invalid analysis resource URI '{uri}'; expected rsenginemc://analysis/<circuit_id>/<nets|nets.svg|footprint|footprint.svg|bom>"
                )
            cid, view = parts[0], parts[1].lower()
            if cid in self.circuits:
                circuit = self.circuits[cid]
            else:
                try:
                    circuit = self.engine.get_template(cid)
                except Exception as e:
                    raise _ResourceNotFoundError(f"Unknown circuit_id '{cid}': {e}") from e
            if view == "nets":
                payload = analyze_redstone_nets(circuit)
                return {
                    "contents": [
                        {"uri": uri, "mimeType": "application/json", "text": json.dumps(payload, indent=2)}
                    ]
                }
            if view == "nets.svg":
                svg_text = render_netlist_svg(circuit)
                return {"contents": [{"uri": uri, "mimeType": "image/svg+xml", "text": svg_text}]}
            if view == "footprint":
                payload = circuit_footprint(circuit, version=str(circuit.get("version") or "java_1_21_4"))
                return {
                    "contents": [
                        {"uri": uri, "mimeType": "application/json", "text": json.dumps(payload, indent=2)}
                    ]
                }
            if view == "footprint.svg":
                svg_text = render_chunk_footprint_svg(
                    circuit,
                    version=str(circuit.get("version") or "java_1_21_4"),
                )
                return {"contents": [{"uri": uri, "mimeType": "image/svg+xml", "text": svg_text}]}
            if view == "bom":
                payload = circuit_bom(circuit, by_layer=True)
                return {
                    "contents": [
                        {"uri": uri, "mimeType": "application/json", "text": json.dumps(payload, indent=2)}
                    ]
                }
            if view == "timing":
                payload = analyze_timing_paths(circuit)
                return {
                    "contents": [
                        {"uri": uri, "mimeType": "application/json", "text": json.dumps(payload, indent=2)}
                    ]
                }
            if view == "drc":
                eff_ver = str(circuit.get("version") or "java_1_21_4")
                drc_e = self.engine.drc(circuit, version=eff_ver)
                loops_e = detect_combinational_loops(circuit)
                push_e = check_piston_push_chains(circuit)
                nets_e = analyze_redstone_nets(circuit)
                payload = {
                    "circuit": str(circuit.get("name") or cid),
                    "version": eff_ver,
                    "valid": bool(drc_e.get("valid", True)),
                    "drc": drc_e,
                    "loops": loops_e,
                    "piston_push_chains": push_e,
                    "dead_wire_count": int((nets_e.get("stats") or {}).get("dead_wire_count", 0)),
                    "dead_wire_warnings": list(nets_e.get("dead_wire_warnings") or []),
                }
                return {
                    "contents": [
                        {"uri": uri, "mimeType": "application/json", "text": json.dumps(payload, indent=2)}
                    ]
                }
            raise _ResourceNotFoundError(f"Unknown analysis view '{view}' in URI: {uri}")
        raise _ResourceNotFoundError(f"Unknown resource URI: {uri}")

    # --- Unified Tool Dispatcher (Code Mode + ALL Legacy rs_* tools) ---

    def call_tool(self, name: str, args: Dict[str, Any]) -> Any:
        # Code-Mode 3 tools (always callable in both modes)
        if name == "search":
            return self._tool_search(query=args.get("query"), namespace=args.get("namespace"))
        if name == "describe":
            return self._tool_describe(str(args["name"]))
        if name == "execute":
            payload, _ = self._tool_execute(
                str(args["code"]),
                max_output_chars=int(args.get("max_output_chars", 16000)),
            )
            return payload

        # Legacy & extended rs_* tools (always callable directly even in --mode code)
        if name == "rs_list_templates":
            return self.engine.list_templates()

        if name == "rs_load_template":
            c = self.engine.get_template(args["template"])
            cid = args["circuit_id"]
            c["name"] = cid
            self.circuits[cid] = c
            rendered = self.engine.render_ascii(c)
            return {"circuit_id": cid, **rendered}

        if name == "rs_create_circuit":
            cid = args["circuit_id"]
            c: Dict[str, Any] = {
                "name": cid,
                "blocks": args.get("blocks", []),
                "inputs": args.get("inputs", []),
                "outputs": args.get("outputs", []),
            }
            if isinstance(args.get("environment"), dict):
                c["environment"] = dict(args["environment"])
            self.circuits[cid] = c
            return {"circuit_id": cid, **self.engine.render_ascii(c)}

        if name == "rs_edit_blocks":
            cid = args["circuit_id"]
            c = self._get(cid)
            b = CircuitBuilder.from_dict(c)
            for ed in args.get("edits", []):
                x, y, z = ed["pos"]
                blk = {k: v for k, v in ed.items() if k != "pos"}
                b.set(x, y, z, blk)
            updated = b.build()
            self.circuits[cid] = updated
            return {"circuit_id": cid, **self.engine.render_ascii(updated)}

        if name == "rs_render_ascii":
            return self.engine.render_ascii(self._get(args["circuit_id"]))

        if name == "rs_drc":
            return self.engine.drc(self._get(args["circuit_id"]), version=args.get("version"))

        if name == "rs_simulate":
            return self.engine.simulate(
                self._get(args["circuit_id"]),
                ticks=int(args.get("ticks", 20)),
                inputs=args.get("inputs"),
                schedule=args.get("schedule"),
                version=args.get("version"),
                environment=args.get("environment"),
                world_seed=args.get("world_seed"),
            )

        if name == "rs_analyze_world_logic":
            return self.engine.analyze_world_logic(
                self._get(args["circuit_id"]),
                version=args.get("version"),
                environment=args.get("environment"),
            )

        if name == "rs_enchanting_offers":
            return self.engine.enchanting_offers(
                str(args["item"]),
                xp_seed=int(args.get("xp_seed") or 0),
                bookshelves=args.get("bookshelves"),
                version=args.get("version"),
                circuit=self._get(args["circuit_id"]) if args.get("circuit_id") is not None else None,
                pos=args.get("pos"),
            )

        if name == "rs_optimize_world_logic":
            cid = args["circuit_id"]
            res = self.engine.optimize_world_logic(
                self._get(cid),
                version=args.get("version"),
                environment=args.get("environment"),
                objective=args.get("objective", "spawn_proof"),
                steps=int(args["steps"]) if "steps" in args and args["steps"] is not None else None,
                seed=int(args.get("seed", 42)),
                allow_replace_blocks=bool(args.get("allow_replace_blocks", False)),
            )
            save_id = args.get("save_as") or cid
            best = res["best_circuit"]
            best["name"] = save_id
            self.circuits[save_id] = best
            out = {
                "saved_as": save_id,
                "objective": res["objective"],
                "evaluations": res["evaluations"],
                "blocks_changed": res["blocks_changed"],
                "initial_spawn_proof": res["initial_spawn_proof"],
                "best_spawn_proof": res["best_spawn_proof"],
                "initial_mob_farm": res["initial_mob_farm"],
                "best_mob_farm": res["best_mob_farm"],
                "history": res.get("history", []),
            }
            for k in ("initial_crop_layout", "best_crop_layout", "initial_min_lights", "best_min_lights"):
                if k in res:
                    out[k] = res[k]
            return out

        if name == "rs_verify_truth_table":
            return self.engine.verify_truth_table(
                self._get(args["circuit_id"]),
                spec=args["spec"],
                settle_ticks=int(args["settle_ticks"]) if args.get("settle_ticks") is not None else None,
                require_drc=bool(args.get("require_drc", True)),
                version=args.get("version"),
            )

        if name == "rs_verify_symbolic_sat":
            return self.engine.verify_symbolic_sat(
                self._get(args["circuit_id"]),
                spec=args["spec"],
                settle_ticks=int(args["settle_ticks"]) if args.get("settle_ticks") is not None else None,
                version=args.get("version"),
            )

        if name == "rs_verify_fsm":
            return self.engine.verify_fsm(
                self._get(args["circuit_id"]),
                fsm=args["fsm"],
                max_states=int(args.get("max_states", 256)),
                version=args.get("version"),
            )

        if name == "rs_verify_temporal":
            return self.engine.verify_temporal(
                self._get(args["circuit_id"]),
                schedule=args.get("schedule", []),
                total_ticks=int(args.get("total_ticks", 60)),
                properties=args["properties"],
                version=args.get("version"),
            )

        if name == "rs_verify_hazards":
            return self.engine.verify_hazards(
                self._get(args["circuit_id"]),
                settle_ticks=int(args["settle_ticks"]) if args.get("settle_ticks") is not None else None,
                all_pairs=bool(args.get("all_pairs", False)),
                version=args.get("version"),
            )

        if name == "rs_verify_tileable":
            stride = tuple(args.get("stride", [0, 0, 1]))
            return self.engine.verify_tileable(
                self._get(args["circuit_id"]),
                stride=stride,
                settle_ticks=int(args.get("settle_ticks", 20)),
                version=args.get("version"),
            )

        if name == "rs_hill_climb":
            cid = args["circuit_id"]
            ts = tuple(args["tile_stride"]) if args.get("tile_stride") else None
            eb = _normalize_bounds_pair(args.get("editable_bounds"))
            res = self.engine.hill_climb(
                self._get(cid),
                spec=args.get("spec"),
                vectors=args.get("vectors"),
                strategy=args.get("strategy", "hybrid"),
                objective=args.get("objective", "balanced"),
                steps=int(args.get("steps", 1200)),
                restarts=int(args.get("restarts", 2)),
                seed=int(args.get("seed", 42)),
                settle_ticks=int(args["settle_ticks"]) if args.get("settle_ticks") is not None else None,
                editable_bounds=eb,
                tile_stride=ts,
                version=args.get("version"),
                versions=args.get("versions"),
            )
            save_id = args.get("save_as") or cid
            best = res["best_circuit"]
            best["name"] = save_id
            self.circuits[save_id] = best
            return {
                "saved_as": save_id,
                "elapsed_ms": res["elapsed_ms"],
                "evaluations": res["evaluations"],
                "pruned_blocks": res["pruned_blocks"],
                "initial_metrics": res["initial_metrics"],
                "best_metrics": res["best_metrics"],
                "pareto_front": res["pareto_front"],
                "ascii": self.engine.render_ascii(best)["ascii"],
            }

        if name == "rs_list_versions":
            return self.engine.list_versions()

        if name == "rs_verify_cross_version":
            return self.engine.verify_cross_version(
                self._get(args["circuit_id"]),
                spec=args["spec"],
                versions=args.get("versions"),
                settle_ticks=int(args["settle_ticks"]) if args.get("settle_ticks") is not None else None,
            )

        if name == "rs_verify_bedrock_determinism":
            return self.engine.verify_bedrock_determinism(
                self._get(args["circuit_id"]),
                spec=args["spec"],
                trials=int(args.get("trials", 16)),
            )

        if name == "rs_verify_physics":
            return self.engine.verify_physics(
                self._get(args["circuit_id"]),
                assertions=args["assertions"],
                schedule=args.get("schedule", []),
                total_ticks=int(args.get("total_ticks", 120)),
                version=args.get("version"),
            )

        if name == "rs_optimize_tnt_cannon":
            cid = args["circuit_id"]
            res = self.engine.optimize_tnt_cannon(
                self._get(cid),
                target=tuple(args["target"]),
                fire_port=args.get("fire_port", "FIRE"),
                total_ticks=int(args.get("total_ticks", 140)),
                steps=int(args.get("steps", 40)),
                seed=int(args.get("seed", 42)),
                max_charge_tnt=int(args["max_charge_tnt"]) if args.get("max_charge_tnt") is not None else None,
                min_charge_tnt=int(args.get("min_charge_tnt", 1)),
                restarts=int(args.get("restarts", 3)),
                exhaustive=bool(args.get("exhaustive", False)),
                max_shots_logged=int(args.get("max_shots_logged", 64)),
                reach_tolerance=float(args.get("reach_tolerance", 3.0)),
            )
            save_id = args.get("save_as") or cid
            best = res["best_circuit"]
            best["name"] = save_id
            self.circuits[save_id] = best
            return {
                "saved_as": save_id,
                "initial_dist": res["initial_dist"],
                "best_dist": res["best_dist"],
                "best_impact_pos": res["best_impact_pos"],
                "self_damage": res["self_damage"],
                "evaluations": res["evaluations"],
                "out_of_reach": res["out_of_reach"],
                "out_of_reach_reason": res["out_of_reach_reason"],
                "furthest_impact_pos": res["furthest_impact_pos"],
                "furthest_range": res["furthest_range"],
                "exhaustive_used": res["exhaustive_used"],
                "changes": res["changes"],
                "shots": res["shots"],
            }

        if name == "rs_optimize_mace_loadout":
            raw_tough = args.get("armor_toughness") if args.get("armor_toughness") is not None else args.get("toughness", 12.0)
            raw_crit = args.get("allow_crit") if args.get("allow_crit") is not None else args.get("critical", True)
            return self.engine.optimize_mace_loadout(
                target_health=float(args.get("target_health", 20.0)),
                armor=float(args.get("armor", 20.0)),
                toughness=float(raw_tough),
                protection=int(args.get("protection", 16)),
                max_height=int(args.get("max_height", 64)),
                critical=bool(raw_crit),
            )

        if name == "rs_load_schematic":
            c = load_any_schematic(args["path"])
            cid = args["circuit_id"]
            c["name"] = cid
            self.circuits[cid] = c
            rendered = self.engine.render_ascii(c)
            return {
                "circuit_id": cid,
                "inputs": c.get("inputs", []),
                "outputs": c.get("outputs", []),
                "inventories": len(c.get("inventories", [])),
                **rendered,
            }

        if name == "rs_jit_benchmark":
            return self.engine.jit_benchmark(
                self._get(args["circuit_id"]),
                version=args.get("version"),
                ticks=int(args.get("ticks", 50000)),
            )

        if name == "rs_run_trials":
            return self.engine.run_trials(
                self._get(args["circuit_id"]),
                trials=args["trials"],
                version=args.get("version"),
                max_threads=int(args["max_threads"]) if args.get("max_threads") is not None else 16,
                world_seed=args.get("world_seed"),
            )

        if name == "rs_causal_backtrace":
            c = self._get(args["circuit_id"])
            gt = int(args.get("gt", 20))
            tl = self.engine.timeline_open(
                c,
                version=args.get("version"),
                actions=args.get("actions", []),
                world_seed=args.get("world_seed"),
            )
            tid = int(tl["timeline_id"])
            try:
                self.engine.timeline_seek(tid, gt)
                pos = tuple(int(v) for v in args["pos"][:3])
                return self.engine.timeline_causal_trace(
                    tid,
                    pos=pos,
                    gt=gt,
                    window_gt=int(args.get("window_gt", 24)),
                    max_depth=int(args.get("max_depth", 16)),
                )
            finally:
                self.engine.timeline_close(tid)

        if name == "rs_explain_change":
            return self._rs_api.timeline.explain(
                self._get(args["circuit_id"]),
                pos=args["pos"],
                gt=int(args["gt"]) if args.get("gt") is not None else None,
                actions=args.get("actions"),
                max_depth=int(args.get("max_depth", 8)),
                version=str(args.get("version") or "java_1_21_4"),
                world_seed=args.get("world_seed"),
            )

        if name == "rs_slice_view":
            return self._rs_api.viz.slice(
                self._get(args["circuit_id"]),
                axis=str(args.get("axis") or "y"),
                layers=args.get("layers"),
                bounds=args.get("bounds"),
                gt=int(args["gt"]) if args.get("gt") is not None else None,
                actions=args.get("actions"),
                version=args.get("version"),
                show_state=bool(args.get("show_state", True)),
                world_seed=args.get("world_seed"),
            )

        if name == "rs_diff_versions":
            return self._rs_api.verify.diff_versions(
                self._get(args["circuit_id"]),
                versions=args.get("versions"),
                ticks=int(args.get("ticks", 40)),
                actions=args.get("actions"),
                seed=int(args.get("seed", 0)),
            )

        if name == "rs_diff_circuits":
            return self._rs_api.sim.diff_circuits(
                self._get(args["circuit_a"]),
                self._get(args["circuit_b"]),
            )

        if name in ("rs_timeline_step_subtick", "timeline.step_subtick"):
            steps = max(1, int(args.get("steps", 1)))
            if args.get("timeline_id") is not None:
                tid = int(args["timeline_id"])
                out: Dict[str, Any] = {}
                trace: List[Dict[str, Any]] = []
                for _ in range(steps):
                    out = self.engine.timeline_step_subtick(tid)
                    if steps > 1:
                        trace.append(out.get("subtick_step", {}))
                if steps > 1:
                    out["subtick_steps"] = trace
                return out
            if args.get("circuit_id") is not None:
                c = self._get(args["circuit_id"])
                tl = self.engine.timeline_open(
                    c,
                    version=args.get("version"),
                    actions=args.get("actions", []),
                    world_seed=args.get("world_seed"),
                )
                tid = int(tl["timeline_id"])
                try:
                    out = {}
                    trace = []
                    for _ in range(steps):
                        out = self.engine.timeline_step_subtick(tid)
                        if steps > 1:
                            trace.append(out.get("subtick_step", {}))
                    if steps > 1:
                        out["subtick_steps"] = trace
                    return out
                finally:
                    self.engine.timeline_close(tid)
            raise ValueError("rs_timeline_step_subtick requires either 'timeline_id' or 'circuit_id'")

        if name in _TIMELINE_RPC_TOOLS:
            method, keys = _TIMELINE_RPC_TOOLS[name]
            kwargs = {k: args[k] for k in keys if args.get(k) is not None}
            if args.get("timeline_id") is not None:
                return getattr(self.engine, method)(int(args["timeline_id"]), **kwargs)
            if args.get("circuit_id") is None:
                raise ValueError(f"{name} requires either 'timeline_id' or 'circuit_id'")
            tl = self.engine.timeline_open(
                self._get(args["circuit_id"]),
                version=args.get("version"),
                world_seed=args.get("world_seed"),
            )
            tid = int(tl["timeline_id"])
            try:
                if int(args.get("gt") or 0) > 0:
                    self.engine.timeline_seek(tid, int(args["gt"]))
                return getattr(self.engine, method)(tid, **kwargs)
            finally:
                self.engine.timeline_close(tid)

        if name == "rs_timeline_waveform":
            return self._rs_api.timeline.waveform(
                self._get(args["circuit_id"]),
                ticks=int(args.get("ticks", 20)),
                actions=args.get("actions"),
                ports=args.get("ports"),
                probes=args.get("probes"),
                include_subticks=bool(args.get("include_subticks", True)),
                svg=bool(args.get("svg", False)),
                output_path=args.get("output_path"),
                version=args.get("version"),
                world_seed=args.get("world_seed"),
            )

        if name == "rs_render_svg":
            return self._rs_api.sim.render_svg(
                self._get(args["circuit_id"]),
                gt=int(args["gt"]) if args.get("gt") is not None else None,
                actions=args.get("actions"),
                rotation=int(args.get("rotation", 0)),
                layer_max_y=int(args["layer_max_y"]) if args.get("layer_max_y") is not None else None,
                show_subticks=bool(args.get("show_subticks", False)),
                qc_links=bool(args.get("qc_links", True)),
                output_path=args.get("output_path"),
                version=args.get("version"),
                world_seed=args.get("world_seed"),
                width=int(args.get("width", 720)),
                height=int(args.get("height", 460)),
                show_labels=bool(args.get("show_labels", True)),
                title=args.get("title"),
                projection=str(args.get("projection") or "iso"),
                light_overlay=args.get("light_overlay", False),
                power_heatmap=bool(args.get("power_heatmap", False)),
            )

        if name == "rs_six_view":
            return self._rs_api.viz.six_view(
                self._get(args["circuit_id"]),
                gt=int(args["gt"]) if args.get("gt") is not None else None,
                actions=args.get("actions"),
                light_overlay=bool(args.get("light_overlay", False)),
                power_heatmap=bool(args.get("power_heatmap", False)),
                attach=False,
                version=args.get("version"),
                world_seed=args.get("world_seed"),
                qc_links=bool(args.get("qc_links", True)),
                show_subticks=bool(args.get("show_subticks", False)),
                output_path=args.get("output_path"),
            )

        if name == "rs_inspect_bundle":
            return self._rs_api.viz.inspect_bundle(
                self._get(args["circuit_id"]),
                gt=int(args["gt"]) if args.get("gt") is not None else None,
                actions=args.get("actions"),
                angles=args.get("angles") or (0, 1, 2, 3),
                axes=args.get("axes") or ("y", "x"),
                light_overlay=bool(args.get("light_overlay", False)),
                attach=False,
                version=args.get("version"),
                world_seed=args.get("world_seed"),
                output_path=args.get("output_path"),
            )

        if name == "rs_export":
            return self._export_circuit(
                self._get(args["circuit_id"]),
                args["format"],
                args["output_path"],
                version=int(args["version"]) if args.get("version") is not None else None,
                include_nbt=bool(args.get("include_nbt", True)),
                compress_fill=bool(args.get("compress_fill", False)),
                data_merge=bool(args.get("data_merge", False)),
            )

        if name == "rs_decompile_circuit":
            rep = self.engine.decompile_circuit(
                self._get(args["circuit_id"]),
                version=args.get("version"),
            )
            lang = args.get("lang", "all")
            if lang != "all" and lang in rep.get("code", {}):
                return {
                    "name": rep["name"],
                    "kind": rep["kind"],
                    "kind_label": rep["kind_label"],
                    "headline": rep["headline"],
                    "latency_gt": rep["latency_gt"],
                    "equations": rep["equations"],
                    "lang": lang,
                    "code": rep["code"][lang],
                }
            return rep

        if name == "rs_mc_verify_ground_truth":
            c = self._get(args["circuit_id"])
            return self._run_mc_verify_ground_truth(c, spec=args["spec"], **args)

        if name == "rs_spawn_entity":
            c = self._get(args["circuit_id"])
            ent = dict(args["entity"])
            ents = list(c.get("entities") or [])
            ents.append(ent)
            c["entities"] = ents
            return {
                "circuit_id": args["circuit_id"],
                "entity_count": len(ents),
                "added": ent,
            }

        if name == "rs_mc_deploy":
            from .mc_server import RconClient, deploy_circuit

            c = self._get(args["circuit_id"])
            origin = tuple(args.get("origin", [0, -59, 0]))
            rcon_port = int(args.get("rcon_port", 25575))
            rcon_pw = str(args.get("rcon_password", "rsforge_rcon"))
            with RconClient("127.0.0.1", rcon_port, rcon_pw) as rcon:
                off = deploy_circuit(rcon, c, origin=origin)
            return {
                "deployed": args["circuit_id"],
                "origin": list(origin),
                "offset": list(off),
                "blocks": len(c.get("blocks", [])),
            }

        raise ValueError(f"Unknown tool: {name}")

    def handle_jsonrpc(self, msg: Dict[str, Any]) -> Dict[str, Any] | None:
        with self._lock:
            return self._handle_jsonrpc_unlocked(msg)

    def _handle_jsonrpc_unlocked(self, msg: Dict[str, Any]) -> Dict[str, Any] | None:
        is_notification = "id" not in msg
        mid = msg.get("id")
        method = str(msg.get("method", ""))
        params = msg.get("params") or {}

        # Notifications carry no id and must never receive a response
        if is_notification or method.startswith("notifications/"):
            return None

        if method == "initialize":
            req_proto = str(params.get("protocolVersion", ""))
            negotiated = req_proto if req_proto in _SUPPORTED_PROTOCOL_VERSIONS else _SUPPORTED_PROTOCOL_VERSIONS[1]
            return {
                "jsonrpc": "2.0",
                "id": mid,
                "result": {
                    "protocolVersion": negotiated,
                    "serverInfo": {"name": "redstoneforge", "version": "0.5.0"},
                    "capabilities": {
                        "tools": {},
                        "resources": {},
                        "prompts": {},
                        "logging": {},
                    },
                    "instructions": (
                        "RSEngineMC Code Mode exposes 3 tools: `search` (discover namespaces), "
                        "`describe` (typed signatures + examples), and `execute` (sandboxed Python "
                        "pipelines with pre-bound `rs`, `Circuit`, `rs.store`, and `rs.bench.run`). "
                        "Compose multi-step build/simulate/verify/optimize/export pipelines in a single execute() call."
                    ),
                },
            }
        if method == "ping":
            return {"jsonrpc": "2.0", "id": mid, "result": {}}
        if method == "logging/setLevel":
            self._log_level = str(params.get("level", "info"))
            return {"jsonrpc": "2.0", "id": mid, "result": {}}
        if method == "tools/list":
            listed = CODE_MODE_TOOLS if self.mode == "code" else LEGACY_TOOLS
            return {"jsonrpc": "2.0", "id": mid, "result": {"tools": listed}}
        if method == "resources/list":
            return {"jsonrpc": "2.0", "id": mid, "result": {"resources": self.list_resources()}}
        if method == "resources/templates/list":
            return {"jsonrpc": "2.0", "id": mid, "result": {"resourceTemplates": self.list_resource_templates()}}
        if method == "resources/read":
            uri = str(params.get("uri", ""))
            try:
                res = self.read_resource(uri)
                return {"jsonrpc": "2.0", "id": mid, "result": res}
            except _ResourceNotFoundError as e:
                return {
                    "jsonrpc": "2.0",
                    "id": mid,
                    "error": {"code": -32002, "message": str(e), "data": {"uri": uri}},
                }
            except Exception as e:
                return {
                    "jsonrpc": "2.0",
                    "id": mid,
                    "error": {"code": -32602, "message": str(e)},
                }
        if method == "prompts/list":
            return {"jsonrpc": "2.0", "id": mid, "result": {"prompts": self.list_prompts()}}
        if method == "prompts/get":
            pname = str(params.get("name", ""))
            pargs = params.get("arguments") or {}
            try:
                res = self.get_prompt(pname, pargs)
                return {"jsonrpc": "2.0", "id": mid, "result": res}
            except Exception as e:
                return {
                    "jsonrpc": "2.0",
                    "id": mid,
                    "error": {"code": -32602, "message": str(e)},
                }
        if method == "tools/call":
            tname = params.get("name", "")
            targs = params.get("arguments") or {}
            meta_obj = params.get("_meta") if isinstance(params.get("_meta"), dict) else None
            if meta_obj is None and isinstance(targs, dict) and isinstance(targs.get("_meta"), dict):
                meta_obj = targs.get("_meta")
            prog_tok = meta_obj.get("progressToken") if isinstance(meta_obj, dict) else None
            prev_tok = getattr(self._progress_local, "progress_token", None)
            self._progress_local.progress_token = prog_tok
            try:
                if tname == "execute":
                    payload, compact_text, attached_svgs, unwrapped_ascii = self._tool_execute_full(
                        str(targs["code"]),
                        max_output_chars=int(targs.get("max_output_chars", 16000)),
                    )
                    exec_content: List[Dict[str, Any]] = [{"type": "text", "text": compact_text}]
                    if unwrapped_ascii:
                        exec_content.append({"type": "text", "text": unwrapped_ascii})
                    for att in attached_svgs:
                        svg_str = att.get("svg")
                        if isinstance(svg_str, str) and svg_str:
                            exec_content.append(
                                {
                                    "type": "image",
                                    "data": base64.b64encode(svg_str.encode("utf-8")).decode("ascii"),
                                    "mimeType": "image/svg+xml",
                                }
                            )
                    return {
                        "jsonrpc": "2.0",
                        "id": mid,
                        "result": {
                            "content": exec_content,
                            "structuredContent": payload,
                            "isError": not bool(payload.get("ok", False)),
                        },
                    }
                res = self.call_tool(tname, targs)
                if (
                    tname in ("rs_render_svg", "rs_six_view", "rs_timeline_waveform", "rs_inspect_bundle")
                    and isinstance(res, dict)
                    and isinstance(res.get("svg"), str)
                    and res["svg"]
                ):
                    svg_raw = res["svg"]
                    svg_bytes = len(svg_raw.encode("utf-8"))
                    include_svg_text = bool(targs.get("include_svg_text", False))
                    text_payload = dict(res)
                    text_payload["svg_bytes"] = svg_bytes
                    if not include_svg_text:
                        text_payload.pop("svg", None)
                        text_payload["image_attached"] = True
                    content_blocks: List[Dict[str, Any]] = [
                        {"type": "text", "text": json.dumps(text_payload, indent=2)},
                        {
                            "type": "image",
                            "data": base64.b64encode(svg_raw.encode("utf-8")).decode("ascii"),
                            "mimeType": "image/svg+xml",
                        },
                    ]
                    if (
                        tname == "rs_inspect_bundle"
                        and isinstance(text_payload.get("ascii"), str)
                        and "\n" in text_payload["ascii"]
                    ):
                        content_blocks.append({"type": "text", "text": text_payload["ascii"]})
                    out_result: Dict[str, Any] = {
                        "content": content_blocks,
                        "structuredContent": text_payload,
                        "isError": False,
                    }
                    return {"jsonrpc": "2.0", "id": mid, "result": out_result}

                content_blocks = [
                    {"type": "text", "text": json.dumps(res, indent=2)}
                ]
                if (
                    tname == "rs_slice_view"
                    and isinstance(res, dict)
                    and isinstance(res.get("ascii"), str)
                    and "\n" in res["ascii"]
                ):
                    content_blocks.append({"type": "text", "text": res["ascii"]})
                out_result = {
                    "content": content_blocks,
                    "isError": False,
                }
                if isinstance(res, dict):
                    out_result["structuredContent"] = res
                return {"jsonrpc": "2.0", "id": mid, "result": out_result}
            except Exception as e:
                recovery = _format_recovery_hint(e, None, e.__traceback__, self)
                err_payload: Dict[str, Any] = {
                    "ok": False,
                    "error": f"{type(e).__name__}: {e}",
                    **recovery,
                    "store_keys": sorted(self.circuits.keys()),
                }
                err_text = f"Error: {e}"
                if recovery.get("hint"):
                    err_text += f"\nHint: {recovery['hint']}"
                return {
                    "jsonrpc": "2.0",
                    "id": mid,
                    "result": {
                        "content": [{"type": "text", "text": err_text}],
                        "structuredContent": err_payload,
                        "isError": True,
                    },
                }
            finally:
                self._progress_local.progress_token = prev_tok
        return {
            "jsonrpc": "2.0",
            "id": mid,
            "error": {"code": -32601, "message": f"Method not found: {method}"},
        }

    def run_stdio(self) -> None:
        proto_out = sys.stdout
        sys.stdout = sys.stderr
        try:
            for line in sys.stdin:
                line = line.strip()
                if not line:
                    continue
                try:
                    msg = json.loads(line)
                except json.JSONDecodeError as e:
                    err = {
                        "jsonrpc": "2.0",
                        "id": None,
                        "error": {"code": -32700, "message": f"Parse error: {e}"},
                    }
                    proto_out.write(json.dumps(err) + "\n")
                    proto_out.flush()
                    continue
                if not isinstance(msg, dict):
                    err = {
                        "jsonrpc": "2.0",
                        "id": None,
                        "error": {"code": -32600, "message": "Invalid JSON-RPC request"},
                    }
                    proto_out.write(json.dumps(err) + "\n")
                    proto_out.flush()
                    continue
                resp = self.handle_jsonrpc(msg)
                if resp is not None:
                    proto_out.write(json.dumps(resp) + "\n")
                    proto_out.flush()
        finally:
            sys.stdout = proto_out
            self.engine.close()


# =============================================================================
# 7. LOOPBACK STREAMABLE HTTP MCP SERVER (POST /mcp + DELETE /mcp + GET /health)
# =============================================================================

def _is_loopback_origin(origin: str) -> bool:
    if not origin:
        return True
    try:
        parsed = urlparse(origin)
        host = (parsed.hostname or "").lower()
        return parsed.scheme in ("http", "https") and host in ("localhost", "127.0.0.1", "::1")
    except Exception:
        return False


def start_http_server(
    host: str = "127.0.0.1",
    port: int = 4312,
    mode: str = "code",
) -> Tuple[ThreadingHTTPServer, RedstoneMcpServer]:
    """Create and bind a loopback Streamable HTTP MCP server returning `(httpd, mcp_server)`.

    Supports:
      - `POST /mcp` (JSON-RPC 2.0 single/batch with `Mcp-Session-Id` header)
      - `GET /mcp` with `Accept: text/event-stream` (SSE stream routed by `Mcp-Session-Id`
        emitting live `notifications/progress` events when `_meta.progressToken` is supplied)
      - `DELETE /mcp` (session cleanup & SSE termination)
      - `GET /health`
    """
    mcp = RedstoneMcpServer(mode=mode)
    session_id = str(uuid.uuid4())
    stop_event = threading.Event()
    sse_lock = threading.Lock()
    sse_sessions: Dict[str, List[queue.Queue]] = {session_id: []}

    def _broadcast_sse(sid: str, notif: Dict[str, Any]) -> None:
        with sse_lock:
            targets = list(sse_sessions.get(sid) or [])
        for q in targets:
            try:
                q.put_nowait(notif)
            except queue.Full:
                try:
                    q.get_nowait()
                except queue.Empty:
                    pass
                try:
                    q.put_nowait(notif)
                except Exception:
                    pass

    def _close_sse_session(sid: Optional[str] = None) -> None:
        with sse_lock:
            if sid is None:
                queues_to_wake = [q for ql in sse_sessions.values() for q in ql]
            else:
                queues_to_wake = list(sse_sessions.get(sid) or [])
        for q in queues_to_wake:
            try:
                q.put_nowait(None)
            except Exception:
                pass

    def _on_progress(notif: Dict[str, Any]) -> None:
        target_sid = getattr(mcp._progress_local, "session_id", None) or session_id
        _broadcast_sse(str(target_sid), notif)

    mcp._progress_callback = _on_progress

    class _SseThreadingHTTPServer(ThreadingHTTPServer):
        daemon_threads = True
        allow_reuse_address = True

        def shutdown(self) -> None:
            stop_event.set()
            _close_sse_session(None)
            super().shutdown()

    class _McpHttpHandler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
            pass

        def _check_origin(self) -> bool:
            origin = self.headers.get("Origin", "")
            if origin and not _is_loopback_origin(origin):
                self._send_json(403, {"ok": False, "error": "Forbidden Origin; only loopback origins are allowed"})
                return False
            return True

        def _cors_headers(self) -> Dict[str, str]:
            origin = self.headers.get("Origin", "")
            if origin and _is_loopback_origin(origin):
                return {
                    "Access-Control-Allow-Origin": origin,
                    "Vary": "Origin",
                    "Access-Control-Allow-Methods": "GET, POST, DELETE, OPTIONS",
                    "Access-Control-Allow-Headers": "Content-Type, Accept, Mcp-Session-Id, Mcp-Protocol-Version, Last-Event-ID",
                    "Access-Control-Expose-Headers": "Mcp-Session-Id",
                }
            return {}

        def _send_json(self, status: int, body: Any, extra_headers: Optional[Dict[str, str]] = None) -> None:
            raw = json.dumps(body, separators=(",", ":")).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            merged_hdrs = self._cors_headers()
            if extra_headers:
                merged_hdrs.update(extra_headers)
            for k, v in merged_hdrs.items():
                self.send_header(k, v)
            self.end_headers()
            self.wfile.write(raw)

        def do_OPTIONS(self) -> None:  # noqa: N802
            if not self._check_origin():
                return
            self.send_response(204)
            self.send_header("Allow", "GET, POST, DELETE, OPTIONS")
            for k, v in self._cors_headers().items():
                self.send_header(k, v)
            self.send_header("Content-Length", "0")
            self.end_headers()

        def do_GET(self) -> None:  # noqa: N802
            if not self._check_origin():
                return
            path = self.path.split("?", 1)[0]
            if path == "/health":
                self._send_json(
                    200,
                    {
                        "ok": True,
                        "server": "redstoneforge",
                        "version": "0.5.0",
                        "mode": mcp.mode,
                        "protocol": _SUPPORTED_PROTOCOL_VERSIONS[1],
                        "store_count": len(mcp.circuits),
                        "session_id": session_id,
                    },
                )
                return
            if path == "/mcp":
                accept_hdr = (self.headers.get("Accept") or "").lower()
                if "text/event-stream" not in accept_hdr:
                    self._send_json(
                        405,
                        {"ok": False, "error": "GET /mcp SSE stream requires Accept: text/event-stream; POST JSON-RPC 2.0 to /mcp"},
                        extra_headers={"Allow": "GET, POST, DELETE, OPTIONS"},
                    )
                    return
                req_sid = (self.headers.get("Mcp-Session-Id") or "").strip()
                if req_sid and req_sid != session_id:
                    self._send_json(
                        404,
                        {"ok": False, "error": f"Unknown Mcp-Session-Id '{req_sid}'"},
                    )
                    return
                target_sid = req_sid or session_id
                sub_q: queue.Queue = queue.Queue(maxsize=256)
                with sse_lock:
                    sse_sessions.setdefault(target_sid, []).append(sub_q)
                try:
                    self.send_response(200)
                    self.send_header("Content-Type", "text/event-stream; charset=utf-8")
                    self.send_header("Cache-Control", "no-cache")
                    self.send_header("Connection", "keep-alive")
                    self.send_header("Mcp-Session-Id", target_sid)
                    for k, v in self._cors_headers().items():
                        self.send_header(k, v)
                    self.end_headers()
                    self.wfile.write(f": connected session={target_sid}\n\n".encode("utf-8"))
                    self.wfile.flush()
                    ev_id = 0
                    idle_ticks = 0
                    while not stop_event.is_set():
                        try:
                            item = sub_q.get(timeout=0.05)
                        except queue.Empty:
                            idle_ticks += 1
                            if idle_ticks >= 300:
                                idle_ticks = 0
                                try:
                                    self.wfile.write(b": keepalive\n\n")
                                    self.wfile.flush()
                                except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError, OSError):
                                    break
                            continue
                        if item is None:
                            break
                        idle_ticks = 0
                        ev_id += 1
                        payload_line = json.dumps(item, separators=(",", ":"))
                        chunk = f"id: {ev_id}\nevent: message\ndata: {payload_line}\n\n".encode("utf-8")
                        try:
                            self.wfile.write(chunk)
                            self.wfile.flush()
                        except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError, OSError):
                            break
                except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError, OSError):
                    pass
                finally:
                    with sse_lock:
                        ql = sse_sessions.get(target_sid)
                        if ql and sub_q in ql:
                            ql.remove(sub_q)
                return
            self._send_json(404, {"ok": False, "error": "Not found; use GET /health, GET /mcp (SSE), or POST /mcp"})

        def do_DELETE(self) -> None:  # noqa: N802
            if not self._check_origin():
                return
            if self.path.split("?", 1)[0] != "/mcp":
                self._send_json(404, {"ok": False, "error": "Not found"})
                return
            req_sid = (self.headers.get("Mcp-Session-Id") or "").strip() or session_id
            _close_sse_session(req_sid)
            mcp.close_session_handles()
            self.send_response(204)
            for k, v in self._cors_headers().items():
                self.send_header(k, v)
            self.send_header("Content-Length", "0")
            self.end_headers()

        def do_POST(self) -> None:  # noqa: N802
            if not self._check_origin():
                return
            if self.path.split("?", 1)[0] != "/mcp":
                self._send_json(404, {"ok": False, "error": "Not found; POST JSON-RPC 2.0 to /mcp"})
                return
            try:
                length = int(self.headers.get("Content-Length", "0"))
            except ValueError:
                self._send_json(
                    400,
                    {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "Invalid Content-Length"}},
                )
                return
            if length < 0 or length > _MAX_HTTP_BODY_BYTES:
                self._send_json(
                    413,
                    {"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "Request payload too large"}},
                )
                return
            try:
                raw = self.rfile.read(length).decode("utf-8")
                payload = json.loads(raw)
            except Exception as e:
                self._send_json(
                    400,
                    {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": f"Parse error: {e}"}},
                )
                return

            req_sid = (self.headers.get("Mcp-Session-Id") or "").strip()
            active_sid = req_sid if (req_sid == session_id) else session_id
            sess_hdr = {"Mcp-Session-Id": active_sid}
            prev_sid = getattr(mcp._progress_local, "session_id", None)
            mcp._progress_local.session_id = active_sid
            try:
                if isinstance(payload, list):
                    out = []
                    for item in payload:
                        if isinstance(item, dict):
                            r = mcp.handle_jsonrpc(item)
                            if r is not None:
                                out.append(r)
                    if not out:
                        self.send_response(202)
                        self.send_header("Mcp-Session-Id", active_sid)
                        self.send_header("Content-Length", "0")
                        self.end_headers()
                        return
                    self._send_json(200, out, extra_headers=sess_hdr)
                    return

                if not isinstance(payload, dict):
                    self._send_json(
                        400,
                        {"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "Invalid JSON-RPC request"}},
                    )
                    return

                resp = mcp.handle_jsonrpc(payload)
                if resp is None:
                    self.send_response(202)
                    self.send_header("Mcp-Session-Id", active_sid)
                    self.send_header("Content-Length", "0")
                    self.end_headers()
                    return
                self._send_json(200, resp, extra_headers=sess_hdr)
            finally:
                mcp._progress_local.session_id = prev_sid

    httpd = _SseThreadingHTTPServer((host, int(port)), _McpHttpHandler)
    return httpd, mcp


def serve_http(host: str = "127.0.0.1", port: int = 4312, mode: str = "code") -> None:
    """Run a loopback Streamable HTTP MCP endpoint (`POST /mcp` JSON-RPC 2.0 + `GET /health`)."""
    httpd, mcp = start_http_server(host=host, port=port, mode=mode)
    actual_host, actual_port = httpd.server_address[:2]
    print(
        f"RSEngineMC MCP HTTP server listening on http://{actual_host}:{actual_port}/mcp "
        f"(mode={mode}, health=http://{actual_host}:{actual_port}/health)",
        file=sys.stderr,
        flush=True,
    )
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        httpd.shutdown()
        httpd.server_close()
        mcp.close()


def _parse_host_port(spec: str, default_port: int = 4312) -> Tuple[str, int]:
    s = spec.strip()
    if ":" in s:
        host, port_str = s.rsplit(":", 1)
        return (host or "127.0.0.1"), int(port_str)
    if s.isdigit():
        return "127.0.0.1", int(s)
    return s, default_port


def main(
    argv: Optional[Sequence[str]] = None,
    *,
    mode: Optional[str] = None,
    http: Optional[str] = None,
) -> None:
    if mode is None and http is None:
        parser = argparse.ArgumentParser(
            prog="rsforge-mcp",
            description="RSEngineMC Model Context Protocol (MCP) server (Code Mode + Full Legacy + HTTP).",
        )
        parser.add_argument(
            "--mode",
            default="code",
            choices=["code", "full"],
            help="Tool surface mode: 'code' (default: 3 tools search/describe/execute) or 'full' (all legacy rs_* tools).",
        )
        parser.add_argument(
            "--http",
            default=None,
            metavar="HOST:PORT",
            help="Optional loopback Streamable HTTP MCP bind address (e.g. 127.0.0.1:4312).",
        )
        parsed = parser.parse_args(list(argv) if argv is not None else None)
        mode = parsed.mode
        http = parsed.http

    selected_mode = mode or "code"
    if http:
        host, port = _parse_host_port(http)
        serve_http(host=host, port=port, mode=selected_mode)
    else:
        RedstoneMcpServer(mode=selected_mode).run_stdio()


if __name__ == "__main__":
    main()
