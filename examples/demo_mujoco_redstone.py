"""Live MuJoCo 4.1.0 x RedstoneForge Demo:
1. Compiles our verified Minecraft XOR gate into MuJoCo MJCF 3D rigid bodies & renders an OpenGL frame.
2. Runs a true closed-loop co-simulation where an actual Minecraft Java 1.21 Redstone circuit (20 Hz in Rust)
   controls a continuous-physics MuJoCo CartPole robot (500 Hz RK4).
3. Hill-climbs the Redstone brain (Comparator delay stages, deadzone Lecterns, sensor gains) across
   3 adversarial MuJoCo scenarios (left tilt, right tilt, mid-flight shove) until formally verified.
4. Exports the robot-balancing Redstone brain to Minecraft `.schem` & `.mcfunction` AND generates
   an interactive HTML player with real MuJoCo 3D renders!
"""

from __future__ import annotations
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import RedstoneEngine, export_mcfunction, export_sponge_schem
from rsforge.mujoco_bridge import (
    CARTPOLE_MJCF,
    export_mujoco_mjcf,
    hill_climb_redstone_cartpole,
    render_mjcf_png,
    render_mujoco_crossover_html,
)


def main() -> None:
    out_dir = ROOT / "outputs"
    out_dir.mkdir(exist_ok=True)

    with RedstoneEngine() as eng:
        print("=" * 74)
        print("RedstoneForge x MuJoCo 4.1.0 — Coupled Co-Sim, MJCF Export & Hill-Climb")
        print("=" * 74)

        # 1. Compile Minecraft XOR gate -> MuJoCo MJCF XML and render 3D OpenGL image!
        xor = eng.get_template("xor_gate")
        sim_xor = eng.simulate(xor, ticks=10, inputs={"A": 1, "B": 0})
        mjcf_xml = export_mujoco_mjcf(sim_xor["final_circuit"])
        mjcf_path = out_dir / "minecraft_xor_in_mujoco.xml"
        mjcf_path.write_text(mjcf_xml, encoding="utf-8")
        mc_png = render_mjcf_png(
            mjcf_xml,
            width=440,
            height=260,
            camera="iso",
            out_path=out_dir / "mujoco_minecraft_xor.png",
        )
        print(f"[1] Compiled Minecraft XOR -> {mjcf_path.name} & rendered 3D OpenGL PNG ({len(mc_png)} bytes)")

        # Render the MuJoCo CartPole robot in 3D OpenGL!
        cp_png = render_mjcf_png(
            CARTPOLE_MJCF,
            width=440,
            height=260,
            qpos=[0.0, 0.16],
            camera="side",
            out_path=out_dir / "mujoco_cartpole.png",
        )
        print(f"[2] Rendered MuJoCo CartPole robot 3D OpenGL PNG ({len(cp_png)} bytes)")

        # 2. Hill-climb an actual Minecraft Java 1.21 Redstone Brain controlling MuJoCo CartPole!
        print("\n[3] Hill-Climbing Minecraft Redstone Brain on 500 Hz MuJoCo CartPole (3 adversarial tests)...")
        res = hill_climb_redstone_cartpole(eng, steps=55, seed=42)
        ip, bp = res["initial_params"], res["best_params"]
        ir, br = res["initial_runs"], res["best_runs"]
        print(f"    Before: stages={ip['stages']} ({ip['stages']*2} GT lag), deadzone={ip['deadzone']} -> verified={res['initial_verified']}")
        for sname, r in ir.items():
            print(f"      - {sname:<18}: survived {r['survived_s']:.2f}s / 5.00s (max |theta|={r['max_abs_theta']:.3f} rad)")
        print(f"    After:  stages={bp['stages']} ({bp['stages']*2} GT lag), deadzone={bp['deadzone']} -> verified={res['best_verified']} ({res['elapsed_ms']:.0f} ms)")
        for sname, r in br.items():
            print(f"      - {sname:<18}: survived {r['survived_s']:.2f}s / 5.00s (max |theta|={r['max_abs_theta']:.3f} rad)")

        # Export the verified robot-balancing Minecraft Redstone Brain!
        brain = res["best_circuit"]
        drc = eng.drc(brain)
        print(f"\n[4] Exporting Robot-Balancing Redstone Brain (Minecraft DRC valid={drc['valid']}):")
        print(eng.render_ascii(brain)["ascii"])
        export_sponge_schem(brain, out_dir / "cartpole_redstone_brain.schem")
        (out_dir / "cartpole_redstone_brain.mcfunction").write_text(
            export_mcfunction(brain), encoding="utf-8"
        )

        # Render interactive HTML showcase with real MuJoCo OpenGL renders + animated before/after playback!
        html = render_mujoco_crossover_html(res, cp_png, mc_png)
        html_path = out_dir / "mujoco_redstone_demo.html"
        html_path.write_text(html, encoding="utf-8")
        print(f"    Exported: cartpole_redstone_brain.schem, cartpole_redstone_brain.mcfunction, {html_path.name}")


if __name__ == "__main__":
    main()
