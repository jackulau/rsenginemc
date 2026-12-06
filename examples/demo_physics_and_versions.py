"""Showcase: All Minecraft Versions (Beta 1.7.3 -> Java 1.21 + Bedrock) + 3D Physics & Real Blocks!"""

from __future__ import annotations
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import CircuitBuilder, RedstoneEngine, export_mcfunction


def main() -> None:
    with RedstoneEngine() as eng:
        print("=" * 74)
        print("RedstoneForge v0.2 — Multi-Version Compatibility & 3D Physics Showcase")
        print("=" * 74)

        # 1. Cross-version Compatibility Matrix across ALL 8 Minecraft editions/eras
        print("\n[1] Cross-Version Compatibility Matrix (Beta 1.7.3 -> Java 1.21 + Bedrock)")
        for tpl, spec in [
            ("not_gate", "Y = !A"),
            ("xor_gate", "Y = A ^ B"),
            ("target_redirect", "Y = A"),
        ]:
            c = eng.get_template(tpl)
            cv = eng.verify_cross_version(c, spec=spec)
            print(f"\n  Circuit: {tpl} ({spec})")
            for e in cv["entries"]:
                status = "PASS" if e["verified"] else "FAIL"
                print(f"    {e['version']:<16} [{status}] {e['reason']}")

        # 2. Universal Cross-Version Hill-Climbing (simultaneously verified on Java 1.21 + Bedrock 1.21!)
        print("\n[2] Universal Java 1.21 + Bedrock 1.21 Cross-Version Hill-Climbing")
        bulky = eng.get_template("xor_bulky")
        uni = eng.hill_climb(
            bulky,
            spec="Y = A ^ B",
            objective="balanced",
            steps=400,
            restarts=1,
            versions=["java_1_8", "java_1_16", "java_1_21", "bedrock_1_21"],
        )
        bm = uni["best_metrics"]
        det = eng.verify_bedrock_determinism(uni["best_circuit"], spec="Y = A ^ B", trials=12)
        print(
            f"  Verified on ALL 4 editions simultaneously: {bm['verified']} | "
            f"Vol={bm['volume']} | Latency={bm['worst_latency_gt']} GT | "
            f"Bedrock race-free ({det['passed_trials']}/{det['total_trials']} random seeds)"
        )

        # 3. Java vs Bedrock Mechanical Divergence Showcase
        print("\n[3] Java vs. Bedrock Mechanical Divergences")
        chest = eng.get_template("bedrock_movable_chest")
        be_c = eng.simulate(chest, ticks=12, inputs={"PUSH": 1}, version="bedrock_1_21")["outputs"]["CHEST_MOVED"]
        je_c = eng.simulate(chest, ticks=12, inputs={"PUSH": 1}, version="java_1_21")["outputs"]["CHEST_MOVED"]
        print(f"  Movable Chest (Tile Entity):   Bedrock={be_c} (MOVED) vs Java={je_c} (IMMOVABLE)")

        glass = eng.get_template("glass_diode_tower")
        be_g = eng.simulate(glass, ticks=4, inputs={"TOP_IN": 1}, version="bedrock_1_21")["outputs"]["BOT_OUT"]
        je_g = eng.simulate(glass, ticks=4, inputs={"TOP_IN": 1}, version="java_1_21")["outputs"]["BOT_OUT"]
        print(f"  Glass Downward Dust Signal:    Bedrock={be_g} (PASSES) vs Java={je_g} (BLOCKED DIODE)")

        # 4. 3D Minecraft Physics & Environmental Redstone
        print("\n[4] 3D Physics: Gravity, Fluids, Sculk + Wool, Minecarts & Blue Ice Highway")
        sand = eng.get_template("sand_gravity_door")
        srep = eng.verify_physics(
            sand,
            schedule=[{"tick": 1, "port": "HOLD", "value": 0}],
            total_ticks=30,
            assertions=[{"type": "block_kind_at", "name": "sand_landed", "tick": 25, "pos": [3, 1, 0], "expected_kind": "sand"}],
        )
        print(f"  Sand Gravity Door (-0.04/GT):  verified={srep['verified']} ({srep['results'][0]['detail']})")

        cob = eng.get_template("cobble_generator")
        crep = eng.verify_physics(
            cob,
            total_ticks=5,
            assertions=[{"type": "block_kind_at", "name": "cobble", "tick": 3, "pos": [2, 1, 1], "expected_kind": "cobblestone"}],
        )
        print(f"  Water + Lava Cobble Gen:       verified={crep['verified']} ({crep['results'][0]['detail']})")

        sculk = eng.get_template("wireless_sculk_bridge")
        s_open = eng.verify_physics(
            sculk,
            schedule=[{"tick": 2, "port": "TRIGGER", "value": 1}],
            total_ticks=20,
            assertions=[{"type": "output_reaches", "name": "rx", "port": "RX", "min_value": 1, "within_gt": 12}],
        )
        sculk_w = CircuitBuilder.from_dict(sculk).wool(4, 1, 0, "white").build()
        s_wool = eng.verify_physics(
            sculk_w,
            schedule=[{"tick": 2, "port": "TRIGGER", "value": 1}],
            total_ticks=20,
            assertions=[{"type": "output_never_exceeds", "name": "blocked", "port": "RX", "max_value": 0}],
        )
        print(f"  Calibrated Sculk Wireless:     open={s_open['verified']} | wool-occluded={s_wool['verified']}")

        cart = eng.get_template("minecart_station")
        mrep = eng.verify_physics(
            cart,
            schedule=[{"tick": 1, "port": "LAUNCH", "value": 1}],
            total_ticks=40,
            assertions=[{"type": "output_reaches", "name": "detected", "port": "DETECTED", "min_value": 1, "within_gt": 35}],
        )
        print(f"  Minecart Powered/Detector:     verified={mrep['verified']} ({mrep['results'][0]['detail']})")

        ice = eng.get_template("blue_ice_item_highway")
        irep = eng.verify_physics(
            ice,
            schedule=[{"tick": 1, "port": "FIRE", "value": 1}],
            total_ticks=80,
            assertions=[{"type": "container_min_items", "name": "caught", "pos": [5, 0, 0], "min_items": 1}],
        )
        print(f"  Blue Ice Water Item Highway:   verified={irep['verified']} ({irep['results'][0]['detail']})")

        # 5. Physics Hill-Climbing on a Real Water-Shielded Obsidian TNT Cannon!
        print("\n[5] Physics Hill-Climbing: Aiming a Water-Shielded Obsidian TNT Cannon")
        cannon = eng.get_template("tnt_cannon")
        target = (24.0, 2.0, 1.5)
        opt = eng.optimize_tnt_cannon(cannon, target=target, steps=40, seed=42)
        ip = opt["best_impact_pos"]
        print(
            f"  Target: {target} | Impact: ({ip[0]:.2f}, {ip[1]:.2f}, {ip[2]:.2f}) | "
            f"Miss Distance: {opt['initial_dist']:.2f} -> {opt['best_dist']:.2f} blocks | "
            f"Cannon Self-Damage: {opt['self_damage']} blocks ({opt['elapsed_ms']:.1f} ms)"
        )


if __name__ == "__main__":
    main()
