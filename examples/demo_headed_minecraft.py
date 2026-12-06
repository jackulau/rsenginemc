"""Headed Minecraft Java 1.21.4 Differential Verification Showcase.

Boots a local Mojang `server-1.21.4.jar` (or connects to an existing one with `--connect-only`),
waits for a REAL headed Minecraft Java 1.21.4 client player to join, positions their Spectator
camera with live `/title` + `/actionbar` telemetry, and verifies 12 redstone circuits LIVE in
front of the actual Minecraft window (combinational gates, 0..15 analog lecterns, Slime/Honey
pistons, Rust hill-climbed XOR compaction, 1.21 Copper Bulb TFF, and 2-GT Sticky Piston spit).
"""

from __future__ import annotations
import argparse
import json
import sys
import time
from pathlib import Path
from typing import Any, Dict, List, Optional

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "python"))

from rsforge import (
    MinecraftServer,
    MineflayerBot,
    RconClient,
    RedstoneEngine,
    configure_headed_studio,
    differential_verify_pulse_tff,
    differential_verify_truth_table,
    prep_lab_pad,
    show_actionbar,
    show_title,
    start_window_recording,
    stop_window_recording,
    wait_for_headed_client,
)


def main() -> None:
    ap = argparse.ArgumentParser(description="Headed Minecraft Java 1.21.4 differential verification showcase")
    ap.add_argument("--player", help="Headed Minecraft player username (auto-detects first real player if omitted)")
    ap.add_argument("--host", default="127.0.0.1", help="Minecraft server host")
    ap.add_argument("--mc-port", type=int, default=25565)
    ap.add_argument("--rcon-port", type=int, default=25575)
    ap.add_argument("--rcon-password", default="rsforge_rcon")
    ap.add_argument("--connect-only", action="store_true", help="Attach to an already running server instead of booting one")
    ap.add_argument("--with-bot", action="store_true", help="Also spawn optional Mineflayer RedstoneAgent actor")
    ap.add_argument("--launch-client", action="store_true", help="Open installed official Minecraft Launcher")
    ap.add_argument("--wait-timeout", type=float, default=180.0, help="Seconds to wait for headed Minecraft client")
    ap.add_argument("--dwell", type=float, default=0.55, help="Visual dwell seconds per test vector/pulse")
    ap.add_argument("--record", help="Optional MP4 path to record the real headed Minecraft window via ffmpeg")
    ap.add_argument("--window-title", default="Minecraft 1.21.4", help="Window title for --record")
    args = ap.parse_args()

    srv: Optional[MinecraftServer] = None
    rcon: Optional[RconClient] = None
    bot: Optional[MineflayerBot] = None
    rec_proc = None
    results: List[Dict[str, Any]] = []

    try:
        if args.connect_only:
            rcon = RconClient(args.host, args.rcon_port, args.rcon_password).connect()
            configure_headed_studio(rcon)
        else:
            srv = MinecraftServer(
                mc_version="1.21.4",
                mc_port=args.mc_port,
                rcon_port=args.rcon_port,
                rcon_password=args.rcon_password,
            )
            rcon = srv.start(timeout=120.0)

        if args.with_bot:
            bot = MineflayerBot(args.host, args.mc_port, username="RedstoneAgent", version="1.21.4")
            bot.start_and_connect()
            rcon.command("gamemode creative RedstoneAgent")
            rcon.command("tp RedstoneAgent 4 -59 -3")
            time.sleep(0.4)

        player = wait_for_headed_client(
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
            time.sleep(0.5)

        print(f"=== HEADED MINECRAFT 1.21.4 VERIFICATION (player={player}) ===")

        with RedstoneEngine() as eng:
            # 1-9: Built-in combinational, analog, and mechanical circuits
            tt_suite = [
                ("not_gate", "Y = !A", 12, None),
                ("and_gate", "Y = A & B", 14, None),
                ("or_gate", "Y = A | B", 12, None),
                ("xor_gate", "Y = A ^ B", 18, None),
                ("half_adder", "S = A ^ B; C = A & B", 20, None),
                ("target_redirect", "Y = A", 14, None),
                ("analog_subtractor", "Y = sub(A, B)", 16, [0, 5, 10, 15]),
                ("analog_compare", "Y = cmp(A, B)", 16, [0, 5, 10, 15]),
                ("slime_honey_pusher", "CARGO = PUSH", 16, None),
            ]
            for tpl, spec, settle, analog_vals in tt_suite:
                c = eng.get_template(tpl)
                prep_lab_pad(rcon, (0, -59, 0))
                rep = differential_verify_truth_table(
                    eng,
                    rcon,
                    bot,
                    c,
                    spec=spec,
                    settle_ticks=settle,
                    analog_values=analog_vals,
                    headed_player=player,
                    dwell_s=args.dwell,
                )
                results.append(rep)
                status = "PASS" if rep["ground_truth_match"] else "FAIL"
                print(f"  [{status}] {tpl:<22} {rep['agreements']}/{rep['vectors_tested']} vectors matched")

            # 10: Rust hill-climbed compact XOR verified live in headed Minecraft
            bulky = eng.get_template("xor_bulky")
            opt = eng.hill_climb(bulky, spec="Y = A ^ B", objective="balanced", steps=500, restarts=1, seed=42)
            opt_xor = opt["best_circuit"]
            opt_xor["name"] = "xor_hill_climbed"
            prep_lab_pad(rcon, (0, -59, 0))
            rep_opt = differential_verify_truth_table(
                eng,
                rcon,
                bot,
                opt_xor,
                spec="Y = A ^ B",
                settle_ticks=18,
                headed_player=player,
                dwell_s=args.dwell,
            )
            results.append(rep_opt)
            status = "PASS" if rep_opt["ground_truth_match"] else "FAIL"
            print(f"  [{status}] {'xor_hill_climbed':<22} {rep_opt['agreements']}/{rep_opt['vectors_tested']} vectors matched")

            # 11-12: Sequential T-Flip-Flops (Copper Bulb + 2-GT Sticky Piston block spitting)
            for tpl, port, pulse_gt in (
                ("copper_bulb_tff", "T", 4),
                ("sticky_piston_tff", "PULSE", 2),
            ):
                c = eng.get_template(tpl)
                prep_lab_pad(rcon, (0, -59, 0))
                rep_tff = differential_verify_pulse_tff(
                    eng,
                    rcon,
                    bot,
                    c,
                    pulse_port=port,
                    pulse_gt=pulse_gt,
                    output_port="Q",
                    headed_player=player,
                    dwell_s=max(0.55, args.dwell),
                )
                results.append(rep_tff)
                status = "PASS" if rep_tff["ground_truth_match"] else "FAIL"
                print(f"  [{status}] {tpl:<22} {rep_tff['agreements']}/{rep_tff['total_checks']} pulse steps matched")

        passed = sum(1 for r in results if r["ground_truth_match"])
        total = len(results)
        show_title(
            rcon,
            player,
            f"HEADED VERIFY: {passed}/{total} PASS",
            "Rust RedstoneForge == Real Minecraft Java 1.21.4",
            "green" if passed == total else "red",
        )
        show_actionbar(
            rcon,
            player,
            f"Finished headed verification for {player}: {passed}/{total} circuits matched 100%!",
            "green" if passed == total else "red",
        )
        if passed == total:
            rcon.command(
                'summon minecraft:firework_rocket 2 -57 0 '
                '{LifeTime:18,FireworksItem:{id:"minecraft:firework_rocket",count:1,'
                'components:{"minecraft:fireworks":{flight_duration:1,explosions:[{shape:"large_ball",colors:[I;3887386,15435844]}]}}}}'
            )
            time.sleep(1.5)

        out_path = ROOT / "outputs" / "headed_minecraft_report.json"
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(
            json.dumps({"verification_mode": "headed", "headed_player": player, "passed": passed, "total": total, "results": results}, indent=2),
            encoding="utf-8",
        )
        print(f"\nReport saved -> {out_path}")
        if passed != total:
            sys.exit(1)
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


if __name__ == "__main__":
    main()
