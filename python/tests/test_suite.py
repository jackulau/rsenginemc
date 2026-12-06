"""Comprehensive end-to-end tests for RedstoneForge Python SDK, MCP server, exporters & engine."""

from __future__ import annotations
import gzip
import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from rsforge import (
    CircuitBuilder,
    RedstoneEngine,
    export_mcfunction,
    export_sponge_schem,
    render_html_viewer,
)
from rsforge.agent_loop import verify_and_hill_climb
from rsforge.mcp_server import RedstoneMcpServer


class TestRedstoneForge(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.engine = RedstoneEngine().start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.engine.close()

    def test_01_ping_and_templates(self) -> None:
        info = self.engine.ping()
        self.assertEqual(info["engine"], "rsforge")
        templates = self.engine.list_templates()
        self.assertGreaterEqual(len(templates), 18)

    def test_02_dsl_builder_and_formal_sat(self) -> None:
        # Build a custom 2-input NOR gate using fluent Python DSL!
        b = CircuitBuilder("custom_nor")
        b.floor(0, 0, 5, 2)
        b.input_lever("A", 0, 1, 0)
        b.input_lever("B", 0, 1, 2)
        b.wire_line((1, 1, 0), (1, 1, 2))
        b.dust(2, 1, 1)
        b.solid(3, 1, 1)
        b.torch(4, 1, 1, attached="west", lit=True)
        b.output_lamp("Y", 5, 1, 1)
        ckt = b.build()

        drc = self.engine.drc(ckt)
        self.assertTrue(drc["valid"], drc)

        tt = self.engine.verify_truth_table(ckt, spec="Y = !(A | B)")
        self.assertTrue(tt["verified"], tt)

        sat = self.engine.verify_symbolic_sat(ckt, spec="Y = !(A | B)")
        self.assertTrue(sat["verified"], sat)
        self.assertEqual(sat["status"], "proven_equivalent")

        hz = self.engine.verify_hazards(ckt)
        self.assertTrue(hz["glitch_free"], hz)

    def test_03_all_combinational_and_analog_templates(self) -> None:
        cases = [
            ("not_gate", "Y = !A"),
            ("and_gate", "Y = A & B"),
            ("or_gate", "Y = A | B"),
            ("xor_gate", "Y = A ^ B"),
            ("half_adder", "S = A ^ B; C = A & B"),
            ("target_redirect", "Y = A"),
            ("analog_subtractor", "Y = sub(A, B)"),
            ("analog_compare", "Y = cmp(A, B)"),
        ]
        for tpl, spec in cases:
            c = self.engine.get_template(tpl)
            tt = self.engine.verify_truth_table(c, spec=spec)
            self.assertTrue(tt["verified"], f"{tpl} failed: {tt}")

    def test_04_sequential_fsm_copper_bulb_and_sticky_piston_spit(self) -> None:
        # Copper Bulb 1.21 T-Flip-Flop
        bulb = self.engine.get_template("copper_bulb_tff")
        rep = self.engine.verify_fsm(
            bulb,
            {
                "initial_state": "OFF",
                "initial_inputs": {"T": 0},
                "initial_expected_outputs": {"Q": 0},
                "settle_ticks": 16,
                "transitions": [
                    {
                        "from": "OFF",
                        "to": "ON",
                        "event": "toggle",
                        "action": {"type": "pulse", "port": "T", "duration_gt": 4},
                        "expected": {"Q": 1},
                    },
                    {
                        "from": "ON",
                        "to": "OFF",
                        "event": "toggle",
                        "action": {"type": "pulse", "port": "T", "duration_gt": 4},
                        "expected": {"Q": 0},
                    },
                ],
            },
        )
        self.assertTrue(rep["verified"], rep)

        # Sticky Piston 1-RT (2-GT) Block-Spitting T-Flip-Flop
        spit = self.engine.get_template("sticky_piston_tff")
        rep2 = self.engine.verify_fsm(
            spit,
            {
                "initial_state": "OFF",
                "initial_inputs": {"PULSE": 0},
                "initial_expected_outputs": {"Q": 0},
                "settle_ticks": 16,
                "transitions": [
                    {
                        "from": "OFF",
                        "to": "ON",
                        "event": "spit_2gt",
                        "action": {"type": "pulse", "port": "PULSE", "duration_gt": 2},
                        "expected": {"Q": 1},
                    },
                    {
                        "from": "ON",
                        "to": "OFF",
                        "event": "pull_2gt",
                        "action": {"type": "pulse", "port": "PULSE", "duration_gt": 2},
                        "expected": {"Q": 0},
                    },
                ],
            },
        )
        self.assertTrue(rep2["verified"], rep2)

    def test_05_temporal_clocks_and_tileability(self) -> None:
        obs = self.engine.get_template("observer_clock")
        trep = self.engine.verify_temporal(
            obs,
            schedule=[],
            total_ticks=40,
            properties=[
                {"type": "no_burnout", "name": "safe"},
                {
                    "type": "clock_period",
                    "name": "period_4gt",
                    "port": "CLK",
                    "min_period_gt": 4,
                    "max_period_gt": 4,
                    "min_cycles": 5,
                },
            ],
        )
        self.assertTrue(trep["verified"], trep)

        t_good = self.engine.get_template("tileable_1wide_not")
        self.assertTrue(self.engine.verify_tileable(t_good, stride=(0, 0, 1))["tileable"])
        t_bad = self.engine.get_template("nontileable_dust_not")
        tr_bad = self.engine.verify_tileable(t_bad, stride=(0, 0, 1))
        self.assertFalse(tr_bad["tileable"])
        self.assertTrue(tr_bad["crosstalk_detected"])

    def test_06_agent_hill_climb_compaction_and_synthesis(self) -> None:
        bulky = self.engine.get_template("xor_bulky")
        res = verify_and_hill_climb(
            self.engine,
            bulky,
            spec="Y = A ^ B",
            objective="balanced",
            steps=400,
            restarts=1,
            seed=42,
        )
        self.assertTrue(res.verified, res.diagnostics)
        self.assertTrue(res.symbolic_sat["verified"])
        self.assertLess(
            res.optimization["best_metrics"]["volume"],
            res.optimization["initial_metrics"]["volume"],
        )
        self.assertLess(
            res.optimization["best_metrics"]["worst_latency_gt"],
            res.optimization["initial_metrics"]["worst_latency_gt"],
        )

    def test_07_exporters_and_html_visualizer(self) -> None:
        xor = self.engine.get_template("xor_gate")
        mcf = export_mcfunction(xor)
        self.assertIn("minecraft:comparator[facing=west,mode=subtract", mcf)
        self.assertIn("minecraft:redstone_wall_torch[facing=east", mcf)
        self.assertIn("minecraft:redstone_lamp", mcf)

        with tempfile.TemporaryDirectory() as td:
            sp = export_sponge_schem(xor, Path(td) / "xor.schem")
            raw = gzip.decompress(sp.read_bytes())
            self.assertIn(b"Schematic", raw)
            self.assertIn(b"Palette", raw)
            self.assertIn(b"BlockData", raw)
            self.assertIn(b"minecraft:comparator", raw)

            sim = self.engine.simulate(xor, ticks=10, inputs={"A": 1, "B": 0}, record_frames=True)
            html = render_html_viewer(xor, frames=sim["frames"])
            self.assertIn("<canvas id=\"iso-canvas\"", html)
            self.assertIn("xor_gate", html)

    def test_08_mcp_server_jsonrpc(self) -> None:
        srv = RedstoneMcpServer()
        try:
            init = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
            self.assertEqual(init["result"]["serverInfo"]["name"], "redstoneforge")

            tools = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
            names = [t["name"] for t in tools["result"]["tools"]]
            self.assertIn("rs_hill_climb", names)
            self.assertIn("rs_verify_tileable", names)

            load = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "tools/call",
                    "params": {"name": "rs_load_template", "arguments": {"template": "half_adder", "circuit_id": "ha"}},
                }
            )
            self.assertFalse(load["result"]["isError"])

            ver = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "tools/call",
                    "params": {
                        "name": "rs_verify_truth_table",
                        "arguments": {"circuit_id": "ha", "spec": "S = A ^ B; C = A & B"},
                    },
                }
            )
            payload = json.loads(ver["result"]["content"][0]["text"])
            self.assertTrue(payload["verified"])
        finally:
            srv.engine.close()

    def test_09_cross_version_java_bedrock_and_history(self) -> None:
        versions = self.engine.list_versions()
        self.assertEqual(len(versions), 8)

        # NOT gate verified across ALL 8 Minecraft versions (Beta 1.7.3 -> Java 1.21 Exp + Bedrock 1.21)!
        not_g = self.engine.get_template("not_gate")
        cv = self.engine.verify_cross_version(not_g, spec="Y = !A")
        self.assertTrue(cv["all_verified"], cv)

        # XOR gate fails Beta 1.7.3 (no comparators!) but passes Java 1.5..1.21 & Bedrock 1.21!
        xor_g = self.engine.get_template("xor_gate")
        cv_xor = self.engine.verify_cross_version(xor_g, spec="Y = A ^ B")
        by_ver = {e["version"]: e for e in cv_xor["entries"]}
        self.assertFalse(by_ver["java_beta_1_7"]["verified"])
        self.assertTrue(by_ver["java_1_8"]["verified"])
        self.assertTrue(by_ver["java_1_21"]["verified"])
        self.assertTrue(by_ver["bedrock_1_21"]["verified"])

        # Bedrock determinism race check
        det = self.engine.verify_bedrock_determinism(xor_g, spec="Y = A ^ B", trials=8)
        self.assertTrue(det["deterministic"], det)

        # Bedrock CAN move Chests; Java CANNOT!
        chest = self.engine.get_template("bedrock_movable_chest")
        be = self.engine.simulate(chest, ticks=12, inputs={"PUSH": 1}, version="bedrock_1_21")
        je = self.engine.simulate(chest, ticks=12, inputs={"PUSH": 1}, version="java_1_21")
        self.assertEqual(be["outputs"]["CHEST_MOVED"], 1)
        self.assertEqual(je["outputs"]["CHEST_MOVED"], 0)

    def test_10_real_blocks_physics_sculk_and_tnt_cannon(self) -> None:
        # Real Minecraft blocks in DSL & export
        b = CircuitBuilder("real_blocks_test")
        b.block(0, 0, 0, "bedrock")
        b.block(1, 0, 0, "cobblestone")
        b.blue_ice(2, 0, 0)
        b.wool(3, 0, 0, "red")
        b.sand(1, 1, 0)
        b.tnt(2, 1, 0)
        mcf = export_mcfunction(b.build())
        self.assertIn("minecraft:bedrock", mcf)
        self.assertIn("minecraft:blue_ice", mcf)
        self.assertIn("minecraft:red_wool", mcf)
        self.assertIn("minecraft:sand", mcf)
        self.assertIn("minecraft:tnt", mcf)

        # Cobblestone generator physics
        cob = self.engine.get_template("cobble_generator")
        crep = self.engine.verify_physics(
            cob,
            assertions=[{"type": "block_kind_at", "name": "cobble", "tick": 3, "pos": [2, 1, 1], "expected_kind": "cobblestone"}],
            total_ticks=6,
        )
        self.assertTrue(crep["verified"], crep)

        # Sand gravity door through JSON round-trip (also guards 'stone' != 'stone_pressure_plate')
        sand = self.engine.get_template("sand_gravity_door")
        sand_rep = self.engine.verify_physics(
            sand,
            schedule=[{"tick": 1, "port": "HOLD", "value": 0}],
            total_ticks=30,
            assertions=[{"type": "block_kind_at", "name": "sand_landed", "tick": 25, "pos": [3, 1, 0], "expected_kind": "sand"}],
        )
        self.assertTrue(sand_rep["verified"], sand_rep)

        # Wireless Calibrated Sculk Sensor + Wool occlusion!
        sculk = self.engine.get_template("wireless_sculk_bridge")
        s_ok = self.engine.verify_physics(
            sculk,
            schedule=[{"tick": 2, "port": "TRIGGER", "value": 1}],
            total_ticks=20,
            assertions=[{"type": "output_reaches", "name": "rx", "port": "RX", "min_value": 1, "within_gt": 12}],
        )
        self.assertTrue(s_ok["verified"], s_ok)

        # TNT Cannon Physics Hill-Climbing!
        cannon = self.engine.get_template("tnt_cannon")
        opt = self.engine.optimize_tnt_cannon(cannon, target=(24.0, 2.0, 1.5), steps=25)
        self.assertEqual(opt["self_damage"], 0)
        self.assertGreater(opt["best_impact_pos"][0], 10.0)

    def test_11_mujoco_mjcf_compiler_and_coupled_redstone_brain(self) -> None:
        import mujoco
        from rsforge.mujoco_bridge import (
            build_redstone_cartpole_brain,
            export_mujoco_mjcf,
            run_redstone_mujoco_cartpole,
        )

        # 1. Export Minecraft XOR & piston contraption to MuJoCo MJCF and step physics!
        for tpl in ("xor_gate", "sand_gravity_door"):
            c = self.engine.get_template(tpl)
            xml = export_mujoco_mjcf(c)
            model = mujoco.MjModel.from_xml_string(xml)
            data = mujoco.MjData(model)
            for _ in range(10):
                mujoco.mj_step(model, data)

        # 2. Verify coupled closed-loop Minecraft Redstone Brain balances MuJoCo CartPole!
        brain = build_redstone_cartpole_brain(stages=1, deadzone=0)
        self.assertTrue(self.engine.drc(brain)["valid"])
        res = run_redstone_mujoco_cartpole(
            self.engine,
            brain,
            kp=42.0,
            kd=18.0,
            motor_gain=26.0,
            duration_s=3.0,
            init_theta=0.14,
            shove_tick=25,
            shove_vel=0.35,
        )
        self.assertTrue(res["verified"], res)

    def test_12_headed_minecraft_verification_enforced(self) -> None:
        from rsforge import (
            HeadedVerificationRequiredError,
            MinecraftServer,
            assert_headed_client_online,
            differential_verify_pulse_tff,
            differential_verify_truth_table,
            list_online_players,
            wait_for_headed_client,
        )

        class _FakeRcon:
            def __init__(self, list_response: str) -> None:
                self.list_response = list_response

            def command(self, cmd: str) -> str:
                if cmd == "list":
                    return self.list_response
                return ""

        # Ensure bot names are excluded and real headed players are detected across Java formats
        rcon_with_player = _FakeRcon("There are 2 of a max of 8 players online: GodBurger, RedstoneAgent")
        self.assertEqual(list_online_players(rcon_with_player), ["GodBurger"])
        self.assertEqual(assert_headed_client_online(rcon_with_player, "godburger"), "GodBurger")

        rcon_bot_only = _FakeRcon("There are 1 of a max of 8 players online: RedstoneAgent")
        self.assertEqual(list_online_players(rcon_bot_only), [])

        # Headless verification MUST be rejected with HeadedVerificationRequiredError
        not_g = self.engine.get_template("not_gate")
        with self.assertRaises(HeadedVerificationRequiredError):
            differential_verify_truth_table(self.engine, rcon_bot_only, None, not_g, spec="Y = !A")
        with self.assertRaises(HeadedVerificationRequiredError):
            differential_verify_truth_table(
                self.engine, rcon_bot_only, None, not_g, spec="Y = !A", headed_player="RedstoneAgent"
            )
        with self.assertRaises(HeadedVerificationRequiredError):
            differential_verify_pulse_tff(
                self.engine, rcon_bot_only, None, not_g, pulse_port="A", pulse_gt=2, headed_player="GodBurger"
            )
        with self.assertRaises(HeadedVerificationRequiredError):
            wait_for_headed_client(rcon_bot_only, timeout_s=0.0)

        # Ensure MinecraftServer class exists and MCP schema exposes headed parameters
        self.assertTrue(callable(MinecraftServer))
        srv = RedstoneMcpServer()
        try:
            tools = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 99, "method": "tools/list", "params": {}})
            mc_tool = next(t for t in tools["result"]["tools"] if t["name"] == "rs_mc_verify_ground_truth")
            self.assertIn("headed", mc_tool["description"].lower())
            self.assertNotIn("headless", mc_tool["description"].lower())
            self.assertIn("player", mc_tool["inputSchema"]["properties"])
        finally:
            srv.engine.close()


if __name__ == "__main__":
    unittest.main(verbosity=2)
