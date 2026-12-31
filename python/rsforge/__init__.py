"""RedstoneForge: Minecraft Java 1.21+ Redstone Simulation, Formal Verification & Hill-Climbing SDK."""

from .bench import compare_reports, format_bench_table, run_benchmarks
from .client import RedstoneEngine, RedstoneEngineError
from .dsl import CircuitBuilder
from .mcp_server import RedstoneMcpServer
from .export import export_mcfunction, export_sponge_schem, to_minecraft_blockstate
from .schematics import (
    export_litematic,
    from_minecraft_blockstate,
    load_any_schematic,
    load_litematic,
    load_schem,
    load_structure_nbt,
)
from .mc_server import (
    HeadedVerificationRequiredError,
    MinecraftServer,
    MineflayerBot,
    RconClient,
    assert_headed_client_online,
    configure_headed_studio,
    deploy_circuit,
    differential_verify_pulse_tff,
    differential_verify_truth_table,
    frame_headed_camera,
    launch_minecraft_launcher,
    list_online_players,
    orbit_headed_camera,
    prep_lab_pad,
    show_actionbar,
    show_title,
    start_window_recording,
    stop_window_recording,
    wait_for_headed_client,
)
from .visualizer import (
    format_waveform_ascii,
    render_html_viewer,
    render_isometric_svg,
    render_waveform_svg,
)

__all__ = [
    "RedstoneEngine",
    "RedstoneEngineError",
    "RedstoneMcpServer",
    "CircuitBuilder",
    "run_benchmarks",
    "compare_reports",
    "format_bench_table",
    "export_mcfunction",
    "export_sponge_schem",
    "export_litematic",
    "load_litematic",
    "load_schem",
    "load_structure_nbt",
    "load_any_schematic",
    "from_minecraft_blockstate",
    "to_minecraft_blockstate",
    "render_html_viewer",
    "render_isometric_svg",
    "render_waveform_svg",
    "format_waveform_ascii",
    "HeadedVerificationRequiredError",
    "MinecraftServer",
    "MineflayerBot",
    "RconClient",
    "assert_headed_client_online",
    "configure_headed_studio",
    "deploy_circuit",
    "differential_verify_truth_table",
    "differential_verify_pulse_tff",
    "frame_headed_camera",
    "launch_minecraft_launcher",
    "list_online_players",
    "orbit_headed_camera",
    "prep_lab_pad",
    "show_actionbar",
    "show_title",
    "start_window_recording",
    "stop_window_recording",
    "wait_for_headed_client",
]
