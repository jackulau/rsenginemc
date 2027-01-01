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
    export_litematic,
    export_mcfunction,
    export_sponge_schem,
    load_litematic,
    load_schem,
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
        self.assertGreaterEqual(len(templates), 60)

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
        srv = RedstoneMcpServer(mode="full")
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
        self.assertEqual(len(versions), 12)

        # NOT gate with Redstone Lamp fails Beta 1.7.3 (added in Java 1.2.1) & passes Java 1.5..26.1 + Bedrock;
        # replacing the Lamp output with Dust passes ALL 12 versions including Beta 1.7.3!
        not_g = self.engine.get_template("not_gate")
        cv = self.engine.verify_cross_version(not_g, spec="Y = !A")
        by_ver_not = {e["version"]: e for e in cv["entries"]}
        self.assertFalse(by_ver_not["java_beta_1_7"]["verified"], cv)
        self.assertTrue(all(e["verified"] for e in cv["entries"] if e["version"] != "java_beta_1_7"), cv)

        beta_not = json.loads(json.dumps(not_g))
        for blk in beta_not["blocks"]:
            if blk.get("type") == "lamp":
                blk["type"] = "dust"
                blk.pop("lit", None)
                blk["power"] = 0
        cv_beta = self.engine.verify_cross_version(beta_not, spec="Y = !A")
        self.assertTrue(cv_beta["all_verified"], cv_beta)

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
        from rsforge.mujoco_bridge import (
            build_redstone_cartpole_brain,
            export_mujoco_mjcf,
            run_redstone_mujoco_cartpole,
        )

        # Always verify zero-dependency MJCF compilation and CartPole redstone brain DRC
        xmls = {}
        for tpl in ("xor_gate", "sand_gravity_door"):
            xml = export_mujoco_mjcf(self.engine.get_template(tpl))
            self.assertIn("<mujoco", xml)
            xmls[tpl] = xml
        brain = build_redstone_cartpole_brain(stages=1, deadzone=0)
        self.assertTrue(self.engine.drc(brain)["valid"])

        try:
            import mujoco
        except ImportError:
            self.skipTest("optional dependency 'mujoco' is not installed")

        # 1. Step exported Minecraft XOR & piston contraption inside live MuJoCo physics
        for xml in xmls.values():
            model = mujoco.MjModel.from_xml_string(xml)
            data = mujoco.MjData(model)
            for _ in range(10):
                mujoco.mj_step(model, data)

        # 2. Verify coupled closed-loop Minecraft Redstone Brain balances MuJoCo CartPole!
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
        srv = RedstoneMcpServer(mode="full")
        try:
            tools = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 99, "method": "tools/list", "params": {}})
            mc_tool = next(t for t in tools["result"]["tools"] if t["name"] == "rs_mc_verify_ground_truth")
            self.assertIn("headed", mc_tool["description"].lower())
            self.assertNotIn("headless", mc_tool["description"].lower())
            self.assertIn("player", mc_tool["inputSchema"]["properties"])
        finally:
            srv.engine.close()

    def test_13_time_travel_branching_and_causal_backtrace(self) -> None:
        xor = self.engine.get_template("xor_gate")
        opened = self.engine.timeline_open(xor, keyframe_interval=4)
        tid = int(opened["timeline_id"])
        try:
            self.engine.timeline_edit_at(tid, 0, {"type": "set_input", "port": "A", "value": 1})
            st20 = self.engine.timeline_step(tid, 20)
            self.assertEqual(st20["outputs"]["Y"], 1)

            # Scrub back to GT 0 and edit the past -> auto-forks Branch #1
            self.engine.timeline_seek(tid, 0)
            ed = self.engine.timeline_edit_at(tid, 0, {"type": "set_input", "port": "B", "value": 1})
            self.assertEqual(ed["branch_id"], 1)
            st20_b1 = self.engine.timeline_step(tid, 20)
            self.assertEqual(st20_b1["outputs"]["Y"], 0)

            # Switch back to Branch #0 and confirm deterministic replay
            st_b0 = self.engine.timeline_switch_branch(tid, 0, gt=20)
            self.assertEqual(st_b0["outputs"]["Y"], 1)

            # Causal backtrace on output lamp Y
            ypos = tuple(xor["outputs"][0]["pos"])
            trace = self.engine.timeline_causal_trace(tid, pos=ypos, gt=20, window_gt=24)
            self.assertGreater(len(trace["edges"]), 0, trace)
        finally:
            self.engine.timeline_close(tid)

    def test_14_compiled_jit_bit_exact_and_speedup(self) -> None:
        pipe = self.engine.get_template("cpu_pipeline_32")
        rep = self.engine.jit_benchmark(pipe, ticks=50000)
        self.assertTrue(rep["compiled"], rep)
        self.assertTrue(rep["bit_exact"], rep)
        self.assertGreater(rep["speedup_x"], 25.0, rep)
        self.assertGreater(rep["jit_tps"], 500_000.0, rep)

        comp = self.engine.jit_compile(pipe)
        jid = int(comp["jit_id"])
        try:
            st = self.engine.jit_step(jid, ticks=100, inputs={"A": 1, "B": 0})
            self.assertEqual(st["outputs"]["OUT_A"], 1)
            self.assertEqual(st["outputs"]["OUT_B"], 0)
            self.assertEqual(st["outputs"]["OR_OUT"], 1)
        finally:
            self.engine.jit_close(jid)

    def test_15_storage_tech_impulsesv_and_shulker_loader(self) -> None:
        sorter = self.engine.get_template("impulsesv_item_sorter")
        res = self.engine.run_trials(
            sorter,
            trials=[
                {
                    "name": "diamonds_sorted",
                    "total_ticks": 80,
                    "actions": [{"gt": 2, "type": "spawn_item", "pos": [1.5, 4.2, 0.5], "item": "diamond", "count": 4}],
                    "assertions": [
                        {"at_gt": 80, "type": "container_has_item", "pos": [0, 2, 0], "item": "diamond", "min_count": 3},
                        {"at_gt": 80, "type": "container_total", "pos": [1, 3, 0], "min_count": 45, "max_count": 45},
                        {"type": "no_item_loss"},
                    ],
                },
                {
                    "name": "cobble_rejected",
                    "total_ticks": 40,
                    "actions": [{"gt": 2, "type": "spawn_item", "pos": [1.5, 4.2, 0.5], "item": "cobblestone", "count": 5}],
                    "assertions": [{"at_gt": 40, "type": "container_total", "pos": [0, 2, 0], "min_count": 0, "max_count": 0}],
                },
            ],
            max_threads=4,
        )
        self.assertEqual(res["failed"], 0, res)

        loader = self.engine.get_template("shulker_loader_slice")
        lres = self.engine.run_trials(
            loader,
            trials=[
                {
                    "name": "full_shulker_broken_and_caught",
                    "total_ticks": 40,
                    "actions": [{"gt": 2, "type": "insert_item", "pos": [2, 2, 0], "item": "diamond", "count": 1}],
                    "assertions": [
                        {"at_gt": 40, "type": "container_has_item", "pos": [2, 0, 0], "item": "shulker_box", "min_count": 1},
                        {"type": "no_item_loss"},
                    ],
                }
            ],
        )
        self.assertEqual(lres["failed"], 0, lres)

    def test_16_parallel_trials_multi_core(self) -> None:
        xor = self.engine.get_template("xor_gate")
        trials = []
        for rep_i in range(8):
            for a in (0, 1):
                for b in (0, 1):
                    trials.append(
                        {
                            "name": f"r{rep_i}_{a}_{b}",
                            "seed": rep_i,
                            "total_ticks": 24,
                            "actions": [
                                {"gt": 0, "type": "set_input", "port": "A", "value": a},
                                {"gt": 0, "type": "set_input", "port": "B", "value": b},
                            ],
                            "assertions": [
                                {"at_gt": 24, "type": "output_equals", "port": "Y", "expected": a ^ b},
                                {"type": "no_burnout"},
                            ],
                        }
                    )
        rep = self.engine.run_trials(xor, trials=trials, max_threads=8)
        self.assertEqual(rep["total"], 32)
        self.assertEqual(rep["failed"], 0, rep)
        self.assertGreaterEqual(rep["threads_used"], 1)

    def test_16b_exported_dust_has_sides(self) -> None:
        """Dust written without sides arrives as a dot that powers nothing (checked against a real 1.21.4 server)."""
        from rsforge.export import blocks_by_pos, export_mcfunction, to_minecraft_blockstate

        def shape(*blocks):
            return to_minecraft_blockstate(blocks[0], by_pos=blocks_by_pos(blocks))

        dust = lambda x, y, z: {"type": "dust", "pos": [x, y, z]}
        stone = lambda x, y, z: {"type": "stone", "pos": [x, y, z]}
        self.assertEqual(shape(dust(0, 1, 0), stone(0, 0, 0)), "minecraft:redstone_wire[east=side,north=side,south=side,west=side,power=0]")
        self.assertEqual(shape(dust(0, 1, 0), dust(1, 1, 0)), "minecraft:redstone_wire[east=side,north=none,south=none,west=side,power=0]")
        self.assertEqual(shape(dust(0, 1, 0), stone(1, 1, 0), dust(1, 2, 0)), "minecraft:redstone_wire[east=up,north=none,south=none,west=side,power=0]")
        self.assertEqual(shape(dust(0, 1, 0), {"type": "top_slab", "pos": [1, 1, 0]}, dust(1, 2, 0)), "minecraft:redstone_wire[east=side,north=none,south=none,west=side,power=0]")
        text = export_mcfunction({"name": "t", "blocks": [stone(0, 0, 0), dust(0, 1, 0)]})
        self.assertIn("redstone_wire[east=side,north=side,south=side,west=side,power=0]", text)

    def test_17_litematic_schem_io_mcp_and_studio_server(self) -> None:
        import threading
        import urllib.request
        from rsforge.studio_server import start_studio_server

        # 1. Full .litematic export -> reload -> LIVE STORAGE-TECH SIMULATION with inventories intact!
        sorter = self.engine.get_template("impulsesv_item_sorter")
        with tempfile.TemporaryDirectory() as td:
            lite_path = export_litematic(sorter, Path(td) / "impulsesv.litematic")
            reloaded = load_litematic(lite_path)
            self.assertEqual(len(reloaded["blocks"]), len(sorter["blocks"]))
            self.assertGreaterEqual(len(reloaded.get("inventories", [])), 1)
            sim_check = self.engine.run_trials(
                reloaded,
                trials=[
                    {
                        "name": "reloaded_litematic_sorts_diamonds",
                        "total_ticks": 80,
                        "actions": [{"gt": 2, "type": "spawn_item", "pos": [1.5, 4.2, 0.5], "item": "diamond", "count": 4}],
                        "assertions": [
                            {"at_gt": 80, "type": "container_has_item", "pos": [0, 2, 0], "item": "diamond", "min_count": 3},
                            {"at_gt": 80, "type": "container_total", "pos": [1, 3, 0], "min_count": 45, "max_count": 45},
                        ],
                    }
                ],
            )
            self.assertEqual(sim_check["failed"], 0, sim_check)

            # 2. .schem export -> reload -> formal truth-table verification
            xor = self.engine.get_template("xor_gate")
            schem_path = export_sponge_schem(xor, Path(td) / "xor.schem")
            reloaded_xor = load_schem(schem_path)
            self.assertTrue(self.engine.verify_truth_table(reloaded_xor, spec="Y = A ^ B")["verified"])

            # 3. New MCP tools: rs_load_schematic, rs_jit_benchmark, rs_causal_backtrace, rs_export(.litematic)
            srv = RedstoneMcpServer()
            try:
                r1 = srv.call_tool("rs_load_schematic", {"path": str(schem_path), "circuit_id": "imp_xor"})
                self.assertEqual(r1["circuit_id"], "imp_xor")
                r2 = srv.call_tool("rs_jit_benchmark", {"circuit_id": "imp_xor", "ticks": 2000})
                self.assertTrue(r2["compiled"] and r2["bit_exact"])
                r3 = srv.call_tool("rs_export", {"circuit_id": "imp_xor", "format": "litematic", "output_path": str(Path(td) / "out.litematic")})
                self.assertGreater(r3["bytes"], 100)
            finally:
                srv.engine.close()

        # 4. Studio HTTP Server smoke test (index.html, rsforge.wasm MIME type, /api/health, /api/rpc)
        httpd, st = start_studio_server(ROOT / "studio", host="127.0.0.1", port=0)
        port = httpd.server_address[1]
        th = threading.Thread(target=httpd.serve_forever, daemon=True)
        th.start()
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/health", timeout=3) as r:
                health = json.loads(r.read().decode("utf-8"))
                self.assertTrue(health["ok"] and health["headed_mc_bridge"])
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/rsforge.wasm", timeout=3) as r:
                self.assertEqual(r.headers.get("Content-Type"), "application/wasm")
                self.assertGreater(len(r.read()), 50_000)
            req = urllib.request.Request(
                f"http://127.0.0.1:{port}/api/rpc",
                data=json.dumps({"method": "ping", "params": {}}).encode("utf-8"),
                headers={"Content-Type": "application/json"},
            )
            with urllib.request.urlopen(req, timeout=3) as r:
                rpc_res = json.loads(r.read().decode("utf-8"))
                self.assertTrue(rpc_res["ok"])
                self.assertEqual(rpc_res["result"]["engine"], "rsforge")

            # 5. Official Minecraft 1.21.4 Asset & 1,087-block Catalog API checks
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/mc/assets/info", timeout=3) as r:
                ainfo = json.loads(r.read().decode("utf-8"))
                self.assertTrue(ainfo["ok"])
                if ainfo["available"]:
                    self.assertGreaterEqual(ainfo["block_count"], 1080)
                    with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/mc/assets/tex/block/smooth_stone.png", timeout=3) as tr:
                        png = tr.read()
                        self.assertTrue(png.startswith(b"\x89PNG\r\n\x1a\n"))
                    with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/mc/assets/tex/item/diamond.png", timeout=3) as ir:
                        ipng = ir.read()
                        self.assertTrue(ipng.startswith(b"\x89PNG\r\n\x1a\n"))
        finally:
            httpd.shutdown()
            httpd.server_close()
            st.close()

    def test_18_universal_minecraft_blocks_and_piston_gatehouse(self) -> None:
        door = self.engine.get_template("minecraft_piston_door")
        types = {b["type"] for b in door["blocks"]}
        for expected in ("grass_block", "stone_bricks", "oak_log", "oak_stairs", "stone_brick_slab", "cyan_stained_glass", "lantern", "poppy", "bookshelf", "crafting_table"):
            self.assertIn(expected, types)
        with tempfile.TemporaryDirectory() as td:
            p = export_litematic(door, Path(td) / "gatehouse.litematic")
            reloaded = load_litematic(p)
            self.assertEqual(len(reloaded["blocks"]), len(door["blocks"]))
            rtypes = {b["type"] for b in reloaded["blocks"]}
            self.assertIn("oak_stairs", rtypes)
            self.assertIn("cyan_stained_glass", rtypes)
            res = self.engine.run_trials(
                reloaded,
                trials=[
                    {
                        "name": "close_and_open",
                        "total_ticks": 36,
                        "actions": [
                            {"gt": 0, "type": "set_input", "port": reloaded["inputs"][0]["name"], "value": 1},
                            {"gt": 14, "type": "set_input", "port": reloaded["inputs"][0]["name"], "value": 0},
                        ],
                        "assertions": [
                            {"at_gt": 12, "type": "output_equals", "port": reloaded["outputs"][0]["name"], "expected": 1},
                            {"at_gt": 32, "type": "output_equals", "port": reloaded["outputs"][0]["name"], "expected": 0},
                        ],
                    }
                ],
            )
            self.assertEqual(res["failed"], 0, res)

    def test_19_build_to_code_decompiler_exec_and_mcp(self) -> None:
        # 1. Decompile ALL 46 built-in templates cleanly with zero errors & valid Python/DSL syntax!
        tpls = self.engine.list_templates()
        for t in tpls:
            c = self.engine.get_template(t["name"])
            rep = self.engine.decompile_circuit(c)
            for lang in ("pseudocode", "python", "javascript", "verilog", "dsl"):
                self.assertTrue(rep["code"][lang].strip(), f"empty {lang} for {t['name']}")
            # Every generated Python & Build DSL file MUST compile cleanly as valid Python 3!
            compile(rep["code"]["python"], f"<{t['name']}.py>", "exec")
            compile(rep["code"]["dsl"], f"<{t['name']}_dsl.py>", "exec")

        # 2. Execute generated Python code for XOR, Half Adder, Analog Subtractor & Copper Bulb TFF and verify exact behavior!
        xor_rep = self.engine.decompile_circuit(self.engine.get_template("xor_gate"))
        ns: Dict[str, Any] = {}
        exec(xor_rep["code"]["python"], ns)
        for a in (0, 1):
            for b in (0, 1):
                self.assertEqual(ns["xor_gate"](a, b)["Y"], a ^ b)

        sub_rep = self.engine.decompile_circuit(self.engine.get_template("analog_subtractor"))
        ns_sub: Dict[str, Any] = {}
        exec(sub_rep["code"]["python"], ns_sub)
        for a, b in ((15, 0), (15, 5), (10, 15), (7, 7)):
            self.assertEqual(ns_sub["analog_subtractor"](a, b)["Y"], max(0, a - b))

        cb_rep = self.engine.decompile_circuit(self.engine.get_template("copper_bulb_tff"))
        ns_cb: Dict[str, Any] = {}
        exec(cb_rep["code"]["python"], ns_cb)
        tff = ns_cb["CopperBulbTff"]()
        self.assertEqual(tff.step(1)["Q"], 1)
        self.assertEqual(tff.step(0)["Q"], 1)
        self.assertEqual(tff.step(1)["Q"], 0)

        # 3. Execute generated Build DSL on xor_gate and verify the reconstructed circuit STILL verifies 100% SAT!
        ns_dsl: Dict[str, Any] = {}
        exec(xor_rep["code"]["dsl"], ns_dsl)
        rebuilt = ns_dsl["circuit"]
        self.assertTrue(self.engine.verify_symbolic_sat(rebuilt, spec="Y = A ^ B")["verified"])

        # 4. Verify MCP tool rs_decompile_circuit
        srv = RedstoneMcpServer()
        try:
            srv.call_tool("rs_load_template", {"template": "half_adder", "circuit_id": "ha"})
            mrep = srv.call_tool("rs_decompile_circuit", {"circuit_id": "ha", "lang": "verilog"})
            self.assertEqual(mrep["kind"], "combinational")
            self.assertIn("module ha", mrep["code"])
            self.assertIn("assign S = A ^ B;", mrep["code"])
            self.assertIn("assign C = A & B;", mrep["code"])
        finally:
            srv.engine.close()

    def test_20_farms_entities_minecarts_armor_stands_and_auto_crafter(self) -> None:
        # 1. All 6 flagship farm templates verify cleanly via parallel trials!
        farm_trials = [
            ("auto_wool_farm", 95, [], [
                {"at_gt": 95, "type": "container_has_item", "pos": [0, 1, 1], "item": "white_wool", "min_count": 2},
                {"at_gt": 95, "type": "entity_count", "kind": "sheep", "min_count": 1, "max_count": 1},
                {"type": "no_item_loss"},
            ]),
            ("minecart_unloader_station", 120, [], [
                {"at_gt": 120, "type": "container_has_item", "pos": [0, 1, 1], "item": "iron_ingot", "min_count": 6},
                {"at_gt": 120, "type": "entity_count", "kind": "chest_minecart", "min_count": 1, "max_count": 1},
                {"type": "no_item_loss"},
            ]),
            ("iron_golem_farm_killchamber", 380, [], [
                {"at_gt": 380, "type": "container_has_item", "pos": [0, 1, 1], "item": "iron_ingot", "min_count": 4},
                {"at_gt": 380, "type": "container_has_item", "pos": [0, 1, 1], "item": "poppy", "min_count": 1},
                {"at_gt": 380, "type": "entity_count", "kind": "iron_golem", "min_count": 0, "max_count": 0},
                {"type": "no_item_loss"},
            ]),
            ("bonemeal_bamboo_farm", 95, [
                {"gt": 1, "type": "set_input", "port": "BONEMEAL", "value": 1},
                {"gt": 12, "type": "set_input", "port": "BONEMEAL", "value": 0},
            ], [
                {"at_gt": 95, "type": "container_has_item", "pos": [0, 1, 1], "item": "bamboo", "min_count": 2},
                {"type": "no_item_loss"},
            ]),
            ("dropper_item_elevator", 220, [], [
                {"at_gt": 220, "type": "container_has_item", "pos": [6, 4, 1], "item": "diamond", "min_count": 8},
                {"type": "no_item_loss"},
                {"type": "no_water_flood"},
            ]),
            ("auto_crafter_iron_blocks", 280, [], [
                {"at_gt": 280, "type": "container_has_item", "pos": [2, 1, 0], "item": "iron_block", "min_count": 3},
                {"type": "no_item_loss"},
            ]),
        ]
        for tpl_name, ticks, actions, assertions in farm_trials:
            c = self.engine.get_template(tpl_name)
            rep = self.engine.run_trials(
                c,
                trials=[{"name": f"{tpl_name}_py", "total_ticks": ticks, "actions": actions, "assertions": assertions}],
            )
            self.assertEqual(rep["failed"], 0, f"{tpl_name} failed: {rep}")

        # 2. DSL entity builders (mob, minecart, armor_stand, boat, trident) + MCP rs_spawn_entity!
        b = CircuitBuilder("armor_stand_detector")
        b.floor(0, 0, 2, 0)
        b.pressure_plate(1, 1, 0, kind="stone_pressure_plate")
        b.output_lamp("DETECTED", 2, 1, 0)
        b.armor_stand((1.5, 1.05, 0.5))
        sim_out = self.engine.simulate(b.build(), ticks=6)
        self.assertEqual(sim_out["outputs"]["DETECTED"], 1, sim_out)

        srv = RedstoneMcpServer()
        try:
            srv.call_tool("rs_load_template", {"template": "minecart_station", "circuit_id": "mc"})
            sp = srv.call_tool(
                "rs_spawn_entity",
                {"circuit_id": "mc", "entity": {"type": "armor_stand", "pos": [2.5, 1.05, 0.5]}},
            )
            self.assertGreaterEqual(sp["entity_count"], 2)
        finally:
            srv.engine.close()

    def test_21_world_logic_12_versions_new_farms_and_code_mode_mcp(self) -> None:
        import threading
        import urllib.request
        from rsforge.mcp_server import start_http_server

        # 1. All 12 Minecraft versions (Java Beta 1.7.3 .. Java 26.1 + Bedrock 1.21)
        versions = self.engine.list_versions()
        self.assertEqual(len(versions), 12)
        by_v = {v["version"]: v for v in versions}
        expected_versions = [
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
        ]
        for ev in expected_versions:
            self.assertIn(ev, by_v)
        self.assertEqual(by_v["java_1_16"]["hostile_spawn_block_light_limit"], 7)
        self.assertEqual(by_v["java_1_18"]["hostile_spawn_block_light_limit"], 0)
        self.assertEqual(by_v["java_1_11"]["water_light_opacity"], 3)
        self.assertEqual(by_v["java_1_13"]["water_light_opacity"], 1)
        self.assertFalse(by_v["java_1_21"]["ender_pearl_loads_chunks"])
        self.assertTrue(by_v["java_1_21_4"]["ender_pearl_loads_chunks"])
        self.assertTrue(by_v["java_26_1"]["has_shelf_and_copper_golem"])

        # 2. analyze_world_logic on creeper_trapdoor_farm (21 creeper-only cells, 0 leaks, 0 spiders)
        creeper = self.engine.get_template("creeper_trapdoor_farm")
        wl = self.engine.analyze_world_logic(creeper, version="java_1_21_4")
        self.assertEqual(wl["creeper_only_cells"], 21, wl)
        self.assertEqual(wl["leak_spawn_cells"], 0, wl)
        self.assertEqual(wl["spider_allowed_cells"], 0, wl)

        # 3. optimize_world_logic (`spawn_proof` reaches is_spawn_proof=True with 0 dark cells)
        room_b = CircuitBuilder("dark_room_test", version="java_1_21_4").set_environment(
            time_of_day=18000, weather="clear", dimension="overworld"
        )
        room_b.fill_box((0, 0, 0), (4, 0, 4), "smooth_stone")
        room_b.fill_box((0, 4, 0), (4, 4, 4), "smooth_stone")
        room_dict = room_b.to_dict()
        self.assertEqual(room_dict["environment"]["time_of_day"], 18000)

        wl_opt = self.engine.optimize_world_logic(
            room_dict,
            version="java_1_21_4",
            environment={"time_of_day": 18000, "weather": "clear", "dimension": "overworld"},
            objective="spawn_proof",
            steps=200,
            seed=42,
        )
        self.assertFalse(wl_opt["initial_spawn_proof"]["is_spawn_proof"], wl_opt)
        self.assertTrue(wl_opt["best_spawn_proof"]["is_spawn_proof"], wl_opt)
        self.assertEqual(wl_opt["best_spawn_proof"]["spawnable_dark_cells"], 0, wl_opt)

        # 4. ender_pearl_stasis_chamber chunk loading in java_1_21_4 vs java_1_21 + trigger teleport
        stasis = self.engine.get_template("ender_pearl_stasis_chamber")
        ep_old = self.engine.simulate(stasis, ticks=20, version="java_1_21")
        self.assertEqual(ep_old["loaded_chunks_count"], 0, ep_old)

        ep_new = self.engine.simulate(stasis, ticks=30, version="java_1_21_4")
        self.assertEqual(ep_new["loaded_chunks_count"], 9, ep_new)
        self.assertEqual(len(ep_new["pearl_teleports"]), 0, ep_new)

        ep_trig = self.engine.simulate(
            stasis,
            ticks=46,
            schedule=[{"tick": 30, "port": "TRIGGER", "value": 1}],
            version="java_1_21_4",
        )
        self.assertGreaterEqual(len(ep_trig["pearl_teleports"]), 1, ep_trig)

        # 5. copper_age_wind_shelf_sorter in java_26_1 (Wind Charge + Copper Golem + 3-bit binary Shelf!)
        ca = self.engine.get_template("copper_age_wind_shelf_sorter")
        ca_init = self.engine.simulate(ca, ticks=4, version="java_26_1")
        self.assertEqual(ca_init["outputs"]["BULB"], 0, ca_init)
        self.assertEqual(ca_init["outputs"]["SHELF_BIN"], 2, ca_init)

        ca_run = self.engine.simulate(
            ca,
            ticks=40,
            schedule=[{"tick": 4, "port": "WIND_FIRE", "value": 1}],
            version="java_26_1",
        )
        self.assertEqual(ca_run["outputs"]["BULB"], 1, ca_run)
        self.assertEqual(ca_run["outputs"]["SHELF_BIN"], 3, ca_run)

        # 6. DSL new block/entity/environment builders sanity check
        dsl_b = (
            CircuitBuilder("copper_dsl_check", version="java_26_1")
            .set_environment(time_of_day=18000, weather="thunder", dimension="overworld", slime_chunk=True)
            .floor(0, 0, 5, 5)
            .slime(0, 1, 0)  # Slime block (3 ints)
            .shelf((2, 1, 2), items=[None, ("emerald", 1)])
            .copper_chest((1, 1, 2), items=[("diamond", 2)])
            .ender_pearl((3.5, 2.0, 3.5), vel=(0.0, 0.05, 0.0))
            .wind_charge((4.5, 2.0, 2.5), vel=(0.2, 0.0, 0.0))
            .copper_golem((2.5, 1.0, 1.5))
            .allay((2.5, 2.0, 1.5))
            .spider((3.5, 1.0, 1.5))
            .blaze((4.5, 1.0, 1.5))
            .wither_skeleton((4.5, 1.0, 3.5))
            .slime((1.5, 1.0, 4.5))  # Slime mob (pos tuple)
        )
        dsl_dict = dsl_b.to_dict()
        self.assertEqual(dsl_dict["environment"]["weather"], "thunder")
        self.assertTrue(dsl_dict["environment"]["slime_chunk"])
        self.assertEqual(len(dsl_dict["entities"]), 8)
        self.assertEqual(len(dsl_dict["inventories"]), 2)
        self.assertTrue(self.engine.drc(dsl_dict, version="java_26_1")["valid"])

        # 7. Code-Mode MCP Server (default mode="code")
        srv = RedstoneMcpServer()
        try:
            init = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
            self.assertIn("resources", init["result"]["capabilities"])

            # tools/list exposes ONLY 3 tools: search, describe, execute
            tlist = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
            tool_names = [t["name"] for t in tlist["result"]["tools"]]
            self.assertEqual(tool_names, ["search", "describe", "execute"])

            # search("world")
            sresp = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "tools/call",
                    "params": {"name": "search", "arguments": {"query": "world"}},
                }
            )
            self.assertFalse(sresp["result"]["isError"])
            sdata = json.loads(sresp["result"]["content"][0]["text"])
            snames = [m["name"] for m in sdata["matches"]]
            self.assertIn("world.analyze", snames)
            self.assertIn("world.optimize", snames)

            # describe("world.analyze")
            dresp = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "tools/call",
                    "params": {"name": "describe", "arguments": {"name": "world.analyze"}},
                }
            )
            self.assertFalse(dresp["result"]["isError"])
            ddata = json.loads(dresp["result"]["content"][0]["text"])
            self.assertEqual(ddata["name"], "world.analyze")
            self.assertIn("rs.world.analyze", ddata["signature"])
            self.assertIn("example", ddata)

            # execute(): single-roundtrip template load + world analysis + spawn-proof + rs.store persistence
            script = """
creeper = rs.templates.get("creeper_trapdoor_farm")
rs.store["creeper"] = creeper
rep = rs.world.analyze("creeper", version="java_1_21_4")

b = Circuit("mcp_room", version="java_1_21_4").set_environment(time_of_day=18000)
b.fill_box((0, 0, 0), (4, 0, 4), "smooth_stone").fill_box((0, 4, 0), (4, 4, 4), "smooth_stone")
rs.store["raw_room"] = b
opt = rs.world.optimize("raw_room", objective="spawn_proof", steps=180, seed=42)
rs.store["proofed_room"] = opt["best_circuit"]
print("pipeline_done")
result = {
    "creeper_only": rep["creeper_only_cells"],
    "leaks": rep["leak_spawn_cells"],
    "is_spawn_proof": opt["best_spawn_proof"]["is_spawn_proof"],
    "dark_after": opt["best_spawn_proof"]["spawnable_dark_cells"],
}
"""
            eresp = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 5,
                    "method": "tools/call",
                    "params": {"name": "execute", "arguments": {"code": script}},
                }
            )
            self.assertFalse(eresp["result"]["isError"], eresp)
            edata = json.loads(eresp["result"]["content"][0]["text"])
            self.assertTrue(edata["ok"], edata)
            self.assertEqual(edata["result"]["creeper_only"], 21)
            self.assertEqual(edata["result"]["leaks"], 0)
            self.assertTrue(edata["result"]["is_spawn_proof"])
            self.assertEqual(edata["result"]["dark_after"], 0)
            self.assertIn("pipeline_done", edata["stdout"])
            self.assertIn("creeper", edata["store_keys"])
            self.assertIn("proofed_room", edata["store_keys"])

            # Persistence across calls via rs.store
            eresp2 = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 6,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {"code": "rs.world.analyze('proofed_room')['total_spawnable_cells']"},
                    },
                }
            )
            edata2 = json.loads(eresp2["result"]["content"][0]["text"])
            self.assertTrue(edata2["ok"], edata2)
            self.assertEqual(edata2["result"], 0)

            # Sandbox blocks open() / imports cleanly
            sbox = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 7,
                    "method": "tools/call",
                    "params": {"name": "execute", "arguments": {"code": "open('secret.txt')"}},
                }
            )
            self.assertTrue(sbox["result"]["isError"])
            sbox_data = json.loads(sbox["result"]["content"][0]["text"])
            self.assertFalse(sbox_data["ok"])
            self.assertIn("PermissionError", sbox_data["error"])

            # resources/list & resources/read
            rlist = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 8, "method": "resources/list", "params": {}})
            uris = [r["uri"] for r in rlist["result"]["resources"]]
            self.assertEqual(
                uris,
                [
                    "rsenginemc://guide/code-mode",
                    "rsenginemc://mechanics/versions",
                    "rsenginemc://mechanics/entities",
                    "rsenginemc://mechanics/formats",
                ],
            )
            for idx, uri in enumerate(uris, start=9):
                rread = srv.handle_jsonrpc(
                    {"jsonrpc": "2.0", "id": idx, "method": "resources/read", "params": {"uri": uri}}
                )
                content = rread["result"]["contents"][0]
                self.assertEqual(content["uri"], uri)
                self.assertTrue(content["text"].strip())
                if uri == "rsenginemc://mechanics/versions":
                    vdoc = json.loads(content["text"])
                    self.assertEqual(vdoc["count"], 12)

            # Legacy rs_list_templates direct dispatch STILL works in Code Mode!
            leg = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 20,
                    "method": "tools/call",
                    "params": {"name": "rs_list_templates", "arguments": {}},
                }
            )
            self.assertFalse(leg["result"]["isError"])
            leg_tpls = json.loads(leg["result"]["content"][0]["text"])
            self.assertGreaterEqual(len(leg_tpls), 50)
        finally:
            srv.engine.close()

        # 8. Loopback Streamable HTTP MCP endpoint smoke test (GET /health + POST /mcp)
        httpd, hm = start_http_server(host="127.0.0.1", port=0, mode="code")
        port = httpd.server_address[1]
        th = threading.Thread(target=httpd.serve_forever, daemon=True)
        th.start()
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=3) as r:
                health = json.loads(r.read().decode("utf-8"))
                self.assertTrue(health["ok"])
                self.assertEqual(health["mode"], "code")
            req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp",
                data=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}}).encode("utf-8"),
                headers={"Content-Type": "application/json"},
            )
            with urllib.request.urlopen(req, timeout=3) as r:
                rpc = json.loads(r.read().decode("utf-8"))
                self.assertEqual([t["name"] for t in rpc["result"]["tools"]], ["search", "describe", "execute"])
        finally:
            httpd.shutdown()
            httpd.server_close()
            hm.engine.close()

    def test_22_mcp_compliance_sandbox_hardening_benchmarks_and_56_templates(self) -> None:
        import threading
        import urllib.error
        import urllib.request
        from rsforge.bench import compare_reports, format_bench_table, run_benchmarks
        from rsforge.mcp_server import start_http_server

        # 1. Verify all 6 new Phase-1 templates load & decompile cleanly
        new_tpls = [
            "flying_machine_2way",
            "java_tnt_duper",
            "chest_boat_4hopper_unloader",
            "villager_iron_farm",
            "piglin_bartering_farm",
            "portal_chunk_loader_rollercoaster",
        ]
        for tname in new_tpls:
            c = self.engine.get_template(tname)
            self.assertGreater(len(c["blocks"]), 4, tname)
            sim = self.engine.simulate(c, ticks=20)
            self.assertEqual(sim["gt"], 20)

        # 2. timeline_step_delta & jit_bench_active RPCs
        xor = self.engine.get_template("xor_gate")
        tl = self.engine.timeline_open(xor, keyframe_interval=4)
        tid = int(tl["timeline_id"])
        try:
            self.engine.timeline_edit_at(tid, 0, {"type": "set_input", "port": "A", "value": 1})
            d1 = self.engine.timeline_step_delta(tid, 20)
            self.assertEqual(d1["gt"], 20)
            self.assertEqual(d1["outputs"]["Y"], 1)
            self.assertIsInstance(d1["changed_blocks"], list)
            self.assertIsInstance(d1["removed_positions"], list)
        finally:
            self.engine.timeline_close(tid)

        pipe = self.engine.get_template("cpu_pipeline_32")
        comp = self.engine.jit_compile(pipe)
        self.assertTrue(comp["compiled"], comp)
        jid = int(comp["jit_id"])
        try:
            act = self.engine.jit_bench_active(jid, ticks=100_000)
            self.assertEqual(act["ticks"], 100_000)
            self.assertGreaterEqual(act["gt"], 100_000)
        finally:
            self.engine.jit_close(jid)

        # 3. Unified benchmark runner + regression comparator + table formatter
        rep1 = run_benchmarks(self.engine, suite="native", quick=True, filter="jit", include_wasm=False)
        self.assertGreaterEqual(len(rep1["metrics"]), 1)
        table = format_bench_table(rep1)
        self.assertIn("cpu_pipeline_32", table)
        cmp_rows = compare_reports(rep1, rep1)
        self.assertGreaterEqual(len(cmp_rows), 1)
        self.assertEqual(cmp_rows[0]["speedup_x"], 1.0)

        # 4. MCP Spec Compliance + Sandbox Hardening + Prompts + Resource Templates + rs.bench.run
        with RedstoneMcpServer(mode="code") as srv:
            # Protocol negotiation & instructions
            init = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {"protocolVersion": "2025-06-18"},
                }
            )
            self.assertEqual(init["result"]["protocolVersion"], "2025-06-18")
            self.assertIn("instructions", init["result"])
            self.assertIn("prompts", init["result"]["capabilities"])
            self.assertIn("logging", init["result"]["capabilities"])

            # Notifications (no id) must return None silently
            self.assertIsNone(srv.handle_jsonrpc({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            self.assertIsNone(srv.handle_jsonrpc({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {}}))

            # Tool annotations on Code-Mode tools
            tlist = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
            by_name = {t["name"]: t for t in tlist["result"]["tools"]}
            self.assertTrue(by_name["search"]["annotations"]["readOnlyHint"])
            self.assertTrue(by_name["describe"]["annotations"]["idempotentHint"])
            self.assertFalse(by_name["execute"]["annotations"]["readOnlyHint"])

            # Prompts list + get
            plist = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 3, "method": "prompts/list", "params": {}})
            pnames = [p["name"] for p in plist["result"]["prompts"]]
            self.assertIn("audit_farm", pnames)
            self.assertIn("run_benchmarks", pnames)
            pget = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "prompts/get",
                    "params": {"name": "audit_farm", "arguments": {"template": "creeper_trapdoor_farm"}},
                }
            )
            self.assertIn("creeper_trapdoor_farm", pget["result"]["messages"][0]["content"]["text"])

            # Resource templates + dynamic template URI + -32002 on unknown URI
            rtlist = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 5, "method": "resources/templates/list", "params": {}})
            self.assertEqual(rtlist["result"]["resourceTemplates"][0]["uriTemplate"], "rsenginemc://templates/{name}")
            tpl_res = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 6,
                    "method": "resources/read",
                    "params": {"uri": "rsenginemc://templates/xor_gate"},
                }
            )
            tpl_json = json.loads(tpl_res["result"]["contents"][0]["text"])
            self.assertEqual(tpl_json["name"], "xor_gate")
            missing_res = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 7,
                    "method": "resources/read",
                    "params": {"uri": "rsenginemc://does/not/exist"},
                }
            )
            self.assertEqual(missing_res["error"]["code"], -32002)

            # structuredContent + safe utilities (f-string, collections, re, perf_counter) + rs.bench.run
            exec_ok = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 8,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "t0 = perf_counter()\n"
                                "cnt = collections.Counter(['a', 'a', 'b'])\n"
                                "b = rs.bench.run(suite='native', quick=True, filter='jit')\n"
                                "result = {'a': cnt['a'], 'fmt': f'{1.25:.2f}', 'bench_n': len(b['metrics']), 'dt': perf_counter() - t0}"
                            )
                        },
                    },
                }
            )
            self.assertFalse(exec_ok["result"]["isError"], exec_ok)
            self.assertIn("structuredContent", exec_ok["result"])
            sc = exec_ok["result"]["structuredContent"]
            self.assertEqual(sc["result"]["a"], 2)
            self.assertEqual(sc["result"]["fmt"], "1.25")
            self.assertGreaterEqual(sc["result"]["bench_n"], 1)

            # Sandbox blocks .format(), format(), getattr(), and 3-arg type()
            for bad_code in (
                "'{0.__class__}'.format(1)",
                "format(1, 'd')",
                "getattr(rs, '__class__')",
                "type('Evil', (object,), {})",
            ):
                bad = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 9,
                        "method": "tools/call",
                        "params": {"name": "execute", "arguments": {"code": bad_code}},
                    }
                )
                self.assertTrue(bad["result"]["isError"], f"Sandbox should block: {bad_code}")

        # 5. Streamable HTTP MCP security & session headers (Origin 403, GET /mcp 405, DELETE /mcp 204, Mcp-Session-Id)
        httpd, hm = start_http_server(host="127.0.0.1", port=0, mode="code")
        port = httpd.server_address[1]
        th = threading.Thread(target=httpd.serve_forever, daemon=True)
        th.start()
        try:
            # Non-loopback Origin rejected with 403
            evil_req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp",
                data=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "ping"}).encode("utf-8"),
                headers={"Content-Type": "application/json", "Origin": "https://evil.example.com"},
            )
            with self.assertRaises(urllib.error.HTTPError) as ctx:
                urllib.request.urlopen(evil_req, timeout=3)
            self.assertEqual(ctx.exception.code, 403)
            ctx.exception.close()

            # GET /mcp returns 405
            with self.assertRaises(urllib.error.HTTPError) as ctx2:
                urllib.request.urlopen(f"http://127.0.0.1:{port}/mcp", timeout=3)
            self.assertEqual(ctx2.exception.code, 405)
            ctx2.exception.close()

            # POST /mcp returns Mcp-Session-Id
            ok_req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp",
                data=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "ping"}).encode("utf-8"),
                headers={"Content-Type": "application/json", "Origin": "http://127.0.0.1:8080"},
            )
            with urllib.request.urlopen(ok_req, timeout=3) as r:
                self.assertTrue(r.headers.get("Mcp-Session-Id"))

            # DELETE /mcp returns 204
            del_req = urllib.request.Request(f"http://127.0.0.1:{port}/mcp", method="DELETE")
            with urllib.request.urlopen(del_req, timeout=3) as r:
                self.assertEqual(r.status, 204)
        finally:
            httpd.shutdown()
            httpd.server_close()
            hm.close()

    def test_23_update_order_subtick_mbe_qc_tree_farm_and_slimestone_bench(self) -> None:
        from rsforge.bench import run_benchmarks

        # 1. Exact Mojang Java update order: Left-vs-Right rail-line 0-tick generator
        zt = self.engine.get_template("zero_tick_update_order")
        left_sim = self.engine.simulate(zt, ticks=20, schedule=[{"tick": 0, "port": "LEFT_A", "value": 1}], version="java_1_21_4")
        self.assertEqual((left_sim["outputs"]["Y1"], left_sim["outputs"]["Y2"], left_sim["outputs"]["Y3"]), (1, 1, 1), left_sim)
        right_sim = self.engine.simulate(zt, ticks=20, schedule=[{"tick": 0, "port": "RIGHT_B", "value": 1}], version="java_1_21_4")
        self.assertEqual((right_sim["outputs"]["Y1"], right_sim["outputs"]["Y2"], right_sim["outputs"]["Y3"]), (0, 0, 0), right_sim)

        # 2. Live Sub-Tick stepping (`timeline_step_subtick`) via Python SDK and Code-Mode MCP (`rs.timeline.step_subtick`)
        tl = self.engine.timeline_open(zt, version="java_1_21_4", keyframe_interval=4)
        tid = int(tl["timeline_id"])
        try:
            self.engine.timeline_edit_at(tid, 0, {"type": "set_input", "port": "LEFT_A", "value": 1})
            phases = set()
            saw_midtick = False
            for _ in range(60):
                st = self.engine.timeline_step_subtick(tid)
                phases.add(st["subtick_step"]["phase"])
                if st.get("subtick_stage") not in (None, "idle"):
                    saw_midtick = True
                if st["gt"] >= 10 and 1 in phases and 2 in phases and saw_midtick:
                    break
            self.assertIn(1, phases)
            self.assertIn(2, phases)
            self.assertTrue(saw_midtick)
        finally:
            self.engine.timeline_close(tid)

        with RedstoneMcpServer(mode="code") as srv:
            ex = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "zt = rs.templates.get('zero_tick_update_order')\n"
                                "tl = rs.timeline.open(zt, version='java_1_21_4')\n"
                                "tid = int(tl['timeline_id'])\n"
                                "rs.timeline.edit_at(tid, 0, {'type': 'set_input', 'port': 'LEFT_A', 'value': 1})\n"
                                "s1 = rs.timeline.step_subtick(tid)\n"
                                "rs.timeline.close(tid)\n"
                                "result = {'phase': s1['subtick_step']['phase'], 'stage': s1['subtick_stage']}\n"
                            )
                        },
                    },
                }
            )
            self.assertFalse(ex["result"]["isError"], ex)
            self.assertGreaterEqual(ex["result"]["structuredContent"]["result"]["phase"], 1)

        # 3. 1-Click Sticky Piston Block Spitter (single lever flip spits on Java, not on Bedrock)
        spit = self.engine.get_template("sticky_piston_tff")
        sp_java = self.engine.simulate(spit, ticks=14, schedule=[{"tick": 0, "port": "PULSE", "value": 1}], version="java_1_21_4")
        self.assertEqual(sp_java["outputs"]["Q"], 1)
        sp_bed = self.engine.simulate(spit, ticks=14, schedule=[{"tick": 0, "port": "PULSE", "value": 1}], version="bedrock_1_21")
        self.assertEqual(sp_bed["outputs"]["Q"], 0)

        # 4. Carpet MBE Flying Machine, Dustless QC Tree Farm & Interleaved Slime+Honey Quarry
        mbe = self.engine.get_template("slimestone_mbe_flying_machine")
        mbe_rep = self.engine.run_trials(
            mbe,
            version="java_1_21_4",
            trials=[
                {
                    "name": "mbe_cargo_and_furnace",
                    "total_ticks": 48,
                    "actions": [{"gt": 0, "type": "set_input", "port": "LAUNCH", "value": 1}],
                    "assertions": [
                        {"at_gt": 44, "type": "container_has_item", "pos": [8, 4, 1], "item": "diamond", "min_count": 64},
                        {"at_gt": 44, "type": "output_equals", "port": "FURNACE_ARRIVED", "expected": 1},
                    ],
                }
            ],
        )
        self.assertEqual(mbe_rep["failed"], 0, mbe_rep)

        utf = self.engine.get_template("qc_tree_farm_utf")
        utf_rep = self.engine.run_trials(
            utf,
            version="java_1_21_4",
            trials=[
                {
                    "name": "qc_tree_farm",
                    "total_ticks": 36,
                    "actions": [
                        {"gt": 0, "type": "set_input", "port": "BONEMEAL", "value": 1},
                        {"gt": 6, "type": "set_input", "port": "BONEMEAL", "value": 0},
                        {"gt": 12, "type": "set_input", "port": "BONEMEAL", "value": 1},
                    ],
                    "assertions": [
                        {"at_gt": 32, "type": "output_equals", "port": "LOG_BASE_HARVESTED", "expected": 1},
                        {"at_gt": 32, "type": "output_equals", "port": "LOG_TOP_HARVESTED", "expected": 1},
                    ],
                }
            ],
        )
        self.assertEqual(utf_rep["failed"], 0, utf_rep)

        # 5. Slimestone / MBE / QC / 0-tick benchmark suite
        srep = run_benchmarks(self.engine, suite="slimestone", quick=True, include_wasm=False)
        snames = [m["name"] for m in srep["metrics"]]
        for expected in ("slimestone_2way_flying", "carpet_mbe_flying", "qc_tree_farm_utf", "zero_tick_update_order"):
            self.assertIn(expected, snames, snames)

    def test_24_mcp_p0_fixes_rng_seed_sweep_and_5wide_0tick(self) -> None:
        from rsforge.mcp_server import API_CATALOG, LEGACY_TOOLS

        # 1. DSL set_environment(..., movable_block_entities=...) serialization
        c_mbe_true = CircuitBuilder("mbe_on").set_environment(movable_block_entities=True).to_dict()
        self.assertIn("environment", c_mbe_true)
        self.assertIs(c_mbe_true["environment"]["movable_block_entities"], True)
        rt_mbe = CircuitBuilder.from_dict(c_mbe_true).to_dict()
        self.assertIs(rt_mbe["environment"]["movable_block_entities"], True)

        c_mbe_false = CircuitBuilder("mbe_off").set_environment(movable_block_entities=False).to_dict()
        self.assertIs(c_mbe_false["environment"]["movable_block_entities"], False)

        c_mbe_default = CircuitBuilder("mbe_default").set_environment().to_dict()
        self.assertNotIn("movable_block_entities", c_mbe_default["environment"])

        # 2. Catalog & Legacy Tool registration for timeline.step_subtick and trials.sweep_seeds
        catalog_names = [item["name"] for item in API_CATALOG]
        self.assertIn("timeline.step_subtick", catalog_names)
        self.assertIn("trials.sweep_seeds", catalog_names)
        legacy_names = [tool["name"] for tool in LEGACY_TOOLS]
        self.assertIn("rs_timeline_step_subtick", legacy_names)

        # 3. Direct SDK world_seed & hill_climb(settle_ticks=None) checks
        xor = self.engine.get_template("xor_gate")
        sim_seeded = self.engine.simulate(xor, ticks=20, inputs={"A": 1, "B": 0}, world_seed=12345)
        self.assertEqual(sim_seeded["outputs"]["Y"], 1)

        tl_seeded = self.engine.timeline_open(xor, version="java_1_21_4", world_seed=12345)
        tid_seeded = int(tl_seeded["timeline_id"])
        try:
            self.assertGreater(tid_seeded, 0)
        finally:
            self.engine.timeline_close(tid_seeded)

        tr_seeded = self.engine.run_trials(
            xor,
            trials=[
                {
                    "name": "xor_seeded",
                    "seed": 7,
                    "world_seed": 7,
                    "total_ticks": 24,
                    "actions": [{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
                    "assertions": [{"at_gt": 20, "type": "output_equals", "port": "Y", "expected": 1}],
                }
            ],
            version="java_1_21_4",
            world_seed=7,
        )
        self.assertEqual(tr_seeded["failed"], 0, tr_seeded)

        xor_bulky = self.engine.get_template("xor_bulky")
        hc_none = self.engine.hill_climb(xor_bulky, spec="Y = A ^ B", steps=20, restarts=1, settle_ticks=None)
        self.assertTrue(hc_none["best_metrics"]["verified"], hc_none)

        # 4. Code-Mode MCP regression tests for P0 #1, P0 #2, timeline.step_subtick, and rs.trials.sweep_seeds
        with RedstoneMcpServer(mode="code") as srv:
            # 4a. describe() & search() expose timeline.step_subtick and trials.sweep_seeds
            d_sub = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": {"name": "describe", "arguments": {"name": "timeline.step_subtick"}},
                }
            )
            self.assertFalse(d_sub["result"]["isError"], d_sub)
            self.assertIn("step_subtick", d_sub["result"]["structuredContent"]["signature"])

            d_sweep = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": {"name": "describe", "arguments": {"name": "trials.sweep_seeds"}},
                }
            )
            self.assertFalse(d_sweep["result"]["isError"], d_sweep)
            self.assertIn("sweep_seeds", d_sweep["result"]["structuredContent"]["signature"])

            # 4b. Legacy rs_timeline_step_subtick dispatch works cleanly
            load_zt = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "tools/call",
                    "params": {
                        "name": "rs_load_template",
                        "arguments": {"template": "zero_tick_update_order", "circuit_id": "zt_sub"},
                    },
                }
            )
            self.assertFalse(load_zt["result"]["isError"], load_zt)
            leg_sub = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "tools/call",
                    "params": {
                        "name": "rs_timeline_step_subtick",
                        "arguments": {
                            "circuit_id": "zt_sub",
                            "version": "java_1_21_4",
                            "steps": 2,
                            "actions": [{"gt": 0, "type": "set_input", "port": "LEFT_A", "value": 1}],
                        },
                    },
                }
            )
            self.assertFalse(leg_sub["result"]["isError"], leg_sub)
            self.assertGreaterEqual(leg_sub["result"]["structuredContent"]["subtick_step"]["phase"], 1)

            # 4c. P0 Crash #1 fix: rs.sim.open / rs.sim.step / rs.sim.close via execute()
            p0_sim = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 5,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "c = rs.templates.get('xor_gate')\n"
                                "s = rs.sim.open(c, version='java_1_21_4', settle_ticks=4)\n"
                                "sid = int(s['session_id'])\n"
                                "st1 = rs.sim.step(sid, ticks=20, inputs={'A': 1, 'B': 0})\n"
                                "st2 = rs.sim.step(sid, ticks=20, inputs={'A': 1, 'B': 1})\n"
                                "cl = rs.sim.close(sid)\n"
                                "result = {'y1': st1['outputs']['Y'], 'y2': st2['outputs']['Y'], 'gt': st2['gt'], 'closed': cl['closed']}\n"
                            )
                        },
                    },
                }
            )
            self.assertFalse(p0_sim["result"]["isError"], p0_sim)
            sim_res = p0_sim["result"]["structuredContent"]["result"]
            self.assertEqual(sim_res["y1"], 1)
            self.assertEqual(sim_res["y2"], 0)
            self.assertGreaterEqual(sim_res["gt"], 40)
            self.assertTrue(sim_res["closed"])

            # 4d. P0 Crash #2 fix: rs.optimize.hill_climb with default settle_ticks & settle_ticks=None
            p0_opt = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 6,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "c = rs.templates.get('xor_bulky')\n"
                                "opt_default = rs.optimize.hill_climb(c, 'Y = A ^ B', steps=20, restarts=1)\n"
                                "opt_none = rs.optimize.hill_climb(c, 'Y = A ^ B', steps=20, restarts=1, settle_ticks=None)\n"
                                "result = {\n"
                                "    'default_ok': opt_default['best_metrics']['verified'],\n"
                                "    'none_ok': opt_none['best_metrics']['verified'],\n"
                                "    'evals': opt_default['evaluations'],\n"
                                "}\n"
                            )
                        },
                    },
                }
            )
            self.assertFalse(p0_opt["result"]["isError"], p0_opt)
            opt_res = p0_opt["result"]["structuredContent"]["result"]
            self.assertTrue(opt_res["default_ok"])
            self.assertTrue(opt_res["none_ok"])
            self.assertGreater(opt_res["evals"], 0)

            # 4e. rs.trials.sweep_seeds helper (passing sweep, failing sweep, empty sweep + world_seed wiring)
            p0_sweep = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 7,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "c = rs.templates.get('xor_gate')\n"
                                "pass_trial = {\n"
                                "    'name': 'xor_pass',\n"
                                "    'total_ticks': 24,\n"
                                "    'actions': [{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}],\n"
                                "    'assertions': [{'at_gt': 20, 'type': 'output_equals', 'port': 'Y', 'expected': 1}],\n"
                                "}\n"
                                "fail_trial = {\n"
                                "    'name': 'xor_fail',\n"
                                "    'total_ticks': 24,\n"
                                "    'actions': [{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}],\n"
                                "    'assertions': [{'at_gt': 20, 'type': 'output_equals', 'port': 'Y', 'expected': 0}],\n"
                                "}\n"
                                "sw_pass = rs.trials.sweep_seeds(c, pass_trial, range(1, 6))\n"
                                "sw_fail = rs.trials.sweep_seeds(c, fail_trial, [10, 20, 30], max_threads=4)\n"
                                "sw_empty = rs.trials.sweep_seeds(c, pass_trial, [])\n"
                                "sim_ws = rs.sim.run(c, ticks=20, inputs={'A': 1, 'B': 0}, world_seed=99)\n"
                                "result = {\n"
                                "    'pass': sw_pass,\n"
                                "    'fail': sw_fail,\n"
                                "    'empty': sw_empty,\n"
                                "    'sim_y': sim_ws['outputs']['Y'],\n"
                                "}\n"
                            )
                        },
                    },
                }
            )
            self.assertFalse(p0_sweep["result"]["isError"], p0_sweep)
            sw_res = p0_sweep["result"]["structuredContent"]["result"]
            self.assertEqual(sw_res["sim_y"], 1)

            sp = sw_res["pass"]
            self.assertEqual(set(sp.keys()), {"total", "passed", "failed", "pass_rate", "failing_seeds", "results"})
            self.assertEqual(sp["total"], 5)
            self.assertEqual(sp["passed"], 5)
            self.assertEqual(sp["failed"], 0)
            self.assertAlmostEqual(sp["pass_rate"], 1.0)
            self.assertEqual(sp["failing_seeds"], [])
            self.assertEqual(len(sp["results"]), 5)

            sf = sw_res["fail"]
            self.assertEqual(sf["total"], 3)
            self.assertEqual(sf["passed"], 0)
            self.assertEqual(sf["failed"], 3)
            self.assertAlmostEqual(sf["pass_rate"], 0.0)
            self.assertEqual(sf["failing_seeds"], [10, 20, 30])
            self.assertEqual(len(sf["results"]), 3)

            se = sw_res["empty"]
            self.assertEqual(se["total"], 0)
            self.assertEqual(se["passed"], 0)
            self.assertEqual(se["failed"], 0)
            self.assertEqual(se["failing_seeds"], [])
            self.assertEqual(se["results"], [])

    def test_25_wave4_waveform_isometric_svg_mcp_and_sparse_inventory(self) -> None:
        import base64
        import xml.etree.ElementTree as ET
        from rsforge.mcp_server import API_CATALOG, LEGACY_TOOLS

        # 1. Sparse CircuitBuilder.set_inventory (with max_stack + is_shulker=True) + world_time=0 round-trip
        b_sparse = CircuitBuilder("shulker_sparse", version="java_1_21_4", world_time=0)
        b_sparse.floor(0, 0, 2, 2).container(1, 1, 1, kind="shulker_box")
        b_sparse.set_inventory(
            1,
            1,
            1,
            [{"slot": 2, "item": "diamond", "count": 5, "max_stack": 64}],
            is_shulker=True,
        )
        c_sparse = b_sparse.to_dict()
        self.assertEqual(c_sparse["world_time"], 0)
        self.assertEqual(len(c_sparse["inventories"]), 1)
        inv0 = c_sparse["inventories"][0]
        self.assertEqual(inv0["size"], 27)
        self.assertTrue(inv0.get("is_shulker"))
        self.assertEqual(inv0["slots"], [{"slot": 2, "item": "diamond", "count": 5, "max_stack": 64}])

        # Legacy dense tuple compatibility
        b_dense = CircuitBuilder("dense_compat", version="java_1_21")
        b_dense.container(0, 1, 0, kind="chest").set_inventory(0, 1, 0, [("stone", 16), ("iron_ingot", 4)], size=27)
        self.assertEqual(
            b_dense.to_dict()["inventories"][0]["slots"],
            [{"slot": 0, "item": "stone", "count": 16}, {"slot": 1, "item": "iron_ingot", "count": 4}],
        )

        # Round-trip sparse shulker inventory through Rust simulate
        sim_shulker = self.engine.simulate(c_sparse, ticks=4, version="java_1_21_4")
        final_invs = sim_shulker["final_circuit"].get("inventories") or []
        self.assertEqual(len(final_invs), 1, sim_shulker)
        self.assertTrue(final_invs[0].get("is_shulker"), final_invs[0])
        matched_slots = [s for s in final_invs[0].get("slots", []) if s["slot"] == 2 and s["item"] == "diamond"]
        self.assertEqual(len(matched_slots), 1, final_invs[0])
        self.assertEqual(matched_slots[0]["count"], 5)

        # 2. API_CATALOG & LEGACY_TOOLS registration
        cat_names = [item["name"] for item in API_CATALOG]
        for expected_cat in ("timeline.waveform", "sim.render_svg", "io.render_svg"):
            self.assertIn(expected_cat, cat_names)
        leg_names = [t["name"] for t in LEGACY_TOOLS]
        self.assertIn("rs_timeline_waveform", leg_names)
        self.assertIn("rs_render_svg", leg_names)

        with tempfile.TemporaryDirectory() as tmpdir, RedstoneMcpServer(mode="code") as srv:
            svg_iso_path = str(Path(tmpdir) / "iso_snapshot.svg")
            svg_wf_path = str(Path(tmpdir) / "waveform.svg")
            svg_export_path = str(Path(tmpdir) / "exported.svg")

            # 3. Code-Mode rs.timeline.waveform on zero_tick_update_order (digital + subticks + SVG)
            #    and analog_subtractor (analog 0..15 + hex ASCII + SVG)
            wf_exec = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "max_output_chars": 60000,
                            "code": (
                                "zt = rs.templates.get('zero_tick_update_order')\n"
                                "wf_dig = rs.timeline.waveform(\n"
                                "    zt, ticks=18,\n"
                                "    actions=[{'gt': 0, 'type': 'set_input', 'port': 'LEFT_A', 'value': 1}],\n"
                                "    include_subticks=True, svg=True, version='java_1_21_4',\n"
                                ")\n"
                                "asub = rs.templates.get('analog_subtractor')\n"
                                "wf_ana = rs.timeline.waveform(\n"
                                "    asub, ticks=12,\n"
                                "    actions=[\n"
                                "        {'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 13},\n"
                                "        {'gt': 0, 'type': 'set_input', 'port': 'B', 'value': 4},\n"
                                "    ],\n"
                                "    include_subticks=True, svg=True, output_path=" + repr(svg_wf_path) + ",\n"
                                ")\n"
                                "result = {'dig': wf_dig, 'ana': wf_ana}\n"
                            ),
                        },
                    },
                }
            )
            self.assertFalse(wf_exec["result"]["isError"], wf_exec)
            wf_res = wf_exec["result"]["structuredContent"]["result"]

            dig = wf_res["dig"]
            self.assertEqual(dig["ticks"], 18)
            self.assertEqual(dig["gt_range"], [0, 18])
            self.assertEqual(dig["channels"]["Y1"][-1], 1)
            self.assertEqual(dig["channels"]["Y2"][-1], 1)
            self.assertEqual(dig["channels"]["Y3"][-1], 1)
            self.assertGreater(len(dig["transitions"]), 0)
            self.assertGreater(len(dig["subtick_phases"]), 0)
            self.assertIn("#", dig["ascii"])
            self.assertTrue(dig["svg"].startswith("<svg") and dig["svg"].strip().endswith("</svg>"))
            ET.fromstring(dig["svg"])

            ana = wf_res["ana"]
            self.assertEqual(ana["channels"]["A"][0], 13)
            self.assertEqual(ana["channels"]["B"][0], 4)
            self.assertEqual(ana["channels"]["Y"][-1], 9)
            self.assertIn("A", ana["analog_channels"])
            self.assertIn("Y", ana["analog_channels"])
            self.assertIn("D", ana["ascii"])  # 13 in hex
            self.assertIn("9", ana["ascii"])  # 13 - 4 = 9
            self.assertTrue(ana["svg"].startswith("<svg") and ana["svg"].strip().endswith("</svg>"))
            ET.fromstring(ana["svg"])
            self.assertTrue(Path(ana["saved_to"]).exists())

            # 4. Code-Mode rs.sim.render_svg with show_subticks=True, qc_links=True, output_path & rs.io.export('svg')
            iso_exec = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "max_output_chars": 60000,
                            "code": (
                                "utf = rs.templates.get('qc_tree_farm_utf')\n"
                                "rs.store['utf_snap'] = utf\n"
                                "snap = rs.sim.render_svg(\n"
                                "    utf, gt=2,\n"
                                "    actions=[{'gt': 0, 'type': 'set_input', 'port': 'BONEMEAL', 'value': 1}],\n"
                                "    show_subticks=True, qc_links=True, version='java_1_21_4',\n"
                                "    output_path=" + repr(svg_iso_path) + ",\n"
                                ")\n"
                                "exp = rs.io.export('utf_snap', 'svg', " + repr(svg_export_path) + ")\n"
                                "alias_snap = rs.io.render_svg('utf_snap', rotation=1, layer_max_y=3)\n"
                                "result = {'snap': snap, 'exp': exp, 'alias_len': len(alias_snap['svg'])}\n"
                            ),
                        },
                    },
                }
            )
            self.assertFalse(iso_exec["result"]["isError"], iso_exec)
            iso_res = iso_exec["result"]["structuredContent"]["result"]
            snap = iso_res["snap"]
            self.assertTrue(snap["svg"].startswith("<svg") and snap["svg"].strip().endswith("</svg>"))
            ET.fromstring(snap["svg"])
            self.assertIn('stroke="#22d3ee"', snap["svg"])
            self.assertIn('stroke-dasharray="4 3"', snap["svg"])
            self.assertIn('class="sb"', snap["svg"])  # numbered sub-tick execution badge(s)
            self.assertLess(len(snap["svg"]), 25000)  # compact vector SVG
            self.assertTrue(Path(snap["saved_to"]).exists())
            self.assertTrue(Path(svg_export_path).exists())
            self.assertGreater(iso_res["exp"]["bytes"], 200)
            self.assertGreater(iso_res["alias_len"], 200)

            # 5. Legacy MCP tools/call for rs_render_svg & rs_timeline_waveform -> image/svg+xml content block
            call_svg = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "tools/call",
                    "params": {
                        "name": "rs_render_svg",
                        "arguments": {"circuit_id": "utf_snap", "qc_links": True},
                    },
                }
            )
            self.assertFalse(call_svg["result"]["isError"], call_svg)
            img_blocks = [b for b in call_svg["result"]["content"] if b.get("type") == "image"]
            self.assertEqual(len(img_blocks), 1, call_svg["result"]["content"])
            self.assertEqual(img_blocks[0]["mimeType"], "image/svg+xml")
            decoded_svg = base64.b64decode(img_blocks[0]["data"]).decode("utf-8")
            self.assertTrue(decoded_svg.startswith("<svg"))
            ET.fromstring(decoded_svg)

            call_wf = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "tools/call",
                    "params": {
                        "name": "rs_timeline_waveform",
                        "arguments": {"circuit_id": "utf_snap", "ticks": 10, "svg": True},
                    },
                }
            )
            self.assertFalse(call_wf["result"]["isError"], call_wf)
            wf_img_blocks = [b for b in call_wf["result"]["content"] if b.get("type") == "image"]
            self.assertEqual(len(wf_img_blocks), 1, call_wf["result"]["content"])
            self.assertEqual(wf_img_blocks[0]["mimeType"], "image/svg+xml")
            decoded_wf_svg = base64.b64decode(wf_img_blocks[0]["data"]).decode("utf-8")
            self.assertTrue(decoded_wf_svg.startswith("<svg"))
            ET.fromstring(decoded_wf_svg)

            # 6. MCP resource template & resources/read for rsenginemc://snapshot/{cid}.svg
            rtlist = srv.handle_jsonrpc({"jsonrpc": "2.0", "id": 5, "method": "resources/templates/list", "params": {}})
            rt_uris = [rt["uriTemplate"] for rt in rtlist["result"]["resourceTemplates"]]
            self.assertIn("rsenginemc://snapshot/{circuit_id}.svg", rt_uris)

            snap_res = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 6,
                    "method": "resources/read",
                    "params": {"uri": "rsenginemc://snapshot/utf_snap.svg"},
                }
            )
            self.assertNotIn("error", snap_res, snap_res)
            snap_content = snap_res["result"]["contents"][0]
            self.assertEqual(snap_content["mimeType"], "image/svg+xml")
            self.assertTrue(snap_content["text"].startswith("<svg"))
            ET.fromstring(snap_content["text"])

    def test_26_wave5_lossless_dsl_roundtrip_and_timeline_delta(self) -> None:
        # 1. Lossless Build-to-Code DSL round-trip across 12 diverse real builds
        roundtrip_templates = [
            "xor_gate",
            "zero_tick_update_order",
            "impulsesv_item_sorter",
            "auto_wool_farm",
            "java_tnt_duper",
            "qc_tree_farm_utf",
            "villager_iron_farm",
            "copper_bulb_tff",
            "beehive_froglight_smelter",
            "double_piston_extender",
            "creeper_trapdoor_farm",
            "slimestone_mbe_flying_machine",
        ]

        def _inv_signature(circuit: dict) -> dict:
            out = {}
            for inv in circuit.get("inventories") or []:
                pos = tuple(inv["pos"])
                slots = sorted((int(s["slot"]), str(s["item"]), int(s["count"])) for s in inv.get("slots") or [])
                out[pos] = (
                    int(inv.get("size", 27)),
                    int(inv.get("locked_slots", 0)),
                    bool(inv.get("is_shulker", False)),
                    slots,
                )
            return out

        def _blocks_map(blks: list) -> dict:
            return {tuple(b["pos"]): b for b in blks}

        rebuilt_by_name: dict = {}
        orig_by_name: dict = {}

        for tname in roundtrip_templates:
            orig = self.engine.get_template(tname)
            rep = self.engine.decompile_circuit(orig)
            dsl_code = rep["code"]["dsl"]
            ns: dict = {}
            exec(dsl_code, ns)  # noqa: S102
            rt = ns["circuit"] if "circuit" in ns else ns["b"].build()

            self.assertEqual(len(rt["blocks"]), len(orig["blocks"]), f"{tname}: block count mismatch")
            self.assertEqual(rt.get("version"), orig.get("version"), f"{tname}: version mismatch")
            self.assertEqual(rt.get("world_time"), orig.get("world_time"), f"{tname}: world_time mismatch")
            self.assertEqual(rt.get("inputs", []), orig.get("inputs", []), f"{tname}: inputs mismatch")
            self.assertEqual(rt.get("outputs", []), orig.get("outputs", []), f"{tname}: outputs mismatch")
            self.assertEqual(
                len(rt.get("entities") or []),
                len(orig.get("entities") or []),
                f"{tname}: entity count mismatch",
            )
            self.assertEqual(_inv_signature(rt), _inv_signature(orig), f"{tname}: inventory mismatch")

            # Verify parsed canonical block states & environment match via 0-tick engine parse
            s_orig0 = self.engine.simulate(orig, ticks=0)
            s_rt0 = self.engine.simulate(rt, ticks=0)
            self.assertEqual(
                _blocks_map(s_rt0["final_circuit"]["blocks"]),
                _blocks_map(s_orig0["final_circuit"]["blocks"]),
                f"{tname}: canonical block state mismatch",
            )
            self.assertEqual(
                s_rt0["final_circuit"].get("environment"),
                s_orig0["final_circuit"].get("environment"),
                f"{tname}: environment mismatch",
            )

            orig_by_name[tname] = orig
            rebuilt_by_name[tname] = rt

        # 2. Simulation equivalence on key round-tripped builds
        # 2a. xor_gate: all 4 Boolean vectors
        for a in (0, 1):
            for b in (0, 1):
                o1 = self.engine.simulate(orig_by_name["xor_gate"], ticks=20, inputs={"A": a, "B": b})["outputs"]
                o2 = self.engine.simulate(rebuilt_by_name["xor_gate"], ticks=20, inputs={"A": a, "B": b})["outputs"]
                self.assertEqual(o2, o1, f"xor_gate ({a},{b})")
                self.assertEqual(o2["Y"], a ^ b)

        # 2b. zero_tick_update_order: LEFT_A -> (1,1,1) vs RIGHT_B -> (0,0,0)
        for port, expected in (("LEFT_A", (1, 1, 1)), ("RIGHT_B", (0, 0, 0))):
            sched = [{"tick": 0, "port": port, "value": 1}]
            o1 = self.engine.simulate(orig_by_name["zero_tick_update_order"], ticks=20, schedule=sched, version="java_1_21_4")["outputs"]
            o2 = self.engine.simulate(rebuilt_by_name["zero_tick_update_order"], ticks=20, schedule=sched, version="java_1_21_4")["outputs"]
            self.assertEqual(o2, o1, f"zero_tick_update_order {port}")
            self.assertEqual((o2["Y1"], o2["Y2"], o2["Y3"]), expected)

        # 2c. java_tnt_duper: push + pull dupes 2 primed_tnt entities identically
        duper_sched = [{"tick": 0, "port": "PULSE", "value": 1}, {"tick": 12, "port": "PULSE", "value": 0}]
        sd1 = self.engine.simulate(orig_by_name["java_tnt_duper"], ticks=40, schedule=duper_sched, version="java_1_21_4")
        sd2 = self.engine.simulate(rebuilt_by_name["java_tnt_duper"], ticks=40, schedule=duper_sched, version="java_1_21_4")
        self.assertEqual(sd2["outputs"], sd1["outputs"])
        tnt1 = sum(1 for ent in sd1["entities"] if ent.get("type") == "primed_tnt")
        tnt2 = sum(1 for ent in sd2["entities"] if ent.get("type") == "primed_tnt")
        self.assertEqual(tnt2, tnt1)
        self.assertGreaterEqual(tnt2, 2)

        # 2d. slimestone_mbe_flying_machine: Carpet MBE cargo & furnace arrival preserved
        mbe_trial = [
            {
                "name": "mbe_rt",
                "total_ticks": 48,
                "actions": [{"gt": 0, "type": "set_input", "port": "LAUNCH", "value": 1}],
                "assertions": [
                    {"at_gt": 44, "type": "container_has_item", "pos": [8, 4, 1], "item": "diamond", "min_count": 64},
                    {"at_gt": 44, "type": "output_equals", "port": "FURNACE_ARRIVED", "expected": 1},
                ],
            }
        ]
        mbe_rt_rep = self.engine.run_trials(rebuilt_by_name["slimestone_mbe_flying_machine"], mbe_trial, version="java_1_21_4")
        self.assertEqual(mbe_rt_rep["failed"], 0, mbe_rt_rep)

        # 3. Golden timeline_step_delta vs timeline_step block-map equivalence guard
        delta_cases = [
            ("zero_tick_update_order", [{"gt": 0, "type": "set_input", "port": "LEFT_A", "value": 1}], 24),
            ("flying_machine_2way", [{"gt": 0, "type": "set_input", "port": "LAUNCH", "value": 1}], 40),
            ("slimestone_mbe_flying_machine", [{"gt": 0, "type": "set_input", "port": "LAUNCH", "value": 1}], 36),
        ]
        for tname, actions, nticks in delta_cases:
            c = self.engine.get_template(tname)
            tl_f = self.engine.timeline_open(c, version="java_1_21_4", keyframe_interval=8, actions=actions)
            tl_d = self.engine.timeline_open(c, version="java_1_21_4", keyframe_interval=8, actions=actions)
            tid_f, tid_d = int(tl_f["timeline_id"]), int(tl_d["timeline_id"])
            try:
                bmap = _blocks_map(tl_d["state"]["blocks"])
                self.assertEqual(bmap, _blocks_map(tl_f["state"]["blocks"]), f"{tname} GT 0 mismatch")
                total_changes = 0
                for gt in range(1, nticks + 1):
                    sf = self.engine.timeline_step(tid_f, 1)
                    sd = self.engine.timeline_step_delta(tid_d, 1)
                    for rpos in sd["removed_positions"]:
                        bmap.pop(tuple(rpos), None)
                    for cb in sd["changed_blocks"]:
                        bmap[tuple(cb["pos"])] = cb
                    total_changes += len(sd["changed_blocks"]) + len(sd["removed_positions"])
                    self.assertEqual(sd["gt"], sf["gt"])
                    self.assertEqual(sd["outputs"], sf["outputs"], f"{tname} GT {gt} outputs")
                    self.assertEqual(bmap, _blocks_map(sf["blocks"]), f"{tname} GT {gt} blocks")
                self.assertGreater(total_changes, 0, f"{tname} expected non-zero block deltas")
            finally:
                self.engine.timeline_close(tid_f)
                self.engine.timeline_close(tid_d)

        # 3b. Multi-tick delta stepping + backward seek + resumed delta stepping on flying_machine_2way
        fm = self.engine.get_template("flying_machine_2way")
        fm_acts = [{"gt": 0, "type": "set_input", "port": "LAUNCH", "value": 1}]
        tl_f = self.engine.timeline_open(fm, version="java_1_21_4", keyframe_interval=8, actions=fm_acts)
        tl_d = self.engine.timeline_open(fm, version="java_1_21_4", keyframe_interval=8, actions=fm_acts)
        tid_f, tid_d = int(tl_f["timeline_id"]), int(tl_d["timeline_id"])
        try:
            bmap = _blocks_map(tl_d["state"]["blocks"])
            for step_n in (1, 3, 5, 7, 10):
                sf = self.engine.timeline_step(tid_f, step_n)
                sd = self.engine.timeline_step_delta(tid_d, step_n)
                for rpos in sd["removed_positions"]:
                    bmap.pop(tuple(rpos), None)
                for cb in sd["changed_blocks"]:
                    bmap[tuple(cb["pos"])] = cb
                self.assertEqual(bmap, _blocks_map(sf["blocks"]), f"multi-tick step_delta({step_n})")
                self.assertEqual(sd["outputs"], sf["outputs"])

            # Seek backward and resume delta stepping
            sf_seek = self.engine.timeline_seek(tid_f, 4)
            sd_seek = self.engine.timeline_seek(tid_d, 4)
            bmap = _blocks_map(sd_seek["blocks"])
            self.assertEqual(bmap, _blocks_map(sf_seek["blocks"]))
            for step_n in (2, 6):
                sf = self.engine.timeline_step(tid_f, step_n)
                sd = self.engine.timeline_step_delta(tid_d, step_n)
                for rpos in sd["removed_positions"]:
                    bmap.pop(tuple(rpos), None)
                for cb in sd["changed_blocks"]:
                    bmap[tuple(cb["pos"])] = cb
                self.assertEqual(bmap, _blocks_map(sf["blocks"]), f"post-seek step_delta({step_n})")
        finally:
            self.engine.timeline_close(tid_f)
            self.engine.timeline_close(tid_d)

    def test_27_wave6_waterlogging_worldly_containers_rails_and_delta(self) -> None:
        def _blocks_map(blks: list) -> dict:
            return {tuple(b["pos"]): b for b in blks}

        # 1. Core waterlogging: DSL helpers + from_dict + decompile b.waterlog(...) + TNT blast absorption
        wc = (
            CircuitBuilder("core_waterlog", version="java_1_21_4")
            .floor(0, 0, 4, 0)
            .trapdoor(1, 1, 0, open=False, waterlogged=True)
            .rail(2, 1, 0, kind="normal", axis="east_west")
            .waterlog(2, 1, 0)
            .top_slab(3, 1, 0, waterlogged=True)
        )
        wc_dict = wc.to_dict()
        self.assertEqual(wc_dict["waterlogged"], [[1, 1, 0], [2, 1, 0], [3, 1, 0]])
        wc_rt = CircuitBuilder.from_dict(wc_dict).to_dict()
        self.assertEqual(wc_rt["waterlogged"], [[1, 1, 0], [2, 1, 0], [3, 1, 0]])

        dec_wc = self.engine.decompile_circuit(wc_dict, version="java_1_21_4")
        dsl_wc = dec_wc["code"]["dsl"]
        self.assertIn("b.waterlog(1, 1, 0)", dsl_wc)
        self.assertIn("b.waterlog(2, 1, 0)", dsl_wc)
        self.assertIn("b.waterlog(3, 1, 0)", dsl_wc)

        # Waterlogged core Trapdoor absorbs TNT blast (protecting adjacent oak_planks), whereas dry Trapdoor does not
        shield_wet = (
            CircuitBuilder("waterlog_blast_wet", version="java_1_21_4")
            .trapdoor(0, 1, 0, open=False, waterlogged=True)
            .block(1, 1, 0, "oak_planks")
            .add_entity("primed_tnt", (0.5, 1.05, 0.5), fuse=2)
        )
        sim_wet = self.engine.simulate(shield_wet.to_dict(), ticks=5, version="java_1_21_4")
        self.assertGreaterEqual(len(sim_wet["explosions"]), 1, sim_wet)
        self.assertIn((1, 1, 0), _blocks_map(sim_wet["final_circuit"]["blocks"]))

        shield_dry = (
            CircuitBuilder("waterlog_blast_dry", version="java_1_21_4")
            .trapdoor(0, 1, 0, open=False, waterlogged=False)
            .block(1, 1, 0, "oak_planks")
            .add_entity("primed_tnt", (0.5, 1.05, 0.5), fuse=2)
        )
        sim_dry = self.engine.simulate(shield_dry.to_dict(), ticks=5, version="java_1_21_4")
        self.assertGreaterEqual(len(sim_dry["explosions"]), 1, sim_dry)
        self.assertNotIn((1, 1, 0), _blocks_map(sim_dry["final_circuit"]["blocks"]))

        # 2. Dropper WorldlyContainer rules on Furnace (top -> slot 0, side accepts coal & rejects cobblestone, bottom rejects)
        fc = (
            CircuitBuilder("dropper_worldly_furnace", version="java_1_21_4")
            .container(2, 2, 2, kind="furnace")
            .dropper(2, 3, 2, facing="down", items=1)
            .dropper(1, 2, 2, facing="east", items=1)
            .dropper(3, 2, 2, facing="west", items=1)
            .dropper(2, 1, 2, facing="up", items=1)
            .input_lever("TOP", 2, 4, 2, attached="down", auto_support=False)
            .input_lever("SIDE_COAL", 0, 2, 2, attached="east", auto_support=False)
            .input_lever("SIDE_ROCK", 4, 2, 2, attached="west", auto_support=False)
            .input_lever("BOT", 2, 0, 2, attached="up", auto_support=False)
            .set_inventory(2, 3, 2, [("raw_iron", 1)], size=9)
            .set_inventory(1, 2, 2, [("coal", 1)], size=9)
            .set_inventory(3, 2, 2, [("cobblestone", 1)], size=9)
            .set_inventory(2, 1, 2, [("coal", 1)], size=9)
        )
        sim_f = self.engine.simulate(
            fc.to_dict(),
            ticks=6,
            inputs={"TOP": 1, "SIDE_COAL": 1, "SIDE_ROCK": 1, "BOT": 1},
            version="java_1_21_4",
        )
        invs_f = {tuple(inv["pos"]): inv for inv in sim_f["final_circuit"].get("inventories") or []}
        self.assertIn((2, 2, 2), invs_f)
        furnace_slots = {int(s["slot"]): s for s in invs_f[(2, 2, 2)].get("slots") or []}
        self.assertEqual(furnace_slots.get(0, {}).get("item"), "raw_iron")
        self.assertEqual(sum(int(s["count"]) for s in invs_f[(1, 2, 2)].get("slots") or []), 0)
        self.assertEqual(sum(int(s["count"]) for s in invs_f[(3, 2, 2)].get("slots") or []), 1)
        self.assertEqual(sum(int(s["count"]) for s in invs_f[(2, 1, 2)].get("slots") or []), 1)

        # 3. Normal Rail T-junction flips south_east (se) -> north_east (ne) when powered & pulses watching Observer
        rc = (
            CircuitBuilder("rail_t_junction", version="java_1_21_4")
            .floor(0, 0, 3, 3)
            .rail(1, 1, 0, kind="normal", axis="north_south")
            .rail(1, 1, 2, kind="normal", axis="north_south")
            .rail(2, 1, 1, kind="normal", axis="east_west")
            .rail(1, 1, 1, kind="normal", axis="se")
            .input_lever("SWITCH", 0, 1, 1)
            .observer(1, 2, 1, facing="down")
        )
        sim_rail_on = self.engine.simulate(
            rc.to_dict(),
            ticks=6,
            schedule=[{"tick": 1, "port": "SWITCH", "value": 1}],
            version="java_1_21_4",
        )
        rail_blk_on = _blocks_map(sim_rail_on["final_circuit"]["blocks"])[(1, 1, 1)]
        self.assertEqual(rail_blk_on.get("axis"), "north_east", rail_blk_on)
        self.assertTrue(rail_blk_on.get("powered"), rail_blk_on)
        self.assertTrue(
            any(ev.get("type") == "observer_pulse" and ev.get("pos") == [1, 2, 1] for ev in sim_rail_on["events"]),
            sim_rail_on["events"],
        )

        sim_rail_off = self.engine.simulate(
            rc.to_dict(),
            ticks=10,
            schedule=[
                {"tick": 1, "port": "SWITCH", "value": 1},
                {"tick": 5, "port": "SWITCH", "value": 0},
            ],
            version="java_1_21_4",
        )
        rail_blk_off = _blocks_map(sim_rail_off["final_circuit"]["blocks"])[(1, 1, 1)]
        self.assertEqual(rail_blk_off.get("axis"), "south_east", rail_blk_off)
        self.assertFalse(bool(rail_blk_off.get("powered")), rail_blk_off)

        # 4. Dust shape-only Observer detection (placing unpowered Lever next to unpowered Dust fires watching Observer)
        dc = (
            CircuitBuilder("dust_shape_observer", version="java_1_21_4")
            .floor(0, 0, 3, 0)
            .dust(1, 1, 0)
            .observer(1, 2, 0, facing="down")
            .output_port("OBS", 1, 2, 0)
        )
        tl_dust = self.engine.timeline_open(dc.to_dict(), version="java_1_21_4", keyframe_interval=4)
        tid_dust = int(tl_dust["timeline_id"])
        try:
            for _ in range(4):
                st = self.engine.timeline_step(tid_dust, 1)
                self.assertEqual(st["outputs"]["OBS"], 0, "No spurious Observer pulse before dust shape change")
            self.engine.timeline_edit_at(
                tid_dust,
                4,
                {"type": "set_block", "pos": [2, 1, 0], "block": {"type": "lever", "attached": "down", "powered": False}},
            )
            saw_obs_pulse = False
            for _ in range(6):
                st = self.engine.timeline_step(tid_dust, 1)
                dust_blk = _blocks_map(st["blocks"])[(1, 1, 0)]
                self.assertEqual(int(dust_blk.get("power") or 0), 0, "Dust must remain unpowered during shape-only pulse")
                if st["outputs"]["OBS"] == 1:
                    saw_obs_pulse = True
            self.assertTrue(saw_obs_pulse, "Observer MUST pulse when unpowered Lever redirects unpowered Dust shape!")
        finally:
            self.engine.timeline_close(tid_dust)

        # 5. timeline_step_delta on flying_machine_2way matches full timeline_state block diff across multiple ticks
        fm = self.engine.get_template("flying_machine_2way")
        tl_fm = self.engine.timeline_open(
            fm,
            version="java_1_21_4",
            keyframe_interval=8,
            actions=[{"gt": 0, "type": "set_input", "port": "LAUNCH", "value": 1}],
        )
        tid_fm = int(tl_fm["timeline_id"])
        try:
            bmap = _blocks_map(tl_fm["state"]["blocks"])
            total_deltas = 0
            for step_n in (1, 1, 1, 1, 2, 3, 4, 3):
                delta = self.engine.timeline_step_delta(tid_fm, step_n)
                for rpos in delta["removed_positions"]:
                    bmap.pop(tuple(rpos), None)
                for cb in delta["changed_blocks"]:
                    bmap[tuple(cb["pos"])] = cb
                total_deltas += len(delta["changed_blocks"]) + len(delta["removed_positions"])
                full_st = self.engine.timeline_state(tid_fm)
                self.assertEqual(delta["gt"], full_st["gt"])
                self.assertEqual(delta["outputs"], full_st["outputs"])
                self.assertEqual(bmap, _blocks_map(full_st["blocks"]), f"delta vs full state mismatch at GT {full_st['gt']}")
            self.assertGreater(total_deltas, 0)
        finally:
            self.engine.timeline_close(tid_fm)

    def test_28_wave7_mcp_viz_slice_explain_diff_and_sandbox(self) -> None:
        import base64
        import xml.etree.ElementTree as ET
        from rsforge.mc_assets import classify_shape
        from rsforge.visualizer import PHASE_META, render_isometric_svg, render_slice_ascii

        # 1. PHASE_META exact P0..P5 alignment with Rust engine & Studio
        self.assertEqual(PHASE_META[0][0], "P0 Input")
        self.assertEqual(PHASE_META[1][0], "P1 TileTick")
        self.assertEqual(PHASE_META[2][0], "P2 BlockEvent")
        self.assertEqual(PHASE_META[3][0], "P3 BlockEntity")
        self.assertEqual(PHASE_META[4][0], "P4 Physics")
        self.assertEqual(PHASE_META[5][0], "P5 Instant")

        # 2. Live QC-powered (#22d3ee) vs unpowered BUD-potential (#64748b) distinction in isometric SVG
        qc_bud_b = (
            CircuitBuilder("qc_vs_bud", version="java_1_21_4")
            .floor(0, 0, 5, 1)
            .sticky_piston(1, 1, 0, facing="east")
            .set(1, 3, 0, {"type": "redstone_block"})  # Live QC source 2 blocks above piston
            .sticky_piston(4, 1, 0, facing="east")
            .set(4, 3, 0, {"type": "dust", "power": 0})  # Unpowered BUD-potential 2 blocks above piston
        )
        svg_qc_bud = render_isometric_svg(qc_bud_b.to_dict(), qc_links=True)
        ET.fromstring(svg_qc_bud)
        self.assertIn('stroke="#22d3ee"', svg_qc_bud)
        self.assertIn('stroke="#64748b"', svg_qc_bud)
        self.assertIn("QC Live", svg_qc_bud)
        self.assertIn("BUD", svg_qc_bud)

        # 3. mc_assets.classify_shape dedicated Wave 7 shapes
        expected_shapes = {
            "beacon": "beacon",
            "nether_portal": "nether_portal",
            "end_portal": "end_portal",
            "decorated_pot": "decorated_pot",
            "scaffolding": "scaffolding",
            "dragon_egg": "egg",
            "turtle_egg": "egg",
            "sea_pickle": "egg",
            "sniffer_egg": "egg",
            "cocoa": "egg",
            "daylight_detector": "daylight_detector",
            "azalea": "azalea",
            "flowering_azalea": "azalea",
            "big_dripleaf": "big_dripleaf",
        }
        for bname, exp_shape in expected_shapes.items():
            self.assertEqual(classify_shape(bname, []), exp_shape, f"classify_shape({bname})")

        # 4. Direct render_slice_ascii check across x/y/z axes with waterlogged block
        wl_slice_c = (
            CircuitBuilder("slice_demo", version="java_1_21_4")
            .floor(0, 0, 2, 1)
            .set(0, 1, 0, {"type": "dust", "power": 9})
            .repeater(1, 1, 0, facing="east", delay=2)
            .trapdoor(2, 1, 0, waterlogged=True)
            .to_dict()
        )
        for ax in ("y", "x", "z"):
            sl = render_slice_ascii(wl_slice_c, axis=ax, show_state=True)
            self.assertEqual(sl["axis"], ax)
            self.assertIn("D9", sl["ascii"])
            self.assertIn("R2>", sl["ascii"])
            self.assertIn("~", sl["ascii"])
            self.assertIn("WL", sl["legend"])
            self.assertGreaterEqual(len(sl["cells"]), 3)

        # 5. Full MCP Server Wave 7 tests (visual delivery, 4 workflows, sandbox, catalog, legacy parity)
        srv = RedstoneMcpServer(mode="code")
        try:
            # 5a. Legacy rs_render_svg strips raw SVG text by default, keeps svg_bytes & image/svg+xml in content[1]
            srv.call_tool("rs_load_template", {"template": "xor_gate", "circuit_id": "w7_xor"})
            r_svg = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 101,
                    "method": "tools/call",
                    "params": {"name": "rs_render_svg", "arguments": {"circuit_id": "w7_xor"}},
                }
            )
            self.assertFalse(r_svg["result"]["isError"], r_svg)
            self.assertEqual(len(r_svg["result"]["content"]), 2)
            meta_json = json.loads(r_svg["result"]["content"][0]["text"])
            self.assertNotIn("svg", meta_json)
            self.assertTrue(meta_json["image_attached"])
            self.assertGreater(meta_json["svg_bytes"], 200)
            self.assertEqual(r_svg["result"]["content"][1]["type"], "image")
            self.assertEqual(r_svg["result"]["content"][1]["mimeType"], "image/svg+xml")
            ET.fromstring(base64.b64decode(r_svg["result"]["content"][1]["data"]).decode("utf-8"))

            # include_svg_text=True includes raw SVG in content[0] as opt-in
            r_svg_inc = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 102,
                    "method": "tools/call",
                    "params": {
                        "name": "rs_render_svg",
                        "arguments": {"circuit_id": "w7_xor", "include_svg_text": True},
                    },
                }
            )
            meta_inc = json.loads(r_svg_inc["result"]["content"][0]["text"])
            self.assertIn("svg", meta_inc)
            self.assertTrue(meta_inc["svg"].startswith("<svg"))

            # Legacy rs_timeline_waveform with svg=True also strips raw SVG text by default & attaches image
            r_wf = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 103,
                    "method": "tools/call",
                    "params": {
                        "name": "rs_timeline_waveform",
                        "arguments": {
                            "circuit_id": "w7_xor",
                            "ticks": 12,
                            "actions": [{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
                            "svg": True,
                        },
                    },
                }
            )
            self.assertFalse(r_wf["result"]["isError"], r_wf)
            wf_meta = json.loads(r_wf["result"]["content"][0]["text"])
            self.assertNotIn("svg", wf_meta)
            self.assertTrue(wf_meta["image_attached"])
            self.assertGreater(wf_meta["svg_bytes"], 200)
            self.assertEqual(r_wf["result"]["content"][1]["type"], "image")
            self.assertEqual(r_wf["result"]["content"][1]["mimeType"], "image/svg+xml")

            # 5b. Code Mode execute(): rs.viz.attach_svg, _mcp_image_svg auto-detection, copy.deepcopy, store.summary/clone, handle cleanup
            exec_viz = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 104,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "rs.store.clone('w7_xor', 'w7_xor_copy')\n"
                                "summ = rs.store.summary()\n"
                                "dup = deepcopy(rs.store['w7_xor_copy'])\n"
                                "dup['name'] = 'w7_xor_mod'\n"
                                "dup['blocks'].append({'pos': [9, 1, 9], 'type': 'glass'})\n"
                                "rs.store['w7_xor_mod'] = dup\n"
                                "diff_c = rs.sim.diff_circuits('w7_xor', 'w7_xor_mod')\n"
                                "svg1 = rs.viz.render_svg('w7_xor', attach=True)\n"
                                "raw_svg = rs.sim.render_svg('w7_xor')['svg']\n"
                                "sl = rs.viz.slice('w7_xor', axis='y', gt=12, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}])\n"
                                "# Intentionally leak a sim session handle so sandbox auto-cleanup closes it\n"
                                "_leaked = rs.sim.open('w7_xor')\n"
                                "result = {\n"
                                "    'store_count': summ['count'],\n"
                                "    'diff_added': diff_c['counts']['added'],\n"
                                "    'svg1_attached': svg1['image_attached'],\n"
                                "    'inline_img': {'_mcp_image_svg': raw_svg, 'title': 'Inline'},\n"
                                "    'ascii': sl['ascii'],\n"
                                "    'outputs': sl['outputs'],\n"
                                "}\n"
                            ),
                        },
                    },
                }
            )
            self.assertFalse(exec_viz["result"]["isError"], exec_viz)
            exec_content = exec_viz["result"]["content"]
            parsed_exec = json.loads(exec_content[0]["text"])
            self.assertTrue(parsed_exec["ok"], parsed_exec)
            self.assertEqual(parsed_exec["result"]["store_count"], 2)
            self.assertEqual(parsed_exec["result"]["diff_added"], 1)
            self.assertTrue(parsed_exec["result"]["svg1_attached"])
            self.assertTrue(parsed_exec["result"]["inline_img"]["image_attached"])
            self.assertNotIn("_mcp_image_svg", parsed_exec["result"]["inline_img"])
            self.assertEqual(parsed_exec["result"]["outputs"]["Y"], 1)
            self.assertIn("sim", parsed_exec.get("auto_closed_handles", {}))
            # Unwrapped ASCII text block + 2 MCP image/svg+xml blocks!
            text_blocks = [b for b in exec_content if b.get("type") == "text"]
            img_blocks = [b for b in exec_content if b.get("type") == "image"]
            self.assertGreaterEqual(len(text_blocks), 2)
            self.assertIn("=== Y=", text_blocks[1]["text"])
            self.assertEqual(len(img_blocks), 2)
            for ib in img_blocks:
                self.assertEqual(ib["mimeType"], "image/svg+xml")
                ET.fromstring(base64.b64decode(ib["data"]).decode("utf-8"))

            # 5c. Actionable f-string hint on blocked .format()
            exec_fmt = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 105,
                    "method": "tools/call",
                    "params": {"name": "execute", "arguments": {"code": "x = '{}'.format(1)"}},
                }
            )
            self.assertTrue(exec_fmt["result"]["isError"])
            self.assertIn("f-string", exec_fmt["result"]["structuredContent"]["error"])

            # 5d. rs.timeline.explain & legacy rs_explain_change (P0..P5 narrative + 3x3x3 neighborhood)
            ypos = list(srv.circuits["w7_xor"]["outputs"][0]["pos"])
            exp_legacy = srv.call_tool(
                "rs_explain_change",
                {
                    "circuit_id": "w7_xor",
                    "pos": ypos,
                    "actions": [{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
                    "version": "java_1_21_4",
                },
            )
            self.assertTrue(exp_legacy["auto_detected_gt"])
            self.assertGreater(exp_legacy["gt"], 0, exp_legacy)
            self.assertTrue(exp_legacy["changed"], exp_legacy)
            self.assertIn("GT ", exp_legacy["explanation"])
            self.assertGreater(len(exp_legacy["neighborhood_after"]), 0)
            self.assertGreater(len(exp_legacy["neighborhood_changes"]), 0)

            # 5e. rs.verify.diff_versions & legacy rs_diff_versions (Java vs Bedrock divergence on sticky_piston_tff)
            srv.call_tool("rs_load_template", {"template": "sticky_piston_tff", "circuit_id": "w7_tff"})
            diff_v = srv.call_tool(
                "rs_diff_versions",
                {
                    "circuit_id": "w7_tff",
                    "versions": ["java_1_21_4", "bedrock_1_21"],
                    "ticks": 24,
                    "actions": [
                        {"gt": 1, "type": "set_input", "port": "PULSE", "value": 1},
                        {"gt": 3, "type": "set_input", "port": "PULSE", "value": 0},
                    ],
                },
            )
            self.assertEqual(diff_v["baseline"], "java_1_21_4")
            self.assertFalse(diff_v["all_identical"], diff_v)
            br_diff = diff_v["diffs"][0]
            self.assertEqual(br_diff["version"], "bedrock_1_21")
            self.assertIsNotNone(br_diff["first_diff_gt"], br_diff)
            self.assertGreater(len(br_diff["divergent_rule_flags"]), 0, br_diff)

            # 5f. Legacy rs_diff_circuits & rs_slice_view
            dc_res = srv.call_tool("rs_diff_circuits", {"circuit_a": "w7_xor", "circuit_b": "w7_xor_mod"})
            self.assertFalse(dc_res["identical"])
            self.assertEqual(dc_res["counts"]["added"], 1)
            sv_res = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 106,
                    "method": "tools/call",
                    "params": {"name": "rs_slice_view", "arguments": {"circuit_id": "w7_xor", "axis": "z"}},
                }
            )
            self.assertFalse(sv_res["result"]["isError"], sv_res)
            self.assertEqual(len(sv_res["result"]["content"]), 2)
            self.assertIn("=== Z=", sv_res["result"]["content"][1]["text"])

            # 5g. Aliases in describe(), dynamic template count, and debug_subtick prompt
            for alias, canonical in (
                ("opt", "optimize"),
                ("verify.bedrock", "verify.bedrock_determinism"),
                ("mc.verify", "mc.verify_ground_truth"),
            ):
                desc = srv.call_tool("describe", {"name": alias})
                self.assertEqual(desc.get("alias_of"), canonical, desc)
            for method_name in ("sim.decompile", "viz.slice", "timeline.explain", "verify.diff_versions", "sim.diff_circuits"):
                desc_m = srv.call_tool("describe", {"name": method_name})
                self.assertEqual(desc_m["name"], method_name)
            actual_tpl_cnt = len(self.engine.list_templates())
            rt_list = srv.list_resource_templates()
            self.assertIn(str(actual_tpl_cnt), rt_list[0]["description"])
            prompts = srv.list_prompts()
            self.assertIn("debug_subtick", [p["name"] for p in prompts])
            dbg_prompt = srv.get_prompt("debug_subtick", {"template": "zero_tick_update_order"})
            self.assertIn("P0..P5", dbg_prompt["messages"][0]["content"]["text"])

            # 5h. Legacy version parameter propagation across rs_verify_* / rs_causal_backtrace / rs_hill_climb
            sat_v = srv.call_tool(
                "rs_verify_symbolic_sat",
                {"circuit_id": "w7_xor", "spec": "Y = A ^ B", "version": "java_1_21_4"},
            )
            self.assertTrue(sat_v["verified"], sat_v)
            haz_v = srv.call_tool(
                "rs_verify_hazards",
                {"circuit_id": "w7_xor", "version": "java_1_21_4"},
            )
            self.assertIn("glitch_free", haz_v)
            tff_fsm = {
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
            }
            fsm_java = srv.call_tool(
                "rs_verify_fsm",
                {"circuit_id": "w7_tff", "fsm": tff_fsm, "version": "java_1_21_4"},
            )
            self.assertTrue(fsm_java["verified"], fsm_java)
            fsm_br = srv.call_tool(
                "rs_verify_fsm",
                {"circuit_id": "w7_tff", "fsm": tff_fsm, "version": "bedrock_1_21"},
            )
            self.assertFalse(fsm_br["verified"], fsm_br)
            phys_v = srv.call_tool(
                "rs_verify_physics",
                {
                    "circuit_id": "w7_xor",
                    "assertions": [],
                    "total_ticks": 6,
                    "version": "java_1_21_4",
                },
            )
            self.assertIn("verified", phys_v)
            tile_v = srv.call_tool(
                "rs_verify_tileable",
                {"circuit_id": "w7_xor", "stride": [0, 0, 10], "version": "java_1_21_4"},
            )
            self.assertIn("tileable", tile_v)
            tmp_v = srv.call_tool(
                "rs_verify_temporal",
                {
                    "circuit_id": "w7_xor",
                    "schedule": [{"tick": 0, "port": "A", "value": 1}],
                    "total_ticks": 16,
                    "properties": [{"type": "no_burnout", "name": "safe"}],
                    "version": "java_1_21_4",
                },
            )
            self.assertTrue(tmp_v["verified"], tmp_v)
            cb_v = srv.call_tool(
                "rs_causal_backtrace",
                {
                    "circuit_id": "w7_xor",
                    "pos": ypos,
                    "gt": 14,
                    "actions": [{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
                    "max_depth": 6,
                    "version": "java_1_21_4",
                },
            )
            self.assertIn("edges", cb_v)
            hc_v = srv.call_tool(
                "rs_hill_climb",
                {
                    "circuit_id": "w7_xor",
                    "save_as": "w7_xor_hc",
                    "spec": "Y = A ^ B",
                    "steps": 15,
                    "restarts": 1,
                    "version": "java_1_21_4",
                    "versions": ["java_1_21_4"],
                    "editable_bounds": {"min": [0, 0, 0], "max": [10, 5, 10]},
                },
            )
            self.assertEqual(hc_v["saved_as"], "w7_xor_hc")
        finally:
            srv.engine.close()

    def test_29_wave8_schematics_mcp_cli_and_viz_bundle(self) -> None:
        import base64
        import contextlib
        import io
        import xml.etree.ElementTree as ET
        from rsforge import cli as rs_cli
        from rsforge.mcp_server import LEGACY_TOOLS, _entity_state_sig, _inventory_state_sig
        from rsforge.schematics import (
            from_minecraft_blockstate,
            load_any_schematic,
            load_litematic,
            load_structure_nbt,
            save_litematic,
            save_structure_nbt,
        )
        from rsforge.visualizer import render_isometric_svg

        # 1. Lossless blockstate parsing (distinct containers, rail shapes, props, waterlogged flag)
        tc = from_minecraft_blockstate("minecraft:trapped_chest", {"facing": "east", "type": "left", "waterlogged": "true"})
        self.assertIsNotNone(tc)
        self.assertEqual(tc["kind"], "trapped_chest")
        self.assertEqual(tc["_mc_id"], "trapped_chest")
        self.assertEqual(tc["props"], {"facing": "east", "type": "left"})
        self.assertTrue(tc["waterlogged"])

        bf = from_minecraft_blockstate("minecraft:blast_furnace", {"facing": "south", "lit": "true"})
        sm = from_minecraft_blockstate("minecraft:smoker", {"facing": "west", "lit": "false"})
        self.assertEqual(bf["_mc_id"], "blast_furnace")
        self.assertEqual(sm["_mc_id"], "smoker")
        self.assertEqual(bf["props"]["lit"], "true")

        rsh = from_minecraft_blockstate("minecraft:red_shulker_box", {"facing": "north"})
        csh = from_minecraft_blockstate("minecraft:cyan_shulker_box", {"facing": "up"})
        self.assertEqual(rsh["color"], "red")
        self.assertEqual(rsh["_mc_id"], "red_shulker_box")
        self.assertEqual(csh["color"], "cyan")
        self.assertEqual(csh["_mc_id"], "cyan_shulker_box")

        rail_asc = from_minecraft_blockstate("minecraft:powered_rail", {"shape": "ascending_north", "powered": "true", "waterlogged": "true"})
        rail_cur = from_minecraft_blockstate("minecraft:rail", {"shape": "south_east"})
        self.assertEqual(rail_asc["axis"], "ascending_north")
        self.assertTrue(rail_asc["waterlogged"])
        self.assertEqual(rail_cur["axis"], "south_east")
        self.assertEqual(rail_cur["kind"], "normal")

        td_wl = from_minecraft_blockstate("minecraft:oak_trapdoor", {"facing": "west", "half": "top", "open": "true", "waterlogged": "true"})
        self.assertEqual(td_wl["_mc_id"], "oak_trapdoor")
        self.assertEqual(td_wl["props"]["half"], "top")
        self.assertTrue(td_wl["open"])
        self.assertTrue(td_wl["waterlogged"])

        # 2. Lossless .litematic and vanilla .nbt roundtrip (waterlogged, distinct blocks, inventories, entities)
        rich_circuit: dict = {
            "name": "wave8_lossless",
            "version": "java_1_21_4",
            "blocks": [
                {"pos": [0, 0, 0], "type": "smooth_stone"},
                {"pos": [1, 0, 0], "type": "smooth_stone"},
                {"pos": [2, 0, 0], "type": "smooth_stone"},
                {"pos": [3, 0, 0], "type": "smooth_stone"},
                {"pos": [4, 0, 0], "type": "smooth_stone"},
                {"pos": [0, 1, 0], "type": "container", "kind": "trapped_chest", "_mc_id": "trapped_chest", "signal": 0, "props": {"facing": "east", "type": "single"}},
                {"pos": [1, 1, 0], "type": "container", "kind": "furnace", "_mc_id": "blast_furnace", "signal": 0, "props": {"facing": "south", "lit": "true"}},
                {"pos": [2, 1, 0], "type": "container", "kind": "furnace", "_mc_id": "smoker", "signal": 0, "props": {"facing": "west", "lit": "false"}},
                {"pos": [3, 1, 0], "type": "container", "kind": "shulker_box", "color": "red", "_mc_id": "red_shulker_box", "signal": 0, "props": {"facing": "north"}},
                {"pos": [4, 1, 0], "type": "trapdoor", "open": True, "_mc_id": "oak_trapdoor", "props": {"facing": "west", "half": "top"}},
                {"pos": [0, 1, 1], "type": "rail", "kind": "powered", "axis": "ascending_north", "powered": True},
                {"pos": [1, 1, 1], "type": "rail", "kind": "normal", "axis": "south_east", "powered": False},
            ],
            "waterlogged": [[0, 1, 0], [4, 1, 0], [0, 1, 1]],
            "inventories": [
                {"pos": [0, 1, 0], "size": 27, "slots": [{"slot": 0, "item": "diamond", "count": 7, "max_stack": 64}]},
                {"pos": [3, 1, 0], "size": 27, "is_shulker": True, "slots": [{"slot": 2, "item": "emerald", "count": 3, "max_stack": 64}]},
            ],
            "entities": [
                {"type": "hopper_minecart", "pos": [1.5, 1.1, 1.5], "vel": [0.2, 0.0, 0.0], "axis": "east_west", "items": [{"item": "iron_ingot", "count": 5}]},
                {"type": "item", "pos": [2.5, 2.2, 0.5], "vel": [0.0, -0.04, 0.0], "item": "diamond", "count": 4},
                {"type": "item_frame", "pos": [3.5, 2.5, 0.5], "vel": [0.0, 0.0, 0.0], "facing": "north", "has_item": True, "rotation": 3, "item": "arrow"},
                {"type": "armor_stand", "pos": [4.5, 2.0, 0.5], "vel": [0.0, 0.0, 0.0], "rotation": [90.0, 0.0]},
                {"type": "mob", "mob": "sheep", "pos": [0.5, 2.0, 1.5], "vel": [0.0, 0.0, 0.0], "health": 8.0},
            ],
            "inputs": [],
            "outputs": [],
        }
        with tempfile.TemporaryDirectory() as td:
            lite_p = Path(td) / "wave8.litematic"
            nbt_p = Path(td) / "wave8.nbt"
            save_litematic(rich_circuit, lite_p)
            save_structure_nbt(rich_circuit, nbt_p)

            for label, reloaded in (
                ("litematic", load_litematic(lite_p)),
                ("nbt", load_structure_nbt(nbt_p)),
                ("auto_nbt", load_any_schematic(nbt_p)),
            ):
                bmap = {tuple(b["pos"]): b for b in reloaded["blocks"]}
                self.assertEqual(bmap[(0, 1, 0)]["kind"], "trapped_chest", label)
                self.assertEqual(bmap[(1, 1, 0)]["_mc_id"], "blast_furnace", label)
                self.assertEqual(bmap[(2, 1, 0)]["_mc_id"], "smoker", label)
                self.assertEqual(bmap[(3, 1, 0)]["color"], "red", label)
                self.assertEqual(bmap[(4, 1, 0)]["_mc_id"], "oak_trapdoor", label)
                self.assertEqual(bmap[(4, 1, 0)]["props"]["half"], "top", label)
                self.assertEqual(bmap[(0, 1, 1)]["axis"], "ascending_north", label)
                self.assertEqual(bmap[(1, 1, 1)]["axis"], "south_east", label)
                self.assertEqual(reloaded.get("waterlogged"), [[0, 1, 0], [0, 1, 1], [4, 1, 0]], label)
                self.assertEqual(len(reloaded.get("inventories", [])), 2, label)
                self.assertEqual(len(reloaded.get("entities", [])), 5, label)
                ent_by_t = {e["type"]: e for e in reloaded["entities"]}
                self.assertEqual(ent_by_t["item"]["item"], "diamond", label)
                self.assertEqual(ent_by_t["item"]["count"], 4, label)
                self.assertEqual(ent_by_t["item_frame"]["rotation"], 3, label)
                self.assertEqual(ent_by_t["hopper_minecart"]["items"][0]["count"], 5, label)
                self.assertEqual(ent_by_t["mob"]["mob"], "sheep", label)
                # Ensure reloaded circuit simulates cleanly in Rust engine
                sim_r = self.engine.simulate(reloaded, ticks=2, version="java_1_21_4")
                self.assertIn("outputs", sim_r)

        # 3. Visualizer: directional chevrons, B36 styling, ortho projections & light_overlay
        dir_b = (
            CircuitBuilder("dir_b36_demo", version="java_1_21_4")
            .floor(0, 0, 5, 1)
            .piston(0, 1, 0, facing="east")
            .observer(1, 1, 0, facing="west")
            .hopper(2, 1, 0, facing="down")
            .repeater(3, 1, 0, facing="east", delay=2)
            .comparator(4, 1, 0, facing="north")
            .set(5, 1, 0, {"type": "moving_piston", "facing": "east"})
            .to_dict()
        )
        for proj in ("iso", "top", "front", "side"):
            svg_p = render_isometric_svg(dir_b, projection=proj)
            ET.fromstring(svg_p)
            self.assertIn('class="dir', svg_p, proj)
            self.assertIn('class="b36"', svg_p, proj)
            self.assertIn(">B36<", svg_p, proj)

        creeper = self.engine.get_template("creeper_trapdoor_farm")
        wl_rep = self.engine.analyze_world_logic(creeper, version="java_1_21_4")
        svg_light = render_isometric_svg(creeper, light_overlay=wl_rep)
        ET.fromstring(svg_light)
        self.assertIn(">Spawn<", svg_light)

        # 4. Canonical entity & inventory signature helpers
        self.assertNotEqual(
            _entity_state_sig([{"type": "minecart", "pos": [1.0, 1.0, 0.5]}]),
            _entity_state_sig([{"type": "minecart", "pos": [3.5, 1.0, 0.5]}]),
        )
        self.assertNotEqual(
            _inventory_state_sig([{"pos": [0, 1, 0], "slots": [{"slot": 0, "item": "diamond", "count": 2}]}]),
            _inventory_state_sig([{"pos": [0, 1, 0], "slots": [{"slot": 0, "item": "diamond", "count": 3}]}]),
        )

        # 5. MCP Wave 8 features: fast binary-search diff_versions, inspect_bundle, error recovery hints, LEGACY annotations, fmt='nbt'
        srv = RedstoneMcpServer(mode="code", engine=self.engine)
        try:
            # 5a. Fast diff_versions: 0 extra seeks when identical, <= ceil(log2(ticks)) when divergent!
            xor = self.engine.get_template("xor_gate")
            dv_same = srv._rs_api.verify.diff_versions(xor, versions=["java_1_21_4", "java_26_1"], ticks=40)
            self.assertTrue(dv_same["all_identical"], dv_same)
            self.assertEqual(dv_same["rpc_seeks"], 2, dv_same)  # exactly 1 endpoint seek per version!

            tff = self.engine.get_template("sticky_piston_tff")
            dv_diff = srv._rs_api.verify.diff_versions(
                tff,
                versions=["java_1_21_4", "bedrock_1_21"],
                ticks=40,
                actions=[
                    {"gt": 1, "type": "set_input", "port": "PULSE", "value": 1},
                    {"gt": 3, "type": "set_input", "port": "PULSE", "value": 0},
                ],
            )
            self.assertFalse(dv_diff["all_identical"], dv_diff)
            self.assertIsNotNone(dv_diff["diffs"][0]["first_diff_gt"])
            # Endpoint (2 seeks) + binary search on 40 ticks (<= 6 iterations * 2 = 12 seeks) << 80 sequential steps
            self.assertLessEqual(dv_diff["rpc_seeks"], 16, dv_diff)

            # Entity position divergence with EQUAL entity_count (Minecart Improvements in java_1_21_exp vs java_1_21_4)
            mc_track = (
                CircuitBuilder("mc_speed_diff", version="java_1_21_4")
                .floor(0, 0, 12, 0)
                .set(0, 1, 0, {"type": "redstone_block"})
                .minecart("minecart", (1.5, 1.05, 0.5), vel=(0.25, 0.0, 0.0), axis="east_west")
            )
            for rx in range(1, 13):
                mc_track.rail(rx, 1, 0, kind="powered", axis="east_west")
            dv_ent = srv._rs_api.verify.diff_versions(
                mc_track.to_dict(),
                versions=["java_1_21_4", "java_1_21_exp"],
                ticks=20,
            )
            self.assertFalse(dv_ent["all_identical"], dv_ent)
            self.assertEqual(dv_ent["diffs"][0]["final_entity_count_delta"], 0)
            self.assertTrue(bool(dv_ent["diffs"][0]["entity_state_deltas"]), dv_ent["diffs"][0])

            # 5b. rs.viz.inspect_bundle (2x2 contact sheet SVG + multi-axis slices + light_overlay) + slice version inheritance
            srv.circuits["w8_farm"] = creeper
            srv.circuits["w8_ca"] = self.engine.get_template("copper_age_wind_shelf_sorter")
            bundle_exec = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 201,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "sl_ca = rs.viz.slice('w8_ca', axis='y')\n"
                                "bun = rs.viz.inspect_bundle('w8_farm', light_overlay=True, attach=True)\n"
                                "result = {'ca_ver': sl_ca['version'], 'bundle': bun}\n"
                            )
                        },
                    },
                }
            )
            self.assertFalse(bundle_exec["result"]["isError"], bundle_exec)
            b_res = bundle_exec["result"]["structuredContent"]["result"]
            self.assertEqual(b_res["ca_ver"], "java_26_1")  # inherited circuit['version']!
            self.assertTrue(b_res["bundle"]["image_attached"])
            self.assertIn("y", b_res["bundle"]["slices"])
            self.assertIn("x", b_res["bundle"]["slices"])
            self.assertGreaterEqual(b_res["bundle"]["world_summary"]["creeper_only_cells"], 1)
            img_blocks = [b for b in bundle_exec["result"]["content"] if b.get("type") == "image"]
            self.assertEqual(len(img_blocks), 1)
            sheet_svg = base64.b64decode(img_blocks[0]["data"]).decode("utf-8")
            ET.fromstring(sheet_svg)
            self.assertEqual(sheet_svg.count("<svg x="), 4)  # 2x2 contact sheet!
            text_blocks = [b for b in bundle_exec["result"]["content"] if b.get("type") == "text"]
            self.assertGreaterEqual(len(text_blocks), 2)
            self.assertIn("=== Y=", text_blocks[1]["text"])

            # 5c. Structured error recovery hints (AttributeError, TypeError, unknown circuit_id)
            err_attr = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 202,
                    "method": "tools/call",
                    "params": {"name": "execute", "arguments": {"code": "x = 1\nrs.verify.diff_vers('w8_farm')"}},
                }
            )
            self.assertTrue(err_attr["result"]["isError"])
            sc_attr = err_attr["result"]["structuredContent"]
            self.assertEqual(sc_attr["line"], 2)
            self.assertIn("verify.diff_versions", sc_attr["suggestions"])
            self.assertIn("rs.verify.diff_versions", sc_attr["hint"])

            err_type = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 203,
                    "method": "tools/call",
                    "params": {"name": "execute", "arguments": {"code": "rs.verify.diff_versions(bad_arg=1)"}},
                }
            )
            self.assertTrue(err_type["result"]["isError"])
            sc_type = err_type["result"]["structuredContent"]
            self.assertEqual(sc_type["line"], 1)
            self.assertIn("diff_versions", sc_type["hint"])

            err_cid = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 204,
                    "method": "tools/call",
                    "params": {"name": "execute", "arguments": {"code": "rs.sim.run('xor_gate')"}},
                }
            )
            self.assertTrue(err_cid["result"]["isError"])
            sc_cid = err_cid["result"]["structuredContent"]
            self.assertIn("rs.templates.get('xor_gate')", sc_cid["hint"])

            # Legacy tool structured error hint
            err_leg = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 205,
                    "method": "tools/call",
                    "params": {"name": "rs_simulate", "arguments": {"circuit_id": "xor_gate"}},
                }
            )
            self.assertTrue(err_leg["result"]["isError"])
            self.assertIn("Hint:", err_leg["result"]["content"][0]["text"])
            self.assertIn("rs.templates.get('xor_gate')", err_leg["result"]["structuredContent"]["hint"])

            # 5d. rs.io.export('nbt')
            with tempfile.TemporaryDirectory() as td:
                exp_nbt = srv._rs_api.io.export("w8_farm", "nbt", str(Path(td) / "farm.nbt"))
                self.assertEqual(exp_nbt["format"], "nbt")
                self.assertGreater(exp_nbt["bytes"], 100)
                self.assertEqual(len(load_structure_nbt(exp_nbt["exported"])["blocks"]), len(creeper["blocks"]))

            # 5e. LEGACY_TOOLS MCP annotations & concise descriptions
            self.assertGreater(len(LEGACY_TOOLS), 25)
            by_name = {t["name"]: t for t in LEGACY_TOOLS}
            for t in LEGACY_TOOLS:
                ann = t.get("annotations")
                self.assertIsInstance(ann, dict, f"Missing annotations on {t['name']}")
                for k in ("readOnlyHint", "destructiveHint", "idempotentHint"):
                    self.assertIsInstance(ann.get(k), bool, f"{t['name']}.annotations.{k}")
            self.assertTrue(by_name["rs_simulate"]["annotations"]["readOnlyHint"])
            self.assertTrue(by_name["rs_mc_deploy"]["annotations"]["destructiveHint"])
            self.assertLess(len(by_name["rs_spawn_entity"]["description"]), 260)
        finally:
            srv.close()

        # 6. CLI Wave 8 subcommands: simulate, diff-versions, slice, waveform, render-svg, explain, trials, climb --include-circuit --out-nbt --out-svg
        def _run_cli(argv: list[str]) -> str:
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rs_cli.main(argv)
            return buf.getvalue()

        with tempfile.TemporaryDirectory() as td:
            sim_nbt = str(Path(td) / "sim.nbt")
            sim_svg = str(Path(td) / "sim.svg")
            sim_out = json.loads(
                _run_cli(["simulate", "xor_gate", "--ticks", "12", "--input", "A=1", "--out-nbt", sim_nbt, "--out-svg", sim_svg, "--json"])
            )
            self.assertEqual(sim_out["outputs"]["Y"], 1)
            self.assertTrue(Path(sim_nbt).exists() and Path(sim_svg).exists())

            dv_cli = json.loads(_run_cli(["diff-versions", "xor_gate", "--versions", "java_1_21_4,java_26_1", "--ticks", "12", "--json"]))
            self.assertTrue(dv_cli["all_identical"])

            sl_cli = _run_cli(["slice", "xor_gate", "--axis", "y"])
            self.assertIn("=== Y=", sl_cli)

            wf_svg = str(Path(td) / "wf.svg")
            wf_cli = json.loads(_run_cli(["waveform", "xor_gate", "--ticks", "10", "--out-svg", wf_svg, "--json"]))
            self.assertEqual(wf_cli["ticks"], 10)
            self.assertTrue(Path(wf_svg).exists())

            rsvg_p = str(Path(td) / "bundle.svg")
            rsvg_cli = json.loads(_run_cli(["render-svg", "xor_gate", "--bundle", "--out-svg", rsvg_p, "--json"]))
            self.assertTrue(Path(rsvg_p).exists())
            self.assertGreater(rsvg_cli["svg_bytes"], 500)

            ypos = self.engine.get_template("xor_gate")["outputs"][0]["pos"]
            exp_cli = json.loads(
                _run_cli([
                    "explain", "xor_gate",
                    "--pos", str(ypos[0]), str(ypos[1]), str(ypos[2]),
                    "--actions", json.dumps([{"gt": 0, "type": "set_input", "port": "A", "value": 1}]),
                    "--json",
                ])
            )
            self.assertTrue(exp_cli["changed"])

            tr_cli = json.loads(
                _run_cli([
                    "trials", "xor_gate",
                    "--trials", json.dumps({
                        "name": "cli_t",
                        "total_ticks": 16,
                        "actions": [{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
                        "assertions": [{"at_gt": 16, "type": "output_equals", "port": "Y", "expected": 1}],
                    }),
                    "--seeds", "0,1",
                    "--json",
                ])
            )
            self.assertEqual(tr_cli["total"], 2)
            self.assertEqual(tr_cli["failed"], 0)

            cl_nbt = str(Path(td) / "climb.nbt")
            cl_svg = str(Path(td) / "climb.svg")
            cl_cli = json.loads(
                _run_cli([
                    "climb", "xor_gate", "--spec", "Y = A ^ B",
                    "--steps", "10", "--restarts", "1",
                    "--json", "--include-circuit",
                    "--out-nbt", cl_nbt, "--out-svg", cl_svg,
                ])
            )
            self.assertIn("best_circuit", cl_cli)
            self.assertTrue(Path(cl_nbt).exists() and Path(cl_svg).exists())

    def test_30_wave9_lossless_schem_circuit_ns_dsl_and_cli(self) -> None:
        import contextlib
        import io
        from rsforge import cli as rs_cli
        from rsforge.export import export_mcfunction, export_sponge_schem, to_minecraft_blockstate
        from rsforge.schematics import (
            _tile_entity_id_for_block,
            from_minecraft_blockstate,
            inspect_schematic,
            load_litematic,
            load_schem,
            load_structure_nbt,
            read_nbt_bytes,
            save_litematic,
            save_structure_nbt,
        )
        from rsforge.visualizer import render_slice_ascii

        # 1. _tile_entity_id_for_block: all 17 shulker box variants -> minecraft:shulker_box + all direct-typed containers
        shulker_colors = [
            "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
            "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
        ]
        self.assertEqual(_tile_entity_id_for_block({"type": "shulker_box"}), "minecraft:shulker_box")
        self.assertEqual(_tile_entity_id_for_block({"type": "container", "kind": "shulker_box"}), "minecraft:shulker_box")
        for col in shulker_colors:
            self.assertEqual(
                _tile_entity_id_for_block({"type": f"{col}_shulker_box"}),
                "minecraft:shulker_box",
                col,
            )
            self.assertEqual(
                _tile_entity_id_for_block({"type": "container", "kind": "shulker_box", "color": col, "_mc_id": f"{col}_shulker_box"}),
                "minecraft:shulker_box",
                col,
            )

        direct_te_cases = {
            "chest": "minecraft:chest",
            "trapped_chest": "minecraft:trapped_chest",
            "furnace": "minecraft:furnace",
            "blast_furnace": "minecraft:blast_furnace",
            "smoker": "minecraft:smoker",
            "crafter": "minecraft:crafter",
            "shulker_box": "minecraft:shulker_box",
            "shelf": "minecraft:shelf",
            "copper_chest": "minecraft:copper_chest",
            "hopper": "minecraft:hopper",
            "dropper": "minecraft:dropper",
            "dispenser": "minecraft:dispenser",
            "barrel": "minecraft:barrel",
            "lectern": "minecraft:lectern",
            "chiseled_bookshelf": "minecraft:chiseled_bookshelf",
            "jukebox": "minecraft:jukebox",
            "decorated_pot": "minecraft:decorated_pot",
            "beehive": "minecraft:beehive",
            "bee_nest": "minecraft:beehive",
            "brewing_stand": "minecraft:brewing_stand",
        }
        for btype, expected_te in direct_te_cases.items():
            self.assertEqual(_tile_entity_id_for_block({"type": btype}), expected_te, btype)

        # 2. Blockstate fidelity fixes: lava_cauldron, powder_snow_cauldron, floor/ceiling lever & button facing
        lc = from_minecraft_blockstate("minecraft:lava_cauldron", {})
        psc = from_minecraft_blockstate("minecraft:powder_snow_cauldron", {"level": "2"})
        self.assertIsNotNone(lc)
        self.assertEqual(lc["signal"], 3)
        self.assertEqual(lc["_mc_id"], "lava_cauldron")
        self.assertEqual(to_minecraft_blockstate(lc), "minecraft:lava_cauldron")
        self.assertEqual(to_minecraft_blockstate({"type": "lava_cauldron"}), "minecraft:lava_cauldron")
        self.assertIsNotNone(psc)
        self.assertEqual(psc["signal"], 2)
        self.assertEqual(psc["_mc_id"], "powder_snow_cauldron")
        self.assertEqual(to_minecraft_blockstate(psc), "minecraft:powder_snow_cauldron[level=2]")
        self.assertEqual(to_minecraft_blockstate({"type": "powder_snow_cauldron", "level": 3}), "minecraft:powder_snow_cauldron[level=3]")

        lev_floor = from_minecraft_blockstate("minecraft:lever", {"face": "floor", "facing": "east", "powered": "true"})
        btn_ceil = from_minecraft_blockstate("minecraft:oak_button", {"face": "ceiling", "facing": "south", "powered": "false"})
        self.assertEqual(to_minecraft_blockstate(lev_floor), "minecraft:lever[face=floor,facing=east,powered=true]")
        self.assertEqual(to_minecraft_blockstate(btn_ceil), "minecraft:oak_button[face=ceiling,facing=south,powered=false]")

        # 3. Lossless round-trip across .schem v2, .schem v3, .litematic & .nbt
        #    (dyed Shulker Box TE id=="minecraft:shulker_box", Lectern signal=11 Book/Page,
        #     Crafter disabled_slots, direct-typed blast_furnace/trapped_chest, shorthand items, Entities)
        w9_circuit: dict = {
            "name": "wave9_lossless",
            "version": "java_1_21_4",
            "blocks": [
                {"pos": [0, 0, 0], "type": "smooth_stone"},
                {"pos": [1, 0, 0], "type": "smooth_stone"},
                {"pos": [2, 0, 0], "type": "smooth_stone"},
                {"pos": [3, 0, 0], "type": "smooth_stone"},
                {"pos": [4, 0, 0], "type": "smooth_stone"},
                {"pos": [5, 0, 0], "type": "smooth_stone"},
                {"pos": [6, 0, 0], "type": "smooth_stone"},
                {"pos": [7, 0, 0], "type": "smooth_stone"},
                {"pos": [0, 1, 0], "type": "container", "kind": "shulker_box", "color": "red", "_mc_id": "red_shulker_box", "signal": 0, "props": {"facing": "up"}},
                {"pos": [1, 1, 0], "type": "container", "kind": "lectern", "signal": 11, "props": {"facing": "east", "has_book": "true", "powered": "false"}},
                {"pos": [2, 1, 0], "type": "container", "kind": "crafter", "signal": 0, "locked_slots": [0, 2, 8], "props": {"orientation": "north_up", "triggered": "false"}},
                {"pos": [3, 1, 0], "type": "blast_furnace", "props": {"facing": "south", "lit": "true"}},
                {"pos": [4, 1, 0], "type": "trapped_chest", "props": {"facing": "west", "type": "single"}},
                {"pos": [5, 1, 0], "type": "hopper", "facing": "down", "items": 17},
                {"pos": [6, 1, 0], "type": "lava_cauldron"},
                {"pos": [7, 1, 0], "type": "powder_snow_cauldron", "level": 2},
            ],
            "inventories": [
                {"pos": [0, 1, 0], "size": 27, "is_shulker": True, "slots": [{"slot": 0, "item": "diamond", "count": 9, "max_stack": 64}]},
                {"pos": [2, 1, 0], "size": 9, "locked_slots": (1 << 0) | (1 << 2) | (1 << 8), "slots": [{"slot": 1, "item": "iron_ingot", "count": 3, "max_stack": 64}]},
                {"pos": [3, 1, 0], "size": 3, "slots": [{"slot": 0, "item": "raw_iron", "count": 12, "max_stack": 64}]},
                {"pos": [4, 1, 0], "size": 27, "slots": [{"slot": 0, "item": "emerald", "count": 5, "max_stack": 64}]},
            ],
            "entities": [
                {"type": "hopper_minecart", "pos": [1.5, 2.1, 0.5], "vel": [0.15, 0.0, 0.0], "axis": "east_west", "items": [{"item": "gold_ingot", "count": 6}]},
                {"type": "item", "pos": [3.5, 2.2, 0.5], "vel": [0.0, -0.04, 0.0], "item": "redstone", "count": 8},
            ],
            "inputs": [],
            "outputs": [],
        }

        with tempfile.TemporaryDirectory() as td:
            schem2_p = Path(td) / "w9_v2.schem"
            schem3_p = Path(td) / "w9_v3.schem"
            lite_p = Path(td) / "w9.litematic"
            nbt_p = Path(td) / "w9.nbt"
            json_p = Path(td) / "w9.json"
            export_sponge_schem(w9_circuit, schem2_p, version=2)
            export_sponge_schem(w9_circuit, schem3_p, version=3)
            save_litematic(w9_circuit, lite_p)
            save_structure_nbt(w9_circuit, nbt_p)
            json_p.write_text(json.dumps(w9_circuit), encoding="utf-8")

            # Verify raw NBT DataVersion=4189 & exact BlockEntity IDs in Sponge v2 & v3
            _, raw_v2 = read_nbt_bytes(schem2_p.read_bytes())
            self.assertEqual(raw_v2["Version"], 2)
            self.assertEqual(raw_v2["DataVersion"], 4189)
            be_v2_by_pos = {tuple(be["Pos"]): be for be in raw_v2["BlockEntities"]}
            self.assertEqual(be_v2_by_pos[(0, 1, 0)]["Id"], "minecraft:shulker_box")
            self.assertEqual(be_v2_by_pos[(0, 1, 0)]["id"], "minecraft:shulker_box")
            self.assertEqual(be_v2_by_pos[(1, 1, 0)]["Id"], "minecraft:lectern")
            self.assertEqual(be_v2_by_pos[(1, 1, 0)]["Page"], 10)
            self.assertIn("Book", be_v2_by_pos[(1, 1, 0)])
            self.assertEqual(be_v2_by_pos[(2, 1, 0)]["Id"], "minecraft:crafter")
            self.assertEqual(be_v2_by_pos[(2, 1, 0)]["disabled_slots"], [0, 2, 8])
            self.assertEqual(be_v2_by_pos[(3, 1, 0)]["Id"], "minecraft:blast_furnace")
            self.assertEqual(be_v2_by_pos[(4, 1, 0)]["Id"], "minecraft:trapped_chest")
            self.assertEqual(be_v2_by_pos[(5, 1, 0)]["Id"], "minecraft:hopper")
            self.assertEqual(len(raw_v2["Entities"]), 2)

            _, raw_v3_wrap = read_nbt_bytes(schem3_p.read_bytes())
            raw_v3 = raw_v3_wrap["Schematic"]
            self.assertEqual(raw_v3["Version"], 3)
            self.assertEqual(raw_v3["DataVersion"], 4189)
            be_v3_by_pos = {tuple(be["Pos"]): be for be in raw_v3["Blocks"]["BlockEntities"]}
            self.assertEqual(be_v3_by_pos[(0, 1, 0)]["Id"], "minecraft:shulker_box")
            self.assertEqual(be_v3_by_pos[(1, 1, 0)]["Data"]["Page"], 10)
            self.assertEqual(be_v3_by_pos[(2, 1, 0)]["Data"]["disabled_slots"], [0, 2, 8])
            self.assertEqual(len(raw_v3["Entities"]), 2)

            # Verify lossless reload across all 4 binary formats!
            for label, reloaded in (
                ("schem_v2", load_schem(schem2_p)),
                ("schem_v3", load_schem(schem3_p)),
                ("litematic", load_litematic(lite_p)),
                ("structure_nbt", load_structure_nbt(nbt_p)),
            ):
                bmap = {tuple(b["pos"]): b for b in reloaded["blocks"]}
                inv_map = {tuple(iv["pos"]): iv for iv in reloaded.get("inventories", [])}
                self.assertEqual(bmap[(0, 1, 0)]["color"], "red", label)
                self.assertEqual(inv_map[(0, 1, 0)]["slots"][0]["item"], "diamond", label)
                self.assertEqual(inv_map[(0, 1, 0)]["slots"][0]["count"], 9, label)
                self.assertEqual(bmap[(1, 1, 0)]["signal"], 11, label)  # Lectern signal=11 lossless!
                self.assertEqual(bmap[(2, 1, 0)]["locked_slots"], [0, 2, 8], label)
                self.assertEqual(inv_map[(2, 1, 0)]["locked_slots"], (1 << 0) | (1 << 2) | (1 << 8), label)
                self.assertEqual(bmap[(3, 1, 0)]["_mc_id"], "blast_furnace", label)
                self.assertEqual(inv_map[(3, 1, 0)]["slots"][0]["item"], "raw_iron", label)
                self.assertEqual(bmap[(4, 1, 0)]["kind"], "trapped_chest", label)
                self.assertEqual(inv_map[(4, 1, 0)]["slots"][0]["item"], "emerald", label)
                # Shorthand hopper items=17 synthesized & reloaded losslessly!
                self.assertEqual(bmap[(5, 1, 0)]["items"], 17, label)
                self.assertEqual(inv_map[(5, 1, 0)]["slots"][0]["count"], 17, label)
                # Cauldrons
                self.assertEqual(bmap[(6, 1, 0)]["_mc_id"], "lava_cauldron", label)
                self.assertEqual(bmap[(6, 1, 0)]["signal"], 3, label)
                self.assertEqual(bmap[(7, 1, 0)]["_mc_id"], "powder_snow_cauldron", label)
                self.assertEqual(bmap[(7, 1, 0)]["signal"], 2, label)
                # Entities
                self.assertEqual(len(reloaded.get("entities", [])), 2, label)
                ent_by_t = {e["type"]: e for e in reloaded["entities"]}
                self.assertEqual(ent_by_t["hopper_minecart"]["items"][0]["count"], 6, label)
                self.assertEqual(ent_by_t["item"]["item"], "redstone", label)
                self.assertEqual(ent_by_t["item"]["count"], 8, label)

            # Verify Crafter with props["disabled_slots"] alone (no explicit inventories entry!) & Lectern live Rust comparator signal
            cr_lec_c = (
                CircuitBuilder("cr_lec_sim")
                .floor(0, 0, 4, 2)
                .lectern(0, 1, 0, signal=11, facing="east")
                .comparator(1, 1, 0, facing="east")
                .output_dust("LEC_OUT", 2, 1, 0, analog=True)
                .set(0, 1, 2, {"type": "container", "kind": "crafter", "props": {"orientation": "north_up", "disabled_slots": [1, 3, 5, 7]}})
                .comparator(1, 1, 2, facing="east")
                .output_dust("CR_OUT", 2, 1, 2, analog=True)
                .to_dict()
            )
            self.assertNotIn("disabled_slots", to_minecraft_blockstate(cr_lec_c["blocks"][-1]))
            cl_p = Path(td) / "cr_lec_v3.schem"
            export_sponge_schem(cr_lec_c, cl_p, version=3)
            reloaded_cl = load_schem(cl_p)
            reloaded_cl["outputs"] = cr_lec_c["outputs"]
            sim_cl = self.engine.simulate(reloaded_cl, ticks=8, version="java_1_21_4")
            self.assertEqual(sim_cl["outputs"]["LEC_OUT"], 11)
            self.assertEqual(sim_cl["outputs"]["CR_OUT"], 4)

            # Verify mcfunction include_nbt=False (default) vs include_nbt=True
            mcf_plain = export_mcfunction(w9_circuit)
            mcf_nbt = export_mcfunction(w9_circuit, include_nbt=True)
            self.assertNotIn("summon ", mcf_plain)
            self.assertNotIn("Items:[", mcf_plain)
            self.assertIn("Items:[", mcf_nbt)
            self.assertIn("disabled_slots:[I;0,2,8]", mcf_nbt)
            self.assertIn("Page:10", mcf_nbt)
            self.assertIn("summon minecraft:hopper_minecart", mcf_nbt)
            self.assertIn("summon minecraft:item", mcf_nbt)

            # Verify inspect_schematic across all 5 file types (fast summary, no raw blocks list!)
            for p_file, exp_fmt in (
                (schem2_p, "schem_v2"),
                (schem3_p, "schem_v3"),
                (lite_p, "litematic"),
                (nbt_p, "structure_nbt"),
                (json_p, "json"),
            ):
                info = inspect_schematic(p_file)
                self.assertEqual(info["format"], exp_fmt, p_file)
                self.assertNotIn("blocks", info)
                self.assertGreaterEqual(info["block_count"], 16)
                self.assertEqual(info["entity_count"], 2, exp_fmt)
                if exp_fmt != "json":
                    self.assertEqual(info["data_version"], 4189, exp_fmt)
                    self.assertEqual(info["tile_entities"].get("minecraft:shulker_box"), 1, exp_fmt)

            # 4. CircuitBuilder DSL ergonomics & default java_1_21_4
            b_def = CircuitBuilder("dsl_wave9")
            self.assertEqual(b_def.version, "java_1_21_4")
            b_dsl = (
                CircuitBuilder("dsl_fluent")
                .floor(0, 0, 10, 2)
                .barrel(0, 1, 0, facing="east", items=[{"slot": 0, "item": "iron_ingot", "count": 12}])
                .furnace(1, 1, 0, facing="south", items=[{"slot": 0, "item": "coal", "count": 4}])
                .blast_furnace(2, 1, 0, facing="west", lit=True)
                .smoker(3, 1, 0, facing="north")
                .shulker_box(4, 1, 0, color="cyan", facing="up", items=[{"slot": 0, "item": "diamond", "count": 3}])
                .lectern(5, 1, 0, signal=11, facing="east")
                .composter(6, 1, 0, level=5)
                .cauldron(7, 1, 0, contents="lava")
                .cauldron(8, 1, 0, level=2, contents="powder_snow")
                .stairs(9, 1, 0, material="oak", facing="east", half="top", waterlogged=True)
                .slab(10, 1, 0, material="stone_brick", half="top", waterlogged=True)
                .wall(0, 1, 1, material="cobblestone", north="low")
                .fence(1, 1, 1, material="spruce", east=True)
                .door(2, 1, 1, material="iron", facing="south", open=True)
                .fence_gate(3, 1, 1, material="oak", facing="west", open=True)
                .scaffolding(4, 1, 1, distance=1, bottom=True)
                .end_rod(5, 1, 1, facing="east")
                .lightning_rod(6, 1, 1, facing="up", waterlogged=True)
                .trapdoor(7, 1, 1, open=True, waterlogged=True, facing="west", half="top", wood="spruce")
                .trapdoor(8, 1, 1, True, False)  # backward-compatible positional call!
                .hopper(9, 1, 1, facing="down", items=[{"slot": 0, "item": "diamond", "count": 41}])
                .dropper(10, 1, 1, facing="north", items=[{"slot": 0, "item": "stone", "count": 16}])
                .dispenser(0, 1, 2, facing="east", items=[{"slot": 0, "item": "arrow", "count": 32}])
                .item_frame((1.5, 2.5, 2.5), facing="north", item="compass", rotation=4, glow=True)
            )
            dsl_dict = b_dsl.to_dict()
            dsl_bmap = {tuple(b["pos"]): b for b in dsl_dict["blocks"]}
            dsl_imap = {tuple(iv["pos"]): iv for iv in dsl_dict["inventories"]}
            self.assertEqual(dsl_bmap[(2, 1, 0)]["_mc_id"], "blast_furnace")
            self.assertEqual(dsl_bmap[(4, 1, 0)]["color"], "cyan")
            self.assertTrue(dsl_imap[(4, 1, 0)]["is_shulker"])
            self.assertEqual(dsl_bmap[(5, 1, 0)]["signal"], 11)
            self.assertEqual(dsl_bmap[(7, 1, 0)]["_mc_id"], "lava_cauldron")
            self.assertEqual(dsl_bmap[(8, 1, 0)]["_mc_id"], "powder_snow_cauldron")
            self.assertEqual(dsl_bmap[(7, 1, 1)]["_mc_id"], "spruce_trapdoor")
            self.assertEqual(dsl_bmap[(7, 1, 1)]["props"]["half"], "top")
            self.assertEqual(dsl_bmap[(7, 1, 1)]["props"]["facing"], "west")
            self.assertEqual(dsl_imap[(9, 1, 1)]["size"], 5)
            self.assertEqual(dsl_imap[(9, 1, 1)]["slots"][0]["count"], 41)
            self.assertEqual(dsl_imap[(10, 1, 1)]["size"], 9)
            self.assertEqual(dsl_imap[(0, 1, 2)]["size"], 9)
            self.assertEqual(dsl_dict["entities"][0]["type"], "glow_item_frame")
            self.assertEqual(dsl_dict["entities"][0]["rotation"], 4)

            # CircuitBuilder.from_dict normalizes BOTH per-block waterlogged=True and top-level waterlogged
            mixed_wl = {
                "name": "wl_norm",
                "blocks": [
                    {"pos": [0, 1, 0], "type": "trapdoor", "open": False, "waterlogged": True},
                    {"pos": [1, 1, 0], "type": "top_slab"},
                ],
                "waterlogged": [[1, 1, 0]],
            }
            rebuilt_wl = CircuitBuilder.from_dict(mixed_wl).to_dict()
            self.assertEqual(rebuilt_wl["waterlogged"], [[0, 1, 0], [1, 1, 0]])
            self.assertNotIn("waterlogged", rebuilt_wl["blocks"][0])

            # Fluent rotate_y + mirror + translate on CircuitBuilder
            rot_b = (
                CircuitBuilder("rot_test")
                .repeater(2, 1, 0, facing="east", delay=2, auto_support=False)
                .rotate_y(90)
                .translate(1, 0, 1)
            )
            rb_dict = rot_b.to_dict()
            self.assertEqual(rb_dict["blocks"][0]["pos"], [1, 1, 3])
            self.assertEqual(rb_dict["blocks"][0]["facing"], "south")

            # 5. Code-Mode MCP Helpers: rs.circuit.*, rs.world.spawn_proof, rs.io.inspect / rs.schematics.inspect, recovery hints
            srv = RedstoneMcpServer(mode="code", engine=self.engine)
            try:
                # Catalog & describe registration
                srch = srv.call_tool("search", {"namespace": "circuit"})
                self.assertGreaterEqual(srch["count"], 4, srch)
                for mname in ("circuit", "circuit.patch_blocks", "circuit.lint", "circuit.transform", "circuit.stats", "world.spawn_proof", "io.inspect", "schematics.inspect"):
                    d_info = srv.call_tool("describe", {"name": mname})
                    self.assertIn("summary", d_info, mname)

                # Execute pipeline exercising rs.circuit.*, rs.world.spawn_proof, rs.io.inspect, rs.schematics.inspect
                xor = self.engine.get_template("xor_gate")
                srv.circuits["w9_xor"] = xor

                exec_res = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 301,
                        "method": "tools/call",
                        "params": {
                            "name": "execute",
                            "arguments": {
                                "code": (
                                    f"insp_io = rs.io.inspect({str(schem3_p)!r})\n"
                                    f"insp_sch = rs.schematics.inspect({str(lite_p)!r})\n"
                                    "st = rs.circuit.stats('w9_xor')\n"
                                    "pt = rs.circuit.patch_blocks('w9_xor', [{'pos': [9, 1, 9], 'type': 'glass'}], save_as='w9_xor_patched')\n"
                                    "xf = rs.circuit.transform('w9_xor', rotate_y=90, translate=(3, 0, 2), save_as='w9_xor_rot')\n"
                                    "vt_rot = rs.verify.truth_table('w9_xor_rot', 'Y = A ^ B')\n"
                                    "dark = Circuit('w9_dark', version='java_1_21_4').set_environment(time_of_day=18000)\n"
                                    "dark.fill_box((0, 0, 0), (4, 0, 4), 'stone').fill_box((0, 4, 0), (4, 4, 4), 'stone')\n"
                                    "sp = rs.world.spawn_proof(dark, steps=140, save_as='w9_lit')\n"
                                    "result = {\n"
                                    "    'insp_v3': insp_io['format'],\n"
                                    "    'insp_lite': insp_sch['format'],\n"
                                    "    'stats_blocks': st['block_count'],\n"
                                    "    'stats_vol': st['volume'],\n"
                                    "    'patch_added': pt['counts']['added'],\n"
                                    "    'rot_verified': vt_rot['verified'],\n"
                                    "    'sp_before': sp['before']['total_spawnable_cells'],\n"
                                    "    'sp_after': sp['after']['total_spawnable_cells'],\n"
                                    "    'sp_proof': sp['is_spawn_proof'],\n"
                                    "    'sp_diff': sp['diff']['counts'],\n"
                                    "}\n"
                                )
                            },
                        },
                    }
                )
                self.assertFalse(exec_res["result"]["isError"], exec_res)
                er = exec_res["result"]["structuredContent"]["result"]
                self.assertEqual(er["insp_v3"], "schem_v3")
                self.assertEqual(er["insp_lite"], "litematic")
                self.assertEqual(er["stats_blocks"], len(xor["blocks"]))
                self.assertGreater(er["stats_vol"], 0)
                self.assertEqual(er["patch_added"], 1)
                self.assertIn("w9_xor_patched", srv.circuits)
                self.assertTrue(er["rot_verified"], "90-degree rotated XOR gate must remain formally verified!")
                self.assertGreater(er["sp_before"], 0)
                self.assertEqual(er["sp_after"], 0)
                self.assertTrue(er["sp_proof"])
                self.assertIn("w9_lit", srv.circuits)

                # rs.circuit.transform full fidelity: 90° rotation + mirror + translate on props, rails, crafter, waterlogged, entity pos/vel
                geo_c = (
                    CircuitBuilder("geo_full")
                    .repeater(2, 1, 0, facing="east", delay=2, auto_support=False)
                    .torch(3, 1, 0, attached="west")
                    .rail(4, 1, 0, kind="powered", axis="east_west", auto_support=False, waterlogged=True)
                    .set(5, 1, 0, {"type": "container", "kind": "crafter", "props": {"orientation": "north_up"}})
                    .set(6, 1, 0, {"type": "oak_log", "props": {"axis": "x"}})
                    .set_inventory(5, 1, 0, [{"slot": 0, "item": "iron_ingot", "count": 2}])
                    .input_port("IN", 2, 1, 0)
                    .add_entity("minecart", (2.5, 1.1, 0.5), vel=(0.5, 0.0, 0.0), axis="east_west")
                    .to_dict()
                )
                xf_full = srv._rs_api.circuit.transform(geo_c, rotate_y=90, mirror="x", translate=(10, 2, 5))
                tc_xf = xf_full["circuit"]
                xbm = {tuple(b["pos"]): b for b in tc_xf["blocks"]}
                # (2,1,0) -> rot90: (0,1,2) -> mirror x: (0,1,2) -> translate (10,2,5): (10,3,7); east->south->south
                self.assertEqual(xbm[(10, 3, 7)]["facing"], "south")
                # (3,1,0) -> rot90: (0,1,3) -> mirror x: (0,1,3) -> translate: (10,3,8); west->north->north
                self.assertEqual(xbm[(10, 3, 8)]["attached"], "north")
                # rail (4,1,0) -> (10,3,9); east_west -> north_south; waterlogged preserved!
                self.assertEqual(xbm[(10, 3, 9)]["axis"], "north_south")
                self.assertEqual(tc_xf["waterlogged"], [[10, 3, 9]])
                # crafter (5,1,0) -> (10,3,10); north_up -> rot90 east_up -> mirror x west_up
                self.assertEqual(xbm[(10, 3, 10)]["props"]["orientation"], "west_up")
                self.assertEqual(tc_xf["inventories"][0]["pos"], [10, 3, 10])
                # oak_log (6,1,0) -> (10,3,11); axis x -> z
                self.assertEqual(xbm[(10, 3, 11)]["props"]["axis"], "z")
                # port & entity pos/vel
                self.assertEqual(tc_xf["inputs"][0]["pos"], [10, 3, 7])
                # entity pos (2.5, 1.1, 0.5) -> rot90 (0.5, 1.1, 2.5) -> mirror x (0.5, 1.1, 2.5) -> +(10,2,5) = (10.5, 3.1, 7.5)
                self.assertEqual(tc_xf["entities"][0]["pos"], [10.5, 3.1, 7.5])
                # entity vel (0.5, 0, 0) -> rot90 (0, 0, 0.5) -> mirror x (0, 0, 0.5)
                self.assertEqual(tc_xf["entities"][0]["vel"], [0.0, 0.0, 0.5])

                # rs.circuit.lint: disconnected ports, fluid/waterlog leak, QC, 1-tick spit, honey, version-gated block
                lint_bad = (
                    CircuitBuilder("lint_kitchen_sink", version="java_1_21_4")
                    .floor(0, 0, 5, 2)
                    .sticky_piston(1, 1, 1, facing="east")
                    .observer(1, 2, 1, facing="down")  # QC + 1-tick spit!
                    .honey(2, 1, 1)
                    .shelf((3, 1, 1))  # version-gated in java_1_21_4 (requires java_26_1)!
                    .water(4, 1, 1)
                    .dust(5, 1, 1)  # washaway risk adjacent to water!
                    .input_port("MISSING_PORT", 9, 9, 9)
                    .to_dict()
                )
                lint_rep = srv._rs_api.circuit.lint(lint_bad, version="java_1_21_4")
                self.assertFalse(lint_rep["valid"])
                self.assertGreaterEqual(len(lint_rep["disconnected_ports"]), 1)
                self.assertGreaterEqual(len(lint_rep["fluid_risks"]), 1)
                port_codes = {w["code"] for w in lint_rep["portability_warnings"]}
                self.assertIn("java_qc_dependency", port_codes)
                self.assertIn("java_sticky_piston_spit", port_codes)
                self.assertIn("honey_conductor_parity", port_codes)
                self.assertIn("version_gated_block", port_codes)

                # Expanded _format_recovery_hint: FileNotFoundError, invalid version (all 12 profiles + closest), invalid DSL facing/block
                err_fnf = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 302,
                        "method": "tools/call",
                        "params": {"name": "execute", "arguments": {"code": f"rs.io.inspect({str(Path(td) / 'missing_w9.litematic')!r})"}},
                    }
                )
                self.assertTrue(err_fnf["result"]["isError"])
                sc_fnf = err_fnf["result"]["structuredContent"]
                self.assertIn("File not found", sc_fnf["hint"])
                self.assertTrue(len(sc_fnf.get("suggestions", [])) >= 1)

                err_ver = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 303,
                        "method": "tools/call",
                        "params": {"name": "execute", "arguments": {"code": "rs.sim.run('w9_xor', version='java_1_21_99')"}},
                    }
                )
                self.assertTrue(err_ver["result"]["isError"])
                sc_ver = err_ver["result"]["structuredContent"]
                self.assertIn("java_1_21_4", sc_ver["suggestions"])
                self.assertIn("bedrock_1_21", sc_ver["hint"])
                self.assertIn("java_26_1", sc_ver["hint"])

                err_fac = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 304,
                        "method": "tools/call",
                        "params": {"name": "execute", "arguments": {"code": "Circuit('bad').repeater(0, 1, 0, facing='easst')"}},
                    }
                )
                self.assertTrue(err_fac["result"]["isError"])
                sc_fac = err_fac["result"]["structuredContent"]
                self.assertIn("east", sc_fac["suggestions"])
                self.assertIn("north", sc_fac["hint"])

                err_blk = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 305,
                        "method": "tools/call",
                        "params": {"name": "execute", "arguments": {"code": "Circuit('bad').block(0, 1, 0, 'redstone block!')"}},
                    }
                )
                self.assertTrue(err_blk["result"]["isError"])
                self.assertIn("snake_case", err_blk["result"]["structuredContent"]["hint"])
            finally:
                srv.close()

            # 6. client.py parity kwargs: sim_open(world_time, environment) & verify_physics(world_seed, environment)
            dl_c = (
                CircuitBuilder("dl_open_test")
                .floor(0, 0, 2, 0)
                .daylight_detector(0, 1, 0, inverted=True)
                .dust(1, 1, 0)
                .output_lamp("NIGHT", 2, 1, 0)
                .to_dict()
            )
            sess = self.engine.sim_open(dl_c, settle_ticks=6, world_time=18000, environment={"time_of_day": 18000})
            try:
                self.assertEqual(sess["outputs"]["NIGHT"], 1)
            finally:
                self.engine.sim_close(sess["session_id"])

            vp = self.engine.verify_physics(
                dl_c,
                assertions=[],
                total_ticks=6,
                version="java_1_21_4",
                world_seed=12345,
                environment={"time_of_day": 6000},
            )
            self.assertTrue(vp["verified"])

            # 7. CLI Wave 9 subcommands: lint & inspect-schematic
            def _run_cli(argv: list[str]) -> str:
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rs_cli.main(argv)
                return buf.getvalue()

            lint_cli = json.loads(_run_cli(["lint", "sticky_piston_tff", "--version", "java_1_21_4", "--json"]))
            self.assertEqual(lint_cli["version"], "java_1_21_4")
            self.assertIn("summary", lint_cli)
            lint_cli_txt = _run_cli(["lint", "xor_gate"])
            self.assertIn("Lint [xor_gate]", lint_cli_txt)

            insp_cli = json.loads(_run_cli(["inspect-schematic", str(schem3_p), "--json"]))
            self.assertEqual(insp_cli["format"], "schem_v3")
            self.assertEqual(insp_cli["data_version"], 4189)
            self.assertEqual(insp_cli["tile_entities"]["minecraft:shulker_box"], 1)
            insp_cli_txt = _run_cli(["inspect-schematic", str(lite_p)])
            self.assertIn("format=litematic", insp_cli_txt)

        # 8. visualizer.py B36 token unification (no shadowed 'MP' token)
        b36_c = (
            CircuitBuilder("b36_ascii_check")
            .set(0, 1, 0, {"type": "moving_piston", "facing": "east"})
            .set(1, 1, 0, {"type": "b36"})
            .to_dict()
        )
        sl_b36 = render_slice_ascii(b36_c, axis="y", show_state=True)
        self.assertIn("B36", sl_b36["ascii"])
        self.assertNotIn("MP", sl_b36["ascii"])

    def test_31_wave10_nested_shulkers_brewing_studio_url_bom_and_diff_svg(self) -> None:
        import base64
        import contextlib
        import io
        import xml.etree.ElementTree as ET
        import zlib
        from rsforge import (
            CircuitBuilder,
            RedstoneMcpServer,
            circuit_bom,
            compose_circuits,
            decode_studio_url,
            find_slime_seeds,
            is_slime_chunk,
            render_diff_svg,
            render_html_viewer,
            render_isometric_svg,
            studio_url,
            tile_circuit,
        )
        from rsforge import cli as rs_cli
        from rsforge.export import export_sponge_schem, to_minecraft_blockstate
        from rsforge.schematics import (
            TAG_COMPOUND,
            TAG_STRING,
            _extract_inventory_from_nbt,
            from_minecraft_blockstate,
            load_litematic,
            load_schem,
            load_structure_nbt,
            nbt_byte,
            nbt_byte_array,
            nbt_double,
            nbt_float,
            nbt_int,
            nbt_int_array,
            nbt_list,
            nbt_short,
            nbt_str,
            read_nbt_bytes,
            save_litematic,
            save_structure_nbt,
            write_nbt_bytes,
        )

        # 1. _mc_id schema parity (top-level `_mc_id` AND `props._mc_id`) + Wave 10 DSL builders
        b_dsl = (
            CircuitBuilder("wave10_dsl_all", version="java_1_21_4")
            .floor(0, 0, 12, 4)
            .blast_furnace(0, 1, 0, facing="south", lit=True)
            .smoker(1, 1, 0, facing="east")
            .shulker_box(2, 1, 0, color="magenta", facing="up", items=[{"slot": 0, "item": "diamond", "count": 4}])
            .cauldron(3, 1, 0, contents="lava")
            .cauldron(4, 1, 0, level=2, contents="powder_snow")
            .trapdoor(5, 1, 0, open=True, facing="west", half="top", wood="spruce")
            .door(6, 1, 0, material="dark_oak", facing="north", half="lower")
            .door(6, 2, 0, material="dark_oak", facing="north", half="upper")
            .fence_gate(7, 1, 0, material="birch", facing="east")
            .double_chest(8, 1, 0, facing="north", trapped=True, items={0: ("diamond", 5), 27: ("emerald", 7)})
            .bed(0, 1, 2, color="cyan", facing="east")
            .brewing_stand(
                3, 1, 2,
                items=[
                    {"slot": 0, "item": "potion", "count": 1},
                    {"slot": 2, "item": "potion", "count": 1},
                    {"slot": 3, "item": "nether_wart", "count": 4},
                    {"slot": 4, "item": "blaze_powder", "count": 2},
                ],
                brew_time=240,
                fuel=18,
            )
            .chiseled_bookshelf(
                4, 1, 2,
                facing="south",
                items=[{"slot": 0, "item": "book", "count": 1}, {"slot": 4, "item": "enchanted_book", "count": 1}],
                last_interacted_slot=4,
            )
            .sign(5, 1, 2, text=["RSEngineMC", "Wave 10"], back_text=["Back Line"], wood="cherry", wall=True, facing="west", waxed=True)
            .carpet(6, 1, 2, color="lime")
            .stained_glass(7, 1, 2, color="light_blue")
            .stained_glass(8, 1, 2, color="purple", pane=True)
            .enderman((0.5, 2.0, 3.5))
            .endermite((1.5, 2.0, 3.5))
            .creeper((2.5, 2.0, 3.5))
            .iron_golem((3.5, 2.0, 3.5))
            .villager((4.5, 2.0, 3.5))
            .zombie((5.5, 2.0, 3.5))
            .skeleton((6.5, 2.0, 3.5))
            .piglin((7.5, 2.0, 3.5))
            .ghast((8.5, 2.0, 3.5))
            .warden((9.5, 2.0, 3.5))
            .frog((10.5, 2.0, 3.5))
            .bee((11.5, 2.0, 3.5))
            .bogged((0.5, 2.0, 4.5))
            .creaking((1.5, 2.0, 4.5))
        )
        c_dsl = b_dsl.to_dict()
        bm = {tuple(b["pos"]): b for b in c_dsl["blocks"]}
        im = {tuple(iv["pos"]): iv for iv in c_dsl["inventories"]}

        # Verify BOTH `_mc_id` AND `props._mc_id` on every specialized block, and NEVER leaked into blockstate strings!
        for pos_check, exp_mc in (
            ((0, 1, 0), "blast_furnace"),
            ((1, 1, 0), "smoker"),
            ((2, 1, 0), "magenta_shulker_box"),
            ((3, 1, 0), "lava_cauldron"),
            ((4, 1, 0), "powder_snow_cauldron"),
            ((5, 1, 0), "spruce_trapdoor"),
            ((6, 1, 0), "dark_oak_door"),
            ((7, 1, 0), "birch_fence_gate"),
            ((8, 1, 0), "trapped_chest"),
            ((9, 1, 0), "trapped_chest"),
            ((0, 1, 2), "cyan_bed"),
            ((1, 1, 2), "cyan_bed"),
            ((3, 1, 2), "brewing_stand"),
            ((4, 1, 2), "chiseled_bookshelf"),
            ((5, 1, 2), "cherry_wall_sign"),
        ):
            blk_c = bm[pos_check]
            self.assertEqual(blk_c["_mc_id"], exp_mc, pos_check)
            self.assertEqual(blk_c["props"]["_mc_id"], exp_mc, pos_check)
            bs_str = to_minecraft_blockstate(blk_c)
            self.assertTrue(bs_str.startswith(f"minecraft:{exp_mc}"), (pos_check, bs_str))
            self.assertNotIn("_mc_id", bs_str, (pos_check, bs_str))

        # Verify double_chest paired halves & split 54-slot inventory + bed foot/head + 14 mob helpers
        self.assertEqual(bm[(8, 1, 0)]["props"]["type"], "left")
        self.assertEqual(bm[(9, 1, 0)]["props"]["type"], "right")
        self.assertEqual(im[(8, 1, 0)]["slots"][0]["item"], "diamond")
        self.assertEqual(im[(9, 1, 0)]["slots"][0]["item"], "emerald")
        self.assertEqual(bm[(0, 1, 2)]["props"]["part"], "foot")
        self.assertEqual(bm[(1, 1, 2)]["props"]["part"], "head")
        self.assertEqual(bm[(3, 1, 2)]["props"]["has_bottle_0"], "true")
        self.assertEqual(bm[(3, 1, 2)]["props"]["has_bottle_1"], "false")
        self.assertEqual(bm[(3, 1, 2)]["props"]["has_bottle_2"], "true")
        self.assertEqual(bm[(4, 1, 2)]["props"]["slot_0_occupied"], "true")
        self.assertEqual(bm[(4, 1, 2)]["props"]["slot_1_occupied"], "false")
        self.assertEqual(bm[(4, 1, 2)]["props"]["slot_4_occupied"], "true")
        self.assertEqual(bm[(6, 1, 2)]["type"], "lime_carpet")
        self.assertEqual(bm[(7, 1, 2)]["type"], "light_blue_stained_glass")
        self.assertEqual(bm[(8, 1, 2)]["type"], "purple_stained_glass_pane")
        mob_names = {e["mob"] for e in c_dsl["entities"] if e.get("type") == "mob"}
        self.assertEqual(
            mob_names,
            {"enderman", "endermite", "creeper", "iron_golem", "villager", "zombie", "skeleton", "piglin", "ghast", "warden", "frog", "bee", "bogged", "creaking"},
        )

        # Also check from_minecraft_blockstate sets props._mc_id cleanly
        bf_parsed = from_minecraft_blockstate("minecraft:blast_furnace", {"facing": "south", "lit": "true"})
        self.assertEqual(bf_parsed["props"]["_mc_id"], "blast_furnace")
        sh_parsed = from_minecraft_blockstate("minecraft:red_shulker_box", {"facing": "up"})
        self.assertEqual(sh_parsed["props"]["_mc_id"], "red_shulker_box")
        lc_parsed = from_minecraft_blockstate("minecraft:lava_cauldron", {})
        self.assertEqual(lc_parsed["props"]["_mc_id"], "lava_cauldron")

        # 2. Nested Shulker Box contents + custom_name round-trip on Template #66 (shulker_box_unloader_1wide)
        #    across .litematic, .schem v3, and .nbt!
        tpl66 = self.engine.get_template("shulker_box_unloader_1wide")
        # Enrich dispenser slot 0 shulker_box with nested emerald+named filler contents (matching library.rs #66 + ImpulseSV filler)
        for inv in tpl66.get("inventories") or []:
            if inv["pos"] == [2, 3, 1]:
                inv["slots"][0]["contents"] = [
                    {"slot": 0, "item": "emerald", "count": 3, "max_stack": 64},
                    {"slot": 1, "item": "stick", "count": 1, "max_stack": 64, "custom_name": "ImpulseSV_Filler"},
                ]
                inv["slots"][0]["custom_name"] = "Bulk_Emerald_Box"

        with tempfile.TemporaryDirectory() as td:
            p66_lite = Path(td) / "tpl66.litematic"
            p66_v3 = Path(td) / "tpl66_v3.schem"
            p66_nbt = Path(td) / "tpl66.nbt"
            save_litematic(tpl66, p66_lite)
            export_sponge_schem(tpl66, p66_v3, version=3)
            save_structure_nbt(tpl66, p66_nbt)

            # Inspect raw NBT to verify 1.21.4 components["minecraft:container"] & components["minecraft:custom_name"]
            _, raw_v3_66 = read_nbt_bytes(p66_v3.read_bytes())
            bes_66 = raw_v3_66["Schematic"]["Blocks"]["BlockEntities"]
            disp_be = [be for be in bes_66 if be["Id"] == "minecraft:dispenser"][0]
            disp_item0 = disp_be["Data"]["Items"][0]
            self.assertIn("components", disp_item0)
            self.assertIn("minecraft:container", disp_item0["components"])
            self.assertIn("minecraft:custom_name", disp_item0["components"])

            for fmt_lbl, rel66 in (
                ("litematic", load_litematic(p66_lite)),
                ("schem_v3", load_schem(p66_v3)),
                ("structure_nbt", load_structure_nbt(p66_nbt)),
            ):
                disp_invs = [
                    iv for iv in rel66.get("inventories", [])
                    if iv.get("slots") and iv["slots"][0]["item"] == "shulker_box"
                ]
                self.assertEqual(len(disp_invs), 1, fmt_lbl)
                sh_slot = disp_invs[0]["slots"][0]
                self.assertEqual(sh_slot.get("custom_name"), "Bulk_Emerald_Box", fmt_lbl)
                self.assertEqual(len(sh_slot.get("contents", [])), 2, fmt_lbl)
                self.assertEqual(sh_slot["contents"][0]["item"], "emerald", fmt_lbl)
                self.assertEqual(sh_slot["contents"][0]["count"], 3, fmt_lbl)
                self.assertEqual(sh_slot["contents"][1]["item"], "stick", fmt_lbl)
                self.assertEqual(sh_slot["contents"][1]["custom_name"], "ImpulseSV_Filler", fmt_lbl)

            # Also verify legacy pre-1.20.5 tag.BlockEntityTag.Items & tag.display.Name import!
            legacy_te = {
                "id": "minecraft:chest",
                "Items": [
                    {
                        "Slot": 0,
                        "id": "minecraft:red_shulker_box",
                        "Count": 1,
                        "tag": {
                            "display": {"Name": '{"text":"LegacyBox"}'},
                            "BlockEntityTag": {
                                "Items": [
                                    {"Slot": 2, "id": "minecraft:gold_ingot", "Count": 12},
                                ]
                            },
                        },
                    }
                ],
            }
            leg_inv = _extract_inventory_from_nbt(legacy_te, {"type": "container", "kind": "chest"})
            self.assertIsNotNone(leg_inv)
            self.assertEqual(leg_inv["slots"][0]["custom_name"], "LegacyBox")
            self.assertEqual(leg_inv["slots"][0]["contents"][0]["slot"], 2)
            self.assertEqual(leg_inv["slots"][0]["contents"][0]["item"], "gold_ingot")
            self.assertEqual(leg_inv["slots"][0]["contents"][0]["count"], 12)

            # 3. Brewing Stand, Sign, Hanging Sign, Jukebox, Decorated Pot, Beehive & Chiseled Bookshelf round-trip!
            be_rich = {
                "name": "wave10_block_entities",
                "version": "java_1_21_4",
                "blocks": [
                    {"pos": [0, 0, 0], "type": "smooth_stone"},
                    {"pos": [1, 0, 0], "type": "smooth_stone"},
                    {"pos": [2, 0, 0], "type": "smooth_stone"},
                    {"pos": [3, 0, 0], "type": "smooth_stone"},
                    {"pos": [4, 0, 0], "type": "smooth_stone"},
                    {"pos": [5, 0, 0], "type": "smooth_stone"},
                    {"pos": [6, 0, 0], "type": "smooth_stone"},
                    # Brewing Stand with stale has_bottle props that MUST auto-sync from slots 0 & 2 on export/import!
                    {"pos": [0, 1, 0], "type": "brewing_stand", "brew_time": 180, "fuel": 15, "props": {"has_bottle_0": "false", "has_bottle_1": "false", "has_bottle_2": "false"}},
                    # Standing Sign with front + back + waxed
                    {"pos": [1, 1, 0], "type": "oak_sign", "props": {"rotation": "4"}, "sign_text": {"front": ["Hello", "Redstone", "", ""], "back": ["Back1", "", "", ""], "waxed": True}},
                    # Hanging Sign
                    {"pos": [2, 1, 0], "type": "spruce_hanging_sign", "props": {"rotation": "0"}, "sign_text": {"front": ["Hang", "Sign", "", ""]}},
                    # Jukebox with RecordItem
                    {"pos": [3, 1, 0], "type": "jukebox", "record_item": {"item": "music_disc_pigstep", "count": 1}, "ticks_since_song_started": 420},
                    # Decorated Pot with item + sherds
                    {"pos": [4, 1, 0], "type": "decorated_pot", "props": {"facing": "north", "cracked": "false"}, "sherds": ["angler_pottery_sherd", "brick", "heart_pottery_sherd", "brick"]},
                    # Beehive with bees + honey_level=4
                    {"pos": [5, 1, 0], "type": "beehive", "props": {"facing": "south", "honey_level": "4"}, "honey_level": 4, "bees": [{"entity_data": {"id": "minecraft:bee", "HasNectar": True}, "min_ticks_in_hive": 600, "ticks_in_hive": 120}]},
                    # Chiseled Bookshelf with last_interacted_slot=3 + auto-synced slot_0..5_occupied
                    {"pos": [6, 1, 0], "type": "chiseled_bookshelf", "props": {"facing": "west"}, "last_interacted_slot": 3},
                ],
                "inventories": [
                    {"pos": [0, 1, 0], "size": 5, "slots": [{"slot": 0, "item": "potion", "count": 1}, {"slot": 2, "item": "potion", "count": 1}, {"slot": 3, "item": "glowstone_dust", "count": 5}]},
                    {"pos": [4, 1, 0], "size": 1, "slots": [{"slot": 0, "item": "diamond", "count": 16}]},
                    {"pos": [6, 1, 0], "size": 6, "slots": [{"slot": 1, "item": "book", "count": 1}, {"slot": 3, "item": "written_book", "count": 1}]},
                ],
                "inputs": [],
                "outputs": [],
            }
            be_lite = Path(td) / "be10.litematic"
            be_v3 = Path(td) / "be10_v3.schem"
            be_nbt = Path(td) / "be10.nbt"
            save_litematic(be_rich, be_lite)
            export_sponge_schem(be_rich, be_v3, version=3)
            save_structure_nbt(be_rich, be_nbt)

            for fmt_lbl, rel_be in (
                ("litematic", load_litematic(be_lite)),
                ("schem_v3", load_schem(be_v3)),
                ("structure_nbt", load_structure_nbt(be_nbt)),
            ):
                rbm = {tuple(b["pos"]): b for b in rel_be["blocks"]}
                rim = {tuple(iv["pos"]): iv for iv in rel_be.get("inventories", [])}
                # Brewing Stand
                bs_b = rbm[(0, 1, 0)]
                self.assertEqual(bs_b["brew_time"], 180, fmt_lbl)
                self.assertEqual(bs_b["fuel"], 15, fmt_lbl)
                self.assertEqual(bs_b["props"]["has_bottle_0"], "true", fmt_lbl)
                self.assertEqual(bs_b["props"]["has_bottle_1"], "false", fmt_lbl)
                self.assertEqual(bs_b["props"]["has_bottle_2"], "true", fmt_lbl)
                self.assertEqual(len(rim[(0, 1, 0)]["slots"]), 3, fmt_lbl)
                # Sign & Hanging Sign
                self.assertEqual(rbm[(1, 1, 0)]["sign_text"]["front"][:2], ["Hello", "Redstone"], fmt_lbl)
                self.assertEqual(rbm[(1, 1, 0)]["sign_text"]["back"][0], "Back1", fmt_lbl)
                self.assertTrue(rbm[(1, 1, 0)]["sign_text"]["waxed"], fmt_lbl)
                self.assertEqual(rbm[(2, 1, 0)]["sign_text"]["front"][:2], ["Hang", "Sign"], fmt_lbl)
                # Jukebox
                self.assertEqual(rbm[(3, 1, 0)]["record_item"]["item"], "music_disc_pigstep", fmt_lbl)
                self.assertEqual(rbm[(3, 1, 0)]["props"]["has_record"], "true", fmt_lbl)
                self.assertEqual(rbm[(3, 1, 0)]["ticks_since_song_started"], 420, fmt_lbl)
                # Decorated Pot
                self.assertEqual(rbm[(4, 1, 0)]["sherds"], ["angler_pottery_sherd", "brick", "heart_pottery_sherd", "brick"], fmt_lbl)
                self.assertEqual(rim[(4, 1, 0)]["slots"][0]["item"], "diamond", fmt_lbl)
                self.assertEqual(rim[(4, 1, 0)]["slots"][0]["count"], 16, fmt_lbl)
                # Beehive
                self.assertEqual(rbm[(5, 1, 0)]["honey_level"], 4, fmt_lbl)
                self.assertEqual(len(rbm[(5, 1, 0)]["bees"]), 1, fmt_lbl)
                self.assertEqual(rbm[(5, 1, 0)]["bees"][0]["ticks_in_hive"], 120, fmt_lbl)
                # Chiseled Bookshelf
                self.assertEqual(rbm[(6, 1, 0)]["last_interacted_slot"], 3, fmt_lbl)
                self.assertEqual(rbm[(6, 1, 0)]["props"]["slot_0_occupied"], "false", fmt_lbl)
                self.assertEqual(rbm[(6, 1, 0)]["props"]["slot_1_occupied"], "true", fmt_lbl)
                self.assertEqual(rbm[(6, 1, 0)]["props"]["slot_3_occupied"], "true", fmt_lbl)

            # Legacy pre-1.20 sign Text1..4 import check
            leg_sign_blk: dict = {"type": "oak_sign", "props": {"rotation": "0"}}
            _extract_inventory_from_nbt({"Text1": '{"text":"Legacy"}', "Text2": '{"text":"Sign"}'}, leg_sign_blk)
            self.assertEqual(leg_sign_blk["sign_text"]["front"][:2], ["Legacy", "Sign"])

            # 4. Sponge .schem v3 Entity `Offset` normalization (offset-shifted world coords stay in schematic bounds!)
            off_schem_p = Path(td) / "offset_entities_v3.schem"
            raw_off_v3 = {
                "Schematic": {
                    "Version": nbt_int(3),
                    "DataVersion": nbt_int(4189),
                    "Width": nbt_short(4),
                    "Height": nbt_short(3),
                    "Length": nbt_short(4),
                    "Offset": nbt_int_array([100, 64, -50]),
                    "Blocks": {
                        "Palette": {"minecraft:air": nbt_int(0), "minecraft:stone": nbt_int(1)},
                        "Data": nbt_byte_array(bytes([1] * (4 * 3 * 4))),
                        "BlockEntities": nbt_list(TAG_COMPOUND, []),
                    },
                    "Entities": nbt_list(
                        TAG_COMPOUND,
                        [
                            {
                                "Id": nbt_str("minecraft:minecart"),
                                "Pos": nbt_list(6, [nbt_double(102.5), nbt_double(65.1), nbt_double(-48.5)]),
                                "Data": {
                                    "id": nbt_str("minecraft:minecart"),
                                    "Pos": nbt_list(6, [nbt_double(102.5), nbt_double(65.1), nbt_double(-48.5)]),
                                    "Motion": nbt_list(6, [nbt_double(0.0), nbt_double(0.0), nbt_double(0.0)]),
                                    "Rotation": nbt_list(5, [nbt_float(0.0), nbt_float(0.0)]),
                                },
                            }
                        ],
                    ),
                    "Metadata": {"Name": nbt_str("offset_ent_test")},
                }
            }
            off_schem_p.write_bytes(write_nbt_bytes("", raw_off_v3, compress=True))
            loaded_off = load_schem(off_schem_p)
            self.assertEqual(len(loaded_off["entities"]), 1)
            epos = loaded_off["entities"][0]["pos"]
            self.assertAlmostEqual(epos[0], 2.5, places=4)
            self.assertAlmostEqual(epos[1], 1.1, places=4)
            self.assertAlmostEqual(epos[2], 1.5, places=4)

        # 5. studio_url() raw-deflate round-trip & template URL + MCP rs.io.studio_url
        xor = self.engine.get_template("xor_gate")
        url_inline = studio_url(xor, version="java_1_21_4")
        self.assertTrue(url_inline.startswith("https://jackulau.github.io/rsenginemc/#c="))
        token = url_inline.split("#c=", 1)[1]
        self.assertNotIn("=", token)
        # Raw-deflate decode directly via stdlib zlib(-15) matching studio/app.js DecompressionStream('deflate-raw')!
        pad = "=" * ((4 - len(token) % 4) % 4)
        decoded_raw = json.loads(zlib.decompress(base64.urlsafe_b64decode(token + pad), -15).decode("utf-8"))
        self.assertEqual(decoded_raw["v"], "java_1_21_4")
        self.assertEqual(decoded_raw["c"], xor)
        self.assertEqual(decode_studio_url(url_inline)["circuit"], xor)

        url_tpl = studio_url(template="xor_gate", version="java_26_1")
        self.assertEqual(url_tpl, "https://jackulau.github.io/rsenginemc/?tpl=xor_gate&v=java_26_1")
        self.assertEqual(decode_studio_url(url_tpl)["template"], "xor_gate")
        self.assertEqual(decode_studio_url(url_tpl)["version"], "java_26_1")

        # 6. circuit_bom(), compose_circuits(), tile_circuit(), CircuitBuilder.merge(), render_diff_svg(), Slime Chunks
        bom_rep = circuit_bom(c_dsl, by_layer=True)
        self.assertGreater(bom_rep["total_blocks"], 50)
        self.assertGreaterEqual(bom_rep["shulker_boxes"], 1)
        self.assertIn("layers", bom_rep)
        self.assertGreaterEqual(len(bom_rep["layers"]), 2)
        self.assertIn("| Block | Count | Stack Size | Stacks |", bom_rep["markdown"])
        bom_by_item = {r["item"]: r for r in bom_rep["items"]}
        # 2-block bed & 2-tall door each count as 1 survival item, stack sizes 1 / 16 / 64 respected!
        self.assertEqual(bom_by_item["cyan_bed"]["count"], 1)
        self.assertEqual(bom_by_item["cyan_bed"]["max_stack"], 1)
        self.assertEqual(bom_by_item["dark_oak_door"]["count"], 1)
        self.assertEqual(bom_by_item["cherry_sign"]["max_stack"], 16)
        self.assertEqual(bom_by_item["magenta_shulker_box"]["max_stack"], 1)
        self.assertGreater(bom_rep["total_container_items"], 0)

        # Compose & tile & CircuitBuilder.merge (disambiguating duplicate ports _1, _2)
        composed = compose_circuits(xor, xor, offset=(12, 0, 0), name="dual_xor")
        in_names_c = [p["name"] for p in composed["inputs"]]
        out_names_c = [p["name"] for p in composed["outputs"]]
        self.assertEqual(in_names_c, ["A", "B", "A_1", "B_1"])
        self.assertEqual(out_names_c, ["Y", "Y_1"])
        self.assertEqual(len(composed["blocks"]), len(xor["blocks"]) * 2)

        not1 = self.engine.get_template("tileable_1wide_not")
        tiled3 = tile_circuit(not1, count=3, stride=(0, 0, 1))
        self.assertEqual(len(tiled3["blocks"]), len(not1["blocks"]) * 3)
        self.assertEqual([p["name"] for p in tiled3["outputs"]], ["Y", "Y_1", "Y_2"])

        merged_b = CircuitBuilder.from_dict(not1).merge(not1, offset=(0, 0, 2)).to_dict()
        self.assertEqual(len(merged_b["blocks"]), len(not1["blocks"]) * 2)
        self.assertEqual([p["name"] for p in merged_b["outputs"]], ["Y", "Y_1"])

        # Slime chunk exact Java LCG & Bedrock MT19937 parity
        self.assertTrue(is_slime_chunk(0, 0, 7, version="java_1_21_4"))
        self.assertFalse(is_slime_chunk(0, 0, 0, version="java_1_21_4"))
        seeds5 = find_slime_seeds(0, 0, start_seed=0, count=5, version="java_1_21_4")
        self.assertEqual(len(seeds5), 5)
        self.assertEqual(seeds5[0], 7)
        self.assertTrue(all(is_slime_chunk(0, 0, s, version="java_1_21_4") for s in seeds5))
        # Bedrock MT19937 is seed-independent: (3, 0) is a known Bedrock slime chunk, (0, 0) is not
        self.assertTrue(is_slime_chunk(3, 0, 0, version="bedrock_1_21"))
        self.assertTrue(is_slime_chunk(3, 0, 999999, version="bedrock_1_21"))
        self.assertFalse(is_slime_chunk(0, 0, 7, version="bedrock_1_21"))
        self.assertEqual(find_slime_seeds(0, 0, start_seed=0, count=3, version="bedrock_1_21"), [])

        # 7. Visualizer P2: 16-dye SVG & HTML colors, rotated N/E/S/W compass rose, layer_min_y slice, and diff_svg!
        dye_c = (
            CircuitBuilder("dye_and_slice_test")
            .block(0, 0, 0, "red_wool")
            .block(1, 0, 0, "blue_wool")
            .block(2, 0, 0, "yellow_concrete")
            .block(3, 0, 0, "cyan_stained_glass")
            .block(4, 0, 0, "lime_carpet")
            .shulker_box(5, 0, 0, color="magenta")
            .block(0, 1, 0, "orange_terracotta")
            .block(0, 2, 0, "green_wool")
            .to_dict()
        )
        svg_dye = render_isometric_svg(dye_c, rotation=1)
        ET.fromstring(svg_dye)
        # Distinct colors for red vs blue wool, translucent rgba for cyan stained glass, and compass rose!
        self.assertIn("rgba(", svg_dye)
        self.assertIn('class="compass"', svg_dye)
        for cardinal in (">N<", ">E<", ">S<", ">W<"):
            self.assertIn(cardinal, svg_dye)
        # Top projection also gets compass rose
        svg_top = render_isometric_svg(dye_c, projection="top")
        ET.fromstring(svg_top)
        self.assertIn('class="compass"', svg_top)
        # Single-layer Y=1 slice using layer_min_y=1, layer_max_y=1 isolates ONLY the 1 block at Y=1!
        svg_slice_y1 = render_isometric_svg(dye_c, layer_min_y=1, layer_max_y=1)
        ET.fromstring(svg_slice_y1)
        self.assertIn("1 blocks", svg_slice_y1)
        self.assertIn("Y=1", svg_slice_y1)
        # HTML viewer embeds 16-dye DYE_HEX table
        html_dye = render_html_viewer(dye_c)
        self.assertIn("DYE_HEX", html_dye)
        self.assertIn("light_blue", html_dye)

        # render_diff_svg: added (green), removed (translucent red ghost), modified (amber)
        diff_b = CircuitBuilder.from_dict(dye_c).air(1, 0, 0).block(0, 0, 0, "green_wool").block(6, 0, 0, "gold_block").to_dict()
        dsvg = render_diff_svg(dye_c, diff_b)
        ET.fromstring(dsvg)
        self.assertIn("+1 added | -1 removed | ~1 modified", dsvg)
        self.assertIn('class="dadd"', dsvg)
        self.assertIn('class="drem"', dsvg)
        self.assertIn('class="dmod"', dsvg)
        self.assertIn('class="compass"', dsvg)

        # 8. MCP Wave 10: rs.io.studio_url, rs.circuit.{bom,compose,tile}, rs.viz.diff_svg, rs.world.{is_slime_chunk,find_slime_seeds},
        #    consistent _validate_version_id across all methods, and 36 mob count!
        srv = RedstoneMcpServer(mode="code", engine=self.engine)
        try:
            srv.circuits["w10_xor"] = xor
            srv.circuits["w10_not"] = not1
            srv.circuits["w10_dye_a"] = dye_c
            srv.circuits["w10_dye_b"] = diff_b

            # Check stale "33 supported mobs" updated to 36
            ent_res = json.loads(srv.read_resource("rsenginemc://mechanics/entities")["contents"][0]["text"])
            self.assertEqual(ent_res["mob_count"], 36)
            self.assertEqual(len(ent_res["mobs_36"]), 36)

            exec_w10 = srv.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 401,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "u = rs.io.studio_url('w10_xor', version='java_1_21_4')\n"
                                "ut = rs.io.studio_url('xor_gate', version='java_26_1')\n"
                                "bom = rs.circuit.bom('w10_xor', by_layer=True)\n"
                                "comp = rs.circuit.compose('w10_xor', 'w10_xor', offset=(12, 0, 0), save_as='w10_dual')\n"
                                "tiled = rs.circuit.tile('w10_not', count=3, stride=(0, 0, 1), save_as='w10_not3')\n"
                                "dsvg = rs.viz.diff_svg('w10_dye_a', 'w10_dye_b', attach=True)\n"
                                "sl7 = rs.world.is_slime_chunk(0, 0, 7)\n"
                                "sl0 = rs.world.is_slime_chunk(0, 0, 0)\n"
                                "s5 = rs.world.find_slime_seeds(0, 0, 0, 5)\n"
                                "result = {\n"
                                "    'u': u, 'ut': ut, 'bom_blocks': bom['total_blocks'], 'bom_shulkers': bom['shulker_boxes'],\n"
                                "    'comp_outs': comp['ports']['outputs'], 'tile_outs': tiled['ports']['outputs'],\n"
                                "    'diff_counts': dsvg['counts'], 'diff_attached': dsvg['image_attached'],\n"
                                "    'sl7': sl7, 'sl0': sl0, 's5': s5,\n"
                                "}\n"
                            )
                        },
                    },
                }
            )
            self.assertFalse(exec_w10["result"]["isError"], exec_w10)
            r10 = exec_w10["result"]["structuredContent"]["result"]
            self.assertEqual(decode_studio_url(r10["u"])["circuit"], xor)
            self.assertIn("?tpl=xor_gate&v=java_26_1", r10["ut"])
            self.assertGreater(r10["bom_blocks"], 0)
            self.assertGreaterEqual(r10["bom_shulkers"], 1)
            self.assertEqual(r10["comp_outs"], ["Y", "Y_1"])
            self.assertEqual(r10["tile_outs"], ["Y", "Y_1", "Y_2"])
            self.assertEqual(r10["diff_counts"]["added"], 1)
            self.assertEqual(r10["diff_counts"]["removed"], 1)
            self.assertEqual(r10["diff_counts"]["modified"], 1)
            self.assertTrue(r10["diff_attached"])
            self.assertTrue(r10["sl7"])
            self.assertFalse(r10["sl0"])
            self.assertEqual(r10["s5"][0], 7)
            img_blocks = [b for b in exec_w10["result"]["content"] if b.get("type") == "image"]
            self.assertEqual(len(img_blocks), 1)
            ET.fromstring(base64.b64decode(img_blocks[0]["data"]).decode("utf-8"))

            # Verify consistent _validate_version_id rejection across ALL newly routed methods!
            bad_ver = "java_1_21_99"
            for label_m, fn_call in (
                ("verify.hazards", lambda: srv._rs_api.verify.hazards("w10_xor", version=bad_ver)),
                ("verify.tileable", lambda: srv._rs_api.verify.tileable("w10_not", version=bad_ver)),
                ("verify.cross_version", lambda: srv._rs_api.verify.cross_version("w10_xor", "Y = A ^ B", versions=[bad_ver])),
                ("verify.trials", lambda: srv._rs_api.verify.trials("w10_xor", [], version=bad_ver)),
                ("verify.fsm", lambda: srv._rs_api.verify.fsm("w10_xor", {}, version=bad_ver)),
                ("verify.temporal", lambda: srv._rs_api.verify.temporal("w10_xor", [], 4, [], version=bad_ver)),
                ("trials.run", lambda: srv._rs_api.trials.run("w10_xor", [], version=bad_ver)),
                ("trials.sweep_seeds", lambda: srv._rs_api.trials.sweep_seeds("w10_xor", {"name": "t"}, [0], version=bad_ver)),
                ("optimize.hill_climb", lambda: srv._rs_api.optimize.hill_climb("w10_xor", "Y = A ^ B", steps=1, version=bad_ver)),
                ("jit.benchmark", lambda: srv._rs_api.jit.benchmark("w10_xor", ticks=10, version=bad_ver)),
                ("timeline.causal_backtrace", lambda: srv._rs_api.timeline.causal_backtrace("w10_xor", (0, 1, 0), version=bad_ver)),
                ("timeline.waveform", lambda: srv._rs_api.timeline.waveform("w10_xor", ticks=4, version=bad_ver)),
            ):
                with self.assertRaises(ValueError, msg=label_m) as ctx_v:
                    fn_call()
                self.assertIn("Invalid version", str(ctx_v.exception), label_m)
                self.assertIn("java_1_21_4", str(ctx_v.exception), label_m)
        finally:
            srv.close()

        # 9. CLI Wave 10 subcommands: bom, share-url, convert, world-logic --world-seed 7, simulate --out-schem --environment
        def _run_cli(argv: list[str]) -> str:
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rs_cli.main(argv)
            return buf.getvalue()

        with tempfile.TemporaryDirectory() as td:
            bom_json = json.loads(_run_cli(["bom", "xor_gate", "--by-layer", "--json"]))
            self.assertGreater(bom_json["total_blocks"], 0)
            self.assertIn("layers", bom_json)
            bom_md = _run_cli(["bom", "xor_gate", "--markdown"])
            self.assertIn("| Block | Count | Stack Size | Stacks |", bom_md)

            share_tpl = _run_cli(["share-url", "xor_gate", "--version", "java_1_21_4"]).strip()
            self.assertEqual(share_tpl, "https://jackulau.github.io/rsenginemc/?tpl=xor_gate&v=java_1_21_4")
            share_inline = _run_cli(["share-url", "xor_gate", "--inline", "--version", "java_1_21_4"]).strip()
            self.assertEqual(decode_studio_url(share_inline)["circuit"]["name"], "xor_gate")

            conv_lite = str(Path(td) / "conv.litematic")
            conv_schem = str(Path(td) / "conv_v3.schem")
            conv_nbt = str(Path(td) / "conv.nbt")
            c1 = json.loads(_run_cli(["convert", "xor_gate", conv_lite, "--json"]))
            self.assertEqual(c1["format"], "litematic")
            c2 = json.loads(_run_cli(["convert", conv_lite, conv_schem, "--schem-version", "3", "--json"]))
            self.assertEqual(c2["format"], "schem_v3")
            c3 = json.loads(_run_cli(["convert", conv_schem, conv_nbt, "--json"]))
            self.assertEqual(c3["format"], "structure_nbt")
            self.assertEqual(len(load_structure_nbt(conv_nbt)["blocks"]), len(xor["blocks"]))

            # world-logic --world-seed 7 (slime chunk at chunk (0,0)!) vs --world-seed 0 (not slime chunk!)
            slime_pad = Path(td) / "slime_pad.json"
            slime_c = (
                CircuitBuilder("slime_pad_w10")
                .fill_box((0, 0, 0), (4, 0, 4), "stone")
                .to_dict()
            )
            slime_pad.write_text(json.dumps(slime_c), encoding="utf-8")
            wl_seed7 = json.loads(_run_cli(["world-logic", str(slime_pad), "--world-seed", "7", "--json"]))
            wl_seed0 = json.loads(_run_cli(["world-logic", str(slime_pad), "--world-seed", "0", "--json"]))
            self.assertEqual(wl_seed7["env"]["world_seed"], 7)
            self.assertEqual(wl_seed0["env"]["world_seed"], 0)
            slime_cells_7 = [cell for cell in wl_seed7["spawn_cells"] if "slime" in [s.lower() for s in (cell.get("spawn_classes") or [])]]
            slime_cells_0 = [cell for cell in wl_seed0["spawn_cells"] if "slime" in [s.lower() for s in (cell.get("spawn_classes") or [])]]
            self.assertGreater(len(slime_cells_7), 0)
            self.assertEqual(len(slime_cells_0), 0)

            # simulate --out-schem & --environment
            sim_schem = str(Path(td) / "sim_out.schem")
            sim_cli = json.loads(
                _run_cli([
                    "simulate", "xor_gate", "--ticks", "12",
                    "--input", "A=1",
                    "--environment", json.dumps({"time_of_day": 18000, "weather": "clear"}),
                    "--out-schem", sim_schem,
                    "--json",
                ])
            )
            self.assertEqual(sim_cli["outputs"]["Y"], 1)
            self.assertTrue(Path(sim_schem).exists())
            self.assertEqual(len(load_schem(sim_schem)["blocks"]), len(xor["blocks"]))

    def test_wave11_schematics_sdk_mcp_cli_visualizer(self):
        """Test #32: Wave 11 legacy .schematic, Bedrock .mcstructure, negative-size/0-block .litematic,
        SDK transforms/diff_bom/items_for_ss (live Rust engine SS 0..15), 6-view & power heatmap SVG,
        MCP parity_matrix/bench.batch/six_view, and CLI diff/transform/convert/render-svg."""
        import base64
        import contextlib
        import io
        import xml.etree.ElementTree as ET

        from rsforge import (
            CircuitBuilder,
            cli as rs_cli,
            crop_circuit,
            diff_bom,
            export_sponge_schem,
            inspect_schematic,
            items_for_signal_strength,
            load_any_schematic,
            load_legacy_schematic,
            load_litematic,
            load_mcstructure,
            mirror_circuit,
            render_isometric_svg,
            render_six_view_svg,
            rotate_circuit,
            save_litematic,
            save_mcstructure,
            save_structure_nbt,
            translate_circuit,
        )
        from rsforge.mcp_server import API_CATALOG, LEGACY_TOOLS, RedstoneMcpServer
        from rsforge.schematics import (
            TAG_COMPOUND,
            TAG_DOUBLE,
            TAG_FLOAT,
            _pack_litematica_states,
            nbt_byte,
            nbt_byte_array,
            nbt_double,
            nbt_float,
            nbt_int,
            nbt_list,
            nbt_long,
            nbt_long_array,
            nbt_short,
            nbt_str,
            read_nbt_bytes,
            write_nbt_bytes,
        )

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)

            # ------------------------------------------------------------------
            # 1. Legacy MCEdit .schematic (Blocks + Data + AddBlocks + TE + Entities + WEOffset)
            # ------------------------------------------------------------------
            w, h, l = 4, 2, 2
            total_cells = w * h * l
            b_arr = bytearray(total_cells)
            d_arr = bytearray(total_cells)
            add_arr = bytearray((total_cells + 1) // 2)

            def _set_leg(x: int, y: int, z: int, bid: int, dat: int = 0) -> None:
                idx = (y * l + z) * w + x
                b_arr[idx] = bid & 0xFF
                d_arr[idx] = dat & 0x0F
                hi = (bid >> 8) & 0x0F
                if hi:
                    if (idx & 1) == 0:
                        add_arr[idx >> 1] = (add_arr[idx >> 1] & 0xF0) | hi
                    else:
                        add_arr[idx >> 1] = (add_arr[idx >> 1] & 0x0F) | (hi << 4)

            _set_leg(0, 0, 0, 1, 0)         # stone
            _set_leg(1, 0, 0, 93, 1 | (2 << 2))  # repeater facing=west (out east), delay=3
            _set_leg(2, 0, 0, 55, 12)       # redstone_wire power=12
            _set_leg(3, 0, 0, 54, 2)        # chest facing=north
            _set_leg(0, 1, 0, 150, 3 | 4)   # powered comparator facing=east (out west), subtract
            _set_leg(1, 1, 0, 0x32A, 5)     # 12-bit extended ID (810) via AddBlocks!
            _set_leg(2, 1, 0, 219, 1)       # white_shulker_box
            _set_leg(3, 1, 0, 29, 5)        # sticky_piston facing=east

            leg_root = {
                "Width": nbt_short(w),
                "Height": nbt_short(h),
                "Length": nbt_short(l),
                "Materials": nbt_str("Alpha"),
                "WEOffsetX": nbt_int(-2),
                "WEOffsetY": nbt_int(0),
                "WEOffsetZ": nbt_int(-1),
                "WEOriginX": nbt_int(100),
                "WEOriginY": nbt_int(64),
                "WEOriginZ": nbt_int(200),
                "Blocks": nbt_byte_array(bytes(b_arr)),
                "Data": nbt_byte_array(bytes(d_arr)),
                "AddBlocks": nbt_byte_array(bytes(add_arr)),
                "TileEntities": nbt_list(
                    TAG_COMPOUND,
                    [
                        {
                            "id": nbt_str("Chest"),
                            "x": nbt_int(3),
                            "y": nbt_int(0),
                            "z": nbt_int(0),
                            "Items": nbt_list(
                                TAG_COMPOUND,
                                [
                                    {"Slot": nbt_byte(0), "id": nbt_str("minecraft:redstone"), "Count": nbt_byte(16)},
                                    {"Slot": nbt_byte(1), "id": nbt_short(264), "Count": nbt_byte(4)},
                                ],
                            ),
                        }
                    ],
                ),
                "Entities": nbt_list(
                    TAG_COMPOUND,
                    [
                        {
                            "id": nbt_str("MinecartHopper"),
                            "Pos": nbt_list(TAG_DOUBLE, [nbt_double(101.5), nbt_double(65.0), nbt_double(200.5)]),
                            "Motion": nbt_list(TAG_DOUBLE, [nbt_double(0.0), nbt_double(0.0), nbt_double(0.0)]),
                            "Rotation": nbt_list(TAG_FLOAT, [nbt_float(90.0), nbt_float(0.0)]),
                        }
                    ],
                ),
            }
            leg_path = td_p / "classic_alpha.schematic"
            leg_path.write_bytes(write_nbt_bytes("Schematic", leg_root, compress=True))

            leg_insp = inspect_schematic(leg_path)
            self.assertEqual(leg_insp["format"], "legacy_schematic")
            self.assertTrue(leg_insp["has_add_blocks"])
            self.assertEqual(leg_insp["we_offset"], [-2, 0, -1])
            self.assertEqual(leg_insp["block_count"], 8)
            self.assertEqual(leg_insp["tile_entity_count"], 1)
            self.assertEqual(leg_insp["entity_count"], 1)

            for loader_fn in (load_legacy_schematic, load_any_schematic):
                lc = loader_fn(leg_path)
                lbm = {tuple(b["pos"]): b for b in lc["blocks"]}
                self.assertEqual(lbm[(0, 0, 0)]["type"], "stone")
                self.assertEqual(lbm[(1, 0, 0)]["type"], "repeater")
                self.assertEqual(lbm[(1, 0, 0)]["facing"], "east")
                self.assertEqual(lbm[(1, 0, 0)]["delay"], 3)
                self.assertEqual(lbm[(2, 0, 0)]["type"], "dust")
                self.assertEqual(lbm[(2, 0, 0)]["power"], 12)
                self.assertEqual(lbm[(0, 1, 0)]["type"], "comparator")
                self.assertEqual(lbm[(0, 1, 0)]["mode"], "subtract")
                self.assertEqual(lbm[(0, 1, 0)]["facing"], "west")
                self.assertEqual(lbm[(0, 1, 0)]["output"], 15)
                # 12-bit AddBlocks ID 0x32A (810) decoded cleanly!
                self.assertEqual(lbm[(1, 1, 0)]["props"]["legacy_id"], "810")
                self.assertEqual(lbm[(1, 1, 0)]["props"]["legacy_data"], "5")
                self.assertEqual(lbm[(2, 1, 0)]["color"], "white")
                self.assertEqual(lbm[(3, 1, 0)]["type"], "sticky_piston")
                self.assertEqual(lbm[(3, 1, 0)]["facing"], "east")
                self.assertEqual(lc["we_offset"], [-2, 0, -1])
                self.assertEqual(len(lc["inventories"]), 1)
                self.assertEqual(lc["inventories"][0]["pos"], [3, 0, 0])
                inv_items = {s["slot"]: (s["item"], s["count"]) for s in lc["inventories"][0]["slots"]}
                self.assertEqual(inv_items[0], ("redstone", 16))
                self.assertEqual(inv_items[1], ("diamond", 4))
                self.assertEqual(len(lc["entities"]), 1)
                self.assertEqual(lc["entities"][0]["type"], "hopper_minecart")
                self.assertAlmostEqual(lc["entities"][0]["pos"][0], 1.5, places=4)
                self.assertAlmostEqual(lc["entities"][0]["pos"][1], 1.0, places=4)
                self.assertAlmostEqual(lc["entities"][0]["pos"][2], 0.5, places=4)

            # ------------------------------------------------------------------
            # 2. Bedrock .mcstructure round-trip (little-endian uncompressed NBT, 2-layer waterlogging, states, BE, entities)
            # ------------------------------------------------------------------
            be_b = (
                CircuitBuilder("bedrock_roundtrip_w11")
                .floor(0, 0, 5, 2, y=0)
                .dust(0, 1, 0)
                .repeater(1, 1, 0, facing="south", delay=4)
                .comparator(2, 1, 0, facing="north", mode="subtract")
                .observer(3, 1, 0, facing="east", powered=True)
                .sticky_piston(4, 1, 0, facing="up")
                .copper_bulb(5, 1, 0, lit=True)
                .stairs(0, 1, 1, material="oak", facing="west", half="top", waterlogged=True)
                .trapdoor(1, 1, 1, open=True, facing="south", half="top", wood="oak", waterlogged=True)
                .door(2, 1, 1, material="oak", facing="east", half="upper", open=True, hinge="right")
                .lever(3, 1, 1, attached="down", powered=True)
                .chest(4, 1, 1, items=[{"slot": 0, "item": "redstone", "count": 23, "custom_name": "KeyDust"}])
                .sign(5, 1, 1, text=["Bedrock", "Wave11"], back_text=["Back"], waxed=True)
                .minecart("hopper_minecart", (1.5, 2.0, 1.5), items=[{"slot": 0, "item": "iron_ingot", "count": 8}])
                .end_crystal((4.5, 2.0, 0.5), show_bottom=False)
            )
            be_c = be_b.to_dict()
            # Set explicit live dust power & powered flags to verify exact state round-trip
            for blk in be_c["blocks"]:
                if blk["pos"] == [0, 1, 0]:
                    blk["power"] = 11
                elif blk["pos"] == [1, 1, 0]:
                    blk["powered"] = True
                elif blk["pos"] == [2, 1, 0]:
                    blk["output"] = 15
                elif blk["pos"] == [5, 1, 0]:
                    blk["powered"] = True

            mcs_path = td_p / "bedrock_test.mcstructure"
            save_mcstructure(be_c, mcs_path)
            raw_mcs = mcs_path.read_bytes()
            # Must be uncompressed little-endian NBT (starts with TAG_COMPOUND 0x0A, NOT gzip 0x1F 0x8B)
            self.assertEqual(raw_mcs[0], 0x0A)
            self.assertNotEqual(raw_mcs[:2], b"\x1f\x8b")
            _, mcs_nbt = read_nbt_bytes(raw_mcs, little_endian=True)
            self.assertEqual(mcs_nbt["format_version"], 1)
            self.assertEqual(mcs_nbt["structure_world_origin"], [0, 0, 0])
            self.assertEqual(len(mcs_nbt["structure"]["block_indices"]), 2)

            mcs_insp = inspect_schematic(mcs_path)
            self.assertEqual(mcs_insp["format"], "mcstructure")
            self.assertEqual(mcs_insp["waterlogged_count"], 2)
            self.assertEqual(mcs_insp["tile_entity_count"], 2)
            self.assertEqual(mcs_insp["entity_count"], 2)

            for mcs_loader in (load_mcstructure, load_any_schematic):
                mc_loaded = mcs_loader(mcs_path)
                mbm = {tuple(b["pos"]): b for b in mc_loaded["blocks"]}
                self.assertEqual(mbm[(0, 1, 0)]["power"], 11)
                self.assertEqual(mbm[(1, 1, 0)]["facing"], "south")
                self.assertEqual(mbm[(1, 1, 0)]["delay"], 4)
                self.assertTrue(mbm[(1, 1, 0)]["powered"])
                self.assertEqual(mbm[(2, 1, 0)]["facing"], "north")
                self.assertEqual(mbm[(2, 1, 0)]["mode"], "subtract")
                self.assertEqual(mbm[(2, 1, 0)]["output"], 15)
                self.assertEqual(mbm[(3, 1, 0)]["facing"], "east")
                self.assertTrue(mbm[(3, 1, 0)]["powered"])
                self.assertEqual(mbm[(4, 1, 0)]["type"], "sticky_piston")
                self.assertEqual(mbm[(4, 1, 0)]["facing"], "up")
                self.assertTrue(mbm[(5, 1, 0)]["lit"])
                self.assertTrue(mbm[(5, 1, 0)]["powered"])
                self.assertEqual(mbm[(0, 1, 1)]["props"]["facing"], "west")
                self.assertEqual(mbm[(0, 1, 1)]["props"]["half"], "top")
                self.assertTrue(mbm[(1, 1, 1)]["open"])
                self.assertEqual(mbm[(1, 1, 1)]["props"]["half"], "top")
                self.assertTrue(mbm[(2, 1, 1)]["open"])
                self.assertEqual(mbm[(2, 1, 1)]["props"]["half"], "upper")
                self.assertEqual(mbm[(2, 1, 1)]["props"]["hinge"], "right")
                self.assertTrue(mbm[(3, 1, 1)]["powered"])
                # 2-layer waterlogging round-trip!
                self.assertEqual(sorted(mc_loaded["waterlogged"]), [[0, 1, 1], [1, 1, 1]])
                # Container items + Sign text + Entities round-trip!
                self.assertEqual(len(mc_loaded["inventories"]), 1)
                self.assertEqual(mc_loaded["inventories"][0]["pos"], [4, 1, 1])
                self.assertEqual(mc_loaded["inventories"][0]["slots"][0]["item"], "redstone")
                self.assertEqual(mc_loaded["inventories"][0]["slots"][0]["count"], 23)
                self.assertEqual(mc_loaded["inventories"][0]["slots"][0]["custom_name"], "KeyDust")
                self.assertEqual(mbm[(5, 1, 1)]["sign_text"]["front"][:2], ["Bedrock", "Wave11"])
                self.assertEqual(mbm[(5, 1, 1)]["sign_text"]["back"][0], "Back")
                self.assertTrue(mbm[(5, 1, 1)]["sign_text"]["waxed"])
                ent_by_t = {e["type"]: e for e in mc_loaded["entities"]}
                self.assertIn("hopper_minecart", ent_by_t)
                self.assertEqual(ent_by_t["hopper_minecart"]["items"][0]["item"], "iron_ingot")
                self.assertEqual(ent_by_t["hopper_minecart"]["items"][0]["count"], 8)
                self.assertIn("end_crystal", ent_by_t)
                self.assertFalse(ent_by_t["end_crystal"]["show_bottom"])

            # ------------------------------------------------------------------
            # 3. Negative-size multi-region .litematic TE & Entity normalization + entity-only safe load + format names
            # ------------------------------------------------------------------
            # Region A: Position=(10, 5, 10), Size=(-4, -2, -3) -> min-corner ox=7, oy=4, oz=8, ax=4, ay=2, az=3
            reg_a_indices = [0] * (4 * 2 * 3)
            # Place stone at local (0,0,0) -> world (7,4,8) and chest at local (1,0,1) -> world (8,4,9)
            reg_a_indices[0] = 1
            reg_a_indices[(0 * 3 + 1) * 4 + 1] = 2
            reg_b_indices = [1, 0, 0, 0]  # 2x1x2 at Position=(12,4,8) -> lamp at world (12,4,8)

            neg_lite_root = {
                "MinecraftDataVersion": nbt_int(4189),
                "Version": nbt_int(7),
                "SubVersion": nbt_int(1),
                "Metadata": {
                    "Author": nbt_str("RSEngineMC"),
                    "Name": nbt_str("neg_multi_region"),
                    "EnclosingSize": {"x": nbt_int(7), "y": nbt_int(2), "z": nbt_int(3)},
                    "RegionCount": nbt_int(2),
                    "TotalBlocks": nbt_int(3),
                    "TotalVolume": nbt_int(42),
                },
                "Regions": {
                    "neg_reg": {
                        "Position": {"x": nbt_int(10), "y": nbt_int(5), "z": nbt_int(10)},
                        "Size": {"x": nbt_int(-4), "y": nbt_int(-2), "z": nbt_int(-3)},
                        "BlockStatePalette": nbt_list(
                            TAG_COMPOUND,
                            [
                                {"Name": nbt_str("minecraft:air")},
                                {"Name": nbt_str("minecraft:stone")},
                                {"Name": nbt_str("minecraft:chest"), "Properties": {"facing": nbt_str("north")}},
                            ],
                        ),
                        "BlockStates": nbt_long_array(_pack_litematica_states(reg_a_indices, 2)),
                        # Position-relative negative TE: px+(-2)=8, py+(-1)=4, pz+(-1)=9 -> matches chest at (8,4,9)!
                        "TileEntities": nbt_list(
                            TAG_COMPOUND,
                            [
                                {
                                    "id": nbt_str("minecraft:chest"),
                                    "x": nbt_int(-2),
                                    "y": nbt_int(-1),
                                    "z": nbt_int(-1),
                                    "Items": nbt_list(
                                        TAG_COMPOUND,
                                        [{"Slot": nbt_byte(0), "id": nbt_str("minecraft:emerald"), "count": nbt_int(7)}],
                                    ),
                                }
                            ],
                        ),
                        # Position-relative negative Entity: px+(-1.5)=8.5, py+(-0.5)=4.5, pz+(-0.5)=9.5
                        "Entities": nbt_list(
                            TAG_COMPOUND,
                            [
                                {
                                    "id": nbt_str("minecraft:armor_stand"),
                                    "Pos": nbt_list(TAG_DOUBLE, [nbt_double(-1.5), nbt_double(-0.5), nbt_double(-0.5)]),
                                }
                            ],
                        ),
                        "PendingBlockTicks": nbt_list(
                            TAG_COMPOUND,
                            [{"x": nbt_int(0), "y": nbt_int(0), "z": nbt_int(0)}, {"x": nbt_int(1), "y": nbt_int(0), "z": nbt_int(0)}],
                        ),
                        "PendingFluidTicks": nbt_list(TAG_COMPOUND, [{"x": nbt_int(0), "y": nbt_int(0), "z": nbt_int(0)}]),
                    },
                    "pos_reg": {
                        "Position": {"x": nbt_int(12), "y": nbt_int(4), "z": nbt_int(8)},
                        "Size": {"x": nbt_int(2), "y": nbt_int(1), "z": nbt_int(2)},
                        "BlockStatePalette": nbt_list(
                            TAG_COMPOUND,
                            [{"Name": nbt_str("minecraft:air")}, {"Name": nbt_str("minecraft:redstone_lamp")}],
                        ),
                        "BlockStates": nbt_long_array(_pack_litematica_states(reg_b_indices, 2)),
                        "TileEntities": nbt_list(TAG_COMPOUND, []),
                        "Entities": nbt_list(TAG_COMPOUND, []),
                        "PendingBlockTicks": nbt_list(TAG_COMPOUND, []),
                        "PendingFluidTicks": nbt_list(TAG_COMPOUND, []),
                    },
                },
            }
            neg_lite_path = td_p / "neg_multi.litematic"
            neg_lite_path.write_bytes(write_nbt_bytes("", neg_lite_root, compress=True))

            neg_insp = inspect_schematic(neg_lite_path)
            self.assertEqual(neg_insp["format"], "litematic")
            self.assertEqual(neg_insp["region_count"], 2)
            self.assertEqual(neg_insp["region_names"], ["neg_reg", "pos_reg"])
            self.assertEqual(neg_insp["pending_block_ticks"], 2)
            self.assertEqual(neg_insp["pending_fluid_ticks"], 1)

            neg_c = load_litematic(neg_lite_path)
            nbm = {tuple(b["pos"]): b for b in neg_c["blocks"]}
            # World min is (7, 4, 8), so chest at (8,4,9) -> normalized (1,0,1), lamp at (12,4,8) -> (5,0,0)
            self.assertIn((0, 0, 0), nbm)
            self.assertIn((1, 0, 1), nbm)
            self.assertEqual(nbm[(1, 0, 1)]["kind"], "chest")
            self.assertIn((5, 0, 0), nbm)
            self.assertEqual(nbm[(5, 0, 0)]["type"], "lamp")
            self.assertEqual(len(neg_c["inventories"]), 1)
            self.assertEqual(neg_c["inventories"][0]["pos"], [1, 0, 1])
            self.assertEqual(neg_c["inventories"][0]["slots"][0]["item"], "emerald")
            self.assertEqual(neg_c["inventories"][0]["slots"][0]["count"], 7)
            self.assertEqual(len(neg_c["entities"]), 1)
            epos_n = neg_c["entities"][0]["pos"]
            self.assertAlmostEqual(epos_n[0], 1.5, places=4)
            self.assertAlmostEqual(epos_n[1], 0.5, places=4)
            self.assertAlmostEqual(epos_n[2], 1.5, places=4)

            # Entity-only / 0-block .litematic safe load
            ent_only_root = {
                "MinecraftDataVersion": nbt_int(4189),
                "Version": nbt_int(7),
                "Metadata": {
                    "Name": nbt_str("entity_only"),
                    "EnclosingSize": {"x": nbt_int(2), "y": nbt_int(2), "z": nbt_int(2)},
                    "TotalBlocks": nbt_int(0),
                    "TotalVolume": nbt_int(8),
                },
                "Regions": {
                    "only_ents": {
                        "Position": {"x": nbt_int(10), "y": nbt_int(20), "z": nbt_int(30)},
                        "Size": {"x": nbt_int(2), "y": nbt_int(2), "z": nbt_int(2)},
                        "BlockStatePalette": nbt_list(TAG_COMPOUND, [{"Name": nbt_str("minecraft:air")}]),
                        "BlockStates": nbt_long_array(_pack_litematica_states([0] * 8, 2)),
                        "TileEntities": nbt_list(TAG_COMPOUND, []),
                        "Entities": nbt_list(
                            TAG_COMPOUND,
                            [{"id": nbt_str("minecraft:armor_stand"), "Pos": nbt_list(TAG_DOUBLE, [nbt_double(1.5), nbt_double(0.0), nbt_double(1.5)])}],
                        ),
                    }
                },
            }
            ent_only_path = td_p / "entity_only.litematic"
            ent_only_path.write_bytes(write_nbt_bytes("", ent_only_root, compress=True))
            eo_c = load_litematic(ent_only_path)
            self.assertEqual(eo_c["blocks"], [])
            self.assertEqual(len(eo_c["entities"]), 1)
            self.assertAlmostEqual(eo_c["entities"][0]["pos"][0], 1.5, places=4)

            # Verify exact `format` reporting across all 7 formats in inspect_schematic()
            xor = self.engine.get_template("xor_gate")
            p_v2 = td_p / "f_v2.schem"
            p_v3 = td_p / "f_v3.schem"
            p_nbt = td_p / "f.nbt"
            p_json = td_p / "f.json"
            export_sponge_schem(xor, p_v2, version=2)
            export_sponge_schem(xor, p_v3, version=3)
            save_structure_nbt(xor, p_nbt)
            p_json.write_text(json.dumps(xor), encoding="utf-8")
            self.assertEqual(inspect_schematic(p_v2)["format"], "schem_v2")
            self.assertEqual(inspect_schematic(p_v3)["format"], "schem_v3")
            self.assertEqual(inspect_schematic(p_nbt)["format"], "structure_nbt")
            self.assertEqual(inspect_schematic(p_json)["format"], "json")

            # ------------------------------------------------------------------
            # 4. SDK Transforms (rotate/mirror/translate/crop), diff_bom, Wave 11 DSL & items_for_signal_strength
            # ------------------------------------------------------------------
            w11_b = (
                CircuitBuilder("w11_dsl_showcase")
                .floor(0, 0, 4, 2, y=0)
                .beacon(0, 1, 0)
                .conduit(1, 1, 0, waterlogged=True)
                .sculk_catalyst(2, 1, 0, bloom=True)
                .big_dripleaf_stem(3, 1, 0, facing="east", waterlogged=True)
                .big_dripleaf(3, 2, 0, facing="east", tilt="partial")
                .trial_spawner(4, 1, 0, ominous=True)
                .vault(0, 1, 1, facing="south", ominous=True)
                .emerald_block(1, 1, 1)
                .repeater(2, 1, 1, facing="east", delay=2)
                .chest(3, 1, 1, items=[("diamond", 4)])
                .input_lever("A", 0, 1, 2)
                .output_lamp("Y", 4, 1, 2)
                .end_crystal((1.5, 2.0, 1.5), show_bottom=False)
                .furnace_minecart((2.5, 2.0, 1.5), fuel=600)
            )
            w11_c = w11_b.to_dict()
            w11_types = {b["type"] for b in w11_c["blocks"]}
            for req_t in ("beacon", "conduit", "sculk_catalyst", "big_dripleaf", "big_dripleaf_stem", "trial_spawner", "vault", "emerald_block"):
                self.assertIn(req_t, w11_types)
            w11_ents = {e["type"] for e in w11_c["entities"]}
            self.assertIn("end_crystal", w11_ents)
            self.assertIn("furnace_minecart", w11_ents)

            # rotate_circuit 90 -> repeater east becomes south; 4x90 is identity on facing!
            r90 = rotate_circuit(w11_c, degrees=90)
            r90_rep = next(b for b in r90["blocks"] if b["type"] == "repeater")
            self.assertEqual(r90_rep["facing"], "south")
            r360 = rotate_circuit(rotate_circuit(r90, 90), 180)
            self.assertEqual(next(b for b in r360["blocks"] if b["type"] == "repeater")["facing"], "east")

            # mirror_circuit X -> repeater east becomes west
            mx = mirror_circuit(w11_c, axis="x")
            self.assertEqual(next(b for b in mx["blocks"] if b["type"] == "repeater")["facing"], "west")

            # translate_circuit
            tr = translate_circuit(w11_c, dx=10, dy=5, dz=-3)
            self.assertEqual(min(b["pos"][0] for b in tr["blocks"]), 10)
            self.assertEqual(min(b["pos"][1] for b in tr["blocks"]), 5)
            self.assertEqual(min(b["pos"][2] for b in tr["blocks"]), -3)

            # crop_circuit with normalize_origin=True crops blocks, waterlogged, inventories, entities & ports
            cropped = crop_circuit(w11_c, (1, 1, 0), (3, 2, 1), normalize_origin=True)
            self.assertEqual(min(b["pos"][0] for b in cropped["blocks"]), 0)
            self.assertEqual(min(b["pos"][1] for b in cropped["blocks"]), 0)
            self.assertEqual(min(b["pos"][2] for b in cropped["blocks"]), 0)
            self.assertEqual(max(b["pos"][0] for b in cropped["blocks"]), 2)
            self.assertIn([0, 0, 0], cropped["waterlogged"])  # conduit shifted from (1,1,0) -> (0,0,0)
            self.assertEqual(cropped["inventories"][0]["pos"], [2, 0, 1])  # chest shifted from (3,1,1) -> (2,0,1)
            self.assertEqual(cropped["inputs"], [])  # input A at (0,1,2) cropped out
            self.assertEqual(cropped["outputs"], [])  # output Y at (4,1,2) cropped out
            self.assertEqual(len(cropped["entities"]), 2)  # both entities inside [1..3, 1..2, 0..1]

            # diff_bom
            w11_mod = (
                CircuitBuilder.from_dict(w11_c)
                .emerald_block(4, 1, 1)
                .block(4, 2, 1, "gold_block")
                .air(0, 1, 0)  # remove beacon
                .to_dict()
            )
            db = diff_bom(w11_c, w11_mod)
            self.assertEqual({r["item"]: r["delta"] for r in db["added"]}, {"gold_block": 1})
            self.assertEqual({r["item"]: r["delta"] for r in db["removed"]}, {"beacon": -1})
            self.assertEqual({r["item"]: r["delta"] for r in db["changed"]}, {"emerald_block": 1})
            self.assertEqual(db["net_block_delta"], 1)
            self.assertIn("BOM Diff", db["markdown"])

            # items_for_signal_strength verified against LIVE Rust engine for SS 0..15 across 5, 9, 27 slots!
            for c_kind, n_slots in (("hopper", 5), ("dropper", 9), ("barrel", 27)):
                for target_ss in range(0, 16):
                    calc = items_for_signal_strength(target_ss, slots=n_slots, max_stack=64, item="minecraft:redstone")
                    self.assertEqual(calc["signal_strength"], target_ss, f"{c_kind} ss={target_ss}")
                    self.assertEqual(calc["slots"], n_slots)
                    cb = CircuitBuilder(f"ss_{c_kind}_{target_ss}").floor(0, 0, 2, 0, y=0)
                    if c_kind == "hopper":
                        cb.hopper(0, 1, 0, facing="down")
                    elif c_kind == "dropper":
                        cb.dropper(0, 1, 0, facing="north")
                    else:
                        cb.barrel(0, 1, 0, facing="up")
                    if calc["slot_entries"]:
                        cb.set_inventory(0, 1, 0, calc["slot_entries"], size=n_slots)
                    cb.comparator(1, 1, 0, facing="east").output_dust("Y", 2, 1, 0, analog=True)
                    sim_ss = self.engine.simulate(cb.to_dict(), ticks=6)
                    self.assertEqual(
                        sim_ss["outputs"]["Y"],
                        target_ss,
                        f"Live Rust engine mismatch for {c_kind} ({n_slots} slots) target SS={target_ss}, items={calc['total_items']}",
                    )

            # ------------------------------------------------------------------
            # 5. Visualizer: render_six_view_svg & power_heatmap=True
            # ------------------------------------------------------------------
            sim_xor = self.engine.simulate(xor, ticks=10, inputs={"A": 1, "B": 0})
            live_xor = sim_xor["final_circuit"]
            svg_hm = render_isometric_svg(live_xor, power_heatmap=True, gt=10)
            ET.fromstring(svg_hm)
            self.assertIn("HEATMAP", svg_hm)
            self.assertIn("rgba(71,85,105,0.24)", svg_hm)  # faded muted structural slate
            self.assertIn("SS15", svg_hm)

            svg_6v = render_six_view_svg(live_xor, power_heatmap=True, qc_links=True, gt=10)
            ET.fromstring(svg_6v)
            for view_lbl in ("Top (+Y)", "Front (South)", "Right (East)", "Left (West)", "Iso 0° (NE)", "Iso 180° (SW)"):
                self.assertIn(view_lbl, svg_6v)
            self.assertIn("6-View Verification Sheet", svg_6v)
            self.assertIn("POWER HEATMAP", svg_6v)
            self.assertIn('class="six-view-legend"', svg_6v)
            self.assertIn("IN:", svg_6v)
            self.assertIn("OUT:", svg_6v)

            # ------------------------------------------------------------------
            # 6. MCP Wave 11: diff_bom, rotate, mirror, crop, items_for_ss, six_view, parity_matrix, bench.batch, .mcstructure
            # ------------------------------------------------------------------
            cat_names = {it["name"] for it in API_CATALOG}
            for req_cat in (
                "circuit.diff_bom",
                "circuit.rotate",
                "circuit.mirror",
                "circuit.crop",
                "circuit.items_for_ss",
                "viz.six_view",
                "verify.parity_matrix",
                "bench.batch",
            ):
                self.assertIn(req_cat, cat_names)
            leg_by_name = {t["name"]: t for t in LEGACY_TOOLS}
            self.assertIn("mcstructure", leg_by_name["rs_export"]["inputSchema"]["properties"]["format"]["enum"])
            self.assertIn("rs_six_view", leg_by_name)

            srv = RedstoneMcpServer(mode="code", engine=self.engine)
            try:
                srv.circuits["w11_a"] = w11_c
                srv.circuits["w11_b"] = w11_mod
                srv.circuits["w11_xor"] = xor
                srv.circuits["w11_tff"] = self.engine.get_template("sticky_piston_tff")
                mcs_mcp_out = str(td_p / "mcp_export.mcstructure").replace("\\", "/")

                exec_w11 = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 511,
                        "method": "tools/call",
                        "params": {
                            "name": "execute",
                            "arguments": {
                                "code": (
                                    "db = rs.circuit.diff_bom('w11_a', 'w11_b')\n"
                                    "rot = rs.circuit.rotate('w11_a', degrees=90, save_as='w11_r90')\n"
                                    "mir = rs.circuit.mirror('w11_a', axis='x', save_as='w11_mx')\n"
                                    "crp = rs.circuit.crop('w11_a', (1, 1, 0), (3, 2, 1), normalize_origin=True, save_as='w11_crp')\n"
                                    "ss11 = rs.circuit.items_for_ss(11, slots=5)\n"
                                    "sv = rs.viz.six_view('w11_xor', gt=8, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}], power_heatmap=True, attach=True)\n"
                                    "pm_xor = rs.verify.parity_matrix('w11_xor', spec='Y = A ^ B', versions=['java_1_21_4', 'java_26_1', 'bedrock_1_21'], ticks=16)\n"
                                    "pm_tff = rs.verify.parity_matrix('w11_tff', versions=['java_1_21_4', 'bedrock_1_21'], ticks=16, actions=[{'gt': 0, 'type': 'set_input', 'port': 'PULSE', 'value': 1}])\n"
                                    "bb = rs.bench.batch(['not_gate', 'xor_gate', 'half_adder'], ticks=10000)\n"
                                    f"exp_m = rs.io.export('w11_xor', 'mcstructure', '{mcs_mcp_out}')\n"
                                    f"insp_m = rs.io.inspect('{mcs_mcp_out}')\n"
                                    f"load_m = rs.io.load('{mcs_mcp_out}')\n"
                                    "result = {\n"
                                    "    'db_delta': db['net_block_delta'], 'rot_deg': rot['degrees'], 'mir_axis': mir['axis'],\n"
                                    "    'crp_min': crp['bounds']['min'], 'ss11_items': ss11['total_items'],\n"
                                    "    'sv_attached': sv['image_attached'], 'sv_views': len(sv['views']),\n"
                                    "    'pm_xor_spec': pm_xor['all_spec_verified'], 'pm_xor_rows': len(pm_xor['matrix']),\n"
                                    "    'pm_tff_ident': pm_tff['all_identical_behavior'], 'pm_tff_port': len(pm_tff['portability_findings']),\n"
                                    "    'bb_count': bb['count'], 'bb_fast': bb['fastest_jit'],\n"
                                    "    'exp_fmt': exp_m['format'], 'insp_fmt': insp_m['format'], 'load_blocks': len(load_m['blocks']),\n"
                                    "}\n"
                                )
                            },
                        },
                    }
                )
                self.assertFalse(exec_w11["result"]["isError"], exec_w11)
                r11 = exec_w11["result"]["structuredContent"]["result"]
                self.assertEqual(r11["db_delta"], 1)
                self.assertEqual(r11["rot_deg"], 90)
                self.assertEqual(r11["mir_axis"], "x")
                self.assertEqual(r11["crp_min"], [0, 0, 0])
                self.assertEqual(r11["ss11_items"], 229)  # ceil(10 * 320 / 14) = 229!
                self.assertTrue(r11["sv_attached"])
                self.assertEqual(r11["sv_views"], 6)
                self.assertTrue(r11["pm_xor_spec"])
                self.assertEqual(r11["pm_xor_rows"], 3)
                self.assertFalse(r11["pm_tff_ident"])  # Java 1-tick sticky piston spit diverges from Bedrock!
                self.assertGreater(r11["pm_tff_port"], 0)
                self.assertEqual(r11["bb_count"], 3)
                self.assertIsNotNone(r11["bb_fast"])
                self.assertEqual(r11["exp_fmt"], "mcstructure")
                self.assertEqual(r11["insp_fmt"], "mcstructure")
                self.assertEqual(r11["load_blocks"], len(xor["blocks"]))
                # Verify real SVG image attachment from rs.viz.six_view
                imgs11 = [b for b in exec_w11["result"]["content"] if b.get("type") == "image"]
                self.assertEqual(len(imgs11), 1)
                ET.fromstring(base64.b64decode(imgs11[0]["data"]).decode("utf-8"))
            finally:
                srv.close()

            # ------------------------------------------------------------------
            # 7. CLI Wave 11: diff, transform, convert (.mcstructure + .schematic), render-svg --six-view --power-heatmap
            # ------------------------------------------------------------------
            def _run_cli(argv: list[str]) -> str:
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rs_cli.main(argv)
                return buf.getvalue()

            a_json = td_p / "cli_a.json"
            b_json = td_p / "cli_b.json"
            a_json.write_text(json.dumps(w11_c), encoding="utf-8")
            b_json.write_text(json.dumps(w11_mod), encoding="utf-8")

            # rsforge diff --bom --out-svg --json
            diff_svg_p = td_p / "cli_diff.svg"
            cli_diff = json.loads(_run_cli(["diff", str(a_json), str(b_json), "--bom", "--out-svg", str(diff_svg_p), "--json"]))
            self.assertFalse(cli_diff["identical"])
            self.assertEqual(cli_diff["bom_diff"]["net_block_delta"], 1)
            self.assertTrue(diff_svg_p.exists())
            ET.fromstring(diff_svg_p.read_text(encoding="utf-8"))

            # rsforge transform --rotate --mirror --translate --crop --normalize-origin --json
            xf_out = td_p / "cli_xf.json"
            cli_xf = json.loads(
                _run_cli([
                    "transform", str(a_json),
                    "--out", str(xf_out),
                    "--rotate", "90",
                    "--mirror", "x",
                    "--translate", "5", "2", "3",
                    "--crop", "-20", "0", "-20", "20", "10", "20",
                    "--normalize-origin",
                    "--json",
                ])
            )
            self.assertEqual(cli_xf["rotate"], 90)
            self.assertEqual(cli_xf["mirror"], "x")
            self.assertEqual(cli_xf["bounds"]["min"], [0, 0, 0])
            self.assertEqual(cli_xf["blocks"], len(w11_c["blocks"]))

            # rsforge convert to/from .mcstructure & from legacy .schematic
            cli_mcs = td_p / "cli_xor.mcstructure"
            cli_mcs_back = td_p / "cli_xor_back.json"
            cli_leg_back = td_p / "cli_leg_back.json"
            cv1 = json.loads(_run_cli(["convert", "xor_gate", str(cli_mcs), "--json"]))
            self.assertEqual(cv1["format"], "mcstructure")
            cv2 = json.loads(_run_cli(["convert", str(cli_mcs), str(cli_mcs_back), "--json"]))
            self.assertEqual(cv2["blocks"], len(xor["blocks"]))
            cv3 = json.loads(_run_cli(["convert", str(leg_path), str(cli_leg_back), "--json"]))
            self.assertEqual(cv3["blocks"], 8)

            # rsforge render-svg --six-view --power-heatmap
            cli_6v = td_p / "cli_six_view.svg"
            r_6v = json.loads(
                _run_cli(["render-svg", "xor_gate", "--six-view", "--power-heatmap", "--out", str(cli_6v), "--json"])
            )
            self.assertTrue(r_6v["power_heatmap"])
            self.assertEqual(len(r_6v["views"]), 6)
            self.assertTrue(cli_6v.exists())
            cli_6v_xml = cli_6v.read_text(encoding="utf-8")
            ET.fromstring(cli_6v_xml)
            self.assertIn("6-View Verification Sheet", cli_6v_xml)
            self.assertIn("POWER HEATMAP", cli_6v_xml)

    def test_33_wave12_mcfunction_schematics_sdk_visualizer_cli(self):
        """Test #33: Wave 12 SNBT & bidirectional .mcfunction, 8 schematic parity fixes,
        beacons/conduits analysis, run_until breakpoints, find_blocks/auto_ports,
        wiring schematic & beacon/conduit visualizer, MCP & CLI upgrades."""
        import base64
        import contextlib
        import io
        import xml.etree.ElementTree as ET

        from rsforge import (
            CircuitBuilder,
            auto_ports,
            cli as rs_cli,
            export_mcfunction,
            export_sponge_schem,
            find_blocks,
            inspect_schematic,
            load_any_schematic,
            load_litematic,
            load_mcfunction,
            load_mcstructure,
            load_schem,
            load_structure_nbt,
            parse_mcfunction,
            parse_snbt,
            render_isometric_svg,
            render_six_view_svg,
            render_wiring_schematic_svg,
            save_litematic,
            save_mcstructure,
            save_structure_nbt,
            to_minecraft_blockstate,
        )
        from rsforge.mcp_server import API_CATALOG, LEGACY_TOOLS, RedstoneMcpServer
        from rsforge.schematics import read_nbt_bytes

        # ------------------------------------------------------------------
        # 1. Pure-Python Recursive-Descent parse_snbt
        # ------------------------------------------------------------------
        snbt_sample = (
            '{ByteVal:12b, ShortVal:-3s, IntVal:42, LongVal:100L, FltVal:1.5f, DblVal:2.5d, '
            'FlagT:true, FlagF:false, SingleQ:\'hello\\\'world\', DoubleQ:"line1\\n\\"quoted\\"\\u0041", '
            'Unquoted:oak_planks, ByteArr:[B; 1b, 0b, -1b], IntArr:[I; 10, -20, 30], LongArr:[L; 1L, 9999999999L], '
            'EmptyArr:[I;], '
            'Items:[{Slot:0b,id:"minecraft:diamond",count:64,components:{"minecraft:custom_name":"\\"Gem\\""}}], '
            'Book:{id:"minecraft:written_book",count:1,components:{"minecraft:written_book_content":{title:{raw:"Tome"},author:"Arch",pages:[{raw:"P1"},{raw:"P2"}]}}}, '
            'RecordItem:{id:"minecraft:music_disc_pigstep",count:1}, '
            'HandItems:[{id:"minecraft:emerald",count:1},{}], '
            'front_text:{color:"black",has_glowing_text:0b,messages:["\\"Line 1\\"","\\"Line 2\\"","\\"\\"","\\"\\""]}}'
        )
        parsed = parse_snbt(snbt_sample)
        self.assertEqual(parsed["ByteVal"], 12)
        self.assertEqual(parsed["ShortVal"], -3)
        self.assertEqual(parsed["IntVal"], 42)
        self.assertEqual(parsed["LongVal"], 100)
        self.assertAlmostEqual(parsed["FltVal"], 1.5)
        self.assertAlmostEqual(parsed["DblVal"], 2.5)
        self.assertIs(parsed["FlagT"], True)
        self.assertIs(parsed["FlagF"], False)
        self.assertEqual(parsed["SingleQ"], "hello'world")
        self.assertEqual(parsed["DoubleQ"], 'line1\n"quoted"A')
        self.assertEqual(parsed["Unquoted"], "oak_planks")
        self.assertEqual(parsed["ByteArr"], [1, 0, -1])
        self.assertEqual(parsed["IntArr"], [10, -20, 30])
        self.assertEqual(parsed["LongArr"], [1, 9999999999])
        self.assertEqual(parsed["EmptyArr"], [])
        self.assertEqual(parsed["Items"][0]["id"], "minecraft:diamond")
        self.assertEqual(parsed["Items"][0]["components"]["minecraft:custom_name"], '"Gem"')
        self.assertEqual(parsed["Book"]["components"]["minecraft:written_book_content"]["author"], "Arch")
        self.assertEqual(parsed["RecordItem"]["id"], "minecraft:music_disc_pigstep")
        self.assertEqual(parsed["HandItems"][0]["id"], "minecraft:emerald")
        self.assertEqual(parsed["HandItems"][1], {})
        self.assertEqual(len(parsed["front_text"]["messages"]), 4)

        # ------------------------------------------------------------------
        # 2. Bidirectional .mcfunction Parser, compress_fill, inspect & safety guard
        # ------------------------------------------------------------------
        mcf_src = (
            CircuitBuilder("mcf_roundtrip")
            .fill_box((0, 0, 0), (5, 0, 2), "smooth_stone")
            .lever(0, 1, 0, powered=True)
            .dust(1, 1, 0)
            .lamp(2, 1, 0, lit=True)
            .chest(3, 1, 0, items=[{"slot": 0, "item": "diamond", "count": 12, "custom_name": "Star"}])
            .lectern(4, 1, 0, page=2, pages=7, book_title="Spec", book_author="Dev")
            .sign(5, 1, 0, text=["Hello World", "Wave 12"], back_text=["Back"], wood="oak", waxed=True)
            .rail(0, 1, 2, kind="powered", axis="east_west", waterlogged=True)
            .allay((2.5, 2.0, 1.5), allay_held_item="amethyst_shard", items=[{"slot": 0, "item": "gold_ingot", "count": 3}], on_fire=40)
            .minecart("hopper_minecart", (0.5, 1.2, 2.5), items=[{"slot": 0, "item": "redstone", "count": 7}])
            .to_dict()
        )
        mcf_plain = export_mcfunction(mcf_src, include_nbt=True, compress_fill=False)
        mcf_comp = export_mcfunction(mcf_src, include_nbt=True, compress_fill=True)
        plain_cmds = [ln for ln in mcf_plain.splitlines() if ln.strip() and not ln.strip().startswith("#")]
        comp_cmds = [ln for ln in mcf_comp.splitlines() if ln.strip() and not ln.strip().startswith("#")]
        self.assertLess(len(comp_cmds), len(plain_cmds))
        self.assertTrue(any(ln.startswith("fill ") and "smooth_stone" in ln for ln in comp_cmds))

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            mcf_path = td_p / "roundtrip.mcfunction"
            mcf_path.write_text(mcf_comp, encoding="utf-8")

            insp_mcf = inspect_schematic(mcf_path)
            self.assertEqual(insp_mcf["format"], "mcfunction")
            self.assertEqual(insp_mcf["block_count"], len(mcf_src["blocks"]))
            self.assertEqual(insp_mcf["entity_count"], 2)
            self.assertGreaterEqual(insp_mcf["commands"]["fill"], 2)
            self.assertGreaterEqual(insp_mcf["commands"]["setblock"], 5)
            self.assertEqual(insp_mcf["commands"]["summon"], 2)

            loaded_mcf = load_any_schematic(mcf_path)
            loaded_mcf2 = load_mcfunction(mcf_path)
            self.assertEqual(len(loaded_mcf["blocks"]), len(mcf_src["blocks"]))
            self.assertEqual(len(loaded_mcf2["blocks"]), len(mcf_src["blocks"]))
            bm_mcf = {tuple(b["pos"]): b for b in loaded_mcf["blocks"]}
            im_mcf = {tuple(iv["pos"]): iv for iv in loaded_mcf.get("inventories", [])}
            self.assertEqual(im_mcf[(3, 1, 0)]["slots"][0]["item"], "diamond")
            self.assertEqual(im_mcf[(3, 1, 0)]["slots"][0]["custom_name"], "Star")
            self.assertEqual(bm_mcf[(4, 1, 0)]["page"], 2)
            self.assertEqual(bm_mcf[(4, 1, 0)]["pages"], 7)
            self.assertEqual(bm_mcf[(4, 1, 0)]["book_title"], "Spec")
            self.assertEqual(bm_mcf[(5, 1, 0)]["sign_text"]["front"][:2], ["Hello World", "Wave 12"])
            self.assertIn([0, 1, 2], loaded_mcf.get("waterlogged", []))
            self.assertEqual(len(loaded_mcf["inputs"]), 1)
            self.assertEqual(len(loaded_mcf["outputs"]), 1)
            ents_mcf = loaded_mcf.get("entities", [])
            allay_m = [e for e in ents_mcf if e.get("mob") == "allay"][0]
            self.assertEqual(allay_m["held_item"]["item"], "amethyst_shard")
            self.assertEqual(allay_m["items"][0]["item"], "gold_ingot")
            self.assertTrue(allay_m["on_fire"])
            cart_m = [e for e in ents_mcf if e.get("type") == "hopper_minecart"][0]
            self.assertEqual(cart_m["items"][0]["item"], "redstone")

            # Hand-written .mcfunction: comments, leading '/', relative & absolute coords, keep/hollow/outline/replace filter
            custom_mcf = "\n".join(
                [
                    "# Custom test script",
                    "",
                    "/fill 10 20 30 12 22 32 minecraft:stone hollow",
                    "/setblock 11 21 31 minecraft:gold_block keep",
                    "/setblock 11 21 31 minecraft:diamond_block keep",  # must be skipped by keep!
                    "fill 10 20 30 12 20 32 minecraft:iron_block replace minecraft:stone",
                    "/summon minecraft:allay 11.5 21.5 31.5 {HandItems:[{id:\"minecraft:emerald\",count:1},{}]}",
                ]
            )
            c_custom = parse_mcfunction(custom_mcf, name="custom_mcf")
            bm_c = {tuple(b["pos"]): b for b in c_custom["blocks"]}
            # Hollow 3x3x3 = 26 shell blocks + 1 gold_block inside = 27 total, min-corner normalized to (0,0,0)
            self.assertEqual(len(bm_c), 27)
            self.assertEqual(bm_c[(1, 1, 1)]["type"], "gold_block")
            self.assertEqual(bm_c[(0, 0, 0)]["type"], "iron_block")
            self.assertEqual(bm_c[(0, 2, 0)]["type"], "stone")
            self.assertAlmostEqual(c_custom["entities"][0]["pos"][0], 1.5)
            self.assertEqual(c_custom["entities"][0]["held_item"]["item"], "emerald")

            # Safety volume guard (> 250,000 blocks rejected)
            with self.assertRaises(ValueError):
                parse_mcfunction("fill 0 0 0 100 100 100 minecraft:stone")

            # ------------------------------------------------------------------
            # 3. All 8 Schematic Parity Fixes (.schem v3 / .litematic / .nbt / .mcstructure)
            # ------------------------------------------------------------------
            # Check to_minecraft_blockstate for Bugs 2, 3, 4
            self.assertEqual(
                to_minecraft_blockstate({"type": "sponge"}, waterlogged=True),
                "minecraft:sponge",
            )
            self.assertEqual(
                to_minecraft_blockstate({"type": "wet_sponge"}, waterlogged=True),
                "minecraft:wet_sponge",
            )
            self.assertEqual(
                to_minecraft_blockstate({"type": "redstone_ore", "lit": True}, waterlogged=True),
                "minecraft:redstone_ore[lit=true]",
            )
            self.assertEqual(
                to_minecraft_blockstate({"type": "deepslate_redstone_ore", "props": {"lit": "true"}}, waterlogged=True),
                "minecraft:deepslate_redstone_ore[lit=true]",
            )
            self.assertEqual(
                to_minecraft_blockstate({"type": "oxidized_lightning_rod", "facing": "north", "powered": True}, waterlogged=True),
                "minecraft:oxidized_lightning_rod[facing=north,powered=true,waterlogged=true]",
            )

            # Build unified parity test circuit at shifted world coords (100, 64, -50) with per-block waterlogged ONLY!
            bx0, by0, bz0 = 100, 64, -50
            parity_circuit = {
                "name": "wave12_parity",
                "version": "java_1_21_4",
                "blocks": [
                    # Bug 1: chiseled_bookshelf with occupied_slots bitmask (slots 0, 2, 5 -> 1+4+32 = 37) and NO inv!
                    {"pos": [bx0 + 0, by0, bz0], "type": "chiseled_bookshelf", "facing": "east", "occupied_slots": 37, "last_interacted_slot": 5},
                    # Bug 2: lightning_rod & oxidized_lightning_rod (per-block waterlogged only!)
                    {"pos": [bx0 + 1, by0, bz0], "type": "lightning_rod", "facing": "north", "powered": True, "waterlogged": True},
                    {"pos": [bx0 + 2, by0, bz0], "type": "oxidized_lightning_rod", "facing": "down", "powered": False},
                    # Bug 3: sponge & wet_sponge
                    {"pos": [bx0 + 3, by0, bz0], "type": "sponge"},
                    {"pos": [bx0 + 4, by0, bz0], "type": "wet_sponge"},
                    # Bug 4: redstone_ore (lit via top-level) & deepslate_redstone_ore (lit via props)
                    {"pos": [bx0 + 5, by0, bz0], "type": "redstone_ore", "lit": True},
                    {"pos": [bx0 + 6, by0, bz0], "type": "deepslate_redstone_ore", "props": {"lit": "true"}},
                    # Bug 6: jukebox with RecordItem
                    {"pos": [bx0 + 7, by0, bz0], "type": "jukebox", "record_item": {"item": "music_disc_pigstep", "count": 1}, "ticks_since_song_started": 300},
                    # Bug 7: lectern with non-15-page book (page=2, pages=7) + second lectern with has_book=true & signal=0
                    {"pos": [bx0 + 8, by0, bz0], "type": "container", "kind": "lectern", "signal": 5, "page": 2, "pages": 7, "book_title": "Manual", "book_author": "Eng", "props": {"facing": "south", "has_book": "true", "powered": "false"}},
                    {"pos": [bx0 + 9, by0, bz0], "type": "container", "kind": "lectern", "signal": 0, "props": {"facing": "west", "has_book": "true", "powered": "false"}},
                ],
                "entities": [
                    # Bug 5 & 8: Allay using allay_held_item fallback + offhand_item + items + on_fire at shifted coords!
                    {
                        "type": "mob",
                        "mob": "allay",
                        "pos": [bx0 + 2.5, by0 + 1.0, bz0 + 0.5],
                        "allay_held_item": "diamond",
                        "offhand_item": {"item": "emerald", "count": 2},
                        "items": [{"slot": 0, "item": "gold_ingot", "count": 4}],
                        "on_fire": 60,
                    }
                ],
                "inputs": [],
                "outputs": [],
            }

            p_v3 = td_p / "parity_v3.schem"
            p_lite = td_p / "parity.litematic"
            p_nbt = td_p / "parity.nbt"
            p_mcs = td_p / "parity.mcstructure"
            export_sponge_schem(parity_circuit, p_v3, version=3)
            save_litematic(parity_circuit, p_lite)
            save_structure_nbt(parity_circuit, p_nbt)
            save_mcstructure(parity_circuit, p_mcs)

            # Inspect raw Sponge v3 NBT: Offset must be [0, 0, 0] (Bug 8)
            _, raw_v3 = read_nbt_bytes(p_v3.read_bytes())
            self.assertEqual(raw_v3["Schematic"]["Offset"], [0, 0, 0])

            # Inspect raw Bedrock .mcstructure NBT for Bugs 1, 2, 3, 4, 5, 6
            _, raw_mcs = read_nbt_bytes(p_mcs.read_bytes(), little_endian=True)
            mcs_pal = raw_mcs["structure"]["palette"]["default"]["block_palette"]
            pal_by_name = {}
            for pe in mcs_pal:
                pal_by_name.setdefault(pe["name"], []).append(pe.get("states") or {})
            self.assertIn("minecraft:chiseled_bookshelf", pal_by_name)
            self.assertEqual(pal_by_name["minecraft:chiseled_bookshelf"][0]["books_stored"], 37)
            self.assertEqual(pal_by_name["minecraft:chiseled_bookshelf"][0]["direction"], 3)  # east=3
            self.assertIn("minecraft:lightning_rod", pal_by_name)
            self.assertEqual(pal_by_name["minecraft:lightning_rod"][0]["facing_direction"], 2)  # north=2
            self.assertEqual(pal_by_name["minecraft:lightning_rod"][0]["powered_bit"], 1)
            self.assertNotIn("facing", pal_by_name["minecraft:lightning_rod"][0])
            self.assertIn("minecraft:oxidized_lightning_rod", pal_by_name)
            self.assertEqual(pal_by_name["minecraft:oxidized_lightning_rod"][0]["facing_direction"], 0)  # down=0
            sponge_types = {st.get("sponge_type") for st in pal_by_name.get("minecraft:sponge", [])}
            self.assertEqual(sponge_types, {"dry", "wet"})
            self.assertIn("minecraft:lit_redstone_ore", pal_by_name)
            self.assertIn("minecraft:lit_deepslate_redstone_ore", pal_by_name)
            # Check Bedrock Jukebox BE has RecordItem (NOT Items)
            mcs_bpd = raw_mcs["structure"]["palette"]["default"]["block_position_data"]
            juke_bes = [
                v["block_entity_data"]
                for v in mcs_bpd.values()
                if v["block_entity_data"].get("id") == "Jukebox"
            ]
            self.assertEqual(len(juke_bes), 1)
            self.assertIn("RecordItem", juke_bes[0])
            self.assertNotIn("Items", juke_bes[0])
            self.assertEqual(juke_bes[0]["RecordItem"]["Name"], "minecraft:music_disc_pigstep")

            # Verify full round-trip across ALL 4 binary formats!
            for fmt_lbl, rel in (
                ("schem_v3", load_schem(p_v3)),
                ("litematic", load_litematic(p_lite)),
                ("structure_nbt", load_structure_nbt(p_nbt)),
                ("mcstructure", load_mcstructure(p_mcs)),
            ):
                rbm = {tuple(b["pos"]): b for b in rel["blocks"]}
                rim = {tuple(iv["pos"]): iv for iv in rel.get("inventories", [])}
                # Bug 1: chiseled_bookshelf slots 0, 2, 5 + synthesized book items
                bs_blk = rbm[(0, 0, 0)]
                self.assertEqual(bs_blk["props"]["facing"], "east", fmt_lbl)
                self.assertEqual(bs_blk["props"]["slot_0_occupied"], "true", fmt_lbl)
                self.assertEqual(bs_blk["props"]["slot_1_occupied"], "false", fmt_lbl)
                self.assertEqual(bs_blk["props"]["slot_2_occupied"], "true", fmt_lbl)
                self.assertEqual(bs_blk["props"]["slot_5_occupied"], "true", fmt_lbl)
                self.assertEqual({s["slot"] for s in rim[(0, 0, 0)]["slots"]}, {0, 2, 5}, fmt_lbl)
                # Bug 2 & 8: lightning_rod facing/powered/waterlogged (from per-block waterlogged union!)
                lr_blk = rbm[(1, 0, 0)]
                self.assertEqual(lr_blk["props"]["facing"], "north", fmt_lbl)
                self.assertEqual(lr_blk["props"]["powered"], "true", fmt_lbl)
                self.assertIn([1, 0, 0], rel.get("waterlogged", []), fmt_lbl)
                self.assertEqual(rbm[(2, 0, 0)]["type"], "oxidized_lightning_rod", fmt_lbl)
                self.assertEqual(rbm[(2, 0, 0)]["props"]["facing"], "down", fmt_lbl)
                # Bug 3: sponge & wet_sponge
                self.assertEqual(rbm[(3, 0, 0)]["type"], "sponge", fmt_lbl)
                self.assertEqual(rbm[(4, 0, 0)]["type"], "wet_sponge", fmt_lbl)
                # Bug 4: redstone_ore & deepslate_redstone_ore lit preserved
                self.assertEqual(rbm[(5, 0, 0)]["type"], "redstone_ore", fmt_lbl)
                self.assertEqual(rbm[(5, 0, 0)]["props"]["lit"], "true", fmt_lbl)
                self.assertEqual(rbm[(6, 0, 0)]["type"], "deepslate_redstone_ore", fmt_lbl)
                self.assertEqual(rbm[(6, 0, 0)]["props"]["lit"], "true", fmt_lbl)
                # Bug 6: jukebox RecordItem
                self.assertEqual(rbm[(7, 0, 0)]["record_item"]["item"], "music_disc_pigstep", fmt_lbl)
                self.assertEqual(rbm[(7, 0, 0)]["props"]["has_record"], "true", fmt_lbl)
                # Bug 7: lectern lossless page/pages + has_book=true TE emitted even when signal=0
                lec1 = rbm[(8, 0, 0)]
                self.assertEqual(lec1["page"], 2, fmt_lbl)
                self.assertEqual(lec1["pages"], 7, fmt_lbl)
                self.assertEqual(lec1["signal"], 5, fmt_lbl)
                self.assertEqual(lec1.get("book_title"), "Manual", fmt_lbl)
                self.assertEqual(lec1.get("book_author"), "Eng", fmt_lbl)
                lec2 = rbm[(9, 0, 0)]
                self.assertEqual(lec2["props"]["has_book"], "true", fmt_lbl)
                self.assertEqual(lec2["pages"], 15, fmt_lbl)
                # Bug 5 & 8: Allay HandItems/Mainhand/Offhand/Inventory/Fire & exact non-shifted entity pos!
                self.assertEqual(len(rel.get("entities", [])), 1, fmt_lbl)
                al = rel["entities"][0]
                self.assertAlmostEqual(al["pos"][0], 2.5, places=3, msg=fmt_lbl)
                self.assertAlmostEqual(al["pos"][1], 1.0, places=3, msg=fmt_lbl)
                self.assertAlmostEqual(al["pos"][2], 0.5, places=3, msg=fmt_lbl)
                self.assertEqual(al["held_item"]["item"], "diamond", fmt_lbl)
                self.assertEqual(al["allay_held_item"], "diamond", fmt_lbl)
                self.assertEqual(al["offhand_item"]["item"], "emerald", fmt_lbl)
                self.assertEqual(al["offhand_item"]["count"], 2, fmt_lbl)
                self.assertEqual(al["items"][0]["item"], "gold_ingot", fmt_lbl)
                self.assertEqual(al["items"][0]["count"], 4, fmt_lbl)
                self.assertTrue(al["on_fire"], fmt_lbl)

            # ------------------------------------------------------------------
            # 4. SDK: analyze_beacons_conduits, run_until (callable + 5 declarative), find_blocks, auto_ports
            # ------------------------------------------------------------------
            # Build Beacon (active L1 cyan + blocked L1) + Conduit (full 42-block attacking prismarine frame!)
            bc_b = (
                CircuitBuilder("beacons_conduits_w12")
                .fill_box((0, 0, 0), (2, 0, 2), "iron_block")
                .block(1, 1, 1, "beacon")
                .block(1, 3, 1, "cyan_stained_glass")
                .fill_box((4, 0, 0), (6, 0, 2), "gold_block")
                .block(5, 1, 1, "beacon")
                .block(5, 3, 1, "stone")  # blocks sky beam!
                .fill_box((10, 1, 1), (12, 3, 3), "water")
                .conduit(11, 2, 2, waterlogged=True)
            )
            # Complete 3 orthogonal 5x5 prismarine rings around (11,2,2) -> 42 frame blocks -> attacks_hostiles=True!
            cx_c, cy_c, cz_c = 11, 2, 2
            for dx in range(-2, 3):
                for dy in range(-2, 3):
                    if abs(dx) == 2 or abs(dy) == 2:
                        bc_b.block(cx_c + dx, cy_c + dy, cz_c, "prismarine")
            for dz in range(-2, 3):
                for dy in range(-2, 3):
                    if abs(dz) == 2 or abs(dy) == 2:
                        bc_b.block(cx_c, cy_c + dy, cz_c + dz, "prismarine")
            for dx in range(-2, 3):
                for dz in range(-2, 3):
                    if abs(dx) == 2 or abs(dz) == 2:
                        bc_b.block(cx_c + dx, cy_c, cz_c + dz, "prismarine")
            bc_circuit = bc_b.to_dict()

            bc_rep = self.engine.analyze_beacons_conduits(bc_circuit)
            self.assertEqual(bc_rep["beacon_count"], 2)
            self.assertEqual(bc_rep["active_beacons"], 1)
            self.assertEqual(bc_rep["max_beacon_level"], 1)
            self.assertEqual(bc_rep["conduit_count"], 1)
            self.assertEqual(bc_rep["active_conduits"], 1)
            self.assertEqual(bc_rep["attacking_conduits"], 1)
            self.assertTrue(any("blocked" in w.lower() for w in bc_rep["warnings"]))

            # run_until: callable + port + block_change + block_state + container_items + entity_count + timeout
            xor = self.engine.get_template("xor_gate")
            ru_port = self.engine.run_until(
                xor,
                {"type": "port", "port": "Y", "op": "==", "value": 1},
                max_ticks=25,
                actions=[{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
            )
            self.assertTrue(ru_port["matched"])
            self.assertIsNotNone(ru_port["trigger_gt"])
            self.assertGreater(ru_port["trigger_gt"], 0)
            self.assertEqual(ru_port["outputs"]["Y"], 1)
            self.assertIsInstance(ru_port["subticks"], list)

            ru_fn = self.engine.run_until(
                xor,
                lambda s: s["outputs"].get("Y") == 1,
                max_ticks=25,
                actions=[{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
            )
            self.assertTrue(ru_fn["matched"])
            self.assertEqual(ru_fn["trigger_gt"], ru_port["trigger_gt"])

            lamp_pos = xor["outputs"][0]["pos"]
            ru_bc = self.engine.run_until(
                xor,
                {"type": "block_change", "pos": lamp_pos},
                max_ticks=25,
                actions=[{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
            )
            self.assertTrue(ru_bc["matched"])
            self.assertEqual(ru_bc["trigger_gt"], ru_port["trigger_gt"])

            ru_bs = self.engine.run_until(
                xor,
                {"type": "block_state", "pos": lamp_pos, "field": "lit", "op": "==", "value": True},
                max_ticks=25,
                actions=[{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
            )
            self.assertTrue(ru_bs["matched"])
            self.assertEqual(ru_bs["trigger_gt"], ru_port["trigger_gt"])

            hop_c = (
                CircuitBuilder("hop_ru")
                .hopper(0, 1, 0, facing="down", items=[{"slot": 0, "item": "diamond", "count": 4}])
                .chest(0, 0, 0)
                .to_dict()
            )
            ru_ci = self.engine.run_until(
                hop_c,
                {"type": "container_items", "pos": [0, 0, 0], "op": ">=", "count": 2, "item": "diamond"},
                max_ticks=30,
            )
            self.assertTrue(ru_ci["matched"])
            self.assertEqual(ru_ci["matched_detail"]["actual"], 2)

            ru_ent = self.engine.run_until(
                xor,
                {"type": "entity_count", "entity_type": None, "op": "==", "count": 0},
                max_ticks=5,
            )
            self.assertTrue(ru_ent["matched"])
            self.assertEqual(ru_ent["trigger_gt"], 0)

            ru_timeout = self.engine.run_until(
                xor,
                {"type": "port", "port": "Y", "op": "==", "value": 1},
                max_ticks=4,
            )
            self.assertFalse(ru_timeout["matched"])
            self.assertIsNone(ru_timeout["trigger_gt"])
            self.assertEqual(ru_timeout["ticks_run"], 4)

            # find_blocks & auto_ports (including CircuitBuilder.auto_ports)
            fb_b = (
                CircuitBuilder("find_auto_test")
                .piston(0, 1, 0, facing="east", sticky=True)
                .piston(2, 1, 0, facing="west", sticky=False)
                .chest(4, 1, 0, items=[{"slot": 0, "item": "stone", "count": 8}])
                .lever(0, 1, 2)
                .lectern(1, 1, 2, signal=7)
                .lamp(3, 1, 2)
                .copper_bulb(4, 1, 2)
                .dust(2, 1, 2)
                .allay((1.5, 2.0, 1.5), allay_held_item="diamond")
                .auto_ports()
            )
            fb_c = fb_b.to_dict()
            self.assertEqual(len(fb_c["inputs"]), 2)
            self.assertEqual(fb_c["inputs"][1]["kind"], "analog")  # lectern
            self.assertEqual(len(fb_c["outputs"]), 2)

            # Merge without duplicating existing ports; include_containers + include_dust
            ap_ext = auto_ports(fb_c, replace=False, include_containers=True, include_dust=True)
            self.assertEqual(len(ap_ext["inputs"]), 2)
            self.assertEqual(len(ap_ext["outputs"]), 4)  # lamp + copper_bulb + chest + dust

            fb_pistons = find_blocks(fb_c, kind="*piston*")
            self.assertEqual(fb_pistons["count"], 2)
            self.assertEqual(fb_pistons["types_found"], ["piston", "sticky_piston"])

            fb_east = find_blocks(fb_c, kind="*piston*", props={"facing": "east"})
            self.assertEqual(fb_east["count"], 1)
            self.assertEqual(fb_east["matches"][0]["pos"], [0, 1, 0])

            fb_chest = find_blocks(fb_c, kind="*chest*")
            self.assertEqual(fb_chest["count"], 1)
            self.assertEqual(fb_chest["matches"][0]["kind"], "chest")

            fb_ent = find_blocks(fb_c, kind="allay", include_entities=True)
            self.assertEqual(fb_ent["count"], 0)
            self.assertEqual(len(fb_ent["entity_matches"]), 1)

            # ------------------------------------------------------------------
            # 5. Visualizer: Beacon/Conduit annotations + render_wiring_schematic_svg
            # ------------------------------------------------------------------
            wl_bc = self.engine.analyze_world_logic(bc_circuit)
            svg_iso_bc = render_isometric_svg(bc_circuit, world_report=wl_bc)
            ET.fromstring(svg_iso_bc)
            self.assertIn('class="bbeam"', svg_iso_bc)
            self.assertIn('class="bblocked"', svg_iso_bc)
            self.assertIn('class="cring"', svg_iso_bc)
            self.assertIn("B1 r20", svg_iso_bc)
            self.assertIn("BLK", svg_iso_bc)
            self.assertIn("C42/42 r96 ATK", svg_iso_bc)

            svg_6v_bc = render_six_view_svg(bc_circuit, world_report=wl_bc)
            ET.fromstring(svg_6v_bc)
            self.assertIn("Beacons: 1/2", svg_6v_bc)
            self.assertIn("Conduits: 1/1", svg_6v_bc)

            # Wiring schematic SVG on simulated XOR gate (live active signals + symbols + coords + legend)
            sim_xor = self.engine.simulate(xor, ticks=10, inputs={"A": 1, "B": 0})
            wsvg = render_wiring_schematic_svg(sim_xor["final_circuit"], show_coords=True)
            ET.fromstring(wsvg)
            self.assertIn("Wiring Schematic", wsvg)
            self.assertIn('class="wires"', wsvg)
            self.assertIn('class="symbols"', wsvg)
            self.assertIn('class="port-in"', wsvg)
            self.assertIn('class="port-out"', wsvg)
            self.assertIn('class="coords"', wsvg)
            self.assertIn("IN:A", wsvg)
            self.assertIn("OUT:Y", wsvg)

            # ------------------------------------------------------------------
            # 6. MCP Wave 12: catalog + world.analyze_beacons_conduits + sim.run_until
            #    + circuit.{find_blocks,auto_ports} + viz.wiring_schematic + io.export (schem_v3 & mcfunction NBT)
            # ------------------------------------------------------------------
            cat_by_name = {it["name"]: it for it in API_CATALOG}
            for req_cat in (
                "world.analyze_beacons_conduits",
                "sim.run_until",
                "circuit.find_blocks",
                "circuit.auto_ports",
                "viz.wiring_schematic",
            ):
                self.assertIn(req_cat, cat_by_name)
            self.assertIn("beacons", cat_by_name["world.analyze"]["returns"])
            self.assertIn("conduits", cat_by_name["world.analyze"]["returns"])
            leg_by_name = {t["name"]: t for t in LEGACY_TOOLS}
            self.assertIn("schem_v3", leg_by_name["rs_export"]["inputSchema"]["properties"]["format"]["enum"])

            srv = RedstoneMcpServer(mode="code", engine=self.engine)
            try:
                srv.circuits["w12_bc"] = bc_circuit
                srv.circuits["w12_xor"] = xor
                srv.circuits["w12_fb"] = fb_c
                srv.circuits["w12_mcf"] = mcf_src
                mcp_v3_out = str(td_p / "mcp_w12_v3.schem").replace("\\", "/")
                mcp_mcf_out = str(td_p / "mcp_w12.mcfunction").replace("\\", "/")

                exec_w12 = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 612,
                        "method": "tools/call",
                        "params": {
                            "name": "execute",
                            "arguments": {
                                "code": (
                                    "bc = rs.world.analyze_beacons_conduits('w12_bc')\n"
                                    "bnd = rs.viz.inspect_bundle('w12_bc', light_overlay=True, attach=False)\n"
                                    "ru1 = rs.sim.run_until('w12_xor', lambda s: s['outputs'].get('Y') == 1, max_ticks=20, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}])\n"
                                    "ru2 = rs.sim.run_until('w12_xor', {'type': 'port', 'port': 'Y', 'op': '==', 'value': 1}, max_ticks=20, actions=[{'gt': 0, 'type': 'set_input', 'port': 'B', 'value': 1}])\n"
                                    "fb = rs.circuit.find_blocks('w12_fb', kind='*piston*')\n"
                                    "ap = rs.circuit.auto_ports('w12_fb', include_containers=True, save_as='w12_fb_ports')\n"
                                    "ws = rs.viz.wiring_schematic('w12_xor', gt=8, actions=[{'gt': 0, 'type': 'set_input', 'port': 'A', 'value': 1}], attach=True)\n"
                                    "ws_alias_ok = (rs.viz.render_wiring_schematic_svg == rs.viz.wiring_schematic)\n"
                                    f"exp_v3 = rs.io.export('w12_xor', 'schem_v3', '{mcp_v3_out}')\n"
                                    f"exp_mcf = rs.io.export('w12_mcf', 'mcfunction', '{mcp_mcf_out}', compress_fill=True)\n"
                                    f"insp_mcf_mcp = rs.io.inspect('{mcp_mcf_out}')\n"
                                    f"load_mcf_mcp = rs.io.load('{mcp_mcf_out}')\n"
                                    "result = {\n"
                                    "    'bc_active': bc['active_beacons'], 'bc_atk': bc['attacking_conduits'],\n"
                                    "    'ws_bc': bnd['world_summary']['beacon_count'], 'ws_cd': bnd['world_summary']['conduit_count'],\n"
                                    "    'ru1_ok': ru1['matched'], 'ru2_ok': ru2['matched'],\n"
                                    "    'fb_cnt': fb['count'], 'ap_outs': len(ap['outputs']),\n"
                                    "    'ws_attached': ws['image_attached'], 'ws_alias_ok': ws_alias_ok,\n"
                                    "    'exp_v3_fmt': exp_v3['format'], 'exp_mcf_fmt': exp_mcf['format'],\n"
                                    "    'insp_mcf_fmt': insp_mcf_mcp['format'], 'mcf_ents': len(load_mcf_mcp.get('entities', [])),\n"
                                    "    'mcf_invs': len(load_mcf_mcp.get('inventories', [])),\n"
                                    "}\n"
                                )
                            },
                        },
                    }
                )
                self.assertFalse(exec_w12["result"]["isError"], exec_w12)
                r12 = exec_w12["result"]["structuredContent"]["result"]
                self.assertEqual(r12["bc_active"], 1)
                self.assertEqual(r12["bc_atk"], 1)
                self.assertEqual(r12["ws_bc"], 2)
                self.assertEqual(r12["ws_cd"], 1)
                self.assertTrue(r12["ru1_ok"])
                self.assertTrue(r12["ru2_ok"])
                self.assertEqual(r12["fb_cnt"], 2)
                self.assertEqual(r12["ap_outs"], 3)
                self.assertTrue(r12["ws_attached"])
                self.assertTrue(r12["ws_alias_ok"])
                self.assertEqual(r12["exp_v3_fmt"], "schem_v3")
                self.assertEqual(inspect_schematic(mcp_v3_out)["format"], "schem_v3")
                self.assertEqual(r12["exp_mcf_fmt"], "mcfunction")
                self.assertEqual(r12["insp_mcf_fmt"], "mcfunction")
                # Default include_nbt=True in MCP preserves inventories & entities!
                self.assertEqual(r12["mcf_ents"], 2)
                self.assertEqual(r12["mcf_invs"], 1)
                imgs12 = [b for b in exec_w12["result"]["content"] if b.get("type") == "image"]
                self.assertEqual(len(imgs12), 1)
                ET.fromstring(base64.b64decode(imgs12[0]["data"]).decode("utf-8"))
            finally:
                srv.close()

            # ------------------------------------------------------------------
            # 7. CLI Wave 12: find, run-until, export-mcfunction (--compress-fill, --no-nbt),
            #    inspect/load/export (.mcfunction & --schem-version 3)
            # ------------------------------------------------------------------
            def _run_cli(argv: list[str]) -> str:
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rs_cli.main(argv)
                return buf.getvalue()

            fb_json_p = td_p / "cli_fb.json"
            fb_json_p.write_text(json.dumps(fb_c), encoding="utf-8")
            mcf_src_p = td_p / "cli_mcf_src.json"
            mcf_src_p.write_text(json.dumps(mcf_src), encoding="utf-8")

            # rsforge find
            cli_find = json.loads(_run_cli(["find", str(fb_json_p), "--kind", "*piston*", "--prop", "facing=east", "--json"]))
            self.assertEqual(cli_find["count"], 1)
            self.assertEqual(cli_find["matches"][0]["type"], "sticky_piston")

            cli_find_ent = json.loads(_run_cli(["find", str(fb_json_p), "--kind", "allay", "--include-entities", "--json"]))
            self.assertEqual(len(cli_find_ent["entity_matches"]), 1)

            # rsforge run-until (--port + --action, --block-change, --container-items)
            cli_ru_port = json.loads(
                _run_cli(["run-until", "xor_gate", "--port", "Y", "--op", "==", "--value", "1", "--action", "0:A=1", "--max-ticks", "25", "--json"])
            )
            self.assertTrue(cli_ru_port["matched"])
            self.assertEqual(cli_ru_port["outputs"]["Y"], 1)

            hop_json_p = td_p / "cli_hop.json"
            hop_json_p.write_text(json.dumps(hop_c), encoding="utf-8")
            cli_ru_ci = json.loads(
                _run_cli(["run-until", str(hop_json_p), "--container-items", "0,0,0", "--op", ">=", "--count", "2", "--max-ticks", "30", "--json"])
            )
            self.assertTrue(cli_ru_ci["matched"])

            # rsforge export-mcfunction (default NBT + --compress-fill vs --no-nbt)
            cli_mcf_nbt = td_p / "cli_nbt.mcfunction"
            cli_mcf_nonbt = td_p / "cli_nonbt.mcfunction"
            r_mcf1 = json.loads(
                _run_cli(["export-mcfunction", str(mcf_src_p), "-o", str(cli_mcf_nbt), "--compress-fill", "--json"])
            )
            self.assertTrue(r_mcf1["include_nbt"])
            self.assertTrue(r_mcf1["compress_fill"])
            self.assertIn("summon ", cli_mcf_nbt.read_text(encoding="utf-8"))

            r_mcf2 = json.loads(
                _run_cli(["export-mcfunction", str(mcf_src_p), "-o", str(cli_mcf_nonbt), "--no-nbt", "--json"])
            )
            self.assertFalse(r_mcf2["include_nbt"])
            self.assertNotIn("summon ", cli_mcf_nonbt.read_text(encoding="utf-8"))

            # rsforge inspect & load on .mcfunction + rsforge export --schem-version 3
            cli_insp_mcf = json.loads(_run_cli(["inspect", str(cli_mcf_nbt), "--json"]))
            self.assertEqual(cli_insp_mcf["format"], "mcfunction")
            self.assertEqual(cli_insp_mcf["entity_count"], 2)

            cli_load_mcf = json.loads(_run_cli(["load", str(cli_mcf_nbt), "--json"]))
            self.assertEqual(len(cli_load_mcf["blocks"]), len(mcf_src["blocks"]))
            self.assertEqual(len(cli_load_mcf["entities"]), 2)

            cli_exp_v3 = td_p / "cli_exp_v3.schem"
            r_exp3 = json.loads(
                _run_cli(["export", "xor_gate", "-o", str(cli_exp_v3), "--schem-version", "3", "--json"])
            )
            self.assertEqual(r_exp3["format"], "schem_v3")
            self.assertEqual(inspect_schematic(cli_exp_v3)["format"], "schem_v3")

    def test_34_wave13_rpcs_html_report_batch_ci_and_schematics(self):
        """Test #34: Wave 13 engine RPCs (Wave 12 live + Wave 13 wired/graceful), DSL mooshroom/snowy,
        offline flat-CAD HTML engineering report, batch schematic CI test runner (+ JUnit XML),
        and all 7 schematic & entity NBT parity edge cases."""
        import contextlib
        import io
        import os
        import subprocess
        import sys
        import xml.etree.ElementTree as ET

        from rsforge import (
            CircuitBuilder,
            RedstoneEngineError,
            batch_test_files,
            cli as rs_cli,
            export_circuit,
            export_html_report,
            export_litematic,
            export_mcfunction,
            export_sponge_schem,
            inspect_schematic,
            load_litematic,
            load_mcfunction,
            load_mcstructure,
            load_schem,
            load_structure_nbt,
            render_html_report,
            save_litematic,
            save_mcstructure,
            save_structure_nbt,
        )
        from rsforge.mcp_server import API_CATALOG, LEGACY_TOOLS, RedstoneMcpServer
        from rsforge.schematics import _extract_inventory_from_nbt, read_nbt_bytes

        # ------------------------------------------------------------------
        # 1. PILLAR 1: Wave 12 + Wave 13 RPCs in RedstoneEngine, MCP, Catalog & DSL
        # ------------------------------------------------------------------
        tpls = self.engine.list_templates()
        self.assertGreaterEqual(len(tpls), 82)
        has_w13_binary = len(tpls) >= 85

        # DSL mooshroom() + set_environment(..., snowy=True)
        dsl_c = (
            CircuitBuilder("w13_dsl_check")
            .set_environment(time_of_day=12000, weather="rain", dimension="overworld", snowy=True)
            .floor(0, 0, 2, 2, y=0)
            .mooshroom((1.5, 1.0, 1.5), variant="brown")
            .to_dict()
        )
        self.assertIs(dsl_c["environment"]["snowy"], True)
        self.assertEqual(dsl_c["entities"][0]["type"], "mob")
        self.assertEqual(dsl_c["entities"][0]["mob"], "mooshroom")
        self.assertEqual(dsl_c["entities"][0]["variant"], "brown")

        # Catalog & attribute verification for all 8 RPCs + Wave 13 viz/io/trials methods
        cat_by_name = {it["name"]: it for it in API_CATALOG}
        for req_cat in (
            "timeline.strike_lightning",
            "timeline.give_allay_item",
            "timeline.detonate_creeper",
            "timeline.interact_redstone_ore",
            "timeline.interact_bed",
            "timeline.interact_respawn_anchor",
            "timeline.interact_dragon_egg",
            "timeline.set_boat_input",
            "viz.html_report",
            "io.export_html_report",
            "trials.batch_files",
        ):
            self.assertIn(req_cat, cat_by_name, f"Missing API_CATALOG entry: {req_cat}")

        leg_by_name = {t["name"]: t for t in LEGACY_TOOLS}
        self.assertIn("report", leg_by_name["rs_export"]["inputSchema"]["properties"]["format"]["enum"])
        self.assertIn("html_report", leg_by_name["rs_export"]["inputSchema"]["properties"]["format"]["enum"])

        for eng_meth in (
            "timeline_strike_lightning",
            "timeline_give_allay_item",
            "timeline_detonate_creeper",
            "timeline_interact_redstone_ore",
            "timeline_interact_bed",
            "timeline_interact_respawn_anchor",
            "timeline_interact_dragon_egg",
            "timeline_set_boat_input",
        ):
            self.assertTrue(callable(getattr(self.engine, eng_meth, None)), eng_meth)

        # Live Wave 12 RPC #1: timeline_strike_lightning (on lightning_rod_storm_lab)
        lr_tpl = self.engine.get_template("lightning_rod_storm_lab")
        tl_lr = self.engine.timeline_open(lr_tpl, version="java_1_21_4")
        tid_lr = int(tl_lr["timeline_id"])
        try:
            rod_blks = [b for b in lr_tpl["blocks"] if "lightning_rod" in str(b.get("type", ""))]
            self.assertTrue(len(rod_blks) >= 1)
            rpos = rod_blks[0]["pos"]
            st_struck = self.engine.timeline_strike_lightning(tid_lr, [rpos[0] + 1, rpos[1] + 2, rpos[2]])
            self.assertIn("blocks", st_struck)
            rod_after = [b for b in st_struck["blocks"] if b.get("pos") == rpos]
            self.assertTrue(len(rod_after) == 1)
            self.assertTrue(
                bool(rod_after[0].get("powered"))
                or str((rod_after[0].get("props") or {}).get("powered", "")).lower() == "true"
            )
        finally:
            self.engine.timeline_close(tid_lr)

        # Live Wave 12 RPC #2: timeline_give_allay_item (on allay_nonstackable_sorter)
        allay_tpl = self.engine.get_template("allay_nonstackable_sorter")
        tl_al = self.engine.timeline_open(allay_tpl, version="java_1_21_4")
        tid_al = int(tl_al["timeline_id"])
        try:
            al_ents = [e for e in (tl_al["state"].get("entities") or []) if e.get("mob") == "allay"]
            self.assertTrue(len(al_ents) >= 1)
            al_id = int(al_ents[0]["id"])
            g1 = self.engine.timeline_give_allay_item(tid_al, al_id, "diamond")
            self.assertTrue(g1["ok"])
            al_now = [e for e in (g1["state"].get("entities") or []) if int(e.get("id", -1)) == al_id][0]
            self.assertEqual(al_now.get("allay_held_item") or al_now.get("held_item"), "diamond")
            g2 = self.engine.timeline_give_allay_item(tid_al, al_id, None)
            self.assertTrue(g2["ok"])
            al_clr = [e for e in (g2["state"].get("entities") or []) if int(e.get("id", -1)) == al_id][0]
            self.assertFalse(al_clr.get("allay_held_item"))
        finally:
            self.engine.timeline_close(tid_al)

        # Live Wave 12 RPC #3: timeline_detonate_creeper
        cr_c = (
            CircuitBuilder("w13_creeper_det")
            .fill_box((0, 0, 0), (4, 0, 4), "stone")
            .creeper((2.5, 1.0, 2.5))
            .to_dict()
        )
        tl_cr = self.engine.timeline_open(cr_c, version="java_1_21_4")
        tid_cr = int(tl_cr["timeline_id"])
        try:
            cr_ents = [e for e in (tl_cr["state"].get("entities") or []) if e.get("mob") == "creeper"]
            self.assertEqual(len(cr_ents), 1)
            cr_id = int(cr_ents[0]["id"])
            det = self.engine.timeline_detonate_creeper(tid_cr, cr_id)
            self.assertTrue(det["ok"])
            cr_rem = [
                e
                for e in (det["state"].get("entities") or [])
                if int(e.get("id", -1)) == cr_id and e.get("alive", True)
            ]
            self.assertEqual(len(cr_rem), 0)
        finally:
            self.engine.timeline_close(tid_cr)

        # Live Wave 12 RPC #4: timeline_interact_redstone_ore
        ore_c = (
            CircuitBuilder("w13_ore_interact")
            .fill_box((0, 0, 0), (3, 0, 2), "stone")
            .block(1, 1, 1, "redstone_ore")
            .observer(2, 1, 1, facing="west")
            .to_dict()
        )
        tl_ore = self.engine.timeline_open(ore_c, version="java_1_21_4")
        tid_ore = int(tl_ore["timeline_id"])
        try:
            ires = self.engine.timeline_interact_redstone_ore(tid_ore, [1, 1, 1])
            self.assertTrue(ires["ok"])
            ore_b = [b for b in ires["state"]["blocks"] if b.get("pos") == [1, 1, 1]][0]
            self.assertTrue(
                bool(ore_b.get("lit")) or str((ore_b.get("props") or {}).get("lit", "")).lower() == "true"
            )
        finally:
            self.engine.timeline_close(tid_ore)

        # Wave 13 RPCs live check when binary has >= 85 templates (graceful otherwise)
        if has_w13_binary:
            w13_bed_c = (
                CircuitBuilder("w13_bed_rpc")
                .set_environment(dimension="nether")
                .fill_box((0, 0, 0), (4, 0, 4), "obsidian")
                .block(2, 1, 2, "red_bed", props={"facing": "north", "part": "foot"})
                .block(1, 1, 1, "respawn_anchor", props={"charges": "0"})
                .block(3, 1, 3, "dragon_egg")
                .boat((2.5, 1.0, 0.5))
                .to_dict()
            )
            tl_w13 = self.engine.timeline_open(w13_bed_c, version="java_1_21_4")
            tid_w13 = int(tl_w13["timeline_id"])
            try:
                self.assertIsInstance(self.engine.timeline_interact_respawn_anchor(tid_w13, [1, 1, 1]), dict)
                self.assertIsInstance(self.engine.timeline_interact_dragon_egg(tid_w13, [3, 1, 3]), dict)
                boats = [e for e in (tl_w13["state"].get("entities") or []) if "boat" in str(e.get("type", ""))]
                if boats:
                    self.assertIsInstance(
                        self.engine.timeline_set_boat_input(tid_w13, int(boats[0]["id"]), [1.0, 0.0]),
                        dict,
                    )
                self.assertIsInstance(self.engine.timeline_interact_bed(tid_w13, [2, 1, 2]), dict)
            finally:
                self.engine.timeline_close(tid_w13)

        # ------------------------------------------------------------------
        # 2. PILLAR 2: Standalone Self-Contained Offline HTML Engineering Report
        # ------------------------------------------------------------------
        xor = self.engine.get_template("xor_gate")
        not_g = self.engine.get_template("not_gate")

        html_full = render_html_report(
            xor,
            engine=self.engine,
            version="java_1_21_4",
            spec="Y = A ^ B",
            ticks=16,
            versions="all",
            include_world_logic=True,
            title="XOR Gate Datasheet",
        )
        self.assertIn("<!DOCTYPE html>", html_full)
        self.assertNotIn("http://", html_full.lower())
        self.assertNotIn("https://", html_full.lower())
        self.assertFalse(any(ord(ch) >= 0x1F300 for ch in html_full), "HTML report must contain zero emojis")
        self.assertIn("XOR Gate Datasheet", html_full)
        self.assertIn("UTC", html_full)
        self.assertIn('data-theme="dark"', html_full)
        self.assertIn('id="btn-theme"', html_full)
        self.assertIn("@media print", html_full)
        self.assertIn("page-break-before: always", html_full)
        self.assertIn('id="svg-sixview"', html_full)
        self.assertIn("6-View Verification Sheet", html_full)
        self.assertIn('id="svg-wiring"', html_full)
        self.assertIn("Wiring Schematic", html_full)
        self.assertIn('id="bom-total"', html_full)
        self.assertIn('id="bom-layers"', html_full)
        self.assertIn('id="btn-copy-csv"', html_full)
        self.assertIn('id="bom-csv-data"', html_full)
        self.assertIn('id="svg-waveform"', html_full)
        self.assertIn("Timing Waveform", html_full)
        self.assertIn("MULTI-VERSION COMPATIBILITY", html_full)
        self.assertIn("java_beta_1_7", html_full)
        self.assertIn("java_1_21_4", html_full)
        self.assertIn("java_26_1", html_full)
        self.assertIn("bedrock_1_21", html_full)
        self.assertIn("World-Logic Light, Spawning", html_full)

        # Offline report (engine=None) also renders cleanly without external URLs
        html_offline = render_html_report(xor, ticks=10)
        self.assertIn("<!DOCTYPE html>", html_offline)
        self.assertNotIn("http://", html_offline.lower())
        self.assertNotIn("https://", html_offline.lower())
        self.assertIn('id="svg-sixview"', html_offline)
        self.assertIn('id="svg-wiring"', html_offline)
        self.assertIn('id="svg-waveform"', html_offline)

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            rep_p1 = export_html_report(xor, td_p / "rep1.html", engine=self.engine, spec="Y = A ^ B", versions="core")
            self.assertTrue(rep_p1.exists())
            rep_p1_txt = rep_p1.read_text(encoding="utf-8")
            self.assertNotIn("http://", rep_p1_txt.lower())
            self.assertNotIn("https://", rep_p1_txt.lower())
            self.assertIn("bedrock_1_21", rep_p1_txt)

            rep_p2 = export_circuit(xor, "report", td_p / "rep2.html", engine=self.engine, versions="none")
            rep_p3 = export_circuit(xor, "html_report", td_p / "rep3.html", versions="none")
            self.assertTrue(rep_p2.exists())
            self.assertTrue(rep_p3.exists())
            self.assertIn("<!DOCTYPE html>", rep_p2.read_text(encoding="utf-8"))
            self.assertIn("<!DOCTYPE html>", rep_p3.read_text(encoding="utf-8"))

            # ------------------------------------------------------------------
            # 3. PILLAR 3: Batch Schematic / Circuit CI Test Runner + CLI + MCP
            # ------------------------------------------------------------------
            ci_dir = td_p / "ci_builds"
            ci_sub = ci_dir / "nested"
            ci_sub.mkdir(parents=True, exist_ok=True)

            # File 1: .litematic + sidecar .spec.json
            save_litematic(xor, ci_dir / "xor_gate.litematic")
            (ci_dir / "xor_gate.spec.json").write_text(json.dumps({"spec": "Y = A ^ B"}), encoding="utf-8")

            # File 2: nested .schem + sidecar .trials.json
            export_sponge_schem(not_g, ci_sub / "not_gate.schem", version=3)
            (ci_sub / "not_gate.trials.json").write_text(
                json.dumps(
                    [
                        {
                            "name": "not_zero_gives_one",
                            "total_ticks": 16,
                            "actions": [{"gt": 0, "type": "set_input", "port": "A", "value": 0}],
                            "assertions": [{"at_gt": 16, "type": "output_equals", "port": "Y", "expected": 1}],
                        }
                    ]
                ),
                encoding="utf-8",
            )

            # File 3: .json with inline spec
            xor_inline = dict(xor)
            xor_inline["spec"] = "Y = A ^ B"
            (ci_dir / "inline_xor.json").write_text(json.dumps(xor_inline), encoding="utf-8")

            ci_rep = batch_test_files(ci_dir, engine=self.engine, recursive=True, run_lint=True)
            self.assertTrue(ci_rep["passed"], ci_rep)
            self.assertEqual(ci_rep["total"], 3)
            self.assertEqual(ci_rep["passed_count"], 3)
            self.assertEqual(ci_rep["failed_count"], 0)
            # Non-recursive should skip nested/not_gate.schem
            ci_top = batch_test_files(ci_dir, engine=self.engine, recursive=False, run_lint=True)
            self.assertTrue(ci_top["passed"])
            self.assertEqual(ci_top["total"], 2)

            # MCP Code-Mode test: Wave 12 RPCs + HTML report + batch_files
            srv = RedstoneMcpServer(mode="code", engine=self.engine)
            try:
                srv.circuits["w13_xor"] = xor
                srv.circuits["w13_lr"] = lr_tpl
                srv.circuits["w13_allay"] = allay_tpl
                srv.circuits["w13_cr"] = cr_c
                srv.circuits["w13_ore"] = ore_c
                mcp_rep_path = str(td_p / "mcp_report.html").replace("\\", "/")
                mcp_rep_exp_path = str(td_p / "mcp_report_exp.html").replace("\\", "/")
                ci_dir_s = str(ci_dir).replace("\\", "/")

                exec_w13 = srv.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 613,
                        "method": "tools/call",
                        "params": {
                            "name": "execute",
                            "arguments": {
                                "code": (
                                    # Check all 8 timeline RPC methods are bound on rs.timeline
                                    "w13_methods_ok = all(hasattr(rs.timeline, m) for m in ("
                                    "'strike_lightning','give_allay_item','detonate_creeper','interact_redstone_ore',"
                                    "'interact_bed','interact_respawn_anchor','interact_dragon_egg','set_boat_input'))\n"
                                    # Live Wave 12 RPCs via Code-Mode MCP
                                    "tl1 = rs.timeline.open('w13_lr')\n"
                                    "rpos = [b['pos'] for b in rs.store['w13_lr']['blocks'] if 'lightning_rod' in str(b.get('type',''))][0]\n"
                                    "st1 = rs.timeline.strike_lightning(tl1['timeline_id'], [rpos[0]+1, rpos[1]+2, rpos[2]])\n"
                                    "rs.timeline.close(tl1['timeline_id'])\n"
                                    "tl2 = rs.timeline.open('w13_allay')\n"
                                    "al_id = [e['id'] for e in tl2['state']['entities'] if e.get('mob') == 'allay'][0]\n"
                                    "al_r = rs.timeline.give_allay_item(tl2['timeline_id'], al_id, 'emerald')\n"
                                    "rs.timeline.close(tl2['timeline_id'])\n"
                                    "tl3 = rs.timeline.open('w13_cr')\n"
                                    "cr_id = [e['id'] for e in tl3['state']['entities'] if e.get('mob') == 'creeper'][0]\n"
                                    "cr_r = rs.timeline.detonate_creeper(tl3['timeline_id'], cr_id)\n"
                                    "rs.timeline.close(tl3['timeline_id'])\n"
                                    "tl4 = rs.timeline.open('w13_ore')\n"
                                    "ore_r = rs.timeline.interact_redstone_ore(tl4['timeline_id'], [1, 1, 1])\n"
                                    "rs.timeline.close(tl4['timeline_id'])\n"
                                    # HTML report via viz.html_report, io.export_html_report, and io.export('report')
                                    "hr = rs.viz.html_report('w13_xor', spec='Y = A ^ B', versions='core')\n"
                                    f"hr_exp = rs.io.export_html_report('w13_xor', '{mcp_rep_path}', versions='core')\n"
                                    f"hr_exp2 = rs.io.export('w13_xor', 'report', '{mcp_rep_exp_path}')\n"
                                    # Batch CI via trials.batch_files
                                    f"bf = rs.trials.batch_files('{ci_dir_s}', recursive=True, run_lint=True)\n"
                                    "result = {\n"
                                    "    'w13_methods_ok': w13_methods_ok,\n"
                                    "    'lr_has_blocks': len(st1.get('blocks', [])) > 0,\n"
                                    "    'allay_ok': al_r['ok'], 'creeper_ok': cr_r['ok'], 'ore_ok': ore_r['ok'],\n"
                                    "    'hr_bytes': hr['html_bytes'], 'hr_no_http': ('http://' not in hr['html'].lower() and 'https://' not in hr['html'].lower()),\n"
                                    "    'hr_exp_fmt': hr_exp['format'], 'hr_exp2_fmt': hr_exp2['format'],\n"
                                    "    'bf_passed': bf['passed'], 'bf_total': bf['total'],\n"
                                    "}\n"
                                )
                            },
                        },
                    }
                )
                self.assertFalse(exec_w13["result"]["isError"], exec_w13)
                r13 = exec_w13["result"]["structuredContent"]["result"]
                self.assertTrue(r13["w13_methods_ok"])
                self.assertTrue(r13["lr_has_blocks"])
                self.assertTrue(r13["allay_ok"])
                self.assertTrue(r13["creeper_ok"])
                self.assertTrue(r13["ore_ok"])
                self.assertGreater(r13["hr_bytes"], 5000)
                self.assertTrue(r13["hr_no_http"])
                self.assertEqual(r13["hr_exp_fmt"], "html_report")
                self.assertEqual(r13["hr_exp2_fmt"], "report")
                self.assertTrue(r13["bf_passed"])
                self.assertEqual(r13["bf_total"], 3)
            finally:
                srv.close()

            # CLI tests: `report`, `export --format report`, and `test-dir` (pass exit 0 & fail exit 1 + JUnit XML)
            def _run_cli(argv: list[str]) -> str:
                buf = io.StringIO()
                with contextlib.redirect_stdout(buf):
                    rs_cli.main(argv)
                return buf.getvalue()

            cli_rep_path = td_p / "cli_report.html"
            cli_rep_meta = json.loads(
                _run_cli(
                    [
                        "report",
                        "xor_gate",
                        "--out",
                        str(cli_rep_path),
                        "--spec",
                        "Y = A ^ B",
                        "--ticks",
                        "12",
                        "--versions",
                        "core",
                        "--world-logic",
                        "--json",
                    ]
                )
            )
            self.assertEqual(cli_rep_meta["circuit"], "xor_gate")
            self.assertTrue(cli_rep_path.exists())
            cli_rep_html = cli_rep_path.read_text(encoding="utf-8")
            self.assertNotIn("http://", cli_rep_html.lower())
            self.assertNotIn("https://", cli_rep_html.lower())
            self.assertIn("World-Logic Light, Spawning", cli_rep_html)

            cli_exp_rep = td_p / "cli_exp_report.html"
            cli_exp_meta = json.loads(
                _run_cli(["export", "xor_gate", "--format", "report", "-o", str(cli_exp_rep), "--json"])
            )
            self.assertEqual(cli_exp_meta["format"], "html_report")
            self.assertTrue(cli_exp_rep.exists())

            ci_json_out = td_p / "ci_report.json"
            ci_xml_out = td_p / "ci_junit.xml"
            _run_cli(["test-dir", str(ci_dir), "--json", str(ci_json_out), "--junit-xml", str(ci_xml_out)])
            ci_json_data = json.loads(ci_json_out.read_text(encoding="utf-8"))
            self.assertTrue(ci_json_data["passed"])
            self.assertEqual(ci_json_data["total"], 3)
            xml_root = ET.fromstring(ci_xml_out.read_text(encoding="utf-8"))
            self.assertEqual(xml_root.attrib["tests"], "3")
            self.assertEqual(xml_root.attrib["failures"], "0")

            # Real subprocess exit code check (0 on pass)
            sub_env = dict(os.environ)
            py_dir = str(Path(__file__).resolve().parents[1])
            sub_env["PYTHONPATH"] = py_dir + (os.pathsep + sub_env["PYTHONPATH"] if sub_env.get("PYTHONPATH") else "")
            p_pass = subprocess.run(
                [sys.executable, "-m", "rsforge.cli", "test-dir", str(ci_dir)],
                capture_output=True,
                text=True,
                env=sub_env,
            )
            self.assertEqual(p_pass.returncode, 0, p_pass.stdout + p_pass.stderr)

            # Add failing circuit -> fail_fast + exit code 1 + JUnit <failure>
            bad_xor = dict(xor)
            bad_xor["name"] = "bad_spec_xor"
            bad_xor["spec"] = "Y = A & B"  # intentionally wrong for XOR!
            (ci_dir / "z_bad.json").write_text(json.dumps(bad_xor), encoding="utf-8")

            ci_fail_rep = batch_test_files(ci_dir, engine=self.engine, recursive=True, fail_fast=True)
            self.assertFalse(ci_fail_rep["passed"])
            self.assertGreaterEqual(ci_fail_rep["failed_count"], 1)

            ci_xml_fail = td_p / "ci_junit_fail.xml"
            with self.assertRaises(SystemExit) as cm_exit:
                _run_cli(["test-dir", str(ci_dir), "--junit-xml", str(ci_xml_fail)])
            self.assertEqual(cm_exit.exception.code, 1)
            xml_fail = ET.fromstring(ci_xml_fail.read_text(encoding="utf-8"))
            self.assertEqual(xml_fail.attrib["failures"], "1")
            self.assertIsNotNone(xml_fail.find(".//failure"))

            p_fail = subprocess.run(
                [sys.executable, "-m", "rsforge.cli", "test-dir", str(ci_dir)],
                capture_output=True,
                text=True,
                env=sub_env,
            )
            self.assertEqual(p_fail.returncode, 1)

            # ------------------------------------------------------------------
            # 4. PILLAR 4: All 7 Schematic & Entity NBT Parity Edge Cases
            # ------------------------------------------------------------------
            # Legacy Banner `Patterns` decode check
            leg_banner_blk = {"type": "red_banner"}
            _extract_inventory_from_nbt({"Patterns": [{"Pattern": "cr", "Color": 4}]}, leg_banner_blk)
            self.assertEqual(leg_banner_blk["patterns"], [{"pattern": "cross", "color": "yellow"}])

            nbt_circuit = {
                "name": "wave13_nbt_parity",
                "version": "java_1_21_4",
                "blocks": [
                    {"pos": [0, 0, 0], "type": "stone"},
                    # Edge Case 6a: Banner with patterns
                    {
                        "pos": [1, 0, 0],
                        "type": "red_banner",
                        "props": {"rotation": "4"},
                        "patterns": [
                            {"pattern": "cross", "color": "yellow"},
                            {"pattern": "border", "color": "black"},
                        ],
                    },
                    # Edge Case 6b: Beacon with primary_effect, secondary_effect, Levels
                    {
                        "pos": [2, 0, 0],
                        "type": "beacon",
                        "primary_effect": "speed",
                        "secondary_effect": "regeneration",
                        "levels": 4,
                    },
                    # Edge Case 6c: CommandBlock with Command, auto, TrackOutput, powered
                    {
                        "pos": [3, 0, 0],
                        "type": "repeating_command_block",
                        "props": {"facing": "up", "conditional": "true"},
                        "command": "say wave13_ok",
                        "auto": True,
                        "track_output": False,
                        "powered": True,
                    },
                ],
                "entities": [
                    # Edge Case 1 + 2 + 3: Recursive Passengers (Villager -> Boat -> Minecart) + inventory.slots + common flags
                    {
                        "type": "hopper_minecart",
                        "pos": [0.5, 1.1, 0.5],
                        "custom_name": "Express Cart",
                        "persistence_required": True,
                        "silent": True,
                        "invulnerable": True,
                        "inventory": {
                            "size": 5,
                            "slots": [{"slot": 0, "item": "emerald", "count": 9}],
                        },
                        "passengers": [
                            {
                                "type": "chest_boat",
                                "wood": "spruce",
                                "pos": [0.5, 1.4, 0.5],
                                "custom_name": "Deck Boat",
                                "inventory": {
                                    "size": 27,
                                    "slots": [{"slot": 2, "item": "diamond", "count": 3}],
                                },
                                "passengers": [
                                    {
                                        "type": "mob",
                                        "mob": "villager",
                                        "pos": [0.5, 1.8, 0.5],
                                        "custom_name": "Captain Lib",
                                        "no_ai": True,
                                        "villager_data": {
                                            "profession": "librarian",
                                            "level": 5,
                                            "type": "taiga",
                                        },
                                    }
                                ],
                            }
                        ],
                    },
                    # Edge Case 4: Full ArmorStand (ArmorItems, HandItems, flags, Pose)
                    {
                        "type": "armor_stand",
                        "pos": [1.5, 1.0, 0.5],
                        "custom_name": "Sentinel",
                        "armor_items": [
                            {"item": "iron_boots", "count": 1},
                            {"item": "diamond_leggings", "count": 1},
                            {"item": "golden_chestplate", "count": 1},
                            {"item": "turtle_helmet", "count": 1},
                        ],
                        "hand_items": [
                            {"item": "diamond_sword", "count": 1},
                            {"item": "shield", "count": 1},
                        ],
                        "show_arms": True,
                        "no_base_plate": True,
                        "small": True,
                        "invisible": True,
                        "marker": True,
                        "pose": {
                            "Head": [15.0, -30.0, 5.0],
                            "RightArm": [-45.0, 0.0, 10.0],
                        },
                    },
                    # Edge Case 5: All 7 Mob Variants
                    {
                        "type": "mob",
                        "mob": "creeper",
                        "pos": [2.5, 1.0, 0.5],
                        "powered": True,
                        "fuse": 45,
                        "explosion_radius": 6,
                    },
                    {
                        "type": "mob",
                        "mob": "sheep",
                        "pos": [2.5, 1.0, 1.5],
                        "color": 11,
                        "sheared": True,
                    },
                    {
                        "type": "mob",
                        "mob": "mooshroom",
                        "pos": [3.5, 1.0, 0.5],
                        "variant": "brown",
                    },
                    {
                        "type": "mob",
                        "mob": "copper_golem",
                        "pos": [3.5, 1.0, 1.5],
                        "oxidation": "weathered",
                    },
                    {
                        "type": "mob",
                        "mob": "slime",
                        "pos": [0.5, 1.0, 1.5],
                        "size": 3,
                    },
                    {
                        "type": "mob",
                        "mob": "magma_cube",
                        "pos": [1.5, 1.0, 1.5],
                        "size": 2,
                    },
                    {
                        "type": "mob",
                        "mob": "frog",
                        "pos": [2.5, 1.0, 2.5],
                        "variant": "warm",
                    },
                ],
                "inputs": [],
                "outputs": [],
            }

            p_w13_lite = td_p / "w13_parity.litematic"
            p_w13_v3 = td_p / "w13_parity.schem"
            p_w13_nbt = td_p / "w13_parity.nbt"
            p_w13_mcs = td_p / "w13_parity.mcstructure"
            p_w13_mcf = td_p / "w13_parity.mcfunction"

            save_litematic(nbt_circuit, p_w13_lite)
            export_sponge_schem(nbt_circuit, p_w13_v3, version=3)
            save_structure_nbt(nbt_circuit, p_w13_nbt)
            save_mcstructure(nbt_circuit, p_w13_mcs)
            p_w13_mcf.write_text(export_mcfunction(nbt_circuit, include_nbt=True), encoding="utf-8")

            # Raw Java NBT check: JSON text CustomName & Passengers list
            _, raw_lite13 = read_nbt_bytes(p_w13_lite.read_bytes())
            reg0 = next(iter(raw_lite13["Regions"].values()))
            raw_cart = [e for e in reg0["Entities"] if e["id"] == "minecraft:hopper_minecart"][0]
            self.assertEqual(json.loads(raw_cart["CustomName"]), {"text": "Express Cart"})
            self.assertEqual(raw_cart["PersistenceRequired"], 1)
            self.assertEqual(raw_cart["Items"][0]["id"], "minecraft:emerald")
            self.assertEqual(len(raw_cart["Passengers"]), 1)

            # Raw Bedrock NBT check: Persistent + reversed Armor [head, chest, legs, feet]
            _, raw_mcs13 = read_nbt_bytes(p_w13_mcs.read_bytes(), little_endian=True)
            b_stand = [e for e in raw_mcs13["structure"]["entities"] if e["identifier"] == "minecraft:armor_stand"][0]
            self.assertEqual(b_stand["Armor"][0]["Name"], "minecraft:turtle_helmet")
            self.assertEqual(b_stand["Armor"][3]["Name"], "minecraft:iron_boots")
            b_cart = [e for e in raw_mcs13["structure"]["entities"] if e["identifier"] == "minecraft:hopper_minecart"][0]
            self.assertEqual(b_cart["CustomName"], "Express Cart")
            self.assertEqual(b_cart["Persistent"], 1)

            # Full round-trip assertions across ALL 5 formats!
            for fmt_lbl, rel in (
                ("litematic", load_litematic(p_w13_lite)),
                ("schem_v3", load_schem(p_w13_v3)),
                ("structure_nbt", load_structure_nbt(p_w13_nbt)),
                ("mcstructure", load_mcstructure(p_w13_mcs)),
                ("mcfunction", load_mcfunction(p_w13_mcf)),
            ):
                rbm = {tuple(b["pos"]): b for b in rel["blocks"]}
                # Edge Case 6: Banner, Beacon, CommandBlock
                self.assertEqual(
                    rbm[(1, 0, 0)]["patterns"],
                    [{"pattern": "cross", "color": "yellow"}, {"pattern": "border", "color": "black"}],
                    fmt_lbl,
                )
                self.assertEqual(rbm[(2, 0, 0)]["primary_effect"], "speed", fmt_lbl)
                self.assertEqual(rbm[(2, 0, 0)]["secondary_effect"], "regeneration", fmt_lbl)
                self.assertEqual(rbm[(2, 0, 0)]["levels"], 4, fmt_lbl)
                self.assertEqual(rbm[(3, 0, 0)]["command"], "say wave13_ok", fmt_lbl)
                self.assertIs(rbm[(3, 0, 0)]["auto"], True, fmt_lbl)
                self.assertIs(rbm[(3, 0, 0)]["track_output"], False, fmt_lbl)
                self.assertIs(rbm[(3, 0, 0)]["powered"], True, fmt_lbl)

                ents = rel.get("entities") or []
                # Edge Case 1, 2, 3: Cart -> Boat -> Villager recursive passengers + inventory.slots + flags
                cart_e = [e for e in ents if e.get("type") == "hopper_minecart"][0]
                self.assertEqual(cart_e["custom_name"], "Express Cart", fmt_lbl)
                self.assertTrue(cart_e["persistence_required"], fmt_lbl)
                self.assertTrue(cart_e["silent"], fmt_lbl)
                self.assertTrue(cart_e["invulnerable"], fmt_lbl)
                self.assertEqual(cart_e["items"][0]["item"], "emerald", fmt_lbl)
                self.assertEqual(cart_e["items"][0]["count"], 9, fmt_lbl)
                self.assertEqual(len(cart_e["passengers"]), 1, fmt_lbl)
                boat_p = cart_e["passengers"][0]
                self.assertEqual(boat_p["type"], "chest_boat", fmt_lbl)
                self.assertEqual(boat_p["custom_name"], "Deck Boat", fmt_lbl)
                self.assertEqual(boat_p["items"][0]["item"], "diamond", fmt_lbl)
                self.assertEqual(boat_p["items"][0]["count"], 3, fmt_lbl)
                vil_p = boat_p["passengers"][0]
                self.assertEqual(vil_p["mob"], "villager", fmt_lbl)
                self.assertEqual(vil_p["custom_name"], "Captain Lib", fmt_lbl)
                self.assertTrue(vil_p["no_ai"], fmt_lbl)
                self.assertEqual(
                    vil_p["villager_data"],
                    {"profession": "librarian", "level": 5, "type": "taiga"},
                    fmt_lbl,
                )

                # Edge Case 4: ArmorStand
                as_e = [e for e in ents if e.get("type") == "armor_stand"][0]
                self.assertEqual(as_e["custom_name"], "Sentinel", fmt_lbl)
                self.assertEqual([s["item"] for s in as_e["armor_items"]], ["iron_boots", "diamond_leggings", "golden_chestplate", "turtle_helmet"], fmt_lbl)
                self.assertEqual([s["item"] for s in as_e["hand_items"]], ["diamond_sword", "shield"], fmt_lbl)
                self.assertTrue(as_e["show_arms"], fmt_lbl)
                self.assertTrue(as_e["no_base_plate"], fmt_lbl)
                self.assertTrue(as_e["small"], fmt_lbl)
                self.assertTrue(as_e["invisible"], fmt_lbl)
                self.assertTrue(as_e["marker"], fmt_lbl)
                self.assertAlmostEqual(as_e["pose"]["Head"][0], 15.0, places=2, msg=fmt_lbl)
                self.assertAlmostEqual(as_e["pose"]["RightArm"][0], -45.0, places=2, msg=fmt_lbl)

                # Edge Case 5: All 7 Mob Variants
                mobs_by_name = {e["mob"]: e for e in ents if e.get("type") == "mob"}
                self.assertTrue(mobs_by_name["creeper"]["powered"], fmt_lbl)
                self.assertEqual(mobs_by_name["creeper"]["fuse"], 45, fmt_lbl)
                self.assertEqual(mobs_by_name["creeper"]["explosion_radius"], 6, fmt_lbl)
                self.assertEqual(mobs_by_name["sheep"]["color"], 11, fmt_lbl)
                self.assertTrue(mobs_by_name["sheep"]["sheared"], fmt_lbl)
                self.assertEqual(mobs_by_name["mooshroom"]["variant"], "brown", fmt_lbl)
                self.assertEqual(mobs_by_name["copper_golem"]["oxidation"], "weathered", fmt_lbl)
                self.assertEqual(mobs_by_name["slime"]["size"], 3, fmt_lbl)
                self.assertEqual(mobs_by_name["magma_cube"]["size"], 2, fmt_lbl)
                self.assertEqual(mobs_by_name["frog"]["variant"], "warm", fmt_lbl)

            # Edge Case 7: Multi-Region .litematic Metadata Preservation, Overlap Dedup & Export
            mr_circuit = (
                CircuitBuilder("multi_region_demo")
                .fill_box((0, 0, 0), (4, 0, 1), "smooth_stone")
                .chest(2, 1, 0, items=[{"slot": 0, "item": "gold_ingot", "count": 16}])
                .lamp(0, 1, 0)
                .lamp(4, 1, 1)
                .to_dict()
            )
            mr_regions = [
                {"name": "Alpha", "origin": [0, 0, 0], "size": [3, 2, 2]},
                {"name": "Beta", "origin": [2, 0, 0], "size": [3, 2, 2]},
            ]
            p_mr = td_p / "multi_region.litematic"
            export_litematic(mr_circuit, p_mr, regions=mr_regions)

            _, raw_mr = read_nbt_bytes(p_mr.read_bytes())
            self.assertEqual(raw_mr["Metadata"]["RegionCount"], 2)
            self.assertEqual(raw_mr["Metadata"]["EnclosingSize"], {"x": 5, "y": 2, "z": 2})
            self.assertEqual(raw_mr["Metadata"]["TotalVolume"], 24)
            self.assertGreater(raw_mr["Metadata"]["TotalBlocks"], 0)
            self.assertEqual(sorted(raw_mr["Regions"].keys()), ["Alpha", "Beta"])

            insp_mr = inspect_schematic(p_mr)
            self.assertEqual(insp_mr["region_count"], 2)
            self.assertEqual(insp_mr["size"], [5, 2, 2])
            self.assertEqual(insp_mr["volume"], 24)

            loaded_mr = load_litematic(p_mr)
            # Overlapping chest at (2, 1, 0) must be deduplicated to exactly 1 inventory!
            self.assertEqual(len(loaded_mr["inventories"]), 1)
            self.assertEqual(loaded_mr["inventories"][0]["pos"], [2, 1, 0])
            self.assertEqual(loaded_mr["inventories"][0]["slots"][0]["item"], "gold_ingot")
            self.assertEqual(loaded_mr["regions"], mr_regions)

            # Re-export automatically preserves multi-region layout via loaded_mr["regions"]!
            p_mr2 = td_p / "multi_region_reexport.litematic"
            export_litematic(loaded_mr, p_mr2)
            _, raw_mr2 = read_nbt_bytes(p_mr2.read_bytes())
            self.assertEqual(raw_mr2["Metadata"]["RegionCount"], 2)
            self.assertEqual(raw_mr2["Metadata"]["EnclosingSize"], {"x": 5, "y": 2, "z": 2})

    def test_35_wave14_ticks_bedrock_mcfunction_diff_and_parity(self):
        """Wave 14: .litematic pending ticks, 1.21.4 Pale Garden/mobs/projectiles, Bedrock BE/entity parity,
        .mcfunction data merge block & diff_mcfunction_patch, Visualizer colors/BOM filter, Bench P6 & 6 RPCs."""
        import os as _os
        import subprocess as _subproc
        import sys as _sys
        from rsforge import (
            CircuitBuilder,
            RedstoneEngine,
            RedstoneMcpServer,
            crop_circuit,
            diff_mcfunction_patch,
            export_litematic,
            export_mcfunction,
            export_sponge_schem,
            from_minecraft_blockstate,
            inspect_schematic,
            load_litematic,
            load_mcfunction,
            load_mcstructure,
            load_schem,
            load_structure_nbt,
            mirror_circuit,
            parse_mcfunction,
            render_html_report,
            render_html_viewer,
            render_isometric_svg,
            rotate_circuit,
            run_benchmarks,
            save_litematic,
            save_mcstructure,
            save_structure_nbt,
            to_minecraft_blockstate,
            translate_circuit,
        )
        from rsforge.schematics import _parse_entity_nbt, read_nbt_bytes
        from rsforge.visualizer import _svg_block_colors

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)

            # ------------------------------------------------------------------
            # 1. .litematic Pending Block & Fluid Ticks Preservation + Transforms
            # ------------------------------------------------------------------
            ticks_circuit = (
                CircuitBuilder("pending_ticks_lab")
                .floor(0, 0, 4, 2, y=0)
                .repeater(1, 1, 1, facing="east", delay=2)
                .torch(2, 1, 1, attached="down", lit=True)
                .water(3, 1, 1, level=0)
                .lava(4, 1, 1, level=0)
                .to_dict()
            )
            ticks_circuit["pending_block_ticks"] = [
                {"block": "repeater", "pos": [1, 1, 1], "time": 4, "priority": -1, "sub_tick": 101},
                # Intentional duplicate to verify deduplication on (tuple(pos), time, priority, block)
                {"block": "minecraft:repeater", "pos": [1, 1, 1], "time": 4, "priority": -1, "sub_tick": 101},
                {"block": "redstone_torch", "pos": [2, 1, 1], "time": 2, "priority": 0, "sub_tick": 102},
            ]
            ticks_circuit["pending_fluid_ticks"] = [
                {"fluid": "water", "pos": [3, 1, 1], "time": 5, "priority": 0, "sub_tick": 201},
                {"fluid": "minecraft:water", "pos": [3, 1, 1], "time": 5, "priority": 0, "sub_tick": 201},
                {"fluid": "lava", "pos": [4, 1, 1], "time": 30, "priority": 1, "sub_tick": 202},
            ]

            p_ticks = td_p / "ticks_single.litematic"
            save_litematic(ticks_circuit, p_ticks)
            _, raw_ticks = read_nbt_bytes(p_ticks.read_bytes())
            reg_t0 = next(iter(raw_ticks["Regions"].values()))
            self.assertEqual(len(reg_t0["PendingBlockTicks"]), 2)
            self.assertEqual(len(reg_t0["PendingFluidTicks"]), 2)
            self.assertEqual(reg_t0["PendingBlockTicks"][0]["Block"], "minecraft:repeater")
            self.assertEqual(reg_t0["PendingBlockTicks"][0]["Time"], 4)
            self.assertEqual(reg_t0["PendingBlockTicks"][0]["Priority"], -1)
            self.assertEqual(reg_t0["PendingBlockTicks"][0]["SubTick"], 101)
            self.assertEqual(reg_t0["PendingFluidTicks"][0]["Fluid"], "minecraft:water")

            insp_t = inspect_schematic(p_ticks)
            self.assertEqual(insp_t["pending_block_ticks"], 2)
            self.assertEqual(insp_t["pending_fluid_ticks"], 2)

            reloaded_ticks = load_litematic(p_ticks)
            self.assertEqual(len(reloaded_ticks["pending_block_ticks"]), 2)
            self.assertEqual(len(reloaded_ticks["pending_fluid_ticks"]), 2)
            bt_by_pos = {tuple(t["pos"]): t for t in reloaded_ticks["pending_block_ticks"]}
            self.assertEqual(bt_by_pos[(1, 1, 1)], {"block": "repeater", "pos": [1, 1, 1], "time": 4, "priority": -1, "sub_tick": 101})
            self.assertEqual(bt_by_pos[(2, 1, 1)]["block"], "redstone_torch")
            ft_by_pos = {tuple(t["pos"]): t for t in reloaded_ticks["pending_fluid_ticks"]}
            self.assertEqual(ft_by_pos[(3, 1, 1)], {"fluid": "water", "pos": [3, 1, 1], "time": 5, "priority": 0, "sub_tick": 201})
            self.assertEqual(ft_by_pos[(4, 1, 1)]["time"], 30)

            # Multi-region overlapping .litematic pending ticks normalization & dedup
            p_ticks_mr = td_p / "ticks_mr.litematic"
            export_litematic(
                reloaded_ticks,
                p_ticks_mr,
                regions=[
                    {"name": "Left", "origin": [0, 0, 0], "size": [3, 2, 3]},
                    {"name": "Right", "origin": [2, 0, 0], "size": [3, 2, 3]},
                ],
            )
            reloaded_mr_ticks = load_litematic(p_ticks_mr)
            self.assertEqual(len(reloaded_mr_ticks["pending_block_ticks"]), 2)
            self.assertEqual(len(reloaded_mr_ticks["pending_fluid_ticks"]), 2)

            # Transforms preserve & transform pending ticks coordinates alongside blocks
            t_shift = translate_circuit(reloaded_ticks, 10, 5, -2)
            self.assertEqual(t_shift["pending_block_ticks"][0]["pos"], [11, 6, -1])
            self.assertEqual(t_shift["pending_fluid_ticks"][0]["pos"], [13, 6, -1])

            t_rot = rotate_circuit(reloaded_ticks, 90)
            # (1, 1, 1) rotated 90 CW -> (-z, y, x) = (-1, 1, 1)
            self.assertEqual(t_rot["pending_block_ticks"][0]["pos"], [-1, 1, 1])

            t_mir = mirror_circuit(reloaded_ticks, "x")
            self.assertEqual(t_mir["pending_block_ticks"][0]["pos"], [-1, 1, 1])

            t_crop = crop_circuit(reloaded_ticks, (1, 0, 0), (3, 2, 2), normalize_origin=True)
            self.assertEqual(len(t_crop["pending_block_ticks"]), 2)
            self.assertEqual(t_crop["pending_block_ticks"][0]["pos"], [0, 1, 1])
            self.assertEqual(len(t_crop["pending_fluid_ticks"]), 1)
            self.assertEqual(t_crop["pending_fluid_ticks"][0]["fluid"], "water")
            self.assertEqual(t_crop["pending_fluid_ticks"][0]["pos"], [2, 1, 1])

            # ------------------------------------------------------------------
            # 2. Expanded Mobs, Snow Golem Pumpkin, Projectiles & 1.21.4 Pale Garden Parity
            # ------------------------------------------------------------------
            # Direct Java blockstate round-trip check for all 7 Pale Garden & Trial Chamber blocks
            for raw_bs in (
                "minecraft:creaking_heart[axis=z,creaking_heart_state=awake]",
                "minecraft:creaking_heart[axis=x,creaking_heart_state=dormant]",
                "minecraft:creaking_heart[axis=y,creaking_heart_state=uprooted]",
                "minecraft:pale_hanging_moss[tip=true]",
                "minecraft:pale_hanging_moss[tip=false]",
                "minecraft:open_eyeblossom",
                "minecraft:closed_eyeblossom",
                "minecraft:resin_clump[down=true,north=true,waterlogged=true]",
                "minecraft:trial_spawner[ominous=true,trial_spawner_state=active]",
                "minecraft:vault[facing=south,ominous=true,vault_state=unlocking]",
            ):
                from rsforge.schematics import parse_blockstate_string
                bn, bp = parse_blockstate_string(raw_bs)
                blk_p = from_minecraft_blockstate(bn, bp)
                self.assertIsNotNone(blk_p, raw_bs)
                self.assertEqual(to_minecraft_blockstate(blk_p, waterlogged=bool(blk_p.get("waterlogged"))), raw_bs)

            # Legacy 1.20.4 Item.tag.Potion parsing check
            legacy_pot = _parse_entity_nbt(
                {
                    "id": "minecraft:potion",
                    "Pos": [1.5, 2.0, 1.5],
                    "Item": {"id": "minecraft:lingering_potion", "Count": 1, "tag": {"Potion": "minecraft:oozing"}},
                }
            )
            self.assertEqual(legacy_pot["type"], "lingering_potion")
            self.assertEqual(legacy_pot["potion"], "oozing")

            w14_b = (
                CircuitBuilder("w14_pale_trial_mobs")
                .floor(0, 0, 6, 3, y=0)
                .trial_spawner(0, 1, 0, state="active", ominous=True)
                .vault(1, 1, 0, facing="east", state="active", ominous=True)
                .creaking_heart(2, 1, 0, state="awake", axis="z")
                .pale_hanging_moss(3, 1, 0, tip=True)
                .eyeblossom(4, 1, 0, open=True)
                .eyeblossom(5, 1, 0, open=False)
                .block(6, 1, 0, "resin_clump", props={"down": "true", "north": "true"}, waterlogged=True)
                .splash_potion((1.5, 2.0, 1.5), vel=(0.1, 0.2, 0.0), potion="wind_charged")
                .add_entity("lingering_potion", (2.5, 2.0, 1.5), potion="weaving")
                .add_entity(
                    "firework_rocket",
                    (3.5, 2.0, 1.5),
                    flight_duration=3,
                    life=12,
                    lifetime=40,
                    shot_at_angle=True,
                )
                .wind_charge((4.5, 2.0, 1.5), vel=(0.5, 0.0, 0.0))
                .fishing_bobber((5.5, 2.0, 1.5))
                .add_entity("wither_skull", (0.5, 2.5, 2.5), charged=True)
                .add_entity("experience_bottle", (1.5, 2.5, 2.5))
                .wither((0.5, 1.0, 2.5))
                .ravager((1.5, 1.0, 2.5))
                .vex((2.5, 1.0, 2.5))
                .zombie_villager((3.5, 1.0, 2.5), profession="librarian", conversion_time=1200)
                .mob("snow_golem", (4.5, 1.0, 2.5), sheared=True)
            )
            extra_mobs = (
                "pillager", "evoker", "vindicator", "cave_spider", "husk",
                "phantom", "ender_dragon", "piglin_brute", "elder_guardian",
            )
            for idx_m, m_id in enumerate(extra_mobs):
                w14_b.mob(m_id, (0.5 + (idx_m % 6), 1.0, 3.5))
            w14_c = w14_b.to_dict()

            p_w14_lite = td_p / "w14.litematic"
            p_w14_v3 = td_p / "w14.schem"
            p_w14_nbt = td_p / "w14.nbt"
            p_w14_mcs = td_p / "w14.mcstructure"
            p_w14_mcf = td_p / "w14.mcfunction"
            save_litematic(w14_c, p_w14_lite)
            export_sponge_schem(w14_c, p_w14_v3, version=3)
            save_structure_nbt(w14_c, p_w14_nbt)
            save_mcstructure(w14_c, p_w14_mcs)
            p_w14_mcf.write_text(export_mcfunction(w14_c, include_nbt=True), encoding="utf-8")

            # Raw Java NBT checks
            _, raw_l14 = read_nbt_bytes(p_w14_lite.read_bytes())
            l14_ents = next(iter(raw_l14["Regions"].values()))["Entities"]
            raw_sg = [e for e in l14_ents if e["id"] == "minecraft:snow_golem"][0]
            self.assertEqual(raw_sg["Pumpkin"], 0)
            raw_sp = [e for e in l14_ents if e["id"] == "minecraft:splash_potion"][0]
            self.assertEqual(raw_sp["Item"]["components"]["minecraft:potion_contents"]["potion"], "minecraft:wind_charged")
            raw_fw = [e for e in l14_ents if e["id"] == "minecraft:firework_rocket"][0]
            self.assertEqual(raw_fw["FireworksItem"]["components"]["minecraft:fireworks"]["flight_duration"], 3)
            self.assertEqual(raw_fw["Life"], 12)
            self.assertEqual(raw_fw["LifeTime"], 40)
            self.assertEqual(raw_fw["ShotAtAngle"], 1)
            raw_ws = [e for e in l14_ents if e["id"] == "minecraft:wither_skull"][0]
            self.assertEqual(raw_ws["dangerous"], 1)

            # Raw Bedrock NBT check for snow_golem Pumpkin & wither_skull_dangerous
            _, raw_m14 = read_nbt_bytes(p_w14_mcs.read_bytes(), little_endian=True)
            b14_ents = raw_m14["structure"]["entities"]
            b_sg = [e for e in b14_ents if e["identifier"] == "minecraft:snow_golem"][0]
            self.assertEqual(b_sg["Pumpkin"], 0)
            self.assertTrue(any(e["identifier"] == "minecraft:wither_skull_dangerous" for e in b14_ents))

            # Full round-trip across ALL 5 formats!
            for fmt_lbl, rel in (
                ("litematic", load_litematic(p_w14_lite)),
                ("schem_v3", load_schem(p_w14_v3)),
                ("structure_nbt", load_structure_nbt(p_w14_nbt)),
                ("mcstructure", load_mcstructure(p_w14_mcs)),
                ("mcfunction", load_mcfunction(p_w14_mcf)),
            ):
                rbm = {tuple(b["pos"]): b for b in rel["blocks"]}
                self.assertEqual(rbm[(0, 1, 0)]["type"], "trial_spawner", fmt_lbl)
                self.assertEqual(rbm[(0, 1, 0)]["props"]["trial_spawner_state"], "active", fmt_lbl)
                self.assertEqual(rbm[(0, 1, 0)]["props"]["ominous"], "true", fmt_lbl)
                self.assertEqual(rbm[(1, 1, 0)]["type"], "vault", fmt_lbl)
                self.assertEqual(rbm[(1, 1, 0)]["props"]["facing"], "east", fmt_lbl)
                self.assertEqual(rbm[(1, 1, 0)]["props"]["vault_state"], "active", fmt_lbl)
                self.assertEqual(rbm[(1, 1, 0)]["props"]["ominous"], "true", fmt_lbl)
                self.assertEqual(rbm[(2, 1, 0)]["type"], "creaking_heart", fmt_lbl)
                self.assertEqual(rbm[(2, 1, 0)]["props"]["creaking_heart_state"], "awake", fmt_lbl)
                self.assertEqual(rbm[(2, 1, 0)]["props"]["axis"], "z", fmt_lbl)
                self.assertEqual(rbm[(3, 1, 0)]["props"]["tip"], "true", fmt_lbl)
                self.assertEqual(rbm[(4, 1, 0)]["type"], "open_eyeblossom", fmt_lbl)
                self.assertEqual(rbm[(5, 1, 0)]["type"], "closed_eyeblossom", fmt_lbl)
                self.assertEqual(rbm[(6, 1, 0)]["type"], "resin_clump", fmt_lbl)
                self.assertEqual(rbm[(6, 1, 0)]["props"]["down"], "true", fmt_lbl)
                self.assertEqual(rbm[(6, 1, 0)]["props"]["north"], "true", fmt_lbl)
                self.assertIn([6, 1, 0], rel.get("waterlogged") or [], fmt_lbl)

                ents = rel.get("entities") or []
                by_type = {e["type"]: e for e in ents if e.get("type") != "mob"}
                mobs_map = {e["mob"]: e for e in ents if e.get("type") == "mob"}
                self.assertEqual(by_type["splash_potion"]["potion"], "wind_charged", fmt_lbl)
                self.assertEqual(by_type["lingering_potion"]["potion"], "weaving", fmt_lbl)
                self.assertEqual(by_type["firework_rocket"]["flight_duration"], 3, fmt_lbl)
                self.assertEqual(by_type["firework_rocket"]["life"], 12, fmt_lbl)
                self.assertEqual(by_type["firework_rocket"]["lifetime"], 40, fmt_lbl)
                self.assertTrue(by_type["firework_rocket"]["shot_at_angle"], fmt_lbl)
                self.assertIn("wind_charge", by_type, fmt_lbl)
                self.assertIn("fishing_bobber", by_type, fmt_lbl)
                self.assertTrue(by_type["wither_skull"]["charged"], fmt_lbl)
                self.assertIn("experience_bottle", by_type, fmt_lbl)

                self.assertTrue(mobs_map["snow_golem"]["sheared"], fmt_lbl)
                self.assertEqual(mobs_map["zombie_villager"]["profession"], "librarian", fmt_lbl)
                self.assertEqual(mobs_map["zombie_villager"]["conversion_time"], 1200, fmt_lbl)
                for req_m in ("wither", "ravager", "vex", *extra_mobs):
                    self.assertIn(req_m, mobs_map, f"{fmt_lbl}:{req_m}")

            # ------------------------------------------------------------------
            # 3. Bedrock .mcstructure Block-Entity & Entity Parity
            # ------------------------------------------------------------------
            be_circuit = (
                CircuitBuilder("w14_bedrock_be_parity")
                .floor(0, 0, 6, 1, y=0)
                .brewing_stand(0, 1, 0, items={0: "potion", 3: "breeze_rod", 4: ("blaze_powder", 8)}, brew_time=240, fuel=15)
                .furnace(1, 1, 0, facing="east", items={0: ("raw_iron", 12), 1: ("coal", 4)}, lit=True)
                .blast_furnace(2, 1, 0, facing="south", items={0: ("raw_gold", 6)}, lit=True)
                .smoker(3, 1, 0, facing="west", items={0: ("beef", 8)}, lit=False)
                .chiseled_bookshelf(4, 1, 0, facing="north", items={0: "book", 3: "enchanted_book"}, last_interacted_slot=3)
                .copper_chest((5, 1, 0), items=[("copper_ingot", 32)])
                .shelf((6, 1, 0), items={0: "redstone", 2: "diamond"})
                .item_frame((1.5, 2.5, 0.5), facing="east", item="diamond", rotation=3)
                .item_frame((2.5, 2.5, 0.5), facing="south", item="compass", rotation=5, glow=True)
                .add_entity("falling_block", (0.5, 2.5, 0.5), block="gravel")
                .add_entity("xp_orb", (3.5, 2.5, 0.5), value=17)
                .add_entity("arrow", (4.5, 2.5, 0.5), stuck=True)
                .trident((5.5, 2.5, 0.5), stuck=True)
                .to_dict()
            )
            # Attach burn_time/cook_time to furnaces, decorated_pot + beehive
            for b in be_circuit["blocks"]:
                if b["pos"] == [1, 1, 0]:
                    b["burn_time"] = 800
                    b["cook_time"] = 110
                elif b["pos"] == [2, 1, 0]:
                    b["burn_time"] = 400
                    b["cook_time"] = 55
                elif b["pos"] == [3, 1, 0]:
                    b["burn_time"] = 200
                    b["cook_time"] = 25
                elif b["pos"] == [6, 1, 0]:
                    b["props"] = {"facing": "south", "powered": "true", "side_chain": "center"}
            be_circuit["blocks"].append(
                {
                    "pos": [0, 1, 1],
                    "type": "decorated_pot",
                    "props": {"facing": "east"},
                    "sherds": ["archer_pottery_sherd", "burn_pottery_sherd", "brick", "skull_pottery_sherd"],
                    "item": {"item": "emerald", "count": 12},
                }
            )
            be_circuit["blocks"].append(
                {
                    "pos": [1, 1, 1],
                    "type": "beehive",
                    "props": {"facing": "west", "honey_level": "4"},
                    "honey_level": 4,
                    "bees": [
                        {"entity_data": {"id": "minecraft:bee", "HasNectar": True}, "min_ticks_in_hive": 600, "ticks_in_hive": 180}
                    ],
                }
            )

            p_be_mcs = td_p / "w14_be.mcstructure"
            save_mcstructure(be_circuit, p_be_mcs)
            _, raw_be_mcs = read_nbt_bytes(p_be_mcs.read_bytes(), little_endian=True)
            bpd = raw_be_mcs["structure"]["palette"]["default"]["block_position_data"]
            be_by_id = {v["block_entity_data"]["id"]: v["block_entity_data"] for v in bpd.values()}
            self.assertEqual(be_by_id["BrewingStand"]["CookTime"], 240)
            self.assertEqual(be_by_id["BrewingStand"]["FuelAmount"], 15)
            self.assertEqual(be_by_id["BrewingStand"]["FuelTotal"], 20)
            self.assertEqual(be_by_id["Furnace"]["BurnTime"], 800)
            self.assertEqual(be_by_id["Furnace"]["CookTime"], 110)
            self.assertEqual(be_by_id["BlastFurnace"]["BurnTime"], 400)
            self.assertEqual(be_by_id["Smoker"]["CookTime"], 25)
            self.assertEqual(be_by_id["DecoratedPot"]["sherds"][0], "minecraft:archer_pottery_sherd")
            self.assertEqual(be_by_id["DecoratedPot"]["item"]["Name"], "minecraft:emerald")
            self.assertEqual(be_by_id["Beehive"]["Occupants"][0]["TicksLeftToStay"], 420)
            self.assertEqual(be_by_id["Beehive"]["Occupants"][0]["MinOccupationTicks"], 600)
            self.assertEqual(be_by_id["ChiseledBookshelf"]["LastInteractedSlot"], 3)

            rel_be = load_mcstructure(p_be_mcs)
            rbm_be = {tuple(b["pos"]): b for b in rel_be["blocks"]}
            rinv_be = {tuple(iv["pos"]): iv for iv in rel_be.get("inventories") or []}
            self.assertEqual(rbm_be[(0, 1, 0)]["brew_time"], 240)
            self.assertEqual(rbm_be[(0, 1, 0)]["fuel"], 15)
            self.assertEqual(rbm_be[(1, 1, 0)]["burn_time"], 800)
            self.assertEqual(rbm_be[(1, 1, 0)]["cook_time"], 110)
            self.assertEqual(rbm_be[(2, 1, 0)]["burn_time"], 400)
            self.assertEqual(rbm_be[(3, 1, 0)]["cook_time"], 25)
            self.assertEqual(rbm_be[(4, 1, 0)]["last_interacted_slot"], 3)
            self.assertEqual({s["slot"] for s in rinv_be[(4, 1, 0)]["slots"]}, {0, 3})
            self.assertEqual(rbm_be[(5, 1, 0)]["kind"], "copper_chest")
            self.assertEqual(rinv_be[(5, 1, 0)]["slots"][0]["item"], "copper_ingot")
            self.assertEqual(rbm_be[(6, 1, 0)]["kind"], "shelf")
            self.assertEqual(rbm_be[(6, 1, 0)]["props"]["side_chain"], "center")
            self.assertEqual(rbm_be[(6, 1, 0)]["props"]["powered"], "true")
            self.assertEqual(
                rbm_be[(0, 1, 1)]["sherds"],
                ["archer_pottery_sherd", "burn_pottery_sherd", "brick", "skull_pottery_sherd"],
            )
            self.assertEqual(rinv_be[(0, 1, 1)]["slots"][0]["item"], "emerald")
            self.assertEqual(rinv_be[(0, 1, 1)]["slots"][0]["count"], 12)
            self.assertEqual(rbm_be[(1, 1, 1)]["bees"][0]["ticks_in_hive"], 180)
            self.assertTrue(rbm_be[(1, 1, 1)]["bees"][0]["entity_data"]["HasNectar"])

            be_ents = {e["type"]: e for e in rel_be.get("entities") or []}
            self.assertEqual(be_ents["falling_block"]["block"], "gravel")
            self.assertEqual(be_ents["item_frame"]["item"], "diamond")
            self.assertEqual(be_ents["item_frame"]["facing"], "east")
            self.assertEqual(be_ents["item_frame"]["rotation"], 3)
            self.assertEqual(be_ents["glow_item_frame"]["item"], "compass")
            self.assertEqual(be_ents["xp_orb"]["value"], 17)
            self.assertTrue(be_ents["arrow"]["stuck"])
            self.assertTrue(be_ents["trident"]["stuck"])

            # ------------------------------------------------------------------
            # 4. .mcfunction `data merge block`, Branding Polish, diff_mcfunction_patch, CLI & MCP
            # ------------------------------------------------------------------
            mcf_dm = export_mcfunction(be_circuit, include_nbt=True, compress_fill=True, data_merge=True)
            self.assertIn("# RSEngineMC export:", mcf_dm)
            self.assertNotIn("# RedstoneForge", mcf_dm)
            self.assertIn("data merge block ~", mcf_dm)
            for ln in mcf_dm.splitlines():
                if ln.startswith("setblock "):
                    self.assertNotIn("{", ln, f"data_merge=True must keep setblock SNBT-free: {ln}")
            parsed_dm = parse_mcfunction(mcf_dm, name="dm_rt")
            p_dm_bm = {tuple(b["pos"]): b for b in parsed_dm["blocks"]}
            p_dm_inv = {tuple(iv["pos"]): iv for iv in parsed_dm.get("inventories") or []}
            self.assertEqual(p_dm_bm[(0, 1, 0)]["brew_time"], 240)
            self.assertEqual(p_dm_bm[(0, 1, 0)]["fuel"], 15)
            self.assertEqual(p_dm_bm[(1, 1, 0)]["burn_time"], 800)
            self.assertEqual(p_dm_bm[(1, 1, 0)]["cook_time"], 110)
            self.assertEqual(p_dm_bm[(4, 1, 0)]["last_interacted_slot"], 3)
            self.assertEqual(p_dm_inv[(0, 1, 1)]["slots"][0]["item"], "emerald")

            # Standalone hand-authored `data merge block` with `~` coordinates
            hand_mcf = (
                "setblock ~2 ~5 ~-1 minecraft:chest[facing=north]\n"
                'data merge block ~2 ~5 ~-1 {Items:[{Slot:0b,id:"minecraft:redstone",count:42}]}\n'
            )
            hand_c = parse_mcfunction(hand_mcf)
            self.assertEqual(hand_c["inventories"][0]["slots"][0]["item"], "redstone")
            self.assertEqual(hand_c["inventories"][0]["slots"][0]["count"], 42)

            # diff_mcfunction_patch minimal incremental commands
            ca_diff = (
                CircuitBuilder("before")
                .floor(0, 0, 2, 0, y=0)
                .repeater(1, 1, 0, facing="east", delay=1)
                .lamp(2, 1, 0)
                .to_dict()
            )
            cb_diff = (
                CircuitBuilder("after")
                .floor(0, 0, 2, 0, y=0)
                .repeater(1, 1, 0, facing="east", delay=4)
                .chest(0, 1, 0, items=[("diamond", 5)])
                .to_dict()
            )
            patch_str = diff_mcfunction_patch(ca_diff, cb_diff, origin=(10, 20, 30), include_nbt=True)
            patch_cmds = [ln for ln in patch_str.splitlines() if ln.strip() and not ln.startswith("#")]
            # Only 3 blocks changed: -lamp@(2,1,0), ~repeater@(1,1,0), +chest@(0,1,0); 3 floor blocks unchanged!
            self.assertEqual(len(patch_cmds), 3, patch_cmds)
            self.assertIn("setblock ~12 ~21 ~30 minecraft:air", patch_cmds)
            self.assertTrue(any("setblock ~11 ~21 ~30 minecraft:repeater[" in ln and "delay=4" in ln for ln in patch_cmds))
            self.assertTrue(any("setblock ~10 ~21 ~30 minecraft:chest[" in ln and "diamond" in ln for ln in patch_cmds))

            # Identical circuits -> 0 setblock commands
            patch_same = diff_mcfunction_patch(ca_diff, ca_diff)
            self.assertEqual([ln for ln in patch_same.splitlines() if ln.strip() and not ln.startswith("#")], [])

            # CLI `diff --out-patch` and `export-mcfunction --data-merge`
            p_ca = td_p / "ca.json"
            p_cb = td_p / "cb.json"
            p_ca.write_text(json.dumps(ca_diff), encoding="utf-8")
            p_cb.write_text(json.dumps(cb_diff), encoding="utf-8")
            p_patch_cli = td_p / "cli_patch.mcfunction"
            p_dm_cli = td_p / "cli_dm.mcfunction"
            env_cli = dict(_os.environ, PYTHONPATH=str(Path(__file__).resolve().parents[1]))
            res_diff_cli = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "diff", str(p_ca), str(p_cb), "--out-patch", str(p_patch_cli), "--json"],
                capture_output=True,
                text=True,
                env=env_cli,
                check=True,
            )
            diff_cli_j = json.loads(res_diff_cli.stdout)
            self.assertEqual(diff_cli_j["patch_commands"], 3)
            self.assertTrue(p_patch_cli.exists())

            res_mcf_cli = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "export-mcfunction", str(p_cb), "-o", str(p_dm_cli), "--data-merge", "--json"],
                capture_output=True,
                text=True,
                env=env_cli,
                check=True,
            )
            mcf_cli_j = json.loads(res_mcf_cli.stdout)
            self.assertTrue(mcf_cli_j["data_merge"])
            self.assertIn("data merge block ~", p_dm_cli.read_text(encoding="utf-8"))

            p_exp_dm_cli = td_p / "cli_exp_dm.mcfunction"
            _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "export", str(p_cb), "-o", str(p_exp_dm_cli), "--data-merge", "--json"],
                capture_output=True,
                text=True,
                env=env_cli,
                check=True,
            )
            self.assertIn("data merge block ~", p_exp_dm_cli.read_text(encoding="utf-8"))

            # MCP Code Mode `rs.circuit.diff_patch`, catalog entries & entities resource
            mcp = RedstoneMcpServer(mode="code", engine=self.engine)
            mcp.circuits["w14_a"] = ca_diff
            mcp.circuits["w14_b"] = cb_diff
            p_mcp_patch = td_p / "mcp_patch.mcfunction"
            mcp_patch_res = mcp._rs_api.circuit.diff_patch("w14_a", "w14_b", output_path=str(p_mcp_patch))
            self.assertEqual(mcp_patch_res["command_count"], 3)
            self.assertTrue(p_mcp_patch.exists())

            ent_doc = json.loads(mcp.read_resource("rsenginemc://mechanics/entities")["contents"][0]["text"])
            for proj_k in ("splash_potion", "firework_rocket", "fishing_bobber", "wither_skull", "experience_bottle"):
                self.assertIn(proj_k, ent_doc["projectiles"])
            w14_mob_names = {m["mob"] for m in ent_doc["wave14_mobs"]}
            for req_wm in ("wither", "ravager", "vex", "zombie_villager"):
                self.assertIn(req_wm, w14_mob_names)
            for req_pg in ("trial_spawner", "vault", "creaking_heart", "pale_hanging_moss", "eyeblossom", "resin_clump"):
                self.assertIn(req_pg, ent_doc["pale_garden_and_trial_blocks"])

            # ------------------------------------------------------------------
            # 5. Visualizer Wave 14 Colors + Branding + Zero-URL HTML Report BOM Filter
            # ------------------------------------------------------------------
            default_fallback = ("#94a3b8", "#64748b", "#475569")
            w14_color_blocks = [
                {"type": "trial_spawner", "props": {"ominous": "true"}},
                {"type": "vault", "props": {"ominous": "false"}},
                {"type": "creaking_heart", "props": {"creaking_heart_state": "awake"}},
                {"type": "pale_oak_log"},
                {"type": "pale_oak_planks"},
                {"type": "pale_oak_leaves"},
                {"type": "pale_hanging_moss"},
                {"type": "open_eyeblossom"},
                {"type": "closed_eyeblossom"},
                {"type": "resin_block"},
                {"type": "resin_bricks"},
                {"type": "resin_clump"},
                {"type": "copper_golem_statue"},
                {"type": "container", "kind": "copper_chest"},
                {"type": "container", "kind": "shelf"},
            ]
            for blk_c in w14_color_blocks:
                self.assertNotEqual(_svg_block_colors(blk_c), default_fallback, f"Missing Wave 14 color for {blk_c}")

            viewer_html = render_html_viewer({"blocks": []})
            self.assertIn("RSEngineMC Circuit", viewer_html)
            self.assertNotIn("RedstoneForge Circuit", viewer_html)
            for js_kw in ("trial_spawner", "creaking_heart", "resin_block", "copper_golem_statue", "copper_chest", "shelf"):
                self.assertIn(f'"{js_kw}"', viewer_html)
            svg_default = render_isometric_svg({"blocks": []})
            self.assertIn("RSEngineMC Circuit", svg_default)
            self.assertNotIn("RedstoneForge Circuit", svg_default)

            rep_html = render_html_report(w14_c, ticks=4, versions="none")
            self.assertNotIn("http://", rep_html.lower())
            self.assertNotIn("https://", rep_html.lower())
            self.assertFalse(any(ord(ch) >= 0x1F300 for ch in rep_html))
            self.assertIn('id="bom-search"', rep_html)
            self.assertIn('id="bom-layer-filter"', rep_html)
            self.assertIn('id="btn-copy-csv"', rep_html)
            self.assertIn("applyBomFilters", rep_html)
            self.assertIn('data-y="0"', rep_html)
            self.assertIn('data-y="1"', rep_html)

            # ------------------------------------------------------------------
            # 6. Benchmark P6 Overlap + 6 Wave 14 RPCs & Templates Check
            # ------------------------------------------------------------------
            bench_all = run_benchmarks(engine=self.engine, suite="all", quick=True)
            self.assertGreater(len(bench_all["metrics"]), 5)
            bench_wasm = run_benchmarks(engine=self.engine, suite="wasm", quick=True)
            self.assertIsInstance(bench_wasm["metrics"], list)

            # Verify all 6 Wave 14 RPCs are cataloged & wired with exact payloads
            from rsforge.mcp_server import _CATALOG_BY_NAME, CODE_MODE_GUIDE_MD
            for rpc_name in (
                "timeline.interact_vault",
                "timeline.cure_villager",
                "timeline.apply_ominous_bottle",
                "timeline.ring_bell",
                "timeline.reel_fishing_bobber",
                "timeline.damage_mob",
                "circuit.diff_patch",
            ):
                self.assertIn(rpc_name, _CATALOG_BY_NAME)
            self.assertIn("diff_patch", CODE_MODE_GUIDE_MD)
            self.assertIn("interact_vault", CODE_MODE_GUIDE_MD)

            # Payload schema check via stubbed engine.call (guaranteed even before Wave 14 Rust binary finishes)
            recorded_calls = []
            stub_eng = RedstoneEngine()
            stub_eng.call = lambda m, p=None: (recorded_calls.append((m, p)) or {"ok": True})  # type: ignore[method-assign]
            stub_eng.timeline_interact_vault(7, (1, 2, 3), player="alex", key_item="ominous_trial_key")
            stub_eng.timeline_cure_villager(7, 42, fast_ticks=20)
            stub_eng.timeline_apply_ominous_bottle(7, amplifier=3)
            stub_eng.timeline_ring_bell(7, (4, 5, 6))
            stub_eng.timeline_reel_fishing_bobber(7, 99)
            stub_eng.timeline_damage_mob(7, 55, amount=6.5)
            self.assertEqual(
                recorded_calls,
                [
                    ("timeline_interact_vault", {"timeline_id": 7, "pos": [1, 2, 3], "player": "alex", "key_item": "ominous_trial_key"}),
                    ("timeline_cure_villager", {"timeline_id": 7, "entity_id": 42, "fast_ticks": 20}),
                    ("timeline_apply_ominous_bottle", {"timeline_id": 7, "amplifier": 3}),
                    ("timeline_ring_bell", {"timeline_id": 7, "pos": [4, 5, 6]}),
                    ("timeline_reel_fishing_bobber", {"timeline_id": 7, "entity_id": 99}),
                    ("timeline_damage_mob", {"timeline_id": 7, "entity_id": 55, "amount": 6.5}),
                ],
            )

            # Live Rust Wave 14 binary exercise when rebuilt (#86-#88 + 6 new RPCs)
            tpl_names = [t["name"] for t in self.engine.list_templates()]
            if len(tpl_names) >= 88:
                for idx_tpl in range(85, len(tpl_names)):
                    tpl_c = self.engine.get_template(tpl_names[idx_tpl])
                    self.assertGreater(len(tpl_c.get("blocks") or []), 0)
                tl_probe = self.engine.timeline_open(w14_c, version="java_1_21_4")
                tid_p = int(tl_probe["timeline_id"])
                try:
                    om_res = mcp._rs_api.timeline.apply_ominous_bottle(tid_p, amplifier=1)
                    self.assertIsInstance(om_res, dict)
                    v_res = mcp._rs_api.timeline.interact_vault(tid_p, [1, 1, 0], player="p1", key_item="ominous_trial_key")
                    self.assertIsInstance(v_res, dict)
                    bell_res = mcp._rs_api.timeline.ring_bell(tid_p, [0, 1, 0])
                    self.assertIsInstance(bell_res, dict)
                    live_ents = (tl_probe.get("state") or {}).get("entities") or []
                    from rsforge.client import RedstoneEngineError
                    zv_ents = [e for e in live_ents if e.get("mob") == "zombie_villager"]
                    if zv_ents and "id" in zv_ents[0]:
                        with self.assertRaisesRegex(RedstoneEngineError, "Weakness"):
                            mcp._rs_api.timeline.cure_villager(tid_p, int(zv_ents[0]["id"]), fast_ticks=10)
                    # Exercise full SPLASH_WEAKNESS -> cure_villager on live #88 villager_trading_raid_trial_lab
                    lab88 = self.engine.get_template("villager_trading_raid_trial_lab")
                    tl88 = self.engine.timeline_open(lab88, version="java_1_21_4")
                    tid88 = int(tl88["timeline_id"])
                    try:
                        self.engine.timeline_edit_at(tid88, 0, {"type": "set_input", "port": "SPLASH_WEAKNESS", "value": 1})
                        st88 = self.engine.timeline_step(tid88, ticks=8)
                        zv88 = [e for e in (st88.get("entities") or []) if e.get("mob") == "zombie_villager"]
                        self.assertTrue(zv88)
                        self.assertIsInstance(
                            mcp._rs_api.timeline.cure_villager(tid88, int(zv88[0]["id"]), fast_ticks=10),
                            dict,
                        )
                    finally:
                        self.engine.timeline_close(tid88)
                    fb_ents = [e for e in live_ents if e.get("type") == "fishing_bobber"]
                    if fb_ents and "id" in fb_ents[0]:
                        self.assertIsInstance(
                            mcp._rs_api.timeline.reel_fishing_bobber(tid_p, int(fb_ents[0]["id"])),
                            dict,
                        )
                    mob_ents = [e for e in live_ents if e.get("type") == "mob" and "id" in e]
                    if mob_ents:
                        self.assertIsInstance(
                            mcp._rs_api.timeline.damage_mob(tid_p, int(mob_ents[0]["id"]), amount=2.0),
                            dict,
                        )
                finally:
                    self.engine.timeline_close(tid_p)

    def test_36_wave15_schematics_patch_visualizer_mcp_cli(self):
        """Test #36: Wave 15 /fill 32,768 chunking, Sponge we_offset & v3 ticks, legacy 1.12 IDs,
        Bedrock blockstates & entity metadata parity, execute positioned, pending-tick transforms/merge,
        closed-loop apply_mcfunction_patch, Wave 15 DSL & studio_url seed/bookmarks, offline HTML report
        A/B diff + heatmap + entity roster + bookmarks, MCP formats resource, 5 Wave 15 RPCs & CLI."""
        import os as _os
        import subprocess as _subproc
        import sys as _sys
        import xml.etree.ElementTree as ET

        from rsforge import (
            CircuitBuilder,
            RedstoneEngine,
            RedstoneMcpServer,
            apply_mcfunction_patch,
            compose_circuits,
            crop_circuit,
            decode_studio_url,
            diff_mcfunction_patch,
            export_mcfunction,
            export_sponge_schem,
            inspect_schematic,
            load_any_schematic,
            load_legacy_schematic,
            load_litematic,
            load_mcfunction,
            load_mcstructure,
            load_schem,
            load_structure_nbt,
            mirror_circuit,
            parse_mcfunction,
            render_html_report,
            render_waveform_svg,
            rotate_circuit,
            save_litematic,
            save_mcstructure,
            save_structure_nbt,
            studio_url,
            tile_circuit,
            to_minecraft_blockstate,
            translate_circuit,
        )
        from rsforge.export import _split_fill_box
        from rsforge.mcp_server import _CATALOG_BY_NAME
        from rsforge.schematics import (
            _looks_like_mcfunction,
            nbt_byte_array,
            nbt_int,
            nbt_short,
            nbt_str,
            read_nbt_bytes,
            write_nbt_bytes,
        )

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)

            # ------------------------------------------------------------------
            # 1. Vanilla 32,768-Block `/fill` Chunking (air clear + compress_fill)
            # ------------------------------------------------------------------
            sub_boxes = _split_fill_box(0, 0, 0, 63, 31, 31, max_vol=32768)
            self.assertEqual(len(sub_boxes), 2)
            total_sub_vol = 0
            for (x0, y0, z0), (x1, y1, z1) in sub_boxes:
                vol = (x1 - x0 + 1) * (y1 - y0 + 1) * (z1 - z0 + 1)
                self.assertLessEqual(vol, 32768)
                total_sub_vol += vol
            self.assertEqual(total_sub_vol, 64 * 32 * 32)

            # Sparse circuit spanning 40x20x45 = 36,000 volume -> air clear MUST chunk <= 32768
            big_sparse = (
                CircuitBuilder("big_sparse_bounds")
                .block(0, 0, 0, "stone")
                .block(39, 19, 44, "gold_block")
                .to_dict()
            )
            mcf_big = export_mcfunction(big_sparse, compress_fill=True)
            fill_lines = [ln for ln in mcf_big.splitlines() if ln.startswith("fill ")]
            self.assertGreaterEqual(len(fill_lines), 2)
            for fl in fill_lines:
                toks = fl.split()
                coords = [int(t[1:]) for t in toks[1:7]]
                vol = (abs(coords[3] - coords[0]) + 1) * (abs(coords[4] - coords[1]) + 1) * (abs(coords[5] - coords[2]) + 1)
                self.assertLessEqual(vol, 32768, f"fill exceeds 32,768 vanilla limit: {fl}")
            rt_sparse = parse_mcfunction(mcf_big)
            self.assertEqual(len(rt_sparse["blocks"]), 2)

            # Contiguous 34x32x32 = 34,816 stone cuboid with compress_fill=True -> split into <= 32,768 fills!
            slab_blocks = [
                {"pos": [x, y, z], "type": "stone"}
                for x in range(34)
                for y in range(32)
                for z in range(32)
            ]
            big_slab = {"name": "big_slab", "blocks": slab_blocks, "inputs": [], "outputs": []}
            mcf_slab = export_mcfunction(big_slab, compress_fill=True)
            stone_fills = [ln for ln in mcf_slab.splitlines() if ln.startswith("fill ") and "minecraft:stone" in ln]
            air_fills = [ln for ln in mcf_slab.splitlines() if ln.startswith("fill ") and "minecraft:air" in ln]
            self.assertGreaterEqual(len(air_fills), 2)
            self.assertGreaterEqual(len(stone_fills), 2)
            covered_stone = 0
            for fl in stone_fills:
                toks = fl.split()
                coords = [int(t[1:]) for t in toks[1:7]]
                vol = (abs(coords[3] - coords[0]) + 1) * (abs(coords[4] - coords[1]) + 1) * (abs(coords[5] - coords[2]) + 1)
                self.assertLessEqual(vol, 32768, f"compress_fill cuboid exceeded 32,768: {fl}")
                covered_stone += vol
            self.assertEqual(covered_stone, 34 * 32 * 32)

            # ------------------------------------------------------------------
            # 2. Sponge `.schem` v2/v3 `we_offset` & v3 Pending Block/Fluid Ticks
            # ------------------------------------------------------------------
            schem_src = (
                CircuitBuilder("sponge_offset_ticks")
                .floor(0, 0, 3, 2, y=0)
                .repeater(1, 1, 1, facing="east", delay=2)
                .water(2, 1, 1, level=0)
                .schedule_block_tick(1, 1, 1, "repeater", delay=4, priority=-1)
                .schedule_fluid_tick(2, 1, 1, "water", delay=5, priority=0)
                .to_dict()
            )
            schem_src["we_offset"] = [-3, 2, 7]
            p_sv2 = td_p / "off_v2.schem"
            p_sv3 = td_p / "off_v3.schem"
            export_sponge_schem(schem_src, p_sv2, version=2)
            export_sponge_schem(schem_src, p_sv3, version=3)

            _, raw_sv2 = read_nbt_bytes(p_sv2.read_bytes())
            self.assertEqual(raw_sv2["Offset"], [-3, 2, 7])
            _, raw_sv3 = read_nbt_bytes(p_sv3.read_bytes())
            self.assertEqual(raw_sv3["Schematic"]["Offset"], [-3, 2, 7])
            self.assertEqual(len(raw_sv3["Schematic"]["Blocks"]["BlockTicks"]), 1)
            self.assertEqual(len(raw_sv3["Schematic"]["Blocks"]["FluidTicks"]), 1)

            insp_v3 = inspect_schematic(p_sv3)
            self.assertEqual(insp_v3["we_offset"], [-3, 2, 7])
            self.assertEqual(insp_v3["pending_block_ticks"], 1)
            self.assertEqual(insp_v3["pending_fluid_ticks"], 1)

            rel_sv2 = load_schem(p_sv2)
            rel_sv3 = load_schem(p_sv3)
            self.assertEqual(rel_sv2["we_offset"], [-3, 2, 7])
            self.assertEqual(rel_sv3["we_offset"], [-3, 2, 7])
            self.assertEqual(rel_sv3["pending_block_ticks"][0]["block"], "repeater")
            self.assertEqual(rel_sv3["pending_block_ticks"][0]["pos"], [1, 1, 1])
            self.assertEqual(rel_sv3["pending_block_ticks"][0]["time"], 4)
            self.assertEqual(rel_sv3["pending_block_ticks"][0]["priority"], -1)
            self.assertEqual(rel_sv3["pending_fluid_ticks"][0]["fluid"], "water")
            self.assertEqual(rel_sv3["pending_fluid_ticks"][0]["pos"], [2, 1, 1])
            self.assertEqual(rel_sv3["pending_fluid_ticks"][0]["time"], 5)

            # ------------------------------------------------------------------
            # 3. Legacy `.schematic` (1.12) Missing Redstone/Farm IDs
            # ------------------------------------------------------------------
            legacy_entries = [
                (51, 7, "fire", {"age": "7"}),
                (52, 0, "spawner", {}),
                (59, 5, "wheat", {"age": "5"}),
                (60, 4, "farmland", {"moisture": "4"}),
                (73, 0, "redstone_ore", {"lit": "false"}),
                (74, 0, "redstone_ore", {"lit": "true"}),
                (81, 3, "cactus", {"age": "3"}),
                (83, 2, "sugar_cane", {"age": "2"}),
                (90, 2, "nether_portal", {"axis": "z"}),
                (115, 3, "nether_wart", {"age": "3"}),
                (137, 2 | 8, "command_block", {"facing": "north", "conditional": "true"}),
                (210, 3, "repeating_command_block", {"facing": "south", "conditional": "false"}),
                (211, 5 | 8, "chain_command_block", {"facing": "east", "conditional": "true"}),
                (141, 6, "carrots", {"age": "6"}),
                (142, 4, "potatoes", {"age": "4"}),
                (199, 0, "chorus_plant", {}),
                (200, 4, "chorus_flower", {"age": "4"}),
                (207, 2, "beetroots", {"age": "2"}),
                (212, 2, "frosted_ice", {"age": "2"}),
                (216, 4, "bone_block", {"axis": "x"}),
            ]
            leg_w = len(legacy_entries)
            leg_root = {
                "Width": nbt_short(leg_w),
                "Height": nbt_short(1),
                "Length": nbt_short(1),
                "Materials": nbt_str("Alpha"),
                "Blocks": nbt_byte_array(bytes(bid for bid, _, _, _ in legacy_entries)),
                "Data": nbt_byte_array(bytes(dat for _, dat, _, _ in legacy_entries)),
                "WEOffsetX": nbt_int(-1),
                "WEOffsetY": nbt_int(0),
                "WEOffsetZ": nbt_int(2),
            }
            p_leg = td_p / "w15_legacy.schematic"
            p_leg.write_bytes(write_nbt_bytes("Schematic", leg_root, compress=True))
            leg_c = load_legacy_schematic(p_leg)
            leg_bm = {tuple(b["pos"]): b for b in leg_c["blocks"]}
            self.assertEqual(leg_c["we_offset"], [-1, 0, 2])
            for xi, (_, _, exp_type, exp_props) in enumerate(legacy_entries):
                blk_l = leg_bm[(xi, 0, 0)]
                self.assertEqual(blk_l["type"], exp_type, f"legacy x={xi}")
                for pk, pv in exp_props.items():
                    self.assertEqual(blk_l.get("props", {}).get(pk), pv, f"legacy x={xi} {exp_type}.{pk}")

            # ------------------------------------------------------------------
            # 4. Bedrock `.mcstructure` Blockstate Parity (11 Wave 15 block families)
            # ------------------------------------------------------------------
            bed_b = (
                CircuitBuilder("w15_bedrock_blocks")
                .fire(0, 0, 0, soul=False, age=7)
                .fire(1, 0, 0, soul=True)
                .block(2, 0, 0, "nether_portal", props={"axis": "z"})
                .scaffolding(3, 0, 0, distance=3, bottom=True)
                .anvil(4, 0, 0, facing="east", damage=0)
                .anvil(5, 0, 0, facing="south", damage=1)
                .anvil(6, 0, 0, facing="west", damage=2)
                .turtle_egg(7, 0, 0, eggs=3, hatch=1)
                .block(8, 0, 0, "bell", props={"attachment": "single_wall", "facing": "east", "powered": "true"})
                .block(9, 0, 0, "campfire", props={"facing": "south", "lit": "false"})
                .block(10, 0, 0, "soul_campfire", props={"facing": "west", "lit": "true"})
                .block(11, 0, 0, "respawn_anchor", props={"charges": "3"})
                .block(12, 0, 0, "chorus_flower", props={"age": "4"})
                .block(13, 0, 0, "sea_pickle", props={"pickles": "3"}, waterlogged=True)
                .block(14, 0, 0, "sea_pickle", props={"pickles": "2"})
                .enchanting_table(15, 0, 0)
            )
            bed_c = bed_b.to_dict()
            p_bed = td_p / "w15_bedrock.mcstructure"
            save_mcstructure(bed_c, p_bed)

            # Inspect raw Bedrock NBT state names
            _, raw_bed = read_nbt_bytes(p_bed.read_bytes(), little_endian=True)
            bed_pal: Dict[str, List[Dict[str, Any]]] = {}
            for pe in raw_bed["structure"]["palette"]["default"]["block_palette"]:
                bed_pal.setdefault(pe["name"], []).append(pe.get("states") or {})
            self.assertIn("minecraft:portal", bed_pal)
            self.assertEqual(bed_pal["minecraft:portal"][0]["portal_axis"], "z")
            self.assertEqual(bed_pal["minecraft:scaffolding"][0]["stability"], 3)
            self.assertEqual(bed_pal["minecraft:scaffolding"][0]["stability_check"], 1)
            self.assertEqual(
                {st["damage"] for st in bed_pal["minecraft:anvil"]},
                {"undamaged", "slightly_damaged", "very_damaged"},
            )
            self.assertEqual(bed_pal["minecraft:turtle_egg"][0]["turtle_egg_count"], "three_egg")
            self.assertEqual(bed_pal["minecraft:turtle_egg"][0]["cracked_state"], "cracked")
            self.assertEqual(bed_pal["minecraft:bell"][0]["attachment"], "side")
            self.assertEqual(bed_pal["minecraft:bell"][0]["toggle_bit"], 1)
            self.assertEqual(bed_pal["minecraft:campfire"][0]["extinguished"], 1)
            self.assertEqual(bed_pal["minecraft:soul_campfire"][0]["extinguished"], 0)
            self.assertEqual(bed_pal["minecraft:respawn_anchor"][0]["respawn_anchor_charge"], 3)
            self.assertEqual(bed_pal["minecraft:chorus_flower"][0]["age"], 4)
            self.assertEqual({st["cluster_count"] for st in bed_pal["minecraft:sea_pickle"]}, {2, 1})
            self.assertIn("minecraft:enchanting_table", bed_pal)

            # Verify full Bedrock round-trip
            rt_bed = load_mcstructure(p_bed)
            rt_bm = {tuple(b["pos"]): b for b in rt_bed["blocks"]}
            self.assertEqual(rt_bm[(0, 0, 0)]["type"], "fire")
            self.assertEqual(rt_bm[(0, 0, 0)]["props"]["age"], "7")
            self.assertEqual(rt_bm[(1, 0, 0)]["type"], "soul_fire")
            self.assertEqual(rt_bm[(2, 0, 0)]["type"], "nether_portal")
            self.assertEqual(rt_bm[(2, 0, 0)]["props"]["axis"], "z")
            self.assertEqual(rt_bm[(3, 0, 0)]["props"]["distance"], "3")
            self.assertEqual(rt_bm[(3, 0, 0)]["props"]["bottom"], "true")
            self.assertEqual(rt_bm[(4, 0, 0)]["type"], "anvil")
            self.assertEqual(rt_bm[(4, 0, 0)]["props"]["facing"], "east")
            self.assertEqual(rt_bm[(5, 0, 0)]["type"], "chipped_anvil")
            self.assertEqual(rt_bm[(5, 0, 0)]["props"]["facing"], "south")
            self.assertEqual(rt_bm[(6, 0, 0)]["type"], "damaged_anvil")
            self.assertEqual(rt_bm[(6, 0, 0)]["props"]["facing"], "west")
            self.assertEqual(rt_bm[(7, 0, 0)]["props"]["eggs"], "3")
            self.assertEqual(rt_bm[(7, 0, 0)]["props"]["hatch"], "1")
            self.assertEqual(rt_bm[(8, 0, 0)]["props"]["attachment"], "single_wall")
            self.assertEqual(rt_bm[(8, 0, 0)]["props"]["facing"], "east")
            self.assertEqual(rt_bm[(8, 0, 0)]["props"]["powered"], "true")
            self.assertEqual(rt_bm[(9, 0, 0)]["props"]["lit"], "false")
            self.assertEqual(rt_bm[(10, 0, 0)]["props"]["lit"], "true")
            self.assertEqual(rt_bm[(11, 0, 0)]["props"]["charges"], "3")
            self.assertEqual(rt_bm[(12, 0, 0)]["props"]["age"], "4")
            self.assertEqual(rt_bm[(13, 0, 0)]["props"]["pickles"], "3")
            self.assertIn([13, 0, 0], rt_bed.get("waterlogged") or [])
            self.assertEqual(rt_bm[(14, 0, 0)]["props"]["pickles"], "2")
            self.assertNotIn([14, 0, 0], rt_bed.get("waterlogged") or [])
            self.assertEqual(rt_bm[(15, 0, 0)]["type"], "enchanting_table")

            # ------------------------------------------------------------------
            # 5. Wave 15 Entity Metadata & Mobs Parity across ALL 5 Formats
            # ------------------------------------------------------------------
            meta_b = (
                CircuitBuilder("w15_entity_parity")
                .floor(0, 0, 6, 3, y=0)
                .villager((0.5, 1.0, 0.5), villager_profession="fletcher", glowing=True, glowing_ticks=180)
                .mooshroom((1.5, 1.0, 0.5), mooshroom_brown=True)
                .warden((2.5, 1.0, 0.5), warden_anger=95)
                .wither((3.5, 1.0, 0.5), wither_invuln_ticks=160)
                .zombie((4.5, 1.0, 0.5), helmet="iron_helmet", helmet_durability=120, potion_effect="weakness")
                .piglin_brute((5.5, 1.0, 0.5), is_immune_to_zombification=True)
                .iron_golem((0.5, 1.0, 1.5), health=40.0, crackiness="medium")
                .elder_guardian((1.5, 1.0, 1.5), guardian_beam_ticks=45)
                .fox((2.5, 1.0, 1.5))
                .turtle((3.5, 1.0, 1.5))
                .axolotl((4.5, 1.0, 1.5))
                .strider((5.5, 1.0, 1.5))
                .wolf((6.5, 1.0, 1.5))
                .pillager((0.5, 1.0, 2.5), glowing=True)
                .vindicator((1.5, 1.0, 2.5))
                .evoker((2.5, 1.0, 2.5))
                .lingering_potion((3.5, 2.0, 2.5), potion="healing")
                .firework_rocket((4.5, 2.0, 2.5), flight_duration=2)
                .wither_skull((5.5, 2.0, 2.5), charged=True)
                .experience_bottle((6.5, 2.0, 2.5))
            )
            meta_c = meta_b.to_dict()
            p_m_lite = td_p / "w15_ent.litematic"
            p_m_v3 = td_p / "w15_ent.schem"
            p_m_nbt = td_p / "w15_ent.nbt"
            p_m_mcs = td_p / "w15_ent.mcstructure"
            p_m_mcf = td_p / "w15_ent.mcfunction"
            save_litematic(meta_c, p_m_lite)
            export_sponge_schem(meta_c, p_m_v3, version=3)
            save_structure_nbt(meta_c, p_m_nbt)
            save_mcstructure(meta_c, p_m_mcs)
            p_m_mcf.write_text(export_mcfunction(meta_c, include_nbt=True), encoding="utf-8")

            for fmt_lbl, rel in (
                ("litematic", load_litematic(p_m_lite)),
                ("schem_v3", load_schem(p_m_v3)),
                ("structure_nbt", load_structure_nbt(p_m_nbt)),
                ("mcstructure", load_mcstructure(p_m_mcs)),
                ("mcfunction", load_mcfunction(p_m_mcf)),
            ):
                mobs = {e["mob"]: e for e in (rel.get("entities") or []) if e.get("type") == "mob"}
                self.assertEqual(mobs["villager"]["villager_profession"], "fletcher", fmt_lbl)
                self.assertEqual(mobs["villager"]["villager_data"]["profession"], "fletcher", fmt_lbl)
                self.assertTrue(mobs["villager"]["glowing"], fmt_lbl)
                self.assertEqual(mobs["villager"]["glowing_ticks"], 180, fmt_lbl)
                self.assertTrue(mobs["mooshroom"]["mooshroom_brown"], fmt_lbl)
                self.assertEqual(mobs["mooshroom"]["variant"], "brown", fmt_lbl)
                self.assertEqual(mobs["warden"]["warden_anger"], 95, fmt_lbl)
                self.assertEqual(mobs["wither"]["wither_invuln_ticks"], 160, fmt_lbl)
                self.assertEqual(mobs["zombie"]["helmet"], "iron_helmet", fmt_lbl)
                self.assertEqual(mobs["zombie"]["helmet_durability"], 120, fmt_lbl)
                self.assertEqual(mobs["zombie"]["potion_effect"], "weakness", fmt_lbl)
                self.assertTrue(mobs["piglin_brute"]["is_immune_to_zombification"], fmt_lbl)
                self.assertEqual(mobs["iron_golem"]["crackiness"], "medium", fmt_lbl)
                self.assertEqual(mobs["elder_guardian"]["guardian_beam_ticks"], 45, fmt_lbl)
                self.assertTrue(mobs["pillager"]["glowing"], fmt_lbl)
                for wm in ("elder_guardian", "piglin_brute", "fox", "turtle", "axolotl", "strider", "wolf", "pillager", "vindicator", "evoker"):
                    self.assertIn(wm, mobs, f"{fmt_lbl}:{wm}")

            # ------------------------------------------------------------------
            # 6. `.mcfunction` `execute positioned` Prefix
            # ------------------------------------------------------------------
            exec_mcf = "\n".join(
                [
                    "execute positioned ~10 ~5 ~-2 run setblock ~0 ~0 ~0 minecraft:chest[facing=north]",
                    'execute positioned ~10 ~5 ~-2 run data merge block ~0 ~0 ~0 {Items:[{Slot:0b,id:"minecraft:emerald",count:9}]}',
                    "execute positioned ~10 ~5 ~-2 positioned ~1 ~0 ~0 run fill ~0 ~0 ~0 ~1 ~0 ~0 minecraft:gold_block",
                    "execute positioned ~10 ~5 ~-2 run summon minecraft:fox ~0.5 ~1.0 ~0.5 {Glowing:1b}",
                ]
            )
            self.assertTrue(_looks_like_mcfunction(exec_mcf.encode("utf-8")))
            exec_c = parse_mcfunction(exec_mcf, name="exec_pos_test")
            exec_bm = {tuple(b["pos"]): b for b in exec_c["blocks"]}
            self.assertEqual(exec_bm[(0, 0, 0)]["kind"], "chest")
            self.assertEqual(exec_bm[(1, 0, 0)]["type"], "gold_block")
            self.assertEqual(exec_bm[(2, 0, 0)]["type"], "gold_block")
            self.assertEqual(exec_c["inventories"][0]["pos"], [0, 0, 0])
            self.assertEqual(exec_c["inventories"][0]["slots"][0]["item"], "emerald")
            self.assertEqual(exec_c["entities"][0]["mob"], "fox")
            self.assertTrue(exec_c["entities"][0]["glowing"])
            self.assertAlmostEqual(exec_c["entities"][0]["pos"][0], 0.5)
            self.assertAlmostEqual(exec_c["entities"][0]["pos"][1], 1.0)

            # ------------------------------------------------------------------
            # 7. Wave 15 CircuitBuilder Helpers + Pending-Tick Transforms & Merge
            # ------------------------------------------------------------------
            w15_dsl = (
                CircuitBuilder("w15_dsl")
                .nether_portal(0, 0, 0, width=4, height=5, axis="x", lit=True)
                .chorus_tree(5, 0, 0, height=4, flower_age=2)
                .anvil(6, 0, 0, facing="east", damage=1)
                .turtle_egg(7, 0, 0, eggs=4, hatch=2)
                .fire(8, 0, 0, soul=False, age=3)
                .fire(9, 0, 0, soul=True)
                .enchanting_table(10, 0, 0)
                .scaffolding(11, 0, 0, height=3)
                .schedule_block_tick(6, 0, 0, "chipped_anvil", delay=2, priority=-1)
                .schedule_fluid_tick(5, 0, 0, "water", delay=5, priority=0)
                .to_dict()
            )
            w15_bm = {tuple(b["pos"]): b for b in w15_dsl["blocks"]}
            self.assertEqual(w15_bm[(0, 0, 0)]["type"], "obsidian")
            self.assertEqual(w15_bm[(1, 1, 0)]["type"], "nether_portal")
            self.assertEqual(w15_bm[(1, 1, 0)]["props"]["axis"], "x")
            self.assertEqual(w15_bm[(5, 0, 0)]["type"], "chorus_plant")
            self.assertEqual(w15_bm[(5, 3, 0)]["type"], "chorus_flower")
            self.assertEqual(w15_bm[(5, 3, 0)]["props"]["age"], "2")
            self.assertEqual(w15_bm[(11, 2, 0)]["type"], "scaffolding")

            # Pending ticks rotate, mirror, translate, crop, compose & tile cleanly
            t_rot = rotate_circuit(w15_dsl, 90)
            self.assertEqual(t_rot["pending_block_ticks"][0]["pos"], [0, 0, 6])
            t_mir = mirror_circuit(w15_dsl, "x")
            self.assertEqual(t_mir["pending_block_ticks"][0]["pos"], [-6, 0, 0])
            t_tr = translate_circuit(w15_dsl, 1, 2, 3)
            self.assertEqual(t_tr["pending_block_ticks"][0]["pos"], [7, 2, 3])
            self.assertEqual(t_tr["pending_fluid_ticks"][0]["pos"], [6, 2, 3])
            t_crp = crop_circuit(w15_dsl, (5, 0, 0), (6, 4, 0), normalize_origin=True)
            self.assertEqual(t_crp["pending_block_ticks"][0]["pos"], [1, 0, 0])
            self.assertEqual(t_crp["pending_fluid_ticks"][0]["pos"], [0, 0, 0])
            t_comp = compose_circuits(w15_dsl, w15_dsl, offset=(0, 0, 10))
            self.assertEqual(len(t_comp["pending_block_ticks"]), 2)
            self.assertEqual(len(t_comp["pending_fluid_ticks"]), 2)
            t_tile = tile_circuit(w15_dsl, count=3, stride=(0, 0, 8))
            self.assertEqual(len(t_tile["pending_block_ticks"]), 3)
            self.assertEqual(len(t_tile["pending_fluid_ticks"]), 3)
            # Duplicate merge at (0,0,0) deduplicates pending ticks!
            t_dedup = compose_circuits(w15_dsl, w15_dsl, offset=(0, 0, 0))
            self.assertEqual(len(t_dedup["pending_block_ticks"]), 1)

            # ------------------------------------------------------------------
            # 8. Closed-Loop `apply_mcfunction_patch(A, diff_mcfunction_patch(A, B)) == B`
            # ------------------------------------------------------------------
            c_a = (
                CircuitBuilder("patch_a")
                .floor(0, 0, 3, 1, y=0)
                .repeater(1, 1, 0, facing="east", delay=1)
                .lamp(2, 1, 0)
                .chest(3, 1, 0, items=[("iron_ingot", 4)])
                .to_dict()
            )
            c_b = (
                CircuitBuilder("patch_b")
                .floor(0, 0, 3, 1, y=0)
                .repeater(1, 1, 0, facing="east", delay=4)
                .chest(3, 1, 0, items=[("diamond", 16)])
                .scaffolding(0, 1, 1, waterlogged=True)
                .fox((1.5, 1.0, 1.5), glowing=True)
                .to_dict()
            )

            def _canonical_circuit_sig(c: Dict[str, Any]):
                wl = {tuple(p) for p in (c.get("waterlogged") or [])}
                b_sig = {
                    tuple(b["pos"]): to_minecraft_blockstate(b, waterlogged=(tuple(b["pos"]) in wl))
                    for b in (c.get("blocks") or [])
                }
                i_sig = {
                    tuple(iv["pos"]): [(int(s["slot"]), str(s["item"]), int(s["count"])) for s in (iv.get("slots") or [])]
                    for iv in (c.get("inventories") or [])
                }
                e_sig = sorted(
                    (
                        str(e.get("type")),
                        str(e.get("mob", "")),
                        tuple(round(float(v), 3) for v in (e.get("pos") or [0, 0, 0])),
                        bool(e.get("glowing", False)),
                    )
                    for e in (c.get("entities") or [])
                )
                return b_sig, i_sig, e_sig

            # Mode 1: standard setblock + include_entities with non-zero origin
            patch_std = diff_mcfunction_patch(c_a, c_b, origin=(10, 20, 30), include_nbt=True, include_entities=True)
            applied_std = apply_mcfunction_patch(c_a, patch_std, origin=(10, 20, 30))
            self.assertEqual(_canonical_circuit_sig(applied_std), _canonical_circuit_sig(c_b))

            # Mode 2: data_merge=True (chest at 3,1,0 only changed items -> MUST use `data merge block`, NOT `setblock`!)
            patch_dm = diff_mcfunction_patch(
                c_a, c_b, origin=(5, -3, 8), include_nbt=True, data_merge=True, include_entities=True
            )
            self.assertIn("data merge block ~8 ~-2 ~8 ", patch_dm)
            self.assertFalse(any(ln.startswith("setblock ~8 ~-2 ~8 ") for ln in patch_dm.splitlines()))
            self.assertIn("summon minecraft:fox ", patch_dm)
            applied_dm = apply_mcfunction_patch(c_a, patch_dm, origin=(5, -3, 8))
            self.assertEqual(_canonical_circuit_sig(applied_dm), _canonical_circuit_sig(c_b))

            # ------------------------------------------------------------------
            # 9. `studio_url` / `decode_studio_url` with `seed` & `bookmarks`
            # ------------------------------------------------------------------
            bms_sample = [{"gt": 4, "label": "Input Rising"}, {"gt": 12, "label": "Piston Spit", "color": "#22c55e"}]
            u_inline = studio_url(c_a, version="java_1_21_4", seed=1337, bookmarks=bms_sample)
            dec_inline = decode_studio_url(u_inline)
            self.assertEqual(dec_inline["seed"], 1337)
            self.assertEqual(dec_inline["bookmarks"], bms_sample)
            self.assertEqual(dec_inline["circuit"], c_a)

            u_tpl = studio_url(template="xor_gate", version="java_26_1", seed=42, bookmarks=bms_sample)
            dec_tpl = decode_studio_url(u_tpl)
            self.assertEqual(dec_tpl["template"], "xor_gate")
            self.assertEqual(dec_tpl["seed"], 42)
            self.assertEqual(dec_tpl["bookmarks"], bms_sample)

            # ------------------------------------------------------------------
            # 10. Visualizer: Waveform Bookmarks + Offline HTML Report A/B Diff, Heatmap Tab & Entity Roster
            # ------------------------------------------------------------------
            wf_svg = render_waveform_svg(
                {"ticks": 16, "gt_range": [0, 16], "channels": {"IN": [0] * 4 + [1] * 13, "OUT": [0] * 12 + [1] * 5}},
                bookmarks=bms_sample,
            )
            ET.fromstring(wf_svg)
            self.assertIn("waveform-bookmarks", wf_svg)
            self.assertIn("Piston Spit", wf_svg)
            self.assertIn("Input Rising", wf_svg)

            rep_w15 = render_html_report(
                c_b,
                circuit_b=c_a,
                power_heatmap=True,
                bookmarks=bms_sample,
                ticks=14,
                versions="none",
            )
            self.assertNotIn("http://", rep_w15.lower())
            self.assertNotIn("https://", rep_w15.lower())
            self.assertFalse(any(ord(ch) >= 0x1F300 for ch in rep_w15))
            self.assertIn("07 // A/B SCHEMATIC &amp; BOM DIFF", rep_w15)
            self.assertIn('id="sixview-heatmap"', rep_w15)
            self.assertIn("Power Heatmap (SS 0..15)", rep_w15)
            self.assertIn('id="entity-roster"', rep_w15)
            self.assertIn("mob:fox", rep_w15)
            self.assertIn('id="btn-copy-patch"', rep_w15)
            self.assertIn('id="diff-patch-data"', rep_w15)

            # ------------------------------------------------------------------
            # 11. MCP Code-Mode: apply_patch, formats resource, catalog & 5 Wave 15 RPCs
            # ------------------------------------------------------------------
            for req_cat in (
                "circuit.apply_patch",
                "timeline.subticks_filtered",
                "timeline.ignite_block",
                "timeline.repair_iron_golem",
                "timeline.equip_mob",
                "timeline.set_mob_immunity",
                "timeline.throw_potion",
            ):
                self.assertIn(req_cat, _CATALOG_BY_NAME)

            mcp = RedstoneMcpServer(mode="code", engine=self.engine)
            try:
                mcp.circuits["w15_a"] = c_a
                mcp.circuits["w15_b"] = c_b
                dp_res = mcp._rs_api.circuit.diff_patch("w15_a", "w15_b", data_merge=True, include_entities=True)
                self.assertTrue(dp_res["data_merge"])
                self.assertTrue(dp_res["include_entities"])
                ap_res = mcp._rs_api.circuit.apply_patch("w15_a", dp_res["patch"], save_as="w15_rebuilt")
                self.assertEqual(ap_res["saved_to_store"], "w15_rebuilt")
                self.assertEqual(_canonical_circuit_sig(ap_res["circuit"]), _canonical_circuit_sig(c_b))

                p_mcp_dm = td_p / "mcp_dm.mcfunction"
                mcp._rs_api.io.export("w15_b", "mcfunction", str(p_mcp_dm), data_merge=True)
                self.assertIn("data merge block ~", p_mcp_dm.read_text(encoding="utf-8"))

                p_mcp_rep = td_p / "mcp_w15_rep.html"
                mcp_rep = mcp._rs_api.viz.html_report(
                    "w15_b",
                    circuit_b="w15_a",
                    power_heatmap=True,
                    bookmarks=bms_sample,
                    versions="none",
                    ticks=8,
                    output_path=str(p_mcp_rep),
                )
                self.assertTrue(p_mcp_rep.exists())
                self.assertIn("07 // A/B SCHEMATIC &amp; BOM DIFF", mcp_rep["html"])

                fmt_res = json.loads(mcp.read_resource("rsenginemc://mechanics/formats")["contents"][0]["text"])
                self.assertEqual(fmt_res["format_count"], 7)
                for fk in ("litematic", "schem", "legacy_schematic", "mcstructure", "structure_nbt", "mcfunction", "json"):
                    self.assertIn(fk, fmt_res["formats"])
            finally:
                mcp.close()

            # ------------------------------------------------------------------
            # 12. 5 Wave 15 RPC Wrappers + `timeline_subticks_filtered` (stub + live auto-check)
            # ------------------------------------------------------------------
            rec_calls: List[Tuple[str, Any]] = []
            stub_eng = RedstoneEngine()

            def _stub_call(method: str, params: Any = None):
                rec_calls.append((method, params))
                if method == "timeline_subticks":
                    return {
                        "gt": 4,
                        "events": [
                            {"phase": 1, "pos": [1, 1, 0], "kind": "block_tick"},
                            {"phase": 3, "pos": [2, 1, 0], "kind": "block_event"},
                            {"phase": 3, "pos": [1, 1, 0], "kind": "block_event"},
                            {"phase": 5, "pos": [3, 1, 0], "kind": "entity_tick"},
                        ],
                    }
                return {"ok": True}

            stub_eng.call = _stub_call  # type: ignore[method-assign]
            stub_eng.timeline_ignite_block(9, (1, 2, 3), item="fire_charge")
            stub_eng.timeline_repair_iron_golem(9, 11)
            stub_eng.timeline_equip_mob(9, 12, "iron_helmet")
            stub_eng.timeline_set_mob_immunity(9, 13, immune_to_zombification=True)
            stub_eng.timeline_throw_potion(9, (1.5, 2.5, 3.5), (0.2, 0.1, 0.0), potion="water")
            self.assertEqual(
                rec_calls,
                [
                    ("timeline_ignite_block", {"timeline_id": 9, "pos": [1, 2, 3], "item": "fire_charge"}),
                    ("timeline_repair_iron_golem", {"timeline_id": 9, "entity_id": 11}),
                    ("timeline_equip_mob", {"timeline_id": 9, "entity_id": 12, "item": "iron_helmet"}),
                    ("timeline_set_mob_immunity", {"timeline_id": 9, "entity_id": 13, "immune_to_zombification": True}),
                    (
                        "timeline_throw_potion",
                        {"timeline_id": 9, "pos": [1.5, 2.5, 3.5], "vel": [0.2, 0.1, 0.0], "potion": "water"},
                    ),
                ],
            )
            st_filt = stub_eng.timeline_subticks_filtered(9, gt=4, phases=[1, 3], pos=[1, 1, 0])
            self.assertEqual(st_filt["total_events"], 4)
            self.assertEqual(st_filt["filtered_count"], 2)
            self.assertEqual([ev["phase"] for ev in st_filt["events"]], [1, 3])

            # Automatically exercise live Rust Wave 15 binary when templates >= 91
            tpl_names = [t["name"] for t in self.engine.list_templates()]
            if len(tpl_names) >= 91:
                for idx_tpl in range(88, len(tpl_names)):
                    tpl_c = self.engine.get_template(tpl_names[idx_tpl])
                    self.assertGreater(len(tpl_c.get("blocks") or []), 0)
                live_c = (
                    CircuitBuilder("w15_live_rpc")
                    .floor(0, 0, 5, 2, y=0)
                    .nether_portal(0, 1, 0, width=4, height=5, axis="x", lit=False)
                    .iron_golem((1.5, 1.0, 2.0), health=50.0)
                    .zombie((2.5, 1.0, 2.0))
                    .piglin((3.5, 1.0, 2.0))
                    .to_dict()
                )
                tl15 = self.engine.timeline_open(live_c, version="java_1_21_4")
                tid15 = int(tl15["timeline_id"])
                try:
                    self.assertIsInstance(self.engine.timeline_ignite_block(tid15, (1, 2, 0), item="flint_and_steel"), dict)
                    ents15 = (tl15.get("state") or {}).get("entities") or []
                    ig = [e for e in ents15 if e.get("mob") == "iron_golem" and "id" in e]
                    if ig:
                        self.assertIsInstance(self.engine.timeline_repair_iron_golem(tid15, int(ig[0]["id"])), dict)
                    zm = [e for e in ents15 if e.get("mob") == "zombie" and "id" in e]
                    if zm:
                        self.assertIsInstance(self.engine.timeline_equip_mob(tid15, int(zm[0]["id"]), "iron_helmet"), dict)
                    pg = [e for e in ents15 if e.get("mob") == "piglin" and "id" in e]
                    if pg:
                        self.assertIsInstance(self.engine.timeline_set_mob_immunity(tid15, int(pg[0]["id"]), True), dict)
                    self.assertIsInstance(
                        self.engine.timeline_throw_potion(tid15, (2.5, 3.0, 2.0), (0.0, -0.2, 0.0), potion="water"),
                        dict,
                    )
                finally:
                    self.engine.timeline_close(tid15)

            # ------------------------------------------------------------------
            # 13. CLI: `patch`, `report --compare --heatmap --bookmarks`, `convert/transform --data-merge`
            # ------------------------------------------------------------------
            p_ca = td_p / "w15_ca.json"
            p_cb = td_p / "w15_cb.json"
            p_ca.write_text(json.dumps(c_a), encoding="utf-8")
            p_cb.write_text(json.dumps(c_b), encoding="utf-8")
            p_patch_out = td_p / "w15_cli.mcfunction"
            p_applied_out = td_p / "w15_applied.json"
            p_rep_cli = td_p / "w15_cli_rep.html"
            p_conv_dm = td_p / "w15_conv_dm.mcfunction"
            p_xf_dm = td_p / "w15_xf_dm.mcfunction"
            env_cli = dict(_os.environ, PYTHONPATH=str(Path(__file__).resolve().parents[1]))

            res_patch = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "patch",
                    str(p_ca), str(p_cb),
                    "-o", str(p_patch_out),
                    "--data-merge", "--include-entities",
                    "--apply-to", str(p_applied_out),
                    "--json",
                ],
                capture_output=True,
                text=True,
                env=env_cli,
                check=True,
            )
            pj = json.loads(res_patch.stdout)
            self.assertTrue(pj["data_merge"])
            self.assertTrue(pj["include_entities"])
            self.assertTrue(p_patch_out.exists())
            self.assertTrue(p_applied_out.exists())
            self.assertEqual(_canonical_circuit_sig(json.loads(p_applied_out.read_text(encoding="utf-8"))), _canonical_circuit_sig(c_b))

            res_rep = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "report",
                    str(p_cb), "--compare", str(p_ca),
                    "--heatmap",
                    "--bookmarks", json.dumps(bms_sample),
                    "--versions", "none",
                    "--ticks", "14",
                    "-o", str(p_rep_cli),
                    "--json",
                ],
                capture_output=True,
                text=True,
                env=env_cli,
                check=True,
            )
            rj = json.loads(res_rep.stdout)
            self.assertTrue(rj["power_heatmap"])
            self.assertEqual(rj["bookmarks"], 2)
            rep_cli_html = p_rep_cli.read_text(encoding="utf-8")
            self.assertIn("07 // A/B SCHEMATIC &amp; BOM DIFF", rep_cli_html)
            self.assertIn('id="sixview-heatmap"', rep_cli_html)
            self.assertNotIn("http://", rep_cli_html.lower())
            self.assertNotIn("https://", rep_cli_html.lower())

            _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "convert", str(p_cb), str(p_conv_dm), "--data-merge", "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertIn("data merge block ~", p_conv_dm.read_text(encoding="utf-8"))

            _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "transform", str(p_cb), "--out", str(p_xf_dm), "--rotate", "90", "--data-merge", "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertIn("data merge block ~", p_xf_dm.read_text(encoding="utf-8"))

    def test_37_wave16_transforms_delay_matrix_and_cli(self):
        """Test #37: Wave 16 unified 7-format inspect_schematic, multi-region .litematic & we_offset,
        Wave 16 entity metadata parity, export_mcfunction options, compress_fill/remove_entities patch,
        replace_blocks & normalize_origin, Wave 16 DSL helpers, measure_propagation_matrix, offline HTML
        Section 08 + Interactive Y-Layer Slicer + P0-P5 Phase Summary, MCP Code-Mode, 5 Wave 16 RPCs & CLI."""
        import os as _os
        import subprocess as _subproc
        import sys as _sys
        import xml.etree.ElementTree as ET

        from rsforge import (
            CircuitBuilder,
            RedstoneEngine,
            RedstoneMcpServer,
            apply_mcfunction_patch,
            diff_mcfunction_patch,
            export_mcfunction,
            export_sponge_schem,
            inspect_schematic,
            load_litematic,
            load_mcfunction,
            load_mcstructure,
            load_schem,
            load_structure_nbt,
            measure_propagation_matrix,
            normalize_origin,
            parse_mcfunction,
            render_html_report,
            replace_blocks,
            save_litematic,
            save_mcstructure,
            save_structure_nbt,
            to_minecraft_blockstate,
        )
        from rsforge.mcp_server import _CATALOG_BY_NAME
        from rsforge.schematics import (
            TAG_COMPOUND,
            nbt_byte_array,
            nbt_int,
            nbt_list,
            nbt_short,
            nbt_str,
            read_nbt_bytes,
            write_nbt_bytes,
        )

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)

            # ------------------------------------------------------------------
            # 1. Unified `inspect_schematic` across ALL 7 Formats + Multi-Region `.litematic` & `we_offset`
            # ------------------------------------------------------------------
            rich_c = (
                CircuitBuilder("w16_inspect_7fmt")
                .floor(0, 0, 3, 2, y=0)
                .chest(1, 1, 1, items=[("diamond", 5)])
                .hopper(2, 1, 1, facing="west", items=[("redstone", 12)])
                .repeater(0, 1, 1, facing="east", delay=2)
                .water(3, 1, 1, level=0)
                .schedule_block_tick(0, 1, 1, "repeater", delay=4, priority=-1)
                .schedule_fluid_tick(3, 1, 1, "water", delay=5, priority=0)
                .to_dict()
            )
            rich_c["we_offset"] = [-4, 2, 9]

            p_lite = td_p / "w16_7.litematic"
            p_schem2 = td_p / "w16_7_v2.schem"
            p_schem3 = td_p / "w16_7_v3.schem"
            p_leg = td_p / "w16_7.schematic"
            p_mcs = td_p / "w16_7.mcstructure"
            p_nbt = td_p / "w16_7.nbt"
            p_mcf = td_p / "w16_7.mcfunction"
            p_json = td_p / "w16_7.json"

            save_litematic(rich_c, p_lite)
            export_sponge_schem(rich_c, p_schem2, version=2)
            export_sponge_schem(rich_c, p_schem3, version=3)
            save_mcstructure(rich_c, p_mcs)
            save_structure_nbt(rich_c, p_nbt)
            p_mcf.write_text(export_mcfunction(rich_c, include_nbt=True), encoding="utf-8")
            p_json.write_text(json.dumps(rich_c), encoding="utf-8")

            leg_root = {
                "Width": nbt_short(2),
                "Height": nbt_short(1),
                "Length": nbt_short(1),
                "Materials": nbt_str("Alpha"),
                "Blocks": nbt_byte_array(bytes([54, 1])),
                "Data": nbt_byte_array(bytes([3, 0])),
                "TileEntities": nbt_list(
                    TAG_COMPOUND,
                    [{"id": nbt_str("minecraft:chest"), "x": nbt_int(0), "y": nbt_int(0), "z": nbt_int(0)}],
                ),
                "TileTicks": nbt_list(
                    TAG_COMPOUND,
                    [{"i": nbt_str("minecraft:repeater"), "x": nbt_int(1), "y": nbt_int(0), "z": nbt_int(0), "t": nbt_int(2), "p": nbt_int(0)}],
                ),
                "WEOffsetX": nbt_int(-4),
                "WEOffsetY": nbt_int(2),
                "WEOffsetZ": nbt_int(9),
            }
            p_leg.write_bytes(write_nbt_bytes("Schematic", leg_root, compress=True))

            for fmt_name, p_f in (
                ("litematic", p_lite),
                ("schem_v2", p_schem2),
                ("schem_v3", p_schem3),
                ("legacy_schematic", p_leg),
                ("mcstructure", p_mcs),
                ("structure_nbt", p_nbt),
                ("mcfunction", p_mcf),
                ("json", p_json),
            ):
                insp = inspect_schematic(p_f)
                self.assertEqual(insp["format"], fmt_name)
                # Unified schema keys present across ALL 7 formats
                for req_k in ("tile_entities", "we_offset", "pending_block_ticks", "pending_fluid_ticks"):
                    self.assertIn(req_k, insp, f"{fmt_name} missing {req_k}")
                self.assertIsInstance(insp["tile_entities"], dict, fmt_name)
                self.assertGreaterEqual(len(insp["tile_entities"]), 1, f"{fmt_name} tile_entities empty")
                self.assertEqual(len(insp["we_offset"]), 3, fmt_name)
                self.assertIsInstance(insp["pending_block_ticks"], int, fmt_name)
                self.assertIsInstance(insp["pending_fluid_ticks"], int, fmt_name)

            # Specifically verify .mcfunction and .json extract populated tile_entities (chest + hopper)
            insp_mcf = inspect_schematic(p_mcf)
            self.assertEqual(insp_mcf["tile_entities"].get("minecraft:chest"), 1)
            self.assertEqual(insp_mcf["tile_entities"].get("minecraft:hopper"), 1)
            insp_json = inspect_schematic(p_json)
            self.assertEqual(insp_json["tile_entities"].get("minecraft:chest"), 1)
            self.assertEqual(insp_json["tile_entities"].get("minecraft:hopper"), 1)
            self.assertEqual(insp_json["we_offset"], [-4, 2, 9])
            self.assertEqual(insp_json["pending_block_ticks"], 1)
            self.assertEqual(insp_json["pending_fluid_ticks"], 1)

            # Verify .litematic we_offset round-trip via Regions[name].Position
            _, raw_lite = read_nbt_bytes(p_lite.read_bytes())
            self.assertEqual(raw_lite["Regions"]["w16_inspect_7fmt"]["Position"], {"x": -4, "y": 2, "z": 9})
            self.assertEqual(inspect_schematic(p_lite)["we_offset"], [-4, 2, 9])
            rel_lite = load_litematic(p_lite)
            self.assertEqual(rel_lite["we_offset"], [-4, 2, 9])

            # Verify Bedrock .mcstructure we_offset round-trip via structure_world_origin
            self.assertEqual(inspect_schematic(p_mcs)["we_offset"], [-4, 2, 9])
            self.assertEqual(load_mcstructure(p_mcs)["we_offset"], [-4, 2, 9])

            # Multi-region `.litematic` export via dict `regions={"Left": ..., "Right": ...}`
            reg_left = CircuitBuilder("left_part").fill_box((0, 0, 0), (1, 0, 1), "smooth_stone").lamp(0, 1, 0).to_dict()
            reg_right = CircuitBuilder("right_part").fill_box((0, 0, 0), (1, 0, 1), "deepslate").chest(1, 1, 1, items=[("emerald", 4)]).to_dict()
            p_mr_dict = td_p / "w16_multiregion_dict.litematic"
            save_litematic(
                {"name": "w16_mr_dict"},
                p_mr_dict,
                regions={
                    "LeftWing": {"circuit": reg_left, "position": [0, 0, 0]},
                    "RightWing": {"circuit": reg_right, "position": [4, 0, 0]},
                },
            )
            _, raw_mrd = read_nbt_bytes(p_mr_dict.read_bytes())
            self.assertEqual(raw_mrd["Metadata"]["RegionCount"], 2)
            self.assertEqual(sorted(raw_mrd["Regions"].keys()), ["LeftWing", "RightWing"])
            self.assertEqual(raw_mrd["Regions"]["RightWing"]["Position"], {"x": 4, "y": 0, "z": 0})
            self.assertEqual(raw_mrd["Metadata"]["EnclosingSize"], {"x": 6, "y": 2, "z": 2})
            loaded_mrd = load_litematic(p_mr_dict)
            mrd_bm = {tuple(b["pos"]): b for b in loaded_mrd["blocks"]}
            self.assertEqual(mrd_bm[(0, 1, 0)]["type"], "lamp")
            self.assertEqual(mrd_bm[(5, 1, 1)]["kind"], "chest")
            self.assertEqual(loaded_mrd["inventories"][0]["pos"], [5, 1, 1])

            # ------------------------------------------------------------------
            # 2. Wave 16 Entity Metadata Parity across ALL 5 Formats
            # ------------------------------------------------------------------
            ent_w16 = (
                CircuitBuilder("w16_entity_meta")
                .floor(0, 0, 4, 2, y=0)
                .mob("skeleton", (0.5, 1.0, 0.5), boots="leather_boots", leather_armor_pieces=3)
                .villager(
                    (2.5, 1.0, 0.5),
                    villager_profession="librarian",
                    workstation_pos=[2, 1, 2],
                    restocks_today=2,
                    trade_uses=7,
                )
                .add_entity("arrow", (3.5, 2.0, 0.5), vel=(0.4, 0.0, 0.0), arrow_on_fire=True)
                .to_dict()
            )
            p_e_lite = td_p / "w16_e.litematic"
            p_e_v3 = td_p / "w16_e.schem"
            p_e_nbt = td_p / "w16_e.nbt"
            p_e_mcs = td_p / "w16_e.mcstructure"
            p_e_mcf = td_p / "w16_e.mcfunction"
            save_litematic(ent_w16, p_e_lite)
            export_sponge_schem(ent_w16, p_e_v3, version=3)
            save_structure_nbt(ent_w16, p_e_nbt)
            save_mcstructure(ent_w16, p_e_mcs)
            p_e_mcf.write_text(export_mcfunction(ent_w16, include_nbt=True), encoding="utf-8")

            for fmt_lbl, rel_e in (
                ("litematic", load_litematic(p_e_lite)),
                ("schem_v3", load_schem(p_e_v3)),
                ("structure_nbt", load_structure_nbt(p_e_nbt)),
                ("mcstructure", load_mcstructure(p_e_mcs)),
                ("mcfunction", load_mcfunction(p_e_mcf)),
            ):
                mobs_e = {e["mob"]: e for e in (rel_e.get("entities") or []) if e.get("type") == "mob"}
                arrows_e = [e for e in (rel_e.get("entities") or []) if e.get("type") == "arrow"]
                self.assertEqual(mobs_e["skeleton"]["boots"], "leather_boots", fmt_lbl)
                self.assertEqual(mobs_e["skeleton"]["leather_armor_pieces"], 3, fmt_lbl)
                self.assertEqual(mobs_e["villager"]["workstation_pos"], [2, 1, 2], fmt_lbl)
                self.assertEqual(mobs_e["villager"]["restocks_today"], 2, fmt_lbl)
                self.assertEqual(mobs_e["villager"]["trade_uses"], 7, fmt_lbl)
                self.assertEqual(len(arrows_e), 1, fmt_lbl)
                self.assertTrue(arrows_e[0].get("arrow_on_fire"), fmt_lbl)

            # ------------------------------------------------------------------
            # 3. `replace_blocks`, `normalize_origin` & Wave 16 DSL Helpers
            # ------------------------------------------------------------------
            w16_dsl_c = (
                CircuitBuilder("w16_dsl_helpers")
                .fill_box((10, 5, -3), (13, 5, -2), "stone")
                .stairs(10, 6, -3, facing="east", half="top", material="oak", waterlogged=True)
                .campfire(11, 6, -3, soul=False, lit=True, signal_fire=True, facing="south")
                .end_portal_frame(12, 6, -3, facing="west", eye=True)
                .melon_stem(13, 6, -3, age=5)
                .pumpkin_stem(10, 6, -2, attached_facing="east")
                .moss_block(11, 6, -2)
                .snow_layers(12, 6, -2, layers=4)
                .amethyst_cluster(13, 6, -2, facing="up", stage=3)
                .powder_snow(11, 7, -3)
                .pointed_dripstone(12, 7, -3, vertical_direction="down", thickness="tip")
                .hay_block(11, 5, -3, axis="y")
                .tripwire_hook(10, 7, -2, facing="south", attached=True, powered=False)
                .chest(13, 7, -3, items=[("gold_ingot", 3)])
                .villager((12.5, 6.0, -1.5), workstation_pos=[13, 7, -3])
                .input_port("IN0", 10, 6, -3)
                .schedule_block_tick(10, 5, -3, "stone", delay=3, priority=0)
                .to_dict()
            )
            w16_bm = {tuple(b["pos"]): b for b in w16_dsl_c["blocks"]}
            self.assertEqual(w16_bm[(11, 6, -3)]["type"], "campfire")
            self.assertEqual(w16_bm[(11, 6, -3)]["props"]["signal_fire"], "true")
            self.assertEqual(w16_bm[(12, 6, -3)]["type"], "end_portal_frame")
            self.assertEqual(w16_bm[(12, 6, -3)]["props"]["eye"], "true")
            self.assertEqual(w16_bm[(13, 6, -3)]["type"], "melon_stem")
            self.assertEqual(w16_bm[(10, 6, -2)]["type"], "attached_pumpkin_stem")
            self.assertEqual(w16_bm[(11, 6, -2)]["type"], "moss_block")
            self.assertEqual(w16_bm[(12, 6, -2)]["type"], "snow")
            self.assertEqual(w16_bm[(12, 6, -2)]["props"]["layers"], "4")
            self.assertEqual(w16_bm[(13, 6, -2)]["type"], "amethyst_cluster")

            # Bounded replace_blocks: swap stone->deepslate only on x=10..11, and oak_stairs->deepslate_brick_stairs keeping facing/half/waterlogged
            swapped = replace_blocks(
                w16_dsl_c,
                {"stone": "deepslate", "oak_stairs": "deepslate_brick_stairs"},
                bounds=((10, 5, -3), (11, 6, -2)),
                preserve_props=True,
            )
            sw_bm = {tuple(b["pos"]): b for b in swapped["blocks"]}
            self.assertEqual(sw_bm[(10, 5, -3)]["type"], "deepslate")
            self.assertEqual(sw_bm[(12, 5, -3)]["type"], "stone")  # outside bounds -> untouched
            self.assertEqual(sw_bm[(10, 6, -3)]["type"], "deepslate_brick_stairs")
            self.assertEqual(sw_bm[(10, 6, -3)]["props"]["facing"], "east")
            self.assertEqual(sw_bm[(10, 6, -3)]["props"]["half"], "top")
            self.assertIn([10, 6, -3], swapped.get("waterlogged") or [])
            # Pending block tick at replaced stone updated to deepslate; inventory/entity/port preserved
            self.assertEqual(swapped["pending_block_ticks"][0]["block"], "deepslate")
            self.assertEqual(len(swapped["inventories"]), 1)
            self.assertEqual(len(swapped["entities"]), 1)
            self.assertEqual(len(swapped["inputs"]), 1)

            # Replacing directional waterlogged stairs with a plain solid cube drops incompatible props & waterlogging
            solid_swap = replace_blocks(swapped, "deepslate_brick_stairs", "moss_block", preserve_props=True)
            ss_bm = {tuple(b["pos"]): b for b in solid_swap["blocks"]}
            self.assertEqual(ss_bm[(10, 6, -3)]["type"], "moss_block")
            self.assertNotIn("facing", ss_bm[(10, 6, -3)].get("props") or {})
            self.assertNotIn([10, 6, -3], solid_swap.get("waterlogged") or [])

            # normalize_origin to (0, 0, 0) & custom target (2, 1, 3) preserving local_pos + we_offset invariant
            norm0 = normalize_origin(swapped, target=(0, 0, 0))
            norm0_xs = [b["pos"][0] for b in norm0["blocks"]]
            norm0_ys = [b["pos"][1] for b in norm0["blocks"]]
            norm0_zs = [b["pos"][2] for b in norm0["blocks"]]
            self.assertEqual((min(norm0_xs), min(norm0_ys), min(norm0_zs)), (0, 0, 0))
            self.assertEqual(norm0["we_offset"], [10, 5, -3])
            self.assertEqual(norm0["inventories"][0]["pos"], [3, 2, 0])
            self.assertEqual(norm0["inputs"][0]["pos"], [0, 1, 0])
            self.assertEqual(norm0["pending_block_ticks"][0]["pos"], [0, 0, 0])
            self.assertAlmostEqual(norm0["entities"][0]["pos"][0], 2.5)
            self.assertEqual(norm0["entities"][0]["workstation_pos"], [3, 2, 0])

            norm_t = normalize_origin(norm0, target=(2, 1, 3))
            self.assertEqual(min(b["pos"][0] for b in norm_t["blocks"]), 2)
            self.assertEqual(min(b["pos"][1] for b in norm_t["blocks"]), 1)
            self.assertEqual(min(b["pos"][2] for b in norm_t["blocks"]), 3)
            # Invariant: new_min + new_we_offset == (2,1,3) + (8,4,-6) == (10,5,-3)
            self.assertEqual(norm_t["we_offset"], [8, 4, -6])

            # ------------------------------------------------------------------
            # 4. `export_mcfunction` Options + `diff_mcfunction_patch(compress_fill=True, remove_entities=True)`
            # ------------------------------------------------------------------
            mcf_base = CircuitBuilder("mcf_opts").fill_box((0, 0, 0), (2, 0, 1), "stone").lamp(1, 1, 0).to_dict()
            mcf_abs = export_mcfunction(mcf_base, origin=(100, 64, -20), absolute=True, clear_area=False)
            self.assertNotIn("~", mcf_abs)
            self.assertNotIn("minecraft:air", mcf_abs)
            self.assertIn("setblock 100 64 -20 minecraft:stone", mcf_abs)
            self.assertIn("setblock 101 65 -20 minecraft:redstone_lamp[lit=false]", mcf_abs)
            self.assertEqual(len(parse_mcfunction(mcf_abs)["blocks"]), len(mcf_base["blocks"]))

            mcf_pos = export_mcfunction(mcf_base, positioned_origin=(50, 70, -10), clear_area=False)
            cmd_pos = [ln for ln in mcf_pos.splitlines() if ln.strip() and not ln.startswith("#")]
            self.assertTrue(all(ln.startswith("execute positioned 50 70 -10 run ") for ln in cmd_pos))
            self.assertEqual(len(parse_mcfunction(mcf_pos)["blocks"]), len(mcf_base["blocks"]))

            # diff_mcfunction_patch with compress_fill=True & remove_entities=True closed loop
            pa = (
                CircuitBuilder("cf_a")
                .fill_box((0, 0, 0), (5, 0, 3), "stone")
                .fox((1.5, 1.0, 1.5))
                .to_dict()
            )
            pb = (
                CircuitBuilder("cf_b")
                .fill_box((0, 0, 0), (5, 0, 3), "deepslate")
                .fill_box((0, 1, 0), (3, 1, 2), "oak_planks")
                .wolf((2.5, 2.0, 1.5))
                .to_dict()
            )
            patch_cf = diff_mcfunction_patch(
                pa, pb, origin=(4, 10, -2), include_entities=True, compress_fill=True, remove_entities=True
            )
            self.assertIn("fill ~4 ~10 ~-2 ~9 ~10 ~1 minecraft:deepslate", patch_cf)
            self.assertIn("fill ~4 ~11 ~-2 ~7 ~11 ~0 minecraft:oak_planks", patch_cf)
            self.assertIn("kill @e[type=minecraft:fox", patch_cf)
            self.assertIn("summon minecraft:wolf ", patch_cf)
            # Compressed command count must be dramatically smaller than 36 individual setblocks
            cf_cmds = [ln for ln in patch_cf.splitlines() if ln.strip() and not ln.startswith("#")]
            self.assertLessEqual(len(cf_cmds), 6)
            rebuilt_pb = apply_mcfunction_patch(pa, patch_cf, origin=(4, 10, -2))
            self.assertEqual(
                {tuple(b["pos"]): to_minecraft_blockstate(b) for b in rebuilt_pb["blocks"]},
                {tuple(b["pos"]): to_minecraft_blockstate(b) for b in pb["blocks"]},
            )
            self.assertEqual([e.get("mob") for e in (rebuilt_pb.get("entities") or [])], ["wolf"])

            # ------------------------------------------------------------------
            # 5. `measure_propagation_matrix` & `client.propagation_matrix`
            # ------------------------------------------------------------------
            xor_c = self.engine.get_template("xor_gate")
            ha_c = self.engine.get_template("half_adder")
            dm_xor = measure_propagation_matrix(self.engine, xor_c, settle_ticks=24)
            self.assertEqual(dm_xor["total_vectors"], 4)
            self.assertEqual(dm_xor["critical_path_gt"], 6)
            self.assertEqual(dm_xor["min_latency_gt"], 6)
            self.assertEqual(dm_xor["glitch_vectors"], 0)
            self.assertTrue(dm_xor["hazard_free"])
            self.assertIn("| A | B | Y | Settle (GT) | Hazards |", dm_xor["markdown"])
            xor_truth = {(v["inputs"]["A"], v["inputs"]["B"]): v["outputs"]["Y"] for v in dm_xor["vectors"]}
            self.assertEqual(xor_truth, {(0, 0): 0, (0, 1): 1, (1, 0): 1, (1, 1): 0})

            dm_ha = self.engine.propagation_matrix(ha_c, settle_ticks=24)
            self.assertEqual(dm_ha["total_vectors"], 4)
            self.assertEqual(dm_ha["critical_path_gt"], 6)
            self.assertEqual(dm_ha["min_latency_gt"], 4)
            with self.assertRaises(ValueError):
                measure_propagation_matrix(self.engine, xor_c, max_inputs=1)

            # ------------------------------------------------------------------
            # 6. Offline HTML Report: Section 08 + Interactive Y-Layer Slicer + P0-P5 Phase Summary
            # ------------------------------------------------------------------
            sample_trace = [
                {"phase": 0, "pos": [0, 1, 0], "kind": "input"},
                {"phase": 1, "pos": [1, 1, 0], "kind": "tile_tick"},
                {"phase": 1, "pos": [2, 1, 0], "kind": "tile_tick"},
                {"phase": 2, "pos": [3, 1, 0], "kind": "block_event"},
                {"phase": 5, "pos": [4, 1, 0], "kind": "instant"},
            ]
            rep_w16 = render_html_report(
                xor_c,
                engine=self.engine,
                include_delay_matrix=True,
                trace_events=sample_trace,
                ticks=12,
                versions="none",
            )
            self.assertNotIn("http://", rep_w16.lower())
            self.assertNotIn("https://", rep_w16.lower())
            self.assertFalse(any(ord(ch) >= 0x1F300 for ch in rep_w16))
            self.assertIn("08 // TRUTH-TABLE &amp; PROPAGATION-DELAY MATRIX", rep_w16)
            self.assertIn('id="sec-delay-matrix"', rep_w16)
            self.assertIn("Critical Path", rep_w16)
            self.assertIn("GLITCH-FREE", rep_w16)
            self.assertIn('id="y-layer-slicer"', rep_w16)
            self.assertIn('type="range" id="y-slicer-range"', rep_w16)
            self.assertIn('data-layer-y="0"', rep_w16)
            self.assertIn('data-layer-y="1"', rep_w16)
            self.assertIn('id="subtick-phase-summary"', rep_w16)
            self.assertIn("SUB-TICK PHASE SUMMARY (P0-P5)", rep_w16)
            self.assertIn("P1 TileTick", rep_w16)

            # ------------------------------------------------------------------
            # 7. MCP Code-Mode + 5 Wave 16 RPCs (stub + live auto-check) + CLI Subprocess E2E
            # ------------------------------------------------------------------
            for cat_k in (
                "circuit.replace_blocks",
                "circuit.normalize_origin",
                "verify.delay_matrix",
                "io.diff_patch",
                "io.apply_patch_file",
                "timeline.campfire_add_item",
                "timeline.extinguish_campfire",
                "timeline.insert_ender_eye",
                "timeline.break_tripwire",
                "timeline.villager_trade",
            ):
                self.assertIn(cat_k, _CATALOG_BY_NAME)

            mcp = RedstoneMcpServer(mode="code", engine=self.engine)
            try:
                mcp.circuits["w16_src"] = swapped
                mcp.circuits["w16_pa"] = pa
                mcp.circuits["w16_pb"] = pb
                mcp.circuits["w16_xor"] = xor_c

                rb_res = mcp._rs_api.circuit.replace_blocks("w16_src", {"stone": "cobblestone"}, save_as="w16_swapped")
                self.assertEqual(rb_res["saved_as"], "w16_swapped")
                self.assertGreater(rb_res["replaced_count"], 0)

                no_res = mcp._rs_api.circuit.normalize_origin("w16_swapped", target=[0, 0, 0], save_as="w16_norm")
                self.assertEqual(no_res["saved_as"], "w16_norm")
                self.assertEqual(no_res["bounds"]["min"], [0, 0, 0])
                self.assertEqual(no_res["we_offset"], [10, 5, -3])

                dm_mcp = mcp._rs_api.verify.delay_matrix("w16_xor", settle_ticks=24)
                self.assertEqual(dm_mcp["critical_path_gt"], 6)
                self.assertEqual(dm_mcp["total_vectors"], 4)

                p_mcp_patch = td_p / "mcp_w16_patch.mcfunction"
                dp_io = mcp._rs_api.io.diff_patch(
                    "w16_pa",
                    "w16_pb",
                    output_path=str(p_mcp_patch),
                    compress_fill=True,
                    include_entities=True,
                    remove_entities=True,
                )
                self.assertTrue(dp_io["compress_fill"])
                self.assertTrue(p_mcp_patch.exists())
                apf_res = mcp._rs_api.io.apply_patch_file("w16_pa", str(p_mcp_patch), save_as="w16_patched_file")
                self.assertEqual(apf_res["saved_to_store"], "w16_patched_file")
                self.assertEqual(apf_res["block_count"], len(pb["blocks"]))

                rep_mcp = mcp._rs_api.viz.html_report(
                    "w16_xor",
                    versions="none",
                    ticks=12,
                    include_delay_matrix=True,
                )
                self.assertIn("08 // TRUTH-TABLE &amp; PROPAGATION-DELAY MATRIX", rep_mcp["html"])
                self.assertIn('id="y-slicer-range"', rep_mcp["html"])
            finally:
                mcp.close()

            # Stub verification for all 5 Wave 16 RPC wrappers
            rec16: List[Tuple[str, Any]] = []
            stub16 = RedstoneEngine()

            def _stub16_call(method: str, params: Any = None):
                rec16.append((method, params))
                return {"ok": True}

            stub16.call = _stub16_call  # type: ignore[method-assign]
            stub16.timeline_campfire_add_item(7, (1, 2, 3), "beef")
            stub16.timeline_extinguish_campfire(7, (1, 2, 3))
            stub16.timeline_insert_ender_eye(7, (4, 1, 2))
            stub16.timeline_break_tripwire(7, (2, 1, 5), with_shears=True)
            stub16.timeline_villager_trade(7, 42, base_price=24, price_multiplier=0.05, execute=False)
            self.assertEqual(
                rec16,
                [
                    ("timeline_campfire_add_item", {"timeline_id": 7, "pos": [1, 2, 3], "item": "beef"}),
                    ("timeline_extinguish_campfire", {"timeline_id": 7, "pos": [1, 2, 3]}),
                    ("timeline_insert_ender_eye", {"timeline_id": 7, "pos": [4, 1, 2]}),
                    ("timeline_break_tripwire", {"timeline_id": 7, "pos": [2, 1, 5], "with_shears": True}),
                    (
                        "timeline_villager_trade",
                        {
                            "timeline_id": 7,
                            "entity_id": 42,
                            "base_price": 24,
                            "price_multiplier": 0.05,
                            "execute": False,
                        },
                    ),
                ],
            )

            # Live Wave 16 Rust binary auto-check (templates >= 94 + 5 Wave 16 RPCs) guarded cleanly until Rust rebuild
            tpl_names16 = [t["name"] for t in self.engine.list_templates()]
            if len(tpl_names16) >= 94:
                for idx_t in range(91, len(tpl_names16)):
                    tpl_16 = self.engine.get_template(tpl_names16[idx_t])
                    self.assertGreater(len(tpl_16.get("blocks") or []), 0)
                live16_c = (
                    CircuitBuilder("w16_live_rpc")
                    .floor(0, 0, 5, 2, y=0)
                    .campfire(1, 1, 0, lit=True)
                    .end_portal_frame(2, 1, 0, facing="north", eye=False)
                    .tripwire_hook(0, 1, 1, facing="east", attached=True)
                    .block(1, 1, 1, "tripwire")
                    .tripwire_hook(2, 1, 1, facing="west", attached=True)
                    .villager((4.5, 1.0, 1.5), villager_profession="librarian")
                    .to_dict()
                )
                tl16 = self.engine.timeline_open(live16_c, version="java_1_21_4")
                tid16 = int(tl16["timeline_id"])
                try:
                    self.assertIsInstance(self.engine.timeline_campfire_add_item(tid16, (1, 1, 0), "beef"), dict)
                    self.assertIsInstance(self.engine.timeline_extinguish_campfire(tid16, (1, 1, 0)), dict)
                    self.assertIsInstance(self.engine.timeline_insert_ender_eye(tid16, (2, 1, 0)), dict)
                    self.assertIsInstance(self.engine.timeline_break_tripwire(tid16, (1, 1, 1), with_shears=True), dict)
                    ents16 = (tl16.get("state") or {}).get("entities") or []
                    vils16 = [e for e in ents16 if e.get("mob") == "villager" and "id" in e]
                    if vils16:
                        self.assertIsInstance(
                            self.engine.timeline_villager_trade(tid16, int(vils16[0]["id"]), base_price=32, execute=True),
                            dict,
                        )
                finally:
                    self.engine.timeline_close(tid16)

            # CLI subprocess end-to-end checks
            env_cli = dict(_os.environ, PYTHONPATH=str(Path(__file__).resolve().parents[1]))
            p_base_lite = td_p / "cli_base.litematic"
            p_tgt_lite = td_p / "cli_tgt.litematic"
            p_cli_fix = td_p / "cli_fix.mcfunction"
            p_cli_applied = td_p / "cli_applied.litematic"
            p_cli_xf = td_p / "cli_xf.json"
            p_cli_exp = td_p / "cli_abs.mcfunction"
            p_cli_rep = td_p / "cli_w16_rep.html"
            save_litematic(pa, p_base_lite)
            save_litematic(pb, p_tgt_lite)

            # 1) `patch --compress-fill`
            res_p = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "patch",
                    str(p_base_lite), str(p_tgt_lite),
                    "-o", str(p_cli_fix),
                    "--compress-fill", "--include-entities", "--remove-entities", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            pj16 = json.loads(res_p.stdout)
            self.assertTrue(pj16["compress_fill"])
            self.assertIn("fill ~", pj16["patch"])

            # 2) `apply-patch`
            res_ap = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "apply-patch",
                    str(p_base_lite), str(p_cli_fix),
                    "-o", str(p_cli_applied), "--origin", "0,0,0", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            apj16 = json.loads(res_ap.stdout)
            self.assertEqual(apj16["format"], "litematic")
            self.assertEqual(apj16["blocks"], len(pb["blocks"]))

            # 3) `delay-matrix` (--json & --markdown)
            res_dm_j = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "delay-matrix", "xor_gate", "--settle", "24", "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            dmj16 = json.loads(res_dm_j.stdout)
            self.assertEqual(dmj16["critical_path_gt"], 6)
            self.assertEqual(dmj16["total_vectors"], 4)

            res_dm_md = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "delay-matrix", "xor_gate", "--settle", "24", "--markdown"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertIn("| A | B | Y | Settle (GT) | Hazards |", res_dm_md.stdout)

            # 4) `transform --replace OLD=NEW --normalize-origin X,Y,Z`
            p_src_j = td_p / "cli_src_xf.json"
            p_src_j.write_text(json.dumps(swapped), encoding="utf-8")
            res_xf = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "transform", str(p_src_j),
                    "--out", str(p_cli_xf),
                    "--replace", "stone=cobblestone",
                    "--replace", "deepslate=quartz_block",
                    "--normalize-origin", "1,2,3",
                    "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            xfj16 = json.loads(res_xf.stdout)
            self.assertEqual(xfj16["bounds"]["min"], [1, 2, 3])
            self.assertEqual(xfj16["we_offset"], [9, 3, -6])
            xf_loaded = json.loads(p_cli_xf.read_text(encoding="utf-8"))
            xf_types = {b["type"] for b in xf_loaded["blocks"]}
            self.assertIn("cobblestone", xf_types)
            self.assertIn("quartz_block", xf_types)
            self.assertNotIn("stone", xf_types)

            # 5) `export --absolute --no-clear`
            _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "export", str(p_base_lite),
                    "-o", str(p_cli_exp), "--origin", "10,64,20", "--absolute", "--no-clear", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            exp_txt = p_cli_exp.read_text(encoding="utf-8")
            self.assertNotIn("~", exp_txt)
            self.assertNotIn("minecraft:air", exp_txt)
            self.assertIn("setblock 10 64 20 minecraft:stone", exp_txt)

            # 6) `report --delay-matrix`
            res_rep16 = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "report", "xor_gate",
                    "--delay-matrix", "--versions", "none", "--ticks", "12",
                    "-o", str(p_cli_rep), "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            rj16 = json.loads(res_rep16.stdout)
            self.assertTrue(rj16["delay_matrix"])
            rep16_html = p_cli_rep.read_text(encoding="utf-8")
            self.assertIn("08 // TRUTH-TABLE &amp; PROPAGATION-DELAY MATRIX", rep16_html)
            self.assertIn('id="y-slicer-range"', rep16_html)
            self.assertNotIn("http://", rep16_html.lower())
            self.assertNotIn("https://", rep16_html.lower())
            self.assertFalse(any(ord(ch) >= 0x1F300 for ch in rep16_html))

    def test_38_wave17_nets_footprint_datapack_vcd_and_rpcs(self):
        """Test #38: Wave 17 Campfire/Spawner BE round-trip, Wave 16-17 entity metadata & mobs/large_fireball,
        parse_mcfunction clone/kill/we_offset, Minecraft 1.21.4 Datapack .zip + auto-split,
        analyze_redstone_nets dead-wire BFS, circuit_footprint & align_to_chunk, transition_matrix/analog/custom
        propagation matrix, IEEE 1364 .vcd exporter, chunk_grid + 5 EDA symbols + HTML Section 09 & Download .vcd,
        MCP Code-Mode (3 tools), 5 Wave 17 RPCs (stub + live auto-check), and CLI subprocess E2E."""
        import os as _os
        import subprocess as _subproc
        import sys as _sys
        import xml.etree.ElementTree as ET
        import zipfile as _zipfile

        from rsforge import (
            CircuitBuilder,
            RedstoneEngine,
            RedstoneMcpServer,
            align_to_chunk,
            analyze_redstone_nets,
            apply_mcfunction_patch,
            circuit_footprint,
            export_datapack,
            export_mcfunction,
            export_sponge_schem,
            export_vcd,
            is_slime_chunk,
            load_litematic,
            load_mcfunction,
            load_mcstructure,
            load_schem,
            load_structure_nbt,
            measure_propagation_matrix,
            parse_mcfunction,
            render_html_report,
            render_isometric_svg,
            render_six_view_svg,
            render_wiring_schematic_svg,
            save_litematic,
            save_mcstructure,
            save_structure_nbt,
            split_mcfunction,
        )
        from rsforge.mcp_server import _CATALOG_BY_NAME
        from rsforge.schematics import read_nbt_bytes

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)

            # ------------------------------------------------------------------
            # 1. Lossless Campfire & Spawner BlockEntity Round-Trip across ALL 5 Formats
            # ------------------------------------------------------------------
            be_c = (
                CircuitBuilder("w17_campfire_spawner_be")
                .floor(0, 0, 5, 2, y=0)
                .campfire(
                    1, 1, 1,
                    soul=False,
                    lit=True,
                    signal_fire=True,
                    facing="south",
                    items=[("beef", 1), ("chicken", 1)],
                    cooking_times=[120, 300, 0, 0],
                    cooking_total_times=[600, 600, 600, 600],
                )
                .campfire(
                    2, 1, 1,
                    soul=True,
                    lit=True,
                    facing="east",
                    items=[("salmon", 1)],
                    cooking_times=[45, 0, 0, 0],
                    cooking_total_times=[600, 600, 600, 600],
                )
                .spawner(
                    4, 1, 1,
                    mob="blaze",
                    delay=45,
                    spawn_count=4,
                    spawn_range=4,
                )
                .to_dict()
            )
            p_be_lite = td_p / "w17_be.litematic"
            p_be_v2 = td_p / "w17_be_v2.schem"
            p_be_v3 = td_p / "w17_be_v3.schem"
            p_be_nbt = td_p / "w17_be.nbt"
            p_be_mcf = td_p / "w17_be.mcfunction"
            save_litematic(be_c, p_be_lite)
            export_sponge_schem(be_c, p_be_v2, version=2)
            export_sponge_schem(be_c, p_be_v3, version=3)
            save_structure_nbt(be_c, p_be_nbt)
            p_be_mcf.write_text(export_mcfunction(be_c, include_nbt=True), encoding="utf-8")

            # Inspect raw Litematic TileEntities for exact CookingTimes / CookingTotalTimes / SpawnData / Delay
            _, raw_be_lite = read_nbt_bytes(p_be_lite.read_bytes())
            raw_tes = raw_be_lite["Regions"]["w17_campfire_spawner_be"]["TileEntities"]
            te_by_pos = {(int(t["x"]), int(t["y"]), int(t["z"])): t for t in raw_tes}
            self.assertEqual(te_by_pos[(1, 1, 1)]["id"], "minecraft:campfire")
            self.assertEqual(te_by_pos[(1, 1, 1)]["CookingTimes"], [120, 300, 0, 0])
            self.assertEqual(te_by_pos[(1, 1, 1)]["CookingTotalTimes"], [600, 600, 600, 600])
            self.assertEqual(te_by_pos[(4, 1, 1)]["id"], "minecraft:mob_spawner")
            self.assertEqual(te_by_pos[(4, 1, 1)]["SpawnData"]["entity"]["id"], "minecraft:blaze")
            self.assertEqual(te_by_pos[(4, 1, 1)]["Delay"], 45)

            for fmt_lbl, rel_be in (
                ("litematic", load_litematic(p_be_lite)),
                ("schem_v2", load_schem(p_be_v2)),
                ("schem_v3", load_schem(p_be_v3)),
                ("structure_nbt", load_structure_nbt(p_be_nbt)),
                ("mcfunction", load_mcfunction(p_be_mcf)),
            ):
                bm = {tuple(b["pos"]): b for b in rel_be["blocks"]}
                im = {tuple(iv["pos"]): iv for iv in (rel_be.get("inventories") or [])}
                cf1 = bm[(1, 1, 1)]
                self.assertEqual(cf1["type"], "campfire", fmt_lbl)
                self.assertEqual(cf1.get("cooking_times"), [120, 300, 0, 0], fmt_lbl)
                self.assertEqual(cf1.get("cooking_total_times"), [600, 600, 600, 600], fmt_lbl)
                self.assertEqual([s["item"] for s in im[(1, 1, 1)]["slots"]], ["beef", "chicken"], fmt_lbl)

                cf2 = bm[(2, 1, 1)]
                self.assertEqual(cf2["type"], "soul_campfire", fmt_lbl)
                self.assertEqual(cf2.get("cooking_times"), [45, 0, 0, 0], fmt_lbl)
                self.assertEqual([s["item"] for s in im[(2, 1, 1)]["slots"]], ["salmon"], fmt_lbl)

                sp = bm[(4, 1, 1)]
                self.assertEqual(sp["type"], "spawner", fmt_lbl)
                self.assertEqual(sp.get("spawn_mob"), "blaze", fmt_lbl)
                self.assertEqual(sp.get("spawn_data", {}).get("entity", {}).get("id"), "minecraft:blaze", fmt_lbl)
                self.assertEqual(sp.get("delay"), 45, fmt_lbl)

            # ------------------------------------------------------------------
            # 2. Wave 16-17 Entity Metadata, Mobs, large_fireball & Wave 17 DSL Helpers
            # ------------------------------------------------------------------
            w17_ent_c = (
                CircuitBuilder("w17_entities_and_dsl")
                .floor(0, 0, 7, 3, y=0)
                .frosted_ice(0, 1, 0, age=2)
                .infested_stone(1, 1, 0, variant="stone_bricks")
                .pointed_dripstone(2, 1, 0, vertical_direction="down", thickness="tip")
                .spawner(3, 1, 0, mob="skeleton", delay=30)
                .jukebox(4, 1, 0, record="cat", ticks_since_song_started=120)
                .suspicious_sand(5, 1, 0, dusted=2)
                .pink_petals(6, 1, 0, flower_amount=3, facing="east")
                .spore_blossom(7, 1, 0)
                .mob("zombie", (0.5, 1.0, 2.5), boots="diamond_boots", frost_walker_level=2)
                .villager((1.5, 1.0, 2.5), villager_profession="librarian", cured_count=3)
                .add_entity("arrow", (2.5, 2.0, 2.5), vel=(0.5, 0.0, 0.0), arrow_on_fire=True)
                .wolf((3.5, 1.0, 2.5), variant="snowy")
                .axolotl((4.5, 1.0, 2.5), variant="blue")
                .mob("cat", (5.5, 1.0, 2.5), variant="calico")
                .fox((6.5, 1.0, 2.5), variant="snow")
                .frog((7.5, 1.0, 2.5), variant="warm")
                .mob("slime", (0.5, 1.0, 3.5), slime_size=4)
                .piglin_brute((1.5, 1.0, 3.5), gold_armor_pieces=2)
                .armadillo((2.5, 1.0, 3.5), rolled=True)
                .ghast((3.5, 3.0, 3.5))
                .phantom((4.5, 3.0, 3.5), size=2)
                .large_fireball((5.5, 2.0, 3.5), vel=(0.8, 0.0, 0.0), explosion_power=2, reflected=True)
                .to_dict()
            )
            w17_bm = {tuple(b["pos"]): b for b in w17_ent_c["blocks"]}
            self.assertEqual(w17_bm[(0, 1, 0)]["type"], "frosted_ice")
            self.assertEqual(w17_bm[(0, 1, 0)]["props"]["age"], "2")
            self.assertEqual(w17_bm[(1, 1, 0)]["type"], "infested_stone_bricks")
            self.assertEqual(w17_bm[(4, 1, 0)]["type"], "jukebox")
            self.assertEqual(w17_bm[(4, 1, 0)]["record_item"]["item"], "music_disc_cat")
            self.assertEqual(w17_bm[(5, 1, 0)]["type"], "suspicious_sand")
            self.assertEqual(w17_bm[(6, 1, 0)]["type"], "pink_petals")
            self.assertEqual(w17_bm[(7, 1, 0)]["type"], "spore_blossom")

            p_we_lite = td_p / "w17_e.litematic"
            p_we_v3 = td_p / "w17_e.schem"
            p_we_nbt = td_p / "w17_e.nbt"
            p_we_mcs = td_p / "w17_e.mcstructure"
            p_we_mcf = td_p / "w17_e.mcfunction"
            save_litematic(w17_ent_c, p_we_lite)
            export_sponge_schem(w17_ent_c, p_we_v3, version=3)
            save_structure_nbt(w17_ent_c, p_we_nbt)
            save_mcstructure(w17_ent_c, p_we_mcs)
            p_we_mcf.write_text(export_mcfunction(w17_ent_c, include_nbt=True), encoding="utf-8")

            for fmt_lbl, rel_e in (
                ("litematic", load_litematic(p_we_lite)),
                ("schem_v3", load_schem(p_we_v3)),
                ("structure_nbt", load_structure_nbt(p_we_nbt)),
                ("mcstructure", load_mcstructure(p_we_mcs)),
                ("mcfunction", load_mcfunction(p_we_mcf)),
            ):
                mobs_m = {e["mob"]: e for e in (rel_e.get("entities") or []) if e.get("type") == "mob"}
                arrows_m = [e for e in (rel_e.get("entities") or []) if e.get("type") == "arrow"]
                fbs_m = [e for e in (rel_e.get("entities") or []) if e.get("type") == "large_fireball"]
                self.assertEqual(mobs_m["zombie"].get("boots"), "diamond_boots", fmt_lbl)
                self.assertEqual(mobs_m["zombie"].get("frost_walker_level"), 2, fmt_lbl)
                self.assertEqual(mobs_m["villager"].get("cured_count"), 3, fmt_lbl)
                self.assertTrue(arrows_m and arrows_m[0].get("arrow_on_fire"), fmt_lbl)
                self.assertEqual(mobs_m["wolf"].get("variant"), "snowy", fmt_lbl)
                self.assertEqual(mobs_m["axolotl"].get("variant"), "blue", fmt_lbl)
                self.assertEqual(mobs_m["cat"].get("variant"), "calico", fmt_lbl)
                self.assertEqual(mobs_m["fox"].get("variant"), "snow", fmt_lbl)
                self.assertEqual(mobs_m["frog"].get("variant"), "warm", fmt_lbl)
                self.assertEqual(mobs_m["slime"].get("slime_size"), 4, fmt_lbl)
                self.assertEqual(mobs_m["piglin_brute"].get("gold_armor_pieces"), 2, fmt_lbl)
                self.assertTrue(mobs_m["armadillo"].get("armadillo_rolled"), fmt_lbl)
                self.assertIn("ghast", mobs_m, fmt_lbl)
                self.assertEqual(mobs_m["phantom"].get("size"), 2, fmt_lbl)
                self.assertEqual(len(fbs_m), 1, fmt_lbl)
                self.assertTrue(fbs_m[0].get("fireball_reflected"), fmt_lbl)
                self.assertEqual(fbs_m[0].get("explosion_power"), 2, fmt_lbl)

            # ------------------------------------------------------------------
            # 3. `parse_mcfunction` / `load_mcfunction`: `clone`, `kill @e[...]`, & `we_offset`
            # ------------------------------------------------------------------
            mcf_ck = "\n".join(
                [
                    "setblock 10 64 -5 minecraft:stone",
                    "setblock 11 64 -5 minecraft:gold_block",
                    "setblock 10 65 -5 minecraft:redstone_lamp[lit=false]",
                    # clone replace -> copies (10..11, 64..65, -5) to (13, 64, -5)
                    "clone 10 64 -5 11 65 -5 13 64 -5 replace",
                    # place marker at (14, 65, -5) then clone masked (source (11,65,-5) is air -> marker preserved!)
                    "setblock 14 65 -5 minecraft:diamond_block",
                    "clone 10 64 -5 11 65 -5 13 64 -5 masked",
                    # clone filtered minecraft:gold_block -> copies ONLY gold_block into (16, 64, -5)
                    "clone 10 64 -5 11 65 -5 16 64 -5 filtered minecraft:gold_block",
                    # summon two mobs, kill only the fox via selector
                    "summon minecraft:fox 10.5 65.0 -4.5 {}",
                    "summon minecraft:wolf 11.5 65.0 -4.5 {}",
                    "kill @e[type=minecraft:fox,x=10.5,y=65.0,z=-4.5,distance=..1.0]",
                ]
            )
            parsed_ck = parse_mcfunction(mcf_ck, name="ck_test")
            self.assertEqual(parsed_ck.get("we_offset"), [10, 64, -5])
            ck_bm = {tuple(b["pos"]): b["type"] for b in parsed_ck["blocks"]}
            self.assertEqual(ck_bm[(0, 0, 0)], "stone")
            self.assertEqual(ck_bm[(3, 0, 0)], "stone")
            self.assertEqual(ck_bm[(4, 0, 0)], "gold_block")
            self.assertEqual(ck_bm[(3, 1, 0)], "lamp")
            self.assertEqual(ck_bm[(4, 1, 0)], "diamond_block")  # preserved by masked clone!
            self.assertNotIn((6, 0, 0), ck_bm)  # stone filtered out
            self.assertEqual(ck_bm[(7, 0, 0)], "gold_block")  # gold_block matched filter!
            self.assertEqual([e.get("mob") for e in (parsed_ck.get("entities") or [])], ["wolf"])

            p_ck_mcf = td_p / "w17_ck.mcfunction"
            p_ck_mcf.write_text(mcf_ck, encoding="utf-8")
            loaded_ck = load_mcfunction(p_ck_mcf)
            self.assertEqual(loaded_ck.get("we_offset"), [10, 64, -5])
            self.assertEqual(len(loaded_ck["blocks"]), len(parsed_ck["blocks"]))

            # Verify apply_mcfunction_patch clone parity too
            patch_base = CircuitBuilder("p_clone").block(0, 0, 0, "stone").block(1, 0, 0, "gold_block").to_dict()
            patched_cl = apply_mcfunction_patch(patch_base, "clone ~0 ~0 ~0 ~1 ~0 ~0 ~4 ~0 ~0 filtered minecraft:gold_block")
            pcl_bm = {tuple(b["pos"]): b["type"] for b in patched_cl["blocks"]}
            self.assertEqual(pcl_bm[(5, 0, 0)], "gold_block")
            self.assertNotIn((4, 0, 0), pcl_bm)

            # ------------------------------------------------------------------
            # 4. Minecraft 1.21.4 Datapack `.zip` (`export_datapack`) & `max_commands_per_file` Split
            # ------------------------------------------------------------------
            xor_c = self.engine.get_template("xor_gate")
            dp_zip = td_p / "xor_datapack.zip"
            export_datapack(xor_c, dp_zip, namespace="rsforge", origin=(0, 0, 0), include_nbt=True, compress_fill=True, clear_area=True)
            self.assertTrue(dp_zip.exists())
            with _zipfile.ZipFile(dp_zip, "r") as zf:
                znames = set(zf.namelist())
                self.assertIn("pack.mcmeta", znames)
                self.assertIn("data/rsforge/function/build.mcfunction", znames)
                self.assertIn("data/rsforge/function/clear.mcfunction", znames)
                self.assertIn("data/rsforge/function/reset_inputs.mcfunction", znames)
                self.assertIn("data/rsforge/structure/xor_gate.nbt", znames)
                meta_j = json.loads(zf.read("pack.mcmeta").decode("utf-8"))
                self.assertEqual(meta_j["pack"]["pack_format"], 61)
                reset_txt = zf.read("data/rsforge/function/reset_inputs.mcfunction").decode("utf-8")
                self.assertIn("powered=false", reset_txt)
                clear_txt = zf.read("data/rsforge/function/clear.mcfunction").decode("utf-8")
                self.assertIn("minecraft:air", clear_txt)
                # Re-import both structure .nbt and build.mcfunction from the ZIP!
                nbt_extracted = td_p / "extracted_xor.nbt"
                nbt_extracted.write_bytes(zf.read("data/rsforge/structure/xor_gate.nbt"))
                reimp_nbt = load_structure_nbt(nbt_extracted)
                self.assertEqual(len(reimp_nbt["blocks"]), len(xor_c["blocks"]))
                build_txt = zf.read("data/rsforge/function/build.mcfunction").decode("utf-8")
                reimp_mcf = parse_mcfunction(build_txt)
                self.assertEqual(len(reimp_mcf["blocks"]), len(xor_c["blocks"]))

            # Auto-split test: force small max_commands_per_file=5
            dp_split_zip = td_p / "xor_split_datapack.zip"
            export_datapack(xor_c, dp_split_zip, namespace="bigbuild", compress_fill=False, max_commands_per_file=5)
            with _zipfile.ZipFile(dp_split_zip, "r") as zf:
                znames_s = sorted(zf.namelist())
                part_files = [n for n in znames_s if n.startswith("data/bigbuild/function/part_")]
                self.assertGreaterEqual(len(part_files), 2)
                self.assertIn("data/bigbuild/function/part_00.mcfunction", part_files)
                self.assertIn("data/bigbuild/function/part_01.mcfunction", part_files)
                dispatch_txt = zf.read("data/bigbuild/function/build.mcfunction").decode("utf-8")
                self.assertIn("function bigbuild:part_00", dispatch_txt)
                self.assertIn("function bigbuild:part_01", dispatch_txt)
                for pf_name in part_files:
                    p_cmds = [ln for ln in zf.read(pf_name).decode("utf-8").splitlines() if ln.strip() and not ln.strip().startswith("#")]
                    self.assertLessEqual(len(p_cmds), 5)

            mcf_parts = export_mcfunction(xor_c, max_commands_per_file=5)
            self.assertIsInstance(mcf_parts, list)
            self.assertGreaterEqual(len(mcf_parts), 2)
            self.assertEqual(len(split_mcfunction(export_mcfunction(xor_c), max_commands_per_file=5)), len(mcf_parts))

            # ------------------------------------------------------------------
            # 5. `analyze_redstone_nets`: Healthy Wire + Dead-Wire (>15) + Repeater Fix
            # ------------------------------------------------------------------
            net_c = (
                CircuitBuilder("w17_net_test")
                .floor(0, 0, 20, 3, y=0)
                # Healthy net (z=0): lever -> 5 dust -> lamp
                .input_lever("OK_IN", 0, 1, 0)
                .wire_line((1, 1, 0), (5, 1, 0))
                .output_lamp("OK_OUT", 6, 1, 0)
                # Dead wire net (z=3): lever -> 18 dust -> lamp (last 3 dust unpowered!)
                .input_lever("LONG_IN", 0, 1, 3)
                .wire_line((1, 1, 3), (18, 1, 3))
                .output_lamp("LONG_OUT", 19, 1, 3)
                .to_dict()
            )
            net_rep = analyze_redstone_nets(net_c)
            self.assertEqual(net_rep["stats"]["dead_wire_count"], 1)
            self.assertEqual(len(net_rep["dead_wire_warnings"]), 1)
            dw0 = net_rep["dead_wire_warnings"][0]
            self.assertEqual(dw0["wire_length"], 18)
            self.assertEqual(dw0["dead_count"], 3)
            self.assertEqual(dw0["dead_positions"], [[16, 1, 3], [17, 1, 3], [18, 1, 3]])
            wire_nets = [n for n in net_rep["nets"] if n["kind"] == "wire"]
            ok_net = [n for n in wire_nets if not n["dead_wire"]][0]
            self.assertEqual(ok_net["wire_length"], 5)
            self.assertEqual(ok_net["min_signal"], 11)
            self.assertGreaterEqual(ok_net["fanout"], 1)
            self.assertIn("digraph ", net_rep["dot"])
            self.assertIn("->", net_rep["dot"])
            self.assertIn("DEAD_WIRE", net_rep["markdown"])

            # Inserting a repeater mid-wire clears all dead-wire warnings
            fixed_net_c = (
                CircuitBuilder("w17_net_fixed")
                .floor(0, 0, 20, 0, y=0)
                .input_lever("IN", 0, 1, 0)
                .wire_line((1, 1, 0), (10, 1, 0))
                .repeater(11, 1, 0, facing="east", delay=1)
                .wire_line((12, 1, 0), (18, 1, 0))
                .output_lamp("OUT", 19, 1, 0)
                .to_dict()
            )
            fixed_rep = analyze_redstone_nets(fixed_net_c)
            self.assertEqual(fixed_rep["stats"]["dead_wire_count"], 0)
            self.assertEqual(fixed_rep["stats"]["wire_net_count"], 2)

            # ------------------------------------------------------------------
            # 6. `circuit_footprint` & `align_to_chunk` (`we_offset` & `translate`)
            # ------------------------------------------------------------------
            straddle_c = (
                CircuitBuilder("w17_chunk_straddle")
                .floor(14, 14, 17, 17, y=0)
                .dust(15, 1, 14)
                .dust(16, 1, 14)
                .sticky_piston(15, 1, 15, facing="east")
                .solid(16, 1, 15)
                .hopper(15, 1, 16, facing="east")
                .hopper(16, 1, 16, facing="south")
                .rail(14, 1, 15, kind="powered", axis="north_south")
                .rail(14, 1, 16, kind="powered", axis="north_south")
                .to_dict()
            )
            fp = circuit_footprint(straddle_c, world_seed=12345, version="java_1_21_4")
            self.assertEqual(fp["chunk_span"], [2, 2])
            self.assertEqual(fp["chunk_span_str"], "2x2")
            self.assertEqual(len(fp["chunks"]), 4)
            self.assertTrue(fp["fits_single_chunk"])
            self.assertFalse(fp["in_single_chunk"])
            self.assertTrue(fp["has_boundary_crossings"])
            cats_found = {cr["category"] for cr in fp["boundary_crossings"]}
            self.assertTrue({"redstone", "piston", "hopper", "rail"}.issubset(cats_found), cats_found)
            for ch_item in fp["chunks"]:
                self.assertEqual(
                    ch_item["slime_chunk"],
                    is_slime_chunk(ch_item["cx"], ch_item["cz"], seed=12345, version="java_1_21_4"),
                )

            aligned_we = align_to_chunk(straddle_c, target_chunk=(0, 0), mode="we_offset")
            fp_we = circuit_footprint(aligned_we, world_seed=12345)
            self.assertEqual(fp_we["chunk_span"], [1, 1])
            self.assertTrue(fp_we["in_single_chunk"])
            self.assertEqual(fp_we["crossing_count"], 0)
            self.assertEqual(fp_we["touched_chunks"], [[0, 0]])

            aligned_tr = align_to_chunk(straddle_c, target_chunk=(2, -1), mode="translate")
            fp_tr = circuit_footprint(aligned_tr, world_seed=12345)
            self.assertEqual(fp_tr["chunk_span"], [1, 1])
            self.assertTrue(fp_tr["in_single_chunk"])
            self.assertEqual(fp_tr["crossing_count"], 0)
            self.assertEqual(fp_tr["touched_chunks"], [[2, -1]])

            # ------------------------------------------------------------------
            # 7. `measure_propagation_matrix`: `transition_matrix`, `analog_levels`, `custom_vectors`
            # ------------------------------------------------------------------
            dm_tr = measure_propagation_matrix(self.engine, xor_c, settle_ticks=24, transition_matrix=True)
            self.assertIn("transition_matrix", dm_tr)
            tm = dm_tr["transition_matrix"]
            self.assertEqual(tm["total_transitions"], 8)
            self.assertEqual(tm["t_PLH"], 6)
            self.assertGreater(tm["t_PHL"], 0)
            self.assertEqual(dm_tr["t_PLH"], tm["t_PLH"])
            self.assertEqual(dm_tr["t_PHL"], tm["t_PHL"])
            self.assertIn("Single-Bit Transition Delays", dm_tr["markdown"])

            dm_cust = measure_propagation_matrix(
                self.engine,
                xor_c,
                settle_ticks=24,
                custom_vectors=[{"A": 0, "B": 1}, {"A": 1, "B": 1}],
            )
            self.assertEqual(dm_cust["total_vectors"], 2)
            self.assertEqual([v["outputs"]["Y"] for v in dm_cust["vectors"]], [1, 0])

            an_c = (
                CircuitBuilder("w17_analog_pass")
                .floor(0, 0, 4, 0, y=0)
                .input_analog("IN", 0, 1, 0)
                .comparator(1, 1, 0, facing="east", mode="compare")
                .dust(2, 1, 0)
                .output_port("OUT", 2, 1, 0, kind="analog")
                .to_dict()
            )
            dm_an = measure_propagation_matrix(self.engine, an_c, settle_ticks=12, analog_levels=(0, 5, 10, 15))
            self.assertEqual(dm_an["total_vectors"], 4)
            self.assertEqual([v["inputs"]["IN"] for v in dm_an["vectors"]], [0, 5, 10, 15])
            self.assertEqual([v["outputs"]["OUT"] for v in dm_an["vectors"]], [0, 5, 10, 15])

            # ------------------------------------------------------------------
            # 8. IEEE 1364 `.vcd` Exporter (`export_vcd` & `engine.export_vcd`)
            # ------------------------------------------------------------------
            sample_wf = {
                "circuit": "w17_vcd_demo",
                "ticks": 6,
                "gt_range": [0, 6],
                "channels": {
                    "CLK": [0, 1, 1, 0, 0, 1, 1],
                    "SS": [0, 0, 5, 10, 15, 15, 0],
                },
                "analog_channels": ["SS"],
            }
            p_vcd = td_p / "w17_demo.vcd"
            vcd_txt = self.engine.export_vcd(sample_wf, output_path=p_vcd, timescale="50ms")
            self.assertTrue(p_vcd.exists())
            self.assertEqual(p_vcd.read_text(encoding="utf-8"), vcd_txt)
            self.assertIn("$timescale 50ms $end", vcd_txt)
            self.assertIn("$scope module w17_vcd_demo $end", vcd_txt)
            self.assertIn("$var wire 1 ! CLK $end", vcd_txt)
            self.assertIn('$var wire 4 " SS $end', vcd_txt)
            self.assertIn("$enddefinitions $end", vcd_txt)
            self.assertIn("$dumpvars", vcd_txt)
            self.assertIn('#2\nb0101 "', vcd_txt)
            self.assertIn('#4\nb1111 "', vcd_txt)

            # ------------------------------------------------------------------
            # 9. Visualizer: `chunk_grid`, 5 Dedicated EDA Symbols, HTML Section 09 + Download `.vcd`
            # ------------------------------------------------------------------
            iso_cg = render_isometric_svg(straddle_c, chunk_grid=True)
            ET.fromstring(iso_cg)
            self.assertIn('class="chunk-grid"', iso_cg)
            self.assertIn('stroke-dasharray="4 3"', iso_cg)

            sv_cg = render_six_view_svg(straddle_c, chunk_grid=True)
            ET.fromstring(sv_cg)
            self.assertIn('class="chunk-grid"', sv_cg)
            self.assertIn("CHUNK GRID", sv_cg)

            eda_c = (
                CircuitBuilder("w17_eda_syms")
                .floor(0, 0, 6, 1, y=0)
                .copper_bulb(0, 1, 0, lit=True)
                .block(1, 1, 0, "sculk_sensor")
                .crafter(2, 1, 0, locked_slots=[0, 4])
                .lectern(3, 1, 0, signal=9)
                .end_portal_frame(4, 1, 0, facing="north", eye=True)
                .dust(5, 1, 0)
                .to_dict()
            )
            ws_svg = render_wiring_schematic_svg(eda_c)
            ET.fromstring(ws_svg)
            for sym_cls in (
                'class="sym-copper-bulb"',
                'class="sym-sculk-sensor"',
                'class="sym-crafter"',
                'class="sym-lectern"',
                'class="sym-end-portal-frame"',
            ):
                self.assertIn(sym_cls, ws_svg, f"Missing EDA symbol {sym_cls}")

            rep_w17 = render_html_report(
                xor_c,
                engine=self.engine,
                include_delay_matrix=True,
                include_footprint=True,
                ticks=12,
                versions="none",
            )
            self.assertNotIn("http://", rep_w17.lower())
            self.assertNotIn("https://", rep_w17.lower())
            self.assertFalse(any(ord(ch) >= 0x1F300 for ch in rep_w17))
            self.assertIn("09 // CHUNK FOOTPRINT &amp; REDSTONE NETLIST", rep_w17)
            self.assertIn('id="sec-footprint"', rep_w17)
            self.assertIn('id="btn-download-vcd"', rep_w17)
            self.assertIn("Download .vcd", rep_w17)
            self.assertIn('id="waveform-vcd-data"', rep_w17)
            self.assertIn("$timescale 50ms $end", rep_w17)

            # ------------------------------------------------------------------
            # 10. MCP Code-Mode (3 tools), 5 Wave 17 RPCs (stub + live auto-check) & CLI E2E
            # ------------------------------------------------------------------
            for cat_k in (
                "circuit.analyze_nets",
                "circuit.footprint",
                "circuit.align_to_chunk",
                "io.export_datapack",
                "timeline.export_vcd",
                "timeline.set_spawner_mob",
                "timeline.scrape_copper",
                "timeline.brush_armadillo",
                "timeline.reflect_fireball",
                "timeline.interact_piglin_trigger",
            ):
                self.assertIn(cat_k, _CATALOG_BY_NAME)

            mcp = RedstoneMcpServer(mode="code", engine=self.engine)
            try:
                tlist17 = mcp.handle_jsonrpc({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})
                self.assertEqual([t["name"] for t in tlist17["result"]["tools"]], ["search", "describe", "execute"])
                mcp.circuits["w17_net"] = net_c
                mcp.circuits["w17_straddle"] = straddle_c
                mcp.circuits["w17_xor"] = xor_c

                exec_res = mcp.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 2,
                        "method": "tools/call",
                        "params": {
                            "name": "execute",
                            "arguments": {
                                "code": (
                                    "n = rs.circuit.analyze_nets('w17_net')\n"
                                    "fp = rs.circuit.footprint('w17_straddle', world_seed=12345)\n"
                                    "result = {'dead': n['stats']['dead_wire_count'], 'span': fp['chunk_span']}\n"
                                )
                            },
                        },
                    }
                )
                self.assertFalse(exec_res["result"].get("isError"), exec_res)
                exec_payload = json.loads(exec_res["result"]["content"][0]["text"])
                self.assertEqual(exec_payload["result"], {"dead": 1, "span": [2, 2]})

                mnets = mcp._rs_api.circuit.analyze_nets("w17_net")
                self.assertEqual(mnets["stats"]["dead_wire_count"], 1)

                mfp = mcp._rs_api.circuit.footprint("w17_straddle", world_seed=12345)
                self.assertEqual(mfp["chunk_span"], [2, 2])

                malign = mcp._rs_api.circuit.align_to_chunk("w17_straddle", target_chunk=[0, 0], mode="we_offset", save_as="w17_aligned")
                self.assertEqual(malign["saved_as"], "w17_aligned")
                self.assertEqual(malign["footprint"]["crossing_count"], 0)

                p_mcp_dp = td_p / "mcp_pack.zip"
                mdp = mcp._rs_api.io.export_datapack("w17_xor", str(p_mcp_dp), namespace="mcpns")
                self.assertEqual(mdp["pack_format"], 61)
                self.assertIn("data/mcpns/function/build.mcfunction", mdp["files"])

                p_mcp_vcd = td_p / "mcp_xor.vcd"
                mvcd = mcp._rs_api.timeline.export_vcd(
                    "w17_xor",
                    output_path=str(p_mcp_vcd),
                    ticks=10,
                    actions=[{"gt": 0, "type": "set_input", "port": "A", "value": 1}],
                )
                self.assertTrue(p_mcp_vcd.exists())
                self.assertIn("$timescale 50ms $end", mvcd["vcd"])

                mdm = mcp._rs_api.verify.delay_matrix("w17_xor", settle_ticks=24, transition_matrix=True)
                self.assertEqual(mdm["transition_matrix"]["t_PLH"], 6)
            finally:
                mcp.close()

            # Stub verification for all 5 Wave 17 RPCs + extended timeline_equip_mob(frost_walker_level=2)
            rec17: List[Tuple[str, Any]] = []
            stub17 = RedstoneEngine()

            def _stub17_call(method: str, params: Any = None):
                rec17.append((method, params))
                return {"ok": True}

            stub17.call = _stub17_call  # type: ignore[method-assign]
            stub17.timeline_set_spawner_mob(9, (2, 1, 3), "blaze", delay=25)
            stub17.timeline_scrape_copper(9, (3, 1, 2))
            stub17.timeline_brush_armadillo(9, 14, brush_durability=60)
            stub17.timeline_reflect_fireball(9, 22, dir=(1.0, 0.0, -0.5))
            stub17.timeline_interact_piglin_trigger(9, (4, 1, 1), action="break_gold")
            stub17.timeline_equip_mob(9, 11, "diamond_boots", frost_walker_level=2)
            self.assertEqual(
                rec17,
                [
                    ("timeline_set_spawner_mob", {"timeline_id": 9, "pos": [2, 1, 3], "mob": "blaze", "delay": 25}),
                    ("timeline_scrape_copper", {"timeline_id": 9, "pos": [3, 1, 2]}),
                    ("timeline_brush_armadillo", {"timeline_id": 9, "entity_id": 14, "brush_durability": 60}),
                    ("timeline_reflect_fireball", {"timeline_id": 9, "entity_id": 22, "dir": [1.0, 0.0, -0.5]}),
                    ("timeline_interact_piglin_trigger", {"timeline_id": 9, "pos": [4, 1, 1], "action": "break_gold"}),
                    (
                        "timeline_equip_mob",
                        {"timeline_id": 9, "entity_id": 11, "item": "diamond_boots", "frost_walker_level": 2},
                    ),
                ],
            )

            # Live Wave 17 Rust binary auto-check (templates >= 97 + 5 Wave 17 RPCs) guarded cleanly until Rust rebuild
            tpl_names17 = [t["name"] for t in self.engine.list_templates()]
            if len(tpl_names17) >= 97:
                for idx_t in range(94, len(tpl_names17)):
                    tpl_17 = self.engine.get_template(tpl_names17[idx_t])
                    self.assertGreater(len(tpl_17.get("blocks") or []), 0)
                live17_c = (
                    CircuitBuilder("w17_live_rpc")
                    .floor(0, 0, 6, 3, y=0)
                    .spawner(1, 1, 1, mob="zombie", delay=20)
                    .block(2, 1, 1, "oxidized_copper")
                    .chest(4, 1, 1)
                    .armadillo((3.5, 1.0, 2.5))
                    .piglin((4.5, 1.0, 2.5))
                    .large_fireball((5.5, 2.0, 2.5), vel=(-0.5, 0.0, 0.0))
                    .to_dict()
                )
                tl17 = self.engine.timeline_open(live17_c, version="java_1_21_4")
                tid17 = int(tl17["timeline_id"])
                try:
                    self.assertIsInstance(self.engine.timeline_set_spawner_mob(tid17, (1, 1, 1), "blaze", delay=10), dict)
                    self.assertIsInstance(self.engine.timeline_scrape_copper(tid17, (2, 1, 1)), dict)
                    self.assertIsInstance(self.engine.timeline_interact_piglin_trigger(tid17, (4, 1, 1), action="open_container"), dict)
                    ents17 = (tl17.get("state") or {}).get("entities") or []
                    arms17 = [e for e in ents17 if e.get("mob") == "armadillo" and "id" in e]
                    if arms17:
                        self.assertIsInstance(
                            self.engine.timeline_brush_armadillo(tid17, int(arms17[0]["id"]), brush_durability=64),
                            dict,
                        )
                    fbs17 = [e for e in ents17 if e.get("type") in ("large_fireball", "fireball") and "id" in e]
                    if fbs17:
                        self.assertIsInstance(
                            self.engine.timeline_reflect_fireball(tid17, int(fbs17[0]["id"]), dir=(1.0, 0.0, 0.0)),
                            dict,
                        )
                finally:
                    self.engine.timeline_close(tid17)

            # CLI subprocess E2E checks
            env_cli = dict(_os.environ, PYTHONPATH=str(Path(__file__).resolve().parents[1]))
            p_cli_net_j = td_p / "cli_net.json"
            p_cli_str_j = td_p / "cli_straddle.json"
            p_cli_dot = td_p / "cli_nets.dot"
            p_cli_aligned = td_p / "cli_aligned.litematic"
            p_cli_dp = td_p / "cli_pack.zip"
            p_cli_dp_auto = td_p / "cli_auto_pack.zip"
            p_cli_vcd = td_p / "cli_xor.vcd"
            p_cli_an_j = td_p / "cli_an.json"
            p_cli_net_j.write_text(json.dumps(net_c), encoding="utf-8")
            p_cli_str_j.write_text(json.dumps(straddle_c), encoding="utf-8")
            p_cli_an_j.write_text(json.dumps(an_c), encoding="utf-8")

            # 1) `nets <target> --dot out.dot --json`
            res_n = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "nets", str(p_cli_net_j), "--dot", str(p_cli_dot), "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            nj = json.loads(res_n.stdout)
            self.assertEqual(nj["stats"]["dead_wire_count"], 1)
            self.assertTrue(p_cli_dot.exists())
            self.assertIn("digraph ", p_cli_dot.read_text(encoding="utf-8"))

            # 2) `footprint <target> --seed 12345 --align-out aligned.litematic --json`
            res_fp = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "footprint", str(p_cli_str_j),
                    "--seed", "12345", "--align-out", str(p_cli_aligned), "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            fpj = json.loads(res_fp.stdout)
            self.assertEqual(fpj["chunk_span"], [2, 2])
            self.assertEqual(fpj["aligned_footprint"]["crossing_count"], 0)
            self.assertTrue(p_cli_aligned.exists())

            # 3) `export-datapack` AND `export -o *.zip`
            res_dp = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "export-datapack", "xor_gate",
                    "-o", str(p_cli_dp), "--namespace", "clins", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            dpj = json.loads(res_dp.stdout)
            self.assertEqual(dpj["pack_format"], 61)
            self.assertIn("data/clins/function/build.mcfunction", dpj["files"])

            res_dpa = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "export", "xor_gate", "-o", str(p_cli_dp_auto), "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            dpaj = json.loads(res_dpa.stdout)
            self.assertEqual(dpaj["format"], "datapack")
            self.assertTrue(p_cli_dp_auto.exists())

            # 4) `waveform xor_gate --out-vcd out.vcd`
            res_wf = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "waveform", "xor_gate",
                    "--ticks", "12", "--out-vcd", str(p_cli_vcd), "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            wfj = json.loads(res_wf.stdout)
            self.assertTrue(p_cli_vcd.exists())
            self.assertGreater(wfj["vcd_bytes"], 50)
            self.assertIn("$timescale 50ms $end", p_cli_vcd.read_text(encoding="utf-8"))

            # 5) `delay-matrix --transitions` AND `--analog-levels`
            res_dmt = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "delay-matrix", "xor_gate",
                    "--settle", "24", "--transitions", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            dmtj = json.loads(res_dmt.stdout)
            self.assertEqual(dmtj["transition_matrix"]["total_transitions"], 8)
            self.assertEqual(dmtj["transition_matrix"]["t_PLH"], 6)

            res_dma = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "delay-matrix", str(p_cli_an_j),
                    "--settle", "12", "--analog-levels", "0,5,10,15", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            dmaj = json.loads(res_dma.stdout)
            self.assertEqual(dmaj["total_vectors"], 4)
            self.assertEqual([v["outputs"]["OUT"] for v in dmaj["vectors"]], [0, 5, 10, 15])

    def test_39_wave18_datapack_mca_vcd_static_checks_sessions_mcp_cli(self):
        """Wave 18 E2E: Datapack .zip round-trip, Java 1.21.4 .mca extractor, Wave 18 mobs/meta,
        VCD parser+diff, loop+push-chain DRC, Wave 16-18 DSL helpers, footprint+netlist SVGs,
        HTML report Sec 08/09, TimelineSession/JitSession, Code-Mode MCP parity+resources+CI gates+HTTP,
        CLI subcommands/fixes, and live Wave 18 engine auto-check."""
        import os as _os
        import struct as _struct
        import subprocess as _subproc
        import sys as _sys
        import threading as _threading
        import urllib.error as _urlerr
        import urllib.request as _urlreq
        import zipfile as _zipfile
        import zlib as _zlib

        import rsforge
        from rsforge import (
            CircuitBuilder,
            JitSession,
            RedstoneEngine,
            RedstoneMcpServer,
            TimelineSession,
            batch_test_files,
            check_piston_push_chains,
            detect_combinational_loops,
            diff_waveforms,
            export_circuit,
            export_datapack,
            export_litematic,
            export_mcfunction,
            export_sponge_schem,
            export_vcd,
            extract_region_mca,
            inspect_schematic,
            load_any_schematic,
            load_datapack,
            load_litematic,
            load_mcfunction,
            load_mcstructure,
            load_schem,
            load_structure_nbt,
            measure_propagation_matrix,
            parse_vcd,
            render_chunk_footprint_svg,
            render_html_report,
            render_netlist_svg,
            resolve_datapack_pack_format,
            save_mcstructure,
            save_structure_nbt,
        )
        from rsforge.mcp_server import start_http_server
        from rsforge.schematics import (
            NbtTag,
            TAG_BYTE,
            TAG_COMPOUND,
            TAG_DOUBLE,
            TAG_FLOAT,
            TAG_INT,
            TAG_INT_ARRAY,
            TAG_LIST,
            TAG_LONG_ARRAY,
            TAG_SHORT,
            write_nbt_bytes,
        )

        # Verify top-level __all__ exports
        for sym in (
            "TimelineSession",
            "JitSession",
            "parse_vcd",
            "diff_waveforms",
            "detect_combinational_loops",
            "check_piston_push_chains",
            "resolve_datapack_pack_format",
            "load_datapack",
            "extract_region_mca",
            "render_chunk_footprint_svg",
            "render_netlist_svg",
        ):
            self.assertIn(sym, rsforge.__all__)
            self.assertTrue(hasattr(rsforge, sym))

        def _build_mca_file(path: Path, chunks_by_local: Dict[Tuple[int, int], Dict[str, Any]]) -> None:
            """Write a valid Java 1.21.4 Anvil .mca region file with 4KiB sectors and zlib chunks."""
            locations = bytearray(4096)
            timestamps = bytearray(4096)
            body = bytearray()
            next_sector = 2
            for (lx, lz), chunk_root in chunks_by_local.items():
                raw_nbt = write_nbt_bytes("", chunk_root, compress=False)
                comp = _zlib.compress(raw_nbt)
                payload = _struct.pack(">IB", len(comp) + 1, 2) + comp
                sector_cnt = (len(payload) + 4095) // 4096
                padded = payload + b"\x00" * (sector_cnt * 4096 - len(payload))
                idx = (lx & 31) + (lz & 31) * 32
                loc_val = ((next_sector & 0xFFFFFF) << 8) | (sector_cnt & 0xFF)
                _struct.pack_into(">I", locations, idx * 4, loc_val)
                _struct.pack_into(">I", timestamps, idx * 4, 1700000000)
                body.extend(padded)
                next_sector += sector_cnt
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(bytes(locations) + bytes(timestamps) + bytes(body))

        def _pack_1_21_section_indices(indices_4096: List[int], bits: int = 4) -> List[int]:
            """Pack 4096 palette indices into Java 1.16-1.21.4 non-spanned signed 64-bit longs."""
            per_long = 64 // bits
            long_cnt = (4096 + per_long - 1) // per_long
            mask = (1 << bits) - 1
            out_longs: List[int] = []
            for li in range(long_cnt):
                val = 0
                base = li * per_long
                for j in range(per_long):
                    idx = base + j
                    if idx < 4096:
                        val |= (indices_4096[idx] & mask) << (j * bits)
                if val >= (1 << 63):
                    val -= 1 << 64
                out_longs.append(val)
            return out_longs

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)

            # ================================================================
            # W18-PY1: Datapack .zip round-trip, pack_format, load_tag, .mca, Wave 18 mobs/meta
            # ================================================================
            self.assertEqual(resolve_datapack_pack_format("1.21"), 48)
            self.assertEqual(resolve_datapack_pack_format("1.21.2"), 57)
            self.assertEqual(resolve_datapack_pack_format("1.21.4"), 61)
            self.assertEqual(resolve_datapack_pack_format("1.21.5"), 71)

            xor_c = self.engine.get_template("xor_gate")
            dp_1215 = td_p / "xor_1215.zip"
            dp_out_p = export_datapack(
                xor_c,
                dp_1215,
                namespace="w18pack",
                mc_version="1.21.5",
                load_tag=True,
                max_commands_per_file=3,
            )
            self.assertEqual(dp_out_p, dp_1215)
            with _zipfile.ZipFile(dp_1215, "r") as zf:
                names = set(zf.namelist())
                self.assertIn("pack.mcmeta", names)
                self.assertIn("data/minecraft/tags/function/load.json", names)
                self.assertIn("data/w18pack/structure/xor_gate.nbt", names)
                mcmeta = json.loads(zf.read("pack.mcmeta").decode("utf-8"))
                self.assertEqual(mcmeta["pack"]["pack_format"], 71)
                load_json = json.loads(zf.read("data/minecraft/tags/function/load.json").decode("utf-8"))
                self.assertEqual(load_json["values"], ["w18pack:build"])
                part_files = [n for n in names if n.startswith("data/w18pack/function/part_")]
                self.assertGreaterEqual(len(part_files), 2)

            dp_121 = td_p / "xor_121.zip"
            export_datapack(xor_c, dp_121, mc_version="1.21", load_tag=False)
            with _zipfile.ZipFile(dp_121, "r") as zf:
                self.assertEqual(json.loads(zf.read("pack.mcmeta").decode("utf-8"))["pack"]["pack_format"], 48)
                self.assertNotIn("data/minecraft/tags/function/load.json", zf.namelist())

            # Load datapack via structure NBT AND via concatenated mcfunction parts
            loaded_dp_nbt = load_datapack(dp_1215, prefer_structure=True)
            loaded_dp_fn = load_datapack(dp_1215, prefer_structure=False)
            self.assertEqual(len(loaded_dp_nbt["blocks"]), len(xor_c["blocks"]))
            self.assertEqual(len(loaded_dp_fn["blocks"]), len(xor_c["blocks"]))

            # load_any_schematic & inspect_schematic on .zip
            loaded_any_dp = load_any_schematic(dp_1215)
            self.assertEqual(len(loaded_any_dp["blocks"]), len(xor_c["blocks"]))
            insp_dp = inspect_schematic(dp_1215)
            self.assertEqual(insp_dp["format"], "datapack")
            self.assertEqual(insp_dp["block_count"], len(xor_c["blocks"]))

            # export_circuit parity for "datapack" and "vcd"
            ec_dp = td_p / "ec_pack.zip"
            export_circuit(xor_c, "datapack", ec_dp, mc_version="1.21.2", load_tag=True)
            with _zipfile.ZipFile(ec_dp, "r") as zf:
                self.assertEqual(json.loads(zf.read("pack.mcmeta").decode("utf-8"))["pack"]["pack_format"], 57)
                self.assertIn("data/minecraft/tags/function/load.json", zf.namelist())
            ec_vcd = td_p / "ec_xor.vcd"
            export_circuit(xor_c, "vcd", ec_vcd, engine=self.engine, ticks=10)
            self.assertTrue(ec_vcd.exists())
            self.assertIn("$timescale", ec_vcd.read_text(encoding="utf-8"))
            wf_xor = parse_vcd(ec_vcd)

            # Synthetic Java 1.21.4 Anvil .mca region + entities extraction
            world_dir = td_p / "test_world"
            palette = [
                {"Name": "minecraft:air"},
                {"Name": "minecraft:stone"},
                {"Name": "minecraft:redstone_wire", "Properties": {"power": "0"}},
                {
                    "Name": "minecraft:repeater",
                    "Properties": {"delay": "3", "facing": "west", "locked": "false", "powered": "false"},
                },
                {"Name": "minecraft:chest", "Properties": {"facing": "north", "type": "single"}},
            ]
            sec_indices = [0] * 4096
            for sx in range(5):
                for sz in range(5):
                    sec_indices[(0 << 8) | (sz << 4) | sx] = 1  # stone floor at y=0
            sec_indices[(1 << 8) | (2 << 4) | 0] = 2  # redstone_wire at (0,1,2)
            sec_indices[(1 << 8) | (2 << 4) | 1] = 3  # repeater at (1,1,2), facing=west -> outputs east, delay=3
            sec_indices[(1 << 8) | (2 << 4) | 2] = 4  # chest at (2,1,2)
            packed_data = _pack_1_21_section_indices(sec_indices, bits=4)
            region_chunk = {
                "DataVersion": NbtTag(TAG_INT, 4189),
                "xPos": NbtTag(TAG_INT, 0),
                "zPos": NbtTag(TAG_INT, 0),
                "yPos": NbtTag(TAG_INT, -4),
                "sections": NbtTag(
                    TAG_LIST,
                    (
                        TAG_COMPOUND,
                        [
                            {
                                "Y": NbtTag(TAG_BYTE, 0),
                                "block_states": {
                                    "palette": NbtTag(TAG_LIST, (TAG_COMPOUND, palette)),
                                    "data": NbtTag(TAG_LONG_ARRAY, packed_data),
                                },
                            }
                        ],
                    ),
                ),
                "block_entities": NbtTag(
                    TAG_LIST,
                    (
                        TAG_COMPOUND,
                        [
                            {
                                "id": "minecraft:chest",
                                "x": NbtTag(TAG_INT, 2),
                                "y": NbtTag(TAG_INT, 1),
                                "z": NbtTag(TAG_INT, 2),
                                "Items": NbtTag(
                                    TAG_LIST,
                                    (
                                        TAG_COMPOUND,
                                        [
                                            {
                                                "Slot": NbtTag(TAG_BYTE, 0),
                                                "id": "minecraft:redstone",
                                                "count": NbtTag(TAG_INT, 16),
                                            }
                                        ],
                                    ),
                                ),
                            }
                        ],
                    ),
                ),
            }
            entities_chunk = {
                "DataVersion": NbtTag(TAG_INT, 4189),
                "Position": NbtTag(TAG_INT_ARRAY, [0, 0]),
                "Entities": NbtTag(
                    TAG_LIST,
                    (
                        TAG_COMPOUND,
                        [
                            {
                                "id": "minecraft:dolphin",
                                "Pos": NbtTag(TAG_LIST, (TAG_DOUBLE, [1.5, 1.0, 3.5])),
                                "Motion": NbtTag(TAG_LIST, (TAG_DOUBLE, [0.0, 0.0, 0.0])),
                                "Rotation": NbtTag(TAG_LIST, (TAG_FLOAT, [0.0, 0.0])),
                                "Air": NbtTag(TAG_SHORT, 180),
                            },
                            {
                                "id": "minecraft:strider",
                                "Pos": NbtTag(TAG_LIST, (TAG_DOUBLE, [3.5, 1.0, 3.5])),
                                "Motion": NbtTag(TAG_LIST, (TAG_DOUBLE, [0.0, 0.0, 0.0])),
                                "Rotation": NbtTag(TAG_LIST, (TAG_FLOAT, [0.0, 0.0])),
                                "Shivering": NbtTag(TAG_BYTE, 1),
                            },
                            {
                                "id": "minecraft:squid",
                                "Pos": NbtTag(TAG_LIST, (TAG_DOUBLE, [12.5, 1.0, 12.5])),  # out of bounds!
                                "Motion": NbtTag(TAG_LIST, (TAG_DOUBLE, [0.0, 0.0, 0.0])),
                                "Rotation": NbtTag(TAG_LIST, (TAG_FLOAT, [0.0, 0.0])),
                            },
                        ],
                    ),
                ),
            }
            _build_mca_file(world_dir / "region" / "r.0.0.mca", {(0, 0): region_chunk})
            _build_mca_file(world_dir / "entities" / "r.0.0.mca", {(0, 0): entities_chunk})

            extracted = extract_region_mca(world_dir, (0, 0, 0, 4, 3, 4), include_entities=True)
            ext_by_pos = {tuple(b["pos"]): b for b in extracted["blocks"]}
            self.assertEqual(len(extracted["blocks"]), 25 + 3)
            self.assertEqual(ext_by_pos[(0, 1, 2)]["type"], "dust")
            self.assertEqual(ext_by_pos[(1, 1, 2)]["type"], "repeater")
            self.assertEqual(ext_by_pos[(1, 1, 2)]["delay"], 3)
            self.assertEqual(ext_by_pos[(1, 1, 2)]["facing"], "east")
            self.assertEqual(ext_by_pos[(2, 1, 2)]["type"], "container")
            self.assertEqual(ext_by_pos[(2, 1, 2)].get("kind"), "chest")
            inv_by_pos = {tuple(iv["pos"]): iv for iv in extracted.get("inventories") or []}
            self.assertIn((2, 1, 2), inv_by_pos)
            chest_inv = inv_by_pos[(2, 1, 2)]
            self.assertGreater(len(chest_inv.get("slots") or []), 0)
            self.assertEqual(chest_inv["slots"][0]["item"], "redstone")
            self.assertEqual(chest_inv["slots"][0]["count"], 16)
            ext_mobs = {e.get("mob"): e for e in extracted.get("entities") or []}
            self.assertEqual(set(ext_mobs.keys()), {"dolphin", "strider"})
            self.assertTrue(ext_mobs["strider"].get("strider_shivering"))
            self.assertEqual(ext_mobs["dolphin"].get("air_lost"), 120)

            # Direct region/ directory extraction with normalize_origin=False
            extracted_raw = extract_region_mca(
                world_dir / "region", (1, 1, 2, 2, 1, 2), include_entities=False, normalize_origin=False
            )
            self.assertEqual({tuple(b["pos"]) for b in extracted_raw["blocks"]}, {(1, 1, 2), (2, 1, 2)})

            # Wave 18 mobs, shulker_bullet, and all 10 Wave 18 entity metadata fields round-trip across 5 formats
            w18_ent_c = (
                CircuitBuilder("w18_entities_rt")
                .floor(0, 0, 8, 4, y=0)
                .add_mob("cave_spider", (1.5, 1.0, 1.5), levitation_ticks=60, fire_resistance_ticks=140)
                .add_mob("dolphin", (2.5, 1.0, 1.5), air_lost=120, dolphins_grace_ticks=80, water_breathing_ticks=200)
                .add_mob("strider", (3.5, 1.0, 1.5), strider_shivering=True)
                .add_mob("sniffer", (4.5, 1.0, 1.5))
                .add_mob("squid", (5.5, 1.0, 1.5))
                .add_mob("glow_squid", (6.5, 1.0, 1.5))
                .add_mob("shulker", (1.5, 1.0, 2.5), shulker_peek=50)
                .add_mob("enderman", (2.5, 1.0, 2.5), enderman_held_block="redstone_block")
                .add_mob("zombified_piglin", (3.5, 1.0, 2.5), zombified_piglin_anger=450)
                .shulker_bullet((4.5, 2.0, 2.5), vel=(0.2, 0.0, 0.0))
                .add_entity("primed_tnt", (5.5, 1.0, 2.5), fuse=40, underwater_tnt=True)
                .to_dict()
            )
            p_lit = td_p / "w18.litematic"
            p_sch = td_p / "w18.schem"
            p_nbt = td_p / "w18.nbt"
            p_mcs = td_p / "w18.mcstructure"
            p_mcf = td_p / "w18.mcfunction"
            export_litematic(w18_ent_c, p_lit)
            export_sponge_schem(w18_ent_c, p_sch, version=3)
            save_structure_nbt(w18_ent_c, p_nbt)
            save_mcstructure(w18_ent_c, p_mcs)
            p_mcf.write_text(export_mcfunction(w18_ent_c, include_nbt=True), encoding="utf-8")

            for fmt_label, rt_c in (
                ("litematic", load_litematic(p_lit)),
                ("schem_v3", load_schem(p_sch)),
                ("structure_nbt", load_structure_nbt(p_nbt)),
                ("mcstructure", load_mcstructure(p_mcs)),
                ("mcfunction", load_mcfunction(p_mcf)),
            ):
                ents = rt_c.get("entities") or []
                mobs_by_kind = {e.get("mob"): e for e in ents if e.get("type") == "mob"}
                for expected_mob in ("cave_spider", "dolphin", "strider", "sniffer", "squid", "glow_squid", "shulker", "enderman", "zombified_piglin"):
                    self.assertIn(expected_mob, mobs_by_kind, f"Missing mob {expected_mob} in {fmt_label}")
                self.assertTrue(
                    any(e.get("type") == "shulker_bullet" for e in ents),
                    f"Missing shulker_bullet in {fmt_label}",
                )
                self.assertEqual(mobs_by_kind["shulker"].get("shulker_peek"), 50, f"shulker_peek in {fmt_label}")
                self.assertTrue(mobs_by_kind["strider"].get("strider_shivering"), f"strider_shivering in {fmt_label}")
                self.assertEqual(
                    mobs_by_kind["enderman"].get("enderman_held_block"),
                    "redstone_block",
                    f"enderman_held_block in {fmt_label}",
                )
                self.assertEqual(
                    mobs_by_kind["zombified_piglin"].get("zombified_piglin_anger"),
                    450,
                    f"zombified_piglin_anger in {fmt_label}",
                )
                self.assertEqual(mobs_by_kind["dolphin"].get("air_lost"), 120, f"air_lost in {fmt_label}")
                self.assertEqual(
                    mobs_by_kind["dolphin"].get("dolphins_grace_ticks"),
                    80,
                    f"dolphins_grace_ticks in {fmt_label}",
                )
                self.assertEqual(
                    mobs_by_kind["dolphin"].get("water_breathing_ticks"),
                    200,
                    f"water_breathing_ticks in {fmt_label}",
                )
                self.assertEqual(
                    mobs_by_kind["cave_spider"].get("levitation_ticks"),
                    60,
                    f"levitation_ticks in {fmt_label}",
                )
                self.assertEqual(
                    mobs_by_kind["cave_spider"].get("fire_resistance_ticks"),
                    140,
                    f"fire_resistance_ticks in {fmt_label}",
                )
                tnts = [e for e in ents if e.get("type") == "primed_tnt"]
                self.assertTrue(tnts and tnts[0].get("underwater_tnt"), f"underwater_tnt in {fmt_label}")

            # ================================================================
            # W18-PY2: parse_vcd, diff_waveforms, loop & push-chain DRC, Wave 16-18 DSL helpers
            # ================================================================
            vcd_text = export_vcd(wf_xor, timescale="50ms")
            vcd_path = td_p / "golden_xor.vcd"
            vcd_path.write_text(vcd_text, encoding="utf-8")
            parsed_str = parse_vcd(vcd_text)
            parsed_file = parse_vcd(vcd_path)
            self.assertEqual(parsed_str["timescale"], "50ms")
            self.assertEqual(parsed_str["channels"], parsed_file["channels"])
            self.assertGreater(parsed_str["ticks"], 1)
            self.assertIsInstance(parsed_str["analog_channels"], list)
            self.assertIsInstance(parsed_str["transitions"], list)

            diff_eq = diff_waveforms(parsed_str, wf_xor)
            self.assertTrue(diff_eq["match"])
            self.assertEqual(diff_eq["mismatch_count"], 0)
            self.assertIsNone(diff_eq["first_mismatch"])

            # Shifted waveform: fails tolerance_gt=0, passes tolerance_gt=1
            wf_a = {"channels": {"OUT": [0, 0, 1, 1, 0, 0]}}
            wf_shift = {"channels": {"OUT": [0, 0, 0, 1, 1, 0]}}
            d0 = diff_waveforms(wf_a, wf_shift, tolerance_gt=0)
            d1 = diff_waveforms(wf_a, wf_shift, tolerance_gt=1)
            self.assertFalse(d0["match"])
            self.assertGreaterEqual(d0["mismatch_count"], 1)
            self.assertIsNotNone(d0["first_mismatch"])
            self.assertTrue(d1["match"])

            # detect_combinational_loops: acyclic vs repeater ring vs comparator clock vs observer clock
            acyclic_c = (
                CircuitBuilder("acyclic")
                .floor(0, 0, 5, 2, y=0)
                .lever(0, 1, 1)
                .dust(1, 1, 1)
                .repeater(2, 1, 1, facing="east", delay=1)
                .dust(3, 1, 1)
                .lamp(4, 1, 1)
                .to_dict()
            )
            self.assertFalse(detect_combinational_loops(acyclic_c)["has_loops"])

            rep_ring = (
                CircuitBuilder("rep_ring")
                .floor(0, 0, 4, 4, y=0)
                .repeater(1, 1, 1, facing="east", delay=1)
                .dust(2, 1, 1)
                .repeater(2, 1, 2, facing="south", delay=1)
                .dust(2, 1, 3)
                .repeater(1, 1, 3, facing="west", delay=1)
                .dust(0, 1, 3)
                .repeater(0, 1, 2, facing="north", delay=1)
                .dust(0, 1, 1)
                .to_dict()
            )
            res_ring = detect_combinational_loops(rep_ring)
            self.assertTrue(res_ring["has_loops"])
            self.assertGreaterEqual(res_ring["min_period_gt"], 8)

            comp_clk = (
                CircuitBuilder("comp_clk")
                .floor(0, 0, 4, 4, y=0)
                .lever(0, 1, 1, powered=True)
                .comparator(1, 1, 1, facing="east", mode="subtract")
                .dust(2, 1, 1)
                .dust(2, 1, 2)
                .dust(1, 1, 2)
                .to_dict()
            )
            res_comp_clk = detect_combinational_loops(comp_clk)
            self.assertTrue(res_comp_clk["has_loops"])
            self.assertGreaterEqual(res_comp_clk["min_period_gt"], 2)

            obs_clk = (
                CircuitBuilder("obs_clk")
                .observer(1, 1, 1, facing="west")
                .observer(2, 1, 1, facing="east")
                .to_dict()
            )
            res_obs_clk = detect_combinational_loops(obs_clk)
            self.assertTrue(res_obs_clk["has_loops"])
            self.assertGreaterEqual(res_obs_clk["min_period_gt"], 4)

            # check_piston_push_chains: OK vs >12 push limit vs immovable obsidian jam
            ok_push = (
                CircuitBuilder("ok_push")
                .piston(0, 1, 0, facing="east")
                .block(1, 1, 0, "slime_block")
                .block(2, 1, 0, "stone")
                .block(1, 2, 0, "stone")
                .to_dict()
            )
            pc_ok = check_piston_push_chains(ok_push)
            self.assertTrue(pc_ok["ok"])
            self.assertEqual(pc_ok["violation_count"], 0)

            over_push_b = CircuitBuilder("over_push").piston(0, 1, 0, facing="east")
            for px in range(1, 14):
                over_push_b.block(px, 1, 0, "stone")
            pc_over = check_piston_push_chains(over_push_b.to_dict())
            self.assertFalse(pc_over["ok"])
            self.assertEqual(pc_over["violation_count"], 1)
            self.assertEqual(pc_over["violations"][0]["code"], "push_limit_exceeded")
            self.assertEqual(pc_over["violations"][0]["push_count"], 13)

            jam_push = (
                CircuitBuilder("jam_push")
                .piston(0, 1, 0, facing="east")
                .block(1, 1, 0, "slime_block")
                .block(1, 2, 0, "obsidian")
                .to_dict()
            )
            pc_jam = check_piston_push_chains(jam_push)
            self.assertFalse(pc_jam["ok"])
            self.assertEqual(pc_jam["violations"][0]["code"], "immovable_block")

            # Wave 16-18 fluent CircuitBuilder helpers
            fluent_c = (
                CircuitBuilder("w18_fluent")
                .jukebox(0, 1, 0, record="pigstep")
                .spawner(1, 1, 0, mob="cave_spider", delay=40)
                .campfire(2, 1, 0, lit=True, signal_fire=True, soul=False, cooking_slots=[{"item": "beef", "time": 100}])
                .end_portal_frame(3, 1, 0, facing="east", eye=True)
                .respawn_anchor(4, 1, 0, charges=3)
                .decorated_pot(5, 1, 0, sherds=["angler", "burn", "danger", "skull"], item="diamond")
                .crafter(6, 1, 0, orientation="east_up", disabled_slots=[0, 4, 8])
                .add_mob("dolphin", (1.5, 2.0, 1.5), air_lost=50)
                .to_dict()
            )
            fl_by_pos = {tuple(b["pos"]): b for b in fluent_c["blocks"]}
            fl_invs = {tuple(iv["pos"]): iv for iv in fluent_c.get("inventories") or []}
            self.assertEqual(fl_by_pos[(0, 1, 0)]["type"], "jukebox")
            self.assertEqual(fl_by_pos[(0, 1, 0)]["props"]["record"], "music_disc_pigstep")
            self.assertEqual(fl_by_pos[(1, 1, 0)]["type"], "spawner")
            self.assertEqual(fl_by_pos[(1, 1, 0)]["spawn_mob"], "cave_spider")
            self.assertEqual(fl_by_pos[(1, 1, 0)]["delay"], 40)
            self.assertEqual(fl_by_pos[(2, 1, 0)]["type"], "campfire")
            self.assertEqual(fl_by_pos[(2, 1, 0)]["props"]["signal_fire"], "true")
            self.assertEqual(fl_invs[(2, 1, 0)]["slots"][0]["item"], "beef")
            self.assertEqual(fl_by_pos[(3, 1, 0)]["type"], "end_portal_frame")
            self.assertEqual(fl_by_pos[(3, 1, 0)]["props"]["eye"], "true")
            self.assertEqual(fl_by_pos[(4, 1, 0)]["type"], "respawn_anchor")
            self.assertEqual(fl_by_pos[(4, 1, 0)]["props"]["charges"], "3")
            self.assertEqual(fl_by_pos[(5, 1, 0)]["type"], "decorated_pot")
            self.assertEqual(fl_by_pos[(5, 1, 0)]["item"]["item"], "diamond")
            self.assertEqual(fl_by_pos[(6, 1, 0)]["type"], "container")
            self.assertEqual(fl_by_pos[(6, 1, 0)]["kind"], "crafter")
            self.assertEqual(fl_by_pos[(6, 1, 0)]["props"]["orientation"], "east_up")
            self.assertEqual(fl_by_pos[(6, 1, 0)]["disabled_slots"], [0, 4, 8])
            self.assertEqual(fl_invs[(6, 1, 0)]["locked_slots"], (1 << 0) | (1 << 4) | (1 << 8))
            self.assertEqual(fluent_c["entities"][0]["mob"], "dolphin")

            # ================================================================
            # W18-PY3: Chunk-Footprint & Redstone-Netlist SVGs + HTML Report Sec 08/09
            # ================================================================
            straddle_c = (
                CircuitBuilder("w18_straddle")
                .floor(14, 14, 18, 18, y=0)
                .lever(14, 1, 15, powered=True)
                .dust(15, 1, 15)
                .dust(16, 1, 15)
                .dust(17, 1, 15)
                .lamp(18, 1, 15)
                .to_dict()
            )
            dead_wire_b = CircuitBuilder("w18_dead_wire").floor(0, 0, 20, 2, y=0).lever(0, 1, 1, powered=True)
            for dx in range(1, 18):
                dead_wire_b.dust(dx, 1, 1)
            dead_wire_b.lamp(18, 1, 1)
            dead_wire_c = dead_wire_b.to_dict()

            fp_svg = render_chunk_footprint_svg(straddle_c, world_seed=12345)
            net_svg = render_netlist_svg(dead_wire_c)
            for svg_txt in (fp_svg, net_svg):
                self.assertIn("<svg", svg_txt)
                self.assertIn("#0d0f14", svg_txt)
                self.assertIn("#38bdf8", svg_txt)
                self.assertTrue(all(ord(ch) < 0x1F300 for ch in svg_txt))
            self.assertIn("Border Crossing", fp_svg)
            self.assertIn("fp_slime_hatch", fp_svg)
            self.assertIn("cross-mark", fp_svg)
            self.assertIn("DEAD", net_svg)

            dm_xor = measure_propagation_matrix(self.engine, xor_c, settle_ticks=24, transition_matrix=True)
            html_rep = render_html_report(xor_c, delay_matrix=dm_xor)
            self.assertIn("svg-chunk-footprint", html_rep)
            self.assertIn("svg-netlist", html_rep)
            self.assertIn("t_PLH", html_rep)
            self.assertIn("t_PHL", html_rep)
            self.assertIn("Hamming-1", html_rep)
            self.assertTrue(all(ord(ch) < 0x1F300 for ch in html_rep))

            # ================================================================
            # W18-PY4: TimelineSession, JitSession, verify_golden_vcd, 5 Wave 18 RPCs
            # ================================================================
            with self.engine.open_timeline(xor_c) as tl_sess:
                self.assertIsInstance(tl_sess, TimelineSession)
                self.assertTrue(tl_sess.is_open)
                self.assertFalse(tl_sess.closed)
                st_step = tl_sess.step(4)
                self.assertEqual(int(st_step.get("gt", st_step.get("tick", -1))), 4)
            self.assertTrue(tl_sess.closed)
            self.assertFalse(tl_sess.is_open)

            # Verify TimelineSession closes reliably even when exception is raised
            tl_err_ref = None
            with self.assertRaises(RuntimeError):
                with self.engine.open_timeline(xor_c) as tl_err:
                    tl_err_ref = tl_err
                    raise RuntimeError("forced_exit_test")
            self.assertIsNotNone(tl_err_ref)
            self.assertTrue(tl_err_ref.closed)

            with self.engine.open_jit(xor_c) as jit_sess:
                self.assertIsInstance(jit_sess, JitSession)
                self.assertTrue(jit_sess.is_open)
                self.assertFalse(jit_sess.closed)
                self.assertIsInstance(jit_sess.jit_id, int)
                jit_sess.set_input("A", 1)
                jit_sess.set_input("B", 0)
                jit_res = jit_sess.step(12)
                self.assertEqual(int((jit_res.get("outputs") or {}).get("Y", 0)), 1)
            self.assertTrue(jit_sess.closed)
            self.assertFalse(jit_sess.is_open)

            # verify_golden_vcd: pass on golden VCD, fail on tampered VCD
            gv_ok = self.engine.verify_golden_vcd(xor_c, vcd_path)
            self.assertTrue(gv_ok["match"])
            self.assertEqual(gv_ok["mismatch_count"], 0)
            tampered_vcd = td_p / "tampered_xor.vcd"
            # Invert all 0/1 transitions in the VCD body after $enddefinitions $end
            hdr_part, body_part = vcd_text.split("$enddefinitions $end", 1)
            tampered_lines = []
            for ln in body_part.splitlines():
                if ln.startswith("0"):
                    tampered_lines.append("1" + ln[1:])
                elif ln.startswith("1"):
                    tampered_lines.append("0" + ln[1:])
                else:
                    tampered_lines.append(ln)
            tampered_vcd.write_text(hdr_part + "$enddefinitions $end" + "\n".join(tampered_lines) + "\n", encoding="utf-8")
            gv_bad = self.engine.verify_golden_vcd(xor_c, tampered_vcd)
            self.assertFalse(gv_bad["match"])
            self.assertGreater(gv_bad["mismatch_count"], 0)

            # Stub verification for all 5 Wave 18 RPCs
            rec18: List[Tuple[str, Any]] = []
            stub18 = RedstoneEngine()

            def _stub18_call(method: str, params: Any = None):
                rec18.append((method, params))
                return {"ok": True}

            stub18.call = _stub18_call  # type: ignore[method-assign]
            stub18.timeline_provoke_zombified_piglins(12, entity_id=7, pos=(1, 1, 2), anger_ticks=650)
            stub18.timeline_eat_cake(12, (2, 1, 2))
            stub18.timeline_set_shulker_peek(12, 9, 45)
            stub18.timeline_enderman_block(12, 11, action="pickup", pos=(3, 1, 2))
            stub18.timeline_compost_item(12, (4, 1, 2), "wheat")
            self.assertEqual(
                rec18,
                [
                    (
                        "timeline_provoke_zombified_piglins",
                        {"timeline_id": 12, "entity_id": 7, "pos": [1, 1, 2], "anger_ticks": 650},
                    ),
                    ("timeline_eat_cake", {"timeline_id": 12, "pos": [2, 1, 2]}),
                    ("timeline_set_shulker_peek", {"timeline_id": 12, "entity_id": 9, "peek": 45}),
                    (
                        "timeline_enderman_block",
                        {"timeline_id": 12, "entity_id": 11, "action": "pickup", "pos": [3, 1, 2]},
                    ),
                    ("timeline_compost_item", {"timeline_id": 12, "pos": [4, 1, 2], "item": "wheat"}),
                ],
            )

            # ================================================================
            # W18-PY5: Code-Mode MCP parity, read-only resources, batch CI gates, HTTP OPTIONS/DELETE
            # ================================================================
            mcp = RedstoneMcpServer(mode="code", engine=self.engine)
            # Search & describe Wave 18 APIs
            for q in ("detect_combinational_loops", "check_piston_push_chains", "extract_region_mca", "chunk_footprint_svg", "netlist_svg", "provoke_zombified_piglins"):
                sres = mcp._tool_search(query=q)
                self.assertGreaterEqual(sres["count"], 1, f"Search failed for {q}")
            desc_exp = mcp._tool_describe("io.export")
            self.assertIn("datapack", desc_exp["summary"].lower())
            self.assertIn("vcd", desc_exp["summary"].lower())

            # Code-Mode execution: io.export datapack & vcd + analysis helpers + verify.golden_vcd
            mcp_dp_out = td_p / "mcp_pack.zip"
            mcp_vcd_out = td_p / "mcp_xor.vcd"
            exec_payload, _exec_raw = mcp._tool_execute(
                f"""
cid = "xor_w18"
rs.store[cid] = rs.templates.get("xor_gate")
exp_dp = rs.io.export(cid, "datapack", {str(mcp_dp_out)!r}, mc_version="1.21.5", load_tag=True)
exp_vcd = rs.io.export(cid, "vcd", {str(mcp_vcd_out)!r}, ticks=10)
parsed = rs.io.parse_vcd({str(mcp_vcd_out)!r})
gv = rs.verify.golden_vcd(cid, {str(mcp_vcd_out)!r})
loops = rs.circuit.detect_combinational_loops({rep_ring!r})
chains = rs.circuit.check_piston_push_chains({over_push_b.to_dict()!r})
ext = rs.io.extract_region_mca({str(world_dir)!r}, [0, 0, 0, 4, 3, 4])
fp_s = rs.viz.chunk_footprint_svg(cid)
net_s = rs.viz.netlist_svg(cid)
result = {{
    "cid": cid,
    "dp_pack_format": exp_dp["pack_format"],
    "vcd_bytes": exp_vcd["bytes"],
    "parsed_ticks": parsed["ticks"],
    "gv_match": gv["match"],
    "has_loops": loops["has_loops"],
    "push_ok": chains["ok"],
    "ext_blocks": len(ext["blocks"]),
    "fp_svg": "<svg" in fp_s["svg"],
    "net_svg": "<svg" in net_s["svg"],
}}
"""
            )
            self.assertTrue(exec_payload["ok"], f"Code-Mode execute failed: {exec_payload}")
            ev = exec_payload["result"]
            cid_xor = ev["cid"]
            self.assertEqual(ev["dp_pack_format"], 71)
            self.assertGreater(ev["vcd_bytes"], 50)
            self.assertGreater(ev["parsed_ticks"], 1)
            self.assertTrue(ev["gv_match"])
            self.assertTrue(ev["has_loops"])
            self.assertFalse(ev["push_ok"])
            self.assertEqual(ev["ext_blocks"], 28)
            self.assertTrue(ev["fp_svg"])
            self.assertTrue(ev["net_svg"])

            # Read-only MCP analysis resource templates & reads
            tpl_resp = mcp.handle_jsonrpc({"jsonrpc": "2.0", "id": 101, "method": "resources/templates/list", "params": {}})
            tpl_uris = [t["uriTemplate"] for t in tpl_resp["result"]["resourceTemplates"]]
            for expected_uri in (
                "rsenginemc://analysis/{circuit_id}/nets",
                "rsenginemc://analysis/{circuit_id}/nets.svg",
                "rsenginemc://analysis/{circuit_id}/footprint",
                "rsenginemc://analysis/{circuit_id}/footprint.svg",
                "rsenginemc://analysis/{circuit_id}/bom",
            ):
                self.assertIn(expected_uri, tpl_uris)

            for suffix, expect_mime in (
                ("nets", "application/json"),
                ("footprint", "application/json"),
                ("bom", "application/json"),
                ("nets.svg", "image/svg+xml"),
                ("footprint.svg", "image/svg+xml"),
            ):
                rr = mcp.handle_jsonrpc(
                    {
                        "jsonrpc": "2.0",
                        "id": 102,
                        "method": "resources/read",
                        "params": {"uri": f"rsenginemc://analysis/{cid_xor}/{suffix}"},
                    }
                )
                content0 = rr["result"]["contents"][0]
                self.assertEqual(content0["mimeType"], expect_mime)
                if expect_mime == "application/json":
                    self.assertIsInstance(json.loads(content0["text"]), dict)
                else:
                    self.assertIn("<svg", content0["text"])

            # Batch CI VCD & DRC gates (golden_vcd, max_dead_wires, max_chunk_crossings)
            ci_pass_dir = td_p / "ci_pass"
            ci_fail_dir = td_p / "ci_fail"
            ci_pass_dir.mkdir()
            ci_fail_dir.mkdir()
            (ci_pass_dir / "xor_ok.json").write_text(json.dumps(xor_c), encoding="utf-8")
            (ci_pass_dir / "xor_ok.golden.vcd").write_text(vcd_text, encoding="utf-8")
            (ci_pass_dir / "xor_ok.trials.json").write_text(
                json.dumps({"golden_vcd": "xor_ok.golden.vcd", "max_dead_wires": 0, "max_chunk_crossings": 0}),
                encoding="utf-8",
            )
            bp_ok = batch_test_files(ci_pass_dir, engine=self.engine)
            self.assertTrue(bp_ok["passed"], f"Expected batch CI pass, got: {bp_ok}")
            self.assertEqual(bp_ok["failed_count"], 0, f"Expected batch CI pass, got: {bp_ok}")
            self.assertEqual(bp_ok["passed_count"], 1)

            (ci_fail_dir / "bad_wire.json").write_text(json.dumps(dead_wire_c), encoding="utf-8")
            (ci_fail_dir / "bad_wire.trials.json").write_text(json.dumps({"max_dead_wires": 0}), encoding="utf-8")
            (ci_fail_dir / "bad_cross.json").write_text(json.dumps(straddle_c), encoding="utf-8")
            (ci_fail_dir / "bad_cross.trials.json").write_text(json.dumps({"max_chunk_crossings": 0}), encoding="utf-8")
            (ci_fail_dir / "bad_vcd.json").write_text(json.dumps(xor_c), encoding="utf-8")
            (ci_fail_dir / "bad_vcd.bad.vcd").write_text(tampered_vcd.read_text(encoding="utf-8"), encoding="utf-8")
            (ci_fail_dir / "bad_vcd.trials.json").write_text(json.dumps({"golden_vcd": "bad_vcd.bad.vcd"}), encoding="utf-8")
            bp_fail = batch_test_files(ci_fail_dir, engine=self.engine)
            self.assertFalse(bp_fail["passed"])
            self.assertEqual(bp_fail["failed_count"], 3, f"Expected 3 batch CI gate failures, got: {bp_fail}")

            # Loopback HTTP MCP server: OPTIONS CORS + non-loopback 403 + DELETE /mcp handle cleanup
            httpd, http_mcp = start_http_server(host="127.0.0.1", port=0, mode="code")
            http_port = httpd.server_address[1]
            t_srv = _threading.Thread(target=httpd.serve_forever, daemon=True)
            t_srv.start()
            try:
                base_url = f"http://127.0.0.1:{http_port}/mcp"
                # 1) OPTIONS with loopback Origin -> 204 + CORS headers
                req_opt = _urlreq.Request(base_url, method="OPTIONS", headers={"Origin": "http://localhost:5173"})
                with _urlreq.urlopen(req_opt, timeout=5) as resp_opt:
                    self.assertEqual(resp_opt.status, 204)
                    self.assertEqual(resp_opt.headers.get("Access-Control-Allow-Origin"), "http://localhost:5173")
                    self.assertIn("DELETE", resp_opt.headers.get("Access-Control-Allow-Methods", ""))

                # 2) OPTIONS with non-loopback Origin -> 403 without ACAO
                req_evil = _urlreq.Request(base_url, method="OPTIONS", headers={"Origin": "https://evil.example.com"})
                with self.assertRaises(_urlerr.HTTPError) as cm_evil:
                    _urlreq.urlopen(req_evil, timeout=5)
                try:
                    self.assertEqual(cm_evil.exception.code, 403)
                    self.assertIsNone(cm_evil.exception.headers.get("Access-Control-Allow-Origin"))
                finally:
                    cm_evil.exception.close()

                # 3) Open a timeline handle via POST /mcp without closing, verify DELETE /mcp cleans it up!
                rpc_open = json.dumps(
                    {
                        "jsonrpc": "2.0",
                        "id": 201,
                        "method": "tools/call",
                        "params": {
                            "name": "execute",
                            "arguments": {
                                "code": "c = rs.templates.get('xor_gate'); result = rs.timeline.open(c)['timeline_id']"
                            },
                        },
                    }
                ).encode("utf-8")
                req_post = _urlreq.Request(
                    base_url,
                    data=rpc_open,
                    method="POST",
                    headers={"Content-Type": "application/json", "Origin": "http://127.0.0.1:5173"},
                )
                with _urlreq.urlopen(req_post, timeout=10) as resp_post:
                    self.assertEqual(resp_post.status, 200)
                    self.assertEqual(resp_post.headers.get("Access-Control-Allow-Origin"), "http://127.0.0.1:5173")
                self.assertGreaterEqual(len(http_mcp._open_handles["timeline"]), 1)

                req_del = _urlreq.Request(base_url, method="DELETE", headers={"Origin": "http://127.0.0.1:5173"})
                with _urlreq.urlopen(req_del, timeout=5) as resp_del:
                    self.assertEqual(resp_del.status, 204)
                self.assertEqual(len(http_mcp._open_handles["timeline"]), 0)
            finally:
                httpd.shutdown()
                httpd.server_close()
                http_mcp.close()

            # ================================================================
            # W18-PY6: CLI fixes (--no-compress-fill, convert .zip) & new subcommands
            # ================================================================
            env_cli = dict(_os.environ, PYTHONPATH=str(Path(__file__).resolve().parents[1]))
            p_xor_j = td_p / "cli_xor.json"
            p_xor_j.write_text(json.dumps(xor_c), encoding="utf-8")
            p_dead_j = td_p / "cli_dead.json"
            p_dead_j.write_text(json.dumps(dead_wire_c), encoding="utf-8")
            p_str_j = td_p / "cli_straddle.json"
            p_str_j.write_text(json.dumps(straddle_c), encoding="utf-8")

            # 1) convert -> .zip with --no-compress-fill, --mc-version 1.21.5, --load-tag
            p_conv_zip = td_p / "cli_conv.zip"
            res_conv = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "convert",
                    str(p_xor_j), str(p_conv_zip),
                    "--mc-version", "1.21.5", "--load-tag", "--no-compress-fill", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            conv_j = json.loads(res_conv.stdout)
            self.assertEqual(conv_j["pack_format"], 71)
            self.assertTrue(conv_j["load_tag"])
            self.assertFalse(conv_j["compress_fill"])
            with _zipfile.ZipFile(p_conv_zip, "r") as zf:
                self.assertIn("data/minecraft/tags/function/load.json", zf.namelist())
                build_fn = [n for n in zf.namelist() if n.endswith("build.mcfunction")][0]
                build_lines = zf.read(build_fn).decode("utf-8").splitlines()
                self.assertFalse(
                    any(ln.startswith("fill ") and not ln.endswith("minecraft:air") for ln in build_lines),
                    f"Unexpected compressed fill line with --no-compress-fill: {build_lines[:10]}",
                )
                self.assertTrue(any(ln.startswith("setblock ~0 ~0 ~0 minecraft:smooth_stone") for ln in build_lines))

            # 2) export-datapack with --no-compress-fill --mc-version 1.21.2 --load-tag
            p_exp_zip = td_p / "cli_exp_nofill.zip"
            res_edp = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "export-datapack", "xor_gate",
                    "-o", str(p_exp_zip), "--mc-version", "1.21.2", "--load-tag", "--no-compress-fill", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            edp_j = json.loads(res_edp.stdout)
            self.assertEqual(edp_j["pack_format"], 57)
            self.assertTrue(edp_j["load_tag"])
            self.assertFalse(edp_j["compress_fill"])

            # 3) diff-vcd: VCD vs VCD (match exit 0, mismatch exit 1) & VCD vs live circuit
            res_dv_ok = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "diff-vcd", str(vcd_path), str(vcd_path), "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertTrue(json.loads(res_dv_ok.stdout)["match"])

            res_dv_bad = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "diff-vcd", str(vcd_path), str(tampered_vcd), "--json"],
                capture_output=True, text=True, env=env_cli, check=False,
            )
            self.assertEqual(res_dv_bad.returncode, 1)
            self.assertFalse(json.loads(res_dv_bad.stdout)["match"])

            res_dv_live = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "diff-vcd", str(vcd_path), "xor_gate", "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertTrue(json.loads(res_dv_live.stdout)["match"])

            # 4) extract-region CLI
            p_ext_out = td_p / "cli_extracted.json"
            res_ext = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "extract-region",
                    str(world_dir), "--bounds", "0,0,0,4,3,4", "-o", str(p_ext_out), "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            ext_j = json.loads(res_ext.stdout)
            self.assertEqual(ext_j["blocks"], 28)
            self.assertEqual(ext_j["entities"], 2)
            self.assertTrue(p_ext_out.exists())

            # 5) nets --svg and footprint --svg
            p_nets_svg = td_p / "cli_nets.svg"
            p_fp_svg = td_p / "cli_fp.svg"
            _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "nets", str(p_dead_j), "--svg", str(p_nets_svg), "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "footprint", str(p_str_j), "--svg", str(p_fp_svg), "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertIn("<svg", p_nets_svg.read_text(encoding="utf-8"))
            self.assertIn("<svg", p_fp_svg.read_text(encoding="utf-8"))

            # ================================================================
            # Live Wave 18 Rust binary auto-check (templates >= 100 + 5 Wave 18 RPCs)
            # ================================================================
            tpl_names = [t["name"] for t in self.engine.list_templates()]
            if len(tpl_names) >= 100:
                for idx_t in (97, 98, 99):
                    tpl_18 = self.engine.get_template(tpl_names[idx_t])
                    self.assertGreater(len(tpl_18.get("blocks") or []), 0)
                live18_c = (
                    CircuitBuilder("w18_live_rpc")
                    .floor(0, 0, 8, 4, y=0)
                    .block(2, 1, 1, "cake")
                    .block(4, 1, 1, "composter")
                    .block(6, 1, 1, "grass_block")
                    .add_mob("zombified_piglin", (1.5, 1.0, 2.5))
                    .add_mob("shulker", (3.5, 1.0, 2.5))
                    .add_mob("enderman", (5.5, 1.0, 2.5))
                    .to_dict()
                )
                with self.engine.open_timeline(live18_c, version="java_1_21_4") as tl18:
                    ents18 = (tl18.state().get("entities") or [])
                    zp18 = [e for e in ents18 if e.get("mob") == "zombified_piglin" and "id" in e]
                    sh18 = [e for e in ents18 if e.get("mob") == "shulker" and "id" in e]
                    em18 = [e for e in ents18 if e.get("mob") == "enderman" and "id" in e]
                    self.assertIsInstance(
                        self.engine.timeline_provoke_zombified_piglins(
                            tl18.timeline_id,
                            entity_id=int(zp18[0]["id"]) if zp18 else None,
                            pos=(1, 1, 2),
                            anger_ticks=600,
                        ),
                        dict,
                    )
                    self.assertIsInstance(self.engine.timeline_eat_cake(tl18.timeline_id, (2, 1, 1)), dict)
                    if sh18:
                        self.assertIsInstance(
                            self.engine.timeline_set_shulker_peek(tl18.timeline_id, int(sh18[0]["id"]), 50),
                            dict,
                        )
                    if em18:
                        self.assertIsInstance(
                            self.engine.timeline_enderman_block(
                                tl18.timeline_id, int(em18[0]["id"]), action="pickup", pos=(6, 1, 1)
                            ),
                            dict,
                        )
                    self.assertIsInstance(
                        self.engine.timeline_compost_item(tl18.timeline_id, (4, 1, 1), "wheat"),
                        dict,
                    )

    # =========================================================================
    # WAVE 19 TESTS (#40..#46)
    # =========================================================================

    def test_40_wave19_anvil_mca_write_inspect_inject_roundtrip(self) -> None:
        from rsforge import (
            extract_region_mca,
            inject_region_mca,
            inspect_region_mca,
            inspect_schematic,
            write_region_mca,
        )

        # Multi-chunk circuit spanning X=0..18 with blocks, waterlogged stairs, chest inventory,
        # lectern (has_book, page, total_pages), chiseled_bookshelf, and Wave 19 entities.
        circ = {
            "name": "w19_anvil_rt",
            "version": "java_1_21_4",
            "blocks": [
                {"pos": [0, 0, 0], "type": "smooth_stone"},
                {"pos": [1, 0, 0], "type": "lever", "powered": True, "attached": "down"},
                {"pos": [2, 0, 0], "type": "repeater", "facing": "east", "delay": 3},
                {"pos": [3, 0, 0], "type": "container", "kind": "chest", "props": {"facing": "north", "type": "single"}},
                {
                    "pos": [4, 0, 0],
                    "type": "container",
                    "kind": "lectern",
                    "has_book": True,
                    "page": 3,
                    "total_pages": 10,
                    "props": {"facing": "east", "has_book": "true"},
                },
                {
                    "pos": [5, 0, 0],
                    "type": "chiseled_bookshelf",
                    "last_interacted_slot": 2,
                    "props": {
                        "facing": "south",
                        "slot_0_occupied": "true",
                        "slot_1_occupied": "false",
                        "slot_2_occupied": "true",
                        "slot_3_occupied": "false",
                        "slot_4_occupied": "false",
                        "slot_5_occupied": "false",
                    },
                },
                {"pos": [6, 0, 0], "type": "oak_stairs", "waterlogged": True, "props": {"facing": "east", "half": "bottom", "shape": "straight"}},
                {"pos": [17, 0, 1], "type": "lamp", "lit": False},
            ],
            "inventories": [
                {
                    "pos": [3, 0, 0],
                    "size": 27,
                    "is_shulker": False,
                    "slots": [{"slot": 0, "item": "redstone", "count": 42}],
                }
            ],
            "waterlogged": [[6, 0, 0]],
            "entities": [
                {"type": "mob", "mob": "goat", "pos": [1.5, 1.0, 2.5], "has_left_horn": False, "has_right_horn": True, "is_screaming_goat": True},
                {"type": "mob", "mob": "pufferfish", "pos": [2.5, 1.0, 2.5], "puff_state": 2},
                {"type": "area_effect_cloud", "pos": [4.5, 1.0, 2.5], "radius": 3.0, "duration": 600, "wait_time": 10, "reapplication_delay": 20, "effect": "poison", "is_dragon_breath": True},
                {"type": "evoker_fangs", "pos": [5.5, 1.0, 2.5], "warmup": 8, "life": 22, "owner_id": 99},
                {"type": "dragon_fireball", "pos": [17.5, 2.0, 1.5], "vel": [0.1, 0.0, 0.0]},
            ],
            "inputs": [{"name": "IN", "pos": [1, 0, 0]}],
            "outputs": [{"name": "OUT", "pos": [17, 0, 1]}],
        }

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            mca_path = td_p / "r.0.0.mca"
            written = write_region_mca(circ, mca_path, origin=(0, 64, 0), data_version=4189)
            self.assertEqual(written, mca_path)
            raw_size = mca_path.stat().st_size
            self.assertGreaterEqual(raw_size, 12288)
            self.assertEqual(raw_size % 4096, 0)

            # Fast inspect_region_mca + inspect_schematic auto-dispatch
            insp = inspect_region_mca(mca_path)
            self.assertEqual(insp["format"], "anvil_mca")
            self.assertEqual(insp["DataVersion"], 4189)
            self.assertEqual(insp["chunk_count"], 2)
            self.assertEqual(insp["populated_chunks"], [[0, 0], [1, 0]])
            self.assertEqual(insp["y_section_range"], [4, 4])
            self.assertGreaterEqual(insp["block_entity_count"], 3)
            self.assertEqual(insp["entity_count"], 5)
            self.assertLess(insp["elapsed_ms"], 250.0)
            self.assertEqual(inspect_schematic(mca_path)["chunk_count"], 2)

            # Exact round-trip via extract_region_mca
            ext = extract_region_mca(mca_path, ((0, 64, 0), (18, 67, 4)))
            by_pos = {tuple(b["pos"]): b for b in ext["blocks"]}
            self.assertEqual(len(by_pos), 8)
            self.assertEqual(by_pos[(2, 0, 0)]["type"], "repeater")
            self.assertEqual(by_pos[(2, 0, 0)]["delay"], 3)
            self.assertEqual(by_pos[(4, 0, 0)]["page"], 3)
            self.assertEqual(by_pos[(4, 0, 0)]["total_pages"], 10)
            self.assertTrue(by_pos[(4, 0, 0)]["has_book"])
            self.assertEqual(by_pos[(5, 0, 0)]["last_interacted_slot"], 2)
            self.assertEqual(by_pos[(5, 0, 0)]["props"]["slot_0_occupied"], "true")
            self.assertEqual(by_pos[(5, 0, 0)]["props"]["slot_2_occupied"], "true")
            self.assertIn([6, 0, 0], ext.get("waterlogged") or [])
            inv_map = {tuple(iv["pos"]): iv for iv in (ext.get("inventories") or [])}
            self.assertEqual(inv_map[(3, 0, 0)]["slots"][0]["item"], "redstone")
            self.assertEqual(inv_map[(3, 0, 0)]["slots"][0]["count"], 42)
            self.assertEqual(len(ext.get("entities") or []), 5)

            # inject_region_mca preserve_existing=True vs False
            world_dir = td_p / "world_save"
            inj1 = inject_region_mca(circ, world_dir, origin=(0, 64, 0), preserve_existing=True)
            self.assertEqual(inj1["block_count"], 8)
            self.assertEqual(len(inj1["chunks_written"]), 2)

            patch_circ = {
                "name": "patch_add",
                "blocks": [{"pos": [0, 0, 0], "type": "redstone_block"}],
            }
            inj2 = inject_region_mca(patch_circ, world_dir, origin=(10, 64, 2), preserve_existing=True)
            self.assertEqual(inj2["block_count"], 1)
            ext_merged = extract_region_mca(world_dir, ((0, 64, 0), (18, 67, 4)))
            merged_pos = {tuple(b["pos"]): b for b in ext_merged["blocks"]}
            self.assertIn((0, 0, 0), merged_pos)
            self.assertIn((10, 0, 2), merged_pos)
            self.assertEqual(merged_pos[(10, 0, 2)]["type"], "redstone_block")

            # preserve_existing=False replaces touched chunk cleanly
            inject_region_mca(patch_circ, world_dir, origin=(10, 64, 2), preserve_existing=False)
            ext_over = extract_region_mca(world_dir, ((0, 64, 0), (15, 67, 4)))
            over_pos = {tuple(b["pos"]): b for b in ext_over["blocks"]}
            self.assertNotIn((0, 0, 0), over_pos)
            self.assertIn((10, 0, 2), over_pos)

    def test_41_wave19_sponge_v3_biomes_multiregion_and_entity_parity(self) -> None:
        from rsforge import (
            crop_circuit,
            export_litematic,
            export_sponge_schem,
            extract_region_mca,
            inspect_schematic,
            load_legacy_schematic,
            load_litematic,
            load_schem,
            load_structure_nbt,
            mirror_circuit,
            rotate_circuit,
            save_structure_nbt,
            write_region_mca,
        )
        from rsforge.schematics import (
            TAG_COMPOUND,
            _nest_linked_riders,
            _serialize_entity_nbt,
            nbt_byte_array,
            nbt_int,
            nbt_list,
            nbt_short,
            nbt_str,
            write_nbt_bytes,
        )

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)

            # 1. Sponge .schem v3 Biomes.{Palette,Data} round-trip
            base_c = {
                "name": "biome_test",
                "blocks": [
                    {"pos": [0, 0, 0], "type": "smooth_stone"},
                    {"pos": [1, 0, 0], "type": "sand"},
                    {"pos": [2, 0, 0], "type": "pale_oak_planks"},
                ],
            }
            p_v3 = td_p / "biomes_v3.schem"
            export_sponge_schem(
                base_c,
                p_v3,
                version=3,
                biomes={
                    "default": "minecraft:plains",
                    (1, 0, 0): "minecraft:desert",
                    (2, 0, 0): "minecraft:pale_garden",
                },
            )
            insp_b = inspect_schematic(p_v3)
            self.assertTrue(insp_b["has_biomes"])
            self.assertEqual(insp_b["biome_palette_size"], 3)
            self.assertIn("minecraft:pale_garden", insp_b["biome_palette"])

            loaded_b = load_schem(p_v3)
            self.assertIn("biomes", loaded_b)
            self.assertEqual(loaded_b["biomes"]["counts"]["minecraft:desert"], 1)
            self.assertEqual(loaded_b["biomes"]["counts"]["minecraft:pale_garden"], 1)
            self.assertEqual(loaded_b["biomes"]["counts"]["minecraft:plains"], 1)

            # Re-export loaded_b without passing biomes= -> preserves biomes automatically
            p_v3_rt = td_p / "biomes_v3_rt.schem"
            export_sponge_schem(loaded_b, p_v3_rt, version=3)
            loaded_b2 = load_schem(p_v3_rt)
            self.assertEqual(loaded_b2["biomes"]["counts"], loaded_b["biomes"]["counts"])

            # 2. Multi-subregion .litematic preservation across rotate, mirror, crop, export_litematic
            multi_c = {
                "name": "multi_reg_test",
                "blocks": [
                    {"pos": [0, 0, 0], "type": "smooth_stone"},
                    {"pos": [1, 0, 0], "type": "repeater", "facing": "east", "delay": 1},
                    {"pos": [5, 0, 0], "type": "redstone_block"},
                    {"pos": [6, 0, 0], "type": "lamp"},
                ],
            }
            p_ml = td_p / "multi.litematic"
            export_litematic(
                multi_c,
                p_ml,
                regions=[
                    {"name": "DriverStage", "origin": [0, 0, 0], "size": [2, 1, 1]},
                    {"name": "OutputStage", "origin": [5, 0, 0], "size": [2, 1, 1]},
                ],
            )
            ml_loaded = load_litematic(p_ml)
            self.assertEqual([r["name"] for r in ml_loaded["regions"]], ["DriverStage", "OutputStage"])

            ml_rot = rotate_circuit(ml_loaded, 90)
            self.assertEqual([r["name"] for r in ml_rot["regions"]], ["DriverStage", "OutputStage"])
            p_ml_rot = td_p / "multi_rot.litematic"
            export_litematic(ml_rot, p_ml_rot)
            insp_rot = inspect_schematic(p_ml_rot)
            self.assertEqual(insp_rot["region_count"], 2)
            self.assertEqual(insp_rot["region_names"], ["DriverStage", "OutputStage"])

            ml_mir = mirror_circuit(ml_loaded, "x")
            self.assertEqual(len(ml_mir["regions"]), 2)
            p_ml_mir = td_p / "multi_mir.litematic"
            export_litematic(ml_mir, p_ml_mir)
            self.assertEqual(inspect_schematic(p_ml_mir)["region_count"], 2)

            ml_crop = crop_circuit(ml_loaded, (0, 0, 0), (2, 1, 1), normalize_origin=True)
            self.assertEqual([r["name"] for r in ml_crop["regions"]], ["DriverStage"])
            p_ml_crop = td_p / "multi_crop.litematic"
            export_litematic(ml_crop, p_ml_crop)
            self.assertEqual(inspect_schematic(p_ml_crop)["region_names"], ["DriverStage"])

            # 3. Wave 19 entity & block metadata parity across ALL 5 formats
            # (.litematic, .schem, .schematic, .nbt, .mca)
            w19_circuit = {
                "name": "w19_entity_block_parity",
                "blocks": [
                    {
                        "pos": [0, 0, 0],
                        "type": "container",
                        "kind": "cauldron",
                        "_mc_id": "potion_cauldron",
                        "level": 2,
                        "signal": 2,
                        "potion": "healing",
                        "props": {"level": "2", "potion": "healing"},
                    },
                    {
                        "pos": [1, 0, 0],
                        "type": "chiseled_bookshelf",
                        "last_interacted_slot": 4,
                        "props": {
                            "facing": "north",
                            "slot_0_occupied": "true",
                            "slot_1_occupied": "false",
                            "slot_2_occupied": "false",
                            "slot_3_occupied": "false",
                            "slot_4_occupied": "true",
                            "slot_5_occupied": "false",
                        },
                    },
                    {
                        "pos": [2, 0, 0],
                        "type": "container",
                        "kind": "lectern",
                        "has_book": True,
                        "page": 4,
                        "total_pages": 12,
                        "props": {"facing": "south", "has_book": "true"},
                    },
                ],
                "entities": [
                    {
                        "type": "mob",
                        "mob": "goat",
                        "pos": [0.5, 1.0, 0.5],
                        "has_left_horn": False,
                        "has_right_horn": True,
                        "is_screaming_goat": True,
                    },
                    {"type": "mob", "mob": "ocelot", "pos": [1.5, 1.0, 0.5], "trusting": True},
                    {"type": "mob", "mob": "pufferfish", "pos": [2.5, 1.0, 0.5], "puff_state": 2},
                    {
                        "type": "area_effect_cloud",
                        "pos": [0.5, 1.0, 1.5],
                        "radius": 3.5,
                        "radius_per_tick": -0.005,
                        "radius_on_use": -0.5,
                        "duration": 600,
                        "wait_time": 10,
                        "reapplication_delay": 20,
                        "effect": "poison",
                        "is_dragon_breath": True,
                    },
                    {
                        "type": "evoker_fangs",
                        "pos": [1.5, 1.0, 1.5],
                        "warmup": 12,
                        "life": 22,
                        "owner_id": 77,
                    },
                    {"type": "dragon_fireball", "pos": [2.5, 1.0, 1.5], "vel": [0.2, 0.0, 0.0]},
                    {"type": "mob", "mob": "creeper", "pos": [0.5, 1.0, 2.5], "creeper_swell": 15},
                    {
                        "type": "mob",
                        "mob": "zombie",
                        "pos": [1.5, 1.0, 2.5],
                        "offhand_item": "totem_of_undying",
                        "regeneration_ticks": 900,
                        "absorption_hp": 8.0,
                        "strength_ticks": 600,
                        "resistance_ticks": 400,
                    },
                    {"type": "mob", "mob": "vex", "id": 77, "pos": [2.5, 1.0, 2.5], "vex_life_ticks": 720},
                ],
            }

            def _assert_w19_entities(loaded: Dict[str, Any], fmt_label: str) -> None:
                ents = loaded.get("entities") or []
                by_key: Dict[str, Dict[str, Any]] = {}
                for e in ents:
                    k = e.get("mob") if e.get("type") == "mob" else e.get("type")
                    by_key[str(k)] = e
                self.assertIn("goat", by_key, fmt_label)
                self.assertFalse(by_key["goat"]["has_left_horn"], fmt_label)
                self.assertTrue(by_key["goat"]["has_right_horn"], fmt_label)
                self.assertTrue(by_key["goat"]["is_screaming_goat"], fmt_label)
                self.assertIn("ocelot", by_key, fmt_label)
                self.assertTrue(by_key["ocelot"].get("trusting"), fmt_label)
                self.assertEqual(by_key["pufferfish"]["puff_state"], 2, fmt_label)
                aec = by_key["area_effect_cloud"]
                self.assertAlmostEqual(aec["radius"], 3.5, places=3)
                self.assertAlmostEqual(aec["radius_per_tick"], -0.005, places=4)
                self.assertAlmostEqual(aec["radius_on_use"], -0.5, places=3)
                self.assertEqual(aec["duration"], 600)
                self.assertEqual(aec["wait_time"], 10)
                self.assertEqual(aec["reapplication_delay"], 20)
                self.assertEqual(aec["effect"], "poison")
                self.assertTrue(aec["is_dragon_breath"])
                ef = by_key["evoker_fangs"]
                self.assertEqual(ef["warmup"], 12)
                self.assertEqual(ef["life"], 22)
                self.assertEqual(ef["owner_id"], by_key["vex"]["id"], fmt_label)
                self.assertIn("dragon_fireball", by_key, fmt_label)
                self.assertEqual(by_key["creeper"]["creeper_swell"], 15, fmt_label)
                z = by_key["zombie"]
                self.assertEqual(z["offhand_item"]["item"], "totem_of_undying")
                self.assertEqual(z["regeneration_ticks"], 900)
                self.assertAlmostEqual(z["absorption_hp"], 8.0, places=3)
                self.assertEqual(z["strength_ticks"], 600)
                self.assertEqual(z["resistance_ticks"], 400)
                self.assertEqual(by_key["vex"]["vex_life_ticks"], 720)

            def _assert_w19_blocks(loaded: Dict[str, Any], fmt_label: str) -> None:
                bmap = {tuple(b["pos"]): b for b in (loaded.get("blocks") or [])}
                cauld = bmap[(0, 0, 0)]
                self.assertEqual(cauld.get("potion"), "healing", fmt_label)
                self.assertEqual(cauld.get("level", cauld.get("signal")), 2, fmt_label)
                bs = bmap[(1, 0, 0)]
                self.assertEqual(bs.get("last_interacted_slot"), 4, fmt_label)
                self.assertEqual(bs["props"].get("slot_0_occupied"), "true", fmt_label)
                self.assertEqual(bs["props"].get("slot_4_occupied"), "true", fmt_label)
                lec = bmap[(2, 0, 0)]
                self.assertTrue(lec.get("has_book"), fmt_label)
                self.assertEqual(lec.get("page"), 4, fmt_label)
                self.assertEqual(lec.get("total_pages"), 12, fmt_label)

            # Format 1: .litematic
            p_l = td_p / "w19.litematic"
            export_litematic(w19_circuit, p_l)
            l_res = load_litematic(p_l)
            _assert_w19_entities(l_res, "litematic")
            _assert_w19_blocks(l_res, "litematic")

            # Format 2: .schem (v3)
            p_s = td_p / "w19.schem"
            export_sponge_schem(w19_circuit, p_s, version=3)
            s_res = load_schem(p_s)
            _assert_w19_entities(s_res, "schem_v3")
            _assert_w19_blocks(s_res, "schem_v3")

            # Format 3: .nbt (Vanilla Structure)
            p_n = td_p / "w19.nbt"
            save_structure_nbt(w19_circuit, p_n)
            n_res = load_structure_nbt(p_n)
            _assert_w19_entities(n_res, "structure_nbt")
            _assert_w19_blocks(n_res, "structure_nbt")

            # Format 4: .mca (Anvil Region)
            p_m = td_p / "r.0.0.mca"
            write_region_mca(w19_circuit, p_m, origin=(0, 64, 0))
            m_res = extract_region_mca(p_m, ((0, 64, 0), (4, 67, 4)))
            _assert_w19_entities(m_res, "anvil_mca")
            _assert_w19_blocks(m_res, "anvil_mca")

            # Format 5: .schematic (Legacy Alpha/1.12)
            p_leg = td_p / "w19_legacy.schematic"
            leg_ents = [_serialize_entity_nbt(e) for e in _nest_linked_riders(w19_circuit["entities"])]
            leg_root = {
                "Width": nbt_short(3),
                "Height": nbt_short(1),
                "Length": nbt_short(1),
                "Materials": nbt_str("Alpha"),
                "Blocks": nbt_byte_array(bytes([118, 1, 1])),  # 118 = cauldron
                "Data": nbt_byte_array(bytes([2, 0, 0])),
                "TileEntities": nbt_list(
                    TAG_COMPOUND,
                    [
                        {
                            "id": nbt_str("minecraft:cauldron"),
                            "x": nbt_int(0),
                            "y": nbt_int(0),
                            "z": nbt_int(0),
                            "Potion": nbt_str("minecraft:healing"),
                            "FillLevel": nbt_int(2),
                        }
                    ],
                ),
                "Entities": nbt_list(TAG_COMPOUND, leg_ents),
            }
            p_leg.write_bytes(write_nbt_bytes("Schematic", leg_root, compress=True))
            leg_res = load_legacy_schematic(p_leg)
            _assert_w19_entities(leg_res, "legacy_schematic")
            leg_b0 = {tuple(b["pos"]): b for b in leg_res["blocks"]}[(0, 0, 0)]
            self.assertEqual(leg_b0.get("potion"), "healing")
            self.assertEqual(leg_b0.get("level"), 2)

    def test_42_wave19_sta_timing_vcd_actions_and_session_parity(self) -> None:
        from rsforge import analyze_timing_paths, vcd_to_actions

        # 1. Diamond reconvergent circuit: fast path = 2 GT (rep delay=1), slow path = 6 GT (rep delay=3)
        diamond = {
            "name": "sta_diamond",
            "blocks": [
                {"pos": [0, 0, 1], "type": "lever", "attached": "down", "powered": False},
                {"pos": [1, 0, 1], "type": "dust"},
                {"pos": [1, 0, 0], "type": "dust"},
                {"pos": [1, 0, 2], "type": "dust"},
                {"pos": [2, 0, 0], "type": "repeater", "facing": "east", "delay": 1},  # +2 GT
                {"pos": [2, 0, 2], "type": "repeater", "facing": "east", "delay": 3},  # +6 GT
                {"pos": [3, 0, 0], "type": "dust"},
                {"pos": [3, 0, 2], "type": "dust"},
                {"pos": [3, 0, 1], "type": "dust"},
                {"pos": [4, 0, 1], "type": "lamp"},
            ],
            "inputs": [{"name": "A", "pos": [0, 0, 1]}],
            "outputs": [{"name": "Y", "pos": [4, 0, 1]}],
        }
        sta = analyze_timing_paths(diamond, target_gt=8)
        self.assertEqual(sta["critical_path_gt"], 6)
        self.assertEqual(sta["min_arrival_gt"]["Y"], 2)
        self.assertEqual(sta["max_arrival_gt"]["Y"], 6)
        self.assertTrue(sta["meets_timing"])
        self.assertEqual(sta["slack_by_path"]["A->Y"], 2)
        self.assertGreaterEqual(len(sta["reconvergent_skew_warnings"]), 1)
        self.assertEqual(sta["reconvergent_skew_warnings"][0]["skew_gt"], 4)

        sta_tight = analyze_timing_paths(diamond, target_gt=4)
        self.assertFalse(sta_tight["meets_timing"])
        self.assertEqual(sta_tight["slack_by_path"]["A->Y"], -2)

        # Verify exact Java 1.21.4 delays: comparator (2) + copper_bulb (2) + observer (2) + piston (3) = 9 GT
        chain = {
            "name": "sta_delay_chain",
            "blocks": [
                {"pos": [0, 0, 0], "type": "lever", "attached": "down", "powered": False},
                {"pos": [1, 0, 0], "type": "comparator", "facing": "east", "mode": "compare"},  # +2
                {"pos": [2, 0, 0], "type": "copper_bulb"},  # +2
                {"pos": [3, 0, 0], "type": "observer", "facing": "west"},  # watches (2,0,0), outputs east +2
                {"pos": [4, 0, 0], "type": "piston", "facing": "east"},  # +3
            ],
            "inputs": [{"name": "IN", "pos": [0, 0, 0]}],
            "outputs": [{"name": "OUT", "pos": [4, 0, 0]}],
        }
        sta_chain = analyze_timing_paths(chain)
        self.assertEqual(sta_chain["critical_path_gt"], 9)

        # Loop safety check (observer clock must not hang STA)
        obs_clock = {
            "name": "obs_loop",
            "blocks": [
                {"pos": [0, 0, 0], "type": "observer", "facing": "east"},
                {"pos": [1, 0, 0], "type": "observer", "facing": "west"},
            ],
        }
        sta_loop = analyze_timing_paths(obs_clock)
        self.assertTrue(sta_loop["has_loops"])

        # 2. vcd_to_actions (raw text + file + input_ports filter + scale_gt + replay)
        vcd_sample = (
            "$timescale 50ms $end\n"
            "$scope module top $end\n"
            "$var wire 1 ! A $end\n"
            "$var wire 1 \" B $end\n"
            "$var wire 1 # Y $end\n"
            "$upscope $end\n"
            "$enddefinitions $end\n"
            "#0\n0!\n0\"\n0#\n"
            "#2\n1!\n"
            "#6\n1\"\n"
            "#10\n0!\n"
        )
        acts_all = vcd_to_actions(vcd_sample, input_ports=["A", "B"], scale_gt=2)
        self.assertEqual(
            acts_all,
            [
                {"gt": 4, "type": "set_input", "port": "A", "value": 1},
                {"gt": 12, "type": "set_input", "port": "B", "value": 1},
                {"gt": 20, "type": "set_input", "port": "A", "value": 0},
            ],
        )
        with tempfile.TemporaryDirectory() as td:
            vcd_f = Path(td) / "stim.vcd"
            vcd_f.write_text(vcd_sample, encoding="utf-8")
            acts_file = vcd_to_actions(vcd_f, input_ports=["A"], scale_gt=1)
            self.assertEqual(
                acts_file,
                [
                    {"gt": 2, "type": "set_input", "port": "A", "value": 1},
                    {"gt": 10, "type": "set_input", "port": "A", "value": 0},
                ],
            )
            # Replay directly on engine.open_timeline(..., actions=...)
            xor_tpl = self.engine.get_template("xor_gate")
            with self.engine.open_timeline(
                xor_tpl,
                actions=vcd_to_actions(vcd_f, input_ports=xor_tpl),
            ) as tl_vcd:
                tl_vcd.step(20)
                self.assertIn("outputs", tl_vcd.state())

        # 3. TimelineSession parity (Wave 15-19 methods + run_until + waveform)
        xor_tpl = self.engine.get_template("xor_gate")
        with self.engine.open_timeline(
            xor_tpl,
            version="java_1_21_4",
            actions=[{"gt": 2, "type": "set_input", "port": "A", "value": 1}],
        ) as tl:
            for mname in (
                "ignite_block",
                "repair_iron_golem",
                "equip_mob",
                "throw_potion",
                "ring_bell",
                "interact_vault",
                "strike_lightning",
                "scrape_copper",
                "brush_armadillo",
                "reflect_fireball",
                "provoke_zombified_piglins",
                "set_shulker_peek",
                "enderman_block",
                "villager_trade",
                "run_until",
                "waveform",
                "launch_lingering",
                "interact_cauldron",
                "harvest_beehive",
                "interact_bookshelf",
                "trigger_mob_combat",
            ):
                self.assertTrue(callable(getattr(tl, mname, None)), f"TimelineSession missing {mname}")
            ru = tl.run_until({"type": "port", "port": "Y", "op": "==", "value": 1}, max_ticks=30)
            self.assertTrue(ru["matched"])
            self.assertIsNotNone(ru["trigger_gt"])
            wf = tl.waveform(ticks=8)
            self.assertIn("Y", wf["channels"])
            self.assertEqual(len(wf["channels"]["Y"]), 9)

        # 4. JitSession.run_vectors batch truth-table helper
        with self.engine.open_jit(xor_tpl, version="java_1_21_4") as jit:
            vec_res = jit.run_vectors(
                [
                    {"inputs": {"A": 0, "B": 0}, "expected": {"Y": 0}},
                    {"inputs": {"A": 1, "B": 0}, "expected": {"Y": 1}},
                    {"inputs": {"A": 0, "B": 1}, "expected": {"Y": 1}},
                    {"inputs": {"A": 1, "B": 1}, "expected": {"Y": 0}},
                ],
                settle_ticks=24,
            )
            self.assertTrue(vec_res["all_passed"])
            self.assertEqual(vec_res["passed_count"], 4)
            self.assertEqual(vec_res["failed_count"], 0)

            bad_res = jit.run_vectors(
                [{"inputs": {"A": 1, "B": 0}, "expected": {"Y": 0}}],
                settle_ticks=24,
            )
            self.assertFalse(bad_res["all_passed"])
            self.assertEqual(bad_res["failed_count"], 1)

    def test_43_wave19_waveform_diff_svg_timing_overlay_and_interactive_html(self) -> None:
        from rsforge import (
            analyze_timing_paths,
            render_html_report,
            render_netlist_svg,
            render_waveform_diff_svg,
            render_wiring_schematic_svg,
        )

        def _assert_no_emojis(text: str, label: str) -> None:
            for ch in text:
                cp = ord(ch)
                self.assertFalse(
                    (0x1F300 <= cp <= 0x1FAFF) or (0x2600 <= cp <= 0x27BF),
                    f"Emoji U+{cp:04X} found in {label}",
                )

        # 1. render_waveform_diff_svg (PASS, FAIL with crimson mismatch columns, tolerance PASS)
        wf_exp = {"ticks": 8, "gt_range": [0, 8], "channels": {"A": [0, 0, 1, 1, 1, 0, 0, 0, 0], "Y": [0, 0, 0, 0, 1, 1, 1, 0, 0]}}
        wf_shift1 = {"ticks": 8, "gt_range": [0, 8], "channels": {"A": [0, 0, 1, 1, 1, 0, 0, 0, 0], "Y": [0, 0, 0, 0, 0, 1, 1, 1, 0]}}

        svg_pass = render_waveform_diff_svg(wf_exp, wf_exp, tol_gt=0)
        self.assertIn("<svg", svg_pass)
        self.assertIn("PASS", svg_pass)
        self.assertIn("#22d3ee", svg_pass)
        self.assertIn("#22c55e", svg_pass)
        self.assertNotIn('class="mm-col"', svg_pass)
        _assert_no_emojis(svg_pass, "waveform_diff_pass")

        svg_fail = render_waveform_diff_svg(wf_exp, wf_shift1, tol_gt=0)
        self.assertIn("FAIL", svg_fail)
        self.assertIn('class="mm-col"', svg_fail)
        self.assertIn("#ef4444", svg_fail)
        _assert_no_emojis(svg_fail, "waveform_diff_fail")

        svg_tol = render_waveform_diff_svg(wf_exp, wf_shift1, tol_gt=1)
        self.assertIn("PASS", svg_tol)
        _assert_no_emojis(svg_tol, "waveform_diff_tol")

        # 2. Timing overlay on render_wiring_schematic_svg & render_netlist_svg
        diamond = {
            "name": "viz_sta_diamond",
            "blocks": [
                {"pos": [0, 0, 1], "type": "lever", "attached": "down", "powered": False},
                {"pos": [1, 0, 1], "type": "dust"},
                {"pos": [1, 0, 0], "type": "dust"},
                {"pos": [1, 0, 2], "type": "dust"},
                {"pos": [2, 0, 0], "type": "repeater", "facing": "east", "delay": 1},
                {"pos": [2, 0, 2], "type": "repeater", "facing": "east", "delay": 3},
                {"pos": [3, 0, 0], "type": "dust"},
                {"pos": [3, 0, 2], "type": "dust"},
                {"pos": [3, 0, 1], "type": "dust"},
                {"pos": [4, 0, 1], "type": "lamp"},
            ],
            "inputs": [{"name": "A", "pos": [0, 0, 1]}],
            "outputs": [{"name": "Y", "pos": [4, 0, 1]}],
        }
        sta = analyze_timing_paths(diamond)

        ws_svg = render_wiring_schematic_svg(diamond, timing=sta)
        self.assertIn("#f59e0b", ws_svg)
        self.assertIn("+6 GT", ws_svg)
        self.assertIn("SKEW +4 GT", ws_svg)
        self.assertIn("data-net-id=", ws_svg)
        _assert_no_emojis(ws_svg, "wiring_schematic_timing")

        nl_svg = render_netlist_svg(diamond, timing=sta)
        self.assertIn("#f59e0b", nl_svg)
        self.assertIn("+6 GT", nl_svg)
        self.assertIn("SKEW +4 GT", nl_svg)
        self.assertIn("data-net-id=", nl_svg)
        _assert_no_emojis(nl_svg, "netlist_timing")

        # 3. Interactive offline HTML report (zoom/pan, net click highlight, collapsible STA/Loop/Push DRC cards, zero external URLs/emojis)
        html_rep = render_html_report(diamond, include_footprint=True)
        self.assertNotIn("http://", html_rep.lower())
        self.assertNotIn("https://", html_rep.lower())
        self.assertIn('class="svg-viewport"', html_rep)
        self.assertIn('addEventListener("wheel"', html_rep)
        self.assertIn("setHighlightedNet", html_rep)
        self.assertIn('id="card-sta"', html_rep)
        self.assertIn('id="card-loops"', html_rep)
        self.assertIn('id="card-push-chains"', html_rep)
        self.assertIn("<details", html_rep)
        _assert_no_emojis(html_rep, "html_report")

    def test_44_wave19_mcp_sse_progress_snapshots_and_drc_gates(self) -> None:
        import threading
        import time
        import urllib.request
        from rsforge.mcp_server import RedstoneMcpServer, batch_test_files, start_http_server

        # 1. rs.store.snapshot / rollback / history + circuit.lint + timing/drc resource templates
        with RedstoneMcpServer(mode="code", engine=self.engine) as mcp:
            r_snap = mcp.handle_jsonrpc(
                {
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": {
                        "name": "execute",
                        "arguments": {
                            "code": (
                                "rs.store['dut'] = rs.templates.get('xor_gate')\n"
                                "n0 = len(rs.store['dut']['blocks'])\n"
                                "s1 = rs.store.snapshot('dut', 'baseline')\n"
                                "rs.store['dut']['blocks'].append({'pos': [9, 9, 9], 'type': 'smooth_stone'})\n"
                                "n1 = len(rs.store['dut']['blocks'])\n"
                                "s2 = rs.store.snapshot('dut', 'modified')\n"
                                "hist = rs.store.history('dut')\n"
                                "rb = rs.store.rollback('dut', 'baseline')\n"
                                "n2 = len(rs.store['dut']['blocks'])\n"
                                "lrep = rs.circuit.lint('dut')\n"
                                "result = {'n0': n0, 'n1': n1, 'n2': n2, 's1': s1, 'hist': hist, 'rb': rb, "
                                "'has_loops': 'loops' in lrep, 'has_push': 'piston_push_chains' in lrep, 'has_timing': 'timing' in lrep}"
                            )
                        },
                    },
                }
            )
            res_sc = r_snap["result"]["structuredContent"]["result"]
            self.assertEqual(res_sc["n1"], res_sc["n0"] + 1)
            self.assertEqual(res_sc["n2"], res_sc["n0"])
            self.assertEqual(res_sc["hist"]["count"], 2)
            self.assertEqual(res_sc["rb"]["rolled_back_to"], "baseline")
            self.assertTrue(res_sc["has_loops"])
            self.assertTrue(res_sc["has_push"])
            self.assertTrue(res_sc["has_timing"])

            # Resource templates include timing & drc
            rt_resp = mcp.handle_jsonrpc({"jsonrpc": "2.0", "id": 2, "method": "resources/templates/list", "params": {}})
            uris = [t["uriTemplate"] for t in rt_resp["result"]["resourceTemplates"]]
            self.assertIn("rsenginemc://analysis/{circuit_id}/timing", uris)
            self.assertIn("rsenginemc://analysis/{circuit_id}/drc", uris)

            t_read = mcp.handle_jsonrpc(
                {"jsonrpc": "2.0", "id": 3, "method": "resources/read", "params": {"uri": "rsenginemc://analysis/dut/timing"}}
            )
            t_json = json.loads(t_read["result"]["contents"][0]["text"])
            self.assertIn("critical_path_gt", t_json)

            d_read = mcp.handle_jsonrpc(
                {"jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": {"uri": "rsenginemc://analysis/dut/drc"}}
            )
            d_json = json.loads(d_read["result"]["contents"][0]["text"])
            self.assertIn("loops", d_json)
            self.assertIn("piston_push_chains", d_json)

        # 2. batch_test_files CI gates: disallow_loops, max_push_violations, max_critical_path_gt
        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            # File A: observer loop
            (td_p / "loop.json").write_text(
                json.dumps(
                    {
                        "name": "loop_ci",
                        "blocks": [
                            {"pos": [0, 0, 0], "type": "observer", "facing": "east"},
                            {"pos": [1, 0, 0], "type": "observer", "facing": "west"},
                        ],
                    }
                ),
                encoding="utf-8",
            )
            # File B: 13-block piston push violation
            (td_p / "push.json").write_text(
                json.dumps(
                    {
                        "name": "push_ci",
                        "blocks": [{"pos": [0, 0, 0], "type": "piston", "facing": "east"}]
                        + [{"pos": [x, 0, 0], "type": "smooth_stone"} for x in range(1, 14)],
                    }
                ),
                encoding="utf-8",
            )
            # File C: 6-GT repeater chain (with solid floor for clean DRC)
            (td_p / "slow.json").write_text(
                json.dumps(
                    {
                        "name": "slow_ci",
                        "blocks": [
                            {"pos": [0, 0, 0], "type": "smooth_stone"},
                            {"pos": [1, 0, 0], "type": "smooth_stone"},
                            {"pos": [2, 0, 0], "type": "smooth_stone"},
                            {"pos": [0, 1, 0], "type": "lever", "attached": "down"},
                            {"pos": [1, 1, 0], "type": "repeater", "facing": "east", "delay": 3},
                            {"pos": [2, 1, 0], "type": "lamp"},
                        ],
                        "inputs": [{"name": "A", "pos": [0, 1, 0]}],
                        "outputs": [{"name": "Y", "pos": [2, 1, 0]}],
                    }
                ),
                encoding="utf-8",
            )

            rep_loop = batch_test_files(td_p / "loop.json", engine=self.engine, disallow_loops=True)
            self.assertFalse(rep_loop["passed"])
            self.assertFalse(rep_loop["results"][0]["checks"]["loops"]["passed"])

            rep_push = batch_test_files(td_p / "push.json", engine=self.engine, max_push_violations=0)
            self.assertFalse(rep_push["passed"])
            self.assertFalse(rep_push["results"][0]["checks"]["piston_push_chains"]["passed"])

            rep_slow_fail = batch_test_files(td_p / "slow.json", engine=self.engine, max_critical_path_gt=4)
            self.assertFalse(rep_slow_fail["passed"])
            self.assertFalse(rep_slow_fail["results"][0]["checks"]["timing"]["passed"])

            rep_slow_ok = batch_test_files(td_p / "slow.json", engine=self.engine, max_critical_path_gt=8)
            self.assertTrue(rep_slow_ok["passed"])

        # 3. Streamable HTTP GET /mcp SSE + Mcp-Session-Id + notifications/progress + clean shutdown
        httpd, hm = start_http_server(host="127.0.0.1", port=0, mode="code")
        port = httpd.server_address[1]
        srv_thread = threading.Thread(target=httpd.serve_forever, daemon=True)
        srv_thread.start()

        sse_events: List[Dict[str, Any]] = []
        sse_connected = threading.Event()
        sse_got_event = threading.Event()

        try:
            # First obtain session id via POST /mcp ping
            ping_req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp",
                data=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "ping"}).encode("utf-8"),
                headers={"Content-Type": "application/json"},
            )
            with urllib.request.urlopen(ping_req, timeout=5) as r:
                sid = r.headers.get("Mcp-Session-Id")
                self.assertTrue(sid)

            # Subscribe to GET /mcp SSE with Accept: text/event-stream & Mcp-Session-Id
            def _sse_reader() -> None:
                req = urllib.request.Request(
                    f"http://127.0.0.1:{port}/mcp",
                    headers={"Accept": "text/event-stream", "Mcp-Session-Id": str(sid)},
                )
                try:
                    with urllib.request.urlopen(req, timeout=5) as resp:
                        sse_connected.set()
                        while True:
                            line = resp.readline()
                            if not line:
                                break
                            s = line.decode("utf-8", errors="replace").strip()
                            if s.startswith("data:"):
                                obj = json.loads(s[5:].strip())
                                sse_events.append(obj)
                                sse_got_event.set()
                except Exception:
                    sse_connected.set()

            sse_th = threading.Thread(target=_sse_reader, daemon=True)
            sse_th.start()
            self.assertTrue(sse_connected.wait(timeout=3.0), "SSE stream did not connect")

            # Invoke bench.batch with _meta.progressToken -> emits notifications/progress on SSE!
            call_req = urllib.request.Request(
                f"http://127.0.0.1:{port}/mcp",
                data=json.dumps(
                    {
                        "jsonrpc": "2.0",
                        "id": 2,
                        "method": "tools/call",
                        "params": {
                            "name": "execute",
                            "arguments": {"code": "result = rs.bench.batch(['xor_gate'], ticks=100)"},
                            "_meta": {"progressToken": "tok-w19-sse"},
                        },
                    }
                ).encode("utf-8"),
                headers={"Content-Type": "application/json", "Mcp-Session-Id": str(sid)},
            )
            with urllib.request.urlopen(call_req, timeout=15) as r2:
                body2 = json.loads(r2.read().decode("utf-8"))
                self.assertTrue(body2["result"]["structuredContent"]["ok"])

            self.assertTrue(sse_got_event.wait(timeout=3.0), "Did not receive SSE notifications/progress")
            # The call can answer before the reader thread has seen every event
            deadline = time.perf_counter() + 3.0
            while True:
                prog_notifs = [e for e in list(sse_events) if e.get("method") == "notifications/progress"]
                if len(prog_notifs) >= 2 or time.perf_counter() > deadline:
                    break
                time.sleep(0.01)
            self.assertGreaterEqual(len(prog_notifs), 2)
            self.assertEqual(prog_notifs[0]["params"]["progressToken"], "tok-w19-sse")
        finally:
            t_shut = time.perf_counter()
            httpd.shutdown()
            httpd.server_close()
            hm.close()
            self.assertLess(time.perf_counter() - t_shut, 3.0, "SSE server shutdown hung!")

    def test_45_wave19_cli_region_timing_watch_render_and_ci(self) -> None:
        import ast as _ast
        import os as _os
        import subprocess as _subproc
        import sys as _sys

        env_cli = dict(_os.environ)
        env_cli["PYTHONPATH"] = str(Path(__file__).resolve().parents[1])

        diamond = {
            "name": "cli_diamond",
            "blocks": (
                [{"pos": [x, 0, z], "type": "smooth_stone"} for x in range(5) for z in range(3)]
                + [
                    {"pos": [0, 1, 1], "type": "lever", "attached": "down"},
                    {"pos": [1, 1, 1], "type": "dust"},
                    {"pos": [1, 1, 0], "type": "dust"},
                    {"pos": [1, 1, 2], "type": "dust"},
                    {"pos": [2, 1, 0], "type": "repeater", "facing": "east", "delay": 1},
                    {"pos": [2, 1, 2], "type": "repeater", "facing": "east", "delay": 3},
                    {"pos": [3, 1, 0], "type": "dust"},
                    {"pos": [3, 1, 2], "type": "dust"},
                    {"pos": [3, 1, 1], "type": "dust"},
                    {"pos": [4, 1, 1], "type": "lamp"},
                ]
            ),
            "inputs": [{"name": "A", "pos": [0, 1, 1]}],
            "outputs": [{"name": "Y", "pos": [4, 1, 1]}],
        }

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            p_diam = td_p / "diamond.json"
            p_diam.write_text(json.dumps(diamond), encoding="utf-8")
            world_dir = td_p / "world"

            # 1. inject-region + inspect-region
            r_inj = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "inject-region", str(p_diam), str(world_dir), "--origin", "0", "64", "0", "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            inj_j = json.loads(r_inj.stdout)
            self.assertEqual(inj_j["block_count"], 25)

            r_insp = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "inspect-region", str(world_dir), "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            insp_j = json.loads(r_insp.stdout)
            self.assertEqual(insp_j["chunk_count"], 1)
            self.assertEqual(insp_j["DataVersion"], 4189)

            # 2. timing (pass & fail exit codes)
            r_sta_ok = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "timing", str(p_diam), "--target-gt", "8", "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertEqual(json.loads(r_sta_ok.stdout)["critical_path_gt"], 6)

            r_sta_fail = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "timing", str(p_diam), "--target-gt", "4", "--json"],
                capture_output=True, text=True, env=env_cli, check=False,
            )
            self.assertEqual(r_sta_fail.returncode, 1)

            # 3. watch --once
            r_watch = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "watch", str(p_diam), "--once", "--check-loops", "--check-push-chains", "--json"],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            w_j = json.loads(r_watch.stdout)
            self.assertEqual(w_j["iteration"], 1)
            self.assertTrue(w_j["checked"][0]["passed"])
            self.assertEqual(w_j["checked"][0]["critical_path_gt"], 6)

            # 4. test-dir with Wave 19 CI gate flags
            ci_dir = td_p / "ci"
            ci_dir.mkdir()
            (ci_dir / "diamond.json").write_text(json.dumps(diamond), encoding="utf-8")
            r_ci_ok = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "test-dir", str(ci_dir),
                    "--check-loops", "--check-push-chains", "--max-critical-path-gt", "8", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertTrue(json.loads(r_ci_ok.stdout)["passed"])

            r_ci_fail = _subproc.run(
                [
                    _sys.executable, "-m", "rsforge.cli", "test-dir", str(ci_dir),
                    "--max-critical-path-gt", "4", "--json",
                ],
                capture_output=True, text=True, env=env_cli, check=False,
            )
            self.assertEqual(r_ci_fail.returncode, 1)

            # 5. render-svg --netlist --timing-overlay, --footprint, --vcd-diff
            p_nl = td_p / "nl.svg"
            p_fp = td_p / "fp.svg"
            p_vd = td_p / "vd.svg"
            _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "render-svg", str(p_diam), "--netlist", "--timing-overlay", "--out", str(p_nl)],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "render-svg", str(p_diam), "--footprint", "--out", str(p_fp)],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            vcd1 = td_p / "a.vcd"
            vcd2 = td_p / "b.vcd"
            vcd1.write_text("$timescale 50ms $end\n$scope module t $end\n$var wire 1 ! Y $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n#2\n1!\n", encoding="utf-8")
            vcd2.write_text("$timescale 50ms $end\n$scope module t $end\n$var wire 1 ! Y $end\n$upscope $end\n$enddefinitions $end\n#0\n0!\n#4\n1!\n", encoding="utf-8")
            _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "render-svg", "--vcd-diff", str(vcd1), str(vcd2), "--out", str(p_vd)],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertIn("#f59e0b", p_nl.read_text(encoding="utf-8"))
            self.assertIn("<svg", p_fp.read_text(encoding="utf-8"))
            vd_txt = p_vd.read_text(encoding="utf-8")
            self.assertIn("FAIL", vd_txt)
            self.assertIn('class="mm-col"', vd_txt)

        # 6. Strict stdlib-only core hygiene check on python/rsforge/*.py (excluding optional mujoco_bridge.py)
        pkg_dir = Path(__file__).resolve().parents[1] / "rsforge"
        stdlib_names = set(_sys.stdlib_module_names) | {"rsforge"}
        for py_f in sorted(pkg_dir.glob("*.py")):
            if py_f.name == "mujoco_bridge.py":
                continue
            tree = _ast.parse(py_f.read_text(encoding="utf-8"), filename=str(py_f))
            for node in _ast.walk(tree):
                if isinstance(node, _ast.Import):
                    for alias in node.names:
                        top = alias.name.split(".", 1)[0]
                        self.assertIn(top, stdlib_names, f"Non-stdlib import '{top}' in {py_f.name}")
                elif isinstance(node, _ast.ImportFrom):
                    if node.level == 0 and node.module:
                        top = node.module.split(".", 1)[0]
                        self.assertIn(top, stdlib_names, f"Non-stdlib from-import '{top}' in {py_f.name}")

    def test_46_wave19_engine_parity_and_rpcs(self) -> None:
        from rsforge.client import TimelineSession
        from rsforge.mcp_server import RedstoneMcpServer

        # 1. Exact JSON-RPC wire payload verification for all 5 Wave 19 RPCs (works pre- & post-rebuild)
        recorded: List[Tuple[str, Dict[str, Any]]] = []

        class _SpyEngine:
            def call(self, method: str, params: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
                recorded.append((method, dict(params or {})))
                return {"ok": True, "method": method}

            def timeline_open(self, *args: Any, **kwargs: Any) -> Dict[str, Any]:
                return {"timeline_id": 7}

            def timeline_close(self, tid: int) -> Dict[str, Any]:
                return {"closed": tid}

            timeline_launch_lingering = RedstoneEngine.timeline_launch_lingering
            timeline_interact_cauldron = RedstoneEngine.timeline_interact_cauldron
            timeline_harvest_beehive = RedstoneEngine.timeline_harvest_beehive
            timeline_interact_bookshelf = RedstoneEngine.timeline_interact_bookshelf
            timeline_trigger_mob_combat = RedstoneEngine.timeline_trigger_mob_combat

        spy = _SpyEngine()
        with TimelineSession(spy, {"name": "spy", "blocks": []}) as tl_spy:  # type: ignore[arg-type]
            tl_spy.launch_lingering(action="throw", kind="lingering_potion", pos=(1.5, 2.0, 1.5), vel=(0.0, -0.2, 0.0), potion="poison")
            tl_spy.interact_cauldron(pos=(2, 1, 2), action="dip_arrows", potion="healing", arrow_count=16)
            tl_spy.harvest_beehive(pos=(3, 1, 2), tool="shears", source="dispenser")
            tl_spy.interact_bookshelf(pos=(4, 1, 2), slot=2, book="written_book", lectern_action="turn_page", page=3, total_pages=10)
            tl_spy.trigger_mob_combat(entity_id=12, action="cast_spell", target_pos=(5.0, 1.0, 2.0), spell="fangs", deterministic_stun=True)

        self.assertEqual(
            [m for m, _ in recorded],
            [
                "timeline_launch_lingering",
                "timeline_interact_cauldron",
                "timeline_harvest_beehive",
                "timeline_interact_bookshelf",
                "timeline_trigger_mob_combat",
            ],
        )
        self.assertEqual(recorded[0][1]["kind"], "lingering_potion")
        self.assertEqual(recorded[0][1]["potion"], "poison")
        self.assertEqual(recorded[1][1]["arrow_count"], 16)
        self.assertEqual(recorded[2][1]["tool"], "shears")
        self.assertEqual(recorded[3][1]["total_pages"], 10)
        self.assertEqual(recorded[4][1]["spell"], "fangs")
        self.assertTrue(recorded[4][1]["deterministic_stun"])

        # 2. Live Wave 19 Rust engine integration (templates #101..#103 + 5 new RPCs)
        tpl_names = [t["name"] for t in self.engine.list_templates()]
        if len(tpl_names) < 103:
            self.skipTest(
                f"Wave 19 Rust binary has {len(tpl_names)} templates (<103); wire-format checks passed, awaiting engine.exe rebuild."
            )

        for idx_t in (100, 101, 102):
            tpl_19 = self.engine.get_template(tpl_names[idx_t])
            self.assertGreater(len(tpl_19.get("blocks") or []), 0)

        live19_c = (
            CircuitBuilder("w19_live_rpc")
            .floor(0, 0, 8, 6, y=0)
            .block(2, 1, 1, "cauldron")
            .block(4, 1, 1, "beehive", props={"facing": "south", "honey_level": "5"})
            .block(6, 1, 1, "chiseled_bookshelf", props={"facing": "north"})
            .add_mob("evoker", (1.5, 1.0, 3.5))
            .to_dict()
        )
        with self.engine.open_timeline(live19_c, version="bedrock_1_21") as tl19:
            ents19 = tl19.state().get("entities") or []
            ev19 = [e for e in ents19 if e.get("mob") == "evoker" and "id" in e]
            self.assertIsInstance(
                tl19.launch_lingering(action="throw", kind="lingering_potion", pos=(3.5, 2.5, 3.5), vel=(0.0, -0.3, 0.0), potion="poison"),
                dict,
            )
            self.assertIsInstance(
                tl19.interact_cauldron(pos=(2, 1, 1), action="pour_potion", potion="healing"),
                dict,
            )
            self.assertIsInstance(
                tl19.harvest_beehive(pos=(4, 1, 1), tool="shears", source="dispenser"),
                dict,
            )
            self.assertIsInstance(
                tl19.interact_bookshelf(pos=(6, 1, 1), slot=1, book="book"),
                dict,
            )
            if ev19:
                self.assertIsInstance(
                    tl19.trigger_mob_combat(entity_id=int(ev19[0]["id"]), action="cast_evoker_spell", target_pos=(5.0, 1.0, 3.5), spell="fangs_line"),
                    dict,
                )

        with RedstoneMcpServer(mode="code", engine=self.engine) as mcp19:
            for helper_nm in (
                "launch_lingering",
                "interact_cauldron",
                "harvest_beehive",
                "interact_bookshelf",
                "trigger_mob_combat",
            ):
                self.assertTrue(callable(getattr(mcp19._rs_api.timeline, helper_nm, None)))

    def test_47_wave20_schematics_mobs_env_and_diff_patch_dust(self) -> None:
        from rsforge import (
            CircuitBuilder,
            diff_mcfunction_patch,
            export_litematic,
            export_mcfunction,
            export_sponge_schem,
            load_litematic,
            load_mcstructure,
            load_schem,
            load_structure_nbt,
            parse_mcfunction,
            save_mcstructure,
            save_structure_nbt,
        )
        from rsforge.export import diff_mcfunction_patch as export_diff_mcfunction_patch

        # 1. Wave 20 mobs, metadata, projectiles & WorldEnvironment round-trip across ALL 5 formats
        w20_builder = (
            CircuitBuilder("w20_parity_lab")
            .floor(0, 0, 5, 4, y=0)
            .set_environment(
                time_of_day=18000,
                weather="thunder",
                dimension="overworld",
                biome="swamp",
                moon_phase=0,
                witch_hut=True,
                pillager_outpost=True,
            )
            .parrot((0.5, 1.0, 0.5), parrot_tamed=True, parrot_dancing=True, parrot_mimic_kind="creeper", variant="blue")
            .husk((1.5, 1.0, 0.5), hunger_ticks=140, shield_raised_ticks=10)
            .axolotl((2.5, 1.0, 0.5), axolotl_variant=4, axolotl_dry_ticks=25, play_dead_ticks=40)
            .rabbit((3.5, 1.0, 0.5), rabbit_variant=99, rabbit_more_carrot_ticks=30)
            .allay((4.5, 1.0, 0.5), allay_dancing=True, allay_duplication_cooldown=120)
            .add_entity("arrow", (1.5, 2.0, 1.5), vel=(1.2, 0.0, 0.0), arrow_piercing=4, arrow_is_spectral=True)
            .add_entity(
                "trident",
                (2.5, 2.0, 1.5),
                vel=(0.8, 0.1, 0.0),
                trident_impaling=5,
                trident_loyalty=3,
                trident_owner_pos=[0.5, 1.5, 0.5],
            )
        )
        w20_c = w20_builder.to_dict()
        self.assertEqual(w20_c["environment"]["biome"], "swamp")
        self.assertEqual(w20_c["environment"]["moon_phase"], 0)
        self.assertTrue(w20_c["environment"]["witch_hut"])
        self.assertTrue(w20_c["environment"]["pillager_outpost"])

        # Fluent env setters & from_cannon_result
        b_env = CircuitBuilder("env_helpers").set_biome("deep_dark").set_moon_phase(11).set_structures(witch_hut=True, pillager_outpost=False)
        env_d = b_env.to_dict()["environment"]
        self.assertEqual(env_d["biome"], "deep_dark")
        self.assertEqual(env_d["moon_phase"], 3)
        self.assertTrue(env_d["witch_hut"])
        self.assertFalse(env_d["pillager_outpost"])

        b_from_can = CircuitBuilder.from_cannon_result({"best_circuit": w20_c, "best_dist": 0.5})
        self.assertEqual(b_from_can.name, "w20_parity_lab")
        with self.assertRaises(ValueError):
            CircuitBuilder.from_cannon_result({"best_dist": 1.0})

        def _assert_w20_roundtrip(loaded: Dict[str, Any], fmt_lbl: str) -> None:
            env = loaded.get("environment") or {}
            self.assertEqual(env.get("biome"), "swamp", fmt_lbl)
            self.assertEqual(env.get("moon_phase"), 0, fmt_lbl)
            self.assertTrue(env.get("witch_hut"), fmt_lbl)
            self.assertTrue(env.get("pillager_outpost"), fmt_lbl)

            by_k: Dict[str, Dict[str, Any]] = {}
            for e in loaded.get("entities") or []:
                k = e.get("mob") if e.get("type") == "mob" else e.get("type")
                by_k[str(k)] = e
            for req_k in ("parrot", "husk", "axolotl", "rabbit", "allay", "arrow", "trident"):
                self.assertIn(req_k, by_k, f"{fmt_lbl}: missing {req_k}")

            self.assertTrue(by_k["parrot"].get("parrot_tamed"), fmt_lbl)
            self.assertTrue(by_k["parrot"].get("parrot_dancing"), fmt_lbl)
            self.assertEqual(by_k["parrot"].get("parrot_mimic_kind"), "creeper", fmt_lbl)
            self.assertEqual(by_k["husk"].get("shield_raised_ticks"), 10, fmt_lbl)
            self.assertEqual(by_k["husk"].get("hunger_ticks"), 140, fmt_lbl)
            self.assertEqual(by_k["axolotl"].get("axolotl_variant"), 4, fmt_lbl)
            self.assertEqual(by_k["axolotl"].get("variant"), "blue", fmt_lbl)
            self.assertEqual(by_k["rabbit"].get("rabbit_variant"), 99, fmt_lbl)
            self.assertTrue(by_k["allay"].get("allay_dancing"), fmt_lbl)
            self.assertEqual(by_k["arrow"].get("arrow_piercing"), 4, fmt_lbl)
            self.assertTrue(by_k["arrow"].get("arrow_is_spectral"), fmt_lbl)
            self.assertEqual(by_k["trident"].get("trident_impaling"), 5, fmt_lbl)
            self.assertEqual(by_k["trident"].get("trident_loyalty"), 3, fmt_lbl)

        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            p_lit = td_p / "w20.litematic"
            export_litematic(w20_c, p_lit)
            _assert_w20_roundtrip(load_litematic(p_lit), "litematic")

            p_sch = td_p / "w20.schem"
            export_sponge_schem(w20_c, p_sch, version=3)
            sch_loaded = load_schem(p_sch)
            _assert_w20_roundtrip(sch_loaded, "schem_v3")
            self.assertIn("minecraft:swamp", (sch_loaded.get("biomes") or {}).get("unique", []))

            p_nbt = td_p / "w20.nbt"
            save_structure_nbt(w20_c, p_nbt)
            _assert_w20_roundtrip(load_structure_nbt(p_nbt), "structure_nbt")

            mcf_txt = export_mcfunction(w20_c, include_nbt=True)
            assert isinstance(mcf_txt, str)
            self.assertIn("# rsforge:environment ", mcf_txt)
            self.assertIn("minecraft:spectral_arrow", mcf_txt)
            _assert_w20_roundtrip(parse_mcfunction(mcf_txt, name="w20_mcf"), "mcfunction")

            p_mcs = td_p / "w20.mcstructure"
            save_mcstructure(w20_c, p_mcs)
            _assert_w20_roundtrip(load_mcstructure(p_mcs), "mcstructure")

        # 2. diff_mcfunction_patch computes exact post-patch dust sides (both dsl & export entrypoints)
        before_c = {
            "name": "dust_before",
            "blocks": [
                {"pos": [0, 0, 0], "type": "smooth_stone"},
                {"pos": [1, 0, 0], "type": "smooth_stone"},
                {"pos": [2, 0, 0], "type": "smooth_stone"},
                {"pos": [0, 1, 0], "type": "dust"},
            ],
        }
        after_c = {
            "name": "dust_after",
            "blocks": [
                {"pos": [0, 0, 0], "type": "smooth_stone"},
                {"pos": [1, 0, 0], "type": "smooth_stone"},
                {"pos": [2, 0, 0], "type": "smooth_stone"},
                {"pos": [2, 1, 0], "type": "smooth_stone"},
                {"pos": [0, 1, 0], "type": "dust"},
                {"pos": [1, 1, 0], "type": "dust"},
                {"pos": [2, 2, 0], "type": "dust"},
            ],
        }
        patch_dsl = diff_mcfunction_patch(before_c, after_c)
        patch_exp = export_diff_mcfunction_patch(before_c, after_c)
        self.assertEqual(patch_dsl, patch_exp)
        # (0,1,0) changed from isolated cross to E-W line; (1,1,0) climbs onto (2,1,0)->(2,2,0) with east=up!
        self.assertIn("setblock ~0 ~1 ~0 minecraft:redstone_wire[east=side,north=none,south=none,west=side,power=0]", patch_dsl)
        self.assertIn("setblock ~1 ~1 ~0 minecraft:redstone_wire[east=up,north=none,south=none,west=side,power=0]", patch_dsl)
        self.assertIn("setblock ~2 ~2 ~0 minecraft:redstone_wire[east=side,north=none,south=none,west=side,power=0]", patch_dsl)

    def test_48_wave20_visualizer_sta_markdown_and_html_report(self) -> None:
        from rsforge import (
            analyze_timing_paths,
            format_cannon_report,
            format_mace_report,
            render_html_report,
            sta_markdown,
        )

        def _assert_no_emojis(text: str, label: str) -> None:
            for ch in text:
                cp = ord(ch)
                self.assertFalse(
                    (0x1F300 <= cp <= 0x1FAFF) or (0x2600 <= cp <= 0x27BF),
                    f"Emoji U+{cp:04X} found in {label}",
                )

        diamond = {
            "name": "w20_sta_diamond",
            "blocks": [
                {"pos": [0, 0, 1], "type": "lever", "attached": "down", "powered": False},
                {"pos": [1, 0, 1], "type": "dust"},
                {"pos": [1, 0, 0], "type": "dust"},
                {"pos": [1, 0, 2], "type": "dust"},
                {"pos": [2, 0, 0], "type": "repeater", "facing": "east", "delay": 1},
                {"pos": [2, 0, 2], "type": "repeater", "facing": "east", "delay": 3},
                {"pos": [3, 0, 0], "type": "dust"},
                {"pos": [3, 0, 2], "type": "dust"},
                {"pos": [3, 0, 1], "type": "dust"},
                {"pos": [4, 0, 1], "type": "lamp"},
            ],
            "inputs": [{"name": "A", "pos": [0, 0, 1]}],
            "outputs": [{"name": "Y", "pos": [4, 0, 1]}],
        }
        sta = analyze_timing_paths(diamond, target_gt=8)
        md_sta = sta_markdown(sta)
        self.assertIn("### Static Timing Analysis", md_sta)
        self.assertIn("`6 GT`", md_sta)
        self.assertIn("PASS", md_sta)
        self.assertIn("Reconvergent Skew Warnings", md_sta)
        self.assertIn("| `A->Y` |", md_sta)
        _assert_no_emojis(md_sta, "sta_markdown")

        cannon_res = {
            "initial_dist": 18.4,
            "best_dist": 4.2,
            "best_impact_pos": [31.2, 2.0, 1.5],
            "self_damage": 0,
            "evaluations": 16,
            "out_of_reach": True,
            "out_of_reach_reason": "Target at 35.4 b exceeds max observed cannon range 31.2 b.",
            "furthest_impact_pos": [31.2, 2.0, 1.5],
            "furthest_range": 31.2,
            "exhaustive_used": True,
            "changes": [
                {"pos": [3, 1, 1], "before": "air", "after": "tnt"},
                {"pos": [4, 1, 0], "before": "repeater(east, delay=2)", "after": "repeater(east, delay=4)"},
            ],
            "shots": [
                {"evaluation": 1, "impact_pos": [17.0, 2.0, 1.5], "miss": 18.4, "self_damage": 0, "accepted": True},
                {"evaluation": 2, "impact_pos": [24.0, 2.0, 1.5], "miss": 11.4, "self_damage": 0, "accepted": True},
                {"evaluation": 3, "impact_pos": [22.0, 2.0, 1.5], "miss": 13.4, "self_damage": 0, "accepted": False},
                {"evaluation": 4, "impact_pos": [31.2, 2.0, 1.5], "miss": 4.2, "self_damage": 0, "accepted": True},
            ],
        }
        md_can = format_cannon_report(cannon_res)
        self.assertIn("OUT OF REACH", md_can)
        self.assertIn("repeater(east, delay=4)", md_can)
        self.assertIn("Logged Shots", md_can)
        _assert_no_emojis(md_can, "format_cannon_report")

        mace_res = {
            "target_health": 20.0,
            "armor": 20.0,
            "toughness": 12.0,
            "protection_points": 16,
            "critical": True,
            "max_height": 32,
            "best_choice": "breach_4",
            "best_min_one_shot_height": 11,
            "loadouts": [
                {"name": "none", "density_level": 0, "breach_level": 0, "min_one_shot_height": 28, "min_one_shot_fall_distance": 26.4, "damage_at_min_height": 20.5, "damage_at_max_height": 23.1},
                {"name": "breach_4", "density_level": 0, "breach_level": 4, "min_one_shot_height": 11, "min_one_shot_fall_distance": 10.1, "damage_at_min_height": 21.4, "damage_at_max_height": 48.2},
                {"name": "density_5", "density_level": 5, "breach_level": 0, "min_one_shot_height": 14, "min_one_shot_fall_distance": 13.2, "damage_at_min_height": 20.8, "damage_at_max_height": 54.0},
            ],
            "damage_curve": [
                {"height": h, "airborne_fall_distance": float(h - 0.6), "none": h * 0.75, "breach_4": h * 1.95, "density_5": h * 1.6, "best_damage": max(h * 1.95, h * 1.6)}
                for h in range(2, 33)
            ],
        }
        md_mace = format_mace_report(mace_res)
        self.assertIn("breach_4", md_mace)
        self.assertIn("11 blocks", md_mace)
        self.assertIn("Damage Curve Samples", md_mace)
        _assert_no_emojis(md_mace, "format_mace_report")

        world_opt_res = {
            "objective": "crop_layout",
            "evaluations": 1500,
            "blocks_changed": 42,
            "initial_crop_layout": {"ripe_crops_per_hour": 12.5, "planted_crops": 20, "wheat_count": 20, "carrot_count": 0, "water_count": 1, "empty_farmland_count": 4, "hydrated_crops": 16, "penalized_crops": 20},
            "best_crop_layout": {"ripe_crops_per_hour": 31.8, "planted_crops": 36, "wheat_count": 18, "carrot_count": 18, "water_count": 1, "empty_farmland_count": 0, "hydrated_crops": 36, "penalized_crops": 0},
            "history": [
                {"evaluation": 0, "score": 12.5, "metric": 12.5, "note": "initial"},
                {"evaluation": 400, "score": 24.0, "metric": 24.0, "note": "alternating_rows"},
                {"evaluation": 1200, "score": 31.8, "metric": 31.8, "note": "optimal_hydration"},
            ],
        }

        html_full = render_html_report(
            diamond,
            cannon_result=cannon_res,
            mace_result=mace_res,
            world_opt_result=world_opt_res,
        )
        self.assertNotIn("http://", html_full.lower())
        self.assertNotIn("https://", html_full.lower())
        self.assertIn('id="sec-cannon"', html_full)
        self.assertIn('id="cannon-out-of-reach"', html_full)
        self.assertIn('id="svg-cannon"', html_full)
        self.assertIn('id="sec-mace"', html_full)
        self.assertIn('id="svg-mace"', html_full)
        self.assertIn("1-SHOT THRESHOLD", html_full)
        self.assertIn('id="sec-world-opt"', html_full)
        self.assertIn('id="svg-world-opt"', html_full)
        self.assertIn("31.8", html_full)
        _assert_no_emojis(html_full, "render_html_report_wave20")

        # Empty-circuit Mace report must also render cleanly with zero errors
        html_mace_only = render_html_report({"name": "mace_only", "blocks": []}, include_footprint=False, mace_result=mace_res)
        self.assertIn('id="sec-mace"', html_mace_only)
        self.assertNotIn("http://", html_mace_only.lower())
        _assert_no_emojis(html_mace_only, "render_html_report_mace_only")

    def test_49_wave20_mcp_catalog_legacy_settle_cli_and_hygiene(self) -> None:
        import ast as _ast
        import os as _os
        import subprocess as _subproc
        import sys as _sys
        from rsforge.cli import build_parser
        from rsforge.mcp_server import API_CATALOG, TOOLS, RedstoneMcpServer

        # 1. API_CATALOG Wave 20 completeness
        cat_by_name = {entry["name"]: entry for entry in API_CATALOG}
        self.assertIn("optimize.mace_loadout", cat_by_name)
        mace_params = cat_by_name["optimize.mace_loadout"]["params"]
        for k in ("target_health", "armor", "armor_toughness", "protection", "max_height", "allow_crit"):
            self.assertIn(k, mace_params)

        can_entry = cat_by_name["optimize.tnt_cannon"]
        for k in ("max_charge_tnt", "min_charge_tnt", "restarts", "exhaustive", "max_shots_logged", "reach_tolerance"):
            self.assertIn(k, can_entry["params"])
        for rk in ("out_of_reach", "out_of_reach_reason", "furthest_impact_pos", "furthest_range", "exhaustive_used", "changes", "shots"):
            self.assertIn(rk, can_entry["returns"])

        wo_entry = cat_by_name["world.optimize"]
        for obj_nm in ("spawn_proof", "min_lights", "mob_farm", "mob_farm_patch", "crop_layout"):
            self.assertIn(obj_nm, wo_entry["params"]["objective"])
        self.assertIn("allow_replace_blocks", wo_entry["params"])
        self.assertIn("steps=None", wo_entry["signature"])
        for rk in ("initial_crop_layout", "best_crop_layout", "initial_min_lights", "best_min_lights", "history"):
            self.assertIn(rk, wo_entry["returns"])

        for w20_tl in (
            "timeline.feed_mob",
            "timeline.bucket_mob",
            "timeline.launch_trident",
            "timeline.shoot_crossbow",
            "timeline.set_environment",
        ):
            self.assertIn(w20_tl, cat_by_name)
        self.assertIn("is_axe", cat_by_name["timeline.damage_mob"]["params"])
        self.assertIn("shield_raised", cat_by_name["timeline.equip_mob"]["params"])

        # 2. Legacy MCP tool schemas & handlers omit hardcoded settle_ticks=24 when unset
        tools_by_name = {t["name"]: t for t in TOOLS}
        for tname in (
            "rs_verify_truth_table",
            "rs_verify_symbolic_sat",
            "rs_verify_hazards",
            "rs_hill_climb",
            "rs_verify_cross_version",
        ):
            prop = tools_by_name[tname]["inputSchema"]["properties"]["settle_ticks"]
            self.assertNotIn("default", prop, f"{tname} still has hardcoded settle_ticks default")

        recorded_settle: Dict[str, Any] = {}

        class _SettleSpyEngine:
            def close(self) -> None:
                pass

            def render_ascii(self, c: Any) -> Dict[str, Any]:
                return {"ascii": ""}

            def verify_truth_table(self, c: Any, spec: str, settle_ticks: Any = None, **kw: Any) -> Dict[str, Any]:
                recorded_settle["truth_table"] = settle_ticks
                return {"verified": True}

            def verify_symbolic_sat(self, c: Any, spec: str, settle_ticks: Any = None, **kw: Any) -> Dict[str, Any]:
                recorded_settle["sat"] = settle_ticks
                return {"verified": True}

            def verify_hazards(self, c: Any, settle_ticks: Any = None, **kw: Any) -> Dict[str, Any]:
                recorded_settle["hazards"] = settle_ticks
                return {"hazard_free": True}

            def hill_climb(self, c: Any, settle_ticks: Any = None, **kw: Any) -> Dict[str, Any]:
                recorded_settle["hill_climb"] = settle_ticks
                return {
                    "elapsed_ms": 1.0, "evaluations": 1, "pruned_blocks": 0,
                    "initial_metrics": {}, "best_metrics": {}, "pareto_front": [], "best_circuit": dict(c),
                }

            def verify_cross_version(self, c: Any, spec: str, settle_ticks: Any = None, **kw: Any) -> Dict[str, Any]:
                recorded_settle["cross_version"] = settle_ticks
                return {"entries": []}

            def optimize_mace_loadout(self, **kw: Any) -> Dict[str, Any]:
                recorded_settle["mace"] = kw
                return {"best_choice": "breach_4"}

        with RedstoneMcpServer(mode="full", engine=_SettleSpyEngine()) as legacy_mcp:  # type: ignore[arg-type]
            legacy_mcp.circuits["c1"] = {"name": "c1", "blocks": [], "inputs": [], "outputs": []}
            legacy_mcp.call_tool("rs_verify_truth_table", {"circuit_id": "c1", "spec": "Y = A"})
            legacy_mcp.call_tool("rs_verify_symbolic_sat", {"circuit_id": "c1", "spec": "Y = A"})
            legacy_mcp.call_tool("rs_verify_hazards", {"circuit_id": "c1"})
            legacy_mcp.call_tool("rs_hill_climb", {"circuit_id": "c1", "spec": "Y = A"})
            legacy_mcp.call_tool("rs_verify_cross_version", {"circuit_id": "c1", "spec": "Y = A"})
            legacy_mcp.call_tool("rs_optimize_mace_loadout", {"armor_toughness": 8.0, "allow_crit": False})

        for k in ("truth_table", "sat", "hazards", "hill_climb", "cross_version"):
            self.assertIsNone(recorded_settle[k], f"Legacy handler {k} did not pass settle_ticks=None")
        self.assertEqual(recorded_settle["mace"]["toughness"], 8.0)
        self.assertFalse(recorded_settle["mace"]["critical"])

        # 3. CLI argparse parity for mace, cannon, spawn-proof / world-optimize, cross-verify, timing
        parser = build_parser()
        a_mace = parser.parse_args(["mace", "--health", "40", "--armor", "16", "--toughness", "8", "--protection", "12", "--max-height", "48", "--no-crit", "--markdown", "--out-html", "m.html"])
        self.assertEqual(a_mace.cmd, "mace")
        self.assertEqual(a_mace.health, 40.0)
        self.assertTrue(a_mace.no_crit)
        self.assertTrue(a_mace.markdown)
        self.assertEqual(a_mace.out_html, "m.html")

        a_can = parser.parse_args([
            "cannon", "tnt_cannon", "--aim", "20", "2", "1", "--fire-port", "GO", "--total-ticks", "120",
            "--seed", "99", "--min-charge-tnt", "2", "--max-charge-tnt", "5", "--restarts", "4",
            "--exhaustive", "--reach-tolerance", "2.5", "--max-shots-logged", "32",
            "--out-json", "c.json", "--out-litematic", "c.litematic", "--out-mcfunction", "c.mcfunction", "--out-html", "c.html",
        ])
        self.assertEqual(a_can.fire_port, "GO")
        self.assertEqual(a_can.min_charge_tnt, 2)
        self.assertEqual(a_can.max_charge_tnt, 5)
        self.assertTrue(a_can.exhaustive)
        self.assertEqual(a_can.reach_tolerance, 2.5)
        self.assertEqual(a_can.out_html, "c.html")

        a_wo = parser.parse_args(["world-optimize", "dark_room", "--objective", "crop_layout", "--allow-replace-blocks", "--biome", "swamp", "--moon-phase", "0", "--witch-hut"])
        self.assertEqual(a_wo.cmd, "world-optimize")
        self.assertEqual(a_wo.objective, "crop_layout")
        self.assertIsNone(a_wo.steps)
        self.assertTrue(a_wo.allow_replace_blocks)
        self.assertEqual(a_wo.biome, "swamp")
        self.assertTrue(a_wo.witch_hut)

        a_cv = parser.parse_args(["cross-verify", "xor_gate", "--spec", "Y = A ^ B", "--versions", "java_1_21_4,bedrock_1_21", "--settle", "30", "--no-drc"])
        self.assertEqual(a_cv.versions, "java_1_21_4,bedrock_1_21")
        self.assertEqual(a_cv.settle, 30)
        self.assertTrue(a_cv.no_drc)

        a_ti = parser.parse_args(["timing", "xor_gate", "--sta-md", "--out-html", "t.html"])
        self.assertTrue(a_ti.sta_md)
        self.assertEqual(a_ti.out_html, "t.html")

        # Subprocess CLI verification for timing --sta-md --out-html (offline) + mace --json --out-html
        env_cli = dict(_os.environ)
        env_cli["PYTHONPATH"] = str(Path(__file__).resolve().parents[1])
        with tempfile.TemporaryDirectory() as td:
            td_p = Path(td)
            p_circ = td_p / "tiny.json"
            p_circ.write_text(
                json.dumps({
                    "name": "tiny_sta",
                    "blocks": [
                        {"pos": [0, 0, 0], "type": "lever", "attached": "down"},
                        {"pos": [1, 0, 0], "type": "repeater", "facing": "east", "delay": 2},
                        {"pos": [2, 0, 0], "type": "lamp"},
                    ],
                    "inputs": [{"name": "A", "pos": [0, 0, 0]}],
                    "outputs": [{"name": "Y", "pos": [2, 0, 0]}],
                }),
                encoding="utf-8",
            )
            p_sta_html = td_p / "sta.html"
            r_sta = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "timing", str(p_circ), "--sta-md", "--out-html", str(p_sta_html)],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            self.assertIn("### Static Timing Analysis", r_sta.stdout)
            self.assertTrue(p_sta_html.exists())
            self.assertIn('id="card-sta"', p_sta_html.read_text(encoding="utf-8"))

            p_mace_html = td_p / "mace.html"
            r_mace = _subproc.run(
                [_sys.executable, "-m", "rsforge.cli", "mace", "--health", "20", "--max-height", "32", "--json", "--out-html", str(p_mace_html)],
                capture_output=True, text=True, env=env_cli, check=True,
            )
            mace_j = json.loads(r_mace.stdout)
            self.assertIn("best_choice", mace_j)
            self.assertIn("damage_curve", mace_j)
            self.assertTrue(p_mace_html.exists())
            self.assertIn('id="sec-mace"', p_mace_html.read_text(encoding="utf-8"))

        # 4. Strict stdlib-only & zero-emoji hygiene across python/rsforge/*.py
        pkg_dir = Path(__file__).resolve().parents[1] / "rsforge"
        stdlib_names = set(_sys.stdlib_module_names) | {"rsforge"}
        for py_f in sorted(pkg_dir.glob("*.py")):
            src = py_f.read_text(encoding="utf-8")
            for ch in src:
                cp = ord(ch)
                self.assertFalse(
                    (0x1F300 <= cp <= 0x1FAFF) or (0x2600 <= cp <= 0x27BF),
                    f"Emoji U+{cp:04X} found in {py_f.name}",
                )
            if py_f.name == "mujoco_bridge.py":
                continue
            tree = _ast.parse(src, filename=str(py_f))
            for node in _ast.walk(tree):
                if isinstance(node, _ast.Import):
                    for alias in node.names:
                        top = alias.name.split(".", 1)[0]
                        self.assertIn(top, stdlib_names, f"Non-stdlib import '{top}' in {py_f.name}")
                elif isinstance(node, _ast.ImportFrom):
                    if node.level == 0 and node.module:
                        top = node.module.split(".", 1)[0]
                        self.assertIn(top, stdlib_names, f"Non-stdlib from-import '{top}' in {py_f.name}")

    def test_50_wave20_rpcs_templates_and_zero_floating_diodes(self) -> None:
        from rsforge.client import TimelineSession
        from rsforge.mcp_server import RedstoneMcpServer

        # 1. Exact JSON-RPC wire payload verification for all 5 Wave 20 RPCs + axe/shield options
        recorded: List[Tuple[str, Dict[str, Any]]] = []

        class _SpyEngine20:
            def call(self, method: str, params: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
                recorded.append((method, dict(params or {})))
                return {"ok": True, "method": method}

            def timeline_open(self, *args: Any, **kwargs: Any) -> Dict[str, Any]:
                return {"timeline_id": 20}

            def timeline_close(self, tid: int) -> Dict[str, Any]:
                return {"closed": tid}

            def close(self) -> None:
                pass

            timeline_feed_mob = RedstoneEngine.timeline_feed_mob
            timeline_bucket_mob = RedstoneEngine.timeline_bucket_mob
            timeline_launch_trident = RedstoneEngine.timeline_launch_trident
            timeline_shoot_crossbow = RedstoneEngine.timeline_shoot_crossbow
            timeline_set_environment = RedstoneEngine.timeline_set_environment
            timeline_damage_mob = RedstoneEngine.timeline_damage_mob
            timeline_equip_mob = RedstoneEngine.timeline_equip_mob

        spy = _SpyEngine20()
        with TimelineSession(spy, {"name": "spy20", "blocks": []}) as tl_spy:  # type: ignore[arg-type]
            tl_spy.feed_mob(entity_id=3, item="amethyst_shard")
            tl_spy.bucket_mob(action="release", pos=(2.5, 1.0, 2.5), mob_type="axolotl", variant="blue")
            tl_spy.launch_trident(pos=(0.5, 1.5, 0.5), vel=(1.0, 0.1, 0.0), impaling=5, loyalty=3, channeling=True, owner_pos=(0.5, 1.5, 0.5))
            tl_spy.shoot_crossbow(pos=(0.5, 1.5, 0.5), vel=(2.0, 0.0, 0.0), piercing=4, spectral=True, arrow_effect="poison", on_fire=True)
            tl_spy.set_environment(biome="swamp", moon_phase=0, weather="rain", time_of_day=18000, difficulty="hard", witch_hut=True, pillager_outpost=False, player_pos=(4.0, 1.0, 4.0), player_mending_damage=12)
            tl_spy.equip_mob(entity_id=5, item="shield", shield_raised=True)
            tl_spy.damage_mob(entity_id=5, amount=6.0, is_axe=True)

        self.assertEqual(
            [m for m, _ in recorded],
            [
                "timeline_feed_mob",
                "timeline_bucket_mob",
                "timeline_launch_trident",
                "timeline_shoot_crossbow",
                "timeline_set_environment",
                "timeline_equip_mob",
                "timeline_damage_mob",
            ],
        )
        self.assertEqual(recorded[0][1]["item"], "amethyst_shard")
        self.assertEqual(recorded[1][1]["variant"], 4)
        self.assertEqual(recorded[2][1]["impaling"], 5)
        self.assertEqual(recorded[2][1]["loyalty"], 3)
        self.assertTrue(recorded[2][1]["channeling"])
        self.assertEqual(recorded[3][1]["piercing"], 4)
        self.assertTrue(recorded[3][1]["spectral"])
        self.assertEqual(recorded[4][1]["biome"], "swamp")
        self.assertEqual(recorded[4][1]["moon_phase"], 0)
        self.assertTrue(recorded[4][1]["witch_hut"])
        self.assertEqual(recorded[4][1]["player_mending_damage"], 12)
        self.assertTrue(recorded[5][1]["shield_raised"])
        self.assertTrue(recorded[6][1]["is_axe"])

        # Code-Mode MCP rs.timeline.* exposes all 5 Wave 20 helpers
        with RedstoneMcpServer(mode="code", engine=spy) as mcp20:  # type: ignore[arg-type]
            for h_nm in ("feed_mob", "bucket_mob", "launch_trident", "shoot_crossbow", "set_environment"):
                self.assertTrue(callable(getattr(mcp20._rs_api.timeline, h_nm, None)), f"rs.timeline missing {h_nm}")

        # 2. Live Wave 20 Rust engine integration (#104-#106 templates + 5 RPCs + 0 floating diodes across all 106)
        tpl_list = self.engine.list_templates()
        tpl_names = [t["name"] for t in tpl_list]
        if len(tpl_names) < 106:
            self.skipTest(
                f"Wave 20 Rust binary has {len(tpl_names)} templates (<106); wire-format & MCP checks passed, awaiting rsforge.exe rebuild."
            )

        for req_tpl, req_ports in (
            ("jukebox_allay_parrot_duplicator", ("PLAY_DISC", "JUKEBOX_IDLE_TORCH", "RABBIT_RAID_DETECTED", "CORAL_DRIED")),
            ("axolotl_guardian_trident_arena", ("DISPENSE_AXOLOTL", "FIRE_SPECTRAL", "TARGET_HIT")),
            ("swamp_husk_snowgolem_biome_lab", ("HARVEST_COCOA", "COCOA_BARREL")),
        ):
            self.assertIn(req_tpl, tpl_names)
            tc = self.engine.get_template(req_tpl)
            self.assertGreater(len(tc.get("blocks") or []), 0)
            p_names = {p["name"] for p in (tc.get("inputs") or []) + (tc.get("outputs") or [])}
            for rp in req_ports:
                self.assertIn(rp, p_names, f"{req_tpl} missing port {rp}")

        # Zero floating diodes (repeater/comparator/dust) across all 106 templates
        for tname in tpl_names:
            tc = self.engine.get_template(tname)
            drc_r = self.engine.drc(tc)
            floating = [
                iss for iss in (drc_r.get("issues") or [])
                if "floating" in str(iss.get("code", "")).lower() or "floating" in str(iss.get("message", "")).lower()
            ]
            self.assertEqual(floating, [], f"Template {tname} has floating diode/dust DRC issue: {floating}")

        # Live Wave 20 RPC round-trip
        live20 = (
            CircuitBuilder("w20_live_rpcs")
            .floor(0, 0, 8, 6, y=0)
            .parrot((1.5, 1.0, 1.5))
            .axolotl((2.5, 1.0, 1.5), axolotl_variant=4)
            .husk((5.5, 1.0, 1.5))
            .to_dict()
        )
        with self.engine.open_timeline(live20) as tl20:
            ents = tl20.state().get("entities") or []
            parrots = [e for e in ents if e.get("mob") == "parrot" and "id" in e]
            axolotls = [e for e in ents if e.get("mob") == "axolotl" and "id" in e]
            if parrots:
                self.assertTrue(tl20.feed_mob(int(parrots[0]["id"]), "wheat_seeds").get("ok"))
            if axolotls:
                scoop = tl20.bucket_mob(action="scoop", entity_id=int(axolotls[0]["id"]))
                self.assertTrue(scoop.get("ok"))
                rel = tl20.bucket_mob(action="release", pos=(2.5, 1.0, 2.5), mob_type="axolotl", variant=4)
                self.assertTrue(rel.get("ok"))
            self.assertTrue(tl20.launch_trident(pos=(0.5, 1.5, 1.5), vel=(1.0, 0.0, 0.0), impaling=5, loyalty=3, owner_pos=(0.5, 1.5, 1.5)).get("ok"))
            self.assertTrue(tl20.shoot_crossbow(pos=(0.5, 1.5, 2.5), vel=(1.5, 0.0, 0.0), piercing=4, spectral=True).get("ok"))
            env_r = tl20.set_environment(biome="swamp", moon_phase=0, witch_hut=True)
            self.assertTrue(env_r.get("ok"))
            self.assertEqual(env_r.get("biome"), "swamp")
            self.assertEqual(env_r.get("moon_phase"), 0)


if __name__ == "__main__":
    unittest.main(verbosity=2)
