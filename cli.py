"""Top-level convenience CLI for RSEngineMC (studio, jit-bench, templates, verify, world-logic, spawn-proof, hill-climb, export, mc-verify, mcp)."""

from __future__ import annotations
import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "python"))

from rsforge import (
    RedstoneEngine,
    export_litematic,
    export_mcfunction,
    export_sponge_schem,
    load_any_schematic,
    render_html_viewer,
)
from rsforge.mcp_server import main as mcp_main


def main() -> None:
    parser = argparse.ArgumentParser(
        prog="rsforge",
        description="RedstoneForge: Minecraft Java 1.21+ Redstone Verification & Hill-Climbing Engine",
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    sub.add_parser("templates", help="List built-in verified redstone & physics templates")
    sub.add_parser("versions", help="List all supported Minecraft editions & redstone version rules")

    p_cv = sub.add_parser("cross-verify", help="Verify a circuit across all Minecraft versions (Beta 1.7.3 -> Java 1.21 + Bedrock)")
    p_cv.add_argument("target", help="Template name or path to circuit .json")
    p_cv.add_argument("--spec", required=True)

    p_can = sub.add_parser("cannon", help="Hill-climb a TNT cannon to hit a 3D target coordinate (X Y Z)")
    p_can.add_argument("target", nargs="?", default="tnt_cannon")
    p_can.add_argument("--aim", nargs=3, type=float, default=[24.0, 2.0, 1.5], metavar=("X", "Y", "Z"))
    p_can.add_argument("--steps", type=int, default=40)

    p_mj = sub.add_parser("mujoco-export", help="Compile any Minecraft circuit into MuJoCo MJCF .xml + 3D OpenGL PNG")
    p_mj.add_argument("target", help="Template name or circuit .json")
    p_mj.add_argument("--out-xml", required=True)
    p_mj.add_argument("--out-png", help="Optional rendered MuJoCo 3D OpenGL PNG")

    p_mcv = sub.add_parser(
        "mc-verify",
        help="Headed differential ground-truth verify a circuit LIVE inside a real Minecraft Java 1.21.4 client",
    )
    p_mcv.add_argument("target", help="Template name or path to circuit .json")
    p_mcv.add_argument("--spec", required=True, help="e.g. 'Y = A ^ B' or 'Y = sub(A, B)'")
    p_mcv.add_argument("--player", help="Headed Minecraft Java player username (auto-detects first real player if omitted)")
    p_mcv.add_argument("--host", default="127.0.0.1", help="Server host address (for --connect-only / display)")
    p_mcv.add_argument("--settle", type=int, default=20, help="Ticks to settle per input vector")
    p_mcv.add_argument("--dwell", type=float, default=0.55, help="Visual dwell seconds per vector in headed client")
    p_mcv.add_argument("--wait-timeout", type=float, default=180.0, help="Seconds to wait for headed Minecraft client to join")
    p_mcv.add_argument("--launch-client", action="store_true", help="Open the installed official Minecraft Launcher")
    p_mcv.add_argument("--record", help="Optional MP4 output path to capture the real Minecraft window via ffmpeg")
    p_mcv.add_argument("--window-title", default="Minecraft 1.21.4", help="Minecraft window title for --record")
    p_mcv.add_argument("--connect-only", action="store_true", help="Connect to an already running RCON/MC server instead of booting one")
    p_mcv.add_argument("--with-bot", action="store_true", help="Also spawn optional Mineflayer RedstoneAgent actor alongside the headed player")
    p_mcv.add_argument("--rcon-port", type=int, default=25575)
    p_mcv.add_argument("--mc-port", type=int, default=25565)
    p_mcv.add_argument("--rcon-password", default="rsforge_rcon")

    p_mcs = sub.add_parser(
        "mc-server",
        help="Run the local Minecraft Java 1.21.4 verification lab server for your headed client (joinable on localhost:25565)",
    )
    p_mcs.add_argument("--deploy", help="Optional template name or circuit .json to paste at (0, -59, 0) on startup")
    p_mcs.add_argument("--with-bot", action="store_true", help="Also spawn the optional Mineflayer RedstoneAgent actor next to the pad")
    p_mcs.add_argument("--launch-client", action="store_true", help="Open the installed official Minecraft Launcher once ready")
    p_mcs.add_argument("--mc-port", type=int, default=25565)
    p_mcs.add_argument("--rcon-port", type=int, default=25575)
    p_mcs.add_argument("--rcon-password", default="rsforge_rcon")

    p_show = sub.add_parser("show", help="Render ASCII layers of a template or JSON circuit")
    p_show.add_argument("target", help="Template name or path to circuit .json")

    p_ver = sub.add_parser("verify", help="Formally verify a circuit against a spec expression")
    p_ver.add_argument("target", help="Template name or path to circuit .json")
    p_ver.add_argument("--spec", required=True, help="e.g. 'Y = A ^ B' or 'S = A ^ B; C = A & B'")
    p_ver.add_argument("--sat", action="store_true", help="Also run DPLL SAT symbolic equivalence prover")
    p_ver.add_argument("--hazards", action="store_true", help="Also run transition glitch/hazard analyzer")
    p_ver.add_argument("--tile", nargs=3, type=int, metavar=("DX", "DY", "DZ"), help="Verify tileability with stride")

    p_opt = sub.add_parser("climb", help="Hill-climb / compact / synthesize a circuit under formal proof")
    p_opt.add_argument("target", help="Template name or path to circuit .json")
    p_opt.add_argument("--spec", required=True)
    p_opt.add_argument(
        "--objective",
        default="balanced",
        choices=["balanced", "volume", "latency", "components", "glitch_free", "spawn_proof", "mob_farm"],
    )
    p_opt.add_argument("--strategy", default="hybrid", choices=["hybrid", "hill_climb", "anneal"])
    p_opt.add_argument("--steps", type=int, default=1200)
    p_opt.add_argument("--restarts", type=int, default=2)
    p_opt.add_argument("--seed", type=int, default=42)
    p_opt.add_argument("--out-json", help="Write optimized circuit JSON")
    p_opt.add_argument("--out-litematic", help="Write Litematica .litematic")
    p_opt.add_argument("--out-schem", help="Write WorldEdit/Litematica .schem")
    p_opt.add_argument("--out-mcfunction", help="Write Minecraft .mcfunction")
    p_opt.add_argument("--out-html", help="Write interactive HTML viewer")

    p_wl = sub.add_parser(
        "world-logic",
        help="Run Mojang-exact light BFS, mob spawning (creeper/spider/hostile), heightmap LC rates, crops, fluids & copper oxidation analysis",
    )
    p_wl.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_wl.add_argument("--version", default=None, help="Minecraft version rules (e.g. java_1_16, java_1_21_4, java_26_1)")
    p_wl.add_argument("--time", dest="time_of_day", type=int, default=None, help="Time of day 0..24000 (6000=noon, 18000=midnight)")
    p_wl.add_argument("--weather", default=None, choices=["clear", "rain", "thunder"])
    p_wl.add_argument("--dimension", default=None, choices=["overworld", "nether", "end"])
    p_wl.add_argument("--slime-chunk", action="store_true", help="Enable Slime Chunk spawning at y < 40")
    p_wl.add_argument("--nether-fortress", action="store_true", help="Enable Nether Fortress Blaze & Wither Skeleton spawning")
    p_wl.add_argument("--player-pos", nargs=3, type=float, metavar=("X", "Y", "Z"), help="Player position for 24/32/128-block spawning sphere")
    p_wl.add_argument("--json", dest="as_json", action="store_true", help="Print full structured JSON report")

    p_sp = sub.add_parser(
        "spawn-proof",
        help="Hill-climb minimum-cost spawn-proofing (or mob/creeper farm efficiency) on any build",
    )
    p_sp.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_sp.add_argument("--objective", default="spawn_proof", choices=["spawn_proof", "mob_farm"])
    p_sp.add_argument("--version", default=None, help="Minecraft version rules (default build version)")
    p_sp.add_argument("--time", dest="time_of_day", type=int, default=None, help="Time of day 0..24000 (e.g. 18000 for night)")
    p_sp.add_argument("--weather", default=None, choices=["clear", "rain", "thunder"])
    p_sp.add_argument("--dimension", default=None, choices=["overworld", "nether", "end"])
    p_sp.add_argument("--steps", type=int, default=200)
    p_sp.add_argument("--seed", type=int, default=42)
    p_sp.add_argument("--out-json", help="Write optimized circuit JSON")
    p_sp.add_argument("--out-litematic", help="Write Litematica .litematic")
    p_sp.add_argument("--out-schem", help="Write Sponge Schematic .schem")
    p_sp.add_argument("--out-mcfunction", help="Write Minecraft .mcfunction")
    p_sp.add_argument("--json", dest="as_json", action="store_true", help="Print full JSON optimization report")

    p_studio = sub.add_parser("studio", help="Launch RSEngineMC 3D Browser Studio (WASM + Time-Travel + JIT + Video Editor + Headed MC Bridge)")
    p_studio.add_argument("--host", default="127.0.0.1")
    p_studio.add_argument("--port", type=int, default=8765)
    p_studio.add_argument("--no-browser", action="store_true", help="Do not auto-open browser tab")

    p_jit = sub.add_parser("jit-bench", help="Compile static redstone circuit to flat signal-graph JIT & benchmark TPS speedup")
    p_jit.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_jit.add_argument("--ticks", type=int, default=100000)

    p_dec = sub.add_parser("decompile", help="Convert any Minecraft build or redstone circuit into human-readable code")
    p_dec.add_argument("target", help="Template name or path to .litematic/.schem/.nbt/.json")
    p_dec.add_argument("--lang", default="pseudocode", choices=["pseudocode", "python", "javascript", "verilog", "dsl", "json"])
    p_dec.add_argument("--version", default=None, help="Minecraft version rules (default java_1_21)")
    p_dec.add_argument("--out", help="Optional output file path")

    p_mcp = sub.add_parser("mcp", help="Run Model Context Protocol (MCP) server for AI agents (Code Mode or Full Legacy, stdio or HTTP)")
    p_mcp.add_argument("--mode", default="code", choices=["code", "full"], help="MCP tool surface mode (default: code)")
    p_mcp.add_argument("--http", default=None, metavar="HOST:PORT", help="Optional loopback HTTP MCP endpoint (e.g. 127.0.0.1:4312)")

    args = parser.parse_args()

    if args.cmd == "mcp":
        mcp_main(mode=args.mode, http=args.http)
        return

    if args.cmd == "studio":
        from rsforge.studio_server import serve_studio
        serve_studio(ROOT / "studio", host=args.host, port=args.port, open_browser=not args.no_browser)
        return

    with RedstoneEngine() as eng:
        def load_target(t: str):
            p = Path(t)
            if p.exists() and p.is_file():
                return load_any_schematic(p)
            return eng.get_template(t)

        if args.cmd == "templates":
            for item in eng.list_templates():
                print(f"{item['name']:<24} - {item['description']}")
        elif args.cmd == "versions":
            for v in eng.list_versions():
                print(
                    f"{v['version']:<16} QC={str(v['quasi_connectivity']):<5} "
                    f"Spit={str(v['sticky_piston_spit']):<5} "
                    f"MoveTE={str(v['movable_tile_entities']):<5} "
                    f"Bulb={str(v['has_copper_bulb']):<5} "
                    f"HostileLight<={v.get('hostile_spawn_block_light_limit', 0)} "
                    f"PearlChunk={str(v.get('ender_pearl_loads_chunks', False)):<5} "
                    f"Shelf={str(v.get('has_shelf_and_copper_golem', False)):<5}"
                )
        elif args.cmd == "cross-verify":
            c = load_target(args.target)
            cv = eng.verify_cross_version(c, spec=args.spec)
            for e in cv["entries"]:
                print(f"{e['version']:<16} [{'PASS' if e['verified'] else 'FAIL'}] {e['reason']}")
        elif args.cmd == "cannon":
            c = load_target(args.target)
            res = eng.optimize_tnt_cannon(c, target=tuple(args.aim), steps=args.steps)
            ip = res["best_impact_pos"]
            print(
                f"Target={tuple(args.aim)} | Impact=({ip[0]:.2f}, {ip[1]:.2f}, {ip[2]:.2f}) | "
                f"Dist: {res['initial_dist']:.2f} -> {res['best_dist']:.2f} | Self-damage={res['self_damage']}"
            )
        elif args.cmd == "mujoco-export":
            from rsforge.mujoco_bridge import export_mujoco_mjcf, render_mjcf_png
            c = load_target(args.target)
            xml = export_mujoco_mjcf(c)
            Path(args.out_xml).write_text(xml, encoding="utf-8")
            print(f"Exported MuJoCo MJCF XML -> {args.out_xml}")
            if args.out_png:
                render_mjcf_png(xml, camera="iso", out_path=args.out_png)
                print(f"Rendered MuJoCo 3D OpenGL PNG -> {args.out_png}")
        elif args.cmd == "mc-verify":
            import time as _time
            from rsforge.mc_server import (
                MinecraftServer,
                MineflayerBot,
                RconClient,
                configure_headed_studio,
                differential_verify_truth_table,
                prep_lab_pad,
                start_window_recording,
                stop_window_recording,
                wait_for_headed_client,
            )
            c = load_target(args.target)
            srv = None
            rcon = None
            bot = None
            rec_proc = None
            try:
                if args.connect_only:
                    rcon = RconClient(args.host, args.rcon_port, args.rcon_password).connect()
                    configure_headed_studio(rcon)
                else:
                    srv = MinecraftServer(mc_port=args.mc_port, rcon_port=args.rcon_port, rcon_password=args.rcon_password)
                    rcon = srv.start()
                if args.with_bot:
                    bot = MineflayerBot(args.host, args.mc_port, username="RedstoneAgent")
                    bot.start_and_connect()
                    rcon.command("gamemode creative RedstoneAgent")
                    rcon.command("tp RedstoneAgent 0 -58 -3")
                    _time.sleep(0.4)
                headed_player = wait_for_headed_client(
                    rcon,
                    player=args.player,
                    timeout_s=args.wait_timeout,
                    mc_host=args.host,
                    mc_port=args.mc_port,
                    launch_client=args.launch_client,
                )
                prep_lab_pad(rcon, (0, -59, 0))
                if args.record:
                    rec_proc = start_window_recording(args.record, window_title=args.window_title)
                    _time.sleep(0.5)
                rep = differential_verify_truth_table(
                    eng,
                    rcon,
                    bot,
                    c,
                    spec=args.spec,
                    settle_ticks=args.settle,
                    headed_player=headed_player,
                    dwell_s=args.dwell,
                )
                print(json.dumps(rep, indent=2))
            finally:
                stop_window_recording(rec_proc)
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
        elif args.cmd == "mc-server":
            import time as _time
            from rsforge.mc_server import (
                MinecraftServer,
                MineflayerBot,
                deploy_circuit,
                launch_minecraft_launcher,
                local_connect_addresses,
            )
            srv = MinecraftServer(mc_port=args.mc_port, rcon_port=args.rcon_port, rcon_password=args.rcon_password)
            rcon = None
            bot = None
            try:
                print(f"Starting Minecraft Java 1.21.4 Verification Lab Server on port {args.mc_port} (RCON :{args.rcon_port})...")
                rcon = srv.start()
                if args.deploy:
                    c = load_target(args.deploy)
                    off = deploy_circuit(rcon, c, origin=(0, -59, 0))
                    print(f"Deployed '{c.get('name', args.deploy)}' at origin=(0, -59, 0), offset={off}")
                if args.with_bot:
                    bot = MineflayerBot("127.0.0.1", args.mc_port, username="RedstoneAgent")
                    info = bot.start_and_connect()
                    rcon.command("gamemode creative RedstoneAgent")
                    rcon.command("tp RedstoneAgent 0 -58 -3")
                    print(f"Mineflayer actor joined: {info}")
                if args.launch_client:
                    launched = launch_minecraft_launcher()
                    if launched:
                        print(f"Opened Minecraft Launcher: {launched}")
                addrs = " or ".join(local_connect_addresses(args.mc_port))
                print(f"Server READY! Join {addrs} in your headed Minecraft Java 1.21.4 client (Multiplayer -> Direct Connection), or Ctrl+C to stop.")
                while True:
                    _time.sleep(1.0)
            except KeyboardInterrupt:
                print("\nStopping Minecraft verification server cleanly...")
            finally:
                if bot is not None:
                    bot.close()
                if rcon is not None:
                    rcon.close()
                srv.stop()
        elif args.cmd == "show":
            c = load_target(args.target)
            print(eng.render_ascii(c)["ascii"])
        elif args.cmd == "verify":
            c = load_target(args.target)
            tt = eng.verify_truth_table(c, spec=args.spec)
            print(json.dumps(tt, indent=2))
            if args.sat:
                print("\n--- Symbolic SAT Proof ---")
                print(json.dumps(eng.verify_symbolic_sat(c, spec=args.spec), indent=2))
            if args.hazards:
                print("\n--- Hazard / Glitch Analysis ---")
                print(json.dumps(eng.verify_hazards(c), indent=2))
            if args.tile:
                print("\n--- Tileability Proof ---")
                print(json.dumps(eng.verify_tileable(c, stride=tuple(args.tile)), indent=2))
        elif args.cmd == "climb":
            c = load_target(args.target)
            res = eng.hill_climb(
                c,
                spec=args.spec,
                objective=args.objective,
                strategy=args.strategy,
                steps=args.steps,
                restarts=args.restarts,
                seed=args.seed,
            )
            best = res["best_circuit"]
            im, bm = res["initial_metrics"], res["best_metrics"]
            print(f"Verified: {bm['verified']} | Evals: {res['evaluations']} in {res['elapsed_ms']:.1f} ms")
            print(f"Volume: {im['volume']} -> {bm['volume']} | Latency: {im['worst_latency_gt']} -> {bm['worst_latency_gt']} GT | Blocks: {im['block_count']} -> {bm['block_count']}")
            print(eng.render_ascii(best)["ascii"])
            if args.out_json:
                Path(args.out_json).write_text(json.dumps(best, indent=2), encoding="utf-8")
            if args.out_litematic:
                export_litematic(best, args.out_litematic)
            if args.out_schem:
                export_sponge_schem(best, args.out_schem)
            if args.out_mcfunction:
                Path(args.out_mcfunction).write_text(export_mcfunction(best), encoding="utf-8")
            if args.out_html:
                sim = eng.simulate(best, ticks=12, record_frames=True)
                Path(args.out_html).write_text(
                    render_html_viewer(best, frames=sim["frames"], optimization=res),
                    encoding="utf-8",
                )
        elif args.cmd == "world-logic":
            c = load_target(args.target)
            env = None
            if any(
                x is not None and x is not False
                for x in (
                    args.time_of_day,
                    args.weather,
                    args.dimension,
                    args.slime_chunk,
                    args.nether_fortress,
                    args.player_pos,
                )
            ):
                env = dict(c.get("environment") or {})
                if args.time_of_day is not None:
                    env["time_of_day"] = int(args.time_of_day) % 24000
                if args.weather is not None:
                    env["weather"] = args.weather
                if args.dimension is not None:
                    env["dimension"] = args.dimension
                if args.slime_chunk:
                    env["slime_chunk"] = True
                if args.nether_fortress:
                    env["nether_fortress"] = True
                if args.player_pos is not None:
                    env["player_pos"] = list(args.player_pos)
            rep = eng.analyze_world_logic(c, version=args.version, environment=env)
            if args.as_json:
                print(json.dumps(rep, indent=2))
            else:
                e = rep["env"]
                print(
                    f"World-Logic Report [{c.get('name', args.target)}] | version={rep['version']} "
                    f"dim={e['dimension']} time={e['time_of_day']} weather={e['weather']} "
                    f"hostile_light<={rep['hostile_max_block_light']}"
                )
                print(
                    f"  Spawn cells: total={rep['total_spawnable_cells']} | "
                    f"interior={rep['interior_spawn_cells']} | leaks={rep['leak_spawn_cells']} | "
                    f"creeper_only={rep['creeper_only_cells']} | spider_allowed={rep['spider_allowed_cells']}"
                )
                print(
                    f"  Rates: est={rep['estimated_spawns_per_hour']:.1f}/hr | "
                    f"interior={rep['interior_spawns_per_hour']:.1f}/hr | "
                    f"creeper={rep['creeper_spawns_per_hour']:.1f}/hr | "
                    f"avg_LC_span={rep['avg_heightmap_span']:.2f}"
                )
                print(
                    f"  World checks: daylight_detectors={len(rep['daylight_detectors'])} | "
                    f"crops={len(rep['crops'])} | plants={len(rep['plants'])} | "
                    f"fluid_gens={len(rep['fluid_generators'])} | ice_melt_risks={len(rep['ice_melt_risks'])} | "
                    f"copper_blocks={len(rep['copper_oxidation'])}"
                )
                for w in rep.get("warnings", []):
                    print(f"  WARN: {w}")
        elif args.cmd == "spawn-proof":
            c = load_target(args.target)
            env = None
            if any(x is not None for x in (args.time_of_day, args.weather, args.dimension)):
                env = dict(c.get("environment") or {})
                if args.time_of_day is not None:
                    env["time_of_day"] = int(args.time_of_day) % 24000
                if args.weather is not None:
                    env["weather"] = args.weather
                if args.dimension is not None:
                    env["dimension"] = args.dimension
            res = eng.optimize_world_logic(
                c,
                version=args.version,
                environment=env,
                objective=args.objective,
                steps=args.steps,
                seed=args.seed,
            )
            best = res["best_circuit"]
            if args.as_json:
                print(json.dumps({k: v for k, v in res.items() if k != "best_circuit"}, indent=2))
            else:
                isp, bsp = res["initial_spawn_proof"], res["best_spawn_proof"]
                imf, bmf = res["initial_mob_farm"], res["best_mob_farm"]
                print(
                    f"World-Logic Optimize [{res['objective']}] | evals={res['evaluations']} | "
                    f"blocks_changed={res['blocks_changed']}"
                )
                print(
                    f"  Spawn-Proof: dark_cells {isp['spawnable_dark_cells']} -> {bsp['spawnable_dark_cells']} | "
                    f"is_spawn_proof={bsp['is_spawn_proof']} | proof_blocks={bsp['proof_blocks_used']}"
                )
                print(
                    f"  Mob Farm: interior={imf['interior_spawn_cells']}->{bmf['interior_spawn_cells']} | "
                    f"creeper_only={imf['creeper_only_cells']}->{bmf['creeper_only_cells']} | "
                    f"leaks={imf['exterior_leak_cells']}->{bmf['exterior_leak_cells']} | "
                    f"spawns/hr={imf['estimated_spawns_per_hour']:.1f}->{bmf['estimated_spawns_per_hour']:.1f}"
                )
            if args.out_json:
                Path(args.out_json).write_text(json.dumps(best, indent=2), encoding="utf-8")
            if args.out_litematic:
                export_litematic(best, args.out_litematic)
            if args.out_schem:
                export_sponge_schem(best, args.out_schem)
            if args.out_mcfunction:
                Path(args.out_mcfunction).write_text(export_mcfunction(best), encoding="utf-8")
        elif args.cmd == "jit-bench":
            c = load_target(args.target)
            rep = eng.jit_benchmark(c, ticks=args.ticks)
            print(json.dumps(rep, indent=2))
        elif args.cmd == "decompile":
            c = load_target(args.target)
            rep = eng.decompile_circuit(c, version=args.version)
            text = json.dumps(rep, indent=2) if args.lang == "json" else rep["code"][args.lang]
            if args.out:
                Path(args.out).write_text(text, encoding="utf-8")
                print(f"Wrote {args.lang} ({len(text)} chars) to {args.out}")
            else:
                print(text)


if __name__ == "__main__":
    main()
