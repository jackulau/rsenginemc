"""40-Probe Vanilla Minecraft Java 1.21.4 Quirk Torture Suite (Differential Oracle: Rust RedstoneForge vs. Mojang server-1.21.4.jar!).

Hunts down every subtle redstone divergence between Rust RedstoneForge and Mojang's REAL Java 1.21.4 server:
  - Group A: Exact conductivity matrix of 14 Minecraft blocks (Copper Bulb, Slime, Honey, Glass, TopSlab, Glowstone, Target, Lamp, Observer, Piston, SoulSand, SeaLantern, Ice, PackedIce)
  - Group B: Strong vs. Weak power, wire cutting, upward-only diodes, dust redirection, wall torch geometry
  - Group C: Comparator side-inputs (RedstoneBlock, Lever, Torch!), through-solid signal-14 vs 15 override, Copper Bulb through-solid read, Repeater locking & pulse extension
  - Group D: Exact tick-by-tick timing (Lamp 0/4 GT, Copper Bulb delay), 4-GT retract vs 2-GT spit, Glazed Terracotta, 12-vs-13 push limit, push-to-break dust, QC/BUD, piston-moved Observer, Torch on RedstoneBlock!
"""

from __future__ import annotations
import argparse
import json
import sys
import time
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Tuple

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "python"))

from rsforge import (
    CircuitBuilder,
    MinecraftServer,
    MineflayerBot,
    RconClient,
    RedstoneEngine,
    configure_headed_studio,
    frame_headed_camera,
    prep_lab_pad,
    show_actionbar,
    show_title,
    wait_for_headed_client,
)
from rsforge.mc_server import deploy_circuit, read_live_output, set_live_input, tick_step_and_sync


def floor_pad(b: CircuitBuilder, x0: int, z0: int, x1: int, z1: int) -> None:
    for x in range(x0, x1 + 1):
        for z in range(z0, z1 + 1):
            b.solid(x, 0, z)


def make_conductivity_circuit(name: str, test_blk: Dict[str, Any]) -> Dict[str, Any]:
    """Lever(0,1,0) -> Repeater(1,1,0, East) -> TestBlock(2,1,0) -> Dust(3,1,0) -> Lamp(4,1,0)?
    Even cleaner: read Dust(3,1,0) analog power (15 if conductor, 0 if non-conductor!)."""
    b = CircuitBuilder(name)
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down", powered=False)
    b.repeater(1, 1, 0, facing="east", delay=1)
    b.set(2, 1, 0, test_blk)
    b.dust(3, 1, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("Y", 3, 1, 0, kind="analog")
    return b.build()


def make_diode_circuit(name: str, step_blk: Dict[str, Any]) -> Dict[str, Any]:
    b = CircuitBuilder(name)
    floor_pad(b, 0, 0, 3, 0)
    b.lever(0, 1, 0, attached="down", powered=False)
    b.dust(1, 1, 0)
    b.set(2, 1, 0, step_blk)
    b.dust(2, 2, 0)
    b.set(3, 1, 0, step_blk)
    b.lever(3, 2, 0, attached="down", powered=False)
    b.input_port("BOT_IN", 0, 1, 0)
    b.input_port("TOP_IN", 3, 2, 0)
    b.output_port("BOT_OUT", 1, 1, 0)
    b.output_port("TOP_OUT", 2, 2, 0)
    return b.build()


def build_all_probes() -> List[Dict[str, Any]]:
    probes: List[Dict[str, Any]] = []

    # ==========================================================================
    # GROUP A: Block Conductivity Matrix (14 blocks!)
    # ==========================================================================
    cond_blocks = [
        ("cond_smooth_stone", {"type": "smooth_stone"}),
        ("cond_copper_bulb", {"type": "copper_bulb", "lit": False, "powered": False}),
        ("cond_slime", {"type": "slime"}),
        ("cond_honey", {"type": "honey"}),
        ("cond_glass", {"type": "glass"}),
        ("cond_top_slab", {"type": "top_slab"}),
        ("cond_glowstone", {"type": "glowstone"}),
        ("cond_target", {"type": "target", "power": 0}),
        ("cond_lamp", {"type": "lamp", "lit": False}),
        ("cond_observer", {"type": "observer", "facing": "north", "powered": False}),
        ("cond_piston", {"type": "piston", "facing": "north", "extended": False}),
        ("cond_soul_sand", {"type": "soul_sand"}),
        ("cond_sea_lantern", {"type": "sea_lantern"}),
        ("cond_ice", {"type": "ice"}),
        ("cond_packed_ice", {"type": "packed_ice"}),
    ]
    for pname, blk in cond_blocks:
        probes.append({
            "name": pname,
            "kind": "vectors",
            "circuit": make_conductivity_circuit(pname, blk),
            "vectors": [{"A": 0}, {"A": 1}],
            "settle": 12,
        })

    # ==========================================================================
    # GROUP B: Strong vs. Weak Power, Wire Cutting, Diodes, Torch Geometry
    # ==========================================================================
    # 16. Weak dust -> Solid -> Dust (MUST NOT power second dust!)
    b = CircuitBuilder("weak_dust_no_repower_dust")
    floor_pad(b, 0, 0, 3, 0)
    b.lever(0, 1, 0, attached="down")
    b.dust(1, 1, 0)
    b.solid(2, 1, 0)
    b.dust(3, 1, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("Y", 3, 1, 0, kind="analog")
    probes.append({"name": "weak_dust_no_repower_dust", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 17. RedstoneBlock -> Solid -> Lamp (MUST NOT power solid!)
    b = CircuitBuilder("redstone_block_no_power_solid")
    floor_pad(b, 0, 0, 2, 0)
    b.redstone_block(0, 1, 0)
    b.solid(1, 1, 0)
    b.lamp(2, 1, 0)
    b.output_port("Y", 2, 1, 0)
    probes.append({"name": "redstone_block_no_power_solid", "kind": "vectors", "circuit": b.build(), "vectors": [{}], "settle": 10})

    # 18. Straight N-S dust line beside Lamp (MUST NOT side-power Lamp!)
    b = CircuitBuilder("straight_dust_no_side_power")
    floor_pad(b, 0, 0, 1, 2)
    b.lever(0, 1, 0, attached="down")
    b.dust(0, 1, 1)
    b.dust(0, 1, 2)
    b.lamp(1, 1, 1)
    b.input_port("A", 0, 1, 0)
    b.output_port("Y", 1, 1, 1)
    probes.append({"name": "straight_dust_no_side_power", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 19. Solid block cuts climbing dust
    b = CircuitBuilder("wire_cut_by_solid")
    floor_pad(b, 0, 0, 2, 0)
    b.lever(0, 1, 0, attached="down")
    b.dust(1, 1, 0)
    b.solid(1, 2, 0)  # cuts wire climbing from (1,1,0) -> (2,2,0)!
    b.solid(2, 1, 0)
    b.dust(2, 2, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("Y", 2, 2, 0, kind="analog")
    probes.append({"name": "wire_cut_by_solid", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 20. Glass does NOT cut climbing dust
    b = CircuitBuilder("wire_not_cut_by_glass")
    floor_pad(b, 0, 0, 2, 0)
    b.lever(0, 1, 0, attached="down")
    b.dust(1, 1, 0)
    b.glass(1, 2, 0)  # transparent -> MUST NOT cut climbing wire!
    b.solid(2, 1, 0)
    b.dust(2, 2, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("Y", 2, 2, 0, kind="analog")
    probes.append({"name": "wire_not_cut_by_glass", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 21. TopSlab & Glowstone upward-only diodes
    probes.append({
        "name": "top_slab_upward_diode",
        "kind": "vectors",
        "circuit": make_diode_circuit("top_slab_upward_diode", {"type": "top_slab"}),
        "vectors": [{"BOT_IN": 0, "TOP_IN": 0}, {"BOT_IN": 1, "TOP_IN": 0}, {"BOT_IN": 0, "TOP_IN": 1}],
        "settle": 10,
    })
    probes.append({
        "name": "glowstone_upward_diode",
        "kind": "vectors",
        "circuit": make_diode_circuit("glowstone_upward_diode", {"type": "glowstone"}),
        "vectors": [{"BOT_IN": 0, "TOP_IN": 0}, {"BOT_IN": 1, "TOP_IN": 0}, {"BOT_IN": 0, "TOP_IN": 1}],
        "settle": 10,
    })

    # 22. Torch on top of RedstoneBlock turns OFF
    b = CircuitBuilder("torch_on_redstone_block")
    floor_pad(b, 0, 0, 1, 0)
    b.redstone_block(0, 1, 0)
    b.torch(0, 2, 0, attached="down", lit=True)
    b.output_port("Y", 0, 2, 0)
    probes.append({"name": "torch_on_redstone_block", "kind": "vectors", "circuit": b.build(), "vectors": [{}], "settle": 12})

    # 23. Wall torch directly above Dust powers Dust below!
    b = CircuitBuilder("wall_torch_powers_dust_below")
    floor_pad(b, 0, 0, 2, 0)
    b.solid(0, 1, 0)
    b.solid(0, 2, 0)
    b.torch(1, 2, 0, attached="west", lit=True)
    b.dust(1, 1, 0)
    b.output_port("Y", 1, 1, 0, kind="analog")
    probes.append({"name": "wall_torch_powers_dust_below", "kind": "vectors", "circuit": b.build(), "vectors": [{}], "settle": 10})

    # ==========================================================================
    # GROUP C: Comparator Side-Inputs, Through-Solid Overrides, Repeater Lock & Pulse
    # ==========================================================================
    # 24-26. Comparator side-input with RedstoneBlock, Lever, Torch!
    for sname, sblk in [
        ("comp_side_redstone_block", {"type": "redstone_block"}),
        ("comp_side_lever", {"type": "lever", "attached": "down", "powered": True}),
        ("comp_side_torch", {"type": "torch", "attached": "down", "lit": True}),
    ]:
        b = CircuitBuilder(sname)
        floor_pad(b, 0, 0, 2, 1)
        b.set(0, 1, 0, {"type": "lectern", "signal": 15})
        b.comparator(1, 1, 0, facing="east", mode="subtract")
        b.dust(2, 1, 0)
        b.set(1, 1, 1, sblk)
        b.output_port("Y", 2, 1, 0, kind="analog")
        probes.append({"name": sname, "kind": "vectors", "circuit": b.build(), "vectors": [{}], "settle": 12})

    # 27. Comparator through-solid override: Lectern(5) -> Solid -> Comparator, with Solid weakly powered at 14 vs strongly at 15!
    b = CircuitBuilder("comp_through_solid_14_vs_15")
    floor_pad(b, 0, 0, 3, 2)
    b.set(0, 1, 0, {"type": "lectern", "signal": 5})
    b.solid(1, 1, 0)
    b.comparator(2, 1, 0, facing="east", mode="compare")
    b.dust(3, 1, 0)
    # Signal 14 reaches (1,1,0) via dust at (1,1,1) fed by Lever at (1,1,2) -> wait: Lever(1,1,2)->Dust(1,1,1)[p=15]->Solid(1,1,0)[weak=15]!
    # To make exact signal 14 on Solid(1,1,0): Lever at (1,1,3) -> Dust(1,1,2)[p=15] -> Dust(1,1,1)[p=14] -> Solid(1,1,0)[weak=14]!
    floor_pad(b, 0, 0, 3, 3)
    b.lever(1, 1, 3, attached="down", powered=False)
    b.dust(1, 1, 2)
    b.dust(1, 1, 1)
    # And a Repeater from North? Put a second Lever at (1,1,-1) -> Repeater(1,1,-1) -> wait keep positive coords, shift z by +1!
    b = CircuitBuilder("comp_through_solid_14_vs_15")
    floor_pad(b, 0, 0, 3, 4)
    b.set(0, 1, 1, {"type": "lectern", "signal": 5})
    b.solid(1, 1, 1)
    b.comparator(2, 1, 1, facing="east", mode="compare")
    b.dust(3, 1, 1)
    # Weak signal 14 from South: Lever(1,1,4) -> Dust(1,1,3)[15] -> Dust(1,1,2)[14] -> Solid(1,1,1)
    b.lever(1, 1, 4, attached="down", powered=False)
    b.dust(1, 1, 3)
    b.dust(1, 1, 2)
    # Strong signal 15 from North: Lever(1,1,0) attached South to (1,1,1)!
    b.lever(1, 1, 0, attached="south", powered=False)
    b.input_port("SIG14", 1, 1, 4)
    b.input_port("SIG15", 1, 1, 0)
    b.output_port("Y", 3, 1, 1, kind="analog")
    probes.append({
        "name": "comp_through_solid_14_vs_15",
        "kind": "vectors",
        "circuit": b.build(),
        "vectors": [
            {"SIG14": 0, "SIG15": 0},
            {"SIG14": 1, "SIG15": 0},  # Solid has weak 14 -> should STILL read Lectern 5!
            {"SIG14": 0, "SIG15": 1},  # Solid has strong 15 -> MUST override to 15!
        ],
        "settle": 12,
    })

    # 28. Comparator reading Lit Copper Bulb THROUGH a solid block!
    b = CircuitBuilder("comp_reads_bulb_through_solid")
    floor_pad(b, 0, 0, 3, 0)
    b.set(0, 1, 0, {"type": "copper_bulb", "lit": True, "powered": False})
    b.solid(1, 1, 0)
    b.comparator(2, 1, 0, facing="east", mode="compare")
    b.dust(3, 1, 0)
    b.output_port("Y", 3, 1, 0, kind="analog")
    probes.append({"name": "comp_reads_bulb_through_solid", "kind": "vectors", "circuit": b.build(), "vectors": [{}], "settle": 12})

    # 29. Repeater Locking D-Latch (sequential!)
    b = CircuitBuilder("repeater_locking_dlatch")
    floor_pad(b, 0, 0, 2, 2)
    b.lever(0, 1, 2, attached="down")
    b.repeater(1, 1, 2, facing="east", delay=1)
    b.lamp(2, 1, 2)
    b.lever(1, 1, 0, attached="down")
    b.repeater(1, 1, 1, facing="south", delay=1)
    b.input_port("D", 0, 1, 2)
    b.input_port("LOCK", 1, 1, 0)
    b.output_port("Q", 2, 1, 2)
    probes.append({
        "name": "repeater_locking_dlatch",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"D": 1, "LOCK": 0}, 8),   # latch transparent -> Q=1
            ({"D": 1, "LOCK": 1}, 8),   # lock engaged while Q=1
            ({"D": 0, "LOCK": 1}, 10),  # D drops -> MUST stay Q=1!
            ({"D": 0, "LOCK": 0}, 10),  # unlock -> Q drops to 0!
            ({"D": 0, "LOCK": 1}, 8),   # lock engaged while Q=0
            ({"D": 1, "LOCK": 1}, 10),  # D rises -> MUST stay Q=0!
        ],
    })

    # 30. Repeater Pulse Extension (2-GT pulse into delay=3 repeater stretches output to 6 GT!)
    b = CircuitBuilder("repeater_pulse_extension")
    floor_pad(b, 0, 0, 2, 0)
    b.lever(0, 1, 0, attached="down")
    b.repeater(1, 1, 0, facing="east", delay=3)  # 6 GT delay!
    b.dust(2, 1, 0)
    b.input_port("IN", 0, 1, 0)
    b.output_port("Y", 2, 1, 0)
    probes.append({
        "name": "repeater_pulse_extension",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"IN": 0}, 10),
            ({"IN": 1}, 2),   # 2-GT rising pulse
            ({"IN": 0}, 5),   # at tick 7 after rise (1 GT after repeater turned on at tick 6): MUST be 1!
            ({"IN": 0}, 3),   # at tick 10 (4 GT after turn-on): MUST STILL be 1 (stretched to 6 GT)!
            ({"IN": 0}, 6),   # at tick 16: MUST be 0!
        ],
    })

    # ==========================================================================
    # GROUP D: Exact Timing, Pistons, Glazed Terracotta, 12-Limit, Push-Break, QC/BUD, Observer!
    # ==========================================================================
    # 31. Redstone Lamp exact turn-ON (0 GT) and turn-OFF (4 GT lag!)
    b = CircuitBuilder("lamp_timing_on0_off4")
    floor_pad(b, 0, 0, 1, 0)
    b.lever(0, 1, 0, attached="down")
    b.lamp(1, 1, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("Y", 1, 1, 0)
    probes.append({
        "name": "lamp_timing_on0_off4",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"A": 0}, 6),
            ({"A": 1}, 1),  # immediate ON!
            ({"A": 0}, 2),  # 2 GT after OFF -> MUST STILL BE LIT!
            ({"A": 0}, 3),  # 5 GT after OFF -> MUST BE OFF!
        ],
    })

    # 32. Sticky Piston 4-GT pulse pulls RedstoneBlock BACK (unlike 2-GT spit!)
    b = CircuitBuilder("sticky_piston_4gt_pulls_back")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.sticky_piston(1, 1, 0, facing="east")
    b.redstone_block(2, 1, 0)
    b.lamp(4, 1, 0)
    b.input_port("P", 0, 1, 0)
    b.output_port("Q", 4, 1, 0)
    probes.append({
        "name": "sticky_piston_4gt_pulls_back",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 8),
            ({"P": 1}, 4),   # 4 GT pulse -> full extend!
            ({"P": 0}, 12),  # retracts WITH RedstoneBlock -> Q MUST return to 0!
        ],
    })

    # 33. Glazed Terracotta: pushed by Sticky Piston, NEVER pulled back!
    b = CircuitBuilder("glazed_terracotta_no_pull")
    floor_pad(b, 0, 0, 3, 0)
    b.lever(0, 1, 0, attached="down")
    b.sticky_piston(1, 1, 0, facing="east")
    b.set(2, 1, 0, {"type": "glazed_terracotta"})
    b.input_port("P", 0, 1, 0)
    b.output_port("AT_3", 3, 1, 0, kind="block_state")
    b.output_port("AT_2", 2, 1, 0, kind="block_state")
    probes.append({
        "name": "glazed_terracotta_no_pull",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 8),
            ({"P": 1}, 8),   # pushed to x=3
            ({"P": 0}, 8),   # piston retracts empty -> Glazed Terracotta MUST STAY at x=3!
        ],
    })

    # 34 & 35. Piston 12-block push limit (12 succeeds, 13 refuses!)
    for count in (12, 13):
        b = CircuitBuilder(f"piston_push_{count}_blocks")
        floor_pad(b, 0, 0, count + 3, 0)
        b.lever(0, 1, 0, attached="down")
        b.piston(1, 1, 0, facing="east")
        for x in range(2, 2 + count):
            b.solid(x, 1, 0)
        b.input_port("P", 0, 1, 0)
        b.output_port("EXT", 1, 1, 0)
        b.output_port("TIP", 2 + count, 1, 0, kind="block_state")
        probes.append({
            "name": f"piston_push_{count}_blocks",
            "kind": "vectors",
            "circuit": b.build(),
            "vectors": [{"P": 1}],
            "settle": 10,
        })

    # 36. Piston push-to-break Redstone Dust
    b = CircuitBuilder("piston_push_to_break_dust")
    floor_pad(b, 0, 0, 3, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.dust(2, 1, 0)
    b.input_port("P", 0, 1, 0)
    b.output_port("EXT", 1, 1, 0)
    probes.append({"name": "piston_push_to_break_dust", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    # 37. QC Diagonal Piston (powered block 1-up-1-side + update -> extends!)
    b = CircuitBuilder("qc_diagonal_piston")
    floor_pad(b, 0, 0, 3, 0)
    b.piston(1, 1, 0, facing="east")
    b.solid(2, 2, 0)
    b.lever(3, 2, 0, attached="west", powered=False)  # strongly powers (2,2,0) which is diagonally above (1,1,0)!
    # Wait: (3,2,0) doesn't touch (1,1,0), so put Lever directly on (1,2,0) or place dust at (1,2,0)?
    # Even cleaner: Lever at (2,2,0) attached down to... put Solid(2,2,0) with Lever(2,3,0) -> still BUD unless updated!
    # Put Repeater(0,2,0, east) -> Solid(1,2,0)? No, that's directly above.
    # Let's test DIRECT QC with Lever(0,2,0) attached east to Solid(1,2,0) — updating (1,2,0) IS directly adjacent to Piston(1,1,0), so NO BUD!
    b = CircuitBuilder("qc_direct_above_solid")
    floor_pad(b, 0, 0, 2, 0)
    b.piston(1, 1, 0, facing="east")
    b.solid(1, 2, 0)
    b.lever(0, 2, 0, attached="east", powered=False)  # strongly powers Solid(1,2,0) -> QC-powers Piston(1,1,0)!
    b.input_port("A", 0, 2, 0)
    b.output_port("EXT", 1, 1, 0)
    probes.append({"name": "qc_direct_above_solid", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 0}, {"A": 1}], "settle": 10})

    # 38. QC 2-blocks-above BUD (RedstoneBlock at (1,3,0) does NOT extend Piston(1,1,0) until block update!)
    b = CircuitBuilder("qc_bud_2_above")
    floor_pad(b, 0, 0, 2, 0)
    b.piston(1, 1, 0, facing="east")
    b.input_port("QC_SRC", 1, 3, 0, kind="block_state")
    b.output_port("EXT", 1, 1, 0)
    probes.append({
        "name": "qc_bud_2_above",
        "kind": "vectors",
        "circuit": b.build(),
        "vectors": [{"QC_SRC": 0}, {"QC_SRC": 1}],
        "settle": 10,
    })

    # 39. Observer pushed by Piston emits 2-GT pulse into Copper Bulb at destination!
    b = CircuitBuilder("observer_moved_by_piston")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.sticky_piston(1, 1, 0, facing="east")
    # Observer facing WEST (so output faces EAST into CopperBulb at (4,1,0) once pushed from x=2 -> x=3!)
    b.observer(2, 1, 0, facing="west")
    b.set(4, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("PUSH", 0, 1, 0)
    b.output_port("BULB_LIT", 4, 1, 0)
    probes.append({
        "name": "observer_moved_by_piston",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"PUSH": 0}, 8),
            ({"PUSH": 1}, 14),  # Piston pushes Observer to (3,1,0) -> fires pulse -> toggles CopperBulb(4,1,0) lit=1!
        ],
    })

    # 40. Copper Bulb 0-GT vs 1-GT toggle timing (test exact GT 1 after rising edge!)
    b = CircuitBuilder("copper_bulb_instant_toggle")
    floor_pad(b, 0, 0, 1, 0)
    b.lever(0, 1, 0, attached="down")
    b.set(1, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("T", 0, 1, 0)
    b.output_port("LIT", 1, 1, 0)
    probes.append({
        "name": "copper_bulb_instant_toggle",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"T": 0}, 6),
            ({"T": 1}, 1),  # 1 GT after rising edge!
            ({"T": 0}, 4),  # stays lit!
        ],
    })

    # ==========================================================================
    # GROUP E (WAVE 2): Deep Technical-Minecraft 1.21.4 Edge Cases!
    # ==========================================================================
    # 42. Copper Bulb wire-cutting & upward diode!
    b = CircuitBuilder("copper_bulb_wire_cut")
    floor_pad(b, 0, 0, 2, 0)
    b.lever(0, 1, 0, attached="down")
    b.dust(1, 1, 0)
    b.set(1, 2, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.solid(2, 1, 0)
    b.dust(2, 2, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("Y", 2, 2, 0, kind="analog")
    probes.append({"name": "copper_bulb_wire_cut", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    probes.append({
        "name": "copper_bulb_upward_diode",
        "kind": "vectors",
        "circuit": make_diode_circuit("copper_bulb_upward_diode", {"type": "copper_bulb", "lit": False, "powered": False}),
        "vectors": [{"BOT_IN": 1, "TOP_IN": 0}, {"BOT_IN": 0, "TOP_IN": 1}],
        "settle": 10,
    })

    # 44-50. Extra block conductivity matrix (Barrel, Chest, Hopper, Dropper, Dispenser, NoteBlock, Magma, GlazedTerracotta, Composter, Cauldron, Crafter)
    for cname, cblk in [
        ("cond_barrel", {"type": "container", "kind": "barrel", "signal": 0}),
        ("cond_chest", {"type": "container", "kind": "chest", "signal": 0}),
        ("cond_hopper", {"type": "hopper", "facing": "down", "items": 0}),
        ("cond_dropper", {"type": "dropper", "facing": "north", "items": 0}),
        ("cond_dispenser", {"type": "dispenser", "facing": "north", "items": 0}),
        ("cond_note_block", {"type": "note_block", "note": 0}),
        ("cond_magma_block", {"type": "magma_block"}),
        ("cond_glazed_terracotta", {"type": "glazed_terracotta"}),
        ("cond_composter", {"type": "container", "kind": "composter", "signal": 0}),
        ("cond_cauldron", {"type": "container", "kind": "cauldron", "signal": 0}),
        ("cond_crafter", {"type": "container", "kind": "crafter", "signal": 0}),
    ]:
        probes.append({
            "name": cname,
            "kind": "vectors",
            "circuit": make_conductivity_circuit(cname, cblk),
            "vectors": [{"A": 1}],
            "settle": 10,
        })

    # 55. Comparator reading EMPTY Lectern (sig=0) behind a weakly-powered (sig=10) Solid block!
    b = CircuitBuilder("comp_empty_lectern_behind_powered_solid")
    floor_pad(b, 0, 0, 4, 3)
    b.set(0, 1, 0, {"type": "lectern", "signal": 0})
    b.solid(1, 1, 0)
    b.comparator(2, 1, 0, facing="east", mode="compare")
    b.dust(3, 1, 0)
    b.lever(1, 1, 3, attached="down")
    b.dust(1, 1, 2)
    b.dust(1, 1, 1)  # delivers weak power 14 into (1,1,0)
    b.input_port("A", 1, 1, 3)
    b.output_port("Y", 3, 1, 0, kind="analog")
    probes.append({
        "name": "comp_empty_lectern_behind_powered_solid",
        "kind": "vectors",
        "circuit": b.build(),
        "vectors": [{"A": 1}],
        "settle": 12,
    })

    # 56. Piston CANNOT be powered from its own FRONT (`facing`) face!
    b = CircuitBuilder("piston_no_front_face_power")
    floor_pad(b, 0, 0, 2, 0)
    b.piston(0, 1, 0, facing="east")
    b.lever(1, 1, 0, attached="down", powered=False)  # directly in front of piston face!
    b.input_port("A", 1, 1, 0)
    b.output_port("EXT", 0, 1, 0)
    probes.append({"name": "piston_no_front_face_power", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 57. Straight N-S dust running past REPEATER side MUST NOT redirect or power a Lamp on the other side!
    b = CircuitBuilder("dust_parallel_repeater_side")
    floor_pad(b, 0, 0, 2, 2)
    b.lever(0, 1, 0, attached="down")
    b.dust(0, 1, 1)
    b.dust(0, 1, 2)
    b.repeater(1, 1, 1, facing="north", delay=1)  # side faces West/East -> dust should NOT redirect into Repeater side!
    b.lamp(0, 1, 1)  # wait keep dust at (0,1,1), put Lamp at (-1,1,1) -> shift X by +1!
    b = CircuitBuilder("dust_parallel_repeater_side")
    floor_pad(b, 0, 0, 2, 2)
    b.lever(1, 1, 0, attached="down")
    b.dust(1, 1, 1)
    b.dust(1, 1, 2)
    b.repeater(2, 1, 1, facing="north", delay=1)
    b.lamp(0, 1, 1)  # if dust didn't redirect E/W, dust is straight N-S -> Lamp at (0,1,1) stays OFF!
    b.input_port("A", 1, 1, 0)
    b.output_port("Y", 0, 1, 1)
    probes.append({"name": "dust_parallel_repeater_side", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 58. Straight N-S dust running past COMPARATOR side DOES redirect into Comparator side (subtracting 14)!
    b = CircuitBuilder("dust_parallel_comparator_side")
    floor_pad(b, 0, 0, 2, 3)
    b.lever(0, 1, 0, attached="down")
    b.dust(0, 1, 1)  # power 15
    b.dust(0, 1, 2)  # power 14 -> parallel to Comparator(1,1,1)? No, put Comparator at (1,1,1) facing North!
    b.set(1, 1, 2, {"type": "lectern", "signal": 15})
    b.comparator(1, 1, 1, facing="north", mode="subtract")
    b.dust(1, 1, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("Y", 1, 1, 0, kind="analog")
    probes.append({"name": "dust_parallel_comparator_side", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 0}, {"A": 1}], "settle": 12})

    # 59. Piston pushing Retracted Piston (MOVABLE) vs Extended Piston (IMMOVABLE)!
    b = CircuitBuilder("piston_pushes_retracted_piston")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.piston(2, 1, 0, facing="north")  # retracted piston -> MOVABLE!
    b.input_port("P", 0, 1, 0)
    b.output_port("EXT", 1, 1, 0)
    b.output_port("MOVED", 3, 1, 0, kind="block_state")
    probes.append({"name": "piston_pushes_retracted_piston", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    b = CircuitBuilder("piston_blocked_by_extended_piston")
    floor_pad(b, 0, 0, 4, 2)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.piston(2, 1, 0, facing="south")
    b.redstone_block(2, 2, 0)  # keeps piston(2,1,0) extended!
    b.input_port("P", 0, 1, 0)
    b.output_port("EXT", 1, 1, 0)
    probes.append({
        "name": "piston_blocked_by_extended_piston",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),   # let piston(2,1,0) extend first!
            ({"P": 1}, 10),  # piston(1,1,0) MUST be blocked by already-extended piston(2,1,0)!
        ],
    })

    # 60. Piston pushing Composter (MOVABLE on Java 1.21.4!) vs Hopper/Chest (IMMOVABLE on Java 1.21.4!)
    b = CircuitBuilder("piston_pushes_composter")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.set(2, 1, 0, {"type": "container", "kind": "composter", "signal": 3})
    b.input_port("P", 0, 1, 0)
    b.output_port("EXT", 1, 1, 0)
    b.output_port("MOVED", 3, 1, 0, kind="block_state")
    probes.append({"name": "piston_pushes_composter", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    b = CircuitBuilder("piston_blocked_by_hopper")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.hopper(2, 1, 0, facing="down")
    b.input_port("P", 0, 1, 0)
    b.output_port("EXT", 1, 1, 0)
    probes.append({"name": "piston_blocked_by_hopper", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    # 61. Powered Rail 9-block instant propagation (rail #9 = ON, rail #10 = OFF!)
    b = CircuitBuilder("powered_rail_9_vs_10")
    floor_pad(b, 0, 0, 11, 0)
    b.lever(0, 1, 0, attached="down")
    for x in range(1, 11):
        b.rail(x, 1, 0, kind="powered", axis="east_west")
    b.input_port("A", 0, 1, 0)
    b.output_port("R9", 9, 1, 0)
    b.output_port("R10", 10, 1, 0)
    probes.append({"name": "powered_rail_9_vs_10", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 62. Redstone Dust exact 15-block decay (x=15 -> power 1, x=16 -> power 0!)
    b = CircuitBuilder("dust_15_block_decay")
    floor_pad(b, 0, 0, 17, 0)
    b.lever(0, 1, 0, attached="down")
    for x in range(1, 17):
        b.dust(x, 1, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("D15", 15, 1, 0, kind="analog")
    b.output_port("D16", 16, 1, 0, kind="analog")
    probes.append({"name": "dust_15_block_decay", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 63. Observer detects Lamp turn-ON & turn-OFF and strongly powers Solid block behind it!
    b = CircuitBuilder("observer_strong_powers_solid")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.lamp(1, 1, 0)
    b.observer(2, 1, 0, facing="west")  # watches Lamp(1,1,0), outputs East into Solid(3,1,0) -> CopperBulb(4,1,0)!
    b.solid(3, 1, 0)
    b.set(4, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("A", 0, 1, 0)
    b.output_port("BULB", 4, 1, 0)
    probes.append({
        "name": "observer_strong_powers_solid",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"A": 0}, 8),
            ({"A": 1}, 10),  # Lamp turns ON -> Observer pulses Solid(3,1,0) -> CopperBulb toggles ON (1)!
            ({"A": 0}, 12),  # Lamp turns OFF (4 GT lag) -> Observer pulses again -> CopperBulb toggles OFF (0)!
        ],
    })

    # 64. Redstone Torch Burnout (rapid self-inverting 1-clock burns out!)
    b = CircuitBuilder("torch_burnout_clock")
    floor_pad(b, 0, 0, 2, 0)
    b.solid(0, 1, 0)
    b.torch(1, 1, 0, attached="west", lit=True)  # Wall torch powers (1,2,0) above it!
    b.solid(1, 2, 0)                             # Strongly powered by torch below -> powers dust at (0,2,0)!
    b.dust(0, 2, 0)                              # Sits on top of (0,1,0) -> turns off torch at (1,1,0) -> 1-clock!
    b.output_port("TORCH", 1, 1, 0)
    probes.append({
        "name": "torch_burnout_clock",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({}, 45),  # after 45 GT, classic 1-clock torch has toggled 8+ times and burned out (lit=0)!
            ({}, 10),  # stays burned out (lit=0) at GT 55!
        ],
    })

    # ==========================================================================
    # GROUP F (WAVE 3): Ultra-Deep Technical Minecraft 1.21.4 Mechanics (#67-#100)
    # ==========================================================================
    # 67. Dust runs straight past a Piston (does NOT redirect into Piston!) vs redirects into Target!
    b = CircuitBuilder("dust_no_redirect_into_piston")
    floor_pad(b, 0, 0, 3, 2)
    b.lever(0, 1, 0, attached="down")
    b.dust(1, 1, 0)
    b.dust(2, 1, 0)
    b.piston(1, 1, 1, facing="south")  # Piston beside straight East-West dust line MUST stay retracted!
    b.input_port("A", 0, 1, 0)
    b.output_port("EXT", 1, 1, 1)
    probes.append({"name": "dust_no_redirect_into_piston", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 68. Dust redirects into Observer BACK (output) ONLY, NOT Observer side/front!
    b = CircuitBuilder("dust_redirect_observer_back_vs_front")
    floor_pad(b, 0, 0, 3, 2)
    b.lever(0, 1, 0, attached="down")
    b.dust(1, 1, 0)
    b.observer(1, 1, 1, facing="south")  # watches South, OUTPUT is North -> Dust(1,1,0) bends N-S? No, Lever is West + Obs-back is South -> L-bend W-S -> Lamp East(2,1,0) OFF!
    b.lamp(2, 1, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("EAST_LAMP", 2, 1, 0)
    probes.append({"name": "dust_redirect_observer_back_vs_front", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 69. Dust does NOT redirect into Observer FRONT (watching face)!
    b = CircuitBuilder("dust_no_redirect_observer_front")
    floor_pad(b, 0, 0, 3, 2)
    b.lever(0, 1, 0, attached="down")
    b.dust(1, 1, 0)
    b.observer(1, 1, 1, facing="north")  # watches North (dust), OUTPUT is South -> dust does NOT bend South -> stretches W-E -> Lamp East(2,1,0) ON!
    b.lamp(2, 1, 0)
    b.input_port("A", 0, 1, 0)
    b.output_port("EAST_LAMP", 2, 1, 0)
    probes.append({"name": "dust_no_redirect_observer_front", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 70. Bottom dust climbing UP onto transparent Glass: does bottom dust redirect East (bending N-E, leaving South Lamp OFF)?
    b = CircuitBuilder("dust_climbs_glass_redirects_bottom_wire")
    floor_pad(b, 0, 0, 3, 2)
    b.lever(1, 1, 0, attached="down")   # North of dust(1,1,1)
    b.dust(1, 1, 1)
    b.glass(2, 1, 1)                    # East of dust(1,1,1)
    b.dust(2, 2, 1)                     # Dust on top of Glass!
    b.lamp(1, 1, 2)                     # South of dust(1,1,1)
    b.input_port("A", 1, 1, 0)
    b.output_port("SOUTH_LAMP", 1, 1, 2)
    b.output_port("TOP_DUST", 2, 2, 1, kind="analog")
    probes.append({"name": "dust_climbs_glass_redirects_bottom_wire", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 1}], "settle": 10})

    # 71. Sticky Piston 2-GT (1-RT) block spitting (Java 1.21.4!)
    b = CircuitBuilder("sticky_piston_2gt_spits_block")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.sticky_piston(1, 1, 0, facing="east")
    b.solid(2, 1, 0)
    b.input_port("P", 0, 1, 0)
    b.output_port("ORIG", 2, 1, 0, kind="block_state")
    b.output_port("SPIT", 3, 1, 0, kind="block_state")
    probes.append({
        "name": "sticky_piston_2gt_spits_block",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),
            ({"P": 1}, 2),   # exact 2-GT pulse -> SPITS block to (3,1,0)!
            ({"P": 0}, 10),
        ],
    })

    # 72. Sticky Piston 3-GT pulse: does Mojang 1.21.4 spit OR pull back on 3-GT?
    b = CircuitBuilder("sticky_piston_3gt_pulse")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.sticky_piston(1, 1, 0, facing="east")
    b.solid(2, 1, 0)
    b.input_port("P", 0, 1, 0)
    b.output_port("ORIG", 2, 1, 0, kind="block_state")
    b.output_port("SPIT", 3, 1, 0, kind="block_state")
    probes.append({
        "name": "sticky_piston_3gt_pulse",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),
            ({"P": 1}, 3),   # exact 3-GT pulse!
            ({"P": 0}, 10),
        ],
    })

    # 73. Sticky Piston pulls Slime + Solid, skips Honey!
    b = CircuitBuilder("sticky_piston_slime_skips_honey")
    for x in range(0, 5):
        for z in range(0, 3):
            b.obsidian(x, 0, z)  # obsidian floor so slime/honey never glue to floor!
    b.lever(0, 1, 1, attached="down")
    b.sticky_piston(1, 1, 1, facing="east")
    b.slime(2, 1, 1)
    b.solid(2, 1, 0)   # sticks to Slime!
    b.honey(2, 1, 2)   # does NOT stick to Slime!
    b.input_port("P", 0, 1, 1)
    b.output_port("SOLID_MOVED", 3, 1, 0, kind="block_state")
    b.output_port("HONEY_STAYED", 2, 1, 2, kind="block_state")
    probes.append({
        "name": "sticky_piston_slime_skips_honey",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),
            ({"P": 1}, 8),   # push east
            ({"P": 0}, 8),   # pull back west
        ],
    })

    # 74. Sticky Piston pulls Slime, skips Glazed Terracotta!
    b = CircuitBuilder("sticky_piston_slime_skips_glazed")
    for x in range(0, 5):
        for z in range(0, 2):
            b.obsidian(x, 0, z)
    b.lever(0, 1, 0, attached="down")
    b.sticky_piston(1, 1, 0, facing="east")
    b.slime(2, 1, 0)
    b.glazed_terracotta(2, 1, 1)
    b.input_port("P", 0, 1, 0)
    b.output_port("GLAZED_STAYED", 2, 1, 1, kind="block_state")
    b.output_port("GLAZED_EAST", 3, 1, 1, kind="block_state")
    probes.append({
        "name": "sticky_piston_slime_skips_glazed",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),
            ({"P": 1}, 8),
            ({"P": 0}, 8),
        ],
    })

    # 75. Pulling support block out from under Dust BREAKS the Dust!
    b = CircuitBuilder("piston_pull_breaks_dust_on_support")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.sticky_piston(1, 1, 0, facing="east")
    b.solid(2, 1, 0)
    b.dust(2, 2, 0)  # sitting on Solid(2,1,0) -> breaks when Solid(2,1,0) is pushed to (3,1,0)!
    b.input_port("P", 0, 1, 0)
    b.output_port("DUST_EXISTS", 2, 2, 0, kind="block_state")
    probes.append({
        "name": "piston_pull_breaks_dust_on_support",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),
            ({"P": 1}, 8),
        ],
    })

    # 76. Pushing support block out from under Standing Torch BREAKS the Torch!
    # (Torch placed on x=3 so it is outside QC range of piston at x=1!)
    b = CircuitBuilder("piston_push_breaks_torch_on_support")
    floor_pad(b, 0, 0, 5, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.solid(2, 1, 0)
    b.solid(3, 1, 0)
    b.torch(3, 2, 0, attached="down", lit=True)
    b.input_port("P", 0, 1, 0)
    b.output_port("TORCH_EXISTS", 3, 2, 0, kind="block_state")
    probes.append({
        "name": "piston_push_breaks_torch_on_support",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),
            ({"P": 1}, 8),
        ],
    })

    # 77. Pushing support block out from under Repeater BREAKS the Repeater!
    b = CircuitBuilder("piston_push_breaks_repeater_on_support")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.solid(2, 1, 0)
    b.repeater(2, 2, 0, facing="east", delay=1)
    b.input_port("P", 0, 1, 0)
    b.output_port("REP_EXISTS", 2, 2, 0, kind="block_state")
    probes.append({
        "name": "piston_push_breaks_repeater_on_support",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),
            ({"P": 1}, 8),
        ],
    })

    # 78. Piston pushes PoweredRail onto adjacent Solid floor (SURVIVES and MOVES in Java 1.21.4!)
    b = CircuitBuilder("piston_pushes_rail_onto_solid")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.rail(2, 1, 0, kind="powered", axis="north_south")
    b.input_port("P", 0, 1, 0)
    b.output_port("RAIL_AT_3", 3, 1, 0, kind="block_state")
    probes.append({"name": "piston_pushes_rail_onto_solid", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    # 79. Piston pushes Trapdoor (MOVABLE in Java 1.21.4!)
    b = CircuitBuilder("piston_pushes_trapdoor")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.set(2, 1, 0, {"type": "trapdoor", "open": False})
    b.input_port("P", 0, 1, 0)
    b.output_port("MOVED", 3, 1, 0, kind="block_state")
    probes.append({"name": "piston_pushes_trapdoor", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    # 80. Piston pushes NoteBlock (MOVABLE in Java 1.21.4!)
    b = CircuitBuilder("piston_pushes_noteblock")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.set(2, 1, 0, {"type": "note_block", "powered": False, "note": 0})
    b.input_port("P", 0, 1, 0)
    b.output_port("MOVED", 3, 1, 0, kind="block_state")
    probes.append({"name": "piston_pushes_noteblock", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    # 81. Piston pushes CopperBulb (MOVABLE in Java 1.21.4!)
    b = CircuitBuilder("piston_pushes_copper_bulb")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.set(2, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("P", 0, 1, 0)
    b.output_port("MOVED", 3, 1, 0, kind="block_state")
    probes.append({"name": "piston_pushes_copper_bulb", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    # 82. Piston pushes Cauldron (MOVABLE in Java 1.21.4!)
    b = CircuitBuilder("piston_pushes_cauldron")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.piston(1, 1, 0, facing="east")
    b.set(2, 1, 0, {"type": "container", "kind": "cauldron", "signal": 2})
    b.input_port("P", 0, 1, 0)
    b.output_port("MOVED", 3, 1, 0, kind="block_state")
    probes.append({"name": "piston_pushes_cauldron", "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    # 83-89. Immovable Block Entities on Java 1.21.4 (Crafter, Lectern, SculkSensor, DaylightDetector, Barrel, Chest, Dropper)
    immovable_cases = [
        ("piston_blocked_by_crafter", {"type": "container", "kind": "crafter", "signal": 0}),
        ("piston_blocked_by_lectern", {"type": "container", "kind": "lectern", "signal": 5}),
        ("piston_blocked_by_sculk_sensor", {"type": "sculk_sensor", "power": 0}),
        ("piston_blocked_by_daylight_detector", {"type": "daylight_detector", "inverted": False, "power": 0}),
        ("piston_blocked_by_barrel", {"type": "container", "kind": "barrel", "signal": 0}),
        ("piston_blocked_by_chest", {"type": "container", "kind": "chest", "signal": 0}),
        ("piston_blocked_by_dropper", {"type": "dropper", "facing": "east", "items": 0, "triggered": False}),
    ]
    for pname, blk_spec in immovable_cases:
        b = CircuitBuilder(pname)
        floor_pad(b, 0, 0, 4, 0)
        b.lever(0, 1, 0, attached="down")
        b.piston(1, 1, 0, facing="east")
        b.set(2, 1, 0, blk_spec)
        b.input_port("P", 0, 1, 0)
        b.output_port("EXT", 1, 1, 0)
        probes.append({"name": pname, "kind": "vectors", "circuit": b.build(), "vectors": [{"P": 1}], "settle": 10})

    # 90. Observer watching Comparator MUST IGNORE analog signal change 5 -> 6 -> 12 (powered stays true!)
    b = CircuitBuilder("observer_ignores_comparator_5_to_6")
    floor_pad(b, 0, 0, 5, 0)
    b.set(0, 1, 0, {"type": "lectern", "signal": 0})
    b.comparator(1, 1, 0, facing="east", mode="compare")
    b.observer(2, 1, 0, facing="west")  # watches Comparator(1,1,0), outputs East into CopperBulb(3,1,0)!
    b.set(3, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("S", 0, 1, 0, kind="analog")
    b.output_port("BULB", 3, 1, 0)
    probes.append({
        "name": "observer_ignores_comparator_5_to_6",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"S": 5}, 10),  # 0->5 powered false->true -> Observer fires ONCE -> BULB becomes 1!
            ({"S": 6}, 10),  # 5->6 powered stays TRUE -> Observer MUST NOT fire -> BULB stays 1!
            ({"S": 12}, 10), # 6->12 powered stays TRUE -> Observer MUST NOT fire -> BULB stays 1!
        ],
    })

    # 91. Observer watching Comparator DOES DETECT 0 -> 5 (powered false -> true) and 5 -> 0 (powered true -> false)!
    b = CircuitBuilder("observer_detects_comparator_0_to_5")
    floor_pad(b, 0, 0, 5, 0)
    b.set(0, 1, 0, {"type": "lectern", "signal": 0})
    b.comparator(1, 1, 0, facing="east", mode="compare")
    b.observer(2, 1, 0, facing="west")
    b.set(3, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("S", 0, 1, 0, kind="analog")
    b.output_port("BULB", 3, 1, 0)
    probes.append({
        "name": "observer_detects_comparator_0_to_5",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"S": 0}, 8),
            ({"S": 5}, 10),  # powered false->true -> Observer fires -> BULB toggles 1!
            ({"S": 0}, 10),  # powered true->false -> Observer fires -> BULB toggles 0!
        ],
    })

    # 92. Observer watching CopperBulb detects BOTH rising (powered false->true) AND falling (powered true->false) edges!
    b = CircuitBuilder("observer_detects_copper_bulb_both_edges")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.set(1, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.observer(2, 1, 0, facing="west")
    b.set(3, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("A", 0, 1, 0)
    b.output_port("OUT_BULB", 3, 1, 0)
    probes.append({
        "name": "observer_detects_copper_bulb_both_edges",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"A": 0}, 8),
            ({"A": 1}, 10),  # Bulb1 lit+powered -> Observer fires -> OUT_BULB = 1!
            ({"A": 0}, 10),  # Bulb1 powered->false -> Observer fires AGAIN -> OUT_BULB = 0!
        ],
    })

    # 93. Observer watching NoteBlock fires on BOTH rising and falling edges!
    b = CircuitBuilder("observer_detects_noteblock_both_edges")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.set(1, 1, 0, {"type": "note_block", "powered": False, "note": 0})
    b.observer(2, 1, 0, facing="west")
    b.set(3, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("A", 0, 1, 0)
    b.output_port("OUT_BULB", 3, 1, 0)
    probes.append({
        "name": "observer_detects_noteblock_both_edges",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"A": 0}, 8),
            ({"A": 1}, 10),
            ({"A": 0}, 10),
        ],
    })

    # 94. Observer watching Hopper detects lock/unlock (`enabled=true/false`)!
    b = CircuitBuilder("observer_detects_hopper_lock")
    floor_pad(b, 0, 0, 4, 0)
    b.lever(0, 1, 0, attached="down")
    b.hopper(1, 1, 0, facing="down")
    b.observer(2, 1, 0, facing="west")
    b.set(3, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("A", 0, 1, 0)
    b.output_port("OUT_BULB", 3, 1, 0)
    probes.append({
        "name": "observer_detects_hopper_lock",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"A": 0}, 8),
            ({"A": 1}, 10),
            ({"A": 0}, 10),
        ],
    })

    # 95. Observer watching Target MUST IGNORE redstone dust power changes (Target[power] is projectile-only in 1.21.4!)
    b = CircuitBuilder("observer_ignores_target_redstone_power")
    floor_pad(b, 0, 0, 5, 1)
    b.set(0, 1, 0, {"type": "lectern", "signal": 0})
    b.comparator(1, 1, 0, facing="east", mode="compare")
    b.dust(2, 1, 0)
    b.target(3, 1, 0)
    b.observer(4, 1, 0, facing="west")
    b.set(5, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("S", 0, 1, 0, kind="analog")
    b.output_port("OUT_BULB", 5, 1, 0)
    probes.append({
        "name": "observer_ignores_target_redstone_power",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"S": 5}, 10),  # Redstone dust powers Target -> Target[power] stays 0 -> Observer MUST NOT fire!
            ({"S": 6}, 12),  # Still 0 -> OUT_BULB stays 0!
        ],
    })

    # 96. Comparator behind an EMPTY Barrel powered by a Lever on top MUST output 0 (analog overrides direct power)!
    b = CircuitBuilder("comp_reads_empty_powered_barrel_zero")
    floor_pad(b, 0, 0, 3, 0)
    b.set(0, 1, 0, {"type": "container", "kind": "barrel", "signal": 0, "items": 0})
    b.lever(0, 2, 0, attached="down", powered=False)
    b.comparator(1, 1, 0, facing="east", mode="compare")
    b.dust(2, 1, 0)
    b.input_port("A", 0, 2, 0)
    b.output_port("Y", 2, 1, 0, kind="analog")
    probes.append({"name": "comp_reads_empty_powered_barrel_zero", "kind": "vectors", "circuit": b.build(), "vectors": [{"A": 0}, {"A": 1}], "settle": 10})

    # 97. Comparator CANNOT read Lectern through Glass (non-conductor)!
    b = CircuitBuilder("comp_cannot_read_through_glass")
    floor_pad(b, 0, 0, 4, 0)
    b.set(0, 1, 0, {"type": "lectern", "signal": 10})
    b.glass(1, 1, 0)
    b.comparator(2, 1, 0, facing="east", mode="compare")
    b.dust(3, 1, 0)
    b.input_port("S", 0, 1, 0, kind="analog")
    b.output_port("Y", 3, 1, 0, kind="analog")
    probes.append({"name": "comp_cannot_read_through_glass", "kind": "vectors", "circuit": b.build(), "vectors": [{"S": 10}], "settle": 10})

    # 98. Comparator behind CopperBulb reads CopperBulb (0/15), NEVER the Lectern behind the CopperBulb!
    b = CircuitBuilder("comp_reads_bulb_not_lectern_behind_it")
    floor_pad(b, 0, 0, 4, 0)
    b.set(0, 1, 0, {"type": "lectern", "signal": 10})
    b.set(1, 1, 0, {"type": "copper_bulb", "lit": False, "powered": False})
    b.comparator(2, 1, 0, facing="east", mode="compare")
    b.dust(3, 1, 0)
    b.input_port("S", 0, 1, 0, kind="analog")
    b.output_port("Y", 3, 1, 0, kind="analog")
    probes.append({"name": "comp_reads_bulb_not_lectern_behind_it", "kind": "vectors", "circuit": b.build(), "vectors": [{"S": 10}], "settle": 10})

    # 99. Comparator SUBTRACT mode: ignores strongly-powered Solid block on side, accepts Dust/Comparator on side!
    b = CircuitBuilder("comp_subtract_ignores_side_solid")
    floor_pad(b, 0, 0, 4, 2)
    b.set(0, 1, 1, {"type": "lectern", "signal": 10})
    b.comparator(1, 1, 1, facing="east", mode="subtract")
    b.dust(2, 1, 1)
    # Side North (1,1,0) is Solid strongly powered by Lever(1,2,0) -> MUST BE IGNORED by Comparator side!
    b.solid(1, 1, 0)
    b.lever(1, 2, 0, attached="down", powered=False)
    # Side South (1,1,2) is Dust powered by Lectern(0,1,2) via Comparator? Even simpler: RedstoneBlock toggle via port!
    b.input_port("SIDE_SOLID", 1, 2, 0)
    b.output_port("Y", 2, 1, 1, kind="analog")
    probes.append({"name": "comp_subtract_ignores_side_solid", "kind": "vectors", "circuit": b.build(), "vectors": [{"SIDE_SOLID": 0}, {"SIDE_SOLID": 1}], "settle": 10})

    # 100. Repeater LOCKED by Comparator on side, NOT locked by RedstoneBlock / Dust / Lever on side!
    b = CircuitBuilder("repeater_locked_by_comp_not_dust")
    floor_pad(b, 0, 0, 4, 2)
    b.lever(0, 1, 1, attached="down")
    b.repeater(1, 1, 1, facing="east", delay=1)
    b.dust(2, 1, 1)
    # North side: Comparator facing South into Repeater(1,1,1) -> LOCKS!
    b.comparator(1, 1, 0, facing="south", mode="compare")
    b.lever(1, 1, -1, attached="down")
    b.solid(1, 0, -1)
    # South side: Dust powered by Lever -> MUST NOT LOCK!
    b.dust(1, 1, 2)
    b.lever(2, 1, 2, attached="down")
    b.input_port("D", 0, 1, 1)
    b.input_port("COMP_LOCK", 1, 1, -1)
    b.input_port("DUST_SIDE", 2, 1, 2)
    b.output_port("Q", 2, 1, 1)
    probes.append({
        "name": "repeater_locked_by_comp_not_dust",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"D": 1, "COMP_LOCK": 0, "DUST_SIDE": 1}, 8),  # Dust on side does NOT lock -> Q becomes 1!
            ({"D": 0, "COMP_LOCK": 0, "DUST_SIDE": 1}, 8),  # Still NOT locked -> Q becomes 0!
            ({"D": 1, "COMP_LOCK": 0, "DUST_SIDE": 0}, 8),  # Set Q = 1
            ({"D": 1, "COMP_LOCK": 1, "DUST_SIDE": 0}, 8),  # Lock via Comparator!
            ({"D": 0, "COMP_LOCK": 1, "DUST_SIDE": 0}, 8),  # Locked -> Q MUST stay 1!
        ],
    })

    # 101. Sticky piston pulling a powered=true Observer silently clears powered=false without re-pulsing!
    # (Discovered live by Wave 3 Extreme Chaos Fuzzer seed=942!)
    b = CircuitBuilder("observer_pulled_while_powered_no_repulse")
    for x in range(0, 5):
        for z in range(0, 3):
            b.obsidian(x, 0, z)
    b.lever(0, 1, 1, attached="down")
    b.sticky_piston(1, 1, 1, facing="east")
    b.observer(2, 1, 1, facing="north", powered=False)  # outputs South into CopperBulb(2,1,2)!
    b.set(2, 1, 2, {"type": "copper_bulb", "lit": False, "powered": False})
    b.input_port("P", 0, 1, 1)
    b.output_port("OBS_POW", 2, 1, 1)
    b.output_port("BULB", 2, 1, 2)
    probes.append({
        "name": "observer_pulled_while_powered_no_repulse",
        "kind": "sequence",
        "circuit": b.build(),
        "steps": [
            ({"P": 0}, 6),
            ({"P": 1}, 4),   # push obs to (3,1,1); at GT+3 it arrives, at GT+5 Phase 1 turns powered=true, Phase 2 pulls it!
            ({"P": 0}, 12),  # arrives at (2,1,1) -> silently cleared to powered=false, NO re-pulse -> BULB stays 0!
        ],
    })

    return probes


def main() -> None:
    ap = argparse.ArgumentParser(description="Headed 101-probe Vanilla Minecraft Java 1.21.4 quirk suite")
    ap.add_argument("--player", help="Headed Minecraft player username (auto-detects first real player if omitted)")
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--mc-port", type=int, default=25565)
    ap.add_argument("--rcon-port", type=int, default=25575)
    ap.add_argument("--rcon-password", default="rsforge_rcon")
    ap.add_argument("--connect-only", action="store_true", help="Attach to an already running server")
    ap.add_argument("--with-bot", action="store_true", help="Also spawn optional Mineflayer RedstoneAgent actor")
    ap.add_argument("--launch-client", action="store_true", help="Open installed official Minecraft Launcher")
    ap.add_argument("--wait-timeout", type=float, default=180.0, help="Seconds to wait for headed Minecraft client")
    ap.add_argument("--dwell", type=float, default=0.05, help="Optional pause per probe for headed viewing")
    args = ap.parse_args()

    probes = build_all_probes()
    print(f"=== RUNNING {len(probes)}-PROBE HEADED VANILLA 1.21.4 QUIRK TORTURE SUITE ===")

    srv: Optional[MinecraftServer] = None
    rcon: Optional[RconClient] = None
    bot: Optional[MineflayerBot] = None
    mismatches: List[Dict[str, Any]] = []
    passed = 0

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
            time.sleep(0.5)

        player = wait_for_headed_client(
            rcon,
            player=args.player,
            timeout_s=args.wait_timeout,
            mc_host=args.host,
            mc_port=args.mc_port,
            launch_client=args.launch_client,
        )
        prep_lab_pad(rcon, (0, -59, 0))
        show_title(rcon, player, f"{len(probes)}-PROBE QUIRK SUITE", "Live Headed Java 1.21.4 Verification", "aqua")

        rcon.command("tick rate 1000")
        rcon.command("tick freeze")
        time.sleep(0.05)

        with RedstoneEngine() as eng:
            for idx, pr in enumerate(probes, 1):
                name = pr["name"]
                c = pr["circuit"]
                outputs = c.get("outputs", [])
                origin = (0, -59, 0)

                if pr["kind"] == "vectors":
                    settle = pr.get("settle", 12)
                    off = deploy_circuit(rcon, c, origin=origin)
                    frame_headed_camera(rcon, player, c, off)
                    tick_step_and_sync(rcon, settle, wait_s=0.04)
                    probe_ok = True
                    diffs = []
                    for vec in pr["vectors"]:
                        rs_out = eng.simulate(c, ticks=settle, inputs=vec)["outputs"]
                        for k, v in vec.items():
                            set_live_input(rcon, c, off, k, v)
                        tick_step_and_sync(rcon, settle, wait_s=0.04)
                        mc_out = {p["name"]: read_live_output(bot, rcon, c, off, p["name"]) for p in outputs}
                        if any(int(rs_out.get(k, 0)) != int(mc_out.get(k, 0)) for k in mc_out):
                            probe_ok = False
                            raw_mc = (
                                {p["name"]: bot.block_at((p["pos"][0] + off[0], p["pos"][1] + off[1], p["pos"][2] + off[2])) for p in outputs}
                                if bot is not None
                                else {}
                            )
                            diffs.append({"inputs": vec, "rsforge": rs_out, "mc_1_21_4": mc_out, "raw_mc": raw_mc})
                else:
                    off = deploy_circuit(rcon, c, origin=origin)
                    frame_headed_camera(rcon, player, c, off)
                    tick_step_and_sync(rcon, 10, wait_s=0.04)
                    sess = eng.sim_open(c, settle_ticks=10)
                    sid = int(sess["session_id"])
                    probe_ok = True
                    diffs = []
                    try:
                        for s_i, (inp, dt) in enumerate(pr["steps"]):
                            rs_step = eng.sim_step(sid, inputs=inp, ticks=dt)
                            rs_out = rs_step["outputs"]
                            for k, v in inp.items():
                                set_live_input(rcon, c, off, k, v)
                            tick_step_and_sync(rcon, dt, wait_s=0.04)
                            mc_out = {p["name"]: read_live_output(bot, rcon, c, off, p["name"]) for p in outputs}
                            if any(int(rs_out.get(k, 0)) != int(mc_out.get(k, 0)) for k in mc_out):
                                probe_ok = False
                                diffs.append({"step": s_i, "inputs": inp, "dt": dt, "rsforge": rs_out, "mc_1_21_4": mc_out})
                    finally:
                        eng.sim_close(sid)

                if probe_ok:
                    passed += 1
                    print(f"  [{idx:02d}/{len(probes)}] PASS     {name}")
                else:
                    print(f"  [{idx:02d}/{len(probes)}] MISMATCH {name}")
                    for d in diffs:
                        print(f"           DIFF: {d}")
                    mismatches.append({"name": name, "diffs": diffs})

                show_actionbar(
                    rcon,
                    player,
                    f"[{idx}/{len(probes)}] {name} | {'PASS' if probe_ok else 'MISMATCH'} ({passed}/{idx})",
                    "green" if probe_ok else "red",
                )
                if args.dwell > 0:
                    time.sleep(args.dwell)

        print("\n" + "=" * 80)
        print(f"  HEADED TORTURE SUITE RESULT ({player}): {passed}/{len(probes)} MATCHED ({len(mismatches)} QUIRKS CAUGHT!)")
        print("=" * 80)
        Path("outputs/quirk_suite_report.json").write_text(
            json.dumps(
                {
                    "verification_mode": "headed",
                    "headed_player": player,
                    "total": len(probes),
                    "passed": passed,
                    "mismatches": mismatches,
                },
                indent=2,
            ),
            encoding="utf-8",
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


if __name__ == "__main__":
    main()
