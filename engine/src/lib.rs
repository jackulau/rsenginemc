pub mod detmath;
pub mod compiler;
pub mod decompile;
pub mod drc;
pub mod enchanting;
pub mod fast_hash;
pub mod fluids;
pub mod item_work;
pub mod json;
pub mod library;
pub mod mechanics;
pub mod note_instruments;
pub mod optimize;
pub mod physics;
pub mod rpc;
pub mod sim;
pub mod storage;
pub mod timeline;
pub mod trades;
pub mod trials;
pub mod types;
pub mod verify;
pub mod versions;
pub mod walls;
pub mod world_logic;
#[cfg(target_arch = "wasm32")]
pub mod wasm_api;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::drc::run_drc;
    use crate::library::*;
    use crate::mechanics::*;
    use crate::optimize::*;
    use crate::sim::Simulator;
    use crate::types::*;
    use crate::verify::*;

    #[test]
    fn test_strong_vs_weak_power_and_redstone_block() {
        // Test 1: Dust pointing into solid block weakly powers it -> lights Lamp, does NOT power dust on other side!
        let mut c = Circuit::new("weak_vs_strong");
        for x in 0..=4 {
            c.set(Pos::new(x, 0, 0), Block::solid());
        }
        c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
        c.set(Pos::new(1, 1, 0), Block::dust());
        c.set(Pos::new(2, 1, 0), Block::solid()); // weakly powered by dust at (1,1,0)!
        c.set(Pos::new(3, 1, 0), Block::dust());  // must remain power=0 because (2,1,0) is only WEAKLY powered!
        c.set(Pos::new(2, 1, 1), Block::Lamp { lit: false }); // adjacent to weakly powered solid -> MUST light up!

        let sim = Simulator::from_circuit(&c);
        assert_eq!(strong_power_of_block(&sim.blocks, Pos::new(2, 1, 0)), 0);
        assert_eq!(weak_power_of_block(&sim.blocks, Pos::new(2, 1, 0)), 15);
        assert_eq!(sim.blocks.get(&Pos::new(3, 1, 0)), Some(&Block::Dust { power: 0, dot: false }));
        assert_eq!(sim.blocks.get(&Pos::new(2, 1, 1)), Some(&Block::Lamp { lit: true }));

        // Test 2: Repeater into solid block STRONGLY powers it -> DOES power dust on other side!
        let mut c2 = c.clone();
        c2.set(Pos::new(1, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
        let mut sim2 = Simulator::from_circuit(&c2);
        sim2.step_ticks(4);
        assert_eq!(strong_power_of_block(&sim2.blocks, Pos::new(2, 1, 0)), 15);
        assert_eq!(sim2.blocks.get(&Pos::new(3, 1, 0)), Some(&Block::Dust { power: 15, dot: false }));

        // Test 3: RedstoneBlock adjacent to Solid does NOT power Solid!
        let mut c3 = Circuit::new("rs_block_no_strong");
        c3.set(Pos::new(0, 1, 0), Block::RedstoneBlock);
        c3.set(Pos::new(1, 1, 0), Block::solid());
        c3.set(Pos::new(2, 1, 0), Block::Lamp { lit: false });
        let sim3 = Simulator::from_circuit(&c3);
        assert_eq!(weak_power_of_block(&sim3.blocks, Pos::new(1, 1, 0)), 0);
        assert_eq!(sim3.blocks.get(&Pos::new(2, 1, 0)), Some(&Block::Lamp { lit: false }));
    }

    #[test]
    fn test_glass_upward_only_diode_and_wire_cutting() {
        let c = build_glass_diode_tower();
        // Bottom -> Top MUST work!
        let mut sim = Simulator::from_circuit(&c);
        sim.set_input("BOT_IN", 1).unwrap();
        sim.step_ticks(2);
        assert_eq!(sim.read_output("TOP_OUT"), Some(1));

        // Top -> Bottom MUST BE BLOCKED by Glass!
        let mut sim2 = Simulator::from_circuit(&c);
        sim2.set_input("TOP_IN", 1).unwrap();
        sim2.step_ticks(2);
        assert_eq!(sim2.read_output("TOP_OUT"), Some(1));
        assert_eq!(sim2.read_output("BOT_OUT"), Some(0));

        // Solid block above lower dust MUST cut bidirectional diagonal wire, Glass above must NOT!
        let mut c3 = Circuit::new("cut_test");
        for x in 0..=3 {
            c3.set(Pos::new(x, 0, 0), Block::solid());
        }
        c3.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
        c3.set(Pos::new(1, 1, 0), Block::dust());
        c3.set(Pos::new(2, 1, 0), Block::solid());
        c3.set(Pos::new(2, 2, 0), Block::dust());
        c3.set(Pos::new(1, 2, 0), Block::solid()); // cuts diagonal!
        let sim3 = Simulator::from_circuit(&c3);
        assert_eq!(sim3.blocks.get(&Pos::new(2, 2, 0)), Some(&Block::Dust { power: 0, dot: false }));

        c3.set(Pos::new(1, 2, 0), Block::Glass); // Glass does NOT cut diagonal!
        let sim4 = Simulator::from_circuit(&c3);
        assert_eq!(sim4.blocks.get(&Pos::new(2, 2, 0)), Some(&Block::Dust { power: 14, dot: false }));
    }

    #[test]
    fn test_target_block_redirection() {
        let c = build_target_redirect();
        let vecs = build_vectors_from_spec(&c, "Y = A", None).unwrap();
        let rep = verify_truth_table(&c, &vecs, 12, 4, true);
        assert!(rep.verified, "Target redirect failed: {:?}", rep.counterexamples);

        // Replacing Target with normal Solid breaks redirection because wire runs parallel!
        let mut c2 = c.clone();
        c2.set(Pos::new(1, 1, 1), Block::solid());
        let rep2 = verify_truth_table(&c2, &vecs, 12, 4, true);
        assert!(!rep2.verified, "Parallel dust should NOT power plain Solid block!");
    }

    #[test]
    fn test_basic_gates_and_symbolic_sat_proof() {
        for (name, spec) in [
            ("not_gate", "Y = !A"),
            ("and_gate", "Y = A & B"),
            ("or_gate", "Y = A | B"),
            ("xor_gate", "Y = A ^ B"),
            ("half_adder", "S = A ^ B; C = A & B"),
        ] {
            let c = get_template(name).unwrap();
            let drc = run_drc(&c);
            assert!(drc.valid, "{} failed DRC: {:?}", name, drc.issues);

            let vecs = build_vectors_from_spec(&c, spec, None).unwrap();
            let tt = verify_truth_table(&c, &vecs, 24, 4, true);
            assert!(tt.verified, "{} failed truth table: {:?}", name, tt.counterexamples);

            let sat = verify_symbolic_sat(&c, spec, 24);
            assert!(sat.verified, "{} failed SAT proof: {:?}", name, sat);
        }
    }

    #[test]
    fn test_analog_comparator_math_and_through_solid_override() {
        let sub = build_analog_subtractor();
        let vecs = build_vectors_from_spec(&sub, "Y = sub(A, B)", None).unwrap();
        assert_eq!(vecs.len(), 256); // ALL 16x16 = 256 analog pairs!
        let rep = verify_truth_table(&sub, &vecs, 12, 4, true);
        assert!(rep.verified, "Analog subtractor failed: {:?}", rep.counterexamples);

        let cmp = build_analog_compare();
        let vecs2 = build_vectors_from_spec(&cmp, "Y = cmp(A, B)", None).unwrap();
        let rep2 = verify_truth_table(&cmp, &vecs2, 12, 4, true);
        assert!(rep2.verified, "Analog compare failed: {:?}", rep2.counterexamples);

        // Test Java through-solid-block signal-15 override!
        let mut c = Circuit::new("through_solid");
        for x in 0..=3 {
            c.set(Pos::new(x, 0, 0), Block::solid());
        }
        c.set(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Lectern, signal: 7, items: 0 });
        c.set(Pos::new(1, 1, 0), Block::solid());
        c.set(Pos::new(2, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        c.set(Pos::new(3, 1, 0), Block::dust());
        c.add_output("Y", Pos::new(3, 1, 0), PortKind::Analog);

        let mut sim = Simulator::from_circuit(&c);
        sim.step_ticks(4);
        assert_eq!(sim.read_output("Y"), Some(7)); // reads container through solid!

        // Weakly powering solid at power 10 (<15) should STILL read container (7)!
        c.set(Pos::new(1, 2, 0), Block::dust());
        c.set(Pos::new(1, 0, 1), Block::solid());
        // Strongly power solid at 15 via lever on top -> overrides to 15!
        c.set(Pos::new(1, 2, 0), Block::Lever { attached: Dir::Down, powered: true });
        let mut sim2 = Simulator::from_circuit(&c);
        sim2.step_ticks(4);
        assert_eq!(sim2.read_output("Y"), Some(15));
    }

    #[test]
    fn test_copper_bulb_tff_fsm_verification() {
        let c = build_copper_bulb_tff();
        let fsm = FsmSpec {
            initial_state: "OFF".into(),
            initial_inputs: BTreeMap::from([("T".into(), 0)]),
            initial_expected_outputs: BTreeMap::from([("Q".into(), 0)]),
            settle_ticks: 16,
            transitions: vec![
                FsmTransitionSpec {
                    from_state: "OFF".into(),
                    event_name: "pulse_T".into(),
                    action: InputAction::Pulse { port: "T".into(), high_val: 1, low_val: 0, duration_gt: 4 },
                    to_state: "ON".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 1)]),
                },
                FsmTransitionSpec {
                    from_state: "ON".into(),
                    event_name: "pulse_T".into(),
                    action: InputAction::Pulse { port: "T".into(), high_val: 1, low_val: 0, duration_gt: 4 },
                    to_state: "OFF".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 0)]),
                },
            ],
        };
        let rep = verify_fsm(&c, &fsm, 64);
        assert!(rep.verified, "Copper bulb TFF failed FSM: {:?}", rep);
    }

    #[test]
    fn test_sticky_piston_1tick_block_spitting_tff() {
        let c = build_sticky_piston_tff();
        // 2-GT (1-RT) pulse MUST spit RedstoneBlock (OFF -> ON), and a second 2-GT pulse MUST pull it back (ON -> OFF)!
        let fsm = FsmSpec {
            initial_state: "OFF".into(),
            initial_inputs: BTreeMap::from([("PULSE".into(), 0)]),
            initial_expected_outputs: BTreeMap::from([("Q".into(), 0)]),
            settle_ticks: 16,
            transitions: vec![
                FsmTransitionSpec {
                    from_state: "OFF".into(),
                    event_name: "spit_2gt".into(),
                    action: InputAction::Pulse { port: "PULSE".into(), high_val: 1, low_val: 0, duration_gt: 2 },
                    to_state: "ON".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 1)]),
                },
                FsmTransitionSpec {
                    from_state: "ON".into(),
                    event_name: "pull_2gt".into(),
                    action: InputAction::Pulse { port: "PULSE".into(), high_val: 1, low_val: 0, duration_gt: 2 },
                    to_state: "OFF".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 0)]),
                },
            ],
        };
        let rep = verify_fsm(&c, &fsm, 64);
        assert!(rep.verified, "Sticky piston 1-RT block-spit TFF failed: {:?}", rep);

        // 1-click rising-edge monostable: flipping Lever ON once spits RedstoneBlock automatically!
        let mut click_sim = Simulator::from_circuit(&c);
        click_sim.set_input("PULSE", 1).unwrap();
        click_sim.run_until_settled(16);
        assert_eq!(click_sim.read_output("Q"), Some(1));

        // Contrast on a bare Sticky Piston (no monostable): a 4-GT (2-RT) pulse MUST NOT spit — pulls right back!
        let mut raw = Circuit::new("raw_sticky_4gt");
        for x in 0..=4 {
            raw.set(Pos::new(x, 0, 0), Block::solid());
        }
        raw.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        raw.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: true, extended: false });
        raw.set(Pos::new(2, 1, 0), Block::RedstoneBlock);
        raw.set(Pos::new(4, 1, 0), Block::Lamp { lit: false });
        raw.add_input("PULSE", Pos::new(0, 1, 0), PortKind::Digital);
        raw.add_output("Q", Pos::new(4, 1, 0), PortKind::Digital);
        let mut sim = Simulator::from_circuit(&raw);
        sim.set_input("PULSE", 1).unwrap();
        sim.step_ticks(4);
        sim.set_input("PULSE", 0).unwrap();
        sim.run_until_settled(16);
        assert_eq!(sim.read_output("Q"), Some(0));
        assert_eq!(sim.blocks.get(&Pos::new(2, 1, 0)), Some(&Block::RedstoneBlock));
    }

    #[test]
    fn test_repeater_locking_dlatch_and_sr_latch_fsm() {
        let dlatch = build_repeater_dlatch();
        let fsm = FsmSpec {
            initial_state: "S0".into(),
            initial_inputs: BTreeMap::from([("D".into(), 0), ("LOCK".into(), 0)]),
            initial_expected_outputs: BTreeMap::from([("Q".into(), 0)]),
            settle_ticks: 16,
            transitions: vec![
                FsmTransitionSpec {
                    from_state: "S0".into(),
                    event_name: "write_1".into(),
                    action: InputAction::Set(BTreeMap::from([("D".into(), 1), ("LOCK".into(), 0)])),
                    to_state: "S1".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 1)]),
                },
                FsmTransitionSpec {
                    from_state: "S1".into(),
                    event_name: "lock_1".into(),
                    action: InputAction::Set(BTreeMap::from([("D".into(), 1), ("LOCK".into(), 1)])),
                    to_state: "LOCKED_1".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 1)]),
                },
                FsmTransitionSpec {
                    from_state: "LOCKED_1".into(),
                    event_name: "change_D_while_locked".into(),
                    action: InputAction::Set(BTreeMap::from([("D".into(), 0), ("LOCK".into(), 1)])),
                    to_state: "LOCKED_1_D0".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 1)]), // MUST HOLD 1!
                },
                FsmTransitionSpec {
                    from_state: "LOCKED_1_D0".into(),
                    event_name: "unlock".into(),
                    action: InputAction::Set(BTreeMap::from([("D".into(), 0), ("LOCK".into(), 0)])),
                    to_state: "S0".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 0)]),
                },
            ],
        };
        let rep = verify_fsm(&dlatch, &fsm, 64);
        assert!(rep.verified, "Repeater D-latch failed: {:?}", rep);

        // SR-Latch FSM
        let sr = build_sr_latch();
        let sr_fsm = FsmSpec {
            initial_state: "RESET".into(),
            initial_inputs: BTreeMap::from([("S".into(), 0), ("R".into(), 0)]),
            initial_expected_outputs: BTreeMap::from([("Q".into(), 0), ("Qn".into(), 1)]),
            settle_ticks: 16,
            transitions: vec![
                FsmTransitionSpec {
                    from_state: "RESET".into(),
                    event_name: "pulse_S".into(),
                    action: InputAction::Pulse { port: "S".into(), high_val: 1, low_val: 0, duration_gt: 4 },
                    to_state: "SET".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 1), ("Qn".into(), 0)]),
                },
                FsmTransitionSpec {
                    from_state: "SET".into(),
                    event_name: "pulse_R".into(),
                    action: InputAction::Pulse { port: "R".into(), high_val: 1, low_val: 0, duration_gt: 4 },
                    to_state: "RESET".into(),
                    expected_outputs: BTreeMap::from([("Q".into(), 0), ("Qn".into(), 1)]),
                },
            ],
        };
        let sr_rep = verify_fsm(&sr, &sr_fsm, 64);
        assert!(sr_rep.verified, "SR latch failed: {:?}", sr_rep);
    }

    #[test]
    fn test_qc_bud_piston_and_slime_honey() {
        // QC + BUD: placing RedstoneBlock 2 blocks above piston (through Air) BUDs it (does NOT extend yet!),
        // then updating a direct neighbor causes it to fire!
        let c = build_qc_bud_piston();
        let mut sim = Simulator::from_circuit(&c);
        sim.set_input("QC_SRC", 1).unwrap();
        sim.step_ticks(4);
        assert_eq!(sim.read_output("EXTENDED"), Some(0), "Piston should be BUDded, not extended yet!");
        // Send neighbor update next to piston -> fires via QC!
        sim.trigger_block_update(Pos::new(0, 1, 0));
        sim.run_until_settled(8);
        assert_eq!(sim.read_output("EXTENDED"), Some(1), "Piston should extend after BUD update!");
        assert_eq!(sim.read_output("PUSHED"), Some(1));

        // Slime + Honey separation test!
        let sh = build_slime_honey_pusher();
        let mut sim2 = Simulator::from_circuit(&sh);
        sim2.set_input("PUSH", 1).unwrap();
        sim2.run_until_settled(10);
        assert_eq!(sim2.read_output("SLIME_CARGO_MOVED"), Some(1), "Slime MUST drag attached solid block!");
        assert_eq!(sim2.read_output("HONEY_STAYED"), Some(1), "Slime MUST NOT drag adjacent Honey block!");
    }

    #[test]
    fn test_torch_burnout_and_clocks() {
        // Classic 1-torch self-short-circuit burnout!
        let mut c = Circuit::new("burnout_test");
        c.set(Pos::new(0, 0, 0), Block::solid());
        c.set(Pos::new(1, 0, 0), Block::solid());
        c.set(Pos::new(0, 1, 0), Block::solid());
        c.set(Pos::new(1, 1, 0), Block::Torch { attached: Dir::West, lit: true }); // powers block above (1,2,0)
        c.set(Pos::new(1, 2, 0), Block::solid()); // strongly powered by torch!
        c.set(Pos::new(0, 2, 0), Block::dust());  // reads strong power from (1,2,0) -> weakly powers (0,1,0) -> turns torch OFF!
        let mut sim = Simulator::from_circuit(&c).with_events(true);
        sim.step_ticks(80);
        assert!(sim.burnout_count >= 1, "Short-circuited torch MUST burn out after 8 toggles in 60 GT!");

        // Observer 4-GT clock verification!
        let obs = build_observer_clock();
        let trep = verify_temporal(
            &obs,
            &[],
            40,
            &[
                TemporalProp::NoBurnout { name: "no_burnout".into() },
                TemporalProp::ClockPeriod {
                    name: "obs_4gt_period".into(),
                    port: "CLK".into(),
                    min_period_gt: 4,
                    max_period_gt: 4,
                    min_cycles: 5,
                },
            ],
        );
        assert!(trep.verified, "Observer clock failed: {:?}", trep.results);

        // Etho Hopper Clock verification!
        let etho = build_etho_hopper_clock();
        let erep = verify_temporal(
            &etho,
            &[],
            240,
            &[
                TemporalProp::NoBurnout { name: "no_burnout".into() },
                TemporalProp::ClockPeriod {
                    name: "etho_period".into(),
                    port: "CLK".into(),
                    min_period_gt: 40,
                    max_period_gt: 100,
                    min_cycles: 2,
                },
            ],
        );
        assert!(erep.verified, "Etho hopper clock failed: {:?}", erep.results);
    }

    #[test]
    fn test_tileability_formal_verifier() {
        let good = build_tileable_1wide_not();
        let tr1 = verify_tileable(&good, (0, 0, 1), 16);
        assert!(tr1.tileable, "1-wide tileable NOT should pass: {:?}", tr1);

        let bad = build_nontileable_dust_not();
        let tr2 = verify_tileable(&bad, (0, 0, 1), 16);
        assert!(!tr2.tileable && tr2.crosstalk_detected, "Dust NOT should fail 1-wide tiling!");
    }

    #[test]
    fn test_hill_climb_compaction_and_synthesis() {
        // 1. Compact & speed up `xor_bulky` under formal equivalence proof!
        let bulky = build_xor_bulky();
        let vecs = build_vectors_from_spec(&bulky, "Y = A ^ B", None).unwrap();
        let cfg = OptimizeConfig {
            strategy: SearchStrategy::Hybrid,
            objective: Objective::Balanced,
            steps: 250,
            restarts: 1,
            seed: 7,
            settle_ticks: 24,
            ..Default::default()
        };
        let opt = optimize_circuit(&bulky, &vecs, &cfg);
        assert!(opt.best_metrics.verified);
        assert!(
            opt.best_metrics.volume < opt.initial_metrics.volume,
            "Volume should shrink: {} -> {}",
            opt.initial_metrics.volume,
            opt.best_metrics.volume
        );
        assert!(
            opt.best_metrics.worst_latency_gt < opt.initial_metrics.worst_latency_gt,
            "Latency should drop: {} -> {}",
            opt.initial_metrics.worst_latency_gt,
            opt.best_metrics.worst_latency_gt
        );

        // 2. Synthesize a NOT gate from an empty floor + ports using hill-climbing!
        let mut blank = Circuit::new("synth_not");
        for x in 0..=4 {
            blank.set(Pos::new(x, 0, 0), Block::solid());
        }
        blank.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        blank.set(Pos::new(4, 1, 0), Block::Lamp { lit: false });
        blank.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
        blank.add_output("Y", Pos::new(4, 1, 0), PortKind::Digital);

        let not_vecs = build_vectors_from_spec(&blank, "Y = !A", None).unwrap();
        let synth_cfg = OptimizeConfig {
            strategy: SearchStrategy::Hybrid,
            objective: Objective::Volume,
            steps: 800,
            restarts: 3,
            seed: 123,
            settle_ticks: 16,
            editable_bounds: Some(Bounds::new(Pos::new(0, 0, 0), Pos::new(4, 2, 0))),
            allow_analog: false,
            ..Default::default()
        };
        let srep = optimize_circuit(&blank, &not_vecs, &synth_cfg);
        assert!(
            srep.best_metrics.verified,
            "Synthesizer should discover a verified NOT gate! best acc={}",
            srep.best_metrics.accuracy
        );
    }

    #[test]
    fn test_cross_version_java_vs_bedrock_and_history() {
        use crate::versions::MinecraftVersion;

        // 1. Classic NOT gate with Redstone Lamp fails Beta 1.7.3 (Lamps added in Java 1.2.1),
        //    passes Java 1.5..26.1 & Bedrock! Replacing the Lamp with Dust passes ALL 12 versions!
        let not_g = build_not_gate();
        let not_vecs = build_vectors_from_spec(&not_g, "Y = !A", None).unwrap();
        let cv = verify_cross_version(&not_g, &not_vecs, &MinecraftVersion::ALL, 20, true);
        assert!(
            !cv.entries[0].verified && cv.entries[0].reason.contains("lamp"),
            "NOT gate with Redstone Lamp must fail Beta 1.7.3 DRC: {:?}",
            cv.entries[0]
        );
        assert!(
            cv.entries.iter().skip(1).all(|e| e.verified),
            "NOT gate should pass Java 1.5..26.1 & Bedrock: {:?}",
            cv.entries
        );

        let mut beta_not = not_g.clone();
        beta_not.set(Pos::new(3, 1, 0), Block::Dust { power: 0, dot: false });
        let cv_beta = verify_cross_version(&beta_not, &not_vecs, &MinecraftVersion::ALL, 20, true);
        assert!(
            cv_beta.all_verified,
            "Beta-era Dust NOT gate should pass on ALL 12 Minecraft versions: {:?}",
            cv_beta.entries
        );

        // 2. XOR gate uses Comparators -> fails Beta 1.7.3 DRC, PASSES Java 1.5..1.21 AND Bedrock!
        let xor_g = build_xor_gate();
        let xor_vecs = build_vectors_from_spec(&xor_g, "Y = A ^ B", None).unwrap();
        let cv_xor = verify_cross_version(&xor_g, &xor_vecs, &MinecraftVersion::ALL, 24, true);
        assert!(!cv_xor.entries[0].verified, "XOR with Comparators must fail Beta 1.7.3 DRC!");
        assert!(cv_xor.entries.iter().skip(1).all(|e| e.verified), "XOR should pass Java 1.5..1.21 & Bedrock: {:?}", cv_xor.entries);

        // 3. Bedrock has NO QC & NO sticky piston block spitting, AND CAN push Chests!
        let qc = build_qc_bud_piston();
        let mut b_sim = Simulator::from_circuit_version(&qc, MinecraftVersion::Bedrock1_21);
        b_sim.set_input("QC_SRC", 1).unwrap();
        b_sim.trigger_block_update(Pos::new(0, 1, 0));
        b_sim.run_until_settled(10);
        assert_eq!(b_sim.read_output("EXTENDED"), Some(0), "Bedrock MUST NOT have Quasi-Connectivity!");

        let spit = build_sticky_piston_tff();
        let mut b_spit = Simulator::from_circuit_version(&spit, MinecraftVersion::Bedrock1_21);
        b_spit.set_input("PULSE", 1).unwrap();
        b_spit.step_ticks(2);
        b_spit.set_input("PULSE", 0).unwrap();
        b_spit.run_until_settled(16);
        assert_eq!(b_spit.read_output("Q"), Some(0), "Bedrock sticky piston MUST NOT spit blocks on 2-GT pulse!");

        let chest = build_bedrock_movable_chest();
        let mut bc_be = Simulator::from_circuit_version(&chest, MinecraftVersion::Bedrock1_21);
        bc_be.set_input("PUSH", 1).unwrap();
        bc_be.run_until_settled(12);
        assert_eq!(bc_be.read_output("CHEST_MOVED"), Some(1), "Bedrock MUST push Chests!");

        let mut bc_je = Simulator::from_circuit_version(&chest, MinecraftVersion::Java1_21);
        bc_je.set_input("PUSH", 1).unwrap();
        bc_je.run_until_settled(12);
        assert_eq!(bc_je.read_output("CHEST_MOVED"), Some(0), "Java MUST NOT push Chests!");

        // 4. Glass downward dust: blocked in Java, ALLOWED in Bedrock!
        let glass = build_glass_diode_tower();
        let mut g_be = Simulator::from_circuit_version(&glass, MinecraftVersion::Bedrock1_21);
        g_be.set_input("TOP_IN", 1).unwrap();
        g_be.step_ticks(2);
        assert_eq!(g_be.read_output("BOT_OUT"), Some(1), "Bedrock Glass allows downward dust!");

        // 5. Copper Bulb fails DRC in Java 1.16, passes in Java 1.21!
        let bulb = build_copper_bulb_tff();
        assert!(!crate::drc::run_drc_for_version(&bulb, MinecraftVersion::Java1_16).valid);
        assert!(crate::drc::run_drc_for_version(&bulb, MinecraftVersion::Java1_21).valid);
    }

    #[test]
    fn test_physics_gravity_fluids_sculk_minecart_and_tnt_cannon() {
        // 1. Gravity Sand Door: retracting support drops sand to (3,1,0)
        let sand = build_sand_gravity_door();
        let srep = verify_physics(
            &sand,
            &[(1, "HOLD".into(), 0)],
            30,
            &[PhysicsAssertion::BlockKindAt {
                name: "sand_landed".into(),
                tick: 25,
                pos: Pos::new(3, 1, 0),
                expected_kind: "sand".into(),
            }],
        );
        assert!(srep.verified, "Sand gravity door failed: {:?}", srep.results);

        // 2. Cobblestone Generator & Concrete Hardener
        let cob = build_cobble_generator();
        let crep = verify_physics(
            &cob,
            &[],
            5,
            &[PhysicsAssertion::BlockKindAt {
                name: "cobble_formed".into(),
                tick: 3,
                pos: Pos::new(2, 1, 1),
                expected_kind: "cobblestone".into(),
            }],
        );
        assert!(crep.verified, "Cobble gen failed: {:?}", crep.results);

        let conc = build_concrete_hardener();
        let hrep = verify_physics(
            &conc,
            &[],
            5,
            &[PhysicsAssertion::BlockKindAt {
                name: "concrete_hardened".into(),
                tick: 3,
                pos: Pos::new(2, 1, 0),
                expected_kind: "red_concrete".into(),
            }],
        );
        assert!(hrep.verified, "Concrete hardener failed: {:?}", hrep.results);

        // 3. Wireless Calibrated Sculk Sensor + Wool Occlusion!
        let sculk = build_wireless_sculk_bridge();
        let rx_ok = verify_physics(
            &sculk,
            &[(2, "TRIGGER".into(), 1)],
            20,
            &[PhysicsAssertion::OutputReaches {
                name: "wireless_rx".into(),
                port: "RX".into(),
                min_value: 1,
                within_gt: 12,
            }],
        );
        assert!(rx_ok.verified, "Sculk wireless bridge failed: {:?}", rx_ok.results);

        // Place White Wool wall at (4,1,0) between NoteBlock and SculkSensor -> MUST BLOCK!
        let mut sculk_wool = sculk.clone();
        sculk_wool.set(Pos::new(4, 1, 0), Block::solid_mat(Material::Wool(0)));
        let rx_blocked = verify_physics(
            &sculk_wool,
            &[(2, "TRIGGER".into(), 1)],
            20,
            &[PhysicsAssertion::OutputNeverExceeds {
                name: "wool_occluded".into(),
                port: "RX".into(),
                max_value: 0,
            }],
        );
        assert!(rx_blocked.verified, "Wool MUST occlude Sculk vibration: {:?}", rx_blocked.results);

        // 4. Minecart Station + Blue Ice Item Highway + Daylight Lamp
        let cart = build_minecart_station();
        let mrep = verify_physics(
            &cart,
            &[(1, "LAUNCH".into(), 1)],
            40,
            &[PhysicsAssertion::OutputReaches {
                name: "cart_detected".into(),
                port: "DETECTED".into(),
                min_value: 1,
                within_gt: 35,
            }],
        );
        assert!(mrep.verified, "Minecart station failed: {:?}", mrep.results);

        let ice = build_blue_ice_item_highway();
        let irep = verify_physics(
            &ice,
            &[(1, "FIRE".into(), 1)],
            80,
            &[PhysicsAssertion::ContainerMinItems {
                name: "hopper_caught_item".into(),
                pos: Pos::new(5, 0, 0),
                min_items: 1,
            }],
        );
        assert!(irep.verified, "Blue ice item highway failed: {:?}", irep.results);

        let mut dl = build_daylight_lamp();
        dl.world_time = 6000; // Noon -> inverted lamp OFF
        let sim_day = Simulator::from_circuit(&dl);
        assert_eq!(sim_day.read_output("LAMP"), Some(0));
        dl.world_time = 18000; // Midnight -> inverted lamp ON
        let sim_night = Simulator::from_circuit(&dl);
        assert_eq!(sim_night.read_output("LAMP"), Some(1));

        // 5. Real Water-Shielded TNT Cannon + Physics Hill-Climbing!
        let cannon = build_tnt_cannon();
        let target = [24.0, 2.0, 1.5];
        let opt_c = optimize_tnt_cannon(&cannon, "FIRE", target, 140, 25, 42);
        assert_eq!(opt_c.self_damage, 0, "Water-shielded Obsidian TNT cannon MUST suffer 0 self-damage!");
        assert!(
            opt_c.best_impact_pos[0] > 10.0,
            "TNT cannon payload MUST launch far downrange (+X), got {:?}",
            opt_c.best_impact_pos
        );
        assert!(
            opt_c.best_dist <= opt_c.initial_dist,
            "Hill-climbing should improve or match target distance: {:.2} -> {:.2}",
            opt_c.initial_dist,
            opt_c.best_dist
        );
    }

    #[test]
    fn test_live_verified_mojang_1_21_4_quirks() {
        // 1. Copper Bulb is NON-conductive, does NOT cut climbing dust, and acts as an upward-only diode!
        let bulb = Block::CopperBulb { lit: false, powered: false };
        assert!(!bulb.is_conductor(), "Mojang 1.21.4: Copper Bulb MUST be non-conductive!");

        // Wire-cut test with Copper Bulb above lower dust
        let mut c_cut = Circuit::new("bulb_no_wire_cut");
        for x in 0..=2 {
            c_cut.set(Pos::new(x, 0, 0), Block::solid());
        }
        c_cut.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
        c_cut.set(Pos::new(1, 1, 0), Block::dust());
        c_cut.set(Pos::new(1, 2, 0), bulb.clone());
        c_cut.set(Pos::new(2, 1, 0), Block::solid());
        c_cut.set(Pos::new(2, 2, 0), Block::dust());
        c_cut.add_output("Y", Pos::new(2, 2, 0), PortKind::Analog);
        let s_cut = Simulator::from_circuit(&c_cut);
        assert_eq!(s_cut.read_output("Y"), Some(14), "Copper Bulb MUST NOT cut climbing dust!");

        // 2. Bottom dust climbing UP onto transparent Glass connects geometrically (redirects away from South lamp!)
        let mut c_bend = Circuit::new("glass_climb_redirects_bottom_dust");
        for x in 0..=3 {
            for z in 0..=2 {
                c_bend.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        c_bend.set(Pos::new(1, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
        c_bend.set(Pos::new(1, 1, 1), Block::dust());
        c_bend.set(Pos::new(2, 1, 1), Block::Glass);
        c_bend.set(Pos::new(2, 2, 1), Block::dust());
        c_bend.set(Pos::new(1, 1, 2), Block::Lamp { lit: false });
        c_bend.add_output("LAMP", Pos::new(1, 1, 2), PortKind::Digital);
        c_bend.add_output("TOP", Pos::new(2, 2, 1), PortKind::Analog);
        let mut s_bend = Simulator::from_circuit(&c_bend);
        s_bend.step_ticks(4);
        assert_eq!(s_bend.read_output("TOP"), Some(14));
        assert_eq!(s_bend.read_output("LAMP"), Some(0), "Dust climbing Glass MUST bend N-E and NOT power South lamp!");

        // 3. Tick-0 BUD/QC order: direct-powered piston extends first and blocks diagonal BUD neighbor!
        let mut c_bud = Circuit::new("piston_blocked_by_extended_piston");
        for x in 0..=3 {
            c_bud.set(Pos::new(x, 0, 0), Block::solid());
        }
        c_bud.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        c_bud.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
        c_bud.set(Pos::new(2, 1, 0), Block::Piston { facing: Dir::South, sticky: false, extended: false });
        c_bud.set(Pos::new(2, 2, 0), Block::RedstoneBlock);
        c_bud.add_input("P", Pos::new(0, 1, 0), PortKind::Digital);
        c_bud.add_output("EXT1", Pos::new(1, 1, 0), PortKind::Digital);
        c_bud.add_output("EXT2", Pos::new(2, 1, 0), PortKind::Digital);
        let mut s_bud = Simulator::from_circuit(&c_bud);
        s_bud.step_ticks(6);
        assert_eq!(s_bud.read_output("EXT2"), Some(1));
        assert_eq!(s_bud.read_output("EXT1"), Some(0));
        s_bud.set_input("P", 1).unwrap();
        s_bud.step_ticks(6);
        assert_eq!(s_bud.read_output("EXT1"), Some(0), "Extended piston at (2,1,0) MUST block piston (1,1,0)!");

        // 4. Support-loss popping: pushing a solid block breaks dust/torch/repeater sitting on top!
        let mut c_pop = Circuit::new("piston_breaks_dependent_on_support");
        for x in 0..=5 {
            c_pop.set(Pos::new(x, 0, 0), Block::solid());
        }
        c_pop.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        c_pop.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
        c_pop.set(Pos::new(2, 1, 0), Block::solid());
        c_pop.set(Pos::new(3, 1, 0), Block::solid());
        c_pop.set(Pos::new(2, 2, 0), Block::dust());
        c_pop.set(Pos::new(3, 2, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
        c_pop.add_input("P", Pos::new(0, 1, 0), PortKind::Digital);
        let mut s_pop = Simulator::from_circuit(&c_pop);
        s_pop.set_input("P", 1).unwrap();
        s_pop.step_ticks(8);
        assert!(s_pop.blocks.get(&Pos::new(2, 2, 0)).is_none(), "Dust MUST pop when support block moves!");
        assert!(s_pop.blocks.get(&Pos::new(3, 2, 0)).is_none(), "Repeater MUST pop when support block moves!");

        // 5. Pistons PUSH rails onto sturdy floors (NOT destroy!) & SculkSensor/DaylightDetector are IMMOVABLE on Java!
        let mut c_rail = Circuit::new("piston_pushes_rail");
        for x in 0..=4 {
            c_rail.set(Pos::new(x, 0, 0), Block::solid());
        }
        c_rail.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
        c_rail.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
        c_rail.set(Pos::new(2, 1, 0), Block::Rail { kind: RailKind::Powered, axis: RailAxis::NorthSouth, powered: false });
        let mut s_rail = Simulator::from_circuit(&c_rail);
        s_rail.step_ticks(8);
        assert!(matches!(s_rail.blocks.get(&Pos::new(3, 1, 0)), Some(Block::Rail { .. })), "Piston MUST push rail onto sturdy floor!");

        assert!(!Block::SculkSensor { calibrated: false, facing: Dir::North, power: 0, frequency: 0, cooldown: 0 }.is_piston_movable());
        assert!(!Block::DaylightDetector { inverted: false, power: 0 }.is_piston_movable());

        // 6. Observer ignores Comparator analog changes (5 -> 6) and redstone-powered Target blocks!
        let mut c_obs = Circuit::new("obs_ignores_comp_analog_and_target");
        for x in 0..=5 {
            c_obs.set(Pos::new(x, 0, 0), Block::solid());
        }
        c_obs.set(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Lectern, signal: 0, items: 0 });
        c_obs.set(Pos::new(1, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        c_obs.set(Pos::new(2, 1, 0), Block::Observer { facing: Dir::West, powered: false });
        c_obs.set(Pos::new(3, 1, 0), bulb.clone());
        c_obs.add_input("S", Pos::new(0, 1, 0), PortKind::Analog);
        c_obs.add_output("BULB", Pos::new(3, 1, 0), PortKind::Digital);
        let mut s_obs = Simulator::from_circuit(&c_obs);
        s_obs.set_input("S", 5).unwrap();
        s_obs.step_ticks(10);
        assert_eq!(s_obs.read_output("BULB"), Some(1), "0 -> 5 changes powered=false->true -> Observer MUST fire!");
        s_obs.set_input("S", 6).unwrap();
        s_obs.step_ticks(10);
        assert_eq!(s_obs.read_output("BULB"), Some(1), "5 -> 6 keeps powered=true -> Observer MUST NOT fire!");
        s_obs.set_input("S", 12).unwrap();
        s_obs.step_ticks(10);
        assert_eq!(s_obs.read_output("BULB"), Some(1), "6 -> 12 keeps powered=true -> Observer MUST NOT fire!");

        // Target[power] stays 0 under redstone dust (projectile-only) -> Observer watching Target never fires!
        let mut c_tgt = Circuit::new("target_no_obs_trigger");
        for x in 0..=4 {
            c_tgt.set(Pos::new(x, 0, 0), Block::solid());
        }
        c_tgt.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        c_tgt.set(Pos::new(1, 1, 0), Block::dust());
        c_tgt.set(Pos::new(2, 1, 0), Block::Target { power: 0 });
        c_tgt.set(Pos::new(3, 1, 0), Block::Observer { facing: Dir::West, powered: false });
        c_tgt.set(Pos::new(4, 1, 0), bulb.clone());
        c_tgt.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
        c_tgt.add_output("BULB", Pos::new(4, 1, 0), PortKind::Digital);
        let mut s_tgt = Simulator::from_circuit(&c_tgt);
        s_tgt.set_input("A", 1).unwrap();
        s_tgt.step_ticks(10);
        assert_eq!(s_tgt.blocks.get(&Pos::new(2, 1, 0)), Some(&Block::Target { power: 0 }));
        assert_eq!(s_tgt.read_output("BULB"), Some(0), "Redstone dust powering Target MUST NOT fire Observer!");

        // 7. Sticky piston pulling a powered=true Observer clears powered=false on arrival without re-pulsing!
        let mut c_op = Circuit::new("obs_pulled_while_powered");
        for x in 0..=4 {
            for z in 0..=2 {
                c_op.set(Pos::new(x, 0, z), Block::Obsidian);
            }
        }
        c_op.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
        c_op.set(Pos::new(1, 1, 1), Block::Piston { facing: Dir::East, sticky: true, extended: false });
        c_op.set(Pos::new(2, 1, 1), Block::Observer { facing: Dir::North, powered: false });
        c_op.set(Pos::new(2, 1, 2), bulb);
        c_op.add_input("P", Pos::new(0, 1, 1), PortKind::Digital);
        c_op.add_output("OBS", Pos::new(2, 1, 1), PortKind::Digital);
        c_op.add_output("BULB", Pos::new(2, 1, 2), PortKind::Digital);
        let mut s_op = Simulator::from_circuit(&c_op);
        s_op.set_input("P", 1).unwrap();
        s_op.step_ticks(4);
        s_op.set_input("P", 0).unwrap();
        s_op.step_ticks(12);
        assert_eq!(s_op.read_output("OBS"), Some(0), "Pulled powered=true Observer MUST NOT get stuck powered=true!");
        assert_eq!(s_op.read_output("BULB"), Some(0), "Pulled powered=true Observer MUST clear silently without re-pulsing!");
    }

    #[test]
    fn test_live_verified_all_versions_and_bedrock_quirks() {
        use crate::versions::MinecraftVersion as MV;

        // 1. Comparator side RedstoneBlock: REJECTED on Java 1.5/1.8 & Bedrock, ACCEPTED on Java 1.11..1.21Exp!
        let mut c_cs = Circuit::new("comp_side_rb");
        for x in 0..=3 {
            for z in 0..=1 {
                c_cs.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        c_cs.set(Pos::new(0, 1, 0), Block::RedstoneBlock);
        c_cs.set(Pos::new(1, 1, 0), Block::dust());
        c_cs.set(Pos::new(2, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Subtract, output: 0 });
        c_cs.set(Pos::new(3, 1, 0), Block::dust());
        c_cs.set(Pos::new(2, 1, 1), Block::RedstoneBlock);
        c_cs.add_output("OUT", Pos::new(3, 1, 0), PortKind::Analog);
        for (ver, expected) in [
            (MV::Java1_5, 15),
            (MV::Java1_8, 15),
            (MV::Java1_11, 0),
            (MV::Java1_16, 0),
            (MV::Java1_21, 0),
            (MV::Java1_21Exp, 0),
            (MV::Bedrock1_21, 15),
        ] {
            let mut s = Simulator::from_circuit_version(&c_cs, ver);
            s.step_ticks(8);
            assert_eq!(s.read_output("OUT"), Some(expected), "comp_side_rb failed on {}", ver);
        }

        // 2. Comparator through-solid powered at 15: Java overrides to 15; Bedrock ALWAYS reads container (even empty=0)!
        let mut c_ts = Circuit::new("comp_through_solid_15");
        for x in 0..=3 {
            for z in 0..=2 {
                c_ts.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        c_ts.set(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Composter, signal: 3, items: 0 });
        c_ts.set(Pos::new(1, 1, 0), Block::solid());
        c_ts.set(Pos::new(2, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        c_ts.set(Pos::new(3, 1, 0), Block::dust());
        c_ts.set(Pos::new(1, 1, 1), Block::Repeater { facing: Dir::North, delay: 1, powered: false, locked: false });
        c_ts.set(Pos::new(1, 1, 2), Block::RedstoneBlock);
        c_ts.add_output("OUT", Pos::new(3, 1, 0), PortKind::Analog);
        let mut s_je = Simulator::from_circuit_version(&c_ts, MV::Java1_21);
        s_je.step_ticks(8);
        assert_eq!(s_je.read_output("OUT"), Some(15));
        let mut s_be = Simulator::from_circuit_version(&c_ts, MV::Bedrock1_21);
        s_be.step_ticks(8);
        assert_eq!(s_be.read_output("OUT"), Some(3), "Bedrock container MUST beat strong-15 solid!");

        // 3. Trapdoor breaks when pushed in Beta 1.7 / 1.5 / 1.8, moves in 1.11+ & Bedrock!
        //    NoteBlock blocked in Beta 1.7..1.11, moves in 1.16+ & Bedrock!
        //    SculkSensor immovable on BOTH Java AND Bedrock!
        let trap = Block::Trapdoor { open: false };
        assert!(trap.breaks_when_pushed_in(MV::JavaBeta1_7.rules()));
        assert!(trap.breaks_when_pushed_in(MV::Java1_5.rules()));
        assert!(trap.breaks_when_pushed_in(MV::Java1_8.rules()));
        assert!(!trap.breaks_when_pushed_in(MV::Java1_11.rules()));
        assert!(!trap.breaks_when_pushed_in(MV::Bedrock1_21.rules()));

        let nb = Block::NoteBlock { powered: false, note: 0 };
        assert!(!nb.is_piston_movable_in(MV::Java1_5.rules()));
        assert!(!nb.is_piston_movable_in(MV::Java1_8.rules()));
        assert!(!nb.is_piston_movable_in(MV::Java1_11.rules()));
        assert!(nb.is_piston_movable_in(MV::Java1_16.rules()));
        assert!(nb.is_piston_movable_in(MV::Bedrock1_21.rules()));

        let sculk = Block::SculkSensor { calibrated: false, facing: Dir::North, power: 0, frequency: 0, cooldown: 0 };
        assert!(!sculk.is_piston_movable_in(MV::Java1_21.rules()));
        assert!(!sculk.is_piston_movable_in(MV::Bedrock1_21.rules()));

        // 4. Pre-1.16 dust climbing Glowstone does NOT bend away from South lamp; 1.16+ & Bedrock DO bend!
        let mut c_gl = Circuit::new("glowstone_climb_bend");
        for x in 0..=3 {
            for z in 0..=2 {
                c_gl.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        c_gl.set(Pos::new(1, 1, 0), Block::RedstoneBlock);
        c_gl.set(Pos::new(1, 1, 1), Block::dust());
        c_gl.set(Pos::new(2, 1, 1), Block::Glowstone);
        c_gl.set(Pos::new(2, 2, 1), Block::dust());
        c_gl.set(Pos::new(1, 1, 2), Block::Lamp { lit: false });
        c_gl.add_output("SOUTH_LIT", Pos::new(1, 1, 2), PortKind::Digital);
        for (ver, expected_lit) in [
            (MV::Java1_5, 1),
            (MV::Java1_8, 1),
            (MV::Java1_11, 1),
            (MV::Java1_16, 0),
            (MV::Java1_21, 0),
            (MV::Bedrock1_21, 0),
        ] {
            let mut s = Simulator::from_circuit_version(&c_gl, ver);
            s.step_ticks(6);
            assert_eq!(s.read_output("SOUTH_LIT"), Some(expected_lit), "glowstone climb bend failed on {}", ver);
        }

        // 5. Bedrock Honey conductivity & CopperBulb wire-cutting + TopSlab/Glowstone still upward-only!
        let be = MV::Bedrock1_21.rules();
        let je = MV::Java1_21.rules();
        assert!(Block::Honey.is_conductor_in(be) && !Block::Honey.is_conductor_in(je));
        let cb = Block::CopperBulb { lit: false, powered: false };
        assert!(!cb.is_conductor_in(be) && cb.cuts_dust_in(be) && cb.allows_downward_dust_in(be));
        assert!(!cb.is_conductor_in(je) && !cb.cuts_dust_in(je) && !cb.allows_downward_dust_in(je));
        assert!(!Block::TopSlab.allows_downward_dust_in(be), "Bedrock TopSlab STILL blocks downward dust!");
        assert!(!Block::Glowstone.allows_downward_dust_in(be), "Bedrock Glowstone STILL blocks downward dust!");
        assert!(Block::Glass.allows_downward_dust_in(be), "Bedrock Glass allows downward dust!");

        // 6. Bedrock soft-inversion (Torch on powered horizontal Piston turns OFF on Bedrock, stays ON on Java!)
        let mut c_si = Circuit::new("soft_inv_piston_torch");
        for x in 0..=2 {
            c_si.set(Pos::new(x, 0, 0), Block::solid());
        }
        c_si.set(Pos::new(0, 1, 0), Block::RedstoneBlock);
        c_si.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::South, sticky: false, extended: false });
        c_si.set(Pos::new(1, 2, 0), Block::Torch { attached: Dir::Down, lit: true });
        c_si.add_output("LIT", Pos::new(1, 2, 0), PortKind::Digital);
        let mut si_je = Simulator::from_circuit_version(&c_si, MV::Java1_21);
        si_je.step_ticks(8);
        assert_eq!(si_je.read_output("LIT"), Some(1), "Java Torch survives AND stays lit on extended horizontal piston!");
        let mut si_be = Simulator::from_circuit_version(&c_si, MV::Bedrock1_21);
        si_be.step_ticks(8);
        assert_eq!(si_be.read_output("LIT"), Some(0), "Bedrock soft-inversion turns Torch OFF on powered piston!");

        // 7. Java vs Bedrock Dust survival on horizontally-extended Piston!
        let mut c_pd = Circuit::new("dust_on_extended_piston");
        for x in 0..=2 {
            c_pd.set(Pos::new(x, 0, 0), Block::solid());
        }
        c_pd.set(Pos::new(0, 1, 0), Block::RedstoneBlock);
        c_pd.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::South, sticky: false, extended: false });
        c_pd.set(Pos::new(1, 2, 0), Block::dust());
        let mut pd_je = Simulator::from_circuit_version(&c_pd, MV::Java1_21);
        pd_je.step_ticks(8);
        assert!(pd_je.blocks.get(&Pos::new(1, 2, 0)).is_none(), "Java Dust pops off horizontally-extended piston!");
        let mut pd_be = Simulator::from_circuit_version(&c_pd, MV::Bedrock1_21);
        pd_be.step_ticks(8);
        assert!(pd_be.blocks.get(&Pos::new(1, 2, 0)).is_some(), "Bedrock Dust survives on horizontally-extended piston!");
    }

    #[test]
    fn test_time_travel_branching_and_causal_backtrace() {
        use crate::timeline::{Timeline, TimelineAction};
        use crate::versions::MinecraftVersion;

        let xor = build_xor_gate();
        let lamp_pos = xor.outputs[0].pos;
        let mut tl = Timeline::new(xor, MinecraftVersion::Java1_21, 8);

        // Step to GT 4, flip A=1, step to GT 24 -> lamp Y MUST be 1
        tl.step(4);
        tl.edit_at(4, TimelineAction::SetInput { port: "A".into(), value: 1 });
        tl.step(20);
        assert_eq!(tl.current_gt, 24);
        assert_eq!(tl.sim.read_output("Y"), Some(1));
        let hash_at_24 = tl.sim.state_hash();

        // Scrub backward to GT 2 -> Y must be 0!
        tl.seek(2);
        assert_eq!(tl.sim.read_output("Y"), Some(0));

        // Scrub forward again to GT 24 -> bit-exact deterministic state hash!
        tl.seek(24);
        assert_eq!(tl.sim.state_hash(), hash_at_24);

        // Causal backtrace from Lamp Y at GT 12 must find upstream causal events & root Lever input!
        let trace = tl.causal_backtrace(14, lamp_pos, 14, 16);
        assert!(!trace.events.is_empty(), "Causal backtrace should capture events leading to Lamp Y");
        assert!(!trace.edges.is_empty(), "Causal backtrace should produce 3D causal edges");
        assert!(
            trace.events.iter().any(|e| e.kind == "input" || e.kind == "comparator" || e.kind == "dust"),
            "Trace should explain upstream signal propagation: {:?}",
            trace.events
        );

        // Edit the past at GT 8 (set B=1 -> A^B = 1^1 = 0!) -> auto-forks into branch 1!
        let br1 = tl.edit_at(8, TimelineAction::SetInput { port: "B".into(), value: 1 });
        assert_eq!(br1, 1);
        assert_eq!(tl.branches.len(), 2);
        tl.step(16);
        assert_eq!(tl.sim.read_output("Y"), Some(0), "Branch 1 with A=1,B=1 must settle to Y=0!");

        // Switch back to branch 0 ("main") -> Y=1 preserved intact!
        tl.switch_branch(0, Some(24)).unwrap();
        assert_eq!(tl.sim.read_output("Y"), Some(1), "Branch 0 must remain untouched with Y=1!");
    }

    #[test]
    fn test_compiled_jit_bit_exact_and_speedup() {
        use crate::compiler::verify_and_benchmark_jit;
        use crate::versions::MinecraftVersion;

        for name in ["not_gate", "and_gate", "xor_gate", "half_adder", "analog_subtractor", "copper_bulb_tff", "cpu_pipeline_32"] {
            let c = get_template(name).unwrap();
            let rep = verify_and_benchmark_jit(&c, MinecraftVersion::Java1_21, 10_000);
            assert!(rep.compiled, "{} should compile to static JIT: {}", name, rep.reason);
            assert!(
                rep.bit_exact,
                "{} JIT mismatch: {}/{} passed",
                name, rep.checks_passed, rep.checks_total
            );
            if name == "cpu_pipeline_32" {
                assert!(
                    rep.speedup_x > 10.0,
                    "Compiled JIT should achieve >10x speedup on cpu_pipeline_32 (got {:.1}x: voxel={:.0} TPS, jit={:.0} TPS)",
                    rep.speedup_x, rep.voxel_tps, rep.jit_tps
                );
            }
        }
    }

    #[test]
    fn test_direct_compilers_bit_exact_against_voxel_all_templates_and_versions() {
        use crate::compiler::{compile_bit64_direct, compile_direct_flat64, BitJitState, DirectFlat64State};
        use crate::versions::MinecraftVersion as MV;

        let versions = [
            MV::Java1_21_4,
            MV::Java1_21,
            MV::Java1_8,
            MV::Bedrock1_21,
        ];
        let mut bit64_checked = 0usize;
        let mut flat64_checked = 0usize;

        for (tname, _) in list_templates() {
            let c = get_template(tname).unwrap();
            for &ver in &versions {
                // 1. Differential check `compile_bit64_direct` vs full voxel `Simulator`
                if let Some(direct) = compile_bit64_direct(&c, ver) {
                    bit64_checked += 1;
                    let bp = &direct.prog;
                    let mut vsim = Simulator::from_circuit_version(&c, ver);
                    let mut st = BitJitState::from_program(bp);
                    let mut gt = 0u64;
                    vsim.step_ticks(20);
                    st.step_ticks(bp, &mut gt, 20);
                    if !st.burnout_detected {
                        for (oi, out) in c.outputs.iter().enumerate() {
                            assert_eq!(
                                direct.read_output(&st, oi),
                                vsim.read_output(&out.name).unwrap_or(0),
                                "DirectBit64 init mismatch on {} ({:?}) out {}",
                                tname, ver, out.name
                            );
                        }
                        let trials = (1usize << c.inputs.len().min(4)).min(16);
                        for pat in 0..trials {
                            for (ii, inp) in c.inputs.iter().enumerate() {
                                let val = ((pat >> (ii % 4)) & 1) as u8;
                                let _ = vsim.set_input(&inp.name, val);
                                st.set_node_input(bp, direct.input_nodes[ii] as usize, val, gt);
                            }
                            vsim.step_ticks(20);
                            st.step_ticks(bp, &mut gt, 20);
                            if st.burnout_detected {
                                break;
                            }
                            for (oi, out) in c.outputs.iter().enumerate() {
                                assert_eq!(
                                    direct.read_output(&st, oi),
                                    vsim.read_output(&out.name).unwrap_or(0),
                                    "DirectBit64 mismatch on {} ({:?}) pat={} out {}",
                                    tname, ver, pat, out.name
                                );
                            }
                        }
                    }
                }

                // 2. Differential check `compile_direct_flat64` vs full voxel `Simulator`
                if let Some(prog) = compile_direct_flat64(&c, ver) {
                    flat64_checked += 1;
                    let mut vsim = Simulator::from_circuit_version(&c, ver);
                    let mut st = DirectFlat64State::from_program(&prog);
                    let mut gt = 0u64;
                    vsim.step_ticks(20);
                    for _ in 0..20 {
                        gt += 1;
                        st.step_tick(&prog, gt);
                    }
                    if !st.burnout_detected && !st.overflow {
                        for (oi, out) in c.outputs.iter().enumerate() {
                            assert_eq!(
                                prog.read_output(&st, oi),
                                vsim.read_output(&out.name).unwrap_or(0),
                                "DirectFlat64 init mismatch on {} ({:?}) out {}",
                                tname, ver, out.name
                            );
                        }
                        let trials = (1usize << c.inputs.len().min(4)).min(16);
                        for pat in 0..trials {
                            for (ii, inp) in c.inputs.iter().enumerate() {
                                let val = if inp.kind == PortKind::Analog {
                                    (((pat >> (ii % 4)) & 1) as u8) * 10 + (((pat + ii) % 5) as u8)
                                } else {
                                    ((pat >> (ii % 4)) & 1) as u8
                                };
                                let _ = vsim.set_input(&inp.name, val);
                                st.set_input_idx(&prog, ii, val, gt);
                            }
                            vsim.step_ticks(20);
                            for _ in 0..20 {
                                gt += 1;
                                st.step_tick(&prog, gt);
                            }
                            if st.burnout_detected || st.overflow {
                                break;
                            }
                            for (oi, out) in c.outputs.iter().enumerate() {
                                assert_eq!(
                                    prog.read_output(&st, oi),
                                    vsim.read_output(&out.name).unwrap_or(0),
                                    "DirectFlat64 mismatch on {} ({:?}) pat={} out {}",
                                    tname, ver, pat, out.name
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(bit64_checked >= 20, "expected >= 20 DirectBit64 template×version checks, got {}", bit64_checked);
        assert!(flat64_checked >= 40, "expected >= 40 DirectFlat64 template×version checks, got {}", flat64_checked);
    }

    #[test]
    fn test_parallel_trials_multi_core() {
        use crate::timeline::TimelineAction;
        use crate::trials::{run_trials_parallel, TrialAssertion, TrialCase};
        use crate::versions::MinecraftVersion;

        let xor = build_xor_gate();
        let mut trials = Vec::new();
        for i in 0..32u64 {
            let a = (i & 1) as u8;
            let b = ((i >> 1) & 1) as u8;
            let mut actions = BTreeMap::new();
            actions.insert(
                2,
                vec![
                    TimelineAction::SetInput { port: "A".into(), value: a },
                    TimelineAction::SetInput { port: "B".into(), value: b },
                ],
            );
            // Make trial #17 intentionally assert wrong value so we verify failure-tick detection!
            let expected = if i == 17 { (a ^ b) ^ 1 } else { a ^ b };
            trials.push(TrialCase {
                name: format!("xor_trial_{}", i),
                seed: i + 1,
                world_seed: None,
                total_ticks: 24,
                actions,
                assertions: vec![
                    TrialAssertion::NoBurnout { name: "no_burnout".into() },
                    TrialAssertion::OutputEquals {
                        name: "check_y".into(),
                        port: "Y".into(),
                        expected,
                        at_gt: 22,
                    },
                ],
            });
        }
        let rep = run_trials_parallel(&xor, MinecraftVersion::Java1_21, &trials, 8);
        assert_eq!(rep.total, 32);
        assert_eq!(rep.passed, 31);
        assert_eq!(rep.failed, 1);
        assert_eq!(rep.outcomes[17].passed, false);
        assert_eq!(rep.outcomes[17].fail_gt, Some(22));
    }

    #[test]
    fn test_storage_tech_impulsesv_unstackable_and_shulker_loader() {
        use crate::storage::{Inventory, ItemStack};

        // 1. Exact Mojang stack-size comparator math (1-stack vs 16-stack vs 64-stack + Crafter!)
        let mut h_unstack = Inventory::new(5);
        h_unstack.set_slot(0, Some(ItemStack::new("wooden_sword", 1)));
        assert_eq!(h_unstack.comparator_signal(false), 3, "1 unstackable in 5-slot hopper MUST give SS=3!");
        let mut h_stack64 = Inventory::new(5);
        h_stack64.set_slot(0, Some(ItemStack::new("cobblestone", 1)));
        assert_eq!(h_stack64.comparator_signal(false), 1, "1 64-stack in 5-slot hopper MUST give SS=1!");
        let mut crafter = Inventory::new(9);
        crafter.locked_slots = 0b0000_0111; // 3 disabled slots
        crafter.set_slot(3, Some(ItemStack::new("iron_ingot", 1)));
        assert_eq!(crafter.comparator_signal(true), 4, "Crafter comparator = occupied(1) + disabled(3) = 4!");
        let mut shulker = Inventory::shulker();
        assert!(!shulker.insert_one("shulker_box", 1), "Shulker box MUST reject nesting another shulker box!");

        // 2. Authentic 1-wide ImpulseSV Item Sorter (accepts diamonds -> Barrel, rejects cobblestone!)
        let sorter = build_impulsesv_item_sorter();
        let mut sim = Simulator::from_circuit(&sorter);
        sim.step_ticks(20);
        assert_eq!(sim.read_output("FILTER_SS"), Some(2), "ImpulseSV filter must idle at SS=2");
        assert_eq!(sim.inventories.get(&Pos::new(0, 2, 0)).unwrap().total_items(), 0);

        // Drop cobblestone onto filter hopper -> MUST BE REJECTED!
        sim.spawn_item_entity([1.5, 4.2, 0.5], [0.0, 0.0, 0.0], "cobblestone", 3);
        sim.step_ticks(25);
        assert_eq!(sim.read_output("FILTER_SS"), Some(2), "Cobblestone must NOT enter diamond filter!");
        assert_eq!(sim.inventories.get(&Pos::new(0, 2, 0)).unwrap().count_item("cobblestone"), 0);

        // Drop 4 diamonds onto filter hopper -> authentic vanilla ImpulseSV behavior:
        // Comparator(2) + Repeater(2) + Torch(2) = 6 GT relock < 8 GT hopper cooldown, so
        // 3 diamonds reach Barrel(0,2,0) and 1 stays buffered in locked Hopper(1,2,0) (total 4 sorted, 41 in filter)!
        sim.spawn_item_entity([1.5, 4.2, 0.5], [0.0, 0.0, 0.0], "diamond", 4);
        sim.step_ticks(100);
        let in_barrel = sim.inventories.get(&Pos::new(0, 2, 0)).unwrap().count_item("diamond");
        let in_bottom = sim.inventories.get(&Pos::new(1, 2, 0)).unwrap().count_item("diamond");
        assert_eq!(in_barrel, 3, "3 diamonds must reach output Barrel(0,2,0)!");
        assert_eq!(in_bottom, 1, "1 diamond stays buffered in bottom locked Hopper(1,2,0) (6 GT relock < 8 GT cooldown)!");
        assert_eq!(
            sim.inventories.get(&Pos::new(1, 3, 0)).unwrap().count_item("diamond"),
            41,
            "Filter hopper must lock back at exactly 41 diamonds!"
        );

        // 3. Stackable vs Unstackable Item Sorter!
        let uns = build_unstackable_sorter();
        let mut sim_u1 = Simulator::from_circuit(&uns);
        sim_u1.insert_item_live(Pos::new(0, 1, 0), "cobblestone", 1, 64);
        sim_u1.step_ticks(10);
        assert_eq!(sim_u1.read_output("SIGNAL"), Some(1));
        assert_eq!(sim_u1.read_output("UNSTACKABLE"), Some(0));

        let mut sim_u2 = Simulator::from_circuit(&uns);
        sim_u2.insert_item_live(Pos::new(0, 1, 0), "wooden_sword", 1, 1);
        sim_u2.step_ticks(10);
        assert_eq!(sim_u2.read_output("SIGNAL"), Some(3));
        assert_eq!(sim_u2.read_output("UNSTACKABLE"), Some(1));

        // 4. Auto Shulker Box Loader: inserting the final 1 diamond hits SS=15 -> piston breaks shulker -> bottom hopper collects it!
        let sl = build_shulker_loader_slice();
        let mut sim_sl = Simulator::from_circuit(&sl);
        sim_sl.step_ticks(10);
        assert_eq!(sim_sl.read_output("SHULKER_SS"), Some(14), "Shulker starts 1 item short of full (SS=14)");
        sim_sl.insert_item_live(Pos::new(2, 2, 0), "diamond", 1, 64);
        sim_sl.step_ticks(30);
        assert!(
            !matches!(
                sim_sl.blocks.get(&Pos::new(2, 2, 0)),
                Some(Block::Container { kind: ContainerKind::ShulkerBox, .. })
            ),
            "Full Shulker Box must be broken by Piston!"
        );
        assert_eq!(
            sim_sl.inventories.get(&Pos::new(2, 0, 0)).unwrap().count_item("shulker_box"),
            1,
            "Hopper underneath must collect the broken full Shulker Box!"
        );
    }

    #[test]
    fn test_universal_minecraft_blocks_and_semantics() {
        use crate::json::{circuit_from_json, circuit_to_json};
        use crate::versions::MinecraftVersion as MV;

        // Round-trip arbitrary Minecraft 1.21.4 blocks via JSON while preserving exact props & physics flags!
        let mut p_top = BTreeMap::new();
        p_top.insert("type".into(), "top".into());
        let mut p_bot = BTreeMap::new();
        p_bot.insert("type".into(), "bottom".into());
        let mut p_dbl = BTreeMap::new();
        p_dbl.insert("type".into(), "double".into());
        let mut p_stair = BTreeMap::new();
        p_stair.insert("facing".into(), "north".into());
        p_stair.insert("half".into(), "top".into());

        let slab_top = Block::custom("stone_brick_slab", p_top);
        let slab_bot = Block::custom("stone_brick_slab", p_bot);
        let slab_dbl = Block::custom("stone_brick_slab", p_dbl);
        let stair_top = Block::custom("oak_stairs", p_stair);
        let stained = Block::custom("cyan_stained_glass", BTreeMap::new());
        let glazed = Block::custom("magenta_glazed_terracotta", BTreeMap::new());
        let cherry = Block::custom("cherry_planks", BTreeMap::new());
        let deepslate_reinf = Block::custom("reinforced_deepslate", BTreeMap::new());
        let lantern = Block::custom("lantern", BTreeMap::new());

        let je = MV::Java1_21.rules();
        let be = MV::Bedrock1_21.rules();

        assert!(!slab_top.is_conductor_in(je) && slab_top.has_sturdy_top_in(je) && !slab_top.allows_downward_dust_in(be));
        assert!(!slab_bot.is_conductor_in(je) && !slab_bot.has_sturdy_top_in(je));
        assert!(slab_dbl.is_conductor_in(je) && slab_dbl.has_sturdy_top_in(je));
        assert!(!stair_top.is_conductor_in(je) && stair_top.has_sturdy_top_in(je));
        assert!(!stained.is_conductor_in(je) && stained.has_sturdy_top_in(je) && !stained.allows_downward_dust_in(je) && stained.allows_downward_dust_in(be));
        assert!(glazed.is_conductor_in(je) && glazed.is_piston_movable_in(je) && !glazed.is_pullable_in(je));
        assert!(cherry.is_conductor_in(je) && cherry.is_pullable_in(je));
        assert!(deepslate_reinf.is_conductor_in(je) && !deepslate_reinf.is_piston_movable_in(je));
        assert!(!lantern.is_conductor_in(je));

        // Circuit JSON round-trip preserves exact block IDs & properties
        let mut c = Circuit::new("mc_blocks_rt");
        c.set(Pos::new(0, 0, 0), cherry.clone());
        c.set(Pos::new(1, 0, 0), stair_top.clone());
        c.set(Pos::new(2, 0, 0), stained.clone());
        c.set(Pos::new(3, 0, 0), glazed.clone());
        c.set(Pos::new(4, 0, 0), slab_top.clone());
        let j = circuit_to_json(&c);
        let c2 = circuit_from_json(&j).expect("round-trip JSON with universal Minecraft blocks");
        assert_eq!(c2.blocks.get(&Pos::new(0, 0, 0)).unwrap().kind_name(), "cherry_planks");
        assert_eq!(c2.blocks.get(&Pos::new(1, 0, 0)).unwrap().kind_name(), "oak_stairs");
        assert_eq!(c2.blocks.get(&Pos::new(2, 0, 0)).unwrap().kind_name(), "cyan_stained_glass");
        assert_eq!(c2.blocks.get(&Pos::new(3, 0, 0)).unwrap().kind_name(), "magenta_glazed_terracotta");
        assert_eq!(c2.blocks.get(&Pos::new(4, 0, 0)).unwrap().kind_name(), "stone_brick_slab");
        assert!(!c2.blocks.get(&Pos::new(4, 0, 0)).unwrap().is_conductor_in(je));
        assert!(c2.blocks.get(&Pos::new(4, 0, 0)).unwrap().has_sturdy_top_in(je));

        // Verify redstone conducts right through custom solid Minecraft blocks (e.g. cherry_planks)!
        let mut rc = Circuit::new("cherry_conductor_check");
        rc.set(Pos::new(0, 0, 0), Block::custom("stone_bricks", BTreeMap::new()));
        rc.set(Pos::new(1, 0, 0), cherry);
        rc.set(Pos::new(2, 0, 0), Block::custom("stone_bricks", BTreeMap::new()));
        rc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
        rc.set(Pos::new(1, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
        rc.set(Pos::new(2, 1, 0), Block::custom("deepslate_bricks", BTreeMap::new()));
        rc.set(Pos::new(3, 1, 0), Block::Lamp { lit: false });
        rc.add_output("OUT", Pos::new(3, 1, 0), PortKind::Digital);
        let mut sim = Simulator::from_circuit(&rc);
        sim.step_ticks(10);
        assert_eq!(sim.read_output("OUT"), Some(1), "Repeater must power lamp through deepslate_bricks!");

        // Verify the showcase Minecraft Stone-Brick & Oak Gatehouse 2x2 Sticky Piston Door opens & closes cleanly!
        let door = build_minecraft_piston_door();
        let mut dsim = Simulator::from_circuit(&door);
        dsim.step_ticks(6);
        assert_eq!(dsim.read_output("LOCKED_L"), Some(0));
        assert_eq!(dsim.read_output("LOCKED_R"), Some(0));
        assert!(dsim.blocks.get(&Pos::new(4, 1, 2)).is_none(), "Doorway starts open");
        dsim.set_input("DOOR", 1).unwrap();
        dsim.step_ticks(12);
        assert_eq!(dsim.read_output("LOCKED_L"), Some(1), "Left indicator lamp must light when door closes");
        assert_eq!(dsim.read_output("LOCKED_R"), Some(1), "Right indicator lamp must light when door closes");
        for &(x, y) in &[(4, 1), (4, 2), (5, 1), (5, 2)] {
            assert_eq!(
                dsim.blocks.get(&Pos::new(x, y, 2)).map(|b| b.kind_name()),
                Some("chiseled_stone_bricks".to_string()),
                "2x2 piston door panel at ({},{},2) must seal shut!",
                x, y
            );
        }
        dsim.set_input("DOOR", 0).unwrap();
        dsim.step_ticks(12);
        assert_eq!(dsim.read_output("LOCKED_L"), Some(0));
        assert!(dsim.blocks.get(&Pos::new(4, 1, 2)).is_none(), "Doorway must retract open when DOOR=0!");
        assert_eq!(
            dsim.blocks.get(&Pos::new(3, 1, 2)).map(|b| b.kind_name()),
            Some("chiseled_stone_bricks".to_string()),
            "Sticky piston must pull chiseled_stone_bricks back to (3,1,2)!"
        );
    }

    #[test]
    fn test_build_to_code_decompiler() {
        use crate::decompile::decompile_circuit;
        use crate::versions::MinecraftVersion as MV;

        // 1. Combinational XOR gate -> exact XOR formula across all 5 languages
        let xor = build_xor_gate();
        let rep_xor = decompile_circuit(&xor, MV::Java1_21);
        assert_eq!(rep_xor.kind, "combinational");
        assert!(rep_xor.equations.iter().any(|e| e.output == "Y" && e.plain_expr.contains("XOR")), "{:?}", rep_xor.equations);
        assert!(rep_xor.python.contains("def xor_gate(") && rep_xor.python.contains("^"));
        assert!(rep_xor.javascript.contains("export function xor_gate("));
        assert!(rep_xor.verilog.contains("module xor_gate") && rep_xor.verilog.contains("assign Y = A ^ B;"));
        assert!(rep_xor.dsl.contains("CircuitBuilder(\"xor_gate\")") && rep_xor.dsl.contains("fill_box("));

        // 2. Analog Subtractor -> exact max(0, A - B) 0..15 formula
        let sub = build_analog_subtractor();
        let rep_sub = decompile_circuit(&sub, MV::Java1_21);
        assert_eq!(rep_sub.kind, "analog");
        assert!(rep_sub.python.contains("max(0, A - B)"), "{}", rep_sub.python);
        assert!(rep_sub.verilog.contains("[3:0]"), "{}", rep_sub.verilog);

        // 3. Sequential T-Flip-Flop (Copper Bulb & Sticky Piston 2-GT Spitter)
        let cb = build_copper_bulb_tff();
        let rep_cb = decompile_circuit(&cb, MV::Java1_21);
        assert_eq!(rep_cb.kind, "sequential_tff", "{}", rep_cb.headline);
        assert!(rep_cb.python.contains("self.q ^= 1"));
        assert!(rep_cb.verilog.contains("always @(posedge"));

        let spit = build_sticky_piston_tff();
        let rep_sp = decompile_circuit(&spit, MV::Java1_21);
        assert_eq!(rep_sp.kind, "sequential_tff", "{}", rep_sp.headline);

        // 4. SR Latch & D-Latch
        let sr = build_sr_latch();
        let rep_sr = decompile_circuit(&sr, MV::Java1_21);
        assert_eq!(rep_sr.kind, "sequential_sr", "{}", rep_sr.headline);

        let dl = build_repeater_dlatch();
        let rep_dl = decompile_circuit(&dl, MV::Java1_21);
        assert_eq!(rep_dl.kind, "sequential_dlatch", "{}", rep_dl.headline);

        // 5. Clock / Oscillator (Observer Clock = 4 GT)
        let clk = build_observer_clock();
        let rep_clk = decompile_circuit(&clk, MV::Java1_21);
        assert_eq!(rep_clk.kind, "clock", "{}", rep_clk.headline);
        assert_eq!(rep_clk.period_gt, Some(4));

        // 6. Storage Tech (ImpulseSV Item Sorter)
        let sorter = build_impulsesv_item_sorter();
        let rep_sort = decompile_circuit(&sorter, MV::Java1_21);
        assert_eq!(rep_sort.kind, "storage", "{}", rep_sort.headline);
        assert!(rep_sort.pseudocode.contains("diamond"), "{}", rep_sort.pseudocode);

        // 7. Mechanical 2x2 Minecraft Piston Gatehouse
        let door = build_minecraft_piston_door();
        let rep_door = decompile_circuit(&door, MV::Java1_21);
        assert_eq!(rep_door.kind, "mechanical", "{}", rep_door.headline);
        assert!(rep_door.pseudocode.contains("chiseled stone bricks"), "{}", rep_door.pseudocode);
        assert!(rep_door.dsl.contains("stone_bricks") && rep_door.dsl.contains("oak_stairs"));
    }

    #[test]
    fn test_farms_entities_dispensers_minecarts_and_auto_crafter() {
        // 1. Automatic Sheep Wool Farm (Sheep eats grass -> Observer -> Dispenser w/ Shears ->
        //    Hopper Minecart sucks wool through dirt -> Hopper -> Barrel!)
        let wool = build_auto_wool_farm();
        let mut wsim = Simulator::from_circuit(&wool);
        wsim.step_ticks(90);
        let wool_in_barrel = wsim
            .inventories
            .get(&Pos::new(0, 1, 1))
            .map(|inv| inv.count_item("white_wool"))
            .unwrap_or(0);
        assert!(
            wool_in_barrel >= 2,
            "Auto wool farm must shear sheep and deliver white_wool via Hopper Minecart into Barrel! got={}, entities={:?}",
            wool_in_barrel,
            wsim.entities
        );
        assert_eq!(wsim.items_lost, 0, "Auto wool farm must lose 0 items!");

        // 2. Automatic Chest Minecart Unloader Station:
        //    Loaded Chest Minecart arrives -> Detector Rail brakes rail -> Hopper empties all 6 iron_ingot into Chest
        //    -> Rail re-powers -> empty cart launches back East!
        let unloader = build_minecart_unloader_station();
        let mut usim = Simulator::from_circuit(&unloader);
        usim.step_ticks(120);
        let unloaded_iron = usim
            .inventories
            .get(&Pos::new(0, 1, 1))
            .map(|inv| inv.count_item("iron_ingot"))
            .unwrap_or(0);
        assert_eq!(
            unloaded_iron, 6,
            "Minecart unloader must unload all 6 iron_ingots into Chest! got={}, entities={:?}",
            unloaded_iron, usim.entities
        );
        let cart_x = usim
            .entities
            .iter()
            .find(|e| matches!(e.kind, EntityKind::Minecart { .. }))
            .map(|e| e.pos[0])
            .unwrap_or(0.0);
        assert!(
            cart_x > 3.5,
            "Empty Chest Minecart must relaunch East after unloading! cart_x={}",
            cart_x
        );

        // 3. Iron Golem Farm Lava-Blade Kill Chamber:
        //    Water flume pushes Iron Golem into sign-suspended Lava Blade at head height ->
        //    kills Iron Golem -> drops 4x iron_ingot + 1x poppy safely at feet -> Hopper -> Chest with 0 item loss!
        let golem_farm = build_iron_golem_farm_killchamber();
        let mut gsim = Simulator::from_circuit(&golem_farm);
        gsim.step_ticks(380);
        let iron_got = gsim
            .inventories
            .get(&Pos::new(0, 1, 1))
            .map(|inv| inv.count_item("iron_ingot"))
            .unwrap_or(0);
        let poppy_got = gsim
            .inventories
            .get(&Pos::new(0, 1, 1))
            .map(|inv| inv.count_item("poppy"))
            .unwrap_or(0);
        assert_eq!(
            iron_got, 4,
            "Iron Golem kill chamber must collect all 4 iron_ingots in Chest! got={}, lost={}, entities={:?}",
            iron_got, gsim.items_lost, gsim.entities
        );
        assert_eq!(poppy_got, 1, "Iron Golem kill chamber must collect poppy!");
        assert_eq!(gsim.items_lost, 0, "Sign-suspended Lava Blade must burn ZERO dropped loot!");

        // 4. Automated Bonemeal Bamboo Farm:
        //    Bonemeal Dispenser grows bamboo -> Observer -> Piston cascades break -> Hopper Minecart collects -> Barrel!
        let bamboo = build_bonemeal_bamboo_farm();
        let mut bsim = Simulator::from_circuit(&bamboo);
        bsim.set_input("BONEMEAL", 1).unwrap();
        bsim.step_ticks(12);
        bsim.set_input("BONEMEAL", 0).unwrap();
        bsim.step_ticks(80);
        let bamboo_got = bsim
            .inventories
            .get(&Pos::new(0, 1, 1))
            .map(|inv| inv.count_item("bamboo"))
            .unwrap_or(0);
        assert!(
            bamboo_got >= 2,
            "Bonemeal bamboo farm must grow, harvest & collect bamboo in Barrel! got={}, entities={:?}",
            bamboo_got, bsim.entities
        );

        // 5. Auto-Clocked Dropper + Soul Sand Bubble Column + Blue Ice Item Elevator:
        //    8x diamond automatically fired by comparator clock -> floated up bubble column -> Blue Ice -> Upper Chest!
        let elev = build_dropper_item_elevator();
        let mut esim = Simulator::from_circuit(&elev);
        esim.step_ticks(220);
        let elev_diamonds = esim
            .inventories
            .get(&Pos::new(6, 4, 1))
            .map(|inv| inv.count_item("diamond"))
            .unwrap_or(0);
        assert_eq!(
            elev_diamonds, 8,
            "Dropper bubble elevator must deliver all 8 diamonds to upper Chest! got={}, entities={:?}",
            elev_diamonds, esim.entities
        );
        assert_eq!(esim.items_lost, 0);

        // 6. Minecraft 1.21 Auto-Crafter Iron Ingot -> Iron Block Compactor:
        //    27x iron_ingot fed by Hopper -> Crafter fills 9 slots evenly -> SS=9 triggers Crafter -> 3x iron_block in Barrel!
        let crafter = build_auto_crafter_iron_blocks();
        let mut csim = Simulator::from_circuit(&crafter);
        csim.step_ticks(280);
        let blocks_crafted = csim
            .inventories
            .get(&Pos::new(2, 1, 0))
            .map(|inv| inv.count_item("iron_block"))
            .unwrap_or(0);
        assert_eq!(
            blocks_crafted, 3,
            "1.21 Auto-Crafter must compact 27 iron_ingots into 3 iron_blocks! got={}, crafter={:?}, hopper={:?}",
            blocks_crafted,
            csim.inventories.get(&Pos::new(2, 1, 1)),
            csim.inventories.get(&Pos::new(1, 1, 1))
        );

        // 7. Trident Killer + Mob Damage + Item Merging + Dispenser Bucket/Shulker/SpawnEgg!
        let mut tk = Circuit::new("trident_killer_test");
        for x in 0..=3 {
            for z in 0..=2 {
                tk.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        tk.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
        tk.set(Pos::new(1, 1, 1), Block::Piston { facing: Dir::East, sticky: false, extended: false });
        tk.add_input("KILL", Pos::new(0, 1, 1), PortKind::Digital);
        // Stuck Trident at (2,1,1) + Chicken (4 HP) right next to it at (2,1,1)
        tk.entities.push(Entity {
            id: 1,
            pos: [2.4, 1.1, 1.5],
            vel: [0.0, 0.0, 0.0],
            kind: EntityKind::Projectile { kind: ProjectileKind::Trident, stuck: true },
            age: 0,
            on_ground: true,
            alive: true,
        });
        tk.entities.push(Entity::new_mob(2, [2.6, 1.02, 1.5], [0.0, 0.0, 0.0], MobKind::Chicken));
        let mut tksim = Simulator::from_circuit(&tk);
        tksim.set_input("KILL", 1).unwrap();
        tksim.step_ticks(6);
        assert!(
            !tksim.entities.iter().any(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Chicken, .. })),
            "Trident killer piston push must kill Chicken! entities={:?}",
            tksim.entities
        );
        assert!(
            tksim.entities.iter().any(|e| matches!(e.kind, EntityKind::Item { ref name, .. } if name == "feather")),
            "Dead chicken must drop feather loot!"
        );
        assert!(
            tksim.entities.iter().any(|e| matches!(e.kind, EntityKind::XpOrb { .. })),
            "Dead chicken must drop XP orb!"
        );

        // 8. Armor Stand on Stone Pressure Plate (vs Item NOT triggering Stone Plate!) + Slime Bounce + Boat on Blue Ice!
        let mut as_c = Circuit::new("armor_stand_stone_plate");
        for x in 0..=4 {
            as_c.set(Pos::new(x, 0, 0), Block::solid());
        }
        as_c.set(Pos::new(1, 1, 0), Block::PressurePlate { kind: PlateKind::Stone, power: 0 });
        as_c.set(Pos::new(2, 1, 0), Block::Lamp { lit: false });
        as_c.set(Pos::new(3, 0, 0), Block::Slime);
        as_c.add_output("PLATE", Pos::new(2, 1, 0), PortKind::Digital);
        // Dropped item on Stone plate must NOT trigger it!
        as_c.entities.push(Entity {
            id: 1,
            pos: [1.5, 1.05, 0.5],
            vel: [0.0, 0.0, 0.0],
            kind: EntityKind::Item { name: "diamond".into(), count: 1 },
            age: 0,
            on_ground: true,
            alive: true,
        });
        let mut assim = Simulator::from_circuit(&as_c);
        assim.step_ticks(4);
        assert_eq!(assim.read_output("PLATE"), Some(0), "Item must NOT trigger Stone Pressure Plate!");
        // Spawn Armor Stand on Stone plate -> MUST trigger!
        assim.spawn_entity_live(Entity {
            id: 0,
            pos: [1.5, 1.05, 0.5],
            vel: [0.0, 0.0, 0.0],
            kind: EntityKind::ArmorStand,
            age: 0,
            on_ground: false,
            alive: true,
        });
        assim.step_ticks(4);
        assert_eq!(assim.read_output("PLATE"), Some(1), "Armor Stand MUST trigger Stone Pressure Plate!");
        // Armor Stand dropped onto Slime Block from y=5 bounces upward!
        assim.spawn_entity_live(Entity {
            id: 0,
            pos: [3.5, 5.0, 0.5],
            vel: [0.0, -0.4, 0.0],
            kind: EntityKind::ArmorStand,
            age: 0,
            on_ground: false,
            alive: true,
        });
        let mut saw_bounce = false;
        for _ in 0..30 {
            assim.step_tick();
            if assim.entities.iter().any(|e| matches!(e.kind, EntityKind::ArmorStand) && e.vel[1] > 0.15) {
                saw_bounce = true;
                break;
            }
        }
        assert!(saw_bounce, "Armor Stand falling onto Slime Block must bounce upward!");
    }

    #[test]
    fn test_world_logic_all_6_new_templates_12_versions_and_world_hill_climb() {
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{analyze_world_logic, Dimension, Weather, WorldEnvironment};

        // 0. Full 12-era Minecraft version matrix sanity (Beta 1.7.3 .. Java 26.1 + Bedrock 1.21)
        assert_eq!(MinecraftVersion::ALL.len(), 12);
        assert_eq!(MinecraftVersion::Java1_16.rules().hostile_spawn_block_light_limit, 7);
        assert_eq!(MinecraftVersion::Java1_18.rules().hostile_spawn_block_light_limit, 0);
        assert_eq!(MinecraftVersion::Java1_11.rules().water_light_opacity, 3);
        assert_eq!(MinecraftVersion::Java1_13.rules().water_light_opacity, 1);
        assert!(!MinecraftVersion::Java1_21.rules().ender_pearl_loads_chunks);
        assert!(MinecraftVersion::Java1_21_4.rules().ender_pearl_loads_chunks);
        assert!(MinecraftVersion::Java26_1.rules().has_shelf_and_copper_golem);
        assert!(MinecraftVersion::Java1_21Exp.rules().minecart_speed_experiment);

        // 1. Creeper-only trapdoor & carpet farm (21 creeper-only cells, 0 zombie/skeleton/spider, 0 roof leaks, gunpowder collected!)
        let cf = get_template("creeper_trapdoor_farm").unwrap();
        assert!(run_drc(&cf).valid, "creeper_trapdoor_farm DRC: {:?}", run_drc(&cf).issues);
        let cf_env = cf.effective_environment();
        let rep = analyze_world_logic(&cf, MinecraftVersion::Java1_21_4, &cf_env);
        assert_eq!(rep.creeper_only_cells, 21, "expected 21 creeper-only cells");
        assert_eq!(rep.leak_spawn_cells, 0, "roof bottom slabs must prevent all roof leaks");
        assert!(
            rep.spawn_cells.iter().all(|c| !c.spawn_classes.iter().any(|&s| s == "spider" || s == "generic_hostile")),
            "trapdoors + carpets must exclude spiders/zombies/skeletons"
        );
        let mut cf_sim = Simulator::from_circuit(&cf);
        cf_sim.step_ticks(400);
        let gp = cf_sim.inventories.get(&Pos::new(8, 0, 5)).map(|i| i.count_item("gunpowder")).unwrap_or(0);
        assert!(gp >= 1, "Creeper must flush to Magma and yield gunpowder in Barrel (got {}; ents={:?})", gp, cf_sim.entities);
        assert_eq!(cf_sim.items_lost, 0);

        // 2. Automatic zero-loop Cobblestone Generator & Horizontal Piston Extruder
        let cg = get_template("cobblestone_generator").unwrap();
        assert!(run_drc(&cg).valid, "cobblestone_generator DRC: {:?}", run_drc(&cg).issues);
        let mut cg_sim = Simulator::from_circuit(&cg);
        cg_sim.step_ticks(100);
        assert_eq!(cg_sim.blocks.get(&Pos::new(3, 2, 3)).map(|b| b.kind_name()), Some("cobblestone".into()));
        assert_eq!(cg_sim.blocks.get(&Pos::new(4, 2, 3)).map(|b| b.kind_name()), Some("cobblestone".into()));
        assert_eq!(cg_sim.water_floods.len(), 0);

        // 3. Sky-light & Weather-aware Daylight Sensor Streetlamp
        let dl = get_template("daylight_sensor_lamp").unwrap();
        assert!(run_drc(&dl).valid, "daylight_sensor_lamp DRC: {:?}", run_drc(&dl).issues);
        let mut dl_sim = Simulator::from_circuit(&dl);
        dl_sim.step_ticks(6);
        assert_eq!(dl_sim.read_output("SENSOR_SS"), Some(0));
        assert_eq!(dl_sim.read_output("LAMP"), Some(0));
        dl_sim.set_environment(WorldEnvironment { time_of_day: 6000, weather: Weather::Thunder, ..Default::default() });
        dl_sim.step_ticks(6);
        assert_eq!(dl_sim.read_output("SENSOR_SS"), Some(5));
        assert_eq!(dl_sim.read_output("LAMP"), Some(1));
        dl_sim.set_environment(WorldEnvironment { time_of_day: 18000, weather: Weather::Clear, ..Default::default() });
        dl_sim.step_ticks(6);
        assert_eq!(dl_sim.read_output("SENSOR_SS"), Some(11));
        assert_eq!(dl_sim.read_output("LAMP"), Some(1));
        dl_sim.set_environment(WorldEnvironment { time_of_day: 18000, dimension: Dimension::Nether, ..Default::default() });
        dl_sim.step_ticks(6);
        assert_eq!(dl_sim.read_output("SENSOR_SS"), Some(0));
        assert_eq!(dl_sim.read_output("LAMP"), Some(0));

        // 4. 100% Redstone-less Passive Cactus Auto Farm
        let caf = get_template("cactus_auto_farm").unwrap();
        assert!(run_drc(&caf).valid, "cactus_auto_farm DRC: {:?}", run_drc(&caf).issues);
        let mut caf_sim = Simulator::from_circuit(&caf);
        caf_sim.step_ticks(110);
        let cacti = caf_sim.inventories.get(&Pos::new(7, 1, 3)).map(|i| i.count_item("cactus")).unwrap_or(0);
        assert!(cacti >= 4, "Cactus farm must harvest >= 4 cactus into Barrel (got {})", cacti);
        assert_eq!(caf_sim.items_lost, 0);

        // 5. Ender Pearl Stasis Chamber & Java 1.21.2+ Chunk Loading
        let ep = get_template("ender_pearl_stasis_chamber").unwrap();
        assert!(run_drc(&ep).valid, "ender_pearl_stasis_chamber DRC: {:?}", run_drc(&ep).issues);
        let mut ep_old = Simulator::from_circuit_version(&ep, MinecraftVersion::Java1_21);
        ep_old.step_ticks(20);
        assert_eq!(ep_old.loaded_chunks.len(), 0, "Java 1.21.0 Ender Pearls do NOT load chunks yet");
        let mut ep_new = Simulator::from_circuit_version(&ep, MinecraftVersion::Java1_21_4);
        ep_new.step_ticks(30);
        assert_eq!(ep_new.loaded_chunks.len(), 9, "Java 1.21.2+ Ender Pearl keeps 3x3 chunk ticket loaded!");
        assert_eq!(ep_new.pearl_teleports.len(), 0, "Pearl must remain safely in stasis while trapdoor is open");
        ep_new.set_input("TRIGGER", 1).unwrap();
        ep_new.step_ticks(16);
        assert_eq!(ep_new.pearl_teleports.len(), 1, "Closing trapdoor must trigger Ender Pearl teleport!");

        // 6. Java 1.21.9–26.1 Wind Charge Wireless Toggle + Copper Golem & 3-Bit Binary Shelf Sorter
        let ca = get_template("copper_age_wind_shelf_sorter").unwrap();
        assert!(run_drc(&ca).valid, "copper_age_wind_shelf_sorter DRC: {:?}", run_drc(&ca).issues);
        let mut ca_sim = Simulator::from_circuit_version(&ca, MinecraftVersion::Java26_1);
        ca_sim.step_ticks(4);
        assert_eq!(ca_sim.read_output("BULB"), Some(0));
        assert_eq!(ca_sim.read_output("SHELF_BIN"), Some(2), "Slot 1 occupied = binary 0b010 = 2");
        ca_sim.set_input("WIND_FIRE", 1).unwrap();
        ca_sim.step_ticks(35);
        assert_eq!(ca_sim.read_output("BULB"), Some(1), "Wind Charge must wirelessly toggle Copper Bulb ON!");
        assert_eq!(ca_sim.read_output("SHELF_BIN"), Some(3), "Copper Golem sorting into slot 0 makes binary 0b011 = 3!");

        // 7. Formal World-Logic Hill-Climber (`SpawnProof` removes 100% of dark spawn leaks on an unlit stone room!)
        let mut dark_room = Circuit::new("dark_room");
        for x in 0..=4 {
            for z in 0..=4 {
                dark_room.set(Pos::new(x, 0, z), Block::solid());
                dark_room.set(Pos::new(x, 4, z), Block::solid());
            }
        }
        let night_env = WorldEnvironment { time_of_day: 18000, ..Default::default() };
        let wl_opt = optimize_world_logic(&dark_room, MinecraftVersion::Java1_21_4, &night_env, Objective::SpawnProof, 120, 42);
        assert!(wl_opt.initial_spawn_proof.spawnable_dark_cells > 0);
        assert!(wl_opt.best_spawn_proof.is_spawn_proof, "SpawnProof hill-climber must reach 0 dark spawn cells!");
        assert!(wl_opt.blocks_changed <= 6, "Should spawn-proof 5x5 floor with minimal torches/slabs (used {})", wl_opt.blocks_changed);
    }

    #[test]
    fn test_deep_minecraft_mechanics_mace_cramming_shulkers_beehives_portals_transport() {
        use std::collections::BTreeMap;
        use crate::mechanics::note_block_instrument_v;
        use crate::physics::{mace_damage_after_armor, mace_smash_damage};
        use crate::storage::Inventory;
        use crate::versions::MinecraftVersion;

        // 1. Flagship Template #47: Mace/Wind Charge + 24-Minecart Cramming + Vine Anti-Cramming + Anvil/Dripstone + Wither Rose!
        let trap = get_template("mace_wind_cramming_trap").unwrap();
        assert!(run_drc(&trap).valid, "mace_wind_cramming_trap DRC: {:?}", run_drc(&trap).issues);
        let mut tsim = Simulator::from_circuit(&trap);
        tsim.step_ticks(45);
        // Zombie in (4,1,4) cramming pit died (24 carts + 1 mob = 25 > 24 -> 6 dmg/10GT); rotten_flesh collected in Barrel!
        let z_pit_alive = tsim.entities.iter().any(|e| e.alive && e.id == 25);
        assert!(!z_pit_alive, "24-Minecart cramming pit must kill Zombie within 45 GT");
        let z_vine_hp = tsim.entities.iter().find_map(|e| {
            if e.id == 51 {
                if let EntityKind::Mob { health, .. } = e.kind { Some(health) } else { None }
            } else { None }
        });
        assert_eq!(z_vine_hp, Some(20.0), "Vine anti-cramming rule must keep Zombie at full 20 HP!");
        // Fire Wind Charge: toggles Copper Bulb + Wood Trapdoor (must NOT revert!), extinguishes Candle, rings Bell, Iron Trapdoor untouched!
        tsim.set_input("WIND_FIRE", 1).unwrap();
        tsim.step_ticks(20);
        assert_eq!(tsim.read_output("WIND_BULB"), Some(1));
        assert_eq!(tsim.read_output("WOOD_TRAPDOOR"), Some(1), "Wind Charge wood trapdoor toggle must persist!");
        assert_eq!(tsim.read_output("IRON_CTRL"), Some(0), "Wind Charge must NEVER toggle Iron Trapdoor!");
        assert!(matches!(tsim.blocks.get(&Pos::new(5, 2, 0)), Some(Block::Custom { props, .. }) if props.get("lit").map(String::as_str) == Some("false")));
        assert!(matches!(tsim.blocks.get(&Pos::new(4, 1, 0)), Some(Block::Custom { props, .. }) if props.get("ringing").map(String::as_str) == Some("true")));
        // Break Vine with Piston -> formerly safe Zombie #51 now dies to 24-Minecart cramming!
        tsim.set_input("BREAK_VINE", 1).unwrap();
        tsim.step_ticks(65);
        assert!(!tsim.entities.iter().any(|e| e.alive && e.id == 51), "Breaking vine must immediately activate cramming!");
        // Drop Falling Anvil & Hanging Pointed Dripstone onto a fresh Zombie at (4,1,4)!
        let z_crush_id = tsim.next_entity_id;
        tsim.next_entity_id += 1;
        tsim.entities.push(Entity::new_mob(z_crush_id, [4.5, 1.0625, 4.5], [0.0, 0.0, 0.0], MobKind::Zombie));
        tsim.set_input("DROP_CRUSH", 0).unwrap();
        tsim.step_ticks(30);
        let z_crush_hp = tsim.entities.iter().find_map(|e| {
            if e.id == z_crush_id {
                if let EntityKind::Mob { health, .. } = e.kind { Some(health) } else { None }
            } else { None }
        }).unwrap_or(0.0);
        assert!(z_crush_hp < 15.0, "Falling Anvil + Hanging Pointed Dripstone must deal heavy crush damage (hp={})", z_crush_hp);
        // Loot collected in Barrel with 0 items lost!
        assert!(tsim.inventories.get(&Pos::new(7, 0, 4)).map(|i| i.count_item("rotten_flesh")).unwrap_or(0) >= 1);
        assert_eq!(tsim.items_lost, 0);

        // 2. Mace Smash + Density V + Breach IV + Wind Burst III + Altitude Fall Protection!
        assert!((mace_smash_damage(10.0, 5) - 55.0).abs() < 1e-6);
        let no_breach = mace_damage_after_armor(55.0, 20.0, 12.0, 0);
        let breach4 = mace_damage_after_armor(55.0, 20.0, 12.0, 4);
        assert!(breach4 > no_breach + 10.0, "Breach IV must bypass 60% armor reduction");
        let mut mace_c = Circuit::new("mace_arena");
        for x in 0..=4 {
            for z in 0..=4 {
                mace_c.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        let mut attacker = Entity::new_mob(1, [2.5, 4.0, 2.5], [0.0, -0.5, 0.0], MobKind::Villager);
        if let EntityKind::Mob { fall_distance, .. } = &mut attacker.kind {
            *fall_distance = 10.0;
        }
        mace_c.entities.push(attacker);
        mace_c.entities.push(Entity::new_mob(2, [2.5, 1.0, 2.5], [0.0, 0.0, 0.0], MobKind::IronGolem));
        let mut msim = Simulator::from_circuit(&mace_c);
        msim.entity_meta.entry(2).or_default().armor = 20.0;
        let dealt = msim.mace_smash_attack(1, 2, 0, 4, 3).unwrap();
        assert!(dealt > 25.0, "Breach IV Mace Smash must deal heavy damage through full armor (got {})", dealt);
        assert!((msim.entities[0].vel[1] - 2.2).abs() < 1e-6, "Wind Burst III must relaunch attacker at vy=2.2!");
        msim.step_ticks(40); // Fall back down from Wind Burst relaunch
        if let EntityKind::Mob { health, .. } = msim.entities[0].kind {
            assert!(health >= 17.0, "Wind Burst launch altitude protects fall damage on landing (hp={})", health);
        }

        // 3. Special Comparator Sources: Beehive (0..5), Chiseled Bookshelf (1..6), Cake (2..14), Respawn Anchor (0/3/7/11/15), Jukebox (1..15), End Portal Frame (0/15), Item Frame (1..8)!
        let mut sc = Circuit::new("special_comparators");
        for x in 0..=6 {
            for z in 0..=6 {
                sc.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        let mk_props = |k: &str, v: &str| {
            let mut m = BTreeMap::new();
            m.insert(k.into(), v.into());
            m
        };
        sc.set(Pos::new(0, 1, 0), Block::custom("beehive", mk_props("honey_level", "5")));
        sc.set(Pos::new(1, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        sc.set(Pos::new(0, 1, 1), Block::custom("chiseled_bookshelf", mk_props("last_interacted_slot", "6")));
        sc.set(Pos::new(1, 1, 1), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        sc.set(Pos::new(0, 1, 2), Block::custom("cake", mk_props("bites", "2"))); // (7-2)*2 = 10
        sc.set(Pos::new(1, 1, 2), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        sc.set(Pos::new(0, 1, 3), Block::custom("respawn_anchor", mk_props("charges", "3"))); // 11
        sc.set(Pos::new(1, 1, 3), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        sc.set(Pos::new(0, 1, 4), Block::custom("jukebox", mk_props("record", "pigstep"))); // 13
        sc.set(Pos::new(1, 1, 4), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        sc.set(Pos::new(0, 1, 5), Block::custom("end_portal_frame", mk_props("eye", "true"))); // 15
        sc.set(Pos::new(1, 1, 5), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        // Item Frame on West side of Solid block (1,1,6) -> read through solid by Comparator at (2,1,6) facing East!
        sc.set(Pos::new(1, 1, 6), Block::solid());
        sc.set(Pos::new(2, 1, 6), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        sc.entities.push(Entity {
            id: 1,
            pos: [0.5, 1.5, 6.5],
            vel: [0.0, 0.0, 0.0],
            kind: EntityKind::ItemFrame { facing: Dir::West, has_item: true, rotation: 5, glow: false }, // 1 + 5 = 6
            age: 0,
            on_ground: true,
            alive: true,
        });
        let mut ssim = Simulator::from_circuit(&sc);
        ssim.step_ticks(4);
        assert_eq!(ssim.blocks.get(&Pos::new(1, 1, 0)).and_then(|b| if let Block::Comparator { output, .. } = b { Some(*output) } else { None }), Some(5));
        assert_eq!(ssim.blocks.get(&Pos::new(1, 1, 1)).and_then(|b| if let Block::Comparator { output, .. } = b { Some(*output) } else { None }), Some(6));
        assert_eq!(ssim.blocks.get(&Pos::new(1, 1, 2)).and_then(|b| if let Block::Comparator { output, .. } = b { Some(*output) } else { None }), Some(10));
        assert_eq!(ssim.blocks.get(&Pos::new(1, 1, 3)).and_then(|b| if let Block::Comparator { output, .. } = b { Some(*output) } else { None }), Some(11));
        assert_eq!(ssim.blocks.get(&Pos::new(1, 1, 4)).and_then(|b| if let Block::Comparator { output, .. } = b { Some(*output) } else { None }), Some(13));
        assert_eq!(ssim.blocks.get(&Pos::new(1, 1, 5)).and_then(|b| if let Block::Comparator { output, .. } = b { Some(*output) } else { None }), Some(15));
        assert_eq!(ssim.blocks.get(&Pos::new(2, 1, 6)).and_then(|b| if let Block::Comparator { output, .. } = b { Some(*output) } else { None }), Some(6));

        // 4. Shulker Mob (anchored, zero knockback, shulker_shell drop), Cat Fear, Turtle Egg Lure, Piglin 120-GT Barter, Powder Snow -> Stray!
        let mut mob_c = Circuit::new("mob_behaviors");
        for x in 0..=10 {
            for z in 0..=4 {
                mob_c.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        mob_c.set(Pos::new(8, 1, 2), Block::custom("turtle_egg", BTreeMap::new()));
        mob_c.set(Pos::new(1, 1, 4), Block::custom("powder_snow", BTreeMap::new()));
        mob_c.entities.push(Entity::new_mob(1, [2.5, 1.0, 0.5], [0.0, 0.0, 0.0], MobKind::Shulker));
        mob_c.entities.push(Entity::new_mob(2, [4.5, 1.0, 2.5], [0.0, 0.0, 0.0], MobKind::ZombifiedPiglin));
        mob_c.entities.push(Entity::new_mob(3, [2.5, 1.0, 1.5], [0.0, 0.0, 0.0], MobKind::Cat));
        mob_c.entities.push(Entity::new_mob(4, [4.0, 1.0, 1.5], [0.0, 0.0, 0.0], MobKind::Creeper));
        mob_c.entities.push(Entity::new_mob(5, [6.5, 1.0, 4.5], [0.0, 0.0, 0.0], MobKind::Piglin));
        mob_c.entities.push(Entity {
            id: 6,
            pos: [6.8, 1.1, 4.5],
            vel: [0.0, 0.0, 0.0],
            kind: EntityKind::Item { name: "gold_ingot".into(), count: 1 },
            age: 0,
            on_ground: true,
            alive: true,
        });
        mob_c.entities.push(Entity::new_mob(7, [1.5, 1.02, 4.5], [0.0, 0.0, 0.0], MobKind::Skeleton));
        let mut mbsim = Simulator::from_circuit(&mob_c);
        mbsim.step_ticks(30);
        // Shulker stayed anchored!
        assert!((mbsim.entities.iter().find(|e| e.id == 1).unwrap().pos[0] - 2.5).abs() < 1e-3);
        assert_eq!(MobKind::Shulker.death_loot(false, false), vec![("shulker_shell", 1)]);
        // ZombifiedPiglin walked East toward Turtle Egg!
        assert!(mbsim.entities.iter().find(|e| e.id == 2).unwrap().pos[0] > 5.0, "ZombifiedPiglin must walk toward Turtle Egg");
        // Creeper fled East away from Cat!
        assert!(mbsim.entities.iter().find(|e| e.id == 4).unwrap().pos[0] > 5.2, "Creeper must flee away from Cat");
        // Advance to GT 140: Piglin finishes 120-GT gold bartering & drops barter item!
        mbsim.step_ticks(120);
        let has_barter_drop = mbsim.entities.iter().any(|e| {
            matches!(&e.kind, EntityKind::Item { name, .. } if name != "gold_ingot")
        });
        assert!(has_barter_drop, "Piglin must drop vanilla barter loot after 120 GT!");
        // Advance to GT 460: Skeleton in Powder Snow converts to Stray!
        mbsim.step_ticks(320);
        let converted_stray = mbsim.entities.iter().any(|e| e.id == 7 && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Stray, .. }));
        assert!(converted_stray, "Skeleton in Powder Snow must convert to Stray after 440 GT!");

        // 5. Nether Portal 300-GT Chunk Loader + 4-Hopper Chest Boat Unloader (36k/hr) + Honey 0.875 Edge Item Alignment + Java 26.1 Note Block Trumpet!
        let mut tr = Circuit::new("portal_chestboat_honey");
        for x in 0..=4 {
            for z in 0..=4 {
                tr.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        // 2x2 Hoppers at (0..=1, 0, 0..=1) beneath ChestBoat centered at [1.0, 1.0, 1.0] -> all 4 pull in parallel!
        for hx in 0..=1 {
            for hz in 0..=1 {
                tr.set(Pos::new(hx, 0, hz), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
                tr.set_inventory(Pos::new(hx, 0, hz), Inventory::new(5));
            }
        }
        let mut cboat = Entity::new_chest_boat(1, [1.0, 1.0, 1.0], [0.0, 0.0, 0.0], "oak");
        if let EntityKind::Boat { inventory: Some(ref mut inv), .. } = cboat.kind {
            inv.insert_many("iron_ingot", 16, 64);
        }
        tr.entities.push(cboat);
        // Nether Portal at (3, 1, 3) with a Minecart crossing it -> 3x3 chunk ticket stays loaded for 300 GT!
        tr.set(Pos::new(3, 1, 3), Block::custom("nether_portal", BTreeMap::new()));
        tr.entities.push(Entity::new_minecart(2, [3.5, 1.05, 3.5], [0.0, 0.0, 0.0], RailAxis::EastWest, MinecartKind::Normal));
        // Honey 0.875 alignment + Blue Ice adjacent Hopper seam at (0..=2, 1, 3..=4)
        tr.set(Pos::new(0, 0, 3), Block::solid_mat(Material::BlueIce));
        tr.set(Pos::new(0, 1, 4), Block::Honey); // face at z = 4.0625 -> item (hw=0.125) aligns to z = 3.9375!
        tr.entities.push(Entity {
            id: 3,
            pos: [0.5, 1.0, 3.5],
            vel: [0.0, 0.0, 0.8],
            kind: EntityKind::Item { name: "diamond".into(), count: 1 },
            age: 0,
            on_ground: true,
            alive: true,
        });
        // Java 26.1 Copper Trumpet Note Block
        tr.set(Pos::new(4, 1, 0), Block::custom("oxidized_copper", BTreeMap::new()));
        tr.set(Pos::new(4, 2, 0), Block::NoteBlock { powered: false, note: 5 });
        assert_eq!(
            note_block_instrument_v(&tr.blocks, Pos::new(4, 2, 0), MinecraftVersion::Java26_1.rules()),
            "trumpet_oxidized"
        );
        let mut trsim = Simulator::from_circuit(&tr);
        trsim.step_ticks(10);
        // All 4 Hoppers pulled from ChestBoat simultaneously!
        let pulled_total: u16 = [(0, 0), (1, 0), (0, 1), (1, 1)]
            .iter()
            .map(|&(x, z)| trsim.inventories.get(&Pos::new(x, 0, z)).map(|i| i.count_item("iron_ingot")).unwrap_or(0))
            .sum();
        assert!(pulled_total >= 8, "4-Hopper ChestBoat unloader must pull >= 8 items in 10 GT (got {})", pulled_total);
        // Honey 0.875 aligned item flush at z = 3.9375!
        let aligned_z = trsim.entities.iter().find(|e| e.id == 3).unwrap().pos[2];
        assert!((aligned_z - 3.9375).abs() < 0.02, "Honey block must align item center flush to z=3.9375 (got {})", aligned_z);
        // Nether Portal 300-GT 3x3 chunk ticket loaded even after removing the cart!
        assert_eq!(trsim.loaded_chunks.len(), 9, "Nether Portal must keep 3x3 chunk ticket loaded for 300 GT!");
        trsim.entities.retain(|e| e.id != 2);
        trsim.step_ticks(100);
        assert_eq!(trsim.loaded_chunks.len(), 9, "Nether Portal chunk ticket must persist 300 GT after entity leaves!");
        trsim.step_ticks(210);
        assert_eq!(trsim.loaded_chunks.len(), 0, "Nether Portal chunk ticket must expire after 300 GT!");

        // 6. P0 Redstone Fixes: Observer -> Comparator 2-GT Pulse + Waterlogging Self-Contained Leaves + Flowing Water Drain!
        let mut obs_c = Circuit::new("obs_cmp_waterlog");
        for x in 0..=4 {
            obs_c.set(Pos::new(x, 0, 0), Block::solid());
        }
        obs_c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        obs_c.set(Pos::new(1, 1, 0), Block::Observer { facing: Dir::West, powered: false });
        obs_c.set(Pos::new(2, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        obs_c.set(Pos::new(3, 1, 0), Block::CopperBulb { lit: false, powered: false });
        // Waterlogged oak_leaves in Java 1.21.4 must NOT leak water into adjacent air!
        obs_c.set(Pos::new(2, 1, 2), Block::custom("oak_leaves", mk_props("waterlogged", "true")));
        obs_c.add_input("IN", Pos::new(0, 1, 0), PortKind::Digital);
        obs_c.add_output("BULB", Pos::new(3, 1, 0), PortKind::Digital);
        let mut osim = Simulator::from_circuit(&obs_c);
        osim.set_input("IN", 1).unwrap();
        osim.step_ticks(12);
        // Recorded on 1.21.4 (bulbs_1049): the pulse ends before the comparator looks. Only one that faces a diode's side is quicker.
        assert_eq!(osim.read_output("BULB"), Some(0), "an observer's pulse does not pass a comparator into a bulb");
        assert!(osim.blocks.get(&Pos::new(3, 1, 2)).is_none(), "Java waterlogged leaves must stay self-contained!");
    }

    #[test]
    fn test_wave3_all_p0_fixes_33_mobs_and_50_templates() {
        use crate::library::*;
        use crate::physics::VIB_NOTE_BLOCK;
        use crate::storage::{default_max_stack, Inventory, ItemStack};
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{compute_light_grid, evaluate_mob_farm, spawn_classes_at, Dimension, WorldEnvironment};
        use std::collections::BTreeMap;

        // 1. All 85 built-in templates instantiate cleanly!
        let tpls = list_templates();
        assert_eq!(tpls.len(), 109, "Expected 109 verified templates, got {}", tpls.len());
        for (name, _) in &tpls {
            let c = get_template(name).unwrap_or_else(|e| panic!("Template {} failed: {}", name, e));
            assert!(!c.blocks.is_empty(), "Template {} has no blocks", name);
            // Dust, diodes and rails need a block with a top under them, or the build cannot be placed in the game.
            // Zero skip list: all templates must have grounded redstone placement!
            for (pos, b) in c.blocks.iter() {
                if !matches!(b, Block::Dust { .. } | Block::Repeater { .. } | Block::Comparator { .. } | Block::Rail { .. }) {
                    continue;
                }
                let below = c.blocks.get(&pos.offset(Dir::Down));
                let held = below.is_some_and(|u| {
                    !matches!(
                        u,
                        Block::Air | Block::Dust { .. } | Block::Repeater { .. } | Block::Comparator { .. }
                            | Block::Rail { .. } | Block::Torch { .. } | Block::Lever { .. } | Block::Button { .. }
                    )
                });
                assert!(held, "Template {}: {} at {:?} floats (below: {:?})", name, b.kind_name(), pos, below);
            }
        }

        // 2. Template #48: 0-GT Wallstone + 1-GT Leafstone wires
        let wl = build_instant_wallstone_leafstone();
        let mut wsim = Simulator::from_circuit(&wl);
        wsim.set_input("WALL_TRIG", 1).unwrap();
        wsim.step_ticks(8);
        assert_eq!(wsim.read_output("WALL_OUT"), Some(1), "0-GT Wallstone column must fire bottom Observer -> CopperBulb!");
        wsim.set_input("LEAF_TRIG", 1).unwrap();
        wsim.step_ticks(15);
        assert_eq!(wsim.read_output("LEAF_OUT"), Some(1), "1-GT Leafstone wire must propagate log distance -> Observer -> CopperBulb!");

        // 3. Template #49: Dripstone Lava Cauldron + Mud->Clay + Basalt Generator
        let dr = build_dripstone_lava_basalt_farm();
        let mut dsim = Simulator::from_circuit(&dr);
        dsim.step_ticks(40);
        assert_eq!(dsim.read_output("LAVA_CAULDRON_SS"), Some(3), "Dripstone must fill Lava Cauldron -> SS 3!");
        assert_eq!(dsim.blocks.get(&Pos::new(4, 4, 1)).map(|b| b.kind_name()), Some("clay".to_string()), "Dripstone must dehydrate Mud -> Clay!");
        assert_eq!(dsim.blocks.get(&Pos::new(7, 1, 2)).map(|b| b.kind_name()), Some("basalt".to_string()), "Lava + Soul Soil + Blue Ice must generate Basalt!");

        // 4. Template #50: Auto Beehive Harvester + Froglight + Blast Furnace 2x Smelter
        let bf = build_beehive_froglight_smelter();
        let mut bsim = Simulator::from_circuit(&bf);
        bsim.set_input("HARVEST_HIVE", 1).unwrap();
        bsim.step_ticks(125);
        assert!(bsim.inventories.get(&Pos::new(3, 1, 1)).map(|i| i.count_item("honeycomb")).unwrap_or(0) >= 3, "Shears Dispenser must harvest 3x honeycomb!");
        assert_eq!(bsim.inventories.get(&Pos::new(1, 2, 1)).map(|i| i.count_item("shears")).unwrap_or(0), 1, "Shears must remain in Dispenser!");
        assert!(bsim.inventories.get(&Pos::new(7, 1, 2)).map(|i| i.count_item("ochre_froglight")).unwrap_or(0) >= 1, "Frog must eat tiny MagmaCube -> ochre_froglight!");
        assert!(bsim.inventories.get(&Pos::new(2, 1, 4)).map(|i| i.count_item("iron_ingot")).unwrap_or(0) >= 1, "Blast Furnace must smelt raw_iron -> iron_ingot in 100 GT!");
        assert_eq!(bsim.items_lost, 0);

        // 5. P0 Redstone Fixes: Custom iron_trapdoor power + Direct 1-block ItemFrame behind Comparator + Target auto-off + Stack-16 Dispenser Bucket preservation!
        let mut p0 = Circuit::new("p0_redstone_checks");
        for x in 0..=8 {
            for z in 0..=4 {
                p0.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        // Custom iron_trapdoor powered by lever
        p0.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        let mut itd = BTreeMap::new();
        itd.insert("open".into(), "false".into());
        p0.set(Pos::new(1, 1, 0), Block::custom("iron_trapdoor", itd));
        p0.add_input("TD_IN", Pos::new(0, 1, 0), PortKind::Digital);
        p0.add_output("TD_OUT", Pos::new(1, 1, 0), PortKind::Digital);
        // Vanilla ItemFrame mounted on West face of Solid(3,1,0), read through solid block by Comparator(4,1,0)!
        p0.set(Pos::new(3, 1, 0), Block::solid());
        p0.set(Pos::new(4, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
        p0.entities.push(Entity {
            id: 1,
            pos: [2.5, 1.5, 0.5],
            vel: [0.0, 0.0, 0.0],
            kind: EntityKind::ItemFrame { facing: Dir::West, has_item: true, rotation: 3, glow: false }, // 1+3=4
            age: 0,
            on_ground: true,
            alive: true,
        });
        // Target block hit by Arrow -> powers then resets to 0 after 20 GT!
        p0.set(Pos::new(6, 1, 2), Block::Target { power: 0 });
        p0.entities.push(Entity {
            id: 2,
            pos: [5.2, 1.5, 2.5],
            vel: [0.9, 0.05, 0.0],
            kind: EntityKind::Arrow { stuck: false },
            age: 0,
            on_ground: false,
            alive: true,
        });
        // Dispenser with 16 empty buckets scooping water preserves 15 empty buckets!
        p0.set(Pos::new(0, 1, 3), Block::Lever { attached: Dir::Down, powered: false });
        p0.set(Pos::new(1, 1, 3), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 16, triggered: false });
        let mut buck_inv = Inventory::new(9);
        buck_inv.set_slot(0, Some(ItemStack::new("bucket", 16)));
        p0.set_inventory(Pos::new(1, 1, 3), buck_inv);
        p0.set(Pos::new(2, 1, 3), Block::Fluid { kind: FluidKind::Water, level: 0 });
        p0.add_input("SCOOP", Pos::new(0, 1, 3), PortKind::Digital);
        // Falling Sand onto bottom slab must NOT overwrite slab!
        let mut bslab = BTreeMap::new();
        bslab.insert("type".into(), "bottom".into());
        p0.set(Pos::new(8, 1, 0), Block::custom("smooth_stone_slab", bslab));
        p0.set(Pos::new(8, 3, 0), Block::Falling { kind: GravityKind::Sand });

        let mut psim = Simulator::from_circuit(&p0);
        psim.set_input("TD_IN", 1).unwrap();
        psim.set_input("SCOOP", 1).unwrap();
        psim.step_ticks(6);
        assert_eq!(psim.read_output("TD_OUT"), Some(1), "Custom iron_trapdoor must open when powered!");
        assert_eq!(
            psim.blocks.get(&Pos::new(4, 1, 0)).and_then(|b| if let Block::Comparator { output, .. } = b { Some(*output) } else { None }),
            Some(4),
            "ItemFrame mounted on solid block behind Comparator must output 1 + rotation!"
        );
        let tgt_pwr = psim.blocks.get(&Pos::new(6, 1, 2)).and_then(|b| if let Block::Target { power } = b { Some(*power) } else { None }).unwrap_or(0);
        assert!(tgt_pwr > 0, "Arrow must power Target block!");
        assert_eq!(psim.inventories.get(&Pos::new(1, 1, 3)).map(|i| i.count_item("bucket")).unwrap_or(0), 15, "Dispenser must preserve 15 empty buckets!");
        assert_eq!(psim.inventories.get(&Pos::new(1, 1, 3)).map(|i| i.count_item("water_bucket")).unwrap_or(0), 1, "Dispenser must insert 1 water_bucket!");
        psim.step_ticks(26);
        assert_eq!(
            psim.blocks.get(&Pos::new(6, 1, 2)).and_then(|b| if let Block::Target { power } = b { Some(*power) } else { None }),
            Some(0),
            "Target block must reset to power 0 after 20 GT!"
        );
        assert_eq!(psim.blocks.get(&Pos::new(8, 1, 0)).map(|b| b.kind_name()), Some("smooth_stone_slab".to_string()), "Falling Sand must NOT delete bottom slab!");

        // 6. Storage stack sizes + Breeze Rod -> 4x Wind Charge Crafter + Bedrock Movable Chest Inventory!
        assert_eq!(default_max_stack("water_bottle"), 1);
        assert_eq!(default_max_stack("written_book"), 16);
        let mut cr_inv = Inventory::new(9);
        cr_inv.set_slot(0, Some(ItemStack::new("breeze_rod", 1)));
        assert_eq!(cr_inv.match_crafter_recipe(), Some(("wind_charge", 4)));

        let mut bc = build_bedrock_movable_chest();
        let mut cinv = Inventory::new(27);
        cinv.set_slot(0, Some(ItemStack::new("diamond", 12)));
        bc.set_inventory(Pos::new(2, 1, 0), cinv);
        let mut bcsim = Simulator::from_circuit_version(&bc, MinecraftVersion::Bedrock1_21);
        bcsim.set_input("PUSH", 1).unwrap();
        bcsim.step_ticks(8);
        assert_eq!(bcsim.inventories.get(&Pos::new(3, 1, 0)).map(|i| i.count_item("diamond")).unwrap_or(0), 12, "Bedrock movable Chest must preserve its inventory!");

        // 7. Wither Rose spawn filter + Ocean Monument Guardian 95% sky penalty + Slime split + Sculk Amethyst Resonance + Warden summon!
        let mut wr_blocks = BTreeMap::new();
        wr_blocks.insert(Pos::new(0, 0, 0), Block::solid());
        wr_blocks.insert(Pos::new(0, 1, 0), Block::custom("wither_rose", BTreeMap::new()));
        let mut nf_env = WorldEnvironment::default();
        nf_env.dimension = Dimension::Nether;
        nf_env.nether_fortress = true;
        let lg = compute_light_grid(&wr_blocks, &nf_env);
        let (wr_classes, _, _) = spawn_classes_at(&wr_blocks, Pos::new(0, 1, 0), &lg, MinecraftVersion::Java1_21_4, &nf_env);
        assert_eq!(wr_classes, vec!["wither_skeleton"], "Wither Rose must allow ONLY Wither Skeletons!");

        let mut om_open = BTreeMap::new();
        let mut om_roof = BTreeMap::new();
        for x in 0..=2 {
            for z in 0..=2 {
                for y in 1..=3 {
                    om_open.insert(Pos::new(x, y, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
                    om_roof.insert(Pos::new(x, y, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
                }
                om_roof.insert(Pos::new(x, 4, z), Block::solid());
            }
        }
        let mut om_env = WorldEnvironment::default();
        om_env.ocean_monument = true;
        om_env.player_pos = Some([30.0, 2.0, 1.0]);
        let r_open = evaluate_mob_farm(&om_open, MinecraftVersion::Java1_21_4, &om_env).estimated_spawns_per_hour;
        let r_roof = evaluate_mob_farm(&om_roof, MinecraftVersion::Java1_21_4, &om_env).estimated_spawns_per_hour;
        assert!(r_roof > r_open * 5.0, "Roofed Ocean Monument must spawn >> 5x more Guardians than sky-exposed ({} vs {})!", r_roof, r_open);

        // Slime split + Activator Rail passenger ejection + Sculk Shrieker Warden summon!
        let mut mob_c = Circuit::new("mob_tech_verify");
        for x in 0..=6 {
            for z in 0..=4 {
                mob_c.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        mob_c.set(Pos::new(1, 1, 0), Block::Rail { kind: RailKind::Activator, axis: RailAxis::EastWest, powered: true });
        mob_c.set(Pos::new(1, 1, 1), Block::RedstoneBlock);
        mob_c.entities.push(Entity::new_minecart(1, [1.5, 1.0625, 0.5], [0.0, 0.0, 0.0], RailAxis::EastWest, MinecartKind::Normal));
        mob_c.entities.push(Entity::new_mob(2, [1.5, 1.4, 0.5], [0.0, 0.0, 0.0], MobKind::Villager));
        // Sculk Shrieker at (4,1,2)
        mob_c.set(Pos::new(4, 1, 2), Block::custom("sculk_shrieker", BTreeMap::new()));
        // Size-4 Slime at (5,1,0) killed to split into 2 size-2 slimes!
        let mut big_slime = Entity::new_mob(3, [5.5, 1.05, 0.5], [0.0, 0.0, 0.0], MobKind::Slime);
        if let EntityKind::Mob { health, .. } = &mut big_slime.kind {
            *health = 0.0;
        }
        mob_c.entities.push(big_slime);
        let mut msim = Simulator::from_circuit(&mob_c);
        assert!(msim.mount_entity(2, 1));
        msim.step_ticks(2);
        assert!(msim.entity_meta.get(&1).and_then(|m| m.passenger).is_none(), "Powered Activator Rail must eject Minecart passenger!");
        let slime_kids = msim.entities.iter().filter(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Slime, .. })).count();
        assert!((2..=4).contains(&slime_kids), "Dying size-4 Slime must split into 2..=4 children! got {}", slime_kids);
        // Rapid back-to-back vibrations inside 90-GT shriek cooldown count as 1 shriek; 4 spaced shrieks summon Warden!
        msim.emit_vibration(Pos::new(4, 1, 0), VIB_NOTE_BLOCK);
        msim.emit_vibration(Pos::new(4, 1, 0), VIB_NOTE_BLOCK);
        assert_eq!(msim.shrieker_warnings, 1, "90-GT Sculk Shrieker cooldown must ignore duplicate same-tick vibrations!");
        for _ in 0..3 {
            msim.step_ticks(90);
            msim.emit_vibration(Pos::new(4, 1, 0), VIB_NOTE_BLOCK);
        }
        assert!(msim.entities.iter().any(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Warden, .. })), "4th Sculk Shrieker warning must summon a Warden!");
    }

    #[test]
    fn test_phase1_complete_minecraft_mechanics_and_56_templates() {
        use crate::library::*;
        use crate::mechanics::note_block_instrument_v;
        use crate::physics::VIB_NOTE_BLOCK;
        use crate::rpc::RpcState;
        use crate::storage::{Inventory, ItemStack};
        use crate::timeline::Timeline;
        use crate::versions::MinecraftVersion;
        use std::collections::BTreeMap;

        // 1. Sculk exact floor(dist) GT travel delay + wool source silencing!
        let mut sc = Circuit::new("sculk_travel_delay");
        for x in 0..=8 {
            sc.set(Pos::new(x, 0, 0), Block::solid());
        }
        sc.set(Pos::new(6, 1, 0), Block::SculkSensor { calibrated: false, facing: Dir::North, power: 0, frequency: 0, cooldown: 0 });
        sc.set(Pos::new(2, 0, 2), Block::solid_mat(Material::Wool(0)));
        let mut ssim = Simulator::from_circuit(&sc);
        // Dampenable vibration (footstep) on wool must be silenced completely!
        ssim.emit_vibration(Pos::new(2, 1, 2), crate::physics::VIB_STEP);
        ssim.step_ticks(8);
        assert_eq!(ssim.blocks.get(&Pos::new(6, 1, 0)), Some(&Block::SculkSensor { calibrated: false, facing: Dir::North, power: 0, frequency: 0, cooldown: 0 }));
        // Source 5 blocks away from sensor at (6,1,0) -> arrives after 5 GT (still 0 at GT+3, active at GT+5)!
        ssim.emit_vibration(Pos::new(1, 1, 0), VIB_NOTE_BLOCK);
        ssim.step_ticks(3);
        assert!(matches!(ssim.blocks.get(&Pos::new(6, 1, 0)), Some(Block::SculkSensor { power: 0, .. })), "Sculk vibration 5 blocks away must NOT arrive after 3 GT");
        ssim.step_ticks(2);
        assert!(matches!(ssim.blocks.get(&Pos::new(6, 1, 0)), Some(Block::SculkSensor { power, .. }) if *power > 0), "Sculk vibration 5 blocks away must arrive at 5 GT!");

        // 2. Java TNT Duper works on Java 1.21.4 and does NOT dupe on Bedrock 1.21!
        let duper = get_template("java_tnt_duper").unwrap();
        let mut jsim = Simulator::from_circuit_version(&duper, MinecraftVersion::Java1_21_4);
        jsim.set_input("PULSE", 1).unwrap();
        jsim.step_ticks(4);
        let j_primed = jsim.entities.iter().filter(|e| matches!(e.kind, EntityKind::PrimedTnt { .. })).count();
        assert!(j_primed >= 1, "Java TNT duper must spawn PrimedTnt while keeping TNT block intact!");
        let mut bsim = Simulator::from_circuit_version(&duper, MinecraftVersion::Bedrock1_21);
        bsim.set_input("PULSE", 1).unwrap();
        bsim.step_ticks(4);
        let b_primed = bsim.entities.iter().filter(|e| matches!(e.kind, EntityKind::PrimedTnt { .. })).count();
        assert_eq!(b_primed, 0, "Bedrock Edition must NOT Java-TNT-dupe!");

        // 3. Piston rules: leaves & budding_amethyst break when pushed; waterlogged stripped on move!
        let mut pr = Circuit::new("piston_edge_rules");
        for x in 0..=8 {
            pr.set(Pos::new(x, 0, 0), Block::solid());
            pr.set(Pos::new(x, 0, 2), Block::solid());
            pr.set(Pos::new(x, 0, 4), Block::solid());
        }
        pr.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        pr.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
        pr.set(Pos::new(2, 1, 0), Block::custom("budding_amethyst", BTreeMap::new()));
        pr.add_input("P1", Pos::new(0, 1, 0), PortKind::Digital);
        pr.set(Pos::new(0, 1, 2), Block::Lever { attached: Dir::Down, powered: false });
        pr.set(Pos::new(1, 1, 2), Block::Piston { facing: Dir::East, sticky: false, extended: false });
        let mut wl_props = BTreeMap::new();
        wl_props.insert("waterlogged".into(), "true".into());
        pr.set(Pos::new(2, 1, 2), Block::custom("oak_stairs", wl_props));
        pr.add_input("P2", Pos::new(0, 1, 2), PortKind::Digital);
        let mut psim = Simulator::from_circuit(&pr);
        psim.set_input("P1", 1).unwrap();
        psim.set_input("P2", 1).unwrap();
        psim.step_ticks(6);
        assert!(psim.blocks.get(&Pos::new(3, 1, 0)).is_none(), "budding_amethyst must break when pushed by piston!");
        let moved_stairs = psim.blocks.get(&Pos::new(3, 1, 2));
        assert!(
            matches!(moved_stairs, Some(Block::Custom { id, props, .. }) if id == "oak_stairs" && props.get("waterlogged").map(String::as_str) == Some("false")),
            "Moving waterlogged stairs with piston must strip waterlogged=true -> false!"
        );

        // 4. Dispenser flint_and_steel Obsidian Nether Portal ignition + Lightning copper de-oxidation + NoteBlock mob heads!
        let mut disp_c = Circuit::new("portal_and_copper");
        for x in 1..=4 {
            disp_c.set(Pos::new(x, 0, 2), Block::Obsidian);
            disp_c.set(Pos::new(x, 4, 2), Block::Obsidian);
        }
        for y in 1..=3 {
            disp_c.set(Pos::new(1, y, 2), Block::Obsidian);
            disp_c.set(Pos::new(4, y, 2), Block::Obsidian);
        }
        disp_c.set(Pos::new(2, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        disp_c.set(Pos::new(2, 1, 1), Block::Dispenser { facing: Dir::South, payload: DispenserPayload::Items, items: 1, triggered: false });
        let mut fs_inv = Inventory::new(9);
        fs_inv.set_slot(0, Some(ItemStack::new("flint_and_steel", 1)));
        disp_c.set_inventory(Pos::new(2, 1, 1), fs_inv);
        disp_c.add_input("IGNITE", Pos::new(2, 1, 0), PortKind::Digital);
        disp_c.set(Pos::new(6, 1, 0), Block::custom("oxidized_copper", BTreeMap::new()));
        // Note block with skeleton_skull on top & blue_ice underneath (blue_ice -> harp, mob head -> skeleton!)
        disp_c.set(Pos::new(8, 0, 0), Block::solid_mat(Material::BlueIce));
        disp_c.set(Pos::new(8, 1, 0), Block::NoteBlock { note: 0, powered: false });
        disp_c.set(Pos::new(8, 2, 0), Block::custom("skeleton_skull", BTreeMap::new()));
        let mut dsim = Simulator::from_circuit(&disp_c);
        assert_eq!(note_block_instrument_v(&dsim.blocks, Pos::new(8, 1, 0), MinecraftVersion::Java1_21_4.rules()), "skeleton");
        dsim.blocks.remove(&Pos::new(8, 2, 0));
        assert_eq!(note_block_instrument_v(&dsim.blocks, Pos::new(8, 1, 0), MinecraftVersion::Java1_21_4.rules()), "harp");
        dsim.set_input("IGNITE", 1).unwrap();
        dsim.step_ticks(8);
        assert_eq!(dsim.blocks.get(&Pos::new(2, 1, 2)).map(|b| b.kind_name()), Some("nether_portal".to_string()), "Dispenser flint_and_steel must ignite Obsidian Nether Portal frame!");
        dsim.strike_lightning(Pos::new(6, 1, 0));
        assert_eq!(dsim.blocks.get(&Pos::new(6, 1, 0)).map(|b| b.kind_name()), Some("copper_block".to_string()), "Lightning must de-oxidize unwaxed copper!");

        // 5. All 6 new flagship templates simulate cleanly!
        for tname in [
            "flying_machine_2way",
            "java_tnt_duper",
            "chest_boat_4hopper_unloader",
            "villager_iron_farm",
            "piglin_bartering_farm",
            "portal_chunk_loader_rollercoaster",
        ] {
            let tpl = get_template(tname).unwrap();
            let mut ts = Simulator::from_circuit(&tpl);
            ts.step_ticks(20);
        }

        // 6. Timeline step_delta + keyframe event stripping (zero O(T^2) leak!) + bench RPC!
        let xor = get_template("xor_gate").unwrap();
        let mut tl = Timeline::new(xor, MinecraftVersion::Java1_21_4, 8);
        let (_ch0, _rm0) = tl.step_delta(16);
        assert!(tl.keyframes.get(&16).map(|kf| kf.events.is_empty()).unwrap_or(false), "Cached keyframes must clear event log to prevent O(T^2) leak!");
        let mut rpc = RpcState::new();
        let resp = rpc.handle_line(r#"{"id":1,"method":"bench","params":{"quick":true,"filter":"xor_verify"}}"#);
        assert_eq!(resp.get("ok").and_then(|v| v.as_bool()), Some(true));
        let metrics = resp.get("result").and_then(|r| r.get("metrics")).and_then(|m| m.as_arr()).unwrap();
        assert_eq!(metrics.len(), 1);
    }

    #[test]
    fn test_direct_flat16_and_dag_bit_exact_all_56_templates_and_versions() {
        use crate::compiler::{compile_direct_flat16, DirectFlat16State};
        use crate::library::{get_template, list_templates};
        use crate::verify::{verify_hazards, verify_hazards_count_only, verify_truth_table_ordered};
        use crate::versions::MinecraftVersion;

        let versions = [
            MinecraftVersion::Java1_21_4,
            MinecraftVersion::Java1_21Exp,
            MinecraftVersion::Java1_11,
            MinecraftVersion::Bedrock1_21,
        ];
        let mut flat16_checked = 0usize;
        let mut dag_eq_checked = 0usize;

        for (name, _) in list_templates() {
            let c = get_template(&name).unwrap();
            if c.inputs.is_empty() || c.outputs.is_empty() || c.inputs.len() > 4 {
                continue;
            }
            for &ver in &versions {
                let Some(prog) = compile_direct_flat16(&c, ver) else {
                    continue;
                };
                flat16_checked += 1;
                if prog.dag_valid && prog.dag_equal_delay {
                    dag_eq_checked += 1;
                }

                // Compare DirectFlat16 state transitions tick-by-tick against full voxel Simulator!
                let mut vsim = Simulator::from_circuit_version(&c, ver);
                vsim.run_until_settled(24);
                let mut f16 = DirectFlat16State::from_program(&prog);
                let mut fgt = 0u64;
                f16.run_until_settled(&prog, &mut fgt, 24);
                if f16.overflow || f16.burnout_detected || !f16.is_quiescent() || !vsim.is_quiescent() {
                    continue;
                }

                let n_in = c.inputs.len();
                let mut vecs = Vec::new();
                let patterns = 1usize << n_in;
                for pat in 0..patterns {
                    let mut in_map = std::collections::BTreeMap::new();
                    let mut v_copy = vsim.clone();
                    let mut f_copy = f16.clone();
                    let mut cgt = fgt;
                    for (ii, inp) in c.inputs.iter().enumerate() {
                        let val = if inp.kind == PortKind::Analog {
                            if ((pat >> ii) & 1) != 0 { 11 } else { 3 }
                        } else {
                            ((pat >> ii) & 1) as u8
                        };
                        in_map.insert(inp.name.clone(), val);
                        v_copy.set_input_idx(ii, val);
                        f_copy.set_input_idx(&prog, ii, val, cgt);
                    }
                    v_copy.run_until_settled(24);
                    f_copy.run_until_settled(&prog, &mut cgt, 24);
                    if !v_copy.is_quiescent() || !f_copy.is_quiescent() || f_copy.burnout_detected || f_copy.overflow {
                        continue;
                    }
                    let v_outs = v_copy.read_outputs();
                    for (oi, out) in c.outputs.iter().enumerate() {
                        let got = prog.read_output(&f_copy, oi);
                        let exp = v_outs.get(&out.name).copied().unwrap_or(0);
                        assert_eq!(
                            got, exp,
                            "DirectFlat16 mismatch on '{}' ({}) pat={:#b} out='{}': got {} vs voxel {}",
                            name, ver.as_str(), pat, out.name, got, exp
                        );
                    }
                    vecs.push(TestVector {
                        inputs: in_map,
                        expected: v_outs,
                    });
                }

                if !vecs.is_empty() {
                    // Compare full verify_truth_table_ordered (DirectFlat16/DAG fast-path, max_cex=0)
                    // against full voxel Simulator (max_cex=1 bypasses compiled fast-path)!
                    let fast_rep = verify_truth_table_ordered(&c, ver, &vecs, 24, 0, false, 0, false, None);
                    let voxel_rep = verify_truth_table_ordered(&c, ver, &vecs, 24, 1, false, 0, false, None);
                    assert_eq!(
                        (fast_rep.verified, fast_rep.passed, fast_rep.worst_latency_gt),
                        (voxel_rep.verified, voxel_rep.passed, voxel_rep.worst_latency_gt),
                        "DirectFlat16/DAG report mismatch vs voxel on '{}' ({})!",
                        name, ver.as_str()
                    );
                    assert!(
                        (fast_rep.avg_latency_gt - voxel_rep.avg_latency_gt).abs() < 1e-6,
                        "avg_latency_gt mismatch on '{}' ({}): fast={} vs voxel={}",
                        name, ver.as_str(), fast_rep.avg_latency_gt, voxel_rep.avg_latency_gt
                    );

                    // Also check verify_hazards_count_only == verify_hazards.hazard_count on circuit's own version!
                    if ver == c.version {
                        let hz_cnt = verify_hazards_count_only(&c, ver, 24, false);
                        let hz_full = verify_hazards(&c, 24, false);
                        assert_eq!(
                            hz_cnt, hz_full.hazard_count,
                            "verify_hazards_count_only mismatch on '{}' ({})!",
                            name, ver.as_str()
                        );
                    }
                }
            }
        }
        assert!(flat16_checked >= 40, "Expected >= 40 DirectFlat16 template-version compilations, got {}", flat16_checked);
        assert!(dag_eq_checked >= 15, "Expected >= 15 equal-delay DAG proofs, got {}", dag_eq_checked);
    }

    #[test]
    fn test_mbe_qc_tree_farm_and_slimestone_benchmarks() {
        use crate::library::get_template;
        use crate::timeline::{Timeline, TimelineAction};
        use crate::versions::MinecraftVersion;
        use crate::world_logic::WorldEnvironment;

        // =====================================================================
        // 1. EXACT MOJANG JAVA QC/BUD TESTS (RedstoneBlock-over-Stone BUD + Diode-into-Air QC!)
        // =====================================================================
        // 1a. RedstoneBlock at (0,3,0) over Stone(0,2,0) over Piston(0,1,0): MUST remain BUDded until updated!
        let mut bud_c = Circuit::new("bud_stone_test");
        bud_c.set(Pos::new(0, 0, 0), Block::solid());
        bud_c.set(Pos::new(0, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
        bud_c.set(Pos::new(0, 2, 0), Block::solid());
        let mut bsim = Simulator::from_circuit_version(&bud_c, MinecraftVersion::Java1_21_4);
        bsim.set_block_live(Pos::new(0, 3, 0), Block::RedstoneBlock);
        bsim.step_ticks(4);
        assert!(
            matches!(bsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Piston { extended: false, .. })),
            "RedstoneBlock at y+2 over Stone MUST leave Piston at y+0 BUDded (retracted) until updated!"
        );
        // Updating an adjacent block wakes the BUD piston -> extends!
        bsim.trigger_block_update(Pos::new(-1, 1, 0));
        bsim.step_ticks(4);
        assert!(
            matches!(bsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Piston { extended: true, .. })),
            "Neighbor update MUST wake BUDded QC Piston!"
        );
        // Removing RedstoneBlock at (0,3,0) leaves Piston BUD-latched extended!
        bsim.set_block_live(Pos::new(0, 3, 0), Block::Air);
        bsim.step_ticks(4);
        assert!(
            matches!(bsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Piston { extended: true, .. })),
            "Removing RedstoneBlock at y+2 over Stone MUST leave Piston BUD-latched extended!"
        );
        // Updating adjacent block retracts it!
        bsim.trigger_block_update(Pos::new(-1, 1, 0));
        bsim.step_ticks(4);
        assert!(
            matches!(bsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Piston { extended: false, .. })),
            "Neighbor update MUST retract BUD-latched Piston!"
        );

        // 1b. Repeater pointing into AIR at (1,2,0) directly above Dispenser(1,1,0) MUST trigger QC on Java, NOT on Bedrock!
        let mut qc_disp = Circuit::new("diode_air_qc");
        qc_disp.set(Pos::new(0, 1, 0), Block::solid());
        qc_disp.set(Pos::new(0, 2, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
        qc_disp.set(Pos::new(-1, 1, 0), Block::solid());
        qc_disp.set(Pos::new(-1, 2, 0), Block::Lever { attached: Dir::Down, powered: false });
        qc_disp.set(Pos::new(1, 1, 0), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 4, triggered: false });
        qc_disp.add_input("FIRE", Pos::new(-1, 2, 0), PortKind::Digital);
        let mut qd_je = Simulator::from_circuit_version(&qc_disp, MinecraftVersion::Java1_21_4);
        qd_je.set_input("FIRE", 1).unwrap();
        qd_je.step_ticks(10);
        assert!(
            qd_je.entities.iter().any(|e| matches!(e.kind, EntityKind::Arrow { .. })),
            "Java Repeater pointing into Air above Dispenser MUST fire Dispenser via Mojang Diode QC!"
        );
        let mut qd_be = Simulator::from_circuit_version(&qc_disp, MinecraftVersion::Bedrock1_21);
        qd_be.set_input("FIRE", 1).unwrap();
        qd_be.step_ticks(10);
        assert!(
            !qd_be.entities.iter().any(|e| matches!(e.kind, EntityKind::Arrow { .. })),
            "Bedrock MUST NOT trigger Dispenser via QC!"
        );

        // =====================================================================
        // 2. AUTHENTIC 2-WAY SLIMESTONE FLYING MACHINE WITH AUTO-BOUNCE RETURN!
        // =====================================================================
        let fm = get_template("flying_machine_2way").unwrap();
        let mut fsim = Simulator::from_circuit_version(&fm, MinecraftVersion::Java1_21_4);
        assert_eq!(fsim.read_output("WEST_DOCK"), Some(1));
        assert_eq!(fsim.read_output("EAST_DOCK"), Some(0));
        fsim.set_input("LAUNCH", 1).unwrap();
        let mut reached_east = false;
        let mut returned_west = false;
        for _ in 0..160 {
            fsim.step_tick();
            if fsim.read_output("EAST_DOCK") == Some(1) {
                reached_east = true;
            }
            if reached_east && fsim.read_output("WEST_DOCK") == Some(1) {
                returned_west = true;
                break;
            }
        }
        assert!(reached_east, "2-way flying machine MUST fly East and reach EAST_DOCK (10,3,1)!");
        assert!(returned_west, "2-way flying machine MUST auto-bounce off East Return Station and fly back to WEST_DOCK (2,2,1)!");

        // =====================================================================
        // 3. MOVABLE BLOCK ENTITIES (VANILLA JAVA vs CARPET MBE vs BEDROCK)!
        // =====================================================================
        let mbe = get_template("slimestone_mbe_flying_machine").unwrap();
        // 3a. Vanilla Java (override movable_block_entities = None):
        //     - Exact vanilla Slime rule: Slime slides past immovable TileEntities without sticking, leaving Chest/Furnace/Dispenser BEHIND!
        //     - And direct piston push into a Chest is blocked (`piston_blocked_count > 0`)!
        let mut mbe_vanilla = mbe.clone();
        mbe_vanilla.environment = Some(WorldEnvironment {
            movable_block_entities: None,
            ..WorldEnvironment::default()
        });
        let mut msim_je = Simulator::from_circuit_version(&mbe_vanilla, MinecraftVersion::Java1_21_4).with_events(true);
        msim_je.set_input("LAUNCH", 1).unwrap();
        msim_je.step_ticks(60);
        assert_eq!(msim_je.read_output("CHEST_ARRIVED_SS"), Some(0), "Vanilla Java MUST NOT move Chest!");
        assert_eq!(msim_je.read_output("FURNACE_ARRIVED"), Some(0), "Vanilla Java MUST NOT move Furnace!");
        assert!(
            matches!(msim_je.blocks.get(&Pos::new(4, 4, 1)), Some(Block::Container { kind: ContainerKind::Chest, .. })),
            "Vanilla Java Slime MUST slide past immovable Chest, leaving it behind at (4,4,1)!"
        );
        // Direct push of Chest on Vanilla Java MUST increment piston_blocked_count, while Carpet MBE & Bedrock move it!
        let chest_tpl = get_template("bedrock_movable_chest").unwrap();
        let mut cj_van = Simulator::from_circuit_version(&chest_tpl, MinecraftVersion::Java1_21_4).with_events(true);
        cj_van.set_input("PUSH", 1).unwrap();
        cj_van.step_ticks(8);
        assert!(cj_van.piston_blocked_count > 0, "Vanilla Java direct push into Chest MUST block!");
        let mut chest_carpet = chest_tpl.clone();
        chest_carpet.environment = Some(WorldEnvironment {
            movable_block_entities: Some(true),
            ..WorldEnvironment::default()
        });
        let mut cj_car = Simulator::from_circuit_version(&chest_carpet, MinecraftVersion::Java1_21_4);
        cj_car.set_input("PUSH", 1).unwrap();
        cj_car.step_ticks(8);
        assert_eq!(cj_car.read_output("CHEST_MOVED"), Some(1), "Java + Carpet MBE MUST push Chest!");

        // 3b. Java 1.21.4 + Carpet `movableBlockEntities=true` + Java QC:
        //     Flies East across 4 blocks, carries Chest (64 diamonds), preserves live Furnace smelt progress,
        //     AND QC-fires the Dispenser at destination!
        let mut msim_carpet = Simulator::from_circuit_version(&mbe, MinecraftVersion::Java1_21_4);
        // Let furnace ignite & build cook progress BEFORE launch!
        msim_carpet.step_ticks(20);
        assert!(
            msim_carpet.furnace_state.get(&Pos::new(4, 3, 2)).map(|&(b, c)| b > 0 && c > 0).unwrap_or(false),
            "Furnace should actively be smelting before flight!"
        );
        msim_carpet.set_input("LAUNCH", 1).unwrap();
        msim_carpet.step_ticks(90);
        assert_eq!(
            msim_carpet.read_output("CHEST_ARRIVED_SS"),
            Some(1),
            "Carpet MBE flying machine MUST carry Chest to (8,4,1) with Comparator SS=1!"
        );
        assert_eq!(
            msim_carpet.inventories.get(&Pos::new(8, 4, 1)).map(|i| i.count_item("diamond")),
            Some(64),
            "Moved Chest MUST preserve all 64 diamonds across multi-step B36 flight!"
        );
        assert_eq!(
            msim_carpet.read_output("FURNACE_ARRIVED"),
            Some(1),
            "Smelting Furnace MUST arrive at (8,3,2)!"
        );
        assert!(
            msim_carpet.furnace_state.get(&Pos::new(8, 3, 2)).map(|&(b, _)| b > 0).unwrap_or(false),
            "Moved Furnace MUST preserve active burn_time across flight!"
        );
        assert!(
            msim_carpet.entities.iter().any(|e| matches!(e.kind, EntityKind::Arrow { .. })),
            "Moved Dispenser arriving under QC Repeater MUST fire Arrow via Java QC!"
        );

        // =====================================================================
        // 4. COMPLEX QC DUSTLESS TREE FARM (UTF: QC BONEMEAL + LOG DETECTOR + 4-HIGH QC PISTON WALL + LEAF CRUSHER)!
        // =====================================================================
        let tf = get_template("qc_tree_farm_utf").unwrap();
        let mut tsim = Simulator::from_circuit_version(&tf, MinecraftVersion::Java1_21_4);
        // Pulse BONEMEAL twice via QC Dispenser (stage 0 -> 1 -> full 4-log oak tree + leaf canopy)!
        tsim.set_input("BONEMEAL", 1).unwrap();
        tsim.step_ticks(8);
        tsim.set_input("BONEMEAL", 0).unwrap();
        tsim.step_ticks(8);
        tsim.set_input("BONEMEAL", 1).unwrap();
        tsim.step_ticks(8);
        tsim.set_input("BONEMEAL", 0).unwrap();
        tsim.step_ticks(40);
        assert_eq!(
            tsim.read_output("LOG_BASE_HARVESTED"),
            Some(1),
            "4-High QC Piston Wall MUST detect grown Oak trunk and push base OakLog to (5,1,3)!"
        );
        assert_eq!(
            tsim.read_output("LOG_TOP_HARVESTED"),
            Some(1),
            "4-High QC Piston Wall MUST push top OakLog to (5,4,3)!"
        );
        assert!(
            matches!(tsim.blocks.get(&Pos::new(5, 1, 3)), Some(Block::Solid { material: Material::OakLog })),
            "Harvested block at (5,1,3) MUST be OakLog!"
        );
        assert!(
            matches!(tsim.blocks.get(&Pos::new(5, 4, 3)), Some(Block::Solid { material: Material::OakLog })),
            "Harvested block at (5,4,3) MUST be OakLog!"
        );

        // =====================================================================
        // 5. INTERLEAVED SLIME + HONEY DUAL-LANE + GLAZED TERRACOTTA + HONEY RIDER!
        // =====================================================================
        let sq = get_template("slimestone_interleaved_quarry").unwrap();
        let mut qsim = Simulator::from_circuit_version(&sq, MinecraftVersion::Java1_21_4);
        qsim.set_input("LAUNCH_SLIME", 1).unwrap();
        qsim.step_ticks(75);
        assert_eq!(
            qsim.read_output("SLIME_EAST"),
            Some(1),
            "Slime flying machine lane (z=1) MUST reach East stop (10,3,1)!"
        );
        assert_eq!(
            qsim.read_output("HONEY_STAYED_UNGLUED"),
            Some(1),
            "Adjacent Honey lane (z=2) MUST NOT stick to Slime lane (z=1)!"
        );
        // Now push Honey lane (z=2) and verify Glazed Terracotta (z=3) stays unglued & Villager rides Honey!
        let vil_x0 = qsim.entities[0].pos[0];
        qsim.set_input("PUSH_HONEY", 1).unwrap();
        qsim.step_ticks(10);
        assert_eq!(
            qsim.read_output("GLAZED_STAYED"),
            Some(1),
            "Glazed Terracotta (z=3) MUST NOT stick to moving Honey (z=2)!"
        );
        assert!(
            qsim.entities[0].pos[0] > vil_x0 + 0.7,
            "Villager standing on moving Honey block MUST ride horizontally (x0={:.2}, x1={:.2})!",
            vil_x0,
            qsim.entities[0].pos[0]
        );

        // =====================================================================
        // 6. 0-TICK RAIL UPDATE-ORDER GENERATOR + LIVE SUB-TICK STEPPING!
        // =====================================================================
        let zt = get_template("zero_tick_update_order").unwrap();
        // 6a. Triggering LEFT_A (rail wave 1->6) MUST 0-tick spit ALL 3 sticky pistons (Y1=Y2=Y3=1)!
        let mut z_left = Simulator::from_circuit_version(&zt, MinecraftVersion::Java1_21_4);
        z_left.set_input("LEFT_A", 1).unwrap();
        z_left.step_ticks(20);
        assert_eq!(z_left.read_output("Y1"), Some(1), "LEFT_A rail update order MUST 0-tick spit Y1!");
        assert_eq!(z_left.read_output("Y2"), Some(1), "LEFT_A rail update order MUST 0-tick spit Y2!");
        assert_eq!(z_left.read_output("Y3"), Some(1), "LEFT_A rail update order MUST 0-tick spit Y3!");

        // 6b. Triggering RIGHT_B (rail wave 6->1) MUST NOT 0-tick spit (Piston(6) blocks Piston(1), 4-GT pulls back -> Y1=Y2=Y3=0)!
        let mut z_right = Simulator::from_circuit_version(&zt, MinecraftVersion::Java1_21_4);
        z_right.set_input("RIGHT_B", 1).unwrap();
        z_right.step_ticks(20);
        assert_eq!(z_right.read_output("Y1"), Some(0), "RIGHT_B reverse rail wave MUST NOT 0-tick spit Y1!");
        assert_eq!(z_right.read_output("Y2"), Some(0), "RIGHT_B reverse rail wave MUST NOT 0-tick spit Y2!");
        assert_eq!(z_right.read_output("Y3"), Some(0), "RIGHT_B reverse rail wave MUST NOT 0-tick spit Y3!");

        // 6c. Live sub-tick stepping (`timeline_step_subtick`) exposes individual TileTicks & BlockEvents mid-GT!
        let mut tl_sub = Timeline::new(zt.clone(), MinecraftVersion::Java1_21_4, 16);
        tl_sub.edit_at(0, TimelineAction::SetInput { port: "LEFT_A".into(), value: 1 });
        // Step sub-tick by sub-tick up through GT 10 and verify we observe Phase 1 TileTicks AND Phase 2 BlockEvents!
        let mut saw_tile = false;
        let mut saw_be = false;
        let mut saw_p1_before_p6 = false;
        let mut be_order: Vec<Pos> = Vec::new();
        for _ in 0..200 {
            let out = tl_sub.step_subtick();
            if out.phase == 1 {
                saw_tile = true;
            }
            if out.phase == 2 {
                saw_be = true;
                if let Some(p) = out.pos {
                    be_order.push(p);
                }
            }
            if tl_sub.current_gt >= 10 && out.finished_gt {
                break;
            }
        }
        assert!(saw_tile && saw_be, "step_subtick MUST expose both Phase 1 TileTicks and Phase 2 BlockEvents!");
        if let (Some(i2), Some(i5)) = (
            be_order.iter().position(|&p| p == Pos::new(2, 1, 4)),
            be_order.iter().position(|&p| p == Pos::new(5, 3, 4)),
        ) {
            saw_p1_before_p6 = i2 < i5;
        }
        assert!(saw_p1_before_p6, "LEFT_A MUST execute StickyPiston(2,1,4) BEFORE Cutoff Piston(5,3,4) in Phase 2 BlockEvents: {:?}", be_order);

        // 6d. 1-Click Sticky Piston Block-Spitter TFF spits on SINGLE Lever flip (no manual toggle-off needed)!
        let tff = get_template("sticky_piston_tff").unwrap();
        let mut tff_je = Simulator::from_circuit_version(&tff, MinecraftVersion::Java1_21_4);
        tff_je.set_input("PULSE", 1).unwrap();
        tff_je.step_ticks(12);
        assert_eq!(tff_je.read_output("Q"), Some(1), "1-click Lever flip MUST spit RedstoneBlock on Java!");
        let mut tff_be = Simulator::from_circuit_version(&tff, MinecraftVersion::Bedrock1_21);
        tff_be.set_input("PULSE", 1).unwrap();
        tff_be.step_ticks(12);
        assert_eq!(tff_be.read_output("Q"), Some(0), "1-click Lever flip MUST NOT spit RedstoneBlock on Bedrock!");

        // =====================================================================
        // 7. WAVE 2 REGRESSIONS: SHULKER CONTENT PRESERVATION, WORLD_SEED RNG,
        //    TIMELINE MID-SUBTICK SEEK, DPE, 0-GT INSTANT WIRE & FEED TAPE!
        // =====================================================================
        // 7a. Piston-breaking a filled Shulker Box preserves all items through Hopper -> Dispenser!
        {
            use crate::storage::{Inventory, ItemStack};
            let mut sh = Circuit::new("shulker_roundtrip");
            for x in 0..=3 {
                sh.set(Pos::new(x, 0, 0), Block::solid());
            }
            // Leave (4, 0, 0) as Air so Dispenser(3, 0, 0, East) can place the Shulker Box there!
            sh.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            sh.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
            sh.set(Pos::new(2, 1, 0), Block::Container { kind: ContainerKind::ShulkerBox, signal: 15, items: 64 });
            let mut sinv = Inventory::shulker();
            sinv.set_slot(0, Some(ItemStack::new("diamond", 64)));
            sh.set_inventory(Pos::new(2, 1, 0), sinv);
            sh.set(Pos::new(2, 0, 0), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
            sh.set_inventory(Pos::new(2, 0, 0), Inventory::new(5));
            sh.set(Pos::new(3, 0, 0), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 0, triggered: false });
            sh.set_inventory(Pos::new(3, 0, 0), Inventory::new(9));
            sh.set(Pos::new(3, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            sh.add_input("BREAK", Pos::new(0, 1, 0), PortKind::Digital);
            sh.add_input("PLACE", Pos::new(3, 1, 0), PortKind::Digital);
            let mut ssim = Simulator::from_circuit(&sh);
            ssim.set_input("BREAK", 1).unwrap();
            ssim.step_ticks(20);
            ssim.set_input("PLACE", 1).unwrap();
            ssim.step_ticks(12);
            let restored_diamonds = ssim.inventories.get(&Pos::new(4, 0, 0)).map(|i| i.count_item("diamond")).unwrap_or(0);
            assert_eq!(restored_diamonds, 64, "Shulker Box broken by piston -> Hopper -> Dispenser MUST preserve all 64 diamonds!");
        }

        // 7b. Deterministic world_seed RNG controls Dispenser multi-slot selection & Timeline rewind!
        {
            use crate::storage::{Inventory, ItemStack};
            let mut rng_c = Circuit::new("dispenser_rng");
            rng_c.set(Pos::new(0, 0, 0), Block::solid());
            rng_c.set(Pos::new(1, 0, 0), Block::solid());
            rng_c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            rng_c.set(Pos::new(1, 1, 0), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 2, triggered: false });
            let mut dinv = Inventory::new(9);
            dinv.set_slot(0, Some(ItemStack::new("diamond", 1)));
            dinv.set_slot(1, Some(ItemStack::new("emerald", 1)));
            rng_c.set_inventory(Pos::new(1, 1, 0), dinv);
            rng_c.add_input("FIRE", Pos::new(0, 1, 0), PortKind::Digital);
            let mut seen_diamond = false;
            let mut seen_emerald = false;
            for seed in 1u64..=32 {
                let mut r1 = Simulator::from_circuit(&rng_c).with_world_seed(seed);
                r1.set_input("FIRE", 1).unwrap();
                r1.step_ticks(8);
                let mut r2 = Simulator::from_circuit(&rng_c).with_world_seed(seed);
                r2.set_input("FIRE", 1).unwrap();
                r2.step_ticks(8);
                let n1 = r1.entities.iter().find_map(|e| match &e.kind { EntityKind::Item { name, .. } => Some(name.clone()), _ => None });
                let n2 = r2.entities.iter().find_map(|e| match &e.kind { EntityKind::Item { name, .. } => Some(name.clone()), _ => None });
                assert_eq!(n1, n2, "Same world_seed MUST produce identical dispenser item!");
                if n1.as_deref() == Some("diamond") { seen_diamond = true; }
                if n1.as_deref() == Some("emerald") { seen_emerald = true; }
            }
            assert!(seen_diamond && seen_emerald, "Multi-slot Dispenser MUST pick uniformly across non-empty slots with world_seed!");
        }

        // 7c. Timeline::seek mid-subtick lands cleanly on target GT (no off-by-1!)
        {
            let mut tl_seek = Timeline::new(zt.clone(), MinecraftVersion::Java1_21_4, 16);
            tl_seek.edit_at(0, TimelineAction::SetInput { port: "LEFT_A".into(), value: 1 });
            tl_seek.step_subtick(); // Now paused mid-GT 1!
            tl_seek.seek(10);
            assert_eq!(tl_seek.current_gt, 10);
            assert_eq!(tl_seek.sim.subtick_stage, crate::sim::SubTickStage::Idle);
            assert_eq!(tl_seek.sim.read_output("Y1"), Some(1));
        }

        // 7d. 3 New Iconic Technical Templates: DPE, 0-GT Instant Wire & Piston Feed Tape!
        let dpe = get_template("double_piston_extender").unwrap();
        let mut dsim = Simulator::from_circuit_version(&dpe, MinecraftVersion::Java1_21_4);
        dsim.set_input("EXTEND", 1).unwrap();
        dsim.step_ticks(16);
        assert_eq!(dsim.read_output("EXTENDED"), Some(1), "DPE MUST extend RedstoneBlock 2 blocks East!");
        dsim.set_input("EXTEND", 0).unwrap();
        dsim.step_ticks(30);
        assert_eq!(dsim.read_output("HOME"), Some(1), "DPE MUST retrieve RedstoneBlock all the way back home!");
        assert_eq!(dsim.read_output("EXTENDED"), Some(0));

        let iw = get_template("instant_repeater_wire").unwrap();
        let mut isim = Simulator::from_circuit_version(&iw, MinecraftVersion::Java1_21_4);
        assert_eq!(isim.read_output("INSTANT_OUT"), Some(1));
        isim.set_input("TRIG", 0).unwrap();
        isim.step_ticks(1); // 1 SINGLE GAME TICK across 27 blocks & 3 pistons!
        assert_eq!(isim.read_output("INSTANT_OUT"), Some(0), "3-stage 0-GT Instant Wire MUST drop to 0 in 1 single GT via BED chain!");

        let ft = get_template("piston_feed_tape").unwrap();
        let mut fsim = Simulator::from_circuit_version(&ft, MinecraftVersion::Java1_21_4);
        assert_eq!(fsim.read_output("POS_NW"), Some(1));
        fsim.set_input("STEP", 1).unwrap();
        fsim.step_ticks(32);
        assert_eq!(fsim.read_output("POS_N"), Some(1), "Piston Feed Tape MUST rotate RedstoneBlock clockwise to POS_N!");
    }

    #[test]
    fn test_wave3b_giant_trees_leaf_decay_tnt_dupe_hitboxes_minecarts_and_decompile() {
        use crate::compiler::{
            compile_bit64_direct, compile_direct_flat16, compile_direct_flat64,
            BitJitState, DirectFlat16State, DirectFlat64State,
        };
        use crate::decompile::decompile_circuit;
        use crate::physics::try_grow_sapling;
        use crate::sim::SimEvent;
        use crate::storage::Inventory;
        use crate::versions::MinecraftVersion;
        use crate::world_logic::WorldEnvironment;
        use std::collections::BTreeMap;

        // 1. 2x2 Giant Trees (Dark Oak strictly requires 2x2; Spruce & Jungle grow 2x2 trunks) + Natural Leaf Decay!
        {
            // 1a. Single 1x1 Dark Oak sapling MUST stop at stage=1 and NEVER grow a tree
            let mut blocks = BTreeMap::new();
            blocks.insert(Pos::new(0, 0, 0), Block::solid_mat(Material::Dirt));
            blocks.insert(Pos::new(0, 1, 0), Block::custom("dark_oak_sapling", BTreeMap::new()));
            let mut ch = Vec::new();
            let mut rng = 42u64;
            let s1 = try_grow_sapling(&mut blocks, Pos::new(0, 1, 0), "dark_oak_sapling", &mut ch, &mut rng);
            assert!(s1.is_some(), "stage 0 -> 1 should succeed");
            let s2 = try_grow_sapling(&mut blocks, Pos::new(0, 1, 0), "dark_oak_sapling", &mut ch, &mut rng);
            assert!(s2.is_none(), "1x1 Dark Oak sapling MUST NOT grow without a 2x2 cluster!");

            // 1b. 2x2 Dark Oak cluster grows a 4-column dark_oak_log trunk + canopy!
            for &(dx, dz) in &[(0, 0), (1, 0), (0, 1), (1, 1)] {
                blocks.insert(Pos::new(dx, 0, dz), Block::solid_mat(Material::Dirt));
                let mut sp = BTreeMap::new();
                sp.insert("stage".into(), "1".into());
                blocks.insert(Pos::new(dx, 1, dz), Block::custom("dark_oak_sapling", sp));
            }
            let grew = try_grow_sapling(&mut blocks, Pos::new(1, 1, 1), "dark_oak_sapling", &mut ch, &mut rng);
            assert!(grew.as_deref().unwrap_or("").contains("2x2 giant dark_oak"));
            for &(dx, dz) in &[(0, 0), (1, 0), (0, 1), (1, 1)] {
                assert!(matches!(
                    blocks.get(&Pos::new(dx, 1, dz)),
                    Some(Block::Custom { id, .. }) if id == "dark_oak_log"
                ));
            }

            // 1c. 2x2 Giant Spruce grows tall (>= 13 blocks x 4 = 52 logs!)
            let mut sp_blocks = BTreeMap::new();
            for &(dx, dz) in &[(0, 0), (1, 0), (0, 1), (1, 1)] {
                sp_blocks.insert(Pos::new(dx, 0, dz), Block::solid_mat(Material::Dirt));
                let mut sp = BTreeMap::new();
                sp.insert("stage".into(), "1".into());
                sp_blocks.insert(Pos::new(dx, 1, dz), Block::custom("spruce_sapling", sp));
            }
            let sg = try_grow_sapling(&mut sp_blocks, Pos::new(0, 1, 0), "spruce_sapling", &mut ch, &mut rng);
            assert!(sg.as_deref().unwrap_or("").contains("2x2 giant spruce"));
            let spruce_logs = sp_blocks
                .values()
                .filter(|b| matches!(b, Block::Custom { id, .. } if id == "spruce_log"))
                .count();
            assert!(spruce_logs >= 52, "2x2 Giant Spruce must place >= 52 logs, got {}", spruce_logs);

            // 1d. Natural leaf decay: persistent="false" + distance=7 decays under random_tick_speed=4096,
            // while persistent="true" Leafstone NEVER decays!
            let mut lc = Circuit::new("leaf_decay_test");
            let mut env = WorldEnvironment::default();
            env.random_tick_speed = 4096;
            lc.environment = Some(env);
            let mut nat_props = BTreeMap::new();
            nat_props.insert("distance".into(), "7".into());
            nat_props.insert("persistent".into(), "false".into());
            let mut pers_props = BTreeMap::new();
            pers_props.insert("distance".into(), "7".into());
            pers_props.insert("persistent".into(), "true".into());
            lc.set(Pos::new(0, 2, 0), Block::custom("oak_leaves", nat_props));
            lc.set(Pos::new(2, 2, 0), Block::custom("oak_leaves", pers_props));
            let mut lsim = Simulator::from_circuit_version(&lc, MinecraftVersion::Java1_21_4);
            lsim.step_ticks(3);
            assert!(lsim.blocks.get(&Pos::new(0, 2, 0)).is_none(), "distance=7 non-persistent leaf MUST decay!");
            assert!(lsim.blocks.get(&Pos::new(2, 2, 0)).is_some(), "persistent=true Leafstone MUST NOT decay!");
        }

        // 2. Accurate Java Coral-Rail TNT Duper (Push AND Pull strokes + false-positive rejection!)
        {
            // 2a. Template `java_tnt_duper` dupes on BOTH push AND pull while keeping Minecart on moved rail!
            let mut td = get_template("java_tnt_duper").unwrap();
            let mut tsim = Simulator::from_circuit_version(&td, MinecraftVersion::Java1_21_4).with_events(true);
            tsim.set_input("PULSE", 1).unwrap();
            tsim.step_ticks(6);
            let dupes_after_push = tsim.events.iter().filter(|e| matches!(e, SimEvent::TntIgnited { .. })).count();
            assert_eq!(dupes_after_push, 1, "Push stroke MUST dupe 1 PrimedTnt!");
            tsim.set_input("PULSE", 0).unwrap();
            tsim.step_ticks(6);
            let dupes_after_pull = tsim.events.iter().filter(|e| matches!(e, SimEvent::TntIgnited { .. })).count();
            assert_eq!(dupes_after_pull, 2, "Pull stroke MUST also dupe 1 PrimedTnt (total=2)!");
            // Verify second push cycle ALSO works (Minecart moved cleanly with the Detector Rail!)
            tsim.set_input("PULSE", 1).unwrap();
            tsim.step_ticks(6);
            let dupes_cycle2 = tsim.events.iter().filter(|e| matches!(e, SimEvent::TntIgnited { .. })).count();
            assert_eq!(dupes_cycle2, 3, "2nd push stroke MUST still dupe because Minecart rode the rail!");

            // 2b. False-positive check: removing the dead coral fan MUST produce 0 dupes!
            td.blocks.retain(|_, b| !matches!(b, Block::Custom { id, .. } if id.contains("coral")));
            let mut no_coral_sim = Simulator::from_circuit_version(&td, MinecraftVersion::Java1_21_4).with_events(true);
            no_coral_sim.set_input("PULSE", 1).unwrap();
            no_coral_sim.step_ticks(8);
            let fp_dupes = no_coral_sim.events.iter().filter(|e| matches!(e, SimEvent::TntIgnited { .. })).count();
            assert_eq!(fp_dupes, 0, "Removing coral fan MUST reject TNT dupe false positive!");
        }

        // 3. Narrow Technical-MC Item Aligner Hitboxes (`collision_aabb_in`: open trapdoor, panes, chains, sea pickles, fences, double chest!)
        {
            let mut hb = BTreeMap::new();
            let mut td_props = BTreeMap::new();
            td_props.insert("open".into(), "true".into());
            td_props.insert("facing".into(), "east".into());
            let open_td = Block::custom("oak_trapdoor", td_props);
            assert!(!open_td.is_collidable(), "Open trapdoor stays non-collidable for falling sand / sunlight!");
            assert_eq!(open_td.collision_aabb(), Some(([0.0, 0.0, 0.0], [0.1875, 1.0, 1.0])));

            let pane = Block::custom("glass_pane", BTreeMap::new());
            assert_eq!(pane.collision_aabb(), Some(([0.4375, 0.0, 0.4375], [0.5625, 1.0, 0.5625])));

            let mut sp3 = BTreeMap::new();
            sp3.insert("pickles".into(), "3".into());
            let pickle = Block::custom("sea_pickle", sp3);
            assert_eq!(pickle.collision_aabb(), Some(([0.125, 0.0, 0.125], [0.875, 0.375, 0.875])));

            let fence = Block::custom("oak_fence", BTreeMap::new());
            assert_eq!(fence.collision_aabb(), Some(([0.375, 0.0, 0.375], [0.625, 1.5, 0.625])));

            // Double chest seamless join along +X!
            hb.insert(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            hb.insert(Pos::new(1, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            let aabb_l = hb[&Pos::new(0, 1, 0)].collision_aabb_in(&hb, Pos::new(0, 1, 0)).unwrap();
            let aabb_r = hb[&Pos::new(1, 1, 0)].collision_aabb_in(&hb, Pos::new(1, 1, 0)).unwrap();
            assert!((aabb_l.1[0] - 1.0).abs() < 1e-9 && aabb_r.0[0].abs() < 1e-9, "Double chest seam must be flush!");
        }

        // 4. Minecart Slopes (climbs past support block onto upper rail), 45-deg Curve & Latched Activator Rail!
        {
            // 4a. Ascending slope climb: flat PoweredRail(0,1,0) -> AscendingEast(1,1,0) + solid support(2,1,0) -> flat Rail(2,2,0)
            let mut mc = Circuit::new("minecart_slope_climb");
            for x in 0..=4 {
                mc.set(Pos::new(x, 0, 0), Block::solid());
            }
            mc.set(Pos::new(0, 0, 0), Block::RedstoneBlock);
            mc.set(Pos::new(1, 0, 0), Block::RedstoneBlock);
            mc.set(Pos::new(0, 1, 0), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: true });
            mc.set(Pos::new(1, 1, 0), Block::Rail { kind: RailKind::Powered, axis: RailAxis::AscendingEast, powered: true });
            mc.set(Pos::new(2, 1, 0), Block::solid()); // Support block under upper rail!
            mc.set(Pos::new(3, 1, 0), Block::solid());
            mc.set(Pos::new(4, 1, 0), Block::solid());
            mc.set(Pos::new(5, 1, 0), Block::solid());
            mc.set(Pos::new(2, 2, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            mc.set(Pos::new(3, 2, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            mc.set(Pos::new(4, 2, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            mc.set(Pos::new(5, 2, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            mc.entities.push(Entity {
                id: 1,
                pos: [0.5, 1.0625, 0.5],
                vel: [0.35, 0.0, 0.0],
                kind: EntityKind::Minecart { axis: RailAxis::EastWest, variant: MinecartKind::Normal, inventory: None, fuse: None },
                age: 0,
                on_ground: true,
                alive: true,
            });
            let mut msim = Simulator::from_circuit_version(&mc, MinecraftVersion::Java1_21_4);
            msim.step_ticks(8);
            let cart = &msim.entities[0];
            assert!(cart.pos[0] >= 2.0 && cart.pos[1] >= 2.0, "Minecart MUST climb ascending slope past support block onto y=2 rail, got {:?}", cart.pos);

            // 4b. Latched HopperMinecart Activator Rail: powered Activator disables suction even AFTER leaving the rail!
            let mut hm = Circuit::new("latched_activator_hopper_cart");
            for x in 0..=4 {
                hm.set(Pos::new(x, 0, 0), Block::solid());
            }
            hm.set(Pos::new(0, 0, 0), Block::RedstoneBlock);
            hm.set(Pos::new(0, 1, 0), Block::Rail { kind: RailKind::Activator, axis: RailAxis::EastWest, powered: true });
            hm.set(Pos::new(1, 1, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            hm.set(Pos::new(2, 1, 0), Block::Rail { kind: RailKind::Activator, axis: RailAxis::EastWest, powered: false });
            hm.set(Pos::new(3, 1, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            hm.entities.push(Entity {
                id: 1,
                pos: [0.3, 1.0625, 0.5],
                vel: [0.35, 0.0, 0.0],
                kind: EntityKind::Minecart { axis: RailAxis::EastWest, variant: MinecartKind::Hopper, inventory: Some(Inventory::new(5)), fuse: None },
                age: 0,
                on_ground: true,
                alive: true,
            });
            // Item 1 sits over normal rail (1,1,0) -> MUST NOT be sucked because HopperMinecart is latched disabled!
            hm.entities.push(Entity {
                id: 2,
                pos: [1.5, 1.25, 0.5],
                vel: [0.0, 0.0, 0.0],
                kind: EntityKind::Item { name: "iron_ingot".into(), count: 1 },
                age: 0,
                on_ground: true,
                alive: true,
            });
            // Item 2 sits over normal rail (3,1,0) AFTER unpowered Activator(2,1,0) -> MUST be sucked!
            hm.entities.push(Entity {
                id: 3,
                pos: [3.5, 1.25, 0.5],
                vel: [0.0, 0.0, 0.0],
                kind: EntityKind::Item { name: "gold_ingot".into(), count: 1 },
                age: 0,
                on_ground: true,
                alive: true,
            });
            let mut hsim = Simulator::from_circuit_version(&hm, MinecraftVersion::Java1_21_4);
            hsim.step_ticks(14);
            let item1_alive = hsim.entities.iter().any(|e| e.id == 2 && e.alive);
            let item2_alive = hsim.entities.iter().any(|e| e.id == 3 && e.alive);
            assert!(item1_alive, "Latched disabled HopperMinecart MUST NOT suck item at x=1 after leaving powered Activator Rail!");
            assert!(!item2_alive, "Re-enabled HopperMinecart MUST suck item at x=3 after crossing unpowered Activator Rail!");
        }

        // 5. `CT_BULB` in `compile_bit64_direct` + Zero-Overflow Bitmask Wheel (12 simultaneous repeaters on same GT!)
        {
            // 5a. Pure digital Lever -> CopperBulb compiles via zero-alloc `compile_bit64_direct` (`CT_BULB`)!
            let mut cb_dig = Circuit::new("digital_copper_bulb_direct");
            cb_dig.set(Pos::new(0, 0, 0), Block::solid());
            cb_dig.set(Pos::new(1, 0, 0), Block::solid());
            cb_dig.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            cb_dig.set(Pos::new(1, 1, 0), Block::CopperBulb { lit: false, powered: false });
            cb_dig.inputs.push(Port { name: "CLK".into(), pos: Pos::new(0, 1, 0), kind: PortKind::Digital, is_input: true });
            cb_dig.outputs.push(Port { name: "Q".into(), pos: Pos::new(1, 1, 0), kind: PortKind::Digital, is_input: false });
            let direct_cb = compile_bit64_direct(&cb_dig, MinecraftVersion::Java1_21_4)
                .expect("digital_copper_bulb_direct MUST compile via zero-alloc compile_bit64_direct (CT_BULB)!");
            let mut st = BitJitState::from_program(&direct_cb.prog);
            let mut vsim = Simulator::from_circuit_version(&cb_dig, MinecraftVersion::Java1_21_4);
            let mut gt = 0u64;
            for &(v, ticks) in &[(1u8, 4u64), (0, 4), (1, 4), (0, 4)] {
                st.set_node_input(&direct_cb.prog, direct_cb.input_nodes[0] as usize, v, gt);
                vsim.set_input("CLK", v).unwrap();
                for _ in 0..ticks {
                    gt += 1;
                    st.step_tick(&direct_cb.prog, gt);
                    vsim.step_tick();
                    assert_eq!(
                        direct_cb.read_output(&st, 0),
                        vsim.read_output("Q").unwrap(),
                        "CT_BULB direct BitJit64 must be 100% bit-exact vs Simulator at GT {}",
                        gt
                    );
                }
            }
            // 5b. Comparator-coupled `copper_bulb_tff` compiles via DirectFlat16 bitmask wheel!
            let cb_tff = get_template("copper_bulb_tff").unwrap();
            let cb_f16 = compile_direct_flat16(&cb_tff, MinecraftVersion::Java1_21_4)
                .expect("copper_bulb_tff MUST compile via DirectFlat16!");
            let mut cb_st = DirectFlat16State::from_program(&cb_f16);
            let mut cb_gt = 0u64;
            cb_st.set_input_idx(&cb_f16, 0, 1, cb_gt);
            cb_st.run_until_settled(&cb_f16, &mut cb_gt, 10);
            assert_eq!(cb_f16.read_output(&cb_st, 0), 1);

            // 12 parallel repeaters firing on the exact same GT -> ZERO overflow on DirectFlat16 & DirectFlat64!
            let mut wide = Circuit::new("wide_12_parallel_repeaters");
            for x in 0..=14 {
                for z in 0..=3 {
                    wide.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            wide.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            for x in 1..=12 {
                wide.set(Pos::new(x, 1, 0), Block::Dust { power: 0, dot: false });
                wide.set(Pos::new(x, 1, 1), Block::Repeater { facing: Dir::South, delay: 2, powered: false, locked: false });
            }
            wide.inputs.push(Port { name: "A".into(), pos: Pos::new(0, 1, 0), kind: PortKind::Digital, is_input: true });
            wide.outputs.push(Port { name: "Y".into(), pos: Pos::new(12, 1, 1), kind: PortKind::Digital, is_input: false });
            let f16p = compile_direct_flat16(&wide, MinecraftVersion::Java1_21_4).unwrap();
            let mut f16s = DirectFlat16State::from_program(&f16p);
            let mut gt16 = 0u64;
            f16s.set_input_idx(&f16p, 0, 1, gt16);
            f16s.run_until_settled(&f16p, &mut gt16, 10);
            assert!(!f16s.overflow && f16p.read_output(&f16s, 0) == 1);

            let f64p = compile_direct_flat64(&wide, MinecraftVersion::Java1_21_4).unwrap();
            let mut f64s = DirectFlat64State::from_program(&f64p);
            let mut gt64 = 0u64;
            f64s.set_input_idx(&f64p, 0, 1, gt64);
            f64s.run_until_settled(&f64p, &mut gt64, 10);
            assert!(!f64s.overflow && f64p.read_output(&f64s, 0) == 1);
        }

        // 6. Lossless `decompile.rs` `emit_dsl` + Sub-Tick / 0-Tick Timing Annotations!
        {
            let zt = get_template("zero_tick_update_order").unwrap();
            let rep = decompile_circuit(&zt, MinecraftVersion::Java1_21_4);
            assert!(rep.dsl.contains("b.version = \"java_1_21_4\""), "DSL must preserve circuit version!");
            assert!(rep.dsl.contains("\"rail\""), "DSL must preserve Rail blocks!");
            assert!(rep.dsl.contains("\"note_block\""), "DSL must preserve Note Blocks!");
            let joined_notes = rep.notes.join("\n");
            assert!(
                joined_notes.contains("0-tick") || joined_notes.contains("update-order"),
                "Decompiler must annotate 0-tick / update-order sensitivity, got: {}",
                joined_notes
            );

            let iw = get_template("instant_repeater_wire").unwrap();
            let iw_rep = decompile_circuit(&iw, MinecraftVersion::Java1_21_4);
            assert!(
                iw_rep.notes.iter().any(|n| n.contains("BED cascade")),
                "Decompiler must annotate same-GT Phase 2 BED cascade on instant_repeater_wire, got: {:?}",
                iw_rep.notes
            );

            let sf = get_template("auto_wool_farm").unwrap();
            let sf_rep = decompile_circuit(&sf, MinecraftVersion::Java1_21_4);
            assert!(sf_rep.dsl.contains("b.set_inventory("), "DSL must preserve inventories!");
            assert!(sf_rep.dsl.contains("b.mob(\"sheep\""), "DSL must preserve mob entities!");

            // Also verify lossless Chest Boat & Chest Minecart entity inventory + 4-decimal precision!
            let cb = get_template("chest_boat_4hopper_unloader").unwrap();
            let cb_rep = decompile_circuit(&cb, MinecraftVersion::Java1_21_4);
            assert!(cb_rep.dsl.contains("chest=True") && cb_rep.dsl.contains("diamond"), "DSL must preserve Chest Boat inventory!");
            let mu = get_template("minecart_unloader_station").unwrap();
            let mu_rep = decompile_circuit(&mu, MinecraftVersion::Java1_21_4);
            assert!(mu_rep.dsl.contains("2.0625") && mu_rep.dsl.contains("iron_ingot"), "DSL must preserve 4-decimal rail Y & Chest Minecart inventory!");
        }
    }

    #[test]
    fn test_wave5_technical_mc_edge_cases_and_jeb_door() {
        use std::collections::BTreeMap;
        use crate::storage::Inventory;
        use crate::versions::MinecraftVersion;

        // 1. Chest Lid Obstruction (`ChestBlock.isChestBlockedAt`) across Hopper, Dropper, Hopper Minecart & Comparator!
        {
            let mut c = Circuit::new("chest_lid_obstruction");
            for x in 0..=4 {
                for z in 0..=2 {
                    c.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            // Chest at (1,2,1) holding 64 diamonds, blocked by Solid Stone at (1,3,1)!
            c.set(Pos::new(1, 2, 1), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            let mut chest_inv = Inventory::new(27);
            chest_inv.insert_many("diamond", 64, 64);
            c.set_inventory(Pos::new(1, 2, 1), chest_inv);
            c.set(Pos::new(1, 3, 1), Block::solid()); // Blocks Chest lid!
            c.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            c.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
            c.set(Pos::new(2, 1, 1), Block::solid());
            c.set(Pos::new(2, 2, 1), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
            // Dropper at (0,2,1) facing East into blocked Chest -> must SPIT item instead of inserting!
            c.set(Pos::new(0, 1, 1), Block::solid());
            c.set(Pos::new(0, 2, 1), Block::Dropper { facing: Dir::East, items: 0, triggered: false });
            let mut dinv = Inventory::new(9);
            dinv.insert_many("emerald", 1, 64);
            c.set_inventory(Pos::new(0, 2, 1), dinv);
            c.set(Pos::new(0, 3, 1), Block::Lever { attached: Dir::Down, powered: false });
            c.add_input("DROP", Pos::new(0, 3, 1), PortKind::Digital);
            c.add_output("CMP", Pos::new(2, 2, 1), PortKind::Analog);

            // Since 1.9 hoppers and droppers ignore the cover; only the comparator still reads 0.
            let mut modern = Simulator::from_circuit_version(&c, MinecraftVersion::Java1_21_4);
            modern.set_input("DROP", 1).unwrap();
            modern.step_ticks(20);
            assert_eq!(modern.read_output("CMP").unwrap(), 0, "a covered chest reads as empty");
            assert!(modern.inventories[&Pos::new(1, 1, 1)].total_items() > 0, "a hopper drains a covered chest");
            assert_eq!(modern.inventories[&Pos::new(1, 2, 1)].count_item("emerald"), 1, "a dropper fills a covered chest");

            let mut sim = Simulator::from_circuit_version(&c, MinecraftVersion::Java1_8);
            sim.set_input("DROP", 1).unwrap();
            sim.step_ticks(20);
            assert_eq!(sim.read_output("CMP").unwrap(), 0, "Blocked Chest Comparator MUST output 0!");
            assert_eq!(sim.inventories.get(&Pos::new(1, 1, 1)).map(|i| i.total_items()).unwrap_or(0), 0, "Hopper MUST NOT pull from lid-blocked Chest!");
            assert_eq!(sim.inventories.get(&Pos::new(1, 2, 1)).map(|i| i.count_item("emerald")).unwrap_or(0), 0, "Dropper MUST NOT insert into lid-blocked Chest!");
            assert!(sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "emerald")), "Dropper facing blocked Chest must spit emerald as item entity!");

            // Swap (1,3,1) Stone -> Glass -> Chest unblocks immediately: Comparator reads >= 1 and Hopper drains!
            sim.set_block_live(Pos::new(1, 3, 1), Block::Glass);
            sim.step_ticks(20);
            assert!(sim.read_output("CMP").unwrap() >= 1, "Glass above Chest must NOT block Comparator!");
            assert!(sim.inventories.get(&Pos::new(1, 1, 1)).map(|i| i.total_items()).unwrap_or(0) >= 2, "Hopper must pull from Chest under Glass!");
        }

        // 2. Hopper Entity Suction: 8-GT Cooldown, No Teleport Through Chest, AND Zero Spurious Observer Pulse!
        {
            let mut c = Circuit::new("hopper_suction_and_observer");
            for x in 0..=4 {
                for z in 0..=2 {
                    c.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            // Hopper at (1,1,1) watched by Observer at (2,1,1) facing West -> Lamp at (3,1,1)
            c.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            c.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
            c.set(Pos::new(2, 1, 1), Block::Observer { facing: Dir::West, powered: false });
            c.set(Pos::new(3, 1, 1), Block::Lamp { lit: false });
            // Chest at (4,2,1) above Hopper at (4,1,1) with loose item on top of Chest -> Hopper MUST NOT teleport item through Chest!
            c.set(Pos::new(4, 1, 1), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            c.set_inventory(Pos::new(4, 1, 1), Inventory::new(5));
            c.set(Pos::new(4, 2, 1), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            c.set_inventory(Pos::new(4, 2, 1), Inventory::new(27));
            // Drop 2 separate item entities onto Hopper (1,1,1) and 1 item onto Chest (4,2,1)
            c.entities.push(Entity { id: 1, pos: [1.5, 2.05, 1.5], vel: [0.0, 0.0, 0.0], kind: EntityKind::Item { name: "diamond".into(), count: 1 }, age: 0, on_ground: true, alive: true });
            c.entities.push(Entity { id: 2, pos: [1.5, 2.05, 1.5], vel: [0.0, 0.0, 0.0], kind: EntityKind::Item { name: "emerald".into(), count: 1 }, age: 0, on_ground: true, alive: true });
            c.entities.push(Entity { id: 3, pos: [4.5, 3.05, 1.5], vel: [0.0, 0.0, 0.0], kind: EntityKind::Item { name: "gold_ingot".into(), count: 1 }, age: 0, on_ground: true, alive: true });

            let mut sim = Simulator::from_circuit_version(&c, MinecraftVersion::Java1_21_4);
            sim.step_ticks(2);
            // Only 1 stack picked up on tick 1 because Hopper enters 8-GT cooldown!
            assert_eq!(sim.inventories.get(&Pos::new(1, 1, 1)).map(|i| i.total_items()).unwrap_or(0), 1, "Hopper must obey 8-GT cooldown on entity suction!");
            // Observer watching Hopper must NEVER fire from inventory suction!
            let mut obs_ever_fired = false;
            for _ in 0..14 {
                sim.step_tick();
                if matches!(sim.blocks.get(&Pos::new(2, 1, 1)), Some(Block::Observer { powered: true, .. })) {
                    obs_ever_fired = true;
                }
            }
            assert!(!obs_ever_fired, "Hopper Phase-4 item suction must NEVER falsely pulse an Observer!");
            assert_eq!(sim.inventories.get(&Pos::new(1, 1, 1)).map(|i| i.total_items()).unwrap_or(0), 2, "Second item stack must be sucked after 8-GT cooldown expires!");
            assert_eq!(sim.inventories.get(&Pos::new(4, 1, 1)).map(|i| i.total_items()).unwrap_or(0), 0, "Hopper must NEVER teleport loose items through a Chest!");
        }

        // 3. Double Chest Comparator Partner Sync + Dyed `blue_shulker_box` Piston Drop + Nested Shulker Preservation!
        {
            let mut c = Circuit::new("double_chest_and_dyed_shulker");
            for x in 0..=6 {
                for z in 0..=3 {
                    c.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            // Double Chest at (1,1,1) & (1,1,2), Comparator reading partner (1,1,2) facing South -> (1,1,3)
            c.set(Pos::new(1, 1, 1), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            c.set(Pos::new(1, 1, 2), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            c.set(Pos::new(1, 1, 3), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
            // Hopper at (1,2,1) pushing into half A (1,1,1)
            c.set(Pos::new(1, 2, 1), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            let mut hinv = Inventory::new(5);
            hinv.insert_many("diamond", 16, 64);
            c.set_inventory(Pos::new(1, 2, 1), hinv);

            // Dyed `blue_shulker_box` at (4,1,1) holding 32 emeralds, broken by Piston at (3,1,1) facing East!
            c.set(Pos::new(3, 1, 1), Block::Piston { facing: Dir::East, sticky: false, extended: false });
            c.set(Pos::new(3, 2, 1), Block::Lever { attached: Dir::Down, powered: false });
            c.set(Pos::new(4, 1, 1), Block::custom("blue_shulker_box", BTreeMap::new()));
            let mut sinv = Inventory::shulker();
            sinv.insert_many("emerald", 32, 64);
            c.set_inventory(Pos::new(4, 1, 1), sinv);
            c.add_input("BREAK", Pos::new(3, 2, 1), PortKind::Digital);
            c.add_output("DC_CMP", Pos::new(1, 1, 3), PortKind::Analog);

            let mut sim = Simulator::from_circuit_version(&c, MinecraftVersion::Java1_21_4);
            sim.set_input("BREAK", 1).unwrap();
            sim.step_ticks(20);
            assert!(sim.read_output("DC_CMP").unwrap() >= 1, "Double Chest Comparator on partner half MUST update when half A receives items!");
            let dropped = sim.entities.iter().find(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "blue_shulker_box"));
            let ent = dropped.expect("Piston breaking dyed blue_shulker_box MUST drop blue_shulker_box item entity!");
            let saved_emeralds = sim.entity_meta.get(&ent.id).and_then(|m| m.shulker_contents.as_ref()).map(|inv| inv.count_item("emerald")).unwrap_or(0);
            assert_eq!(saved_emeralds, 32, "Dropped dyed blue_shulker_box MUST preserve all 32 emeralds!");
        }

        // 4. Extending Piston Back-Face Lever/Torch Survival + Downward Piston Top-Face Dust Survival!
        {
            let mut c = Circuit::new("piston_sturdy_back_and_down_top");
            for x in 0..=4 {
                for z in 0..=2 {
                    c.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            // Piston facing East at (1,1,1) with Lever on its BACK (West) face at (0,1,1)
            c.set(Pos::new(1, 1, 1), Block::Piston { facing: Dir::East, sticky: false, extended: false });
            c.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::East, powered: false });
            // Downward Piston at (3,2,1) with Dust on top at (3,3,1) powered by Lever at (4,3,1)
            c.set(Pos::new(3, 2, 1), Block::Piston { facing: Dir::Down, sticky: false, extended: false });
            c.set(Pos::new(3, 3, 1), Block::dust());
            c.set(Pos::new(4, 2, 1), Block::solid());
            c.set(Pos::new(4, 3, 1), Block::Lever { attached: Dir::Down, powered: false });
            c.add_input("L_BACK", Pos::new(0, 1, 1), PortKind::Digital);
            c.add_input("L_DOWN", Pos::new(4, 3, 1), PortKind::Digital);

            let mut sim = Simulator::from_circuit_version(&c, MinecraftVersion::Java1_21_4);
            sim.set_input("L_BACK", 1).unwrap();
            sim.set_input("L_DOWN", 1).unwrap();
            sim.step_ticks(6);
            assert!(matches!(sim.blocks.get(&Pos::new(0, 1, 1)), Some(Block::Lever { powered: true, .. })), "Lever attached to extended Piston's BACK face MUST survive!");
            assert!(matches!(sim.blocks.get(&Pos::new(1, 1, 1)), Some(Block::Piston { extended: true, .. })), "Back-lever Piston must extend!");
            assert!(matches!(sim.blocks.get(&Pos::new(3, 3, 1)), Some(Block::Dust { .. })), "Dust on top of extended DOWNWARD Piston MUST survive!");
            assert!(matches!(sim.blocks.get(&Pos::new(3, 2, 1)), Some(Block::Piston { extended: true, .. })), "Downward Piston must extend!");
        }

        // 5. Comparator Analog Fixes + Playing Jukebox Direct Power-15 + Scaffolding Overhang + Pre-1.14 Top Slab!
        {
            let mut cmd_p = BTreeMap::new();
            cmd_p.insert("success_count".into(), "9".into());
            assert_eq!(Block::custom("command_block", cmd_p).analog_output(), Some(9));
            assert_eq!(Block::custom("candle_cake", BTreeMap::new()).analog_output(), Some(14));
            assert_eq!(Block::custom("lectern", BTreeMap::new()).analog_output(), Some(0));
            assert_eq!(Block::custom("blast_furnace", BTreeMap::new()).analog_output(), Some(0));
            let mut juk_p = BTreeMap::new();
            juk_p.insert("has_record".into(), "true".into());
            juk_p.insert("record".into(), "minecraft:cat".into());
            assert_eq!(Block::custom("jukebox", juk_p.clone()).analog_output(), Some(2));

            // Pre-1.14 custom top slab must still support dust!
            let mut ts_p = BTreeMap::new();
            ts_p.insert("type".into(), "top".into());
            assert!(Block::custom("stone_slab", ts_p).has_sturdy_top_in(MinecraftVersion::Java1_8.rules()));

            // Playing Jukebox directly powers adjacent Redstone Dust = 15, AND Scaffolding pillar on overhang survives!
            let mut c = Circuit::new("jukebox_and_scaffolding_overhang");
            for x in 0..=4 {
                c.set(Pos::new(x, 0, 0), Block::solid());
            }
            c.set(Pos::new(0, 1, 0), Block::custom("jukebox", juk_p));
            c.set(Pos::new(1, 1, 0), Block::dust());
            // Scaffolding pillar at (3,1,0) [dist=0] -> overhang at (4,1,0) [dist=1] -> pillar above overhang at (4,2,0) [must stay dist=1, NOT collapse!]
            let mut s0 = BTreeMap::new(); s0.insert("distance".into(), "0".into());
            let mut s1 = BTreeMap::new(); s1.insert("distance".into(), "1".into());
            c.set(Pos::new(3, 1, 0), Block::custom("scaffolding", s0));
            c.set(Pos::new(4, 1, 0), Block::custom("scaffolding", s1.clone()));
            c.set(Pos::new(4, 2, 0), Block::custom("scaffolding", s1));
            c.blocks.remove(&Pos::new(4, 0, 0)); // Remove floor under (4,1,0) so it's a genuine overhang!
            let mut sim = Simulator::from_circuit_version(&c, MinecraftVersion::Java1_21_4);
            sim.set_block_live(Pos::new(4, 2, 1), Block::solid());
            sim.set_block_live(Pos::new(4, 2, 1), Block::Air);
            sim.step_ticks(6);
            assert!(matches!(sim.blocks.get(&Pos::new(1, 1, 0)), Some(Block::Dust { power: 15, .. })), "Playing Jukebox must power adjacent Dust to 15!");
            assert!(matches!(sim.blocks.get(&Pos::new(4, 2, 0)), Some(Block::Custom { id, .. }) if id == "scaffolding"), "Scaffolding column atop 1-block overhang must NOT collapse!");
        }

        // 6. Flush 2x2 Jeb Door Template (#64): Closes 100% flush with z=3 wall, then opens 100% clear!
        {
            let jeb = get_template("flush_2x2_jeb_door").unwrap();
            let mut sim = Simulator::from_circuit_version(&jeb, MinecraftVersion::Java1_21_4);
            assert_eq!(sim.read_output("DOOR_BL").unwrap(), 0, "Jeb door starts OPEN");
            assert_eq!(sim.read_output("DOOR_TR").unwrap(), 0, "Jeb door starts OPEN");
            sim.set_input("CLOSE", 1).unwrap();
            sim.step_ticks(16);
            for p in ["DOOR_BL", "DOOR_TL", "DOOR_BR", "DOOR_TR"] {
                assert_eq!(sim.read_output(p).unwrap(), 1, "Jeb door {} must close 100% flush at z=3!", p);
            }
            sim.set_input("CLOSE", 0).unwrap();
            sim.step_ticks(18);
            for p in ["DOOR_BL", "DOOR_TL", "DOOR_BR", "DOOR_TR"] {
                assert_eq!(sim.read_output(p).unwrap(), 0, "Jeb door {} must open 100% clear!", p);
            }
        }
    }

    #[test]
    fn test_wave6_parity_fast_grid_and_step_delta_all_64_templates() {
        use crate::compiler::verify_and_benchmark_jit;
        use crate::decompile::decompile_circuit;
        use crate::json::{circuit_from_json, circuit_to_json};
        use crate::library::{get_template, list_templates};
        use crate::sim::SimEvent;
        use crate::storage::{Inventory, ItemStack};
        use crate::timeline::{Timeline, TimelineAction};
        use crate::versions::MinecraftVersion;
        use std::collections::BTreeMap;

        // 1. ALL 85 templates: O(K) `Timeline::step_delta` matches full BTreeMap snapshot diff BIT-FOR-BIT
        //    across strides (1, 3, 7) + input toggles, AND `assert_fast_grid_in_sync()` passes after every stride!
        let all_templates = list_templates();
        assert_eq!(all_templates.len(), 109, "Expected 109 built-in templates");
        for (name, _) in &all_templates {
            let c = get_template(name).unwrap();
            let mut tl = Timeline::new(c.clone(), c.version, 8);
            tl.sim.assert_fast_grid_in_sync();
            let first_input = c.inputs.first().map(|p| p.name.clone());
            for (step_idx, &stride) in [1u64, 3, 7, 1, 5].iter().enumerate() {
                if let Some(ref in_name) = first_input {
                    if step_idx == 1 {
                        tl.edit_at(
                            tl.current_gt,
                            TimelineAction::SetInput {
                                port: in_name.clone(),
                                value: 1,
                            },
                        );
                        tl.sim.assert_fast_grid_in_sync();
                    } else if step_idx == 3 {
                        tl.edit_at(
                            tl.current_gt,
                            TimelineAction::SetInput {
                                port: in_name.clone(),
                                value: 0,
                            },
                        );
                        tl.sim.assert_fast_grid_in_sync();
                    }
                }
                let before_blocks = tl.sim.blocks.clone();
                let before_wl = tl.sim.waterlogged.clone();
                let (got_changed, got_removed) = tl.step_delta(stride);
                tl.sim.assert_fast_grid_in_sync();

                let mut exp_changed: Vec<(Pos, Block)> = Vec::new();
                let mut exp_removed: Vec<Pos> = Vec::new();
                for (&p, b) in &tl.sim.blocks {
                    let wl_diff = before_wl.contains(&p) != tl.sim.waterlogged.contains(&p);
                    if before_blocks.get(&p) != Some(b) || wl_diff {
                        exp_changed.push((p, b.clone()));
                    }
                }
                for &p in before_blocks.keys() {
                    if !tl.sim.blocks.contains_key(&p) {
                        exp_removed.push(p);
                    }
                }
                assert_eq!(
                    got_changed, exp_changed,
                    "step_delta changed mismatch on template '{}' step {} (gt={})",
                    name, step_idx, tl.current_gt
                );
                assert_eq!(
                    got_removed, exp_removed,
                    "step_delta removed mismatch on template '{}' step {} (gt={})",
                    name, step_idx, tl.current_gt
                );
            }
        }

        // 2. Dropper WorldlyContainer parity (Furnace top/side/bottom, BrewingStand, ChiseledBookshelf + Observer pulse)!
        {
            // 2a. Furnace: top Dropper -> slot 0; side Dropper accepts coal (slot 1) & rejects cobblestone; bottom Dropper rejects!
            let mut fc = Circuit::new("dropper_worldly_furnace");
            fc.set(Pos::new(2, 2, 2), Block::Container { kind: ContainerKind::Furnace, signal: 0, items: 0 });
            fc.set(Pos::new(2, 3, 2), Block::Dropper { facing: Dir::Down, items: 1, triggered: false });
            fc.set(Pos::new(1, 2, 2), Block::Dropper { facing: Dir::East, items: 1, triggered: false });
            fc.set(Pos::new(3, 2, 2), Block::Dropper { facing: Dir::West, items: 1, triggered: false });
            fc.set(Pos::new(2, 1, 2), Block::Dropper { facing: Dir::Up, items: 1, triggered: false });
            fc.set(Pos::new(2, 4, 2), Block::Lever { attached: Dir::Down, powered: false });
            fc.set(Pos::new(0, 2, 2), Block::Lever { attached: Dir::East, powered: false });
            fc.set(Pos::new(4, 2, 2), Block::Lever { attached: Dir::West, powered: false });
            fc.set(Pos::new(2, 0, 2), Block::Lever { attached: Dir::Up, powered: false });
            fc.add_input("TOP", Pos::new(2, 4, 2), PortKind::Digital);
            fc.add_input("SIDE_COAL", Pos::new(0, 2, 2), PortKind::Digital);
            fc.add_input("SIDE_ROCK", Pos::new(4, 2, 2), PortKind::Digital);
            fc.add_input("BOT", Pos::new(2, 0, 2), PortKind::Digital);
            let mut inv_top = Inventory::new(9);
            inv_top.set_slot(0, Some(ItemStack::new("raw_iron", 1)));
            fc.set_inventory(Pos::new(2, 3, 2), inv_top);
            let mut inv_coal = Inventory::new(9);
            inv_coal.set_slot(0, Some(ItemStack::new("coal", 1)));
            fc.set_inventory(Pos::new(1, 2, 2), inv_coal);
            let mut inv_rock = Inventory::new(9);
            inv_rock.set_slot(0, Some(ItemStack::new("cobblestone", 1)));
            fc.set_inventory(Pos::new(3, 2, 2), inv_rock);
            let mut inv_bot = Inventory::new(9);
            inv_bot.set_slot(0, Some(ItemStack::new("coal", 1)));
            fc.set_inventory(Pos::new(2, 1, 2), inv_bot);

            let mut sim = Simulator::from_circuit_version(&fc, MinecraftVersion::Java1_21_4);
            sim.set_input("TOP", 1).unwrap();
            sim.set_input("SIDE_COAL", 1).unwrap();
            sim.set_input("SIDE_ROCK", 1).unwrap();
            sim.set_input("BOT", 1).unwrap();
            sim.step_ticks(6);
            let finv = sim.inventories.get(&Pos::new(2, 2, 2)).expect("furnace inventory created");
            assert_eq!(finv.slots[0].as_ref().map(|s| s.item.as_str()), Some("raw_iron"), "Top dropper inserts smelt input into slot 0");
            // Coal immediately ignited furnace burn (so slot 1 consumed or coal present) -> furnace_state burn > 0!
            let (burn, _) = sim.furnace_state.get(&Pos::new(2, 2, 2)).copied().unwrap_or((0, 0));
            assert!(burn > 0 || finv.slots[1].as_ref().map(|s| s.item.as_str()) == Some("coal"), "Side dropper inserts coal fuel into slot 1");
            assert_eq!(sim.inventories.get(&Pos::new(3, 2, 2)).unwrap().total_items(), 1, "Side dropper MUST reject non-fuel cobblestone!");
            assert_eq!(sim.inventories.get(&Pos::new(2, 1, 2)).unwrap().total_items(), 1, "Bottom dropper MUST reject inserting into furnace bottom!");

            // 2b. ChiseledBookshelf: Dropper inserts book -> updates `slot_0_occupied` + pulses Observer!
            let mut bc = Circuit::new("dropper_chiseled_bookshelf");
            bc.set(Pos::new(1, 1, 1), Block::Dropper { facing: Dir::East, items: 1, triggered: false });
            bc.set(Pos::new(2, 1, 1), Block::custom("chiseled_bookshelf", BTreeMap::new()));
            bc.set(Pos::new(3, 1, 1), Block::Observer { facing: Dir::West, powered: false });
            bc.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::East, powered: false });
            bc.add_input("FIRE", Pos::new(0, 1, 1), PortKind::Digital);
            let mut d_inv = Inventory::new(9);
            d_inv.set_slot(0, Some(ItemStack::new("enchanted_book", 1)));
            bc.set_inventory(Pos::new(1, 1, 1), d_inv);
            let mut bsim = Simulator::from_circuit_version(&bc, MinecraftVersion::Java1_21_4).with_events(true);
            bsim.set_input("FIRE", 1).unwrap();
            bsim.step_ticks(8);
            if let Some(Block::Custom { props, .. }) = bsim.blocks.get(&Pos::new(2, 1, 1)) {
                assert_eq!(props.get("slot_0_occupied").map(String::as_str), Some("true"));
                assert_eq!(props.get("last_interacted_slot").map(String::as_str), Some("1"));
            } else {
                panic!("Expected chiseled_bookshelf at (2,1,1)");
            }
            assert!(
                bsim.events.iter().any(|e| matches!(e, SimEvent::ObserverPulse { pos, .. } if *pos == Pos::new(3, 1, 1))),
                "Observer watching Chiseled Bookshelf MUST pulse when Dropper inserts a book!"
            );
        }

        // 3. Dust Shape-Only Observer Detection (unpowered dust changes pointing shape -> Observer fires!)
        {
            let mut dc = Circuit::new("dust_shape_observer");
            for x in 0..=3 {
                dc.set(Pos::new(x, 0, 0), Block::solid());
            }
            dc.set(Pos::new(1, 1, 0), Block::dust());
            dc.set(Pos::new(1, 2, 0), Block::Observer { facing: Dir::Down, powered: false });
            let mut dsim = Simulator::from_circuit_version(&dc, MinecraftVersion::Java1_21_4).with_events(true);
            dsim.step_ticks(4);
            assert!(dsim.events.is_empty(), "No spurious pulse at startup");
            // Place an UNPOWERED Lever next to unpowered dust -> dust power stays 0, ONLY shape changes!
            dsim.set_block_live(Pos::new(2, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            dsim.step_ticks(4);
            assert!(
                dsim.events.iter().any(|e| matches!(e, SimEvent::ObserverPulse { pos, .. } if *pos == Pos::new(1, 2, 0))),
                "Observer watching unpowered Redstone Dust MUST pulse when dust shape redirects!"
            );
        }

        // 4. Normal Rail T-Junction Redstone Curve Switching + Observer Pulse!
        {
            let mut rc = Circuit::new("rail_t_junction");
            for x in 0..=3 {
                for z in 0..=3 {
                    rc.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            // Center T-junction at (1,1,1) with rails to North(1,1,0), East(2,1,1), South(1,1,2)
            rc.set(Pos::new(1, 1, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::NorthSouth, powered: false });
            rc.set(Pos::new(1, 1, 2), Block::Rail { kind: RailKind::Normal, axis: RailAxis::NorthSouth, powered: false });
            rc.set(Pos::new(2, 1, 1), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            rc.set(Pos::new(1, 1, 1), Block::Rail { kind: RailKind::Normal, axis: RailAxis::SouthEast, powered: false });
            rc.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
            rc.set(Pos::new(1, 2, 1), Block::Observer { facing: Dir::Down, powered: false });
            rc.add_input("SWITCH", Pos::new(0, 1, 1), PortKind::Digital);

            let mut rsim = Simulator::from_circuit_version(&rc, MinecraftVersion::Java1_21_4).with_events(true);
            assert!(matches!(rsim.blocks.get(&Pos::new(1, 1, 1)), Some(Block::Rail { axis: RailAxis::SouthEast, .. })));
            rsim.set_input("SWITCH", 1).unwrap();
            rsim.step_ticks(4);
            assert!(
                matches!(rsim.blocks.get(&Pos::new(1, 1, 1)), Some(Block::Rail { axis: RailAxis::NorthEast, powered: true, .. })),
                "Powered T-junction Normal rail MUST flip from SouthEast to NorthEast!"
            );
            assert!(
                rsim.events.iter().any(|e| matches!(e, SimEvent::ObserverPulse { pos, .. } if *pos == Pos::new(1, 2, 1))),
                "Observer watching T-junction rail MUST pulse when curve flips!"
            );
            rsim.set_input("SWITCH", 0).unwrap();
            rsim.step_ticks(4);
            assert!(matches!(rsim.blocks.get(&Pos::new(1, 1, 1)), Some(Block::Rail { axis: RailAxis::SouthEast, powered: false, .. })));
        }

        // 5. Java 1.21.2+ Orientation-Relative `experimental_wire_order` tracking!
        {
            let mut ec = Circuit::new("exp_wire_orient");
            for x in 0..=4 {
                ec.set(Pos::new(x, 0, 0), Block::solid());
            }
            ec.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            for x in 1..=3 {
                ec.set(Pos::new(x, 1, 0), Block::dust());
            }
            ec.add_input("IN", Pos::new(0, 1, 0), PortKind::Digital);
            let mut esim = Simulator::from_circuit_version(&ec, MinecraftVersion::Java1_21Exp);
            esim.set_input("IN", 1).unwrap();
            assert_eq!(esim.dust_graph.orient_at(Pos::new(2, 1, 0)), Some(Dir::East), "Eastward dust flow must record Dir::East arrival orientation!");
            esim.assert_fast_grid_in_sync();
        }

        // 6. Core Waterlogging (`Trapdoor`, `TopSlab`, `Rail`, `SculkSensor`, `Chest`): JSON + DSL + Dispenser bucket + Blast absorption + Fluid spread!
        {
            let mut wc = Circuit::new("core_waterlog_test");
            for x in 0..=4 {
                wc.set(Pos::new(x, 0, 0), Block::solid());
            }
            wc.set(Pos::new(1, 1, 0), Block::Trapdoor { open: false });
            wc.waterlog(Pos::new(1, 1, 0));
            wc.set(Pos::new(3, 1, 0), Block::TopSlab);
            wc.waterlog(Pos::new(3, 1, 0));

            // 6a. JSON + DSL round-trip preserves core `waterlogged`!
            let j = circuit_to_json(&wc);
            let rt = circuit_from_json(&j).unwrap();
            assert!(rt.waterlogged.contains(&Pos::new(1, 1, 0)));
            assert!(rt.waterlogged.contains(&Pos::new(3, 1, 0)));
            let dec = decompile_circuit(&wc, MinecraftVersion::Java1_21_4);
            assert!(dec.dsl.contains("b.waterlog(1, 1, 0)"), "DSL must emit b.waterlog() for core waterlogged blocks!");

            // 6b. Dispenser `water_bucket` waterlogs a core Trapdoor & empty `bucket` scoops it cleanly!
            let mut dc = Circuit::new("dispenser_core_waterlog");
            dc.set(Pos::new(0, 0, 0), Block::solid());
            dc.set(Pos::new(1, 0, 0), Block::solid());
            dc.set(Pos::new(2, 0, 0), Block::solid());
            dc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            dc.set(Pos::new(1, 1, 0), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 1, triggered: false });
            dc.set(Pos::new(2, 1, 0), Block::Trapdoor { open: false });
            dc.add_input("PULSE", Pos::new(0, 1, 0), PortKind::Digital);
            let mut dinv = Inventory::new(9);
            dinv.set_slot(0, Some(ItemStack::new("water_bucket", 1)));
            dc.set_inventory(Pos::new(1, 1, 0), dinv);
            let mut dsim = Simulator::from_circuit_version(&dc, MinecraftVersion::Java1_21_4);
            dsim.set_input("PULSE", 1).unwrap();
            dsim.step_ticks(6);
            assert!(dsim.waterlogged.contains(&Pos::new(2, 1, 0)), "Dispenser water_bucket MUST waterlog core Trapdoor!");
            assert_eq!(dsim.inventories.get(&Pos::new(1, 1, 0)).unwrap().slots[0].as_ref().unwrap().item, "bucket");
            // Toggle OFF then ON -> empty bucket scoops water back out!
            dsim.set_input("PULSE", 0).unwrap();
            dsim.step_ticks(2);
            dsim.set_input("PULSE", 1).unwrap();
            dsim.step_ticks(6);
            assert!(!dsim.waterlogged.contains(&Pos::new(2, 1, 0)), "Dispenser empty bucket MUST scoop water out of core Trapdoor!");
            assert_eq!(dsim.inventories.get(&Pos::new(1, 1, 0)).unwrap().slots[0].as_ref().unwrap().item, "water_bucket");

            // 6c. Waterlogged core Trapdoor absorbs TNT explosion blast (protects block right behind it)!
            let mut ex_c = Circuit::new("waterlog_blast_shield");
            ex_c.set(Pos::new(0, 1, 0), Block::Trapdoor { open: false });
            ex_c.waterlog(Pos::new(0, 1, 0));
            ex_c.set(Pos::new(1, 1, 0), Block::solid_mat(Material::OakPlanks));
            ex_c.entities.push(Entity {
                id: 1,
                pos: [0.5, 1.05, 0.5],
                vel: [0.0, 0.0, 0.0],
                kind: EntityKind::PrimedTnt { fuse: 2 },
                age: 0,
                on_ground: true,
                alive: true,
            });
            let mut ex_sim = Simulator::from_circuit_version(&ex_c, MinecraftVersion::Java1_21_4);
            ex_sim.step_ticks(5);
            assert!(ex_sim.blocks.contains_key(&Pos::new(1, 1, 0)), "Waterlogged core Trapdoor MUST absorb TNT explosion blast!");
        }

        // 7. Default Bedrock Edition RNG seed is non-zero (authentic random piston tie-breaking), Java is 0!
        {
            let xor = get_template("xor_gate").unwrap();
            let bsim = Simulator::from_circuit_version(&xor, MinecraftVersion::Bedrock1_21);
            let jsim = Simulator::from_circuit_version(&xor, MinecraftVersion::Java1_21_4);
            assert_ne!(bsim.bedrock_rng_state, 0, "Bedrock1_21 MUST default to non-zero bedrock_rng_state!");
            assert_eq!(jsim.bedrock_rng_state, 0, "Java1_21_4 MUST keep bedrock_rng_state == 0!");
        }

        // 8. Wave 6 Pure-Shift 16-GT BitJit64 unrolled active loop is 100% bit-exact vs Voxel Simulator!
        {
            let pipe = get_template("cpu_pipeline_32").unwrap();
            let jrep = verify_and_benchmark_jit(&pipe, MinecraftVersion::Java1_21, 100_000);
            assert!(jrep.compiled && jrep.bit_exact, "Pure-shift 16-GT BitJit64 MUST be bit-exact on cpu_pipeline_32!");
        }
    }

    #[test]
    fn test_wave7_parity_and_3_new_templates() {
        use crate::compiler::compile_direct_flat16;
        use crate::library::*;
        use crate::sim::Simulator;
        use crate::storage::{composter_fill_percent, Inventory, ItemStack};
        use crate::types::*;
        use crate::verify::{build_vectors_from_spec, verify_hazards, verify_hazards_count_only, verify_tileable, verify_truth_table_version};
        use crate::versions::MinecraftVersion;
        use std::collections::BTreeMap;

        // 1. Template #65: 3x3 Spiral Piston Door (Java closes 9/9 & opens 0/9; Bedrock fails center spit!)
        {
            let door = get_template("3x3_spiral_piston_door").unwrap();
            let mut jsim = Simulator::from_circuit_version(&door, MinecraftVersion::Java1_21_4);
            assert_eq!(jsim.read_output("CENTER"), Some(0), "3x3 door starts OPEN");
            jsim.set_input("CLOSE", 1).unwrap();
            jsim.step_ticks(30);
            for y in 4..=6 {
                for x in 3..=5 {
                    assert!(
                        !jsim.blocks.get(&Pos::new(x, y, 2)).map(Block::is_air).unwrap_or(true),
                        "3x3 spiral door CLOSED must fill ({}, {}, 2), found {:?}",
                        x, y, jsim.blocks.get(&Pos::new(x, y, 2))
                    );
                }
            }
            assert_eq!(jsim.read_output("CENTER"), Some(1));
            jsim.set_input("CLOSE", 0).unwrap();
            jsim.step_ticks(40);
            for y in 4..=6 {
                for x in 3..=5 {
                    assert!(
                        jsim.blocks.get(&Pos::new(x, y, 2)).map(Block::is_air).unwrap_or(true),
                        "3x3 spiral door OPEN must clear ({}, {}, 2), found {:?}",
                        x, y, jsim.blocks.get(&Pos::new(x, y, 2))
                    );
                }
            }
            assert_eq!(jsim.read_output("CENTER"), Some(0));

            let mut bsim = Simulator::from_circuit_version(&door, MinecraftVersion::Bedrock1_21).with_bedrock_seed(0);
            bsim.set_input("CLOSE", 1).unwrap();
            bsim.step_ticks(30);
            assert_eq!(
                bsim.read_output("CENTER"),
                Some(0),
                "Bedrock Edition lacks 1-tick sticky piston block spitting so center block must NOT stay in (4,5,2)!"
            );
        }

        // 2. Template #66: 1-Wide Tileable Auto Shulker Box Unloader (drains 4x diamond -> breaks box -> returns empty shulker -> 1-wide tileable!)
        {
            let unloader = get_template("shulker_box_unloader_1wide").unwrap();
            let tile_rep = verify_tileable(&unloader, (0, 0, 1), 20);
            assert!(tile_rep.tileable, "shulker_box_unloader_1wide MUST be formally 1-wide tileable: {:?}", tile_rep);

            let mut usim = Simulator::from_circuit_version(&unloader, MinecraftVersion::Java1_21_4);
            assert_eq!(usim.read_output("BOX_PRESENT"), Some(1));
            usim.set_input("RUN", 1).unwrap();
            usim.step_ticks(90);
            assert_eq!(
                usim.inventories.get(&Pos::new(4, 2, 1)).map(|i| i.count_item("diamond")),
                Some(4),
                "BULK_OUT Shulker Box must receive all 4 diamonds!"
            );
            assert_eq!(
                usim.inventories.get(&Pos::new(4, 2, 1)).map(|i| i.count_item("shulker_box")),
                Some(0),
                "Anti-nesting must block empty shulker_box from entering BULK_OUT!"
            );
            assert_eq!(
                usim.inventories.get(&Pos::new(4, 1, 1)).map(|i| i.count_item("shulker_box")),
                Some(1),
                "SHULKER_RETURN Barrel must receive the broken empty shulker_box!"
            );
            assert_eq!(usim.read_output("BOX_PRESENT"), Some(0), "Empty shulker box must be broken by top piston!");
        }

        // 3. Template #67: 3-Channel Calibrated Sculk Frequency Decoder (Java 1.20+ freqs 10/13/12, split power vs frequency, Carpet non-occlusion!)
        {
            let dec = get_template("calibrated_sculk_freq_decoder").unwrap();
            let mut ssim = Simulator::from_circuit_version(&dec, MinecraftVersion::Java1_21_4);
            ssim.set_input("CH_NOTE", 1).unwrap();
            ssim.step_ticks(12);
            assert_eq!(ssim.read_output("CH10_FREQ"), Some(10), "Note Block must trigger Ch10 with Comparator frequency=10 through Carpet!");
            assert_eq!(ssim.read_output("CH10_LAMP"), Some(1), "Ch10 sensor must emit direct redstone power!");
            assert_eq!(ssim.read_output("CH13_FREQ"), Some(0), "Ch13 must ignore freq 10!");
            assert_eq!(ssim.read_output("CH12_FREQ"), Some(0), "Ch12 must ignore freq 10!");
            if let Some(Block::SculkSensor { power, frequency, .. }) = ssim.blocks.get(&Pos::new(7, 1, 1)) {
                assert_eq!(*frequency, 10);
                assert_eq!(*power, 10, "Calibrated Sculk distance power at dist=6 (range=16) is 15 - floor(15*6/16) = 10!");
            } else {
                panic!("Expected SculkSensor at (7,1,1)");
            }

            ssim.set_input("CH_PLACE", 1).unwrap();
            ssim.step_ticks(12);
            assert_eq!(ssim.read_output("CH13_FREQ"), Some(13), "Block place must trigger Ch13 with freq=13!");
            if let Some(Block::SculkSensor { power, frequency, .. }) = ssim.blocks.get(&Pos::new(7, 1, 5)) {
                assert_eq!(*frequency, 13);
                assert_eq!(*power, 10, "Direct distance power (10 at dist=6) must differ from Comparator frequency (13)!");
            } else {
                panic!("Expected SculkSensor at (7,1,5)");
            }

            ssim.set_input("CH_BREAK", 0).unwrap();
            ssim.step_ticks(12);
            assert_eq!(ssim.read_output("CH12_FREQ"), Some(12), "Block destroy must trigger Ch12 with freq=12!");
        }

        // 4. Retracting-Piston 2-GT Immovability & Cooldown!
        {
            let mut pc = Circuit::new("retracting_piston_cooldown");
            for x in 0..=4 {
                pc.set(Pos::new(x, 0, 1), Block::solid());
            }
            pc.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: true });
            pc.set(Pos::new(1, 1, 1), Block::Piston { facing: Dir::East, sticky: false, extended: true });
            pc.set(Pos::new(2, 1, 1), Block::PistonHead { facing: Dir::East, sticky: false });
            // Side pusher trying to push Piston(1,1,1) South on the same tick it starts retracting!
            pc.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::South, sticky: false, extended: false });
            pc.set(Pos::new(1, 1, -1), Block::Lever { attached: Dir::Down, powered: false });
            pc.add_input("HOLD", Pos::new(0, 1, 1), PortKind::Digital);
            pc.add_input("PUSH", Pos::new(1, 1, -1), PortKind::Digital);

            let mut psim = Simulator::from_circuit_version(&pc, MinecraftVersion::Java1_21_4);
            psim.set_input("HOLD", 0).unwrap();
            psim.set_input("PUSH", 1).unwrap();
            psim.step_tick();
            assert!(
                matches!(psim.blocks.get(&Pos::new(1, 1, 1)), Some(Block::Piston { extended: false, .. })),
                "Retracting piston must remain immovable during its 2-GT retraction B36 window!"
            );
        }

        // 5. Lectern 2-GT Page-Turn Pulse (`turn_lectern_page`)!
        {
            let mut lc = Circuit::new("lectern_page_pulse");
            for x in 0..=3 {
                lc.set(Pos::new(x, 0, 0), Block::solid());
            }
            lc.set(Pos::new(1, 1, 0), Block::Container { kind: ContainerKind::Lectern, signal: 1, items: 0 });
            lc.set(Pos::new(2, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 1 });
            lc.set(Pos::new(1, 2, 0), Block::Lamp { lit: false });
            lc.add_output("PAGE_SS", Pos::new(2, 1, 0), PortKind::Analog);
            lc.add_output("PULSE_LAMP", Pos::new(1, 2, 0), PortKind::Digital);

            let mut lsim = Simulator::from_circuit_version(&lc, MinecraftVersion::Java1_21_4);
            assert_eq!(lsim.read_output("PULSE_LAMP"), Some(0));
            assert!(lsim.turn_lectern_page(Pos::new(1, 1, 0), 9));
            assert_eq!(lsim.read_output("PULSE_LAMP"), Some(1), "Turning lectern page must emit immediate 2-GT pulse!");
            lsim.step_ticks(2);
            assert_eq!(lsim.read_output("PAGE_SS"), Some(9), "Comparator must read updated lectern page signal=9!");
            lsim.step_ticks(6);
            assert_eq!(lsim.read_output("PULSE_LAMP"), Some(0), "Lectern 2-GT pulse must end and Lamp must turn OFF!");
        }

        // 6. Composter: Sugar Cane rejected, Level-0 100% guaranteed fill, Empty Hopper extracts bone_meal from Level-8!
        {
            assert_eq!(composter_fill_percent("sugar_cane"), None, "Sugar Cane MUST NOT be compostable!");
            let mut cc = Circuit::new("composter_exact");
            cc.set(Pos::new(1, 3, 1), Block::Hopper { facing: Dir::Down, items: 1, cooldown: 0, locked: false });
            let mut top_h = Inventory::new(5);
            top_h.set_slot(0, Some(ItemStack::new("wheat_seeds", 1)));
            cc.set_inventory(Pos::new(1, 3, 1), top_h);
            cc.set(Pos::new(1, 2, 1), Block::Container { kind: ContainerKind::Composter, signal: 0, items: 0 });
            let mut csim = Simulator::from_circuit_version(&cc, MinecraftVersion::Java1_21_4).with_world_seed(999);
            csim.step_ticks(2);
            assert!(
                matches!(csim.blocks.get(&Pos::new(1, 2, 1)), Some(Block::Container { kind: ContainerKind::Composter, signal: 1, .. })),
                "Empty Level-0 Composter MUST guarantee 100% fill even with 30% wheat_seeds!"
            );

            // Empty Hopper below Level-8 Composter extracts bone_meal cleanly without pre-existing Inventory entry!
            let mut ec = Circuit::new("composter_empty_hopper_extract");
            ec.set(Pos::new(1, 2, 1), Block::Container { kind: ContainerKind::Composter, signal: 8, items: 0 });
            ec.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            let mut esim = Simulator::from_circuit_version(&ec, MinecraftVersion::Java1_21_4);
            esim.step_ticks(2);
            assert_eq!(
                esim.inventories.get(&Pos::new(1, 1, 1)).map(|i| i.count_item("bone_meal")),
                Some(1),
                "Empty Hopper under Level-8 Composter must extract bone_meal!"
            );
        }

        // 7. Brewing Stand Bottle-Only Bottom Extraction + Jukebox Disc Automation + Stationary Flat Powered Rail + Waterlogged Pop + Decorated Pot Destroy!
        {
            // Brewing Stand bottom pull -> ONLY bottle slot 0, NEVER nether_wart (3) or blaze_powder (4)!
            let mut bc = Circuit::new("brewing_stand_bottle_only");
            bc.set(Pos::new(1, 2, 1), Block::custom("brewing_stand", BTreeMap::new()));
            let mut binv = Inventory::new(5);
            binv.set_slot(3, Some(ItemStack::new("nether_wart", 4)));
            binv.set_slot(4, Some(ItemStack::new("blaze_powder", 4)));
            bc.set_inventory(Pos::new(1, 2, 1), binv);
            bc.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            bc.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
            let mut bsim = Simulator::from_circuit_version(&bc, MinecraftVersion::Java1_21_4);
            bsim.step_ticks(10);
            assert_eq!(
                bsim.inventories.get(&Pos::new(1, 1, 1)).map(|i| i.total_items()),
                Some(0),
                "Hopper below Brewing Stand MUST NOT pull ingredient/blaze_powder slots 3..4!"
            );

            // Jukebox Hopper disc insert -> weak power 15!
            let mut jc = Circuit::new("jukebox_power");
            jc.set(Pos::new(1, 2, 1), Block::Hopper { facing: Dir::Down, items: 1, cooldown: 0, locked: false });
            let mut jh = Inventory::new(5);
            jh.set_slot(0, Some(ItemStack::new("music_disc_13", 1)));
            jc.set_inventory(Pos::new(1, 2, 1), jh);
            jc.set(Pos::new(1, 1, 1), Block::custom("jukebox", BTreeMap::new()));
            jc.set(Pos::new(2, 1, 1), Block::Lamp { lit: false });
            jc.add_output("PLAYING", Pos::new(2, 1, 1), PortKind::Digital);
            let mut jsim = Simulator::from_circuit_version(&jc, MinecraftVersion::Java1_21_4);
            jsim.step_ticks(4);
            assert_eq!(jsim.read_output("PLAYING"), Some(1), "Playing Jukebox must emit weak redstone power 15!");

            // Stationary Minecart on flat powered rail with NO bumper stays at rest!
            let mut mc = Circuit::new("flat_rail_no_bumper");
            for x in 0..=4 {
                mc.set(Pos::new(x, 0, 0), Block::solid());
                mc.set(Pos::new(x, 1, 0), Block::Rail { kind: RailKind::Powered, axis: RailAxis::EastWest, powered: true });
            }
            mc.set(Pos::new(2, 1, 1), Block::RedstoneBlock);
            mc.entities.push(Entity::new_minecart(1, [2.5, 1.0625, 0.5], [0.0, 0.0, 0.0], RailAxis::EastWest, MinecartKind::Normal));
            let mut msim = Simulator::from_circuit_version(&mc, MinecraftVersion::Java1_21_4);
            msim.step_ticks(10);
            assert!((msim.entities[0].pos[0] - 2.5).abs() < 1e-6, "Stationary minecart on flat powered rail with NO bumper must NOT self-launch!");

            // Decorated Pot pushed by Piston is DESTROYED (not pushed) & Waterlogged Rail pop leaves Water source!
            let mut dc = Circuit::new("pot_and_wl_pop");
            dc.set(Pos::new(0, 0, 0), Block::solid());
            dc.set(Pos::new(1, 0, 0), Block::solid());
            dc.set(Pos::new(2, 0, 0), Block::solid());
            dc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            dc.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
            dc.set(Pos::new(2, 1, 0), Block::custom("decorated_pot", BTreeMap::new()));
            dc.add_input("FIRE", Pos::new(0, 1, 0), PortKind::Digital);
            let mut dsim = Simulator::from_circuit_version(&dc, MinecraftVersion::Java1_21_4);
            dsim.set_input("FIRE", 1).unwrap();
            dsim.step_ticks(5);
            assert!(
                !matches!(dsim.blocks.get(&Pos::new(3, 1, 0)), Some(Block::Custom { id, .. }) if id == "decorated_pot"),
                "Piston pushing decorated_pot MUST destroy it rather than move it to (3,1,0)!"
            );

            let mut wlc = Circuit::new("wl_rail_pop");
            wlc.set(Pos::new(0, 0, 0), Block::solid());
            wlc.set(Pos::new(1, 0, 0), Block::solid());
            wlc.set(Pos::new(2, 0, 0), Block::solid());
            wlc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
            wlc.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: true, extended: true });
            wlc.set(Pos::new(2, 1, 0), Block::PistonHead { facing: Dir::East, sticky: true });
            wlc.set(Pos::new(3, 1, 0), Block::solid());
            wlc.set(Pos::new(3, 2, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            wlc.waterlog(Pos::new(3, 2, 0));
            wlc.add_input("HOLD", Pos::new(0, 1, 0), PortKind::Digital);
            let mut wlsim = Simulator::from_circuit_version(&wlc, MinecraftVersion::Java1_21_4);
            wlsim.set_input("HOLD", 0).unwrap();
            wlsim.step_ticks(3);
            assert!(
                matches!(wlsim.blocks.get(&Pos::new(3, 2, 0)), Some(Block::Fluid { kind: FluidKind::Water, level: 0 })),
                "Popping a waterlogged Rail must leave a Water source block behind, got {:?}",
                wlsim.blocks.get(&Pos::new(3, 2, 0))
            );
        }

        // 8. Wave 7 Multi-Timestamp Timed DAG (`eval_dag_timed_verify_x16` & `eval_dag_timed_hazards_x16`) Bit-Exactness!
        {
            let sub = get_template("analog_subtractor").unwrap();
            let prog = compile_direct_flat16(&sub, MinecraftVersion::Java1_21_4).expect("analog_subtractor compiles to DirectFlat16");
            assert!(prog.dag_timed_valid && !prog.dag_equal_delay, "analog_subtractor MUST use Wave 7 multi-timestamp timed DAG!");
            let avecs = build_vectors_from_spec(&sub, "Y = sub(A, B)", None).unwrap();
            let fast = verify_truth_table_version(&sub, MinecraftVersion::Java1_21_4, &avecs, 16, 0, false, 0);
            let voxel = verify_truth_table_version(&sub, MinecraftVersion::Java1_21_4, &avecs, 16, 1, false, 0);
            assert!(fast.verified && voxel.verified);
            assert_eq!(fast.passed, voxel.passed);
            assert_eq!(fast.worst_latency_gt, voxel.worst_latency_gt, "Timed DAG worst_latency_gt must match Voxel Simulator!");
            assert!((fast.avg_latency_gt - voxel.avg_latency_gt).abs() < 1e-6, "Timed DAG avg_latency_gt ({}) must match Voxel ({})!", fast.avg_latency_gt, voxel.avg_latency_gt);

            let mut timed_dag_checked = 0usize;
            let mut saw_nonzero_glitch = false;
            for (tname, _) in list_templates() {
                let c = get_template(tname).unwrap();
                if c.inputs.is_empty() || c.inputs.len() > 4 || c.outputs.is_empty() {
                    continue;
                }
                if let Some(cprog) = compile_direct_flat16(&c, c.version) {
                    if cprog.dag_timed_valid || cprog.dag_equal_delay {
                        timed_dag_checked += 1;
                        let hz_fast = verify_hazards_count_only(&c, c.version, 24, false);
                        let hz_full = verify_hazards(&c, 24, false).hazard_count;
                        assert_eq!(
                            hz_fast, hz_full,
                            "Timed DAG 16-lane hazard count ({}) must match full verify_hazards ({}) on {}!",
                            hz_fast, hz_full, tname
                        );
                        if hz_fast > 0 {
                            saw_nonzero_glitch = true;
                        }
                    }
                }
            }
            assert!(timed_dag_checked >= 8, "Expected >=8 timed DAG templates, found {}", timed_dag_checked);

            // Deliberately unbalanced static-1 hazard circuit: Y = A | !A (0 GT fast branch + 2 GT Torch branch)
            let mut gc = Circuit::new("static1_glitch_probe");
            for x in 0..=4 {
                for z in 0..=2 {
                    gc.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            gc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            gc.set(Pos::new(1, 1, 0), Block::dust());
            gc.set(Pos::new(2, 1, 0), Block::Repeater { facing: Dir::East, delay: 1, powered: false, locked: false });
            gc.set(Pos::new(3, 1, 0), Block::dust());
            gc.set(Pos::new(1, 1, 1), Block::Repeater { facing: Dir::South, delay: 1, powered: false, locked: false });
            gc.set(Pos::new(1, 1, 2), Block::solid());
            gc.set(Pos::new(2, 1, 2), Block::Torch { attached: Dir::West, lit: true });
            gc.set(Pos::new(3, 1, 2), Block::dust());
            gc.set(Pos::new(3, 1, 1), Block::dust());
            gc.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
            gc.add_output("Y", Pos::new(3, 1, 0), PortKind::Digital);
            let gprog = compile_direct_flat16(&gc, MinecraftVersion::Java1_21_4)
                .expect("glitch probe compiles to DirectFlat16");
            assert!(gprog.dag_timed_valid, "glitch probe MUST use Wave 7 timed DAG!");
            let ghz_fast = verify_hazards_count_only(&gc, MinecraftVersion::Java1_21_4, 24, false);
            let ghz_full = verify_hazards(&gc, 24, false).hazard_count;
            assert_eq!(ghz_fast, ghz_full, "Timed DAG 16-lane glitch count must match full verify_hazards!");
            assert!(ghz_fast > 0, "Unbalanced A | !A probe MUST detect static-1 hazard!");
            let _ = saw_nonzero_glitch;
        }
    }

    #[test]
    fn test_wave8_parity_and_3_new_templates() {
        use crate::library::*;
        use crate::mechanics::note_block_instrument_v;
        use crate::physics::{VIB_BLOCK_CHANGE, VIB_DEACTIVATE, VIB_NOTE_BLOCK, VIB_SHEAR};
        use crate::storage::{Inventory, ItemStack};
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{
            analyze_world_logic, evaluate_mob_farm, Dimension, WorldEnvironment,
        };
        use std::collections::BTreeMap;

        // 1. Template #68: 16-Channel 1-Hot Redcoder (`analog_redcoder_16ch`) — Exhaustive SS 0..=15 Zero-Crosstalk Check!
        {
            let rc = build_analog_redcoder_16ch();
            let mut rsim = Simulator::from_circuit_version(&rc, MinecraftVersion::Java1_21_4);
            for s in 0..=15u8 {
                rsim.set_input("A", s).unwrap();
                rsim.step_ticks(20);
                for k in 1..=15u8 {
                    let pname = format!("Y{}", k);
                    let got = rsim.read_output(&pname).unwrap();
                    let expected = if s == k { 1 } else { 0 };
                    assert_eq!(
                        got, expected,
                        "16-Channel Redcoder input A={} expected {}={} (zero crosstalk), got {}",
                        s, pname, expected, got
                    );
                }
            }
        }

        // 2. Template #69: Instant Vertical Droppervator (`instant_vertical_droppervator`) — 1-Pulse Java Arrival vs Bedrock QC Stall!
        {
            let dv = build_instant_vertical_droppervator();
            let mut jsim = Simulator::from_circuit_version(&dv, MinecraftVersion::Java1_21_4);
            jsim.set_input("PULSE", 1).unwrap();
            jsim.step_ticks(8);
            let top_java = jsim
                .inventories
                .get(&Pos::new(2, 5, 2))
                .map(|i| i.count_item("diamond"))
                .unwrap_or(0);
            assert_eq!(
                top_java, 1,
                "Java 1.21.4 Instant Vertical Droppervator must elevate 1 diamond from y=1 to Barrel y=5 in a single pulse! invs={:?} blocks={:?}",
                (1..=5).map(|y| (y, jsim.inventories.get(&Pos::new(2, y, 2)).map(|i| i.count_item("diamond")))).collect::<Vec<_>>(),
                (1..=5).map(|y| (y, jsim.blocks.get(&Pos::new(2, y, 2)).cloned())).collect::<Vec<_>>()
            );
            assert_eq!(jsim.read_output("HAS_ITEM"), Some(1));

            let mut bsim = Simulator::from_circuit_version(&dv, MinecraftVersion::Bedrock1_21);
            bsim.set_input("PULSE", 1).unwrap();
            bsim.step_ticks(12);
            let top_bed = bsim
                .inventories
                .get(&Pos::new(2, 5, 2))
                .map(|i| i.count_item("diamond"))
                .unwrap_or(0);
            assert_eq!(
                top_bed, 0,
                "Bedrock 1.21 has NO Java QC, so top Dropper(2,4,2) must NOT elevate diamond into Barrel!"
            );
        }

        // 3. Template #70: End-Dimension Enderman XP & Pearl Farm (`enderman_xp_farm_endermite`)!
        {
            let ef = build_enderman_xp_farm_endermite();
            assert_eq!(ef.effective_environment().dimension, Dimension::End);
            let mut esim = Simulator::from_circuit_version(&ef, MinecraftVersion::Java1_21_4)
                .with_world_seed(42);
            esim.step_ticks(90);
            let landed_1hp = esim.entities.iter().any(|e| {
                e.alive
                    && e.pos[1] <= 3.5
                    && matches!(
                        e.kind,
                        EntityKind::Mob {
                            mob_type: MobKind::Enderman,
                            health,
                            ..
                        } if health <= 2.5
                    )
            });
            assert!(
                landed_1hp,
                "Endermen lured by Endermite must drop down the 42-block shaft to <=2.5 HP in kill bay! entities={:?}",
                esim.entities
            );
            // Trigger AUTO_KILL arrow dispenser to kill 1-HP Enderman and collect ender_pearl into Double Chest!
            esim.set_input("AUTO_KILL", 1).unwrap();
            esim.step_ticks(40);
            let pearls: u32 = esim
                .inventories
                .get(&Pos::new(4, 1, 1))
                .map(|i| i.count_item("ender_pearl") as u32)
                .unwrap_or(0)
                + esim
                    .inventories
                    .get(&Pos::new(5, 1, 1))
                    .map(|i| i.count_item("ender_pearl") as u32)
                    .unwrap_or(0)
                + (3..=5)
                    .flat_map(|x| (2..=5).map(move |z| Pos::new(x, 1, z)))
                    .filter_map(|p| esim.inventories.get(&p))
                    .map(|i| i.count_item("ender_pearl") as u32)
                    .sum::<u32>();
            assert!(
                pearls >= 1,
                "AUTO_KILL on 1-HP Enderman must drop & collect >=1 ender_pearl into Hopper/Chest chain! b2={:?} b3={:?} b4={:?} has_fl={} entities={:?}",
                esim.blocks.get(&Pos::new(2, 2, 4)),
                esim.blocks.get(&Pos::new(3, 2, 4)),
                esim.blocks.get(&Pos::new(4, 2, 4)),
                esim.has_fluids,
                esim.entities
            );
        }

        // 4. P0.1 ExperimentalRedstoneWireEvaluator (`Java1_21Exp`): Back -> Front -> Left -> Right -> Down -> Up!
        //    Power flows East along y=2: Lever(0,2,2) -> Dust(1,2,2) -> Dust(2,2,2) [front = East],
        //    forking Left (North: Dust(2,2,1)->Dust(3,2,1) atop Piston(3,1,1, South)) and
        //    Right (South: Dust(2,2,3)->Dust(3,2,3) atop Piston(3,1,3, North)) racing for shared Air cell (3,1,2)!
        {
            let mut ec = Circuit::new("exp_wire_left_before_right");
            for x in 0..=4 {
                for z in 0..=4 {
                    ec.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            for &(x, z) in &[(0, 2), (1, 2), (2, 2), (2, 1), (2, 3)] {
                ec.set(Pos::new(x, 1, z), Block::solid());
            }
            ec.set(Pos::new(3, 1, 1), Block::Piston { facing: Dir::South, sticky: false, extended: false });
            ec.set(Pos::new(3, 1, 3), Block::Piston { facing: Dir::North, sticky: false, extended: false });
            ec.set(Pos::new(0, 2, 2), Block::Lever { attached: Dir::Down, powered: false });
            ec.set(Pos::new(1, 2, 2), Block::dust());
            ec.set(Pos::new(2, 2, 2), Block::dust());
            ec.set(Pos::new(2, 2, 1), Block::dust());
            ec.set(Pos::new(3, 2, 1), Block::dust());
            ec.set(Pos::new(2, 2, 3), Block::dust());
            ec.set(Pos::new(3, 2, 3), Block::dust());
            ec.add_input("TRIG", Pos::new(0, 2, 2), PortKind::Digital);

            let mut esim = Simulator::from_circuit_version(&ec, MinecraftVersion::Java1_21Exp);
            esim.set_input("TRIG", 1).unwrap();
            esim.step_ticks(4);
            let left_won = matches!(esim.blocks.get(&Pos::new(3, 1, 1)), Some(Block::Piston { extended: true, .. }));
            let right_won = matches!(esim.blocks.get(&Pos::new(3, 1, 3)), Some(Block::Piston { extended: true, .. }));
            assert!(
                left_won && !right_won,
                "In Java1_21Exp (front=East), Left (North) branch MUST beat Right (South) branch! left={} right={}",
                left_won, right_won
            );
        }

        // 5. P0.2 Tripwire String vs Opposing Tripwire Hooks (1..=40 blocks, 10-GT release, zero power from string)!
        {
            let mut tc = Circuit::new("tripwire_line_and_hooks");
            for x in 0..=6 {
                tc.set(Pos::new(x, 0, 0), Block::solid());
            }
            tc.set(Pos::new(1, 1, 0), Block::solid());
            tc.set(Pos::new(5, 1, 0), Block::solid());
            let mut hook_e = BTreeMap::new();
            hook_e.insert("facing".into(), "east".into());
            tc.set(Pos::new(2, 1, 0), Block::custom("tripwire_hook", hook_e));
            tc.set(Pos::new(3, 1, 0), Block::Tripwire { triggered: false });
            let mut hook_w = BTreeMap::new();
            hook_w.insert("facing".into(), "west".into());
            tc.set(Pos::new(4, 1, 0), Block::custom("tripwire_hook", hook_w));
            // Lamp beside string (should NEVER light directly from string!)
            tc.set(Pos::new(3, 1, 1), Block::Lamp { lit: false });
            // Lamp beside solid support block behind West hook (MUST light when hooked line triggers!)
            tc.set(Pos::new(0, 1, 0), Block::Lamp { lit: false });
            tc.add_output("STR_LAMP", Pos::new(3, 1, 1), PortKind::Digital);
            tc.add_output("HOOK_LAMP", Pos::new(0, 1, 0), PortKind::Digital);
            tc.add_entity(
                [3.5, 1.1, 0.5],
                [0.0, 0.0, 0.0],
                EntityKind::Item {
                    name: "stone".into(),
                    count: 1,
                },
            );
            let mut tsim = Simulator::from_circuit_version(&tc, MinecraftVersion::Java1_21_4);
            tsim.step_ticks(2);
            assert_eq!(tsim.read_output("STR_LAMP"), Some(0), "Tripwire string itself MUST NOT emit direct redstone power!");
            assert_eq!(tsim.read_output("HOOK_LAMP"), Some(1), "Opposing Tripwire Hook must strongly power its supporting solid block!");
            // Remove item -> hooks hold 10 GT (still ON at +6 GT), then release (+ 4-GT LampOff delay)!
            tsim.entities.clear();
            tsim.step_ticks(6);
            assert_eq!(tsim.read_output("HOOK_LAMP"), Some(1), "Tripwire Hooks must hold power for 10 GT before releasing!");
            tsim.step_ticks(12);
            assert_eq!(tsim.read_output("HOOK_LAMP"), Some(0), "Tripwire Hooks must release after 10 GT (+4 GT LampOff) once string clears!");
        }

        // 6. P0.3 Auto-Crafter (`Custom("crafter")`) directional orientation + 6-GT `crafting="true"` + chest lid obstruction!
        {
            let mut cc = Circuit::new("crafter_orientation_and_lid");
            for x in 0..=3 {
                for z in 0..=2 {
                    cc.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            cc.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
            let mut cprops = BTreeMap::new();
            cprops.insert("orientation".into(), "north_up".into());
            cc.set(Pos::new(1, 1, 1), Block::custom("crafter", cprops));
            let mut cinv = Inventory::new(9);
            for slot in 0..9 {
                cinv.set_slot(slot, Some(ItemStack::new("iron_ingot", 1)));
            }
            cc.set_inventory(Pos::new(1, 1, 1), cinv);
            // Output chest NORTH of crafter (1,1,0) & decoy chest EAST of crafter (2,1,1)
            cc.set(Pos::new(1, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            cc.set_inventory(Pos::new(1, 1, 0), Inventory::new(27));
            cc.set(Pos::new(2, 1, 1), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            cc.set_inventory(Pos::new(2, 1, 1), Inventory::new(27));
            cc.add_input("CRAFT", Pos::new(0, 1, 1), PortKind::Digital);

            let mut csim = Simulator::from_circuit_version(&cc, MinecraftVersion::Java1_21_4);
            csim.set_input("CRAFT", 1).unwrap();
            csim.step_ticks(5);
            assert_eq!(
                csim.inventories.get(&Pos::new(1, 1, 0)).map(|i| i.count_item("iron_block")),
                Some(1),
                "North-facing Custom('crafter') must craft iron_block strictly into North Chest!"
            );
            assert_eq!(
                csim.inventories.get(&Pos::new(2, 1, 1)).map(|i| i.total_items()),
                Some(0),
                "North-facing Crafter MUST NOT eject into East decoy Chest!"
            );
            let is_crafting_anim = matches!(
                csim.blocks.get(&Pos::new(1, 1, 1)),
                Some(Block::Custom { props, .. }) if props.get("crafting").map(|s| s.as_str()) == Some("true")
            );
            assert!(is_crafting_anim, "Crafter must set crafting='true' for 6 GT after firing!");
            csim.step_ticks(7);
            let cleared = matches!(
                csim.blocks.get(&Pos::new(1, 1, 1)),
                Some(Block::Custom { props, .. }) if props.get("crafting").map(|s| s.as_str()) == Some("false")
            );
            assert!(cleared, "Crafter must reset crafting='false' after 6 GT!");
        }

        // 7. P0.4 Nether Ghast 4-Block Clearance Spawning + Ceiling Blocking!
        {
            let env = WorldEnvironment {
                dimension: Dimension::Nether,
                ..WorldEnvironment::default()
            };
            let mut gc = Circuit::new("nether_ghast_clearance");
            gc.set_environment(env.clone());
            for x in 0..=4 {
                for z in 0..=4 {
                    gc.set(Pos::new(x, 0, z), Block::custom("netherrack", BTreeMap::new()));
                }
            }
            let report_open = analyze_world_logic(&gc, MinecraftVersion::Java1_21_4, &env);
            let center_open = report_open
                .spawn_cells
                .iter()
                .find(|s| s.pos == Pos::new(2, 1, 2))
                .expect("center netherrack cell must be spawnable");
            assert!(center_open.clearance_h >= 4.0, "Open Nether pad must report 4.0 clearance!");
            assert!(
                center_open.spawn_classes.contains(&"ghast"),
                "Open Nether cell must allow 'ghast' spawning! got {:?}",
                center_open.spawn_classes
            );

            // Fast mob farm evaluator path must also agree!
            let farm_open = evaluate_mob_farm(&gc.blocks, MinecraftVersion::Java1_21_4, &env);
            assert!(farm_open.interior_spawn_cells + farm_open.exterior_leak_cells >= 1);

            // Add ceiling at y=4 (leaves only 3 blocks clearance y=1..3 -> Ghast blocked!)
            gc.set(Pos::new(2, 4, 2), Block::custom("netherrack", BTreeMap::new()));
            let report_low = analyze_world_logic(&gc, MinecraftVersion::Java1_21_4, &env);
            let center_low = report_low
                .spawn_cells
                .iter()
                .find(|s| s.pos == Pos::new(2, 1, 2))
                .expect("3-high cell still spawns piglins/endermen");
            assert!(
                !center_low.spawn_classes.contains(&"ghast"),
                "3-block-high Nether cell MUST block 4-tall Ghast spawning! got {:?}",
                center_low.spawn_classes
            );
        }

        // 8. P0.5 Comparator ItemFrame Read (ONLY through solid conductor, NEVER air, NEVER 2 overlapping frames!)
        {
            let mut fc = Circuit::new("item_frame_air_and_overlap");
            fc.set(Pos::new(0, 0, 0), Block::solid());
            fc.set(Pos::new(1, 0, 0), Block::solid());
            fc.set(Pos::new(2, 0, 0), Block::solid());
            fc.set(
                Pos::new(2, 1, 0),
                Block::Comparator {
                    facing: Dir::East,
                    mode: ComparatorMode::Compare,
                    output: 0,
                },
            );
            // Case A: ItemFrame directly in Air at rear_pos (1,1,0) -> MUST read 0!
            fc.add_entity(
                [1.5, 1.5, 0.5],
                [0.0, 0.0, 0.0],
                EntityKind::ItemFrame {
                    facing: Dir::West,
                    has_item: true,
                    rotation: 4,
                    glow: false,
                },
            );
            fc.add_output("SS", Pos::new(2, 1, 0), PortKind::Analog);
            let mut fsim = Simulator::from_circuit_version(&fc, MinecraftVersion::Java1_21_4);
            fsim.step_ticks(4);
            assert_eq!(fsim.read_output("SS"), Some(0), "Comparator MUST NOT read ItemFrame floating in Air!");

            // Case B: Solid conductor at (1,1,0) + TWO overlapping ItemFrames at (0,1,0) -> MUST read 0!
            fc.entities.clear();
            fc.set(Pos::new(1, 1, 0), Block::solid());
            fc.add_entity(
                [0.5, 1.5, 0.5],
                [0.0, 0.0, 0.0],
                EntityKind::ItemFrame {
                    facing: Dir::West,
                    has_item: true,
                    rotation: 3,
                    glow: false,
                },
            );
            fc.add_entity(
                [0.5, 1.5, 0.5],
                [0.0, 0.0, 0.0],
                EntityKind::ItemFrame {
                    facing: Dir::West,
                    has_item: true,
                    rotation: 5,
                    glow: false,
                },
            );
            let mut fsim2 = Simulator::from_circuit_version(&fc, MinecraftVersion::Java1_21_4);
            fsim2.step_ticks(4);
            assert_eq!(fsim2.read_output("SS"), Some(0), "Comparator MUST return 0 when 2 ItemFrames share behind_pos!");
        }

        // 9. P0.6 Note Block Mob Head Above Still Plays + Basedrum Materials + Vibration Parity (VIB_DEACTIVATE/VIB_BLOCK_CHANGE/VIB_SHEAR)!
        {
            let mut nb_map = BTreeMap::new();
            nb_map.insert(Pos::new(0, 0, 0), Block::custom("sandstone", BTreeMap::new()));
            nb_map.insert(Pos::new(0, 1, 0), Block::NoteBlock { note: 0, powered: false });
            assert_eq!(
                note_block_instrument_v(&nb_map, Pos::new(0, 1, 0), MinecraftVersion::Java1_21_4.rules()),
                "basedrum"
            );
            nb_map.insert(Pos::new(0, 0, 0), Block::custom("quartz_block", BTreeMap::new()));
            assert_eq!(
                note_block_instrument_v(&nb_map, Pos::new(0, 1, 0), MinecraftVersion::Java1_21_4.rules()),
                "basedrum"
            );

            let mut nc = Circuit::new("noteblock_head_and_vibrations");
            for x in 0..=4 {
                nc.set(Pos::new(x, 0, 0), Block::solid());
            }
            nc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            nc.set(Pos::new(1, 1, 0), Block::NoteBlock { note: 5, powered: false });
            nc.set(Pos::new(1, 2, 0), Block::custom("zombie_head", BTreeMap::new()));
            nc.set(Pos::new(4, 1, 0), Block::SculkSensor { power: 0, frequency: 0, calibrated: false, facing: Dir::North, cooldown: 0 });
            nc.add_input("PLAY", Pos::new(0, 1, 0), PortKind::Digital);
            let mut nsim = Simulator::from_circuit_version(&nc, MinecraftVersion::Java1_21_4);
            nsim.set_input("PLAY", 1).unwrap();
            nsim.step_ticks(5);
            let freq = match nsim.blocks.get(&Pos::new(4, 1, 0)) {
                Some(Block::SculkSensor { frequency, .. }) => *frequency,
                _ => 0,
            };
            assert_eq!(
                freq, VIB_NOTE_BLOCK,
                "Note Block with zombie_head directly above MUST still play and emit VIB_NOTE_BLOCK (10)!"
            );

            // Lever OFF emits VIB_DEACTIVATE (9)
            let mut dc = Circuit::new("lever_deactivate_vib");
            dc.set(Pos::new(0, 0, 0), Block::solid());
            dc.set(Pos::new(3, 0, 0), Block::solid());
            dc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
            dc.set(Pos::new(3, 1, 0), Block::SculkSensor { power: 0, frequency: 0, calibrated: false, facing: Dir::North, cooldown: 0 });
            dc.add_input("SW", Pos::new(0, 1, 0), PortKind::Digital);
            let mut dsim = Simulator::from_circuit_version(&dc, MinecraftVersion::Java1_21_4);
            dsim.set_input("SW", 0).unwrap();
            dsim.step_ticks(5);
            let dfreq = match dsim.blocks.get(&Pos::new(3, 1, 0)) {
                Some(Block::SculkSensor { frequency, .. }) => *frequency,
                _ => 0,
            };
            assert_eq!(dfreq, VIB_DEACTIVATE, "Turning Lever OFF must emit VIB_DEACTIVATE (9)!");

            // Bell ring emits VIB_BLOCK_CHANGE (11)
            let mut bc = Circuit::new("bell_vib");
            bc.set(Pos::new(0, 0, 0), Block::solid());
            bc.set(Pos::new(1, 0, 0), Block::solid());
            bc.set(Pos::new(4, 0, 0), Block::solid());
            bc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            bc.set(Pos::new(1, 1, 0), Block::custom("bell", BTreeMap::new()));
            bc.set(Pos::new(4, 1, 0), Block::SculkSensor { power: 0, frequency: 0, calibrated: false, facing: Dir::North, cooldown: 0 });
            bc.add_input("RING", Pos::new(0, 1, 0), PortKind::Digital);
            let mut bsim = Simulator::from_circuit_version(&bc, MinecraftVersion::Java1_21_4);
            bsim.set_input("RING", 1).unwrap();
            bsim.step_ticks(5);
            let bfreq = match bsim.blocks.get(&Pos::new(4, 1, 0)) {
                Some(Block::SculkSensor { frequency, .. }) => *frequency,
                _ => 0,
            };
            assert_eq!(bfreq, VIB_BLOCK_CHANGE, "Powered Bell must emit VIB_BLOCK_CHANGE (11)!");

            // Beehive shear via Dispenser (shears item in inventory) emits VIB_SHEAR (6)
            // Use a Calibrated Sculk Sensor tuned to freq 6 via Comparator+Lectern so it ignores Lever VIB_ACTIVATE (10)!
            let mut sc = Circuit::new("beehive_shear_vib");
            for x in 0..=7 {
                sc.set(Pos::new(x, 0, 0), Block::solid());
            }
            sc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            sc.set(Pos::new(1, 1, 0), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Items, items: 1, triggered: false });
            let mut s_inv = Inventory::new(9);
            s_inv.set_slot(0, Some(ItemStack::new("shears", 1)));
            sc.set_inventory(Pos::new(1, 1, 0), s_inv);
            let mut hprops = BTreeMap::new();
            hprops.insert("honey_level".into(), "5".into());
            sc.set(Pos::new(2, 1, 0), Block::custom("beehive", hprops));
            sc.set(Pos::new(5, 1, 0), Block::SculkSensor { power: 0, frequency: 0, calibrated: true, facing: Dir::West, cooldown: 0 });
            sc.set(Pos::new(6, 1, 0), Block::Comparator { facing: Dir::West, mode: ComparatorMode::Compare, output: VIB_SHEAR });
            sc.set(Pos::new(7, 1, 0), Block::Container { kind: ContainerKind::Lectern, signal: VIB_SHEAR, items: 0 });
            sc.add_input("SHEAR", Pos::new(0, 1, 0), PortKind::Digital);
            let mut ssim = Simulator::from_circuit_version(&sc, MinecraftVersion::Java1_21_4);
            ssim.set_input("SHEAR", 1).unwrap();
            ssim.step_ticks(9);
            let sfreq = match ssim.blocks.get(&Pos::new(5, 1, 0)) {
                Some(Block::SculkSensor { frequency, .. }) => *frequency,
                _ => 0,
            };
            assert_eq!(sfreq, VIB_SHEAR, "Shearing full Beehive must emit VIB_SHEAR (6)!");
        }

        // 10. Version Gates (1.16 rail waterlog, 1.13 wallstone, Bedrock 80 GT torch burnout, Copper Golem Statue pose 1..4) + Mob AI (Hoglin->Zoglin, Iron Golem fling)!
        {
            assert!(!Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false }.is_waterloggable_in(MinecraftVersion::Java1_16.rules()));
            assert!(Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false }.is_waterloggable_in(MinecraftVersion::Java1_18.rules()));
            assert!(!MinecraftVersion::Java1_13.rules().has_wallstone_pillar);
            assert!(MinecraftVersion::Java1_16.rules().has_wallstone_pillar);
            assert_eq!(MinecraftVersion::Java1_21_4.rules().torch_burnout_recovery_gt, 160);
            assert_eq!(MinecraftVersion::Bedrock1_21.rules().torch_burnout_recovery_gt, 80);

            // Copper Golem Statue pose comparator signal (1..=4)
            let mut cg = Circuit::new("copper_golem_statue_pose");
            cg.set(Pos::new(0, 0, 0), Block::solid());
            cg.set(Pos::new(1, 0, 0), Block::solid());
            let mut p = BTreeMap::new();
            p.insert("copper_golem_pose".into(), "star".into());
            cg.set(Pos::new(0, 1, 0), Block::custom("copper_golem_statue", p));
            cg.set(Pos::new(1, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
            cg.add_output("POSE_SS", Pos::new(1, 1, 0), PortKind::Analog);
            let mut cgsim = Simulator::from_circuit_version(&cg, MinecraftVersion::Java26_1);
            cgsim.step_ticks(4);
            assert_eq!(cgsim.read_output("POSE_SS"), Some(4), "Copper Golem Statue 'star' pose must output Comparator SS=4!");

            // Hoglin in Overworld converts to Zoglin after 300 GT!
            let mut hc = Circuit::new("hoglin_zoglin_conversion");
            for x in 0..=4 {
                for z in 0..=4 {
                    hc.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            hc.add_entity(
                [2.5, 1.0, 2.5],
                [0.0, 0.0, 0.0],
                EntityKind::Mob {
                    mob_type: MobKind::Hoglin,
                    health: 40.0,
                    max_health: 40.0,
                    sheared: false,
                    baby: false,
                    ai_timer: 1,
                    fall_distance: 0.0,
                    hurt_cooldown: 0,
                    on_fire: 0,
                },
            );
            let mut hsim = Simulator::from_circuit_version(&hc, MinecraftVersion::Java1_21_4);
            hsim.step_ticks(305);
            assert!(
                matches!(hsim.entities.first().map(|e| &e.kind), Some(EntityKind::Mob { mob_type: MobKind::Zoglin, .. })),
                "Hoglin in Overworld must convert to MobKind::Zoglin after 300 GT!"
            );

            // Iron Golem attacks nearby Zombie and flings it upward (+0.4 vy)
            let mut igc = Circuit::new("iron_golem_melee");
            for x in 0..=6 {
                for z in 0..=6 {
                    igc.set(Pos::new(x, 0, z), Block::solid());
                }
            }
            igc.entities.push(Entity::new_mob(1, [3.0, 1.0, 3.0], [0.0, 0.0, 0.0], MobKind::IronGolem));
            igc.entities.push(Entity::new_mob(2, [4.2, 1.0, 3.0], [0.0, 0.0, 0.0], MobKind::Zombie));
            let mut igsim = Simulator::from_circuit_version(&igc, MinecraftVersion::Java1_21_4);
            igsim.step_ticks(25);
            let z_damaged = igsim.entities.iter().find(|e| e.id == 2).map(|e| {
                !e.alive || matches!(e.kind, EntityKind::Mob { health, .. } if health < 20.0)
            }).unwrap_or(true);
            assert!(z_damaged, "Iron Golem must melee-damage nearby Zombie!");
        }
    }

    #[test]
    fn test_wave9_parity_and_3_new_templates() {
        use crate::storage::{fuel_burn_ticks_in, Inventory, ItemStack};
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{
            analyze_world_logic, is_slime_chunk, Weather, WorldEnvironment,
        };
        use std::collections::BTreeMap;

        // 1. Template #71: 8-Furnace Hopper Minecart Super-Smelter & 54-Slot Double Chest
        {
            let sm = get_template("hopper_minecart_super_smelter").unwrap();
            let mut sim = Simulator::from_circuit_version(&sm, MinecraftVersion::Java1_21_4);
            sim.step_ticks(320);
            let chest_a = sim.inventories.get(&Pos::new(1, 1, 1)).map(|i| i.count_item("iron_ingot")).unwrap_or(0);
            let chest_b = sim.inventories.get(&Pos::new(1, 1, 2)).map(|i| i.count_item("iron_ingot")).unwrap_or(0);
            let smelted_in_furnaces: u32 = (2..=9)
                .map(|x| sim.inventories.get(&Pos::new(x, 2, 1)).map(|i| i.count_item("iron_ingot") as u32).unwrap_or(0))
                .sum();
            let loaded_furnaces: usize = (2..=9)
                .filter(|&x| {
                    sim.inventories
                        .get(&Pos::new(x, 2, 1))
                        .map(|i| i.total_items() > 0)
                        .unwrap_or(false)
                })
                .count();
            assert!(
                chest_a + chest_b > 0,
                "Super-Smelter must smelt raw_iron and deliver iron_ingot into Double Chest! chest=({},{}) furnaces={}",
                chest_a, chest_b, smelted_in_furnaces
            );
            assert!(
                loaded_furnaces >= 4,
                "Dual Hopper Minecarts must distribute ore/fuel across >=4 furnaces, got {}",
                loaded_furnaces
            );
        }

        // 2. Template #72: 1.21 Auto-Crafter Honey Block Compactor & 4x Glass Bottle Remainder Recycler
        {
            let hc = get_template("auto_crafter_honey_recycler").unwrap();
            let mut sim = Simulator::from_circuit_version(&hc, MinecraftVersion::Java1_21_4);
            sim.step_ticks(120);
            let honey = sim.inventories.get(&Pos::new(2, 1, 0)).map(|i| i.count_item("honey_block")).unwrap_or(0)
                + sim.inventories.get(&Pos::new(3, 1, 0)).map(|i| i.count_item("honey_block")).unwrap_or(0);
            let bottles = sim.inventories.get(&Pos::new(2, 1, 0)).map(|i| i.count_item("glass_bottle")).unwrap_or(0)
                + sim.inventories.get(&Pos::new(3, 1, 0)).map(|i| i.count_item("glass_bottle")).unwrap_or(0);
            assert!(
                honey >= 1 && bottles >= 4,
                "Honey Auto-Crafter must craft >=1 honey_block and return >=4 glass_bottle remainders! honey={} bottles={}",
                honey, bottles
            );
        }

        // 3. Template #73: Java-LCG Slime Chunk Farm (`world_seed: Some(7)` vs `Some(0)`) & Large Slime 3x3x3 Clearance
        {
            assert!(is_slime_chunk(0, 0, 7, MinecraftVersion::Java1_21_4));
            assert!(!is_slime_chunk(0, 0, 0, MinecraftVersion::Java1_21_4));
            let be_a = is_slime_chunk(0, 0, 7, MinecraftVersion::Bedrock1_21);
            let be_b = is_slime_chunk(0, 0, 99999, MinecraftVersion::Bedrock1_21);
            assert_eq!(be_a, be_b, "Bedrock slime chunks must be seed-independent!");

            let sf = get_template("slime_chunk_farm_lcg").unwrap();
            let env7 = sf.environment.clone().unwrap();
            let rep_seed7 = analyze_world_logic(&sf, MinecraftVersion::Java1_21_4, &env7);
            let slime_cells_7 = rep_seed7.spawn_cells.iter().filter(|c| c.spawn_classes.iter().any(|s| *s == "slime")).count();
            assert!(
                slime_cells_7 > 0,
                "Template #73 with world_seed=7 at chunk (0,0) must have slime cells > 0!"
            );

            let mut env_non_slime = env7.clone();
            env_non_slime.world_seed = Some(0);
            let rep_seed0 = analyze_world_logic(&sf, MinecraftVersion::Java1_21_4, &env_non_slime);
            let slime_cells_0 = rep_seed0.spawn_cells.iter().filter(|c| c.spawn_classes.iter().any(|s| *s == "slime")).count();
            assert_eq!(
                slime_cells_0, 0,
                "With world_seed=0 (non-slime chunk (0,0)), slime cells MUST be 0!"
            );

            // Large Slime requires 3x3x3 clearance: a low ceiling at y=6 (only 2 air blocks y=4,5 above y=3 floor) blocks Large Slimes on the y=4 deck!
            let mut low_ceil = sf.clone();
            for x in 3..=7 {
                for z in 1..=7 {
                    low_ceil.set(Pos::new(x, 6, z), Block::solid());
                }
            }
            let rep_low = analyze_world_logic(&low_ceil, MinecraftVersion::Java1_21_4, &env7);
            let slime_cells_low_deck = rep_low
                .spawn_cells
                .iter()
                .filter(|c| c.pos.y == 4 && c.pos.x >= 3 && c.spawn_classes.iter().any(|s| *s == "slime"))
                .count();
            assert_eq!(
                slime_cells_low_deck, 0,
                "2-block ceiling at y=6 must block 3x3x3 Large Slime spawning on the y=4 deck!"
            );

            // Live simulation: Hopper Minecart sweeps slime_ball under Magma trench into Barrel (1,0,0)!
            let mut ssim = Simulator::from_circuit_version(&sf, MinecraftVersion::Java1_21_4);
            ssim.step_ticks(80);
            let collected: u32 = ssim.inventories.get(&Pos::new(1, 0, 0)).map(|i| i.count_item("slime_ball") as u32).unwrap_or(0)
                + ssim.inventories.get(&Pos::new(1, 0, 1)).map(|i| i.count_item("slime_ball") as u32).unwrap_or(0)
                + ssim.entities.iter().filter_map(|e| match &e.kind {
                    EntityKind::Minecart { inventory: Some(inv), .. } => Some(inv.count_item("slime_ball") as u32),
                    _ => None,
                }).sum::<u32>();
            assert!(collected >= 4, "Hopper Minecart under Magma must collect slime_ball! got {}", collected);
        }

        // 4. P0 #3: Hopper same-tick push + world-item suction AND 0-GT Dropper->empty Hopper (no bogus 8-GT cooldown)
        {
            let mut hc = Circuit::new("hopper_same_tick_and_dropper_0gt");
            for x in 0..=3 {
                hc.set(Pos::new(x, 0, 0), Block::solid());
            }
            hc.set(Pos::new(1, 1, 0), Block::Hopper { facing: Dir::East, items: 1, cooldown: 0, locked: false });
            let mut hinv = Inventory::new(5);
            hinv.set_slot(0, Some(ItemStack::new("diamond", 1)));
            hc.set_inventory(Pos::new(1, 1, 0), hinv);
            hc.set(Pos::new(2, 1, 0), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
            hc.set_inventory(Pos::new(2, 1, 0), Inventory::new(27));
            hc.add_entity([1.5, 2.05, 0.5], [0.0, 0.0, 0.0], EntityKind::Item { name: "emerald".into(), count: 1 });
            let mut sim = Simulator::from_circuit_version(&hc, MinecraftVersion::Java1_21_4);
            sim.step_tick();
            assert_eq!(sim.inventories.get(&Pos::new(2, 1, 0)).unwrap().count_item("diamond"), 1, "Hopper must push diamond!");
            assert_eq!(sim.inventories.get(&Pos::new(1, 1, 0)).unwrap().count_item("emerald"), 1, "Hopper must ALSO suck world item on the same tick!");

            let mut dc = Circuit::new("dropper_into_empty_hopper");
            for x in 0..=3 {
                dc.set(Pos::new(x, 0, 0), Block::solid());
            }
            dc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            dc.set(Pos::new(1, 1, 0), Block::Dropper { facing: Dir::East, items: 1, triggered: false });
            let mut dinv = Inventory::new(9);
            dinv.set_slot(0, Some(ItemStack::new("gold_ingot", 1)));
            dc.set_inventory(Pos::new(1, 1, 0), dinv);
            dc.set(Pos::new(2, 1, 0), Block::Hopper { facing: Dir::East, items: 0, cooldown: 0, locked: false });
            dc.set_inventory(Pos::new(2, 1, 0), Inventory::new(5));
            dc.set(Pos::new(3, 1, 0), Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
            dc.set_inventory(Pos::new(3, 1, 0), Inventory::new(27));
            dc.add_input("FIRE", Pos::new(0, 1, 0), PortKind::Digital);
            let mut dsim = Simulator::from_circuit_version(&dc, MinecraftVersion::Java1_21_4);
            dsim.set_input("FIRE", 1).unwrap();
            dsim.step_ticks(6);
            assert_eq!(
                dsim.inventories.get(&Pos::new(3, 1, 0)).unwrap().count_item("gold_ingot"),
                1,
                "Dropper -> empty Hopper must NOT impose a spurious 8-GT cooldown!"
            );
        }

        // 5. P0 #4: Slime Piston Launch Swept `sd` Cell (entity standing directly on top of upward-pushed Slime!)
        {
            let mut slc = Circuit::new("slime_upward_launch");
            slc.set(Pos::new(0, 0, 0), Block::solid());
            slc.set(Pos::new(1, 0, 0), Block::solid());
            slc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            slc.set(Pos::new(1, 1, 0), Block::Piston { sticky: true, facing: Dir::Up, extended: false });
            slc.set(Pos::new(1, 2, 0), Block::Slime);
            slc.add_entity([1.5, 3.0, 0.5], [0.0, 0.0, 0.0], EntityKind::Item { name: "stone".into(), count: 1 });
            slc.add_input("LAUNCH", Pos::new(0, 1, 0), PortKind::Digital);
            let mut sim = Simulator::from_circuit_version(&slc, MinecraftVersion::Java1_21_4);
            sim.set_input("LAUNCH", 1).unwrap();
            let mut max_y = 3.0_f64;
            for _ in 0..10 {
                sim.step_tick();
                if let Some(e) = sim.entities.first() {
                    max_y = max_y.max(e.pos[1]);
                }
            }
            assert!(
                max_y > 4.5,
                "Upward Slime Piston must launch entity standing directly on top of Slime (sd cell)! max_y={:.2}",
                max_y
            );
        }

        // 6. P0 #5/#6: Lava-above-Water 30-GT Stone, Overhead Blue Ice Basalt, & Concrete Powder No-Dir::Down!
        {
            let mut stc = Circuit::new("lava_above_water_30gt");
            stc.set(Pos::new(0, 1, 0), Block::Fluid { kind: FluidKind::Water, level: 0 });
            stc.set(Pos::new(0, 2, 0), Block::Fluid { kind: FluidKind::Lava, level: 0 });
            let mut stsim = Simulator::from_circuit_version(&stc, MinecraftVersion::Java1_21_4);
            stsim.step_ticks(5);
            assert!(
                !matches!(stsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Solid { material: Material::Stone }) | Some(Block::Custom { .. })),
                "Overworld Lava-above-Water must NOT instantaneously turn to Stone at GT 5!"
            );
            stsim.step_ticks(30);
            assert!(
                matches!(stsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Solid { material: Material::Stone }) | Some(Block::Custom { .. })),
                "Overworld Lava-above-Water must form Stone on 30-GT lava flow tick!"
            );

            let mut bas = Circuit::new("basalt_horizontal_vs_overhead_blue_ice");
            bas.set(Pos::new(0, 0, 0), Block::custom("soul_soil", BTreeMap::new()));
            bas.set(Pos::new(0, 1, 0), Block::Fluid { kind: FluidKind::Lava, level: 2 });
            bas.set(Pos::new(0, 2, 0), Block::Solid { material: Material::BlueIce });
            bas.set(Pos::new(3, 0, 0), Block::custom("soul_soil", BTreeMap::new()));
            bas.set(Pos::new(3, 1, 0), Block::Fluid { kind: FluidKind::Lava, level: 2 });
            bas.set(Pos::new(4, 1, 0), Block::Solid { material: Material::BlueIce });
            let mut bsim = Simulator::from_circuit_version(&bas, MinecraftVersion::Java1_21_4);
            bsim.step_ticks(2);
            assert!(
                !matches!(bsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Custom { id, .. }) if id == "basalt"),
                "Vanilla Mojang: Blue Ice overhead (Dir::Up) must NOT form Basalt!"
            );
            assert!(
                matches!(bsim.blocks.get(&Pos::new(3, 1, 0)), Some(Block::Custom { id, .. }) if id == "basalt"),
                "Vanilla Mojang: Lava over Soul Soil with horizontal Blue Ice must form Basalt!"
            );

            let mut cp2 = Circuit::new("concrete_powder_waterlogged_below");
            let mut wp = BTreeMap::new();
            wp.insert("waterlogged".into(), "true".into());
            wp.insert("half".into(), "top".into());
            wp.insert("open".into(), "false".into());
            cp2.set(Pos::new(0, 0, 0), Block::custom("oak_trapdoor", wp));
            cp2.set(Pos::new(0, 1, 0), Block::Falling { kind: GravityKind::ConcretePowder(14) });
            let mut cpsim = Simulator::from_circuit_version(&cp2, MinecraftVersion::Java1_21_4);
            cpsim.step_ticks(5);
            assert!(
                matches!(cpsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Falling { kind: GravityKind::ConcretePowder(_) })),
                "Concrete Powder with water ONLY directly beneath (Dir::Down) must NOT harden!"
            );
        }

        // 7. P0 #7: Double Chest (`Custom("chest")` + `type=left/right` + 3-chest row parity + Hopper Minecart partner pull) & Ascending Detector Rail
        {
            let mut dc = Circuit::new("double_chest_custom_and_row");
            for x in 0..=4 {
                dc.set(Pos::new(x, 0, 0), Block::solid());
            }
            dc.set(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            dc.set(Pos::new(1, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            dc.set(Pos::new(2, 1, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            assert_eq!(double_chest_partner(&dc.blocks, Pos::new(0, 1, 0)), Some(Pos::new(1, 1, 0)));
            assert_eq!(double_chest_partner(&dc.blocks, Pos::new(1, 1, 0)), Some(Pos::new(0, 1, 0)));
            assert_eq!(double_chest_partner(&dc.blocks, Pos::new(2, 1, 0)), None, "3rd chest in row must NOT double-pair with middle chest!");

            let mut cc = BTreeMap::new();
            let mut p_left = BTreeMap::new();
            p_left.insert("facing".into(), "north".into());
            p_left.insert("type".into(), "left".into());
            let mut p_right = BTreeMap::new();
            p_right.insert("facing".into(), "north".into());
            p_right.insert("type".into(), "right".into());
            cc.insert(Pos::new(0, 1, 0), Block::custom("chest", p_left));
            cc.insert(Pos::new(1, 1, 0), Block::custom("chest", p_right));
            assert_eq!(double_chest_partner(&cc, Pos::new(0, 1, 0)), Some(Pos::new(1, 1, 0)));
            assert_eq!(double_chest_partner(&cc, Pos::new(1, 1, 0)), Some(Pos::new(0, 1, 0)));

            let mut hmc = Circuit::new("hmcart_partner_chest");
            hmc.set(Pos::new(0, 0, 0), Block::solid());
            hmc.set(Pos::new(0, 1, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            hmc.set(Pos::new(0, 2, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            hmc.set(Pos::new(1, 2, 0), Block::Container { kind: ContainerKind::Chest, signal: 0, items: 0 });
            let mut inv_b = Inventory::new(27);
            inv_b.set_slot(0, Some(ItemStack::new("diamond", 3)));
            hmc.set_inventory(Pos::new(1, 2, 0), inv_b);
            hmc.add_entity([0.5, 1.0625, 0.5], [0.0, 0.0, 0.0], EntityKind::Minecart { axis: RailAxis::EastWest, variant: MinecartKind::Hopper, inventory: Some(Inventory::new(5)), fuse: None });
            let mut hmsim = Simulator::from_circuit_version(&hmc, MinecraftVersion::Java1_21_4);
            hmsim.step_ticks(3);
            let pulled = match &hmsim.entities[0].kind {
                EntityKind::Minecart { inventory: Some(inv), .. } => inv.count_item("diamond"),
                _ => 0,
            };
            assert!(pulled >= 1, "Hopper Minecart must pull from Double Chest partner even when directly-above chest has no inventory entry!");

            let mut dr = Circuit::new("ascending_detector_rail");
            dr.set(Pos::new(0, 0, 0), Block::solid());
            dr.set(Pos::new(1, 0, 0), Block::solid());
            dr.set(Pos::new(0, 1, 0), Block::Rail { kind: RailKind::Detector, axis: RailAxis::AscendingEast, powered: false });
            dr.set(Pos::new(1, 1, 0), Block::Comparator { facing: Dir::East, mode: ComparatorMode::Compare, output: 0 });
            let mut cm_inv = Inventory::new(27);
            cm_inv.set_slot(0, Some(ItemStack::new("diamond", 64)));
            dr.add_entity([0.5, 1.55, 0.5], [0.0, 0.0, 0.0], EntityKind::Minecart { axis: RailAxis::AscendingEast, variant: MinecartKind::Chest, inventory: Some(cm_inv), fuse: None });
            dr.add_output("CART_SS", Pos::new(1, 1, 0), PortKind::Analog);
            let mut drsim = Simulator::from_circuit_version(&dr, MinecraftVersion::Java1_21_4);
            drsim.step_ticks(4);
            assert!(drsim.read_output("CART_SS").unwrap_or(0) >= 1, "Ascending Detector Rail must read Minecart at y+0.55!");
        }

        // 8. P1 #9/#10/#11/#13/#14/#15 & P2 #18: Fuel Burns, Wet Sponge+Bucket, Cauldron Rain,
        //    Iron Golem 0.7 Width, Pale Garden Gate, Creaking Heart, Custom DaylightDetector, FenceGate 1.5!
        {
            assert_eq!(fuel_burn_ticks_in("bamboo", MinecraftVersion::Java1_21_4.rules()), 50);
            assert_eq!(fuel_burn_ticks_in("white_carpet", MinecraftVersion::Java1_21_4.rules()), 67);
            assert_eq!(fuel_burn_ticks_in("scaffolding", MinecraftVersion::Java1_21_4.rules()), 50);
            assert_eq!(fuel_burn_ticks_in("scaffolding", MinecraftVersion::Bedrock1_21.rules()), 400);

            let mut ws = Circuit::new("wet_sponge_bucket");
            ws.set(Pos::new(0, 0, 0), Block::solid());
            ws.set(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Furnace, signal: 0, items: 0 });
            let mut finv = Inventory::new(3);
            finv.set_slot(0, Some(ItemStack::new("wet_sponge", 1)));
            finv.set_slot(1, Some(ItemStack::new("coal", 1)));
            ws.set_inventory(Pos::new(0, 1, 0), finv);
            let mut wsim = Simulator::from_circuit_version(&ws, MinecraftVersion::Java1_21_4);
            wsim.step_ticks(2);
            wsim.inventories.get_mut(&Pos::new(0, 1, 0)).unwrap().set_slot(1, Some(ItemStack::with_max_stack("bucket", 1, 16)));
            wsim.step_ticks(205);
            let f_after = wsim.inventories.get(&Pos::new(0, 1, 0)).unwrap();
            assert_eq!(f_after.slots[2].as_ref().map(|s| s.item.as_str()), Some("sponge"), "wet_sponge must smelt to sponge!");
            assert_eq!(f_after.slots[1].as_ref().map(|s| s.item.as_str()), Some("water_bucket"), "Smelting wet_sponge with empty bucket in slot 1 MUST fill water_bucket!");

            let mut rc = Circuit::new("rain_cauldron");
            rc.set_environment(WorldEnvironment {
                weather: Weather::Rain,
                random_tick_speed: 4096,
                ..WorldEnvironment::default()
            });
            rc.set(Pos::new(0, 0, 0), Block::solid());
            rc.set(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Cauldron, signal: 0, items: 0 });
            // Roofed cauldron at (2,1,0) MUST NOT fill from rain!
            rc.set(Pos::new(2, 0, 0), Block::solid());
            rc.set(Pos::new(2, 1, 0), Block::Container { kind: ContainerKind::Cauldron, signal: 0, items: 0 });
            rc.set(Pos::new(2, 3, 0), Block::solid());
            let mut rsim = Simulator::from_circuit_version(&rc, MinecraftVersion::Java1_21_4);
            rsim.step_ticks(4);
            let lvl = match rsim.blocks.get(&Pos::new(0, 1, 0)) {
                Some(Block::Container { signal, .. }) => *signal,
                _ => 0,
            };
            let roofed_lvl = match rsim.blocks.get(&Pos::new(2, 1, 0)) {
                Some(Block::Container { signal, .. }) => *signal,
                _ => 0,
            };
            assert!(lvl >= 1, "Open-sky rain must fill Cauldron! signal={}", lvl);
            assert_eq!(roofed_lvl, 0, "Roofed Cauldron must NOT fill from rain!");

            assert!((MobKind::IronGolem.half_width() - 0.7).abs() < 1e-6);
            assert_eq!(Block::FenceGate { open: false }.collision_y_range(), Some((0.0, 1.5)));
            assert!(MinecraftVersion::Java1_21_4.rules().has_pale_garden);
            assert!(!MinecraftVersion::Java1_21.rules().has_pale_garden);
            let mut ch_props = BTreeMap::new();
            ch_props.insert("creaking_heart_state".into(), "awake".into());
            assert_eq!(Block::custom("creaking_heart", ch_props).analog_output(), Some(15));

            let mut dd = Circuit::new("custom_daylight_detector");
            dd.set_environment(WorldEnvironment { time_of_day: 6000, weather: Weather::Clear, ..WorldEnvironment::default() });
            dd.set(Pos::new(0, 0, 0), Block::solid());
            dd.set(Pos::new(1, 0, 0), Block::solid());
            let mut ddp = BTreeMap::new();
            ddp.insert("inverted".into(), "false".into());
            ddp.insert("power".into(), "0".into());
            dd.set(Pos::new(0, 1, 0), Block::custom("daylight_detector", ddp));
            dd.set(Pos::new(1, 1, 0), Block::dust());
            dd.add_output("DUST_SS", Pos::new(1, 1, 0), PortKind::Analog);
            let mut ddsim = Simulator::from_circuit_version(&dd, MinecraftVersion::Java1_21_4);
            ddsim.step_ticks(2);
            assert_eq!(ddsim.read_output("DUST_SS"), Some(15), "Custom daylight_detector at noon must emit SS=15 into adjacent dust!");
        }
    }

    #[test]
    fn test_wave10_parity_and_3_new_templates() {
        use crate::library::*;
        use crate::sim::{SimEvent, Simulator};
        use crate::storage::{brew_recipe, Inventory, ItemStack};
        use crate::types::*;
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{analyze_world_logic, Dimension, WorldEnvironment};
        use std::collections::BTreeMap;

        // 1. Template #74: Automatic Multi-Stage Brewing Stand Potion Brewer (`auto_brewing_station`)
        //    Stage 1 (400 GT): water_bottle + nether_wart -> awkward_potion
        //    Stage 2 (800+ GT): awkward_potion + sugar -> swiftness_potion
        //    DRAIN=1 unlocks bottom hopper -> drains 3x swiftness_potion into Barrel (4,1,2) & pulses Observer!
        {
            assert_eq!(brew_recipe("water_bottle", "nether_wart").as_deref(), Some("awkward_potion"));
            assert_eq!(brew_recipe("awkward_potion", "sugar").as_deref(), Some("swiftness_potion"));
            assert_eq!(brew_recipe("swiftness_potion", "gunpowder").as_deref(), Some("splash_swiftness_potion"));
            assert_eq!(brew_recipe("splash_swiftness_potion", "dragon_breath").as_deref(), Some("lingering_swiftness_potion"));

            let brewer = get_template("auto_brewing_station").unwrap();
            let mut bsim = Simulator::from_circuit_version(&brewer, MinecraftVersion::Java1_21_4).with_events(true);
            bsim.step_ticks(405);
            let s1 = bsim.inventories.get(&Pos::new(3, 2, 2)).unwrap();
            assert_eq!(
                s1.slots[0].as_ref().map(|s| s.item.as_str()),
                Some("awkward_potion"),
                "Stage 1 (400 GT) must brew water_bottle + nether_wart -> awkward_potion! inv={:?}",
                s1.slots
            );
            bsim.step_ticks(420);
            let s2 = bsim.inventories.get(&Pos::new(3, 2, 2)).unwrap();
            assert_eq!(
                s2.slots[0].as_ref().map(|s| s.item.as_str()),
                Some("swiftness_potion"),
                "Stage 2 (800+ GT) must drop sugar from Top Hopper and brew swiftness_potion! inv={:?}",
                s2.slots
            );
            bsim.set_input("DRAIN", 1).unwrap();
            bsim.step_ticks(40);
            let out_cnt = bsim.inventories.get(&Pos::new(4, 1, 2)).map(|i| i.count_item("swiftness_potion")).unwrap_or(0);
            assert_eq!(out_cnt, 3, "DRAIN=1 must drain all 3 swiftness_potions into Output Barrel!");
            assert!(
                bsim.events.iter().any(|e| matches!(e, SimEvent::ObserverPulse { pos, .. } if *pos == Pos::new(3, 2, 3))),
                "Observer watching Brewing Stand must pulse when has_bottle_0..2 flips true -> false!"
            );

            // Dragon's Breath leaves empty glass_bottle in slot 3 which bottom Hopper extracts!
            let mut db = Circuit::new("dragon_breath_remainder");
            db.set(Pos::new(1, 2, 1), Block::custom("brewing_stand", BTreeMap::new()));
            let mut dinv = Inventory::new(5);
            dinv.set_slot(0, Some(ItemStack::with_max_stack("splash_swiftness_potion", 1, 1)));
            dinv.set_slot(3, Some(ItemStack::new("dragon_breath", 1)));
            dinv.set_slot(4, Some(ItemStack::new("blaze_powder", 1)));
            db.set_inventory(Pos::new(1, 2, 1), dinv);
            db.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: true });
            db.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
            db.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::East, powered: true });
            db.add_input("LOCK", Pos::new(0, 1, 1), PortKind::Digital);
            let mut dbsim = Simulator::from_circuit_version(&db, MinecraftVersion::Java1_21_4);
            dbsim.step_ticks(405);
            let bstand_inv = dbsim.inventories.get(&Pos::new(1, 2, 1)).unwrap();
            assert_eq!(bstand_inv.slots[0].as_ref().map(|s| s.item.as_str()), Some("lingering_swiftness_potion"));
            assert_eq!(bstand_inv.slots[3].as_ref().map(|s| s.item.as_str()), Some("glass_bottle"), "dragon_breath MUST leave glass_bottle in slot 3!");
            dbsim.set_input("LOCK", 0).unwrap();
            dbsim.step_ticks(30);
            let h_inv = dbsim.inventories.get(&Pos::new(1, 1, 1)).unwrap();
            assert_eq!(h_inv.count_item("lingering_swiftness_potion"), 1);
            assert_eq!(h_inv.count_item("glass_bottle"), 1, "Bottom Hopper MUST extract spent glass_bottle from Brewing Stand slot 3!");
        }

        // 2. Template #75: High-Speed Diagonal Piston Bolt (`diagonal_piston_bolt_segment`) + Diagonal Speed > 0.50 blk/GT!
        {
            let bolt = get_template("diagonal_piston_bolt_segment").unwrap();
            let mut psim = Simulator::from_circuit_version(&bolt, MinecraftVersion::Java1_21_4);
            psim.set_input("LAUNCH", 1).unwrap();
            let mut peak_diag_spd = 0.0_f64;
            for _ in 0..45 {
                psim.step_tick();
                if let Some(cart) = psim.entities.first() {
                    let spd = (cart.vel[0] * cart.vel[0] + cart.vel[2] * cart.vel[2]).sqrt();
                    if cart.pos[0] >= 3.0 && cart.pos[2] >= 3.0 {
                        peak_diag_spd = peak_diag_spd.max(spd);
                    }
                }
            }
            assert!(
                peak_diag_spd > 0.50,
                "Diagonal curved-rail piston bolt must exceed 0.50 blk/GT (>10 bps) in vanilla 1.21.4! peak={:.4} cart={:?}",
                peak_diag_spd,
                psim.entities.first(),
            );
            assert_eq!(
                psim.read_output("ARRIVED"),
                Some(1),
                "Diagonal Piston Bolt Minecart must arrive at Detector Rail (7,1,5) and latch ARRIVED=1! cart={:?}",
                psim.entities.first()
            );
        }

        // 3. Template #76: 3-Slice 1-Wide Multi-Item Sorter (`multi_item_sorter_mis_1wide`)!
        {
            let mis = get_template("multi_item_sorter_mis_1wide").unwrap();
            let mut msim = Simulator::from_circuit_version(&mis, MinecraftVersion::Java1_21_4);
            msim.step_ticks(160);
            // Classic ImpulseSV buffers up to 1 item in the locked lower hopper once the filter drops back to 45!
            for &(z, item) in &[(2, "diamond"), (3, "iron_ingot"), (4, "redstone")] {
                let in_barrel = msim.inventories.get(&Pos::new(0, 2, z)).map(|i| i.count_item(item)).unwrap_or(0);
                let in_lower = msim.inventories.get(&Pos::new(1, 2, z)).map(|i| i.count_item(item)).unwrap_or(0);
                assert!(in_barrel >= 1, "Slice z={} Barrel must receive >=1 {}! got {}", z, item, in_barrel);
                assert_eq!(in_barrel + in_lower, 2, "Slice z={} Barrel+LowerHopper must capture all 2 {}!", z, item);
            }
            assert_eq!(msim.inventories.get(&Pos::new(0, 3, 6)).map(|i| i.count_item("cobblestone")), Some(2), "Overflow Barrel must collect 2 unmatched cobblestone!");
            // Verify zero filter drain / crosstalk across all 3 slices
            for z in 2..=4 {
                assert_eq!(msim.inventories.get(&Pos::new(1, 3, z)).map(|i| i.total_items()), Some(45), "Filter hopper at z={} must stay locked at 45 items!", z);
            }
        }

        // 4. Fluid Parity: Floating Water Vertical-Only Column + Falling Water Horizontal Fallback + 2x2 Infinite Source on level==8 + Nether Lava 4-Slope!
        {
            // 4a. Water source at (2, 4, 2) over Air, walled in on its own level (a source also runs off to the sides):
            // the falling water below it goes DOWN only and NEVER spreads in mid-air at y=3!
            let mut fw = Circuit::new("floating_water_column");
            fw.set(Pos::new(2, 0, 2), Block::solid());
            fw.set(Pos::new(2, 4, 2), Block::Fluid { kind: FluidKind::Water, level: 0 });
            for d in Dir::HORIZONTAL {
                fw.set(Pos::new(2, 4, 2).offset(d), Block::solid());
            }
            let mut fsim = Simulator::from_circuit_version(&fw, MinecraftVersion::Java1_21_4);
            fsim.step_ticks(25);
            assert!(matches!(fsim.blocks.get(&Pos::new(2, 3, 2)), Some(Block::Fluid { kind: FluidKind::Water, level: 8 })));
            assert!(fsim.blocks.get(&Pos::new(3, 3, 2)).is_none(), "Floating falling water at y=3 must NOT spread sideways into mid-air!");

            // 4b. 2x2 Infinite Water Source converting a falling water cell (`level==8`) over solid floor!
            let mut iw = Circuit::new("inf_water_on_falling");
            for x in 0..=3 {
                for z in 0..=3 {
                    iw.set(Pos::new(x, 0, z), Block::solid());
                    iw.set(Pos::new(x, 1, z), Block::solid());
                    if x == 0 || x == 3 || z == 0 || z == 3 {
                        iw.set(Pos::new(x, 2, z), Block::solid());
                    }
                }
            }
            iw.set(Pos::new(1, 2, 1), Block::Fluid { kind: FluidKind::Water, level: 0 });
            iw.set(Pos::new(2, 2, 2), Block::Fluid { kind: FluidKind::Water, level: 0 });
            iw.set(Pos::new(1, 2, 2), Block::Fluid { kind: FluidKind::Water, level: 8 });
            let mut isim = Simulator::from_circuit_version(&iw, MinecraftVersion::Java1_21_4);
            isim.step_ticks(6);
            assert!(
                matches!(isim.blocks.get(&Pos::new(1, 2, 2)), Some(Block::Fluid { kind: FluidKind::Water, level: 0 })),
                "2x2 Water source MUST convert falling water (level==8) on solid floor into source (level==0)! got {:?}",
                isim.blocks.get(&Pos::new(1, 2, 2))
            );
        }

        // 5. `pop_unsupported_dependents` on Custom carpet/lantern/wall_torch/button + `>12` piston `to_destroy` + Custom `slime_block` + Custom `copper_chest`/`shelf`!
        {
            let mut pc = Circuit::new("custom_dependents_and_slime");
            for x in 0..=4 {
                pc.set(Pos::new(x, 0, 0), Block::solid());
            }
            pc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
            pc.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: true, extended: true });
            pc.set(Pos::new(2, 1, 0), Block::PistonHead { facing: Dir::East, sticky: true });
            pc.set(Pos::new(3, 1, 0), Block::solid());
            pc.set(Pos::new(3, 2, 0), Block::custom("red_carpet", BTreeMap::new()));
            pc.add_input("HOLD", Pos::new(0, 1, 0), PortKind::Digital);
            let mut psim = Simulator::from_circuit_version(&pc, MinecraftVersion::Java1_21_4);
            psim.set_input("HOLD", 0).unwrap();
            psim.step_ticks(4);
            assert!(
                psim.blocks.get(&Pos::new(3, 2, 0)).is_none(),
                "Custom red_carpet must pop when its supporting solid block is pulled away! got {:?}",
                psim.blocks.get(&Pos::new(3, 2, 0))
            );

            // Custom slime_block stickiness + Custom copper_chest & oak_shelf analog output
            let cslime = Block::custom("slime_block", BTreeMap::new());
            assert!(cslime.is_slime_sticky() && cslime.is_sticky_block());
            let mut cchest_inv = Inventory::new(27);
            cchest_inv.set_slot(0, Some(ItemStack::new("copper_ingot", 64)));
            assert!(Block::custom("copper_chest", BTreeMap::new()).analog_output_with_inv(Some(&cchest_inv)).unwrap_or(0) >= 1);
            let mut sh_inv = Inventory::new(3);
            sh_inv.set_slot(0, Some(ItemStack::new("diamond", 1)));
            sh_inv.set_slot(2, Some(ItemStack::new("emerald", 1)));
            assert_eq!(Block::custom("oak_shelf", BTreeMap::new()).analog_output_with_inv(Some(&sh_inv)), Some(5));
        }

        // 6. Arrow Swept Target + Wooden Button Press + Stuck Trident Falls When Trapdoor Opens!
        {
            let mut ac = Circuit::new("arrow_swept_and_trident_trapdoor");
            for x in 0..=4 {
                ac.set(Pos::new(x, 0, 0), Block::solid());
            }
            ac.set(Pos::new(2, 1, 0), Block::Button { attached: Dir::Down, wood: true, powered: false });
            ac.set(Pos::new(4, 1, 0), Block::Target { power: 0 });
            ac.add_entity([0.5, 1.45, 0.5], [2.2, 0.0, 0.0], EntityKind::Arrow { stuck: false });
            // Stuck Trident resting on closed Trapdoor at (1, 3, 2)
            ac.set(Pos::new(1, 0, 2), Block::solid());
            ac.set(Pos::new(1, 3, 2), Block::Trapdoor { open: false });
            ac.set(Pos::new(0, 3, 2), Block::Lever { attached: Dir::East, powered: false });
            ac.add_entity([1.5, 3.20, 2.5], [0.0, 0.0, 0.0], EntityKind::Projectile { kind: ProjectileKind::Trident, stuck: true });
            ac.add_input("OPEN_TD", Pos::new(0, 3, 2), PortKind::Digital);

            let mut asim = Simulator::from_circuit_version(&ac, MinecraftVersion::Java1_21_4);
            asim.step_ticks(3);
            assert!(
                matches!(asim.blocks.get(&Pos::new(2, 1, 0)), Some(Block::Button { powered: true, .. })),
                "Fast Arrow swept raycast must press Wooden Button!"
            );
            assert!(
                matches!(asim.blocks.get(&Pos::new(4, 1, 0)), Some(Block::Target { power }) if *power > 0),
                "Fast Arrow swept raycast must hit Target block without tunneling!"
            );
            asim.set_input("OPEN_TD", 1).unwrap();
            asim.step_ticks(8);
            let tr = asim.entities.iter().find(|e| matches!(e.kind, EntityKind::Projectile { kind: ProjectileKind::Trident, .. })).unwrap();
            assert!(tr.pos[1] < 2.8, "Stuck Trident must unstick & fall when supporting Trapdoor opens! y={:.2}", tr.pos[1]);
        }

        // 7. World-Logic PackedIce/BlueIce Spawn + Custom DaylightDetector + Powder Snow MagmaCube 5x Freeze + Overworld Night Bee Shelter + Creaking Heart Distance SS + Witch Loot!
        {
            let mut ice_c = Circuit::new("ice_spawn_check");
            ice_c.set(Pos::new(1, 0, 1), Block::Solid { material: Material::BlueIce });
            let env = WorldEnvironment { time_of_day: 18000, ..WorldEnvironment::default() };
            let wl = analyze_world_logic(&ice_c, MinecraftVersion::Java1_21_4, &env);
            assert!(
                wl.spawn_cells.iter().any(|c| c.pos == Pos::new(1, 1, 1)),
                "BlueIce must be a valid mob-spawning surface in world_logic!"
            );

            // Creaking Heart distance-scaled Comparator output
            let mut ch_near = BTreeMap::new();
            ch_near.insert("creaking_heart_state".into(), "awake".into());
            ch_near.insert("creaking_distance".into(), "0".into());
            let mut ch_far = BTreeMap::new();
            ch_far.insert("creaking_heart_state".into(), "awake".into());
            ch_far.insert("creaking_distance".into(), "16".into());
            assert_eq!(Block::custom("creaking_heart", ch_near).analog_output(), Some(15));
            assert_eq!(Block::custom("creaking_heart", ch_far).analog_output(), Some(8));

            // Witch 7-item loot table
            let witch_drops = MobKind::Witch.death_loot(false, false);
            assert_eq!(witch_drops.len(), 7, "Witch death drops must cover all 7 vanilla items!");

            // MagmaCube 5x freeze damage in Powder Snow + Burning mob melts Powder Snow
            let mut ps = Circuit::new("powder_snow_parity");
            ps.set(Pos::new(1, 0, 1), Block::solid());
            ps.set(Pos::new(1, 1, 1), Block::custom("powder_snow", BTreeMap::new()));
            ps.add_entity([1.5, 1.1, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::MagmaCube, health: 16.0, max_health: 16.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            ps.set(Pos::new(4, 0, 1), Block::solid());
            ps.set(Pos::new(4, 1, 1), Block::custom("powder_snow", BTreeMap::new()));
            ps.add_entity([4.5, 1.1, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 40,
            });
            let mut pssim = Simulator::from_circuit_version(&ps, MinecraftVersion::Java1_21_4);
            pssim.step_ticks(2);
            assert!(pssim.blocks.get(&Pos::new(4, 1, 1)).is_none(), "Burning mob must melt powder_snow!");
            pssim.step_ticks(190);
            let mc_hp = match pssim.entities[0].kind { EntityKind::Mob { health, .. } => health, _ => 16.0 };
            assert!(mc_hp <= 11.0, "MagmaCube must take 5x freeze damage (5 HP per 40 GT) in powder_snow! hp={}", mc_hp);

            // Overworld night Bee does NOT pollinate; Nether Bee pollinates 24/7!
            let mut bee_ow = Circuit::new("bee_night");
            bee_ow.set_environment(WorldEnvironment { dimension: Dimension::Overworld, time_of_day: 16000, ..WorldEnvironment::default() });
            bee_ow.set(Pos::new(1, 0, 1), Block::solid());
            bee_ow.set(Pos::new(2, 0, 1), Block::custom("grass_block", BTreeMap::new()));
            bee_ow.set(Pos::new(2, 1, 1), Block::custom("poppy", BTreeMap::new()));
            let mut hp = BTreeMap::new();
            hp.insert("honey_level".into(), "0".into());
            bee_ow.set(Pos::new(1, 1, 1), Block::custom("beehive", hp.clone()));
            bee_ow.add_entity([1.5, 2.2, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Bee, health: 10.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let mut bee_ne = bee_ow.clone();
            bee_ne.set_environment(WorldEnvironment { dimension: Dimension::Nether, time_of_day: 16000, ..WorldEnvironment::default() });
            let mut sow = Simulator::from_circuit_version(&bee_ow, MinecraftVersion::Java1_21_4);
            let mut sne = Simulator::from_circuit_version(&bee_ne, MinecraftVersion::Java1_21_4);
            sow.step_ticks(120);
            sne.step_ticks(120);
            let hl_ow = match sow.blocks.get(&Pos::new(1, 1, 1)) {
                Some(Block::Custom { props, .. }) => props.get("honey_level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0),
                _ => 0,
            };
            let hl_ne = match sne.blocks.get(&Pos::new(1, 1, 1)) {
                Some(Block::Custom { props, .. }) => props.get("honey_level").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0),
                _ => 0,
            };
            assert_eq!(hl_ow, 0, "Overworld Bee at night (time=16000) must shelter and NOT add honey!");
            assert!(hl_ne >= 1, "Nether Bee must pollinate 24/7 regardless of time_of_day!");
        }

        // 8. Custom Sculk Sensor + Shrieker `can_summon=false` Guard & 90-GT Cooldown!
        {
            let mut sc = Circuit::new("custom_sculk_and_shrieker");
            for x in 0..=4 {
                sc.set(Pos::new(x, 0, 0), Block::solid());
            }
            sc.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            sc.set(Pos::new(1, 1, 0), Block::NoteBlock { note: 0, powered: false });
            sc.set(Pos::new(3, 1, 0), Block::custom("sculk_sensor", BTreeMap::new()));
            let mut sp = BTreeMap::new();
            sp.insert("can_summon".into(), "false".into());
            sc.set(Pos::new(4, 1, 0), Block::custom("sculk_shrieker", sp));
            sc.add_input("RING", Pos::new(0, 1, 0), PortKind::Digital);
            let mut ssim = Simulator::from_circuit_version(&sc, MinecraftVersion::Java1_21_4);
            ssim.set_input("RING", 1).unwrap();
            ssim.step_ticks(8);
            let sensor_pwr = match ssim.blocks.get(&Pos::new(3, 1, 0)) {
                Some(Block::Custom { props, .. }) => props.get("power").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0),
                _ => 0,
            };
            assert!(sensor_pwr > 0, "Custom sculk_sensor must receive vibrations and update power prop!");
            let has_warden = ssim.entities.iter().any(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Warden, .. }));
            assert!(!has_warden, "Sculk Shrieker with can_summon=false must NEVER spawn a Warden!");
        }
    }

    #[test]
    fn test_wave11_parity_and_3_new_templates() {
        use crate::library::get_template;
        use crate::mechanics::note_block_instrument_v;
        use crate::sim::Simulator;
        use crate::storage::Inventory;
        use crate::types::*;
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{analyze_world_logic, Dimension, Weather, WorldEnvironment};
        use std::collections::BTreeMap;

        // 1. Template #79: Level-4 Beacon Pyramid + Stained Glass Tint + Nether Bedrock Bypass + Tinted Glass Block + Note Block 25-Pitch & Instruments!
        {
            let bp = get_template("beacon_pyramid_chime_sequencer").unwrap();
            let wl = analyze_world_logic(&bp, MinecraftVersion::Java1_21_4, &WorldEnvironment::default());
            assert_eq!(wl.beacons.len(), 1, "Must detect 1 Beacon");
            assert_eq!(wl.beacons[0].level, 4, "9x9..3x3 pyramid must be Level 4!");
            assert!(wl.beacons[0].beam_clear, "Light Blue Stained Glass must NOT block Beacon beam!");
            assert_eq!(wl.beacons[0].tint.as_deref(), Some("light_blue"));
            assert_eq!(wl.beacons[0].range, 50);
            assert_eq!(wl.beacons[0].effect_duration_gt, 340);

            // Bedrock bypasses Beacon beam; Tinted Glass blocks it!
            let mut bp_bed = bp.clone();
            bp_bed.set(Pos::new(4, 7, 4), Block::Solid { material: Material::Bedrock });
            let wl_bed = analyze_world_logic(&bp_bed, MinecraftVersion::Java1_21_4, &WorldEnvironment::default());
            assert!(wl_bed.beacons[0].beam_clear, "Nether-roof Bedrock MUST bypass Beacon sky check!");

            let mut bp_tint = bp.clone();
            bp_tint.set(Pos::new(4, 7, 4), Block::custom("tinted_glass", BTreeMap::new()));
            let wl_tint = analyze_world_logic(&bp_tint, MinecraftVersion::Java1_21_4, &WorldEnvironment::default());
            assert!(!wl_tint.beacons[0].beam_clear, "Tinted Glass MUST block Beacon beam!");

            // Simulate 80 GT for Beacon Haste II + Chime Sequencer preserving exact 4 non-zero pitches (6, 10, 13, 18)!
            let mut sim = Simulator::from_circuit_version(&bp, MinecraftVersion::Java1_21_4);
            sim.record_trace = true;
            sim.set_input("CHIME", 1).unwrap();
            sim.step_ticks(80);
            assert_eq!(sim.read_output("DONE"), Some(1), "Chime sequencer must reach DONE lamp!");
            assert!(
                sim.active_effects.iter().any(|e| e.kind == "haste" && e.amplifier == 1 && e.ticks_left > 300),
                "Level-4 Beacon must grant Haste II (amplifier=1) at GT 80! effects={:?}",
                sim.active_effects
            );
            let note_evs: Vec<&str> = sim
                .trace
                .iter()
                .filter(|e| e.kind == "note_block")
                .map(|e| e.detail.as_str())
                .collect();
            assert_eq!(
                note_evs,
                vec![
                    "instrument=bit note=6",
                    "instrument=hat note=10",
                    "instrument=bass note=13",
                    "instrument=bell note=18",
                ],
                "FastGrid must preserve all 4 non-zero pitches & instruments! trace={:?}",
                note_evs
            );

            // tune_note_block wraps 24 -> 0 and player_head -> custom_head
            let mut nb_c = Circuit::new("nb_tune_and_head");
            nb_c.set(Pos::new(0, 0, 0), Block::Solid { material: Material::EmeraldBlock });
            nb_c.set(Pos::new(0, 1, 0), Block::NoteBlock { note: 24, powered: false });
            nb_c.set(Pos::new(0, 2, 0), Block::custom("player_head", BTreeMap::new()));
            assert_eq!(
                note_block_instrument_v(&nb_c.blocks, Pos::new(0, 1, 0), MinecraftVersion::Java1_21_4.rules()),
                "custom_head"
            );
            let mut nb_sim = Simulator::from_circuit_version(&nb_c, MinecraftVersion::Java1_21_4);
            assert_eq!(nb_sim.tune_note_block(Pos::new(0, 1, 0)), Some(0), "Note 24 must wrap to 0!");
        }

        // 2. Conduit 3x3x3 Water + 42 Prismarine Frame -> Conduit Power + Hostile 4-HP Attack!
        {
            let mut cc = Circuit::new("conduit_42");
            for x in 0..=6 {
                for y in 0..=6 {
                    for z in 0..=6 {
                        if (2..=4).contains(&x) && (2..=4).contains(&y) && (2..=4).contains(&z) {
                            cc.set(Pos::new(x, y, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
                        }
                    }
                }
            }
            // Place 3 full 5x5 orthogonal prismarine rings around (3,3,3) -> 42 frame blocks!
            for d in -2..=2i32 {
                for s in [-2i32, 2i32] {
                    cc.set(Pos::new(3 + d, 3 + s, 3), Block::custom("prismarine", BTreeMap::new()));
                    cc.set(Pos::new(3 + s, 3 + d, 3), Block::custom("prismarine", BTreeMap::new()));
                    cc.set(Pos::new(3 + d, 3, 3 + s), Block::custom("prismarine", BTreeMap::new()));
                    cc.set(Pos::new(3 + s, 3, 3 + d), Block::custom("prismarine", BTreeMap::new()));
                    cc.set(Pos::new(3, 3 + d, 3 + s), Block::custom("prismarine", BTreeMap::new()));
                    cc.set(Pos::new(3, 3 + s, 3 + d), Block::custom("prismarine", BTreeMap::new()));
                }
            }
            cc.set(Pos::new(3, 3, 3), Block::custom("conduit", BTreeMap::new()));
            cc.waterlog(Pos::new(3, 3, 3));
            cc.add_entity([3.5, 4.1, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Drowned, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let wl = analyze_world_logic(&cc, MinecraftVersion::Java1_21_4, &WorldEnvironment::default());
            assert_eq!(wl.conduits.len(), 1);
            assert!(wl.conduits[0].active && wl.conduits[0].attacks_hostiles, "42-block Conduit must be active and attack hostiles! {:?}", wl.conduits[0]);
            let mut csim = Simulator::from_circuit_version(&cc, MinecraftVersion::Java1_21_4);
            csim.step_ticks(40);
            assert!(csim.active_effects.iter().any(|e| e.kind == "conduit_power"), "Conduit must grant conduit_power!");
            let hp = match csim.entities[0].kind { EntityKind::Mob { health, .. } => health, _ => 20.0 };
            assert!(hp <= 16.0, "42-frame Conduit must deal 4 HP attack to wet hostile mob! hp={}", hp);
        }

        // 3. Template #77: Sculk Catalyst XP Farm (Trident Killer interception, 8-GT bloom & Sculk conversion!)
        {
            let sc = get_template("sculk_catalyst_xp_farm").unwrap();
            let mut ssim = Simulator::from_circuit_version(&sc, MinecraftVersion::Java1_21_4);
            ssim.set_input("TRIGGER", 1).unwrap();
            ssim.step_ticks(8);
            assert_eq!(ssim.read_output("BLOOM_SEEN"), Some(1), "Catalyst bloom=true must toggle Observer -> BLOOM_SEEN bulb ON at GT 8!");
            ssim.step_ticks(16);
            assert_eq!(ssim.read_output("BLOOM_SEEN"), Some(0), "8-GT SculkCatalystReset (bloom=false) must toggle BLOOM_SEEN bulb OFF by GT 24!");
            let sculk_cnt = ssim.blocks.values().filter(|b| matches!(b, Block::Custom { id, .. } if id == "sculk")).count();
            assert!(sculk_cnt >= 5, "Sculk Catalyst must convert stone bed to sculk blocks! got {}", sculk_cnt);
            let xp_orbs = ssim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::XpOrb { .. })).count();
            assert_eq!(xp_orbs, 0, "Catalyst must intercept Blaze XP instead of dropping XP orbs!");

            // Java 8-block vs Bedrock 10-block Sculk Catalyst radius parity!
            let mut rad_c = Circuit::new("catalyst_radius_check");
            for x in 0..=10 {
                rad_c.set(Pos::new(x, 0, 0), Block::Solid { material: Material::Stone });
            }
            rad_c.set(Pos::new(0, 1, 0), Block::custom("sculk_catalyst", BTreeMap::new()));
            // Flush magma_block at (9,0,0) with adjacent Stone at (8,0,0) & (10,0,0); dist = 9.0 (outside Java 8, inside Bedrock 10!)
            rad_c.set(Pos::new(9, 0, 0), Block::custom("magma_block", BTreeMap::new()));
            rad_c.add_entity([9.5, 1.05, 0.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Zombie, health: 1.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let mut s_java = Simulator::from_circuit_version(&rad_c, MinecraftVersion::Java1_21_4);
            let mut s_bed = Simulator::from_circuit_version(&rad_c, MinecraftVersion::Bedrock1_21);
            s_java.step_ticks(20);
            s_bed.step_ticks(20);
            let j_sculk = s_java.blocks.values().filter(|b| matches!(b, Block::Custom { id, .. } if id == "sculk")).count();
            let b_sculk = s_bed.blocks.values().filter(|b| matches!(b, Block::Custom { id, .. } if id == "sculk")).count();
            assert_eq!(j_sculk, 0, "Java Catalyst must NOT intercept mob death at distance 9 (>8)!");
            assert!(b_sculk >= 1, "Bedrock Catalyst MUST intercept mob death at distance 9 (<=10)!");
        }

        // 4. Template #78: Big Dripleaf Tilt Timer (10->10->100 GT) vs Redstone Head-Lock!
        {
            let dl = get_template("dripleaf_redstone_trap_timer").unwrap();
            let mut dsim = Simulator::from_circuit_version(&dl, MinecraftVersion::Java1_21_4);
            dsim.step_ticks(25);
            assert_eq!(dsim.read_output("TILT_SEEN"), Some(1), "Unlocked Dripleaf must tilt and trigger Observer!");
            assert_eq!(dsim.read_output("LOCKED_TILT"), Some(0), "Redstone-powered Dripleaf must stay head-locked at tilt=none!");
            let unlocked_y = dsim.entities[0].pos[1];
            let locked_y = dsim.entities[1].pos[1];
            assert!(unlocked_y < 2.5, "Zombie on unlocked Dripleaf must drop through full tilt! y={}", unlocked_y);
            assert!(locked_y >= 2.85, "Skeleton on locked Dripleaf must remain supported! y={}", locked_y);
        }

        // 5. Hopper Minecart 1-GT Multi-Item Suction, Java Furnace Minecart, Snow Golem Trail/Melt, End Crystal 6.0 Blast, Jukebox Torch & Circuit::translated Waterlogged!
        {
            // Hopper Minecart sucks multiple loose stacks in ONE single tick!
            let mut hm = Circuit::new("hm_multi_suck");
            hm.set(Pos::new(1, 0, 1), Block::solid());
            hm.set(Pos::new(1, 1, 1), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            hm.add_entity([1.5, 1.1, 1.5], [0.0, 0.0, 0.0], EntityKind::Minecart {
                variant: MinecartKind::Hopper, axis: RailAxis::EastWest, inventory: Some(Inventory::new(5)), fuse: None,
            });
            hm.add_entity([1.5, 2.05, 1.5], [0.0, 0.0, 0.0], EntityKind::Item { name: "diamond".into(), count: 4 });
            hm.add_entity([1.5, 2.05, 1.5], [0.0, 0.0, 0.0], EntityKind::Item { name: "emerald".into(), count: 4 });
            let mut hsim = Simulator::from_circuit_version(&hm, MinecraftVersion::Java1_21_4);
            hsim.step_tick();
            let total_sucked = match &hsim.entities[0].kind {
                EntityKind::Minecart { inventory: Some(inv), .. } => inv.total_items(),
                _ => 0,
            };
            assert_eq!(total_sucked, 8, "Hopper Minecart must suck ALL loose stacks in 1 single GT!");

            // Java Furnace Minecart fuel burn & push
            let mut fm = Circuit::new("furnace_cart");
            for x in 0..=4 {
                fm.set(Pos::new(x, 0, 0), Block::solid());
                fm.set(Pos::new(x, 1, 0), Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false });
            }
            fm.add_entity([1.5, 1.1, 0.5], [0.05, 0.0, 0.0], EntityKind::Minecart {
                variant: MinecartKind::Furnace, axis: RailAxis::EastWest, inventory: None, fuse: None,
            });
            let mut fsim = Simulator::from_circuit_version(&fm, MinecraftVersion::Java1_21_4);
            let fcart_id = fsim.entities[0].id;
            assert!(fsim.fuel_furnace_minecart(fcart_id, "coal"), "Java Furnace Minecart must accept coal!");
            fsim.step_ticks(12);
            assert!(fsim.entities[0].pos[0] > 2.5, "Fueled Furnace Minecart must propel East! x={}", fsim.entities[0].pos[0]);

            // Snow Golem Overworld snow trail + Nether heat melt + Blaze rain damage
            let mut sg = Circuit::new("snow_golem_trail");
            sg.set(Pos::new(1, 0, 1), Block::solid());
            sg.add_entity([1.5, 1.0, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::SnowGolem, health: 4.0, max_health: 4.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let mut sgsim = Simulator::from_circuit_version(&sg, MinecraftVersion::Java1_21_4);
            sgsim.step_ticks(2);
            assert!(matches!(sgsim.blocks.get(&Pos::new(1, 1, 1)), Some(Block::Custom { id, .. }) if id == "snow"), "Snow Golem must place snow trail in Overworld!");

            let mut sg_nether = sg.clone();
            sg_nether.set_environment(WorldEnvironment { dimension: Dimension::Nether, ..WorldEnvironment::default() });
            let mut sgn = Simulator::from_circuit_version(&sg_nether, MinecraftVersion::Java1_21_4);
            sgn.step_ticks(25);
            let sg_hp = match sgn.entities[0].kind { EntityKind::Mob { health, .. } => health, _ => 4.0 };
            assert!(sg_hp < 4.0, "Snow Golem must melt in the Nether! hp={}", sg_hp);

            let mut blz_rain = Circuit::new("blaze_rain");
            blz_rain.set_environment(WorldEnvironment { weather: Weather::Rain, ..WorldEnvironment::default() });
            blz_rain.set(Pos::new(1, 0, 1), Block::solid());
            blz_rain.add_entity([1.5, 1.0, 1.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Blaze, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let mut brsim = Simulator::from_circuit_version(&blz_rain, MinecraftVersion::Java1_21_4);
            brsim.step_ticks(25);
            let blz_hp = match brsim.entities[0].kind { EntityKind::Mob { health, .. } => health, _ => 20.0 };
            assert!(blz_hp < 20.0, "Blaze must take Overworld rain damage! hp={}", blz_hp);

            // End Crystal power-6.0 blast on arrow hit
            let mut ec = Circuit::new("end_crystal_blast");
            ec.set(Pos::new(2, 0, 2), Block::Obsidian);
            ec.set(Pos::new(3, 1, 2), Block::Solid { material: Material::Stone });
            ec.add_entity([2.5, 1.0, 2.5], [0.0, 0.0, 0.0], EntityKind::EndCrystal { show_bottom: true, beam_target: None });
            ec.add_entity([1.8, 1.5, 2.5], [0.9, 0.0, 0.0], EntityKind::Arrow { stuck: false });
            let mut ecsim = Simulator::from_circuit_version(&ec, MinecraftVersion::Java1_21_4);
            ecsim.step_ticks(4);
            assert!(
                !ecsim.explosions.is_empty() && ecsim.explosions[0].blocks_destroyed >= 1,
                "End Crystal must detonate with power 6.0 on Arrow hit! explosions={:?}",
                ecsim.explosions
            );
            assert!(matches!(ecsim.blocks.get(&Pos::new(2, 0, 2)), Some(Block::Obsidian)), "Obsidian base must survive End Crystal blast!");

            // Playing Jukebox inverts attached Redstone Torch
            let mut jb = Circuit::new("jukebox_torch");
            jb.set(Pos::new(1, 0, 1), Block::solid());
            jb.set(Pos::new(2, 0, 1), Block::solid());
            let mut jbp = BTreeMap::new();
            jbp.insert("has_record".into(), "true".into());
            jb.set(Pos::new(1, 1, 1), Block::custom("jukebox", jbp));
            jb.set(Pos::new(2, 1, 1), Block::Torch { attached: Dir::West, lit: true });
            let mut jsim = Simulator::from_circuit_version(&jb, MinecraftVersion::Java1_21_4);
            jsim.step_ticks(4);
            assert_eq!(jsim.blocks.get(&Pos::new(2, 1, 1)), Some(&Block::Torch { attached: Dir::West, lit: false }), "Playing Jukebox must invert attached Redstone Torch!");

            // Circuit::translated must translate waterlogged coordinates!
            let mut wl_c = Circuit::new("wl_shift");
            wl_c.set(Pos::new(1, 1, 1), Block::TopSlab);
            wl_c.waterlog(Pos::new(1, 1, 1));
            let shifted = wl_c.translated(5, 2, 3);
            assert!(shifted.waterlogged.contains(&Pos::new(6, 3, 4)), "Circuit::translated must preserve & shift waterlogged set!");
        }
    }

    #[test]
    fn test_wave12_allay_lightning_sponge_dispenser_kelp_ore_campfire_0tick() {
        use crate::library::*;
        use crate::sim::Simulator;
        use crate::storage::{Inventory, ItemStack};
        use crate::types::*;
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{Dimension, WorldEnvironment};
        use std::collections::BTreeMap;

        // 1. Template #80: Allay Non-Stackable Item Sorter (exact held-item filter + rising-edge 600-GT Note Block binding!)
        {
            let sorter = get_template("allay_nonstackable_sorter").unwrap();
            let mut sim = Simulator::from_circuit_version(&sorter, MinecraftVersion::Java1_21_4);
            sim.set_input("CHIME", 1).unwrap();
            sim.step_ticks(120);
            let allay_id = sim
                .entities
                .iter()
                .find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Allay, .. }))
                .unwrap()
                .id;
            let ameta = sim.entity_meta.get(&allay_id).unwrap();
            assert_eq!(ameta.allay_note_pos, Some(Pos::new(4, 3, 4)), "Allay must bind to Note Block (4,3,4) on rising edge!");
            assert!(ameta.allay_note_timer > 0, "Allay 600-GT memory timer must remain active!");
            let sorted_inv = sim.inventories.get(&Pos::new(3, 1, 4)).unwrap();
            let overflow_inv = sim.inventories.get(&Pos::new(7, 1, 2)).unwrap();
            assert_eq!(sorted_inv.count_item("iron_sword"), 1, "Allay must sort iron_sword into Sorted Barrel!");
            assert_eq!(sorted_inv.count_item("bow"), 0, "Allay must NOT sort unmatched bow!");
            assert_eq!(sorted_inv.count_item("saddle"), 0, "Allay must NOT sort unmatched saddle!");
            assert_eq!(overflow_inv.count_item("bow"), 1, "Unmatched bow must reach Overflow Barrel!");
            assert_eq!(overflow_inv.count_item("saddle"), 1, "Unmatched saddle must reach Overflow Barrel!");
            assert_eq!(overflow_inv.count_item("iron_sword"), 0, "iron_sword must NOT leak into Overflow Barrel!");
            assert!(sim.read_output("SORTED_SWORD").unwrap_or(0) > 0);
            assert!(sim.read_output("OVERFLOW_OUT").unwrap_or(0) > 0);
        }

        // 2. Template #81: Lightning Rod 128-blk Java / 64-blk Bedrock Redirector, Copper De-Oxidation, 4 Mob Conversions & Charged Creeper Head Drop!
        {
            let lab = get_template("lightning_rod_storm_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim.set_input("STRIKE_TRIG", 1).unwrap();
            sim.step_ticks(8);
            assert_eq!(sim.read_output("ROD_PULSE"), Some(1), "Channeling Trident hitting sky-exposed rod in Thunder must power ROD_PULSE!");
            sim.step_ticks(12);
            assert_eq!(sim.read_output("ROD_PULSE"), Some(0), "Lightning Rod pulse must expire after exact 8 GT!");
            assert_eq!(sim.read_output("STRIKE_LATCH"), Some(1), "8-GT pulse must latch STRIKE_LATCH!");
            assert!(
                matches!(sim.blocks.get(&Pos::new(5, 1, 3)), Some(Block::Custom { id, .. }) if id == "copper_block"),
                "Anchor copper beneath struck rod must fully de-oxidize to copper_block! got {:?}",
                sim.blocks.get(&Pos::new(5, 1, 3))
            );
            assert!(
                matches!(sim.blocks.get(&Pos::new(5, 1, 2)), Some(Block::Custom { id, .. }) if id == "waxed_oxidized_copper"),
                "waxed_oxidized_copper must remain strictly immune to lightning de-oxidation!"
            );
            let creeper = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creeper, .. })).unwrap();
            assert!(sim.entity_meta.get(&creeper.id).map(|m| m.charged).unwrap_or(false), "Creeper must become charged!");
            assert!(sim.entities.iter().any(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Witch, .. })), "Villager must convert to Witch!");
            assert!(sim.entities.iter().any(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ZombifiedPiglin, .. })), "Pig must convert to ZombifiedPiglin!");
            let moosh = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Mooshroom, .. })).unwrap();
            assert!(sim.entity_meta.get(&moosh.id).map(|m| m.mooshroom_brown).unwrap_or(false), "Red Mooshroom must convert to Brown Mooshroom!");

            // Java 128-blk vs Bedrock 64-blk Lightning Rod redirection!
            let mut s_java = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            let mut s_bed = Simulator::from_circuit_version(&lab, MinecraftVersion::Bedrock1_21);
            s_java.strike_lightning(Pos::new(80, 1, 3));
            s_bed.strike_lightning(Pos::new(80, 1, 3));
            assert_eq!(s_java.read_output("ROD_PULSE"), Some(1), "Java 128-blk radius MUST redirect strike 75 blocks away!");
            assert_eq!(s_bed.read_output("ROD_PULSE"), Some(0), "Bedrock 64-blk radius must NOT redirect strike 75 blocks away!");

            // Charged Creeper power-6.0 detonation drops Zombie Head!
            let mut cc = Circuit::new("charged_creeper_head");
            for x in 0..=4 { for z in 0..=4 { cc.set(Pos::new(x, 0, z), Block::Obsidian); } }
            cc.add_entity([2.5, 1.0, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Creeper, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let cid = cc.entities.last().unwrap().id;
            let mut cm = EntityMeta::default();
            cm.charged = true;
            cc.set_entity_meta(cid, cm);
            cc.add_entity([3.5, 1.0, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let mut csim = Simulator::from_circuit_version(&cc, MinecraftVersion::Java1_21_4);
            assert!(csim.detonate_creeper(cid));
            assert!(
                csim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "zombie_head")),
                "Charged Creeper killing Zombie must drop zombie_head!"
            );
        }

        // 3. Template #82: Sponge 65-Block Drain + Un-Waterlog, Kelp Bubble-Elevator Builder, Redstone Ore Silent BUD & Splash-Water Campfire!
        {
            let lab = get_template("sponge_kelp_bud_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim.step_ticks(6);
            assert_eq!(sim.read_output("ORE_BUD"), Some(1), "Zombie stepping on deepslate_redstone_ore must latch ORE_BUD!");
            sim.set_input("EXTINGUISH", 1).unwrap();
            sim.step_ticks(8);
            assert_eq!(sim.read_output("CAMPFIRE_OUT"), Some(1), "splash_water_bottle must extinguish campfire and latch CAMPFIRE_OUT!");
            assert!(
                matches!(sim.blocks.get(&Pos::new(12, 1, 2)), Some(Block::Custom { id, props, .. })
                    if id == "campfire" && props.get("lit").map(String::as_str) == Some("false") && props.get("signal_fire").map(String::as_str) == Some("true")),
                "Extinguished campfire over hay_block must stay lit=false & signal_fire=true! got {:?}",
                sim.blocks.get(&Pos::new(12, 1, 2))
            );
            sim.set_input("PUSH_SPONGE", 1).unwrap();
            sim.step_ticks(10);
            assert_eq!(sim.read_output("SPONGE_WET"), Some(1), "Absorbing sponge must turn wet_sponge and latch SPONGE_WET!");
            assert!(matches!(sim.blocks.get(&Pos::new(2, 2, 2)), Some(Block::Custom { id, .. }) if id == "wet_sponge"));
            assert!(sim.blocks.get(&Pos::new(2, 1, 2)).is_none(), "Tank water (2,1,2) must be absorbed!");
            assert!(
                matches!(sim.blocks.get(&Pos::new(4, 1, 3)), Some(Block::Custom { id, props, .. }) if id == "oak_stairs" && props.get("waterlogged").map(String::as_str) == Some("false")),
                "Waterlogged oak_stairs must be un-waterlogged WITHOUT destroying the stairs! got {:?}",
                sim.blocks.get(&Pos::new(4, 1, 3))
            );
            sim.set_input("GROW_KELP", 1).unwrap();
            sim.step_ticks(6);
            sim.set_input("GROW_KELP", 0).unwrap();
            sim.step_ticks(2);
            sim.set_input("GROW_KELP", 1).unwrap();
            sim.step_ticks(6);
            sim.set_input("HARVEST_KELP", 1).unwrap();
            sim.step_ticks(4);
            sim.set_input("HARVEST_KELP", 0).unwrap();
            sim.step_ticks(16);
            for y in 1..=4 {
                assert!(
                    matches!(sim.blocks.get(&Pos::new(7, y, 2)), Some(Block::BubbleColumn { upward: true })),
                    "Harvested kelp shaft cell (7,{},2) must become upward BubbleColumn above SoulSand! got {:?}",
                    y,
                    sim.blocks.get(&Pos::new(7, y, 2))
                );
            }
        }

        // 4. Nether Instant Wet-Sponge Drying + Furnace `water_bucket` Extraction + Stacked Carts + Dispenser Parity + Pre-1.16 0-Tick Crops!
        {
            let mut ns = Circuit::new("nether_sponge");
            ns.set_environment(WorldEnvironment { dimension: Dimension::Nether, ..WorldEnvironment::default() });
            ns.set(Pos::new(0, 0, 0), Block::solid());
            ns.set(Pos::new(0, 1, 0), Block::custom("wet_sponge", BTreeMap::new()));
            let nsim = Simulator::from_circuit_version(&ns, MinecraftVersion::Java1_21_4);
            assert!(matches!(nsim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Custom { id, .. }) if id == "sponge"), "Wet sponge must dry instantly in Nether!");

            let mut fw = Circuit::new("furnace_water_bucket_extract");
            fw.set(Pos::new(0, 2, 0), Block::Container { kind: ContainerKind::Furnace, signal: 0, items: 0 });
            let mut finv = Inventory::new(3);
            finv.set_slot(0, Some(ItemStack::new("wet_sponge", 1)));
            finv.set_slot(1, Some(ItemStack::new("lava_bucket", 1)));
            fw.set_inventory(Pos::new(0, 2, 0), finv);
            fw.set(Pos::new(0, 1, 0), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            fw.set_inventory(Pos::new(0, 1, 0), Inventory::new(5));
            // Lock hopper while smelting so empty bucket stays in slot 1 until wet_sponge fills it (vanilla Minecraft behavior!)
            fw.set(Pos::new(1, 0, 0), Block::solid());
            fw.set(Pos::new(1, 1, 0), Block::Lever { attached: Dir::Down, powered: true });
            fw.add_input("LOCK", Pos::new(1, 1, 0), PortKind::Digital);
            let mut fsim = Simulator::from_circuit_version(&fw, MinecraftVersion::Java1_21_4);
            fsim.step_ticks(205);
            assert_eq!(
                fsim.inventories.get(&Pos::new(0, 2, 0)).unwrap().slots[1].as_ref().map(|s| s.item.as_str()),
                Some("water_bucket"),
                "Smelting wet_sponge with empty bucket in slot 1 must fill it into water_bucket!"
            );
            fsim.set_input("LOCK", 0).unwrap();
            fsim.step_ticks(24);
            let hinv = fsim.inventories.get(&Pos::new(0, 1, 0)).unwrap();
            assert_eq!(hinv.count_item("sponge"), 1, "Hopper must extract smelted sponge!");
            assert_eq!(hinv.count_item("water_bucket"), 1, "Hopper MUST extract filled water_bucket from furnace slot 1!");

            let mut sc = Circuit::new("stacked_carts");
            sc.set(Pos::new(1, 0, 1), Block::solid());
            sc.set(Pos::new(1, 1, 1), Block::Hopper { facing: Dir::Down, items: 0, cooldown: 0, locked: false });
            sc.set_inventory(Pos::new(1, 1, 1), Inventory::new(5));
            sc.add_entity([1.5, 2.0625, 1.5], [0.0, 0.0, 0.0], EntityKind::Minecart {
                axis: RailAxis::EastWest, variant: MinecartKind::Chest, inventory: Some(Inventory::new(27)), fuse: None,
            });
            let mut c2_inv = Inventory::new(27);
            c2_inv.insert_many("diamond", 4, 64);
            sc.add_entity([1.5, 2.0625, 1.5], [0.0, 0.0, 0.0], EntityKind::Minecart {
                axis: RailAxis::EastWest, variant: MinecartKind::Chest, inventory: Some(c2_inv), fuse: None,
            });
            let mut scsim = Simulator::from_circuit_version(&sc, MinecraftVersion::Java1_21_4);
            scsim.step_ticks(12);
            assert!(scsim.inventories.get(&Pos::new(1, 1, 1)).unwrap().count_item("diamond") >= 1, "Hopper must pull from 2nd stacked Chest Minecart when 1st is empty!");

            let mut dp = Circuit::new("dispenser_wave12_parity");
            for x in 0..=4 { dp.set(Pos::new(x, 0, 0), Block::solid()); }
            dp.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            dp.set(Pos::new(1, 1, 0), Block::Dispenser { facing: Dir::East, payload: DispenserPayload::Arrows, items: 1, triggered: false });
            let mut dinv = Inventory::new(9);
            dinv.set_slot(0, Some(ItemStack::new("glowstone", 1)));
            dp.set_inventory(Pos::new(1, 1, 0), dinv);
            let mut rap = BTreeMap::new();
            rap.insert("charges".into(), "0".into());
            dp.set(Pos::new(2, 1, 0), Block::custom("respawn_anchor", rap));
            let mut unlit_c = BTreeMap::new();
            unlit_c.insert("lit".into(), "false".into());
            dp.set(Pos::new(4, 1, 0), Block::custom("campfire", unlit_c));
            dp.add_entity([4.5, 2.0, 0.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            dp.add_input("FIRE", Pos::new(0, 1, 0), PortKind::Digital);
            let mut dsim = Simulator::from_circuit_version(&dp, MinecraftVersion::Java1_21_4);
            dsim.set_input("FIRE", 1).unwrap();
            dsim.step_ticks(20);
            assert_eq!(dsim.blocks.get(&Pos::new(2, 1, 0)).unwrap().analog_output(), Some(3), "Glowstone dispenser must charge respawn_anchor to 1 (SS=3)!");
            let z_hp = match dsim.entities[0].kind { EntityKind::Mob { health, .. } => health, _ => 0.0 };
            assert_eq!(z_hp, 20.0, "Unlit campfire (lit=false) must NEVER damage mobs!");

            let mut zt = Circuit::new("zero_tick_sugarcane");
            for x in 0..=4 { zt.set(Pos::new(x, 0, 0), Block::solid()); }
            zt.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
            zt.set(Pos::new(1, 1, 0), Block::Piston { facing: Dir::East, sticky: false, extended: false });
            zt.set(Pos::new(2, 1, 0), Block::Solid { material: Material::Dirt });
            zt.set(Pos::new(2, 2, 0), Block::custom("sugar_cane", BTreeMap::new()));
            zt.add_input("PULSE", Pos::new(0, 1, 0), PortKind::Digital);
            let mut sim_113 = Simulator::from_circuit_version(&zt, MinecraftVersion::Java1_13);
            let mut sim_121 = Simulator::from_circuit_version(&zt, MinecraftVersion::Java1_21_4);
            sim_113.set_input("PULSE", 1).unwrap();
            sim_121.set_input("PULSE", 1).unwrap();
            sim_113.step_ticks(6);
            sim_121.step_ticks(6);
            assert!(
                matches!(sim_113.blocks.get(&Pos::new(2, 3, 0)), Some(Block::Custom { id, .. }) if id == "sugar_cane"),
                "Pre-1.16 Java (Java1_13) piston soil shift must trigger 0-tick forced sugar_cane growth!"
            );
            assert!(
                sim_121.blocks.get(&Pos::new(2, 2, 0)).is_none(),
                "Java 1.21.4 (patched 20w12a) piston soil shift must break sugar_cane instead of 0-tick growing!"
            );
        }
    }

    #[test]
    fn test_wave13_blasts_trial_potions_breeze_golem_rails_iceboat_cauldron() {
        use crate::storage::{Inventory, ItemStack};
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{Dimension, Weather, WorldEnvironment};
        use std::collections::BTreeMap;

        // 0. Total template count >= 85!
        let tpls = list_templates();
        assert!(tpls.len() >= 85, "Expected >= 85 templates, got {}", tpls.len());

        // 1. Template #83 (`nether_blast_chamber_lab`) + Gaps 1 & 2:
        //    Nether Bed Blast + Fire + Blast-Resistance Ring + Overworld Respawn Anchor Blast + Pre-1.16 gate + Obsidian-Shielded Creeper!
        {
            let lab = get_template("nether_blast_chamber_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim.set_input("CHARGE_ANCHOR", 1).unwrap();
            sim.step_ticks(8);
            assert_eq!(sim.read_output("ANCHOR_SIGNAL"), Some(3), "1 glowstone charge -> Respawn Anchor comparator SS=3!");
            // Respawn Anchor in Nether is SAFE (does not explode!)
            assert_eq!(sim.interact_respawn_anchor(Pos::new(2, 1, 2)).unwrap(), false, "Respawn Anchor in Nether must NOT explode!");

            // Bed in Nether explodes with power 5.0 + fire + destroys oak_planks + preserves ancient_debris & crying_obsidian!
            assert_eq!(sim.interact_bed(Pos::new(6, 1, 2)).unwrap(), true, "Bed in Nether MUST explode!");
            assert!(
                !matches!(sim.blocks.get(&Pos::new(6, 1, 2)), Some(Block::Custom { id, .. }) if id.ends_with("_bed"))
                    && !matches!(sim.blocks.get(&Pos::new(7, 1, 2)), Some(Block::Custom { id, .. }) if id.ends_with("_bed")),
                "Both bed halves must be removed!"
            );
            assert!(matches!(sim.blocks.get(&Pos::new(6, 1, 1)), Some(Block::Custom { id, .. }) if id == "ancient_debris"), "ancient_debris (R=1200) must survive bed blast!");
            assert!(matches!(sim.blocks.get(&Pos::new(7, 1, 1)), Some(Block::Custom { id, .. }) if id == "crying_obsidian"), "crying_obsidian (R=1200) must survive bed blast!");
            assert!(!matches!(sim.blocks.get(&Pos::new(6, 1, 3)), Some(Block::Custom { id, .. }) if id == "oak_planks"), "oak_planks must be destroyed by Nether bed blast!");
            assert!(sim.blocks.values().any(|b| matches!(b, Block::Custom { id, .. } if id == "fire")), "Nether bed blast must ignite fire on sturdy floor!");
            sim.step_ticks(12);
            assert_eq!(sim.read_output("BLAST_LATCH"), Some(1), "Obsidian-shielded Sculk Sensor must catch VIB_EXPLOSION and latch BLAST_LATCH!");
            assert_eq!(sim.read_output("BED_DETONATED"), Some(1), "Freq-15 Calibrated Sculk Sensor must latch BED_DETONATED!");

            // Obsidian-Shielded Charged Creeper pen: exposed Zombie dies & drops zombie_head, obsidian-shielded Villager keeps 20 HP!
            let creeper_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creeper, .. })).unwrap().id;
            assert!(sim.detonate_creeper(creeper_id));
            let vill = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })).unwrap();
            let vill_hp = match vill.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 };
            assert!(vill.alive && (vill_hp - 20.0).abs() < 1e-3, "Obsidian-shielded Villager must take 0 blast damage! hp={}", vill_hp);
            assert!(
                sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "zombie_head")),
                "Exposed Zombie killed by Charged Creeper must drop zombie_head!"
            );

            // Overworld Respawn Anchor explodes with fire; Pre-1.16 rejects respawn_anchor!
            let mut ow_lab = lab.clone();
            ow_lab.set_environment(WorldEnvironment { dimension: Dimension::Overworld, ..WorldEnvironment::default() });
            let mut ow_sim = Simulator::from_circuit_version(&ow_lab, MinecraftVersion::Java1_21_4);
            assert_eq!(ow_sim.interact_bed(Pos::new(6, 1, 2)).unwrap(), false, "Bed in Overworld must NOT explode!");
            ow_sim.set_input("CHARGE_ANCHOR", 1).unwrap();
            ow_sim.step_ticks(8);
            assert_eq!(ow_sim.interact_respawn_anchor(Pos::new(2, 1, 2)).unwrap(), true, "Charged Respawn Anchor in Overworld MUST explode!");
            let mut old_sim = Simulator::from_circuit_version(&ow_lab, MinecraftVersion::Java1_13);
            assert!(old_sim.interact_respawn_anchor(Pos::new(2, 1, 2)).is_err(), "Java 1.13 must reject respawn_anchor!");
        }

        // 2. Template #84 (`trial_potion_breeze_golem_lab`) + Gaps 3, 4, 5:
        //    Wind-Charged / Oozing / Weaving / Infested + Breeze Deflection & Wind Charge + Java 26.1 Copper Golem Construction & Oxidation -> Statue!
        {
            let lab = get_template("trial_potion_breeze_golem_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java26_1);
            assert_eq!(sim.read_output("STATUE_POSE"), Some(4), "Oxidized Copper Golem Statue (pose=star) must output SS=4!");

            // Splash Wind Charged -> then kill Pig with Splash Harming -> death Wind Burst toggles WIND_DEATH_LATCH!
            // Breeze also fires its first Wind Charge at GT 1 -> toggles BREEZE_BULB = 1!
            sim.set_input("SPLASH_POTION", 1).unwrap();
            sim.step_ticks(6);
            sim.set_input("KILL_PULSE", 1).unwrap();
            sim.step_ticks(10);
            assert_eq!(sim.read_output("WIND_DEATH_LATCH"), Some(1), "Wind-Charged mob death must emit 3.5-blk Wind Burst toggling WIND_DEATH_LATCH!");
            assert_eq!(sim.read_output("BREEZE_BULB"), Some(1), "Breeze Wind Charge must toggle BREEZE_BULB!");

            // Fire Arrow at Breeze -> Breeze deflects arrow without taking damage!
            let breeze_hp_before = sim.entities.iter().find_map(|e| match e.kind {
                EntityKind::Mob { mob_type: MobKind::Breeze, health, .. } => Some(health),
                _ => None,
            }).unwrap();
            sim.set_input("FIRE_ARROW", 1).unwrap();
            sim.step_ticks(20);
            let breeze_hp_after = sim.entities.iter().find_map(|e| match e.kind {
                EntityKind::Mob { mob_type: MobKind::Breeze, health, .. } => Some(health),
                _ => None,
            }).unwrap();
            assert_eq!(breeze_hp_after, breeze_hp_before, "Breeze must deflect Arrows with 0 damage!");

            // Java 26.1 Copper Golem construction from carved_pumpkin on copper_block!
            sim.set_input("BUILD_GOLEM", 1).unwrap();
            sim.step_ticks(8);
            assert!(
                matches!(sim.blocks.get(&Pos::new(13, 1, 2)), Some(Block::Custom { id, .. }) if id == "copper_chest"),
                "Building Copper Golem must transform copper_block into copper_chest!"
            );
            assert!(
                sim.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::CopperGolem, .. })),
                "Building Copper Golem must spawn alive CopperGolem entity!"
            );

            // Java 1.20.4 must NOT apply 1.21 Trial Chamber potions or build 26.1 Copper Golem!
            let mut old_sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_18);
            old_sim.set_input("BUILD_GOLEM", 1).unwrap();
            old_sim.step_ticks(8);
            assert!(
                !old_sim.entities.iter().any(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::CopperGolem, .. })),
                "Java 1.20.4 must NOT build Java 26.1 Copper Golem!"
            );

            // Oozing + Weaving death hooks + Copper Golem oxidation freeze into statue + Lightning scrape!
            let mut fx = Circuit::new("trial_fx_and_golem_ox");
            fx.version = MinecraftVersion::Java26_1;
            fx.set_environment(WorldEnvironment { random_tick_speed: 36_000, ..WorldEnvironment::default() });
            for x in 0..=8 { for z in 0..=4 { fx.set(Pos::new(x, 0, z), Block::solid()); } }
            fx.add_entity([1.5, 1.0, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Pig, health: 0.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let ooze_id = fx.entities.last().unwrap().id;
            let mut om = EntityMeta::default();
            om.oozing_ticks = 200;
            fx.set_entity_meta(ooze_id, om);

            fx.add_entity([4.5, 1.0, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Pig, health: 0.0, max_health: 10.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let weave_id = fx.entities.last().unwrap().id;
            let mut wm = EntityMeta::default();
            wm.weaving_ticks = 200;
            fx.set_entity_meta(weave_id, wm);

            fx.add_entity([7.5, 1.0, 2.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::CopperGolem, health: 12.0, max_health: 12.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let cg_id = fx.entities.last().unwrap().id;
            let mut cgm = EntityMeta::default();
            cgm.copper_oxidation = 3;
            cgm.copper_ox_timer = 35_999;
            fx.set_entity_meta(cg_id, cgm);

            let mut fxsim = Simulator::from_circuit_version(&fx, MinecraftVersion::Java26_1);
            fxsim.step_ticks(3);
            let slimes = fxsim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Slime, .. })).count();
            assert_eq!(slimes, 2, "Oozing mob death must spawn 2 medium Slimes!");
            assert!(
                fxsim.blocks.values().any(|b| matches!(b, Block::Custom { id, .. } if id == "cobweb")),
                "Weaving mob death must place cobwebs!"
            );
            assert!(
                matches!(fxsim.blocks.get(&Pos::new(7, 1, 2)), Some(Block::Custom { id, .. }) if id == "oxidized_copper_golem_statue"),
                "Fully oxidized Copper Golem must freeze into oxidized_copper_golem_statue!"
            );
        }

        // 3. Template #85 (`villager_rail_iceboat_cauldron_lab`) + Gaps 6, 7, 8, 9, 10:
        //    Villager Auto-Mount & Side-Dismount + Live Detector Rail Analog + Minecart Weight Drag +
        //    Blue-Ice vs Packed-Ice 2-Seat Boat + Cauldron Physics + Dragon Egg Teleport/Harvest + FastRepeaterPlan Bit-Identity!
        {
            let lab = get_template("villager_rail_iceboat_cauldron_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            assert_eq!(sim.read_output("CAULDRON_LVL"), Some(3), "Full water_cauldron must read SS=3!");

            // Launch Villager Minecart: auto-mounts Villager, trips Detector Rail, Activator Rail side-dismounts onto BAY_OCCUPIED!
            sim.set_input("LAUNCH_VILLAGER", 1).unwrap();
            sim.set_input("LAUNCH_SORT", 1).unwrap();
            sim.step_ticks(45);
            assert_eq!(sim.read_output("BAY_OCCUPIED"), Some(1), "Activator Rail must safely side-dismount Villager onto BAY_OCCUPIED plate!");
            assert_eq!(sim.read_output("LONG_COAST"), Some(1), "Chest Minecart with low drag must coast to LONG_COAST!");

            // Blue-Ice Boat vs Packed-Ice Boat thrust on #85 (2-wide lanes -> Blue Ice strictly faster + 2 Villager seats!)
            let boat_ids: Vec<(u32, f64)> = sim.entities.iter()
                .filter(|e| e.alive && matches!(e.kind, EntityKind::Boat { .. }))
                .map(|e| (e.id, e.pos[2]))
                .collect();
            let blue_id = boat_ids.iter().find(|&&(_, z)| z < 7.0).unwrap().0;
            let packed_id = boat_ids.iter().find(|&&(_, z)| z >= 7.0).unwrap().0;
            sim.set_boat_input(blue_id, [1.0, 0.0]).unwrap();
            sim.set_boat_input(packed_id, [1.0, 0.0]).unwrap();
            let mut blue_peak_vx = 0.0_f64;
            let mut packed_peak_vx = 0.0_f64;
            for _ in 0..30 {
                sim.step_tick();
                for e in &sim.entities {
                    if e.id == blue_id { blue_peak_vx = blue_peak_vx.max(e.vel[0]); }
                    if e.id == packed_id { packed_peak_vx = packed_peak_vx.max(e.vel[0]); }
                }
            }
            assert!(
                blue_peak_vx > packed_peak_vx && blue_peak_vx > 0.85,
                "Blue Ice boat must outrun Packed Ice boat on 2-wide highway! blue={:.3} packed={:.3}",
                blue_peak_vx,
                packed_peak_vx
            );
            let bm = sim.entity_meta.get(&blue_id).unwrap();
            assert!(bm.passenger.is_some() && bm.passenger2.is_some(), "Blue-Ice Boat must carry 2 Villager passengers!");

            // Dedicated long-track terminal velocity check: Blue Ice approaches 72.7 m/s (>3.0 blk/GT) vs Packed Ice 40 m/s (~2.0 blk/GT)!
            let mut hw = Circuit::new("ice_highway_terminal_speed");
            for x in 0..=420 {
                for z in 0..=1 {
                    hw.set(Pos::new(x, 0, z), Block::Solid { material: Material::BlueIce });
                    hw.set(Pos::new(x, 0, z + 3), Block::Solid { material: Material::PackedIce });
                }
            }
            hw.add_entity([1.5, 1.0, 1.0], [0.0, 0.0, 0.0], EntityKind::Boat { wood: "oak".into(), inventory: None });
            let b_id = hw.entities.last().unwrap().id;
            hw.add_entity([1.5, 1.0, 4.0], [0.0, 0.0, 0.0], EntityKind::Boat { wood: "oak".into(), inventory: None });
            let p_id = hw.entities.last().unwrap().id;
            let mut hwsim = Simulator::from_circuit_version(&hw, MinecraftVersion::Java1_21_4);
            hwsim.set_boat_input(b_id, [1.0, 0.0]).unwrap();
            hwsim.set_boat_input(p_id, [1.0, 0.0]).unwrap();
            hwsim.step_ticks(160);
            let bv = hwsim.entities.iter().find(|e| e.id == b_id).unwrap().vel[0];
            let pv = hwsim.entities.iter().find(|e| e.id == p_id).unwrap().vel[0];
            assert!(bv > 2.95 && pv > 1.75 && pv <= 2.05, "Expected Blue Ice >2.95 blk/GT (~72.7 m/s) & Packed Ice ~1.96 blk/GT (40 m/s), got blue={:.3} packed={:.3}", bv, pv);

            // Dragon Egg deterministic teleport triggers Observer -> EGG_MOVED = 1!
            let egg_dst = sim.interact_dragon_egg(Pos::new(14, 2, 3));
            assert!(egg_dst.is_some() && egg_dst != Some(Pos::new(14, 2, 3)), "Dragon Egg must teleport to a new Air coordinate!");
            sim.step_ticks(4);
            assert_eq!(sim.read_output("EGG_MOVED"), Some(1), "Dragon Egg teleport must trigger Observer & latch EGG_MOVED!");
            sim.assert_fast_grid_in_sync();
        }

        // 4. Gap 6 (Live Detector Rail +2 GT analog drop during 20-GT hold + Comparator solid-block priority),
        //    Gap 7 (Shulker/ItemFrame piston immunity + Snowy Cauldron + Burning mob cauldron extinguish),
        //    Gap 10 (Decorated Pot projectile shatter + Stacked dragon_breath bottle drop + Wet sponge count==1)!
        {
            // Decorated Pot shatters on Snowball -> 4x brick + contents!
            let mut dp = Circuit::new("pot_shatter_and_cauldron");
            dp.set_environment(WorldEnvironment { weather: Weather::Rain, snowy: true, random_tick_speed: 4096, ..WorldEnvironment::default() });
            for x in 0..=6 { dp.set(Pos::new(x, 0, 0), Block::solid()); }
            dp.set(Pos::new(2, 1, 0), Block::custom("decorated_pot", BTreeMap::new()));
            let mut pot_inv = Inventory::new(1);
            pot_inv.set_slot(0, Some(ItemStack::new("emerald", 3)));
            dp.set_inventory(Pos::new(2, 1, 0), pot_inv);
            dp.add_entity([0.5, 1.5, 0.5], [0.9, 0.0, 0.0], EntityKind::Projectile { kind: ProjectileKind::Snowball, stuck: false });
            // Empty cauldron under snowy sky -> fills with powder_snow_cauldron!
            dp.set(Pos::new(4, 1, 0), Block::custom("cauldron", BTreeMap::new()));
            // Water cauldron + burning Zombie -> extinguishes Zombie & decrements level 3 -> 2!
            let mut wcp = BTreeMap::new();
            wcp.insert("level".into(), "3".into());
            dp.set(Pos::new(6, 1, 0), Block::custom("water_cauldron", wcp));
            dp.add_entity([6.5, 1.2, 0.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Zombie, health: 20.0, max_health: 20.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 80,
            });
            let mut dpsim = Simulator::from_circuit_version(&dp, MinecraftVersion::Java1_21_4);
            dpsim.step_ticks(20);
            assert!(dpsim.blocks.get(&Pos::new(2, 1, 0)).is_none(), "Snowball must shatter decorated_pot!");
            assert!(dpsim.entities.iter().any(|e| matches!(&e.kind, EntityKind::Item { name, count } if name == "brick" && *count == 4)), "Shattered decorated_pot must drop 4x brick!");
            assert!(dpsim.entities.iter().any(|e| matches!(&e.kind, EntityKind::Item { name, count } if name == "emerald" && *count == 3)), "Shattered decorated_pot must drop stored emerald!");
            assert!(
                matches!(dpsim.blocks.get(&Pos::new(4, 1, 0)), Some(Block::Custom { id, .. }) if id == "powder_snow_cauldron"),
                "Empty cauldron under snowy sky must fill into powder_snow_cauldron!"
            );
            assert!(
                matches!(dpsim.blocks.get(&Pos::new(6, 1, 0)), Some(Block::Custom { id, props, .. }) if id == "water_cauldron" && props.get("level").map(String::as_str) == Some("2")),
                "Burning Zombie in water_cauldron must extinguish and decrement level 3 -> 2!"
            );
            let z_fire = dpsim.entities.iter().find_map(|e| match e.kind { EntityKind::Mob { mob_type: MobKind::Zombie, on_fire, .. } => Some(on_fire), _ => None }).unwrap();
            assert_eq!(z_fire, 0, "Burning Zombie in water_cauldron must be extinguished!");

            // Stacked dragon_breath in Brewing Stand drops 1x glass_bottle item entity; 1.20.4 blocks 1.21 Trial potions!
            let mut br = Circuit::new("brew_stacked_dragon");
            br.set(Pos::new(0, 1, 0), Block::custom("brewing_stand", BTreeMap::new()));
            let mut binv = Inventory::new(5);
            binv.set_slot(0, Some(ItemStack::with_max_stack("splash_water_bottle", 1, 1)));
            binv.set_slot(3, Some(ItemStack::new("dragon_breath", 2)));
            binv.set_slot(4, Some(ItemStack::new("blaze_powder", 1)));
            br.set_inventory(Pos::new(0, 1, 0), binv);
            let mut bsim = Simulator::from_circuit_version(&br, MinecraftVersion::Java1_21_4);
            bsim.step_ticks(402);
            assert!(
                bsim.entities.iter().any(|e| matches!(&e.kind, EntityKind::Item { name, .. } if name == "glass_bottle")),
                "Brewing stacked dragon_breath (count=2 -> 1) must spawn 1x glass_bottle item entity!"
            );
        }

        // 5. Perf P0: `FastRepeaterPlan` + `defer_block_sync` 100% BIT-EXACT verification against literal `step_tick()`!
        for tpl_name in [
            "cpu_pipeline_32",
            "analog_subtractor",
            "observer_clock",
            "xor_gate",
            "copper_bulb_tff",
            "sticky_piston_tff",
            "repeater_dlatch",
            "not_gate",
        ] {
            let c = get_template(tpl_name).unwrap();
            let mut s_ref = Simulator::from_circuit_version(&c, MinecraftVersion::Java1_21_4);
            let mut s_fast = Simulator::from_circuit_version(&c, MinecraftVersion::Java1_21_4);
            let has_in0 = !c.inputs.is_empty();
            let has_out0 = !c.outputs.is_empty();
            let mut ref_csum: u64 = 0;
            for t in 0..400u64 {
                if has_in0 && (t & 7) == 0 {
                    s_ref.set_input_idx(0, ((t >> 3) & 1) as u8);
                }
                s_ref.step_tick();
                if has_out0 {
                    ref_csum = ref_csum.wrapping_mul(31).wrapping_add(s_ref.read_output_idx(0) as u64);
                }
            }
            let fast_csum = s_fast.bench_active_toggle(400);
            assert_eq!(fast_csum, ref_csum, "bench_active_toggle checksum diverged from step_tick on {}!", tpl_name);
            assert_eq!(s_fast.gt, s_ref.gt, "gt mismatch on {}!", tpl_name);
            assert_eq!(s_fast.read_outputs(), s_ref.read_outputs(), "outputs mismatch on {}!", tpl_name);
            assert_eq!(s_fast.state_hash(), s_ref.state_hash(), "state_hash mismatch on {}!", tpl_name);
            s_fast.assert_fast_grid_in_sync();
            // Step 32 more normal ticks to verify pending wheel write-back is ALSO 100% bit-identical!
            s_ref.step_ticks(32);
            s_fast.step_ticks(32);
            assert_eq!(s_fast.state_hash(), s_ref.state_hash(), "post-bench 32-tick state_hash mismatch on {}!", tpl_name);
            s_fast.assert_fast_grid_in_sync();
        }
    }

    #[test]
    fn test_wave14_pale_garden_wither_tnt_villager_warden_raids_chorus() {
        use crate::versions::MinecraftVersion;
        use std::collections::BTreeMap;

        // 0. Total template count == 94!
        let tpls = list_templates();
        assert_eq!(tpls.len(), 109, "Expected 109 templates, got {}", tpls.len());

        // 1. Template #86 (`pale_garden_warden_chorus_lab`):
        //    Pale Garden Creaking Heart + Eyeblossom Night Clock + Resin Farm + 3D DDA Wool Corner-Baffle +
        //    Warden Through-Wall Sonic Boom + Chorus Flower Arrow Harvester + Fishing Bobber Plate!
        {
            let lab = get_template("pale_garden_warden_chorus_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim.step_ticks(6);
            assert!(sim.read_output("HEART_SIGNAL").unwrap_or(0) >= 12, "Awake Creaking Heart must output distance comparator SS>=12! got {:?}", sim.read_output("HEART_SIGNAL"));
            assert_eq!(sim.read_output("EYEBLOSSOM_OPEN"), Some(1), "Overworld night must open closed_eyeblossom and latch EYEBLOSSOM_OPEN!");
            assert_eq!(sim.read_output("BOBBER_PLATE"), Some(1), "FishingBobber must depress Wooden Pressure Plate -> BOBBER_PLATE=1!");

            // Diagonal 1-thick Wool corner-baffle MUST block vibration via exact 3D Amanatides-Woo DDA!
            sim.set_input("WOOL_TEST", 1).unwrap();
            sim.step_ticks(8);
            assert_eq!(sim.read_output("WOOL_LEAK"), Some(0), "1-thick Wool diagonal corner baffle MUST block Sculk vibration (WOOL_LEAK=0)!");

            // Poke Creaking with Arrow -> 0 HP damage + spawns resin_clump -> RESIN_FARMED = 1!
            sim.set_input("POKE_CREAKING", 1).unwrap();
            sim.step_ticks(12);
            let cr_alive = sim.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creaking, .. }));
            assert!(cr_alive, "Creaking must remain invulnerable (alive) when hit by Arrow!");
            assert_eq!(sim.read_output("RESIN_FARMED"), Some(1), "Hitting linked Creaking must spawn resin_clump on pale_oak_log -> RESIN_FARMED=1!");

            // Provoke Warden 3 times -> anger >= 80 -> fires Through-Wall Sonic Boom hitting Zombie behind 2-high solid wall!
            let z_hp0 = sim.entities.iter().find_map(|e| match e.kind {
                EntityKind::Mob { mob_type: MobKind::Zombie, health, .. } => Some(health),
                _ => None,
            }).unwrap();
            for _ in 0..3 {
                sim.set_input("PROVOKE_WARDEN", 1).unwrap();
                sim.step_ticks(2);
                sim.set_input("PROVOKE_WARDEN", 0).unwrap();
                sim.step_ticks(45); // it hears nothing new for 40 ticks
            }
            sim.step_ticks(45);
            let z_hp1 = sim.entities.iter().find_map(|e| match e.kind {
                EntityKind::Mob { mob_type: MobKind::Zombie, health, .. } => Some(health),
                _ => None,
            }).unwrap_or(0.0);
            assert!(z_hp1 < z_hp0, "Warden must damage Zombie behind solid wall via through-wall Sonic Boom! before={} after={}", z_hp0, z_hp1);

            // Harvest Chorus Flower with Arrow -> drops 1x chorus_flower -> sucked by Hopper Minecart -> Barrel -> CHORUS_COLLECTED > 0!
            sim.set_input("HARVEST_CHORUS", 1).unwrap();
            sim.step_ticks(35);
            assert!(sim.blocks.get(&Pos::new(12, 4, 2)).is_none(), "Arrow must break chorus_flower at (12,4,2)!");
            assert!(sim.read_output("CHORUS_COLLECTED").unwrap_or(0) > 0, "Chorus Flower must be collected into Barrel -> CHORUS_COLLECTED>0! got {:?}", sim.read_output("CHORUS_COLLECTED"));

            // Reel Fishing Bobber pulls & despawns bobber
            let bob_id = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Projectile { kind: ProjectileKind::FishingBobber, .. })).unwrap().id;
            let _ = sim.reel_fishing_bobber(bob_id);
            assert!(!sim.entities.iter().any(|e| e.id == bob_id && e.alive), "reel_fishing_bobber must despawn bobber!");

            // Pre-1.21.4 Pale Garden gating: closed_eyeblossom must NOT open on Java 1.21.1!
            let mut old_sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21);
            old_sim.step_ticks(6);
            assert_eq!(old_sim.read_output("EYEBLOSSOM_OPEN"), Some(0), "Java 1.21.0 must gate Pale Garden runtime!");
            sim.assert_fast_grid_in_sync();
        }

        // 2. Template #87 (`wither_tnt_blast_chamber_lab`):
        //    Dispenser Wither Boss + 220-GT Charge-Up + Nether Star Blast Immunity + Java 1.14+ 100%-Drop TNT vs Java 1.13 Decay +
        //    Honeycomb Copper Waxing + Firework Rocket + XP Bottle + Candle Lighting!
        {
            let lab = get_template("wither_tnt_blast_chamber_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);

            // Summon Wither via Dispenser placing 3rd skull!
            sim.set_input("SUMMON_WITHER", 1).unwrap();
            sim.step_ticks(8);
            let wither_id = sim.entities.iter()
                .find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Wither, .. }))
                .expect("Dispenser placing 3rd wither_skeleton_skull on soul_sand T-shape must spawn Wither!")
                .id;
            assert!(sim.entity_meta.get(&wither_id).map(|m| m.wither_invuln_ticks > 0).unwrap_or(false), "Newly summoned Wither must start 220-GT invulnerable charge-up!");
            // Damage during invulnerability deals 0 HP!
            let (dmg0, died0) = sim.damage_mob(wither_id, 50.0);
            assert_eq!(dmg0, 0.0, "Charging Wither must be invulnerable!");
            assert!(!died0);

            // Honeycomb Copper Waxing + Firework + XP Bottle!
            sim.set_input("WAX_COPPER", 1).unwrap();
            sim.set_input("LAUNCH_FIREWORK", 1).unwrap();
            sim.set_input("THROW_XP", 1).unwrap();
            sim.step_ticks(12);
            assert!(matches!(sim.blocks.get(&Pos::new(12, 1, 2)), Some(Block::Custom { id, .. }) if id == "waxed_copper_block"), "Honeycomb dispenser must wax copper_block!");
            assert_eq!(sim.read_output("COPPER_WAXED"), Some(1), "Waxing copper_block must fire Observer -> COPPER_WAXED=1!");
            assert_eq!(sim.read_output("FIREWORK_BURST"), Some(1), "Launching firework must latch FIREWORK_BURST=1!");
            sim.step_ticks(20);
            assert!(sim.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::XpOrb { .. })), "Experience Bottle impact must spawn XpOrb!");

            // Fire TNT in Java 1.21.4 (100% drop rate) -> BLAST_DROPS > 0!
            sim.set_input("FIRE_TNT", 1).unwrap();
            sim.step_ticks(115);
            assert!(sim.read_output("BLAST_DROPS").unwrap_or(0) > 0, "Java 1.21.4 TNT blast must drop 100% of cobblestone blocks into Barrel -> BLAST_DROPS>0!");

            // Verify Java 1.21.4 vs Java 1.13 TNT drop decay AND Nether Star blast immunity + Blue Wither Skull breaking Obsidian!
            let mut blast_c = Circuit::new("tnt_drop_vs_decay");
            for x in 0..=4 { for z in 0..=4 { blast_c.set(Pos::new(x, 0, z), Block::Obsidian); } }
            for x in 1..=3 {
                for z in 1..=3 {
                    if !(x == 2 && z == 2) {
                        blast_c.set(Pos::new(x, 1, z), Block::Solid { material: Material::Cobblestone });
                    }
                }
            }
            blast_c.add_entity([2.5, 1.2, 2.5], [0.0, 0.0, 0.0], EntityKind::PrimedTnt { fuse: 2 });
            blast_c.add_entity([2.5, 1.5, 2.5], [0.0, 0.0, 0.0], EntityKind::Item { name: "nether_star".into(), count: 1 });
            let mut s121 = Simulator::from_circuit_version(&blast_c, MinecraftVersion::Java1_21_4);
            let mut s113 = Simulator::from_circuit_version(&blast_c, MinecraftVersion::Java1_13);
            s121.step_ticks(5);
            s113.step_ticks(5);
            let drops121: u32 = s121.entities.iter().filter_map(|e| match &e.kind { EntityKind::Item { name, count } if e.alive && name == "cobblestone" => Some(*count as u32), _ => None }).sum();
            let drops113: u32 = s113.entities.iter().filter_map(|e| match &e.kind { EntityKind::Item { name, count } if e.alive && name == "cobblestone" => Some(*count as u32), _ => None }).sum();
            assert_eq!(drops121, 8, "Java 1.21.4 TNT must drop 100% (all 8) cobblestone blocks! got {}", drops121);
            assert!(drops113 < drops121, "Java 1.13 TNT must apply 1/power drop decay (< 8)! got {}", drops113);
            assert!(s121.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "nether_star")), "nether_star item MUST survive TNT explosion!");

            // Blue Wither Skull breaks Obsidian while Bedrock survives!
            let mut ws_c = Circuit::new("blue_wither_skull");
            ws_c.set(Pos::new(2, 1, 0), Block::Obsidian);
            ws_c.set(Pos::new(2, 0, 0), Block::custom("bedrock", BTreeMap::new()));
            ws_c.add_entity([0.5, 1.5, 0.5], [0.9, 0.0, 0.0], EntityKind::Projectile { kind: ProjectileKind::WitherSkull, stuck: false });
            let sk_id = ws_c.entities[0].id;
            let mut skm = EntityMeta::default();
            skm.wither_skull_charged = true;
            ws_c.set_entity_meta(sk_id, skm);
            let mut wssim = Simulator::from_circuit_version(&ws_c, MinecraftVersion::Java1_21_4);
            wssim.step_ticks(6);
            assert!(wssim.blocks.get(&Pos::new(2, 1, 0)).is_none(), "Blue Wither Skull MUST break Obsidian!");
            assert!(matches!(wssim.blocks.get(&Pos::new(2, 0, 0)), Some(Block::Custom { id, .. }) if id == "bedrock"), "Bedrock MUST remain immune to Blue Wither Skull!");
            sim.assert_fast_grid_in_sync();
        }

        // 3. Template #88 (`villager_trading_raid_trial_lab`):
        //    Splash Weakness + Golden Apple Curing -> Villager (cured_count=1) + Bell Raider Glow +
        //    Ominous Bottle -> Trial Omen + Vault Proximity/Unlock/Eject State Machine + Circuit::translated EntityMeta!
        {
            let lab = get_template("villager_trading_raid_trial_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim.step_ticks(4);
            // Vault at (12,1,4) is within 4.0 blk of player_pos [10.5, 2.0, 3.5] -> activates & triggers VAULT_PULSE!
            assert_eq!(sim.read_output("VAULT_PULSE"), Some(1), "Vault proximity activation must fire Observer -> VAULT_PULSE=1!");

            // Splash Weakness onto ZombieVillager -> cure_villager -> converts to Villager with cured_count == 1!
            let zv_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ZombieVillager, .. })).unwrap().id;
            sim.set_input("SPLASH_WEAKNESS", 1).unwrap();
            sim.step_ticks(8);
            assert!(sim.entity_meta.get(&zv_id).map(|m| m.weakness_ticks > 0).unwrap_or(false), "splash_weakness must apply weakness_ticks to ZombieVillager!");
            assert_eq!(sim.cure_villager(zv_id, Some(20)).unwrap(), 20);
            sim.step_ticks(25);
            let cured = sim.entities.iter().find(|e| e.id == zv_id).unwrap();
            assert!(matches!(cured.kind, EntityKind::Mob { mob_type: MobKind::Villager, .. }), "Cured ZombieVillager must transform into Villager!");
            assert_eq!(sim.entity_meta.get(&zv_id).map(|m| m.cured_count), Some(1), "Cured Villager must increment cured_count == 1!");

            // Ring Bell highlights all 4 raiders within 32 blocks with glowing_ticks > 0!
            let glow_cnt = sim.ring_bell(Pos::new(7, 1, 2));
            assert_eq!(glow_cnt, 4, "Ringing Bell must highlight all 4 raiders (Pillager, Vindicator, Evoker, Ravager)! got {}", glow_cnt);

            // Ominous Bottle within 14 blk of Trial Spawner grants trial_omen and upgrades Trial Spawner to ominous!
            let eff = sim.apply_ominous_bottle(1);
            assert_eq!(eff, "trial_omen", "Ominous Bottle near Trial Spawner must grant trial_omen!");
            sim.step_ticks(4);
            assert!(
                matches!(sim.blocks.get(&Pos::new(11, 1, 2)), Some(Block::Custom { id, props, .. }) if id == "trial_spawner" && props.get("ominous").map(String::as_str) == Some("true")),
                "trial_omen must automatically flip Trial Spawner to ominous=true!"
            );

            // Vault unlock -> 20 GT unlocking -> 80 GT ejecting 4 items -> inactive, and rejects same player twice!
            let loot = sim.interact_vault(Pos::new(12, 1, 4), "steve", "trial_key").unwrap();
            assert_eq!(loot.len(), 4);
            assert!(sim.interact_vault(Pos::new(12, 1, 4), "steve", "trial_key").is_err(), "Vault must permanently reject already-rewarded player!");
            sim.step_ticks(110);
            assert!(
                matches!(sim.blocks.get(&Pos::new(12, 1, 4)), Some(Block::Custom { id, props, .. }) if id == "vault" && props.get("vault_state").map(String::as_str) == Some("inactive")),
                "Vault must finish ejecting all 4 items and return to vault_state=inactive!"
            );

            // Gap #10: Circuit::translated must copy & translate entity_meta!
            let mut tc = Circuit::new("meta_shift");
            tc.add_entity([1.5, 2.0, 3.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Creaking, health: 1.0, max_health: 1.0, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let eid = tc.entities[0].id;
            let mut tm = EntityMeta::default();
            tm.creaking_heart_pos = Some(Pos::new(1, 2, 3));
            tm.allay_note_pos = Some(Pos::new(4, 5, 6));
            tm.wind_launch_y = Some(10.0);
            tc.set_entity_meta(eid, tm);
            let shifted = tc.translated(10, 5, -2);
            let sm = shifted.entity_meta.get(&eid).expect("translated Circuit must preserve entity_meta!");
            assert_eq!(sm.creaking_heart_pos, Some(Pos::new(11, 7, 1)));
            assert_eq!(sm.allay_note_pos, Some(Pos::new(14, 10, 4)));
            assert_eq!(sm.wind_launch_y, Some(15.0));
            sim.assert_fast_grid_in_sync();
        }
    }

    #[test]
    fn test_wave15_fire_portal_anvil_slime_turtle_helmet_scaffolding_enchant_guardian_crystal() {
        use crate::library::{get_template, list_templates};
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{analyze_world_logic, Dimension, WorldEnvironment};

        // 0. Total template count == 100!
        assert_eq!(list_templates().len(), 109, "Expected 109 templates");

        // 1. Template #89 (`nether_portal_fire_anvil_lab`):
        //    Portal Fire-Charge Ignition + 1-Tile Water Cascade Extinguish + Soul Fire & Piglin Immunity/End Zombification +
        //    Fire->TNT + Custom Anvil Helmet Absorption / Chipping / Torch Drop + Stalagmite Impale +
        //    Noon Helmet vs Bare Sun Burn + 900-GT Zombie->Drowned + FallingBlock Scaffolding Collapse!
        {
            let lab = get_template("nether_portal_fire_anvil_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);

            // Portal ignition via Fire Charge Dispenser
            sim.set_input("IGNITE_PORTAL", 1).unwrap();
            sim.step_ticks(10);
            let portal_cnt = sim.blocks.values().filter(|b| matches!(b, Block::Custom { id, .. } if id == "nether_portal")).count();
            assert_eq!(portal_cnt, 6, "4x5 Nether Portal must ignite all 6 interior tiles! got {}", portal_cnt);
            assert_eq!(sim.read_output("PORTAL_STATE"), Some(1), "Observer must detect portal ignition -> PORTAL_STATE=1!");

            // Flooding 1 tile cascades and collapses all 6 portal tiles!
            sim.set_input("EXTINGUISH_PORTAL", 1).unwrap();
            sim.step_ticks(6);
            let portal_after = sim.blocks.values().filter(|b| matches!(b, Block::Custom { id, .. } if id == "nether_portal")).count();
            assert_eq!(portal_after, 0, "Flooding 1 portal tile must cascade-collapse all 6 tiles! remaining={}", portal_after);

            // Soul Fire on Soul Sand + Piglin flee + Piglin immunity
            let (rk_soul, _) = sim.ignite_block(Pos::new(1, 2, 5), false).unwrap();
            assert_eq!(rk_soul, "soul_fire", "Igniting atop soul_sand must create soul_fire!");
            let pig_a = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Piglin, .. }) && !sim.entity_meta.get(&e.id).map(|m| m.is_immune_to_zombification).unwrap_or(false)).unwrap().id;
            let pig_b = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Piglin, .. }) && sim.entity_meta.get(&e.id).map(|m| m.is_immune_to_zombification).unwrap_or(false)).unwrap().id;
            let pig_a_x0 = sim.entities.iter().find(|e| e.id == pig_a).unwrap().pos[0];

            // Fire -> TNT ignition
            let (rk_fire, _) = sim.ignite_block(Pos::new(12, 2, 5), false).unwrap();
            assert_eq!(rk_fire, "fire");

            // Drop Custom Anvil onto helmeted Zombie (7.5, 1.05, 2.5) + Drop Damaged Anvil onto Torch (9,1,2) + Collapse Scaffolding!
            let helm_z = sim.entities.iter().find(|e| {
                matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. })
                    && sim.entity_meta.get(&e.id).and_then(|m| m.helmet.as_deref()) == Some("iron_helmet")
            }).unwrap().id;
            let sun_ok_z = sim.entities.iter().find(|e| {
                matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. })
                    && e.pos[0] > 7.0 && e.pos[0] < 8.0 && e.pos[2] > 5.0
            }).unwrap().id;
            let bare_z = sim.entities.iter().find(|e| {
                matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. })
                    && e.pos[0] > 8.0 && e.pos[0] < 9.0 && e.pos[2] > 5.0
            }).unwrap().id;
            let drown_z = sim.entities.iter().find(|e| {
                matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. })
                    && e.pos[0] > 10.0 && e.pos[2] > 5.0
            }).unwrap().id;
            let impale_z = sim.entities.iter().find(|e| {
                matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. })
                    && e.pos[0] > 9.0 && e.pos[0] < 10.0 && e.pos[2] > 4.0 && e.pos[2] < 5.0
            }).unwrap().id;

            sim.set_input("DROP_ANVIL", 0).unwrap();
            sim.set_input("DROP_DAMAGED", 0).unwrap();
            sim.set_input("COLLAPSE_SCAF", 1).unwrap();
            sim.step_ticks(30);

            // Helmeted Zombie took reduced crush dmg (<= 14.0 HP) & iron_helmet lost durability (< 165)!
            let hz_hp = sim.entities.iter().find(|e| e.id == helm_z).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 99.0 }).unwrap();
            assert!(hz_hp < 20.0 && hz_hp >= 12.0, "Helmeted Zombie must take 0.75x anvil crush damage! hp={}", hz_hp);
            let hz_dur = sim.entity_meta.get(&helm_z).map(|m| m.helmet_durability).unwrap_or(165);
            assert!(hz_dur < 165, "Iron helmet must lose durability absorbing falling anvil! dur={}", hz_dur);

            // Damaged Anvil dropped on Torch -> Item("damaged_anvil")
            assert!(
                sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "damaged_anvil")),
                "Falling damaged_anvil landing on torch must drop damaged_anvil item!"
            );

            // Stalagmite Zombie took doubled impale fall damage (>= 4.0 HP -> <= 16.0 HP)
            let iz_hp = sim.entities.iter().find(|e| e.id == impale_z).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 99.0 }).unwrap();
            assert!(iz_hp <= 16.0, "Stalagmite impale must deal doubled fall damage! hp={}", iz_hp);

            // Noon sunlight: carved_pumpkin Zombie has on_fire == 0; bare Zombie has on_fire > 0!
            let ok_fire = sim.entities.iter().find(|e| e.id == sun_ok_z).map(|e| match e.kind { EntityKind::Mob { on_fire, .. } => on_fire, _ => 999 }).unwrap();
            let bare_fire = sim.entities.iter().find(|e| e.id == bare_z).map(|e| match e.kind { EntityKind::Mob { on_fire, .. } => on_fire, _ => 0 }).unwrap();
            assert_eq!(ok_fire, 0, "Carved pumpkin helmet must prevent undead noon sun burn!");
            assert!(bare_fire > 0, "Bare Zombie in clear noon sky must catch fire!");

            // Scaffolding collapse landed on wooden plate -> SCAF_LANDED == 1 and dropped scaffolding item!
            assert_eq!(sim.read_output("SCAF_LANDED"), Some(1), "FallingBlock(Scaffolding) must trip wooden pressure plate -> SCAF_LANDED=1!");
            assert!(
                sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "scaffolding")),
                "Piston-broken & plate-shattered scaffolding must drop scaffolding items!"
            );

            // Piglin A fled East away from soul_fire!
            let pig_a_x1 = sim.entities.iter().find(|e| e.id == pig_a).unwrap().pos[0];
            assert!(pig_a_x1 > pig_a_x0 + 0.2, "Piglin must flee soul_fire! x0={} x1={}", pig_a_x0, pig_a_x1);

            // Step to 310 GT total: Piglin A zombifies, Piglin B stays Piglin, Fire spreads/ignites TNT!
            sim.step_ticks(280);
            assert!(
                sim.entities.iter().any(|e| e.id == pig_a && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ZombifiedPiglin, .. })),
                "Non-immune Overworld Piglin must zombify after 300 GT!"
            );
            assert!(
                sim.entities.iter().any(|e| e.id == pig_b && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Piglin, .. })),
                "Immune Piglin must NOT zombify!"
            );
            assert!(
                !matches!(sim.blocks.get(&Pos::new(14, 1, 5)), Some(Block::Tnt)),
                "Fire spread must burn & prime adjacent TNT!"
            );

            // Step to 615 GT: underwater Zombie is STILL Zombie (drown_converting=true); at 920 GT it is Drowned!
            sim.step_ticks(305);
            let dz_mid = sim.entities.iter().find(|e| e.id == drown_z).unwrap();
            assert!(matches!(dz_mid.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. }), "At 615 GT Zombie must still be shaking (converting), not Drowned yet!");
            assert!(sim.entity_meta.get(&drown_z).map(|m| m.drown_converting).unwrap_or(false), "At 615 GT drown_converting must be true!");
            sim.step_ticks(310);
            let dz_end = sim.entities.iter().find(|e| e.id == drown_z).unwrap();
            assert!(matches!(dz_end.kind, EntityKind::Mob { mob_type: MobKind::Drowned, .. }), "By 925 GT submerged Zombie must convert to Drowned!");

            // End-dimension Piglin zombification + Beta 1.7 version gates (no soul_fire, no 6x6 portal) + High-drop Anvil chipping/shatter!
            let mut end_c = Circuit::new("end_piglin");
            end_c.set_environment(WorldEnvironment { dimension: Dimension::End, ..WorldEnvironment::default() });
            end_c.set(Pos::new(0, 0, 0), Block::solid());
            end_c.add_entity([0.5, 1.05, 0.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Piglin, health: 16.0, max_health: 16.0, sheared: false, baby: false, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let mut end_sim = Simulator::from_circuit_version(&end_c, MinecraftVersion::Java1_21_4);
            end_sim.step_ticks(305);
            assert!(matches!(end_sim.entities[0].kind, EntityKind::Mob { mob_type: MobKind::ZombifiedPiglin, .. }), "Piglin must zombify in The End after 300 GT!");

            let mut beta_c = Circuit::new("beta_gate");
            beta_c.set(Pos::new(0, 0, 0), Block::Solid { material: Material::SoulSand });
            let mut beta_sim = Simulator::from_circuit_version(&beta_c, MinecraftVersion::JavaBeta1_7);
            let (bk, _) = beta_sim.ignite_block(Pos::new(0, 1, 0), false).unwrap();
            assert_eq!(bk, "fire", "Beta 1.7 must place regular fire, not soul_fire!");

            // 20-block Anvil shatter test (`damaged_anvil` falling 20 blocks shatters to Air with 0 drops!)
            let mut shat_c = Circuit::new("anvil_shatter");
            shat_c.set(Pos::new(0, 0, 0), Block::solid());
            shat_c.set(Pos::new(0, 22, 0), Block::Falling { kind: GravityKind::DamagedAnvil });
            let mut shat_sim = Simulator::from_circuit_version(&shat_c, MinecraftVersion::Java1_21_4);
            shat_sim.step_ticks(45);
            assert!(shat_sim.blocks.get(&Pos::new(0, 1, 0)).is_none(), "20-block DamagedAnvil drop must shatter to Air (prob >= 100%)!");
            assert!(shat_sim.entities.iter().all(|e| !matches!(e.kind, EntityKind::Item { .. })), "Shattered DamagedAnvil must drop 0 items!");
            sim.assert_fast_grid_in_sync();
        }

        // 2. Template #90 (`enchanting_turtle_enderman_lab`):
        //    15-Bookshelf Level-30 Enchanting Table + Piston Occlusion (15->13, 30->27) +
        //    Dawn Turtle Egg Hatching + Baby Turtle Scute + Zombie Egg Stomper + Enderman +-32 Dodge + Splash Water Potion!
        {
            let lab = get_template("enchanting_turtle_enderman_lab").unwrap();
            let env0 = lab.effective_environment();
            let rep0 = analyze_world_logic(&lab, MinecraftVersion::Java1_21_4, &env0);
            assert_eq!(rep0.enchanting_tables.len(), 1);
            assert_eq!(rep0.enchanting_tables[0].valid_bookshelves, 15);
            assert_eq!(rep0.enchanting_tables[0].max_level, 30);
            assert_eq!(rep0.enchanting_tables[0].slot_max_levels, [10, 21, 30]);

            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim.set_input("DIAL_LOWER", 1).unwrap();
            sim.step_ticks(6);
            let mut after_dial = lab.clone();
            after_dial.blocks = sim.blocks.clone();
            let env1 = after_dial.effective_environment();
            let rep1 = analyze_world_logic(&after_dial, MinecraftVersion::Java1_21_4, &env1);
            assert_eq!(rep1.enchanting_tables[0].valid_bookshelves, 13, "Piston stone in gap (3,1,4) must occlude 2 bookshelves (15->13)!");
            assert_eq!(rep1.enchanting_tables[0].max_level, 27, "13 bookshelves must yield max_level == 27!");

            // Arrow dodge + Dawn Turtle Hatching + Zombie Egg Stomping + Splash Water Potion!
            sim.set_input("FIRE_ARROW", 1).unwrap();
            let pot_id = sim.spawn_splash_potion([12.5, 2.2, 6.5], [0.5, 0.0, 0.0], "water");
            assert!(pot_id > 0);
            sim.step_ticks(60);

            assert_eq!(sim.read_output("EGG_HATCHED"), Some(1), "Dawn Turtle Egg must hatch & trigger EGG_HATCHED=1!");
            let turtle_cnt = sim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Turtle, baby: true, .. })).count();
            assert!(turtle_cnt >= 2, "2-egg clutch must hatch >= 2 baby Turtles! got {}", turtle_cnt);
            assert_eq!(sim.read_output("EGG_STOMPED"), Some(1), "Zombie must stomp turtle_egg & trigger EGG_STOMPED=1!");
            assert_eq!(sim.read_output("ENDERMAN_TP"), Some(1), "Enderman arrow dodge must emit VIB_TELEPORT -> ENDERMAN_TP=1!");
            let em = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Enderman, .. })).unwrap();
            if let EntityKind::Mob { health, .. } = em.kind {
                assert_eq!(health, 40.0, "Enderman must dodge arrow with 0 damage!");
            }
            assert!(sim.blocks.get(&Pos::new(13, 2, 6)).is_none(), "Thrown Splash Water Bottle must extinguish soul_fire at (13,2,6)!");
            let blaze_hp = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Blaze, .. })).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 20.0 }).unwrap();
            assert!(blaze_hp <= 19.0, "Thrown Splash Water Bottle must damage nearby Blaze! hp={}", blaze_hp);

            // Baby Turtle maturation drops turtle_scute!
            let mut turt_c = Circuit::new("baby_turtle_scute");
            turt_c.set_environment(WorldEnvironment { random_tick_speed: 4096, ..WorldEnvironment::default() });
            turt_c.set(Pos::new(0, 0, 0), Block::solid());
            let tid = turt_c.add_entity([0.5, 1.05, 0.5], [0.0, 0.0, 0.0], EntityKind::Mob {
                mob_type: MobKind::Turtle, health: 30.0, max_health: 30.0, sheared: false, baby: true, ai_timer: 20, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
            });
            let mut tm = EntityMeta::default();
            tm.baby_grow_ticks = 23_900;
            turt_c.set_entity_meta(tid, tm);
            let mut tsim = Simulator::from_circuit_version(&turt_c, MinecraftVersion::Java1_21_4);
            tsim.step_ticks(2);
            assert!(tsim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "turtle_scute")), "Maturing baby Turtle must drop turtle_scute!");
            sim.assert_fast_grid_in_sync();
        }

        // 3. Template #91 (`slime_fox_guardian_crystal_lab`):
        //    Fox Berry Harvester + Wolf Skeleton-Flee + Iron Golem Repair & 1.0 KB-Res +
        //    Guardian 80-GT Laser + Elder Guardian Mining Fatigue III & Wet Sponge +
        //    Slime/MagmaCube Split & Loot Inversion Fix + End Crystal Beam & 10-HP Shatter Feedback + Horizontal-Only Basalt!
        {
            let lab = get_template("slime_fox_guardian_crystal_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);

            // Iron Golem repair: 40 ("medium") -> 65 ("low") -> 90 ("none") -> 100 ("none") -> Err
            let ig_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. })).unwrap().id;
            assert_eq!(sim.repair_iron_golem(ig_id).unwrap(), (65.0, "low"));
            assert_eq!(sim.repair_iron_golem(ig_id).unwrap(), (90.0, "none"));
            assert_eq!(sim.repair_iron_golem(ig_id).unwrap(), (100.0, "none"));
            assert!(sim.repair_iron_golem(ig_id).is_err(), "Full-HP Iron Golem must reject repair!");

            // Slime/MagmaCube universal split + MagmaCube loot inversion fix!
            let sl_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Slime, .. })).unwrap().id;
            let mc_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::MagmaCube, .. })).unwrap().id;
            let (_, sl_died) = sim.damage_mob(sl_id, 20.0);
            assert!(sl_died);
            let sl_kids = sim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Slime, max_health, .. } if (max_health - 4.0).abs() < 0.01)).count();
            assert!((2..=4).contains(&sl_kids), "Large Slime must split into 2..=4 Medium Slimes! got {}", sl_kids);
            assert!(!sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "slime_ball")), "Large Slime must NOT drop slime_ball!");

            let (_, mc_died) = sim.damage_mob(mc_id, 20.0);
            assert!(mc_died);
            let mc_kids = sim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::MagmaCube, max_health, .. } if (max_health - 4.0).abs() < 0.01)).count();
            assert!((2..=4).contains(&mc_kids), "Large MagmaCube must split into 2..=4 Medium MagmaCubes! got {}", mc_kids);
            assert!(sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "magma_cream")), "Large MagmaCube MUST drop magma_cream!");

            // Step 90 GT: Fox harvests berries, Skeleton flees Wolf, Guardian laser kills Chicken, Elder Guardian grants Mining Fatigue III, Crystal heals Wither, Basalt horizontal-only!
            sim.step_ticks(90);
            assert!(sim.read_output("BERRY_HARVESTED").unwrap_or(0) > 0, "Fox must harvest sweet_berry_bush into barrel!");
            let fox_hp = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Fox, .. })).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 }).unwrap();
            assert_eq!(fox_hp, 10.0, "Fox must be 100% immune to sweet_berry_bush damage!");
            assert_eq!(sim.read_output("SKELE_FLED"), Some(1), "Skeleton must flee Wolf onto pressure plate!");
            assert!(!sim.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Chicken, .. })), "Guardian 80-GT laser must kill Chicken!");
            assert!(
                sim.active_effects.iter().any(|ef| ef.kind == "mining_fatigue" && ef.amplifier == 2),
                "Elder Guardian within 50 blocks must apply Mining Fatigue III (amplifier=2)!"
            );
            let wither_healed = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Wither, .. })).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 }).unwrap();
            assert!(wither_healed > 240.0, "End Crystal 10-GT healing beam must heal damaged Wither! hp={}", wither_healed);

            // Basalt horizontal vs overhead control!
            assert!(
                matches!(sim.blocks.get(&Pos::new(12, 2, 5)), Some(Block::Custom { id, .. }) if id == "basalt"),
                "Horizontal blue_ice over soul_soil must form basalt at (12,2,5)!"
            );
            assert!(
                matches!(sim.blocks.get(&Pos::new(13, 2, 6)), Some(Block::Fluid { kind: FluidKind::Lava, .. })),
                "Overhead blue_ice above lava must NOT form basalt at (13,2,6)!"
            );

            // Shooting End Crystal deals 10.0 feedback damage to linked Wither!
            sim.set_input("FIRE_CRYSTAL", 1).unwrap();
            sim.step_ticks(12);
            let wither_after = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Wither, .. })).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 300.0 }).unwrap();
            assert!(wither_after <= wither_healed - 9.0, "Shattering linked End Crystal must deal 10.0 feedback damage to Wither! before={} after={}", wither_healed, wither_after);

            // Killing Elder Guardian returns thorns_recoil > 0 and drops wet_sponge!
            let eg_id = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ElderGuardian, .. })).unwrap().id;
            let (_, eg_died, thorns) = sim.damage_mob_ex(eg_id, 100.0);
            assert!(eg_died && thorns >= 2.0, "Elder Guardian melee must deal thorns recoil >= 2.0 and die on 100 dmg!");
            assert!(sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "wet_sponge")), "Dead Elder Guardian must drop wet_sponge!");
            sim.assert_fast_grid_in_sync();
        }
    }

    #[test]
    fn test_wave16_melon_moss_campfire_end_portal_villager_frost_honey_flaming_tripwire_and_perf_parity() {
        use crate::library::{get_template, list_templates};
        use crate::versions::MinecraftVersion;

        // 0. Total template count == 100!
        assert_eq!(list_templates().len(), 109, "Expected 109 templates");

        // 1. Template #92 (`auto_melon_moss_campfire_farm`):
        //    Melon stem fruiting -> Observer+Piston harvest -> stem detach back to age=7 -> HopperMinecart->Barrel +
        //    Moss 7x5x7 Bonemeal + Water washout + Signal-Fire Hay-Bale Campfire (24 vs 10 smoke, 4-slot 600-GT cook, -2/GT unlit cooldown) +
        //    Bamboo Sapling, Nether Wart, Glow Lichen bonemeal!
        {
            let lab = get_template("auto_melon_moss_campfire_farm").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);

            // Smoke height parity: Hay-bale signal campfire = 24, normal campfire = 10
            assert_eq!(sim.campfire_smoke_height(Pos::new(12, 2, 2)), 24);
            assert_eq!(sim.campfire_smoke_height(Pos::new(14, 2, 2)), 10);

            // Load 4 raw beef onto cooking campfire (14,2,2), 5th slot must reject!
            for s in 0..4usize {
                let (slot, occ, smk) = sim.campfire_add_item(Pos::new(14, 2, 2), "beef").unwrap();
                assert_eq!(slot, s);
                assert_eq!(occ, s + 1);
                assert_eq!(smk, 10);
            }
            assert!(sim.campfire_add_item(Pos::new(14, 2, 2), "beef").is_err(), "5th campfire slot must error");

            // Load 1 raw chicken onto signal campfire (12,2,2), cook 100 GT, then extinguish & verify -2/GT cooldown!
            sim.campfire_add_item(Pos::new(12, 2, 2), "chicken").unwrap();

            // Trigger Moss Bonemeal!
            sim.set_input("BONEMEAL_MOSS", 1).unwrap();
            sim.step_ticks(100);

            // Melon must have fruited, been smashed by Piston, detached back to melon_stem[age=7], and collected!
            assert!(
                sim.read_output("MELON_HARVESTED").unwrap_or(0) > 0,
                "Auto Melon Harvester must collect melon_slice into Barrel! stem={:?} fruit={:?} obs={:?} pist={:?} barrel={:?} h3={:?} h2={:?} items={:?}",
                sim.blocks.get(&Pos::new(2, 4, 2)),
                sim.blocks.get(&Pos::new(3, 4, 2)),
                sim.blocks.get(&Pos::new(2, 4, 1)),
                sim.blocks.get(&Pos::new(3, 4, 1)),
                sim.inventories.get(&Pos::new(1, 1, 2)),
                sim.inventories.get(&Pos::new(3, 1, 2)),
                sim.inventories.get(&Pos::new(2, 1, 2)),
                sim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Item { .. } | EntityKind::Minecart { .. })).collect::<Vec<_>>(),
            );
            // Moss Bonemeal must convert surrounding Stone into moss_block!
            let moss_cnt = sim.blocks.values().filter(|b| matches!(b, Block::Custom { id, .. } if id == "moss_block")).count();
            assert!(moss_cnt >= 5, "Moss Block 7x5x7 bonemeal must convert >= 5 stone blocks to moss_block! got {}", moss_cnt);
            // Bamboo Sapling & Nether Wart must have grown!
            assert!(matches!(sim.blocks.get(&Pos::new(2, 2, 6)), Some(Block::Custom { id, .. }) if id == "bamboo"), "bamboo_sapling must grow into bamboo!");
            assert!(
                matches!(sim.blocks.get(&Pos::new(4, 2, 6)), Some(Block::Custom { id, props, .. }) if id == "nether_wart" && props.get("age").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0) > 0),
                "nether_wart must advance age via random ticks!"
            );

            // Extinguish signal campfire (12,2,2) -> Observer latches CAMPFIRE_TOGGLED=1, smoke=0, cook progress cools at -2/GT!
            let (was_lit, occ, smk0) = sim.extinguish_campfire(Pos::new(12, 2, 2)).unwrap();
            assert!(was_lit && occ == 1 && smk0 == 0);
            let prog_before = sim.campfire_state.get(&Pos::new(12, 2, 2)).unwrap()[0].as_ref().unwrap().1;
            assert_eq!(prog_before, 100);

            // Step 520 GT (total 620 GT): cooking campfire (14,2,2) pops 4 cooked_beef; extinguished campfire cools to 0!
            sim.set_input("FLUSH_MOSS", 1).unwrap();
            sim.step_ticks(520);
            assert_eq!(sim.read_output("CAMPFIRE_TOGGLED"), Some(1), "Extinguishing campfire must trigger Observer -> CAMPFIRE_TOGGLED=1!");
            let prog_after = sim.campfire_state.get(&Pos::new(12, 2, 2)).unwrap()[0].as_ref().unwrap().1;
            assert_eq!(prog_after, 0, "Extinguished campfire must cool down at -2/GT to 0!");
            let cooked_beef_in_world: u32 = sim.entities.iter().filter_map(|e| match &e.kind {
                EntityKind::Item { name, count } if e.alive && name == "cooked_beef" => Some(*count as u32),
                _ => None,
            }).sum();
            let cooked_beef_in_barrel: u32 = sim.inventories.get(&Pos::new(15, 1, 2))
                .map(|inv| inv.slots.iter().flatten().filter(|st| st.item == "cooked_beef").map(|st| st.count as u32).sum())
                .unwrap_or(0);
            let cooked_beef_in_hopper: u32 = sim.inventories.get(&Pos::new(14, 1, 2))
                .map(|inv| inv.slots.iter().flatten().filter(|st| st.item == "cooked_beef").map(|st| st.count as u32).sum())
                .unwrap_or(0);
            assert_eq!(cooked_beef_in_world + cooked_beef_in_barrel + cooked_beef_in_hopper, 4, "All 4 raw beef must finish cooking into 4 cooked_beef after 600 GT!");
            sim.assert_fast_grid_in_sync();
        }

        // 2. Template #93 (`end_portal_stronghold_trading_hall`):
        //    12th Eye activates 9 end_portal tiles + Comparator 0->15 + Item End Portal transfer +
        //    Villager Workstation Claiming, Version-Aware Curing Discount (1.19 stack vs 1.21 cap), Work-Hours Restock (2/day) +
        //    4-Crystal End Exit Portal 200-GT Dragon Respawn Ritual!
        {
            let lab = get_template("end_portal_stronghold_trading_hall").unwrap();
            let mut sim21 = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            let mut sim19 = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_18);
            sim21.step_ticks(4);
            sim19.step_ticks(4);
            assert_eq!(sim21.read_output("FRAME_SIGNAL"), Some(0), "Open end_portal_frame must read Comparator 0!");

            // Insert 12th Eye of Ender at (3,2,5) -> activates 3x3 End Portal (9 blocks) & FRAME_SIGNAL -> 15!
            let (act, created, sig) = sim21.insert_ender_eye(Pos::new(3, 2, 5)).unwrap();
            assert!(act && created == 9 && sig == 15);
            sim21.step_ticks(4);
            assert_eq!(sim21.read_output("FRAME_SIGNAL"), Some(15), "Eyed end_portal_frame must read Comparator 15!");
            let ep_cnt = sim21.blocks.values().filter(|b| matches!(b, Block::Custom { id, .. } if id == "end_portal")).count();
            assert_eq!(ep_cnt, 9);

            // Drop item into active End Portal -> increments end_portal_transfers!
            sim21.set_input("DROP_INTO_PORTAL", 1).unwrap();
            sim21.step_ticks(20);
            assert!(!sim21.end_portal_transfers.is_empty(), "Item entering End Portal must record end_portal_transfers! got {:?}", sim21.end_portal_transfers);

            // Villager workstation claiming & version-aware curing discount (cured_count=3, base=32, mult=0.05):
            // Java 1.21.4 caps at 1 cure (major=20 -> discount=6 -> price=26); Java 1.19 stacks 3 cures (major=60 -> discount=18 -> price=14)!
            let v1_21 = sim21.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Villager, .. }) && e.pos[0] < 8.0).unwrap().id;
            let v1_19 = sim19.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Villager, .. }) && e.pos[0] < 8.0).unwrap().id;
            let q21 = sim21.villager_trade(v1_21, 32, 0.05, false).unwrap();
            let q19 = sim19.villager_trade(v1_19, 32, 0.05, false).unwrap();
            assert_eq!(q21.profession.as_deref(), Some("librarian"), "Villager next to Lectern must claim librarian!");
            assert_eq!(q21.effective_price, 26, "Java 1.21.4 must cap curing discount at 1 cure (32-6=26)! got {}", q21.effective_price);
            assert_eq!(q19.effective_price, 14, "Java 1.19 must stack 3 cures (32-18=14)! got {}", q19.effective_price);

            // Exhaust 4 trade uses -> locked_out=true -> work-hours restock resets trade_uses=0 & increments restocks_today!
            for _ in 0..4 {
                sim21.villager_trade(v1_21, 32, 0.05, true).unwrap();
            }
            assert!(sim21.villager_trade(v1_21, 32, 0.05, true).is_err(), "Exhausted villager must lock out until restock!");
            sim21.step_ticks(25);
            let after_restock = sim21.villager_trade(v1_21, 32, 0.05, false).unwrap();
            assert_eq!(after_restock.trade_uses, 0, "Villager at Lectern during work hours must restock trade_uses to 0!");
            assert_eq!(after_restock.restocks_today, 1);
            assert_eq!(sim21.read_output("RESTOCK_PULSE"), Some(1), "Workstation restock must trigger Sculk -> RESTOCK_PULSE=1!");

            // Finish 200-GT 4-crystal Dragon Respawn Ritual!
            sim21.step_ticks(175);
            assert_eq!(sim21.dragon_respawns, 1, "4 cardinal End Crystals on Bedrock Exit Portal must complete 200-GT Dragon respawn!");
            let alive_crystals = sim21.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::EndCrystal { .. })).count();
            assert_eq!(alive_crystals, 0, "Completed Dragon respawn ritual must consume all 4 End Crystals!");
            sim21.assert_fast_grid_in_sync();
        }

        // 3. Template #94 (`frost_honey_flaming_tripwire_lab`):
        //    Powder Snow Leather-Boots vs Bare Freeze + Snow Light-12 Melt (Java remove vs Bedrock decrement) +
        //    Honey Block Wall-Slide 0 Fall-Dmg + Red Bed 0.66x Bounce & 50% Fall-Dmg +
        //    Flaming Arrow (Lava->TNT & Fire->Campfire) + Tripwire Shears Disarm vs Non-Shears 10-GT Pulse +
        //    TNT Minecart Speed-Scaled Power!
        {
            let lab = get_template("frost_honey_flaming_tripwire_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            let mut sim_be = Simulator::from_circuit_version(&lab, MinecraftVersion::Bedrock1_21);

            // Tripwire shears disarm: with_shears=true produces 0 pulse!
            let mut sim_shears = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            let (disarmed, pulsed0) = sim_shears.break_tripwire(Pos::new(13, 1, 7), true).unwrap();
            assert!(disarmed && pulsed0 == 0);
            sim_shears.step_ticks(6);
            assert_eq!(sim_shears.read_output("TRIPWIRE_TRIPPED"), Some(0), "Shearing tripwire must disarm with ZERO pulse!");

            // Non-shears tripwire break: produces 10-GT pulse -> latches TRIPWIRE_TRIPPED=1!
            let (disarmed_f, pulsed2) = sim.break_tripwire(Pos::new(13, 1, 7), false).unwrap();
            assert!(!disarmed_f && pulsed2 >= 1);

            // Trigger Snow melt + Flaming Arrows!
            sim.set_input("MELT_SNOW", 1).unwrap();
            sim.set_input("FIRE_TNT_ARROW", 1).unwrap();
            sim.set_input("FIRE_CAMPFIRE_ARROW", 1).unwrap();
            sim_be.set_input("MELT_SNOW", 1).unwrap();

            // Check Bed Pig bounce velocity & Honey Pig gentle slide during fall!
            let mut bed_bounced = false;
            for _ in 0..45 {
                sim.step_tick();
                if let Some(p) = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Pig, .. }) && e.pos[0] > 8.5) {
                    if p.vel[1] > 0.15 {
                        bed_bounced = true;
                    }
                }
            }
            assert!(bed_bounced, "Pig falling onto Red Bed must bounce upward (0.66x restitution)!");
            let honey_pig_hp = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Pig, .. }) && e.pos[0] < 7.5)
                .map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 }).unwrap();
            assert_eq!(honey_pig_hp, 10.0, "Pig sliding down Honey Block wall must take ZERO fall damage! hp={}", honey_pig_hp);

            // Java snow[layers=4] melted completely under Lamp (light 14 >= 12); Bedrock decrements 1 layer at a time!
            assert_eq!(sim.read_output("SNOW_MELTED"), Some(1), "Melting snow layer must trigger Observer -> SNOW_MELTED=1!");
            assert!(sim.blocks.get(&Pos::new(3, 1, 5)).is_none(), "Java 1.21.4 must remove entire snow stack on light>=12 melt!");
            sim_be.step_ticks(3);
            assert!(
                matches!(sim_be.blocks.get(&Pos::new(3, 1, 5)), Some(Block::Custom { id, props, .. }) if id == "snow" && props.get("layers").and_then(|s| s.parse::<u8>().ok()).unwrap_or(0) < 4),
                "Bedrock 1.21 must decrement snow layers gradually instead of instant full-stack removal!"
            );

            // Flaming arrows: Lava->TNT primed TNT at (15,2,2); Fire->Campfire lit campfire at (14,2,4) -> CAMPFIRE_LIT=1!
            assert!(!matches!(sim.blocks.get(&Pos::new(15, 2, 2)), Some(Block::Tnt)), "Flaming arrow through Lava must prime TNT at (15,2,2)!");
            assert_eq!(sim.read_output("CAMPFIRE_LIT"), Some(1), "Flaming arrow through Fire must relight Campfire -> CAMPFIRE_LIT=1!");
            assert_eq!(sim.read_output("TRIPWIRE_TRIPPED"), Some(1), "Breaking tripwire without shears must latch TRIPWIRE_TRIPPED=1!");

            // Leather-boots Zombie stands atop powder_snow (y >= 1.95) with freeze_ticks == 0; bare Zombie sinks & freezes!
            sim.step_ticks(160);
            let bare_z = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. }) && e.pos[0] < 3.0).unwrap();
            let boot_z = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. }) && e.pos[0] > 3.5).unwrap();
            assert!(boot_z.pos[1] >= 1.95, "Leather-boots Zombie must walk ON TOP of powder_snow! y={}", boot_z.pos[1]);
            assert_eq!(sim.entity_meta.get(&boot_z.id).map(|m| m.freeze_ticks).unwrap_or(99), 0, "Leather-armor Zombie must have 0 freeze_ticks!");
            assert!(bare_z.pos[1] < 1.5, "Bare Zombie must sink into powder_snow! y={}", bare_z.pos[1]);
            assert!(sim.entity_meta.get(&bare_z.id).map(|m| m.freeze_ticks).unwrap_or(0) >= 140, "Bare Zombie must reach full powder-snow freezing!");

            // Equip boots dynamically via Simulator::equip_mob!
            let (_, _, _, boots, lcnt) = sim.equip_mob(bare_z.id, "leather_boots").unwrap();
            assert_eq!(boots.as_deref(), Some("leather_boots"));
            assert_eq!(lcnt, 1);

            // Bit-exact step_ticks(N) == N * step_tick() parity check for P0/P5 optimizations!
            for tpl_name in ["auto_wool_farm", "qc_tree_farm_utf", "flying_machine_2way", "double_piston_extender"] {
                let tc = get_template(tpl_name).unwrap();
                let mut s_batch = Simulator::from_circuit_version(&tc, MinecraftVersion::Java1_21_4);
                let mut s_single = Simulator::from_circuit_version(&tc, MinecraftVersion::Java1_21_4);
                s_batch.step_ticks(40);
                for _ in 0..40 {
                    s_single.step_tick();
                }
                assert_eq!(s_batch.gt, s_single.gt, "P0/P5 gt parity mismatch on {}", tpl_name);
                assert_eq!(s_batch.blocks, s_single.blocks, "P0/P5 blocks parity mismatch on {}", tpl_name);
                assert_eq!(s_batch.read_outputs(), s_single.read_outputs(), "P0/P5 outputs parity mismatch on {}", tpl_name);
                assert_eq!(s_batch.entities.len(), s_single.entities.len(), "P0/P5 entities len mismatch on {}", tpl_name);
            }
            sim.assert_fast_grid_in_sync();
        }
    }

    #[test]
    fn test_wave17_spawner_disc_frost_dripstone_copper_jukebox_nether_armadillo_ghast() {
        use crate::library::{get_template, list_templates};
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{Dimension, WorldEnvironment};

        // 0. Total template count == 100!
        assert_eq!(list_templates().len(), 109, "Expected 109 templates");

        // 1. Template #95 (`spawner_disc_silverfish_arena`):
        //    Mid-Air Spawner (ignores 6 Chickens same-type cap, light-disable switch, Spawn Egg RPC),
        //    Skeleton-Kills-Creeper Music Disc Farm, Charged Creeper Wither-Skull (Java 1 vs Bedrock Multi),
        //    & Silverfish 21x11x21 Infested-Stone Cascade!
        {
            let lab = get_template("spawner_disc_silverfish_arena").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim.step_ticks(25);
            let zombies_spawned = sim
                .entities
                .iter()
                .filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. }) && e.pos[0] < 4.5 && e.pos[2] < 4.5)
                .count();
            assert!(zombies_spawned >= 1 && zombies_spawned <= 4, "Mid-air spawner must spawn 1..=4 Zombies despite 6 Chickens & glass floor! got {}", zombies_spawned);
            assert_eq!(sim.read_output("SPAWNER_ACTIVE"), Some(1), "Spawner spawn must trigger Sculk -> SPAWNER_ACTIVE=1!");

            // Light-disable switch: turning on Lamp at gt=0 blocks Overworld Zombie spawns (block_light > 0 in Java 1.21.4)
            let mut sim_lit = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim_lit.set_input("LIGHT_DISABLE", 1).unwrap();
            sim_lit.step_ticks(60);
            let lit_zombies = sim_lit
                .entities
                .iter()
                .filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. }) && e.pos[0] < 4.5 && e.pos[2] < 4.5)
                .count();
            assert_eq!(lit_zombies, 0, "Lit Lamp inside spawner room must disable Zombie spawning in Java 1.21.4! got {}", lit_zombies);

            // Spawn Egg RPC `set_spawner_mob`: switch to blaze (block_light <= 11 allowed even with torch!)
            let (bmob, bdly) = sim_lit.set_spawner_mob(Pos::new(2, 2, 2), "blaze_spawn_egg", Some(10)).unwrap();
            assert_eq!(bmob, "blaze");
            assert_eq!(bdly, 10);

            // Skeleton-Kills-Creeper Music Disc Farm!
            sim.step_ticks(35);
            let disc_sig = sim.read_output("DISC_COLLECTED").unwrap_or(0);
            let has_disc = sim
                .inventories
                .get(&Pos::new(8, 1, 3))
                .map(|inv| inv.slots.iter().flatten().any(|st| st.item.starts_with("music_disc_")))
                .unwrap_or(false)
                || sim
                    .inventories
                    .get(&Pos::new(8, 1, 2))
                    .map(|inv| inv.slots.iter().flatten().any(|st| st.item.starts_with("music_disc_")))
                    .unwrap_or(false)
                || sim
                    .entities
                    .iter()
                    .any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name.starts_with("music_disc_")));
            assert!(has_disc && disc_sig >= 1, "Skeleton arrow killing Creeper must drop Music Disc into Barrel! disc_sig={} barrel={:?}", disc_sig, sim.inventories.get(&Pos::new(8, 1, 3)));

            // Charged Creeper Wither-Skull Parity: Java drops 1 head, Bedrock drops BOTH heads (wither_skeleton_skull + zombie_head)!
            let mut sim_java = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            let mut sim_bed = Simulator::from_circuit_version(&lab, MinecraftVersion::Bedrock1_21);
            let cc_j = sim_java.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creeper, .. }) && e.pos[2] > 5.0).unwrap().id;
            let cc_b = sim_bed.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creeper, .. }) && e.pos[2] > 5.0).unwrap().id;
            assert!(sim_java.detonate_creeper(cc_j));
            assert!(sim_bed.detonate_creeper(cc_b));
            let java_heads: Vec<String> = sim_java.entities.iter().filter_map(|e| match &e.kind {
                EntityKind::Item { name, .. } if e.alive && (name.ends_with("_head") || name.ends_with("_skull")) => Some(name.clone()),
                _ => None,
            }).collect();
            let bed_heads: Vec<String> = sim_bed.entities.iter().filter_map(|e| match &e.kind {
                EntityKind::Item { name, .. } if e.alive && (name.ends_with("_head") || name.ends_with("_skull")) => Some(name.clone()),
                _ => None,
            }).collect();
            assert_eq!(java_heads.len(), 1, "Java Charged Creeper must drop exactly 1 mob head! got {:?}", java_heads);
            assert!(bed_heads.contains(&"wither_skeleton_skull".to_string()) && bed_heads.contains(&"zombie_head".to_string()), "Bedrock Charged Creeper must drop BOTH wither_skeleton_skull & zombie_head! got {:?}", bed_heads);

            // Silverfish 21x11x21 Infested-Stone Swarm Cascade!
            let mut sim_sf = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            sim_sf.set_input("POKE_SILVERFISH", 1).unwrap();
            sim_sf.step_ticks(30);
            let remaining_infested = sim_sf.blocks.values().filter(|b| matches!(b, Block::Custom { id, .. } if id == "infested_stone_bricks")).count();
            let sf_cnt = sim_sf.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Silverfish, .. })).count();
            assert_eq!(remaining_infested, 0, "Damaged Silverfish must shatter all 4 infested_stone_bricks in 21x11x21 box! remaining={}", remaining_infested);
            assert!(sf_cnt >= 5, "Shattered infested blocks must spawn >= 5 alive Silverfish! got {}", sf_cnt);
            assert_eq!(sim_sf.read_output("SWARM_TRIGGERED"), Some(1), "Observer watching shattered infested block must latch SWARM_TRIGGERED=1!");
            sim_sf.assert_fast_grid_in_sync();
        }

        // 2. Template #96 (`frost_dripstone_copper_jukebox_lab`):
        //    Frost Walker Frosted-Ice Sunlit Melt vs Dark Box Preservation,
        //    Pointed Dripstone Growth + Thickness Topology, Water-Bottle -> Mud -> Clay Loop,
        //    Copper 4-Block Manhattan Inhibition + Native CopperBulb Oxidation + Axe Scrape/Unwax,
        //    Jukebox Real Song-Duration Timer & Hopper Extraction Lock!
        {
            let lab = get_template("frost_dripstone_copper_jukebox_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);

            sim.step_tick(); // gt=1: Frost Walker freezes pond; Copper 4-block inhibition halts (10,1,1) while isolated (11,1,7) oxidizes!
            assert!(
                matches!(sim.blocks.get(&Pos::new(2, 1, 3)), Some(Block::Custom { id, .. }) if id == "frosted_ice"),
                "Frost Walker boots must freeze still Water at (2,1,3) into frosted_ice! got {:?}",
                sim.blocks.get(&Pos::new(2, 1, 3))
            );
            assert!(
                matches!(sim.blocks.get(&Pos::new(10, 1, 1)), Some(Block::Custom { id, .. }) if id == "exposed_copper"),
                "Packed exposed_copper next to stage-0 copper_block must HALT at 0% on GT 1 (lower > 0)! got {:?}",
                sim.blocks.get(&Pos::new(10, 1, 1))
            );
            assert!(
                matches!(sim.blocks.get(&Pos::new(11, 1, 7)), Some(Block::Custom { id, .. }) if id == "exposed_copper_bulb"),
                "Isolated native Block::CopperBulb at (11,1,7) must oxidize immediately on GT 1! got {:?}",
                sim.blocks.get(&Pos::new(11, 1, 7))
            );

            // Trigger MAKE_MUD at gt=1 (Dispenser water_bottle -> dirt -> mud -> glass_bottle; dripstone dehydrates mud -> clay!)
            sim.set_input("MAKE_MUD", 1).unwrap();
            sim.step_ticks(11); // gt=12

            // Dripstone growth + thickness sync!
            assert!(
                matches!(sim.blocks.get(&Pos::new(6, 3, 2)), Some(Block::Custom { id, .. }) if id == "pointed_dripstone"),
                "Dripstone stalactite must grow into (6,3,2)! got {:?}",
                sim.blocks.get(&Pos::new(6, 3, 2))
            );
            assert_eq!(sim.read_output("DRIPSTONE_GREW"), Some(1), "Growing dripstone must trigger Observer -> DRIPSTONE_GREW=1!");

            // Water-bottle -> mud -> clay!
            assert!(
                matches!(sim.blocks.get(&Pos::new(7, 3, 6)), Some(Block::Custom { id, .. }) if id == "clay" || id == "mud"),
                "Water-bottle dispenser must convert dirt -> mud (and dripstone -> clay)! got {:?}",
                sim.blocks.get(&Pos::new(7, 3, 6))
            );
            assert_eq!(sim.read_output("MUD_CLAY_UPDATED"), Some(1), "Mud/Clay transition must latch MUD_CLAY_UPDATED=1!");

            // Isolated native Block::CopperBulb reaches full oxidation!
            assert!(
                matches!(sim.blocks.get(&Pos::new(11, 1, 7)), Some(Block::Custom { id, .. }) if id == "oxidized_copper_bulb"),
                "Isolated native Block::CopperBulb at (11,1,7) must reach oxidized_copper_bulb! got {:?}",
                sim.blocks.get(&Pos::new(11, 1, 7))
            );
            // Axe scrape / unwax RPC: waxed_oxidized_copper -> oxidized_copper -> weathered_copper!
            let (a1, _, n1, st1, w1) = sim.scrape_copper(Pos::new(12, 1, 7)).unwrap();
            assert_eq!((a1, n1.as_str(), st1, w1), ("unwaxed", "oxidized_copper", 3, false));
            let (a2, _, n2, st2, w2) = sim.scrape_copper(Pos::new(12, 1, 7)).unwrap();
            assert_eq!((a2, n2.as_str(), st2, w2), ("scraped", "weathered_copper", 2, false));

            // Jukebox playing at gt=12 (pushed at gt=8, song_ticks=40): Lamp ON, Comparator=1, Barrel=0 (Hopper locked!)
            assert_eq!(sim.read_output("JUKEBOX_PLAYING"), Some(1), "Playing Jukebox must emit weak power 15 -> Lamp ON!");
            assert_eq!(sim.read_output("DISC_SIGNAL"), Some(1), "music_disc_13 in Jukebox must read Comparator 1!");
            assert_eq!(sim.inventories.get(&Pos::new(14, 1, 2)).map(|i| i.total_items()).unwrap_or(0), 0, "Hopper beneath playing Jukebox must stay locked!");

            // Step to gt=66 (song finished at gt=48 -> playing=false -> Hopper extracts disc into Barrel!)
            sim.step_ticks(54);
            assert_eq!(sim.read_output("JUKEBOX_PLAYING"), Some(0), "Finished Jukebox must turn Lamp OFF!");
            assert_eq!(sim.read_output("DISC_SIGNAL"), Some(0), "Extracted Jukebox must drop Comparator to 0!");
            assert_eq!(sim.inventories.get(&Pos::new(14, 1, 2)).map(|i| i.total_items()).unwrap_or(0), 1, "Barrel must hold extracted music_disc_13 after song ends!");

            // Step to gt=240: sunlit frosted_ice melts back to Water while dark-box frosted_ice at (1,1,6) stays preserved!
            sim.step_ticks(174);
            assert!(
                matches!(sim.blocks.get(&Pos::new(2, 1, 3)), Some(Block::Fluid { kind: FluidKind::Water, .. })),
                "Sunlit frosted_ice at (2,1,3) must melt back to Water! got {:?}",
                sim.blocks.get(&Pos::new(2, 1, 3))
            );
            assert_eq!(sim.read_output("FROST_MELTED"), Some(1), "Sunlit frosted_ice melt must latch FROST_MELTED=1!");
            assert!(
                matches!(sim.blocks.get(&Pos::new(1, 1, 6)), Some(Block::Custom { id, props, .. }) if id == "frosted_ice" && props.get("age").map(String::as_str) == Some("0")),
                "Dark-box frosted_ice at (1,1,6) must remain preserved at age=0! got {:?}",
                sim.blocks.get(&Pos::new(1, 1, 6))
            );
            sim.assert_fast_grid_in_sync();
        }

        // 3. Template #97 (`nether_piglin_armadillo_ghast_arena`):
        //    Hoglin Respawn Anchor Repel, Piglin vs PiglinBrute + Container Aggro,
        //    Armadillo Undead Roll-Up Shell Armor + Brush Durability Parity (16 Java vs 13 Bedrock),
        //    Ghast LargeFireball Reflection 1000-Dmg Kill & Blast Threshold, Phantom 16-Block Cat-Flee & Sunburn!
        {
            let lab = get_template("nether_piglin_armadillo_ghast_arena").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            let mut sim_bed = Simulator::from_circuit_version(&lab, MinecraftVersion::Bedrock1_21);

            let pig_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Piglin, .. })).unwrap().id;
            let brute_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::PiglinBrute, .. })).unwrap().id;
            let brute_x0 = sim.entities.iter().find(|e| e.id == brute_id).unwrap().pos[0];
            let arm_calm_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Armadillo, .. }) && e.pos[0] < 8.5).unwrap().id;
            let arm_roll_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Armadillo, .. }) && e.pos[0] > 8.5).unwrap().id;
            let arm_calm_bed = sim_bed.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Armadillo, .. }) && e.pos[0] < 8.5).unwrap().id;

            // Equip golden_boots on Piglin & test container provocation bypasses gold armor!
            let (_, _, _, _, _, gcnt, _) = sim.equip_mob_ex(pig_id, "golden_boots", None).unwrap();
            assert_eq!(gcnt, 1);
            let angered = sim.trigger_piglin_provocation(Pos::new(2, 1, 6), "open_container").unwrap();
            assert!(angered.contains(&pig_id), "Opening chest near Piglin must anger it even with golden_boots!");
            assert_eq!(sim.entity_meta.get(&pig_id).map(|m| m.piglin_angry_ticks).unwrap_or(0), 600);

            // Step 5 GT: Stall B Armadillo rolls up due to Zombie within 7 blocks; verify exact (dmg-1)/2 shell formula!
            sim.step_ticks(5);
            assert!(sim.entity_meta.get(&arm_roll_id).map(|m| m.armadillo_rolled).unwrap_or(false), "Armadillo within 7 blk of Zombie must roll up!");
            let (d1, _, _) = sim.damage_mob_ex(arm_roll_id, 1.0);
            assert!((d1 - 0.0).abs() < 1e-4, "Rolled Armadillo must reduce 1.0 damage to 0.0! got {}", d1);
            let (d5, _, _) = sim.damage_mob_ex(arm_roll_id, 5.0);
            assert!((d5 - 2.0).abs() < 1e-4, "Rolled Armadillo must reduce 5.0 damage to 2.0 ((5-1)/2)! got {}", d5);

            // Brush Armadillo parity: 16 durability Java vs 13 Bedrock!
            let (dr_j, cost_j, rem_j, _, _) = sim.brush_armadillo(arm_calm_id, 64).unwrap();
            let (dr_b, cost_b, rem_b, _, _) = sim_bed.brush_armadillo(arm_calm_bed, 64).unwrap();
            assert!(dr_j && cost_j == 16 && rem_j == 48, "Java brush_armadillo must cost 16 durability! got cost={} rem={}", cost_j, rem_j);
            assert!(dr_b && cost_b == 13 && rem_b == 51, "Bedrock brush_armadillo must cost 13 durability! got cost={} rem={}", cost_b, rem_b);

            // Step 25 GT: Hoglin flees uncharged respawn_anchor onto PressurePlate; Phantom flees Cat through Tripwire;
            // Scute enters Barrel; PiglinBrute ignores soul_lantern!
            sim.step_ticks(25);
            assert_eq!(sim.read_output("HOGLIN_REPELLED"), Some(1), "Hoglin must flee uncharged respawn_anchor onto PressurePlate!");
            assert!(sim.read_output("SCUTE_COLLECTED").unwrap_or(0) >= 1, "Brushed armadillo_scute must enter Barrel -> SCUTE_COLLECTED >= 1!");
            assert_eq!(sim.read_output("PHANTOM_FLED"), Some(1), "Phantom must flee Cat (16-blk) through Tripwire -> PHANTOM_FLED=1!");
            let brute_x1 = sim.entities.iter().find(|e| e.id == brute_id).unwrap().pos[0];
            assert!((brute_x1 - brute_x0).abs() < 0.3, "PiglinBrute must ignore soul_lantern! x0={} x1={}", brute_x0, brute_x1);

            // Ghast LargeFireball reflection ("Return to Sender" 1000-dmg kill + ghast_tear drop)!
            let mut fb_id = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Projectile { kind: ProjectileKind::LargeFireball, .. })).map(|e| e.id);
            for _ in 0..60 {
                if fb_id.is_some() { break; }
                sim.step_tick();
                fb_id = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Projectile { kind: ProjectileKind::LargeFireball, .. })).map(|e| e.id);
            }
            let fid = fb_id.expect("Ghast must fire a LargeFireball!");
            let (_, refl) = sim.reflect_fireball(fid, None).unwrap();
            assert!(refl);
            sim.step_ticks(30);
            let ghast_alive = sim.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Ghast, .. }));
            assert!(!ghast_alive, "Reflected LargeFireball must instant-kill Ghast (1000 dmg)!");
            let has_tear = sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "ghast_tear"));
            assert!(has_tear, "Killed Ghast must drop ghast_tear!");

            // Phantom Overworld Noon Sunburn check!
            let mut over_lab = lab.clone();
            over_lab.set_environment(WorldEnvironment {
                time_of_day: 6000,
                dimension: Dimension::Overworld,
                ..WorldEnvironment::default()
            });
            let mut sim_sun = Simulator::from_circuit_version(&over_lab, MinecraftVersion::Java1_21_4);
            sim_sun.step_ticks(5);
            let ph_burning = sim_sun.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Phantom, on_fire, .. } if on_fire > 0));
            assert!(ph_burning, "Un-aliased Phantom must burn in Overworld daylight!");
            sim.assert_fast_grid_in_sync();
        }
    }

    #[test]
    fn test_wave18_witch_shulker_spider_nether_aquatic_sniffer_underwater_tnt() {
        use crate::library::{get_template, list_templates};
        use crate::versions::MinecraftVersion;
        use std::collections::BTreeMap;

        // 0. 100-TEMPLATE MILESTONE!
        let tpls = list_templates();
        assert_eq!(tpls.len(), 109, "Expected 109 templates, got {}", tpls.len());

        // 1. Template #98 (`witch_shulker_spider_combat_lab`):
        //    Witch 85% magic resistance + 32-GT fire_resistance drinking + mid-drink held potion drop,
        //    Closed Shulker +20 armor & arrow deflection + Open Shulker homing ShulkerBullet levitation + self-dup,
        //    Spider 100% cobweb immunity + wall-climb stopped by overhang + CaveSpider Poison + Candle-Cake comparator!
        {
            let lab = get_template("witch_shulker_spider_combat_lab").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);

            // Witch #1: 85% magic damage resistance (6.0 * 0.15 = 0.9 HP)!
            let witch1_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Witch, .. }) && e.pos[2] < 4.0).unwrap().id;
            let witch2_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Witch, .. }) && e.pos[2] > 5.0).unwrap().id;
            let sh1_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Shulker, .. }) && e.pos[0] < 8.5).unwrap().id;
            let sh2_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Shulker, .. }) && e.pos[0] > 8.5).unwrap().id;
            let sp_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Spider, .. })).unwrap().id;
            let golem_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. })).unwrap().id;

            // Closed Shulker (+20 armor, 0 toughness): vanilla 10 * (1 - max(4, 20 - 10/2)/25) = 10 * 0.4 = 4.0 HP!
            let (sh_dmg, _, _) = sim.damage_mob_ex(sh1_id, 10.0);
            assert!((sh_dmg - 4.0).abs() < 0.05, "Closed Shulker (+20 armor) must mitigate 10.0 dmg to 4.0! got {}", sh_dmg);

            // Trigger SPLASH_WITCH (harming) and FIRE_SHULKER (arrow vs closed Shulker)
            sim.set_input("SPLASH_WITCH", 1).unwrap();
            sim.set_input("FIRE_SHULKER", 1).unwrap();
            sim.step_ticks(20);

            // Witch #1 took 0.9 HP (26.0 -> 25.1), NOT 6.0 HP!
            let w1_hp = sim.entities.iter().find(|e| e.id == witch1_id).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 }).unwrap();
            assert!((w1_hp - 25.1).abs() < 0.25, "Witch must have 85% magic resistance (26.0 - 0.9 = 25.1 HP)! got {}", w1_hp);

            // Witch #2 standing on fire started drinking fire_resistance (32 GT); check held potion & mid-drink drop on clone!
            assert_eq!(sim.entity_meta.get(&witch2_id).and_then(|m| m.witch_drinking_potion.as_deref()), Some("fire_resistance"), "Burning Witch must start drinking fire_resistance!");
            {
                let mut sim_drop = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
                sim_drop.step_ticks(10);
                let w2_d = sim_drop.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Witch, .. }) && e.pos[2] > 5.0).unwrap().id;
                let (_, died, _) = sim_drop.damage_mob_ex(w2_d, 100.0);
                assert!(died);
                assert!(
                    sim_drop.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "potion_fire_resistance")),
                    "Killing Witch mid-drink must drop held potion_fire_resistance!"
                );
            }

            // Closed Shulker #1 deflected arrow (took 0 additional damage after initial melee test)!
            let sh1_hp_after = sim.entities.iter().find(|e| e.id == sh1_id).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 }).unwrap();
            assert!((sh1_hp_after - (30.0 - sh_dmg)).abs() < 0.05, "Closed Shulker must deflect arrows with 0 damage! expected {} got {}", 30.0 - sh_dmg, sh1_hp_after);

            // CaveSpider Poison bite applied poison_ticks to IronGolem!
            assert!(sim.entity_meta.get(&golem_id).map(|m| m.poison_ticks > 0).unwrap_or(false), "CaveSpider bite must inflict Poison on IronGolem!");

            // Step 55 more GT (75 total): Witch #2 finishes 32-GT Fire Resistance; Open Shulker bullet levitates Villager into Tripwire;
            // Spider crosses cobweb without stalling and climbs wall up to overhang lip without exceeding y=2.6!
            sim.step_ticks(55);
            assert!(sim.entity_meta.get(&witch2_id).map(|m| m.fire_resistance_ticks > 0).unwrap_or(false), "Witch #2 must gain fire_resistance_ticks after 32-GT drink!");
            assert_eq!(sim.read_output("LEVITATION_HIT"), Some(1), "Open Shulker homing ShulkerBullet must levitate Villager into Tripwire (LEVITATION_HIT=1)!");
            let sp = sim.entities.iter().find(|e| e.id == sp_id).unwrap();
            assert!(sp.pos[0] >= 12.8, "Spider must cross Cobweb unhindered! x={}", sp.pos[0]);
            assert!(sp.pos[1] < 2.95, "Overhang lip at (13,3,2) must cap Spider wall-climb below y=3! y={}", sp.pos[1]);

            // Shulker peek RPC + ShulkerBullet self-duplication!
            let (pk, armor_b) = sim.set_shulker_peek(sh1_id, 100).unwrap();
            assert_eq!((pk, armor_b), (100, 0));
            let sh_before = sim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Shulker, .. })).count();
            let sb_id = sim.next_entity_id;
            sim.next_entity_id += 1;
            sim.entities.push(Entity {
                id: sb_id,
                pos: [9.5, 1.5, 2.5],
                vel: [0.0, 0.0, 0.0],
                kind: EntityKind::Projectile { kind: ProjectileKind::ShulkerBullet, stuck: false },
                age: 0,
                on_ground: false,
                alive: true,
            });
            sim.entity_meta.entry(sb_id).or_default().shulker_bullet_target = Some(sh2_id);
            sim.step_ticks(4);
            let sh_after = sim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Shulker, .. })).count();
            assert!(sh_after > sh_before, "Shulker hit by another Shulker's bullet while open must duplicate! before={} after={}", sh_before, sh_after);

            // Candle-Cake eat_cake: pops red_candle & steps comparator 14 -> 12 -> ... -> 0!
            assert_eq!(sim.read_output("CAKE_SIGNAL"), Some(14));
            let (bites1, sig1, popped, eaten1) = sim.eat_cake(Pos::new(12, 1, 7)).unwrap();
            assert_eq!((bites1, sig1, popped.as_deref(), eaten1), (1, 12, Some("red_candle"), false));
            sim.step_ticks(4);
            assert_eq!(sim.read_output("CAKE_SIGNAL"), Some(12));
            for _ in 0..6 {
                let _ = sim.eat_cake(Pos::new(12, 1, 7)).unwrap();
            }
            sim.step_ticks(4);
            assert_eq!(sim.read_output("CAKE_SIGNAL"), Some(0));
            sim.assert_fast_grid_in_sync();
        }

        // 2. Template #99 (`nether_gold_blaze_strider_farm`):
        //    Zombified Piglin magma immunity + 35x10x35 anger cascade + Java 1.21.4 vs 26.1 angry XP/gold drop parity,
        //    Blaze 3-SmallFireball volley + Snowball 3-HP kill, Strider lava-walk vs shivering land + splash water!
        {
            let lab = get_template("nether_gold_blaze_strider_farm").unwrap();
            let mut sim21 = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            let mut sim26 = Simulator::from_circuit_version(&lab, MinecraftVersion::Java26_1);

            let zp_ids: Vec<u32> = sim21.entities.iter().filter(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ZombifiedPiglin, .. })).map(|e| e.id).collect();
            let blaze_id = sim21.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Blaze, .. })).unwrap().id;
            let lava_strider_id = sim21.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Strider, .. }) && e.pos[2] < 3.0).unwrap().id;
            let land_strider_id = sim21.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Strider, .. }) && e.pos[2] > 5.0).unwrap().id;

            // Provoke 1 Zombified Piglin -> 35x10x35 cascade angers ALL 3!
            let angered21 = sim21.provoke_zombified_piglins(Some(zp_ids[0]), None, 600).unwrap();
            assert_eq!(angered21.len(), 3, "35x10x35 alertOthers() must anger all 3 Zombified Piglins! got {:?}", angered21);
            let zp26_first = sim26.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::ZombifiedPiglin, .. })).unwrap().id;
            let angered26 = sim26.provoke_zombified_piglins(Some(zp26_first), None, 600).unwrap();
            assert_eq!(angered26.len(), 3);

            // Cross-version angry environmental death (via fall damage): Java 1.21.4 drops XP + gold_ingot; Java 26.1 drops 0 XP without player hurt!
            if let Some(e) = sim21.entities.iter_mut().find(|e| e.id == zp_ids[0]) {
                if let EntityKind::Mob { ref mut health, ref mut fall_distance, .. } = e.kind {
                    *health = 1.0;
                    *fall_distance = 10.0;
                }
                e.pos[1] = 2.5;
                e.vel[1] = -0.8;
                e.on_ground = false;
            }
            if let Some(e) = sim26.entities.iter_mut().find(|e| e.id == zp26_first) {
                if let EntityKind::Mob { ref mut health, ref mut fall_distance, .. } = e.kind {
                    *health = 1.0;
                    *fall_distance = 10.0;
                }
                e.pos[1] = 2.5;
                e.vel[1] = -0.8;
                e.on_ground = false;
            }
            sim21.step_ticks(4);
            sim26.step_ticks(4);
            let xp21 = sim21.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::XpOrb { .. })).count();
            let xp26 = sim26.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::XpOrb { .. })).count();
            assert!(xp21 >= 1, "Java 1.21.4 angry Zombified Piglin environmental death MUST drop XP orb!");
            assert_eq!(xp26, 0, "Java 26.1 angry Zombified Piglin environmental death must NOT drop XP without player damage! got {}", xp26);

            // Splash Strider + Fire Snowball at Blaze + step 85 GT!
            sim21.set_input("FIRE_SNOWBALL", 1).unwrap();
            sim21.set_input("SPLASH_STRIDER", 1).unwrap();
            let mut saw_small_fb = false;
            for _ in 0..85 {
                sim21.step_tick();
                if sim21.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Projectile { kind: ProjectileKind::SmallFireball, .. })) {
                    saw_small_fb = true;
                }
            }
            assert!(saw_small_fb, "Blaze must charge & fire SmallFireball volley at Villager target!");

            // Remaining Zombified Piglins survived Magma Block at full 20 HP!
            for &zid in &zp_ids[1..] {
                let hp = sim21.entities.iter().find(|e| e.id == zid).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 }).unwrap();
                assert_eq!(hp, 20.0, "Zombified Piglin must be fire/magma immune! hp={}", hp);
            }

            // Blaze took 3.0 HP snowball damage (20 -> 17)!
            let bl_hp = sim21.entities.iter().find(|e| e.id == blaze_id).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 }).unwrap();
            assert!(bl_hp <= 17.01, "Snowball must deal 3.0 HP to Blaze! hp={}", bl_hp);

            // Lava Strider stays afloat on lava (y >= 1.45, not shivering) & triggers STRIDER_WALK; Land Strider shivers & took water damage!
            let ls = sim21.entities.iter().find(|e| e.id == lava_strider_id).unwrap();
            assert!(ls.pos[1] >= 1.45, "Strider must walk on top of Lava! y={}", ls.pos[1]);
            assert!(!sim21.entity_meta.get(&lava_strider_id).map(|m| m.strider_shivering).unwrap_or(true), "Lava Strider must NOT shiver!");
            assert_eq!(sim21.read_output("STRIDER_WALK"), Some(1), "Lava Strider must cross Tripwire -> STRIDER_WALK=1!");
            assert!(sim21.entity_meta.get(&land_strider_id).map(|m| m.strider_shivering).unwrap_or(false), "Land Strider must shiver out of lava!");
            let land_hp = sim21.entities.iter().find(|e| e.id == land_strider_id).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 20.0 }).unwrap();
            assert!(land_hp < 20.0, "Splash water bottle must damage land Strider! hp={}", land_hp);
            sim21.assert_fast_grid_in_sync();
        }

        // 3. Template #100 (`milestone_100_aquatic_sniffer_tnt_park`):
        //    Dolphin's Grace + Turtle Helmet + Bubble Column Air Refill + Dry-Land Squid Suffocation,
        //    Underwater Coral/Seagrass Bonemeal, Sniffer Digging (1.21.4 vs 1.19.4 gate), Composter 1.21 Table,
        //    Enderman Block Pickup/Drop, Sand-Capped Underwater TNT Piercing & Bedrock Underwater TNT!
        {
            let lab = get_template("milestone_100_aquatic_sniffer_tnt_park").unwrap();
            let mut sim = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);

            let diver_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })).unwrap().id;
            let em_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Enderman, .. })).unwrap().id;
            let land_squid_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Squid, .. })).unwrap().id;

            // Enderman picks up grass_block at (6,1,6) -> block removed, held set; on clone killing drops grass_block!
            let (held, ok_pick) = sim.enderman_block(em_id, "pickup", Some(Pos::new(6, 1, 6))).unwrap();
            assert!(ok_pick && held.as_deref() == Some("grass_block"));
            assert!(sim.blocks.get(&Pos::new(6, 1, 6)).is_none());
            {
                let mut sim_em = sim.clone();
                let (_, died, _) = sim_em.damage_mob_ex(em_id, 100.0);
                assert!(died);
                assert!(sim_em.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "grass_block")), "Killed Enderman must drop held grass_block!");
            }

            // Composter 1.21 table (`seagrass` / `torchflower_seeds` / `pumpkin_pie`) raises COMPOST_LEVEL!
            let mut lvl = 0u8;
            for _ in 0..8 {
                let (pct, l, _) = sim.compost_item(Pos::new(9, 1, 5), "pumpkin_pie").unwrap();
                assert_eq!(pct, 100);
                lvl = l;
            }
            assert!(lvl >= 1, "Composting pumpkin_pie must fill composter! lvl={}", lvl);
            let (tf_pct, _, _) = sim.compost_item(Pos::new(9, 1, 5), "torchflower_seeds").unwrap();
            assert_eq!(tf_pct, 30);

            // Underwater bone meal + Sand-capped underwater TNT ignition!
            sim.set_input("BONEMEAL_REEF", 1).unwrap();
            sim.set_input("IGNITE_UW_TNT", 1).unwrap();
            sim.step_ticks(30);

            // Dolphin granted Dolphin's Grace to diver!
            assert!(sim.entity_meta.get(&diver_id).map(|m| m.dolphins_grace_ticks > 0).unwrap_or(false), "Dolphin must grant dolphins_grace_ticks to nearby swimmer!");

            // Underwater bonemeal grew tube_coral_fan or seagrass at (2,1,4)!
            assert!(
                matches!(sim.blocks.get(&Pos::new(2, 1, 4)), Some(Block::Custom { id, .. }) if id == "tube_coral_fan" || id == "seagrass" || id == "tall_seagrass"),
                "Underwater bone_meal over tube_coral_block must grow coral/seagrass! got {:?}",
                sim.blocks.get(&Pos::new(2, 1, 4))
            );

            // Step to GT 105: Sand-capped underwater TNT explodes & destroys Stone at (14,1,2) (water floods into the crater!); Sniffer digs ancient seeds!
            sim.step_ticks(75);
            assert!(
                !matches!(sim.blocks.get(&Pos::new(14, 1, 2)), Some(Block::Solid { .. })),
                "Sand-capped underwater TNT MUST pierce water and destroy Stone at (14,1,2)! got {:?}",
                sim.blocks.get(&Pos::new(14, 1, 2))
            );
            assert!(
                sim.explosions.iter().any(|ex| ex.destroyed_positions.contains(&Pos::new(14, 1, 2))),
                "Explosion record must list destroyed Stone at (14,1,2)!"
            );
            assert!(
                sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "torchflower_seeds" || name == "pitcher_pod")),
                "Sniffer on moss_block must dig torchflower_seeds or pitcher_pod!"
            );
            assert!(sim.read_output("COMPOST_LEVEL").unwrap_or(0) >= 1, "Composter comparator must report COMPOST_LEVEL >= 1!");

            // Version gate: Sniffer must NOT dig on Java 1.18 (has_sniffer == false)!
            let mut sim18 = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_18);
            sim18.step_ticks(120);
            assert!(
                !sim18.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "torchflower_seeds" || name == "pitcher_pod")),
                "Java 1.18 must gate Sniffer digging (has_sniffer=false)!"
            );

            // Dry-land Squid suffocates after 300 GT + damage ticks -> drops ink_sac!
            sim.step_ticks(320);
            let squid_alive = sim.entities.iter().any(|e| e.id == land_squid_id && e.alive);
            assert!(!squid_alive, "Dry-land Squid must suffocate & die after 300 GT out of water!");
            assert!(
                sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "ink_sac")),
                "Suffocated Squid must drop ink_sac!"
            );

            // Bedrock `underwater_tnt` destroys underwater Stone without Sand cap; Java ignores underwater_tnt!
            let mut uw_c = Circuit::new("uw_tnt_bedrock");
            for x in 0..=4 { for z in 0..=4 { uw_c.set(Pos::new(x, 0, z), Block::Obsidian); } }
            for x in 1..=3 { for z in 1..=3 { uw_c.set(Pos::new(x, 1, z), Block::Fluid { kind: FluidKind::Water, level: 0 }); } }
            // A wall keeps the water still, so the lit TNT stays next to the stone.
            for i in 0..=4 { for p in [(i, 0), (i, 4), (0, i), (4, i)] { uw_c.set(Pos::new(p.0, 1, p.1), Block::Obsidian); } }
            uw_c.set(Pos::new(2, 1, 2), Block::custom("underwater_tnt", BTreeMap::new()));
            uw_c.set(Pos::new(3, 1, 2), Block::Solid { material: Material::Stone });
            let mut uw_bed = Simulator::from_circuit_version(&uw_c, MinecraftVersion::Bedrock1_21);
            let _ = uw_bed.ignite_block(Pos::new(2, 1, 2), false).unwrap();
            uw_bed.step_ticks(85);
            assert!(
                !matches!(uw_bed.blocks.get(&Pos::new(3, 1, 2)), Some(Block::Solid { .. })),
                "Bedrock underwater_tnt MUST destroy submerged Stone without Sand cap! got {:?}",
                uw_bed.blocks.get(&Pos::new(3, 1, 2))
            );
            assert!(uw_bed.explosions.iter().any(|ex| ex.destroyed_positions.contains(&Pos::new(3, 1, 2))));
            sim.assert_fast_grid_in_sync();
        }
    }

    #[test]
    fn test_wave19_lingering_creeper_evoker_bee_goat_ravager_cauldron_bookshelf_pufferfish() {
        use crate::library::{get_template, list_templates};
        use crate::sim::Simulator;
        use crate::types::{Block, EntityKind, MobKind, Pos};
        use crate::versions::MinecraftVersion;
        use std::collections::BTreeMap;

        let tpls = list_templates();
        assert_eq!(tpls.len(), 109, "Expected 109 templates, got {}", tpls.len());

        // 1. Template #101 (`lingering_creeper_evoker_arena`):
        //    Lingering AreaEffectCloud + DragonFireball + Bottle Harvest, Creeper Proximity Fuse + Status Cloud + Ocelot Flee,
        //    Evoker 16-Fang/5+8 Ring + 3-Vex Starvation + Wololo + Totem of Undying!
        {
            let arena = get_template("lingering_creeper_evoker_arena").unwrap();
            let mut sim = Simulator::from_circuit_version(&arena, MinecraftVersion::Java1_21_4);
            let creeper_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Creeper, .. })).unwrap().id;
            let evoker_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Evoker, .. })).unwrap().id;
            let villager_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Villager, .. })).unwrap().id;
            let sheep_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Sheep, .. })).unwrap().id;

            // Fire lingering_poison dispenser -> spawns AreaEffectCloud (radius 3.0 -> shrinks -0.005/GT)!
            sim.set_input("FIRE_LINGERING", 1).unwrap();
            sim.step_ticks(20);
            let cloud_opt = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::AreaEffectCloud { is_dragon_breath: false, .. }));
            assert!(cloud_opt.is_some(), "Dispenser lingering_poison must spawn AreaEffectCloud!");

            // Launch DragonFireball -> impacts floor -> spawns expanding Dragon Breath cloud -> bottle harvest returns dragon_breath!
            let (df_id, _, _) = sim.launch_lingering("throw", "dragon_fireball", [2.5, 2.5, 4.5], [0.0, -0.5, 0.0], "harming").unwrap();
            assert!(df_id.is_some());
            sim.step_ticks(6);
            assert!(
                sim.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::AreaEffectCloud { is_dragon_breath: true, .. })),
                "DragonFireball impact must spawn Dragon Breath AreaEffectCloud!"
            );
            let (_, harv, rad_after) = sim.launch_lingering("bottle_breath", "dragon_fireball", [2.5, 1.5, 4.5], [0.0, 0.0, 0.0], "").unwrap();
            assert_eq!(harv.as_deref(), Some("dragon_breath"));
            assert!(rad_after.unwrap_or(9.0) < 2.7, "Bottling dragon breath must shrink cloud by -0.5! rad={:?}", rad_after);

            // Creeper flees Ocelot South (z increases from 2.5) + proximity fuse swell/cancel + status cloud on detonation!
            let c_z_after_flee = sim.entities.iter().find(|e| e.id == creeper_id).unwrap().pos[2];
            assert!(c_z_after_flee > 3.2, "Creeper must flee Ocelot! z={}", c_z_after_flee);
            // Set Creeper slowness, place player within 3.0 blk for 10 GT -> swell > 0; move player > 7.0 blk -> unwinds to 0!
            sim.entity_meta.entry(creeper_id).or_default().slowness_ticks = 200;
            sim.entity_meta_flags |= crate::physics::EM_HAS_STATUS;
            let cp_now = sim.entities.iter().find(|e| e.id == creeper_id).unwrap().pos;
            sim.environment.player_pos = Some([cp_now[0], cp_now[1], cp_now[2] + 1.5]);
            sim.step_ticks(10);
            let swell1 = sim.entity_meta.get(&creeper_id).map(|m| m.creeper_swell).unwrap_or(0);
            assert!(swell1 >= 8, "Creeper within 3 blk of player must swell! swell={}", swell1);
            sim.environment.player_pos = Some([cp_now[0], cp_now[1], cp_now[2] + 15.0]);
            sim.step_ticks(15);
            let swell2 = sim.entity_meta.get(&creeper_id).map(|m| m.creeper_swell).unwrap_or(0);
            assert_eq!(swell2, 0, "Creeper must cancel swell back to 0 when player moves > 7 blk!");
            // Force-ignite Creeper -> detonates after 30 GT & leaves slowness AreaEffectCloud!
            let _ = sim.trigger_mob_combat(creeper_id, "ignite_creeper", None, None, true).unwrap();
            sim.step_ticks(32);
            assert!(!sim.entities.iter().any(|e| e.id == creeper_id && e.alive), "Ignited Creeper must detonate after 30 GT!");
            assert!(
                sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::AreaEffectCloud { effect, .. } if effect == "slowness")),
                "Status-afflicted Creeper explosion must spawn slowness AreaEffectCloud!"
            );

            // Evoker Wololo (blue Sheep 11 -> red 14), 16-fang line, 5+8 ring, 3-Vex batch + Totem of Undying resurrection!
            let mut sim_ev = Simulator::from_circuit_version(&arena, MinecraftVersion::Java1_21_4);
            sim_ev.entity_meta.entry(sheep_id).or_default().sheep_color = 11;
            let (wololo_ids, _, _, _) = sim_ev.trigger_mob_combat(evoker_id, "cast_evoker_spell", None, Some("wololo"), true).unwrap();
            assert_eq!(wololo_ids, vec![sheep_id]);
            assert_eq!(sim_ev.entity_meta.get(&sheep_id).map(|m| m.sheep_color), Some(14));
            let (line_ids, _, _, _) = sim_ev.trigger_mob_combat(evoker_id, "cast_evoker_spell", Some([14.5, 1.0, 5.5]), Some("fangs_line"), true).unwrap();
            assert_eq!(line_ids.len(), 16, "Evoker fangs_line must spawn 16 fangs!");
            let (ring_ids, _, _, _) = sim_ev.trigger_mob_combat(evoker_id, "cast_evoker_spell", Some([12.5, 1.0, 2.5]), Some("fangs_ring"), true).unwrap();
            assert_eq!(ring_ids.len(), 13, "Evoker fangs_ring must spawn 5+8=13 fangs!");
            let (vex_ids, _, _, _) = sim_ev.trigger_mob_combat(evoker_id, "cast_evoker_spell", None, Some("summon_vex"), true).unwrap();
            assert_eq!(vex_ids.len(), 3, "Evoker summon_vex must spawn batch of 3 Vexes!");
            for &vid in &vex_ids {
                let vlt = sim_ev.entity_meta.get(&vid).and_then(|m| m.vex_life_ticks).unwrap_or(0);
                assert!((600..=2380).contains(&vlt), "Vex starvation timer must be in 600..=2380 GT, got {}", vlt);
            }
            // Equip Totem on Villager + inflict Poison -> fatal 50 HP hit resurrects with HP=1.0, Absorption=8.0, Regen=900, FireRes=800, Poison=0!
            sim_ev.entity_meta.entry(villager_id).or_default().poison_ticks = 200;
            let (_, _, _, oh) = sim_ev.trigger_mob_combat(villager_id, "equip_totem", None, None, true).unwrap();
            assert_eq!(oh.as_deref(), Some("totem_of_undying"));
            let (_, died, _) = sim_ev.damage_mob_ex(villager_id, 50.0);
            assert!(!died, "Totem of Undying MUST prevent non-void death!");
            let vm = sim_ev.entity_meta.get(&villager_id).unwrap();
            assert!(vm.offhand_item.is_none(), "Totem must be consumed!");
            assert_eq!(vm.poison_ticks, 0, "Totem must clear negative status effects!");
            assert_eq!(vm.regeneration_ticks, 900);
            assert_eq!(vm.absorption_hp, 8.0);
            assert_eq!(vm.fire_resistance_ticks, 800);
            sim.assert_fast_grid_in_sync();
            sim_ev.assert_fast_grid_in_sync();
        }

        // 2. Template #102 (`bee_goat_ravager_village_ranch`):
        //    Bee Nectar Crop Growth + Campfire Pacification vs Dispenser Harvest, Goat Ramming & `#snaps_goat_horn` Drop,
        //    Ravager 40-GT Shield-Stun -> 20-GT Roar (6 HP + KB), and Villager `last_slept_gt <= 24000` / Bedrock Iron Golem Parity!
        {
            let ranch = get_template("bee_goat_ravager_village_ranch").unwrap();
            let mut sim = Simulator::from_circuit_version(&ranch, MinecraftVersion::Java1_21_4);
            let goat_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Goat, .. })).unwrap().id;
            let rav_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Ravager, .. })).unwrap().id;
            let sheep_id = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Sheep, .. })).unwrap().id;

            // Pacified hive (1,2,5) above campfire: player harvest angers 0 bees!
            let (pac1, cpos1, lvl1, item1, cnt1, ang1) = sim.harvest_beehive(Pos::new(1, 2, 5), "shears", "player").unwrap();
            assert!(pac1 && cpos1 == Some(Pos::new(1, 1, 5)) && lvl1 == 0 && item1 == "honeycomb" && cnt1 == 3 && ang1 == 0);
            // Unpacified hive (4,2,5): dispenser harvest angers 0 bees; refill & player harvest angers >= 1 bee!
            let (pac2, _, _, item2, cnt2, ang2) = sim.harvest_beehive(Pos::new(4, 2, 5), "glass_bottle", "dispenser").unwrap();
            assert!(!pac2 && item2 == "honey_bottle" && cnt2 == 1 && ang2 == 0, "Dispenser harvest must NEVER anger bees!");
            if let Some(Block::Custom { props, .. }) = sim.blocks.get_mut(&Pos::new(4, 2, 5)) {
                props.insert("honey_level".into(), "5".into());
            }
            let (pac3, _, _, _, _, ang3) = sim.harvest_beehive(Pos::new(4, 2, 5), "shears", "player").unwrap();
            assert!(!pac3 && ang3 >= 1, "Player harvest without campfire MUST anger nearby bees! angered={}", ang3);

            // Goat rams into packed_ice at (6,2,6) -> snaps left horn & drops goat_horn!
            let _ = sim.trigger_mob_combat(goat_id, "trigger_goat_ram", Some([6.5, 2.02, 6.5]), None, true).unwrap();
            // Ravager shield-block -> 40-GT stun -> roar at +50 GT dealing 6.0 HP + KB to nearby Sheep!
            let (_, stun_t, _, _) = sim.trigger_mob_combat(rav_id, "shield_block_ravager", None, None, true).unwrap();
            assert_eq!(stun_t, 40);
            let sheep_hp0 = match sim.entities.iter().find(|e| e.id == sheep_id).unwrap().kind {
                EntityKind::Mob { health, .. } => health,
                _ => 0.0,
            };
            sim.step_ticks(60);
            assert!(
                sim.entity_meta.get(&goat_id).map(|m| m.goat_left_horn_lost).unwrap_or(false),
                "Goat slamming packed_ice must snap left horn!"
            );
            let horn_dropped_or_collected = sim.entities.iter().any(|e| e.alive && matches!(&e.kind, EntityKind::Item { name, .. } if name == "goat_horn"))
                || sim.inventories.get(&Pos::new(6, 1, 5)).map(|inv| inv.total_items() > 0).unwrap_or(false)
                || sim.inventories.get(&Pos::new(7, 1, 5)).map(|inv| inv.total_items() > 0).unwrap_or(false);
            assert!(horn_dropped_or_collected, "Snapped goat_horn must drop and/or enter hopper/chest!");
            let sheep_hp1 = match sim.entities.iter().find(|e| e.id == sheep_id).unwrap().kind {
                EntityKind::Mob { health, .. } => health,
                _ => 0.0,
            };
            assert!(sheep_hp1 <= sheep_hp0 - 5.9, "Ravager post-stun roar must deal 6.0 HP to nearby Sheep! {} -> {}", sheep_hp0, sheep_hp1);

            // Iron Golem sleep & Bedrock parity: sleep-deprived (`gt = 30000, last_slept_gt = 0`) Java villagers spawn 0 golems; Bedrock (<10 villagers) spawns 0 golems!
            let mut sim_stale = Simulator::from_circuit_version(&ranch, MinecraftVersion::Java1_21_4);
            sim_stale.gt = 30_000;
            sim_stale.step_ticks(40);
            assert!(
                !sim_stale.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. })),
                "Sleep-deprived Java villagers (gt - last_slept > 24000) must NOT summon Iron Golem!"
            );
            let mut sim_bed = Simulator::from_circuit_version(&ranch, MinecraftVersion::Bedrock1_21);
            sim_bed.step_ticks(40);
            assert!(
                !sim_bed.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. })),
                "Bedrock 1.21 with < 10 villagers must NOT summon Iron Golem via Java panic shortcut!"
            );
            sim.assert_fast_grid_in_sync();
        }

        // 3. Template #103 (`bedrock_cauldron_bookshelf_pufferfish_lab`):
        //    Bedrock vs Java Potion Cauldron + 16/32/64 Tipped Arrows + Fizz Evaporation,
        //    Chiseled Bookshelf 6-Slot Persistence & Lectern Exact Formula + 2-GT Pulse,
        //    and Pufferfish 3-Stage Proximity Hitbox-Expansion Wireless Detector!
        {
            let lab = get_template("bedrock_cauldron_bookshelf_pufferfish_lab").unwrap();
            // Bedrock Potion Cauldron: pour x3 -> SS=3 -> dip 64 arrows -> 64 tipped_arrow_swiftness & SS=0; cross-potion -> fizz!
            let mut sim_b = Simulator::from_circuit_version(&lab, MinecraftVersion::Bedrock1_21);
            for exp_lvl in 1..=3u8 {
                let (allowed, _, lvl, _, _, _, _, ss) = sim_b.interact_cauldron(Pos::new(1, 1, 3), "pour_potion", Some("swiftness"), 16).unwrap();
                assert!(allowed && lvl == exp_lvl && ss == exp_lvl);
            }
            sim_b.step_ticks(4);
            assert_eq!(sim_b.read_output("OUT_CAULDRON_SS"), Some(3));
            let (allowed, _, lvl_after, _, _, ret_item, ret_cnt, ss_after) = sim_b.interact_cauldron(Pos::new(1, 1, 3), "dip_arrows", None, 64).unwrap();
            assert!(allowed && lvl_after == 0 && ss_after == 0 && ret_item.as_deref() == Some("tipped_arrow_swiftness") && ret_cnt == 64);
            let _ = sim_b.interact_cauldron(Pos::new(1, 1, 3), "pour_potion", Some("swiftness"), 16).unwrap();
            let (_, _, lvl_ev, _, evap, _, _, _) = sim_b.interact_cauldron(Pos::new(1, 1, 3), "pour_potion", Some("poison"), 16).unwrap();
            assert!(evap && lvl_ev == 0, "Mixing mismatched potions in Bedrock cauldron must fizz-evaporate!");

            // Java 1.21.4: Potion cauldron rejected (`allowed == false`), Chiseled Bookshelf, Lectern, and Pufferfish all exact!
            let mut sim_j = Simulator::from_circuit_version(&lab, MinecraftVersion::Java1_21_4);
            let (allowed_j, _, _, _, _, _, _, _) = sim_j.interact_cauldron(Pos::new(1, 1, 3), "pour_potion", Some("swiftness"), 16).unwrap();
            assert!(!allowed_j, "Java Edition must reject potion cauldron storage!");

            // Chiseled Bookshelf slot 4 insert -> SS=5 & Observer toggles bulb; extract slot 4 -> SS STILL 5!
            let (_, act_in, _, last1, _, _, _, ss1, _) = sim_j.interact_bookshelf(Pos::new(6, 1, 2), Some(4), Some("book"), None, None, None).unwrap();
            assert_eq!(act_in, "insert");
            assert_eq!(last1, Some(5));
            assert_eq!(ss1, 5);
            sim_j.step_ticks(6);
            assert_eq!(sim_j.read_output("OUT_BOOKSHELF_SS"), Some(5));
            assert_eq!(sim_j.read_output("OUT_SLOT_OBS"), Some(1));
            let (_, act_ex, _, last2, _, _, item_ex, ss2, _) = sim_j.interact_bookshelf(Pos::new(6, 1, 2), Some(4), None, None, None, None).unwrap();
            assert_eq!(act_ex, "extract");
            assert_eq!(item_ex.as_deref(), Some("book"));
            assert_eq!(last2, Some(5));
            assert_eq!(ss2, 5, "Chiseled Bookshelf last_interacted_slot must persist after removing last book!");

            // Lectern place_book(15) + turn_page(8) -> SS=8 + 2-GT pulse on OUT_LECTERN_PULSE!
            let _ = sim_j.interact_bookshelf(Pos::new(6, 1, 6), None, Some("written_book"), Some("place_book"), Some(1), Some(15)).unwrap();
            let (_, _, _, _, pg, tp, _, lss, pulsed) = sim_j.interact_bookshelf(Pos::new(6, 1, 6), None, None, Some("turn_page"), Some(8), Some(15)).unwrap();
            assert!(pulsed && pg == Some(8) && tp == Some(15) && lss == 8);
            assert_eq!(sim_j.read_output("OUT_LECTERN_PULSE"), Some(1), "Lectern turn_page must emit immediate 2-GT pulse!");
            sim_j.step_ticks(4);
            assert_eq!(sim_j.read_output("OUT_LECTERN_SS"), Some(8));
            assert_eq!(sim_j.read_output("OUT_LECTERN_PULSE"), Some(0), "Lectern 2-GT pulse must clear after 2 GT!");

            // Pufferfish silent wireless proximity detector: deflated = OFF, player within 3.5 blk -> inflates 0->1->2 -> hitbox crosses plate -> ON!
            sim_j.step_ticks(10);
            assert_eq!(sim_j.read_output("OUT_PUFFER_DETECT"), Some(0), "Deflated Pufferfish must NOT trigger adjacent plate!");
            sim_j.environment.player_pos = Some([14.5, 1.0, 3.5]);
            sim_j.step_ticks(45);
            let p_id = sim_j.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Pufferfish, .. })).unwrap().id;
            assert_eq!(sim_j.entity_meta.get(&p_id).map(|m| m.puffer_state), Some(2), "Pufferfish must reach puff_state=2 after 40 GT!");
            assert_eq!(sim_j.read_output("OUT_PUFFER_DETECT"), Some(1), "Full-puffed Pufferfish (0.70) must expand onto (13,1,3) plate and toggle OUT_PUFFER_DETECT!");

            // Subtle Bug #4 & #5 regressions: CaveSpider Poison immunity + deoxidizing exposed_copper_bulb -> native Block::CopperBulb!
            assert!(crate::physics::is_poison_immune(MobKind::Spider) && crate::physics::is_poison_immune(MobKind::CaveSpider));
            assert!(MobKind::Wither.is_undead_mob() && MobKind::Phantom.is_undead_mob() && MobKind::ZombieVillager.is_undead_mob());
            let mut bulb_c = Circuit::new("bulb_deox");
            bulb_c.set(Pos::new(2, 0, 2), Block::solid());
            let mut ebp = BTreeMap::new();
            ebp.insert("lit".into(), "true".into());
            bulb_c.set(Pos::new(2, 1, 2), Block::custom("exposed_copper_bulb", ebp));
            let mut bsim = Simulator::from_circuit_version(&bulb_c, MinecraftVersion::Java1_21_4);
            bsim.strike_lightning(Pos::new(2, 1, 2));
            assert!(
                matches!(bsim.blocks.get(&Pos::new(2, 1, 2)), Some(Block::CopperBulb { lit: true, .. })),
                "Lightning deoxidizing exposed_copper_bulb must restore native Block::CopperBulb! got {:?}",
                bsim.blocks.get(&Pos::new(2, 1, 2))
            );
            sim_j.assert_fast_grid_in_sync();
        }
    }

    /// A machine where every part carries the signal has nothing to trim: compact has to rebuild it.
    #[test]
    fn test_compact_rebuilds_a_sprawling_machine() {
        let j = crate::json::Json::parse(include_str!("testdata/sprawling_xor.json")).unwrap();
        let big = crate::json::circuit_from_json(&j).unwrap();
        let cfg = OptimizeConfig { steps: 200, ..OptimizeConfig::default() };
        let vectors = build_vectors_from_spec(&big, "Y = A ^ B", None).unwrap();
        assert!(evaluate_candidate(&big, &vectors, &cfg).verified);
        let rep = optimize_circuit(&big, &vectors, &cfg);
        assert!(rep.best_metrics.verified);
        assert!(rep.best_circuit.blocks.len() <= 35, "{} blocks", rep.best_circuit.blocks.len());
        // the first lever stays where the player put it, and the names stay
        assert_eq!(rep.best_circuit.inputs[0].pos, big.inputs[0].pos);
        assert_eq!(rep.best_circuit.outputs[0].name, "Y");
        assert!(matches!(rep.best_circuit.blocks.get(&rep.best_circuit.inputs[1].pos), Some(Block::Lever { .. })));

        // not every input asked for: the function is unknown, so nothing is rebuilt from a guess
        let some = &vectors[..3];
        let rep = optimize_circuit(&big, some, &OptimizeConfig { steps: 1, run_final_prune: false, ..cfg.clone() });
        assert!(rep.best_circuit.blocks.len() > 150);
        // a fixed editing area: stay inside it, no rebuild
        let b = Bounds::new(Pos::new(20, 1, 20), Pos::new(21, 2, 21));
        let rep = optimize_circuit(&big, &vectors, &OptimizeConfig { steps: 1, run_final_prune: false, editable_bounds: Some(b), ..cfg });
        assert!(rep.best_circuit.blocks.len() > 150);
    }

    #[test]
    fn test_wave20_10_mechanics_4_mobs_and_3_templates() {
        use crate::library::*;
        use crate::versions::MinecraftVersion;
        use crate::world_logic::{
            analyze_world_logic, compute_light_grid, spawn_classes_at, Biome, WorldEnvironment,
        };

        // 1. Template #104: Jukebox fast-path idle torch fix + Allay dancing & duplication + Parrot mimicry & Java/Bedrock cookie + Rabbit raid + Coral dry!
        {
            let c104 = build_jukebox_allay_parrot_duplicator();
            let mut sj = Simulator::from_circuit_version(&c104, MinecraftVersion::Java1_21_4);
            assert_eq!(sj.read_output("JUKEBOX_IDLE_TORCH"), Some(1), "Idle jukebox torch starts ON");
            sj.set_input("PLAY_DISC", 1).unwrap();
            sj.step_ticks(6);
            assert_eq!(sj.read_output("JUKEBOX_IDLE_TORCH"), Some(0), "Playing jukebox must turn attached torch OFF!");
            let allay_id = sj.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Allay, .. })).unwrap().id;
            let parrot_id = sj.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Parrot, .. })).unwrap().id;
            assert!(sj.entity_meta.get(&allay_id).map(|m| m.allay_dancing).unwrap_or(false), "Allay within 3 blk of playing jukebox must dance!");
            assert!(sj.entity_meta.get(&parrot_id).map(|m| m.parrot_dancing).unwrap_or(false), "Parrot within 3 blk of playing jukebox must dance!");
            assert_eq!(sj.entity_meta.get(&parrot_id).and_then(|m| m.parrot_mimic_kind), Some(MobKind::Creeper), "Parrot within 20 blk of Creeper must mimic creeper!");

            // Allay amethyst duplication + 6000-GT cooldown
            let (act, dup_id, _, _, _) = sj.feed_mob(allay_id, "amethyst_shard").unwrap();
            assert_eq!(act, "duplicated");
            assert!(dup_id.is_some());
            assert_eq!(sj.entity_meta.get(&allay_id).map(|m| m.allay_duplication_cooldown), Some(6000));
            let (act2, dup2, _, _, _) = sj.feed_mob(allay_id, "amethyst_shard").unwrap();
            assert_eq!(act2, "noop");
            assert!(dup2.is_none());

            // Java Parrot cookie instant kill vs Bedrock Fatal Poison V!
            let (pact_j, _, _, _, palive_j) = sj.feed_mob(parrot_id, "cookie").unwrap();
            assert_eq!(pact_j, "killed_by_cookie");
            assert!(!palive_j, "Java Parrot fed cookie must die immediately!");

            let mut sb = Simulator::from_circuit_version(&c104, MinecraftVersion::Bedrock1_21);
            let pb_id = sb.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Parrot, .. })).unwrap().id;
            let (pact_b, _, _, fp_b, palive_b) = sb.feed_mob(pb_id, "cookie").unwrap();
            assert_eq!(pact_b, "fatal_poison");
            assert!(palive_b && fp_b >= 19000, "Bedrock Parrot fed cookie must receive Fatal Poison V!");
            sb.step_ticks(120);
            assert!(!sb.entities.iter().any(|e| e.id == pb_id && e.alive), "Bedrock Fatal Poison must kill Parrot past 1 HP!");

            // Wait for 20-GT jukebox song to finish (still has_record=true, playing=false -> torch MUST turn back ON!), Rabbit raid, and Coral dry!
            sj.step_ticks(110);
            assert_eq!(sj.read_output("JUKEBOX_IDLE_TORCH"), Some(1), "Finished jukebox (has_record=true, playing=false) MUST re-light attached torch!");
            assert_eq!(sj.read_output("RABBIT_RAID_DETECTED"), Some(1), "Rabbit must raid mature carrots and trip Observer -> CopperBulb!");
            assert_eq!(sj.read_output("CORAL_DRIED"), Some(1), "Dry tube_coral_block must die in 60..=99 GT and trip Observer -> CopperBulb!");
            assert!(
                matches!(sj.blocks.get(&Pos::new(13, 1, 3)), Some(Block::Custom { id, .. }) if id == "dead_tube_coral_block"),
                "Expected dead_tube_coral_block at (13,1,3)"
            );
            assert!(
                matches!(sj.blocks.get(&Pos::new(13, 1, 6)), Some(Block::Custom { id, .. }) if id == "brain_coral_block"),
                "Hydrated brain_coral_block must stay alive!"
            );
            sj.assert_fast_grid_in_sync();
        }

        // 2. Template #105: Axolotl bucket dispenser + Guardian assist Regen/Mining-Fatigue clear + Play Dead + Crossbow Piercing/Spectral (Java vs Bedrock) + Shield + Impaling/Loyalty Trident!
        {
            let c105 = build_axolotl_guardian_trident_arena();
            let mut sj = Simulator::from_circuit_version(&c105, MinecraftVersion::Java1_21_4);
            sj.environment.player_pos = Some([3.5, 1.0, 3.5]);
            sj.player_mining_fatigue_ticks = 600;
            sj.set_input("DISPENSE_AXOLOTL", 1).unwrap();
            sj.step_ticks(10);
            assert!(
                sj.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Axolotl, .. })).count() >= 2,
                "Dispenser axolotl_bucket must spawn a live Axolotl!"
            );
            // Hurt the Guardian to 1 HP so Axolotl finishes it -> Assist Regen + Mining Fatigue cleared!
            let guard_id = sj.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Guardian, .. })).unwrap().id;
            let _ = sj.damage_mob_ex(guard_id, 29.0);
            sj.step_ticks(30);
            assert!(sj.player_regeneration_ticks >= 100, "Axolotl assisting Guardian kill must grant Regeneration!");
            assert_eq!(sj.player_mining_fatigue_ticks, 0, "Axolotl assisting Guardian kill must clear Mining Fatigue!");

            // Axolotl Play Dead when hurt underwater below 50% HP (14 -> 6 HP)
            let ax_id = sj.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Axolotl, .. })).unwrap().id;
            let _ = sj.damage_mob_ex(ax_id, 8.0);
            sj.step_ticks(2);
            assert!(sj.entity_meta.get(&ax_id).map(|m| m.play_dead_ticks > 0).unwrap_or(false), "Damaged underwater Axolotl must enter Play Dead!");

            // Shield block + Axe 100-GT disable + Piercing bypass + Spectral Glowing (Java) vs no Glowing (Bedrock)
            let z_id = sj.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. })).unwrap().id;
            let h_id = sj.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Husk, .. })).unwrap().id;
            let _ = sj.equip_mob_w20(z_id, "shield", None, Some(true)).unwrap();
            let (d_blk, _, _, blocked, _) = sj.damage_mob_with_weapon(z_id, 8.0, false);
            assert!(blocked && d_blk == 0.0, "Raised Shield must block non-axe melee hit!");
            let (_, _, _, blk_axe, dis_gt) = sj.damage_mob_with_weapon(z_id, 8.0, true);
            assert!(blk_axe && dis_gt == 100, "Axe hit must disable raised Shield for 100 GT!");
            let (d_after, _, _, blk_after, _) = sj.damage_mob_with_weapon(z_id, 4.0, false);
            assert!(!blk_after && d_after > 0.0, "Subsequent hit during 100-GT Shield disable must land!");

            // Let 10-GT hurt invulnerability expire, then re-raise shield on Zombie and shoot Piercing IV + Spectral arrow through BOTH Zombie & Husk!
            sj.step_ticks(12);
            sj.entity_meta.entry(z_id).or_default().shield_disabled_ticks = 0;
            let _ = sj.equip_mob_w20(z_id, "shield", None, Some(true)).unwrap();
            let _ = sj.shoot_crossbow([9.5, 1.5, 3.5], [1.0, 0.0, 0.0], 4, true, None, false);
            sj.step_ticks(8);
            assert!(sj.entity_meta.get(&z_id).map(|m| m.glowing_ticks > 0).unwrap_or(false), "Java Spectral+Piercing arrow must pierce Shield & apply Glowing to Zombie!");
            assert!(sj.entity_meta.get(&h_id).map(|m| m.glowing_ticks > 0).unwrap_or(false), "Java Piercing IV arrow must continue through Zombie to hit Husk!");

            // Bedrock: Spectral arrow must NOT apply Glowing, while Impaling V hits wet non-aquatic Husk!
            let mut sb = Simulator::from_circuit_version(&c105, MinecraftVersion::Bedrock1_21);
            sb.environment.weather = crate::world_logic::Weather::Rain;
            let zb_id = sb.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Zombie, .. })).unwrap().id;
            let _ = sb.shoot_crossbow([9.5, 1.5, 3.5], [1.0, 0.0, 0.0], 0, true, None, false);
            sb.step_ticks(4);
            assert_eq!(sb.entity_meta.get(&zb_id).map(|m| m.glowing_ticks).unwrap_or(0), 0, "Bedrock must NOT apply Spectral Arrow Glowing!");

            let hb_id = sb.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Husk, .. })).unwrap().id;
            let hp_before_b = match sb.entities.iter().find(|e| e.id == hb_id).unwrap().kind { EntityKind::Mob { health, .. } => health, _ => 0.0 };
            let tid_b = sb.launch_trident([11.5, 1.5, 3.5], [1.0, 0.0, 0.0], 5, 3, false, Some([7.0, 1.5, 3.5]));
            sb.step_ticks(3);
            let hp_after_b = sb.entities.iter().find(|e| e.id == hb_id && e.alive).map(|e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 }).unwrap_or(0.0);
            assert!(hp_before_b - hp_after_b >= 18.0, "Bedrock Impaling V in rain must deal 8 + 12.5 = 20.5 dmg to wet Husk! dealt={}", hp_before_b - hp_after_b);
            assert!(
                sb.entity_meta.get(&tid_b).map(|m| m.trident_returning).unwrap_or(false),
                "Loyalty III Trident must enter returning state after striking Husk!"
            );
            sb.step_ticks(30);
            assert!(
                !sb.entities.iter().any(|e| e.id == tid_b && e.alive),
                "Loyalty III Trident must fly back and be collected at owner_pos!"
            );
        }

        // 3. Template #106: Cocoa 3x harvest into Barrel + Husk 2-stage drown + Snow Golem snow trail vs Desert melt + XP Orb Mending + Biome Spawn Matrix!
        {
            let c106 = build_swamp_husk_snowgolem_biome_lab();
            let mut sim = Simulator::from_circuit_version(&c106, MinecraftVersion::Java1_21_4);
            sim.player_mending_damage = 10;
            sim.environment.player_pos = Some([12.6, 1.0, 6.0]);
            sim.set_input("HARVEST_COCOA", 1).unwrap();
            sim.step_ticks(36);
            let barrel_beans: u32 = sim.inventories.get(&Pos::new(4, 1, 3)).map(|inv| {
                inv.slots.iter().flatten().filter(|s| s.item == "cocoa_beans").map(|s| s.count as u32).sum()
            }).unwrap_or(0);
            assert_eq!(barrel_beans, 3, "Harvesting mature age=2 cocoa pod must deliver 3x cocoa_beans into Barrel!");
            assert_eq!(sim.player_mending_damage, 0, "7 XP collected (3+4) must repair 10 Mending damage (using 5 XP)!");
            assert_eq!(sim.player_xp_collected, 2, "Remaining 2 XP after Mending repair must go to player XP!");
            assert!(
                matches!(sim.blocks.get(&Pos::new(13, 1, 3)), Some(Block::Custom { id, .. }) if id == "snow"),
                "Snow Golem in Swamp (temp 0.8 <= 0.8) must leave snow trail!"
            );

            // Switch to Desert -> Snow Golem takes heat damage and dies!
            sim.set_environment_fields(Some("desert"), None, None, None, None, None, None, None, None).unwrap();
            sim.step_ticks(90);
            let sg_alive = sim.entities.iter().any(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::SnowGolem, .. }));
            assert!(!sg_alive, "Snow Golem in Desert (temp 2.0 > 1.0) without Fire Resistance must melt!");

            // Husk 2-stage drown: 600 GT air + 300 GT convert -> Zombie (900 GT), then +900 GT -> Drowned!
            let husk_id = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::Husk, .. })).unwrap().id;
            sim.step_ticks(850);
            let stage1 = sim.entities.iter().find(|e| e.id == husk_id).map(|e| match e.kind { EntityKind::Mob { mob_type, .. } => mob_type, _ => MobKind::Husk });
            assert_eq!(stage1, Some(MobKind::Zombie), "Submerged Husk must convert to Zombie at ~900 GT (stage 1)!");
            sim.step_ticks(920);
            let stage2 = sim.entities.iter().find(|e| e.id == husk_id).map(|e| match e.kind { EntityKind::Mob { mob_type, .. } => mob_type, _ => MobKind::Husk });
            assert_eq!(stage2, Some(MobKind::Drowned), "Converted Zombie must drown into Drowned after second 900 GT (stage 2)!");

            // Biome & Structure Spawn Matrix (Mechanic #6)
            let mut pad = Circuit::new("biome_pad");
            for x in 0..=4 {
                for z in 0..=4 {
                    pad.set(Pos::new(x, 60, z), Block::solid());
                }
            }
            let sp = Pos::new(2, 61, 2);
            let mut env_swamp_full = WorldEnvironment { biome: Biome::Swamp, moon_phase: 0, time_of_day: 18_000, ..WorldEnvironment::default() };
            let lg = compute_light_grid(&pad.blocks, &env_swamp_full);

            let (m_sf, _, _) = spawn_classes_at(&pad.blocks, sp, &lg, MinecraftVersion::Java1_21_4, &env_swamp_full);
            assert!(m_sf.contains(&"slime"), "Swamp Y=61 Full Moon must allow Slimes! got {:?}", m_sf);
            env_swamp_full.moon_phase = 4; // New Moon
            let (m_sn, _, _) = spawn_classes_at(&pad.blocks, sp, &lg, MinecraftVersion::Java1_21_4, &env_swamp_full);
            assert!(!m_sn.contains(&"slime"), "Swamp Y=61 New Moon (brightness 0.0) must forbid Slimes! got {:?}", m_sn);

            let env_mush = WorldEnvironment { biome: Biome::MushroomFields, time_of_day: 18_000, ..WorldEnvironment::default() };
            assert!(spawn_classes_at(&pad.blocks, sp, &lg, MinecraftVersion::Java1_21_4, &env_mush).0.is_empty(), "MushroomFields must have 0 hostile spawns!");

            let env_dd = WorldEnvironment { biome: Biome::DeepDark, time_of_day: 18_000, ..WorldEnvironment::default() };
            assert!(spawn_classes_at(&pad.blocks, sp, &lg, MinecraftVersion::Java1_21_4, &env_dd).0.is_empty(), "DeepDark must have 0 natural hostile spawns!");

            let env_hut = WorldEnvironment { biome: Biome::Swamp, witch_hut: true, time_of_day: 18_000, ..WorldEnvironment::default() };
            assert_eq!(spawn_classes_at(&pad.blocks, sp, &lg, MinecraftVersion::Java1_21_4, &env_hut).0, vec!["witch"], "WitchHut must spawn ONLY Witches!");

            let env_outpost = WorldEnvironment { biome: Biome::Plains, pillager_outpost: true, time_of_day: 18_000, ..WorldEnvironment::default() };
            assert_eq!(spawn_classes_at(&pad.blocks, sp, &lg, MinecraftVersion::Java1_21_4, &env_outpost).0, vec!["pillager"], "PillagerOutpost must spawn ONLY Pillagers!");

            let env_des = WorldEnvironment { biome: Biome::Desert, time_of_day: 18_000, ..WorldEnvironment::default() };
            let (m_des, _, _) = spawn_classes_at(&pad.blocks, sp, &lg, MinecraftVersion::Java1_21_4, &env_des);
            assert!(m_des.contains(&"husk") && m_des.contains(&"creeper"), "Open-sky Desert must spawn Husks + standard hostiles! got {:?}", m_des);

            let env_snow = WorldEnvironment { biome: Biome::SnowyPlains, time_of_day: 18_000, ..WorldEnvironment::default() };
            let (m_snow, _, _) = spawn_classes_at(&pad.blocks, sp, &lg, MinecraftVersion::Java1_21_4, &env_snow);
            assert!(m_snow.contains(&"stray"), "Open-sky SnowyPlains must spawn Strays! got {:?}", m_snow);

            let rep = analyze_world_logic(&pad, MinecraftVersion::Java1_21_4, &env_mush);
            assert_eq!(rep.total_spawnable_cells, 0, "analyze_world_logic in MushroomFields must report 0 spawnable cells!");
        }
    }

    // ---- Wave 21 ------------------------------------------------------------------------------------------------

    fn w21_floor(w: i32, d: i32) -> Circuit {
        let mut c = Circuit::new("w21");
        for x in 0..w {
            for z in 0..d {
                c.set(Pos::new(x, 0, z), Block::solid());
            }
        }
        c
    }

    /// Water pool with its surface at y=`depth`, `2*half+1` wide, centred on x=z=0 inside a stone rim.
    fn w21_pool(half: i32, depth: i32) -> Circuit {
        let mut c = Circuit::new("w21_pool");
        for x in -half - 1..=half + 1 {
            for z in -half - 1..=half + 1 {
                for y in 0..=depth {
                    let water = y > 0 && x.abs() <= half && z.abs() <= half;
                    c.set(Pos::new(x, y, z), if water { Block::Fluid { kind: FluidKind::Water, level: 0 } } else { Block::solid() });
                }
            }
        }
        c
    }

    fn w21_mob(c: &mut Circuit, pos: [f64; 3], mob_type: MobKind) -> u32 {
        let hp = mob_type.max_health();
        c.add_entity(pos, [0.0; 3], EntityKind::Mob {
            mob_type, health: hp, max_health: hp, sheared: false, baby: false, ai_timer: 0, fall_distance: 0.0, hurt_cooldown: 0, on_fire: 0,
        })
    }

    fn w21_open(c: &Circuit) -> Simulator {
        Simulator::from_circuit_version(c, crate::versions::MinecraftVersion::Java1_21_4)
    }

    fn w21_find(sim: &Simulator, mob: MobKind) -> Option<u32> {
        sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type, .. } if mob_type == mob)).map(|e| e.id)
    }

    fn w21_hp(sim: &Simulator, id: u32) -> f32 {
        sim.entities
            .iter()
            .find(|e| e.alive && e.id == id)
            .map_or(0.0, |e| match e.kind { EntityKind::Mob { health, .. } => health, _ => 0.0 })
    }

    #[test]
    fn test_wave21_horse_and_donkey() {
        let mut c = w21_floor(12, 12);
        let horse = w21_mob(&mut c, [4.5, 1.0, 6.5], MobKind::Horse);
        let donkey = w21_mob(&mut c, [8.5, 1.0, 6.5], MobKind::Donkey);
        let mut sim = w21_open(&c);
        sim.step_ticks(3);
        let act = |sim: &mut Simulator, id, action: &str, power| sim.mount_action(id, action, power, Some("diamond_horse_armor"), None, None).unwrap();
        assert!(act(&mut sim, horse, "saddle", 1.0).refused.is_some(), "a wild horse cannot be saddled");
        assert!(act(&mut sim, horse, "jump", 1.0).refused.is_some());
        for step in ["tame", "saddle", "equip_armor"] {
            assert_eq!(act(&mut sim, horse, step, 1.0).refused, None, "{step}");
        }
        assert!(act(&mut sim, horse, "equip_chest", 1.0).refused.is_some(), "horses carry no chest");

        // Jump height grows with the jump bar.
        let mut apex = |power: f64| {
            act(&mut sim, horse, "jump", power);
            let mut top: f64 = 0.0;
            for _ in 0..40 {
                sim.step_tick();
                top = top.max(sim.entities.iter().find(|e| e.id == horse).unwrap().pos[1]);
            }
            top - 1.0
        };
        let (low, high) = (apex(0.0), apex(1.0));
        assert!(low > 0.3 && low < 1.0, "{low}");
        assert!((high - 3.124).abs() < 0.01, "jump strength 0.7 clears 3.12 blocks, got {high}");
        assert_eq!(w21_hp(&sim, horse), 22.0, "a full jump is within the safe fall distance");

        // Diamond horse armor (11, toughness 2) takes the edge off a hit.
        let (dealt, ..) = sim.damage_mob_ex(horse, 10.0);
        assert!((dealt - 7.2).abs() < 1e-3, "{dealt}");

        act(&mut sim, donkey, "tame", 1.0);
        assert_eq!(act(&mut sim, donkey, "equip_chest", 1.0).refused, None);
        assert!(act(&mut sim, donkey, "equip_armor", 1.0).refused.is_some());
        let pack = sim.entity_meta.get_mut(&donkey).unwrap().mob_inventory.as_mut().unwrap();
        assert_eq!(pack.slots.len(), 15);
        pack.set_slot(14, Some(crate::storage::ItemStack::new("redstone", 12)));
        sim.damage_mob_ex(donkey, 100.0);
        sim.step_ticks(25);
        let drops = |name: &str| -> u16 {
            sim.entities.iter().filter(|e| e.alive).map(|e| match &e.kind { EntityKind::Item { name: n, count } if n.as_str() == name => *count, _ => 0 }).sum()
        };
        assert_eq!((drops("chest"), drops("redstone")), (1, 12), "a dead donkey drops its chest and cargo");
    }

    #[test]
    fn test_wave21_camel() {
        let mut c = w21_floor(40, 7);
        let camel = w21_mob(&mut c, [4.5, 1.0, 3.5], MobKind::Camel);
        let (a, b) = (w21_mob(&mut c, [2.5, 1.0, 1.5], MobKind::Villager), w21_mob(&mut c, [2.5, 1.0, 5.5], MobKind::Villager));
        c.set(Pos::new(11, 1, 3), Block::custom("oak_fence", Default::default()));
        let mut sim = w21_open(&c);
        sim.step_ticks(3);
        let act = |sim: &mut Simulator, action: &str, rider| sim.mount_action(camel, action, 1.0, None, Some(-90.0), rider).unwrap().refused;
        assert_eq!(act(&mut sim, "saddle", None), None, "camels need no taming");
        assert_eq!(act(&mut sim, "mount", Some(a)), None);
        assert_eq!(act(&mut sim, "mount", Some(b)), None);
        assert_eq!(act(&mut sim, "dash", None), None);
        assert!(act(&mut sim, "dash", None).is_some(), "cooldown");
        sim.step_ticks(54);
        assert!(act(&mut sim, "dash", None).is_some(), "one tick of cooldown left");
        let x = |sim: &Simulator, id| sim.entities.iter().find(|e| e.id == id).unwrap().pos[0];
        let run = x(&sim, camel) - 4.5;
        assert!(run > 10.0 && run < 13.0, "a full dash covers 11 to 12 blocks and clears a fence, got {run}");
        assert!((x(&sim, a) - x(&sim, camel)).abs() < 1.0 && (x(&sim, b) - x(&sim, camel)).abs() < 1.0);
        sim.step_tick();
        assert_eq!(sim.entity_meta[&camel].camel_dash_cooldown, 0);

        let tall = sim.entities.iter().find(|e| e.id == camel).unwrap().height_with_meta(sim.entity_meta.get(&camel));
        assert_eq!(act(&mut sim, "toggle_sit", None), None);
        let low = sim.entities.iter().find(|e| e.id == camel).unwrap().height_with_meta(sim.entity_meta.get(&camel));
        assert!((tall - 2.375).abs() < 1e-6 && (low - 0.945).abs() < 1e-6, "{tall} {low}");
        sim.step_ticks(60);
        assert!(act(&mut sim, "dash", None).is_some(), "a sitting camel cannot dash");
    }

    #[test]
    fn test_wave21_tadpole_and_trader() {
        use crate::world_logic::{Biome, WorldEnvironment};
        for (biome, variant) in [(Biome::Plains, 0), (Biome::SnowyPlains, 1), (Biome::Desert, 2)] {
            let mut c = w21_pool(3, 3);
            let id = w21_mob(&mut c, [0.5, 2.0, 0.5], MobKind::Tadpole);
            c.entity_meta.insert(id, EntityMeta { tadpole_age: 23_995, ..EntityMeta::default() });
            c.environment = Some(WorldEnvironment { biome, ..WorldEnvironment::default() });
            let mut sim = w21_open(&c);
            sim.step_ticks(4);
            assert!(w21_find(&sim, MobKind::Tadpole).is_some());
            sim.step_ticks(2);
            assert_eq!(w21_find(&sim, MobKind::Frog), Some(id));
            assert_eq!(sim.entity_meta[&id].frog_variant, variant, "{biome:?}");
        }
        let mut c = w21_pool(3, 3);
        let id = w21_mob(&mut c, [0.5, 2.0, 0.5], MobKind::Tadpole);
        let mut sim = w21_open(&c);
        assert_eq!(sim.feed_mob(id, "slime_ball").unwrap().0, "fed");
        assert_eq!(sim.entity_meta[&id].tadpole_age, 2400);

        let mut c = w21_floor(9, 9);
        let id = w21_mob(&mut c, [4.5, 1.0, 4.5], MobKind::WanderingTrader);
        c.entity_meta.insert(id, EntityMeta { trader_despawn_ticks: 220, ..EntityMeta::default() });
        c.environment = Some(WorldEnvironment { time_of_day: 18_000, ..WorldEnvironment::default() });
        let mut sim = w21_open(&c);
        sim.step_ticks(2);
        assert_eq!(sim.entity_meta[&id].drinking_item.as_deref(), Some("potion"));
        sim.step_ticks(70);
        assert!(sim.entity_meta[&id].invisibility_ticks > 3500);
        sim.set_environment_fields(None, None, None, Some(6000), None, None, None, None, None).unwrap();
        sim.step_ticks(2);
        assert_eq!(sim.entity_meta[&id].drinking_item.as_deref(), Some("milk_bucket"));
        sim.step_ticks(70);
        assert_eq!(sim.entity_meta[&id].invisibility_ticks, 0);
        sim.step_ticks(90);
        assert_eq!(w21_find(&sim, MobKind::WanderingTrader), None, "the trader leaves when its time is up");
    }

    #[test]
    fn test_wave21_fishing() {
        let fish = |c: &Circuit, v: crate::versions::MinecraftVersion, seed: u64| {
            let mut sim = Simulator::from_circuit_version(c, v);
            sim.world_rng_state = seed;
            let id = sim.cast_fishing_rod([0.5, 6.0, 0.5], [0.0; 3], 3, 3);
            for _ in 0..1500 {
                sim.step_tick();
                if sim.entity_meta.get(&id).is_some_and(|m| m.fishing_bite_ticks > 0) {
                    return sim.reel_fishing_bobber(id).unwrap();
                }
            }
            panic!("no bite");
        };
        let (open, small) = (w21_pool(4, 4), w21_pool(1, 4));
        let count = |c: &Circuit, v| (1..=60).filter(|s| fish(c, v, *s * 7919).caught_category == Some("treasure")).count();
        // Luck of the Sea III: 11 of 102 weight is treasure.
        assert!(count(&open, crate::versions::MinecraftVersion::Java1_21_4) > 0);
        assert_eq!(count(&small, crate::versions::MinecraftVersion::Java1_21_4), 0, "no treasure outside open water");
        assert!(count(&small, crate::versions::MinecraftVersion::Java1_11) > 0, "before 1.16 any water gives treasure");
        let r = fish(&open, crate::versions::MinecraftVersion::Java1_21_4, 5);
        assert!(r.biting && r.in_open_water && r.caught_item.is_some() && (1..=6).contains(&r.xp_awarded) && r.durability_cost == 1, "{r:?}");

        let mut sim = w21_open(&open);
        let id = sim.cast_fishing_rod([0.5, 6.0, 0.5], [0.0; 3], 0, 0);
        sim.step_ticks(30);
        let r = sim.reel_fishing_bobber(id).unwrap();
        assert!(!r.biting && r.caught_item.is_none() && r.durability_cost == 0, "{r:?}");
        assert!(sim.reel_fishing_bobber(id).is_none(), "it is gone");
    }

    #[test]
    fn test_wave21_bell_reveal() {
        let mut c = w21_floor(62, 3);
        c.set(Pos::new(1, 1, 1), Block::custom("bell", Default::default()));
        let ids = [20.5, 42.5, 58.5].map(|x| w21_mob(&mut c, [x, 1.0, 1.5], MobKind::Pillager));
        let mut sim = w21_open(&c);
        assert_eq!(sim.ring_bell(Pos::new(1, 1, 1)), 2);
        let glowing = |sim: &Simulator| ids.map(|i| sim.entity_meta.get(&i).is_some_and(|m| m.glowing_ticks > 0));
        sim.step_ticks(crate::sim::BELL_REVEAL_GT - 1);
        assert_eq!(glowing(&sim), [false; 3]);
        sim.step_ticks(1);
        assert_eq!(glowing(&sim), [true, true, false]);
        sim.step_ticks(62);
        assert_eq!(glowing(&sim), [false; 3], "the glow lasts 60 ticks");
    }

    #[test]
    fn test_wave21_vindicator_doors_and_johnny() {
        use crate::world_logic::WorldEnvironment;
        let corridor = |raid_active: bool, difficulty: &'static str| {
            let mut c = Circuit::new("corridor");
            for x in 0..=8 {
                for y in 0..=3 {
                    for z in 0..=2 {
                        let open = z == 1 && (1..=7).contains(&x) && (1..=2).contains(&y);
                        c.set(Pos::new(x, y, z), match open {
                            true if x == 4 => Block::Door { iron: false, open: false },
                            true => continue,
                            false => Block::solid(),
                        });
                    }
                }
            }
            w21_mob(&mut c, [2.5, 1.0, 1.5], MobKind::Vindicator);
            w21_mob(&mut c, [6.5, 1.0, 1.5], MobKind::Villager);
            c.environment = Some(WorldEnvironment { raid_active, difficulty: difficulty.into(), ..WorldEnvironment::default() });
            let mut sim = w21_open(&c);
            sim.step_ticks(230);
            assert!(sim.blocks.contains_key(&Pos::new(4, 1, 1)), "240 ticks to break a door");
            sim.step_ticks(120);
            !sim.blocks.contains_key(&Pos::new(4, 1, 1)) && !sim.blocks.contains_key(&Pos::new(4, 2, 1))
        };
        assert!(corridor(true, "normal"));
        assert!(!corridor(true, "easy"));
        assert!(!corridor(false, "normal"));

        for name in ["Johnny", "johnny"] {
            let mut c = w21_floor(9, 9);
            let v = w21_mob(&mut c, [2.5, 1.0, 4.5], MobKind::Vindicator);
            let cow = w21_mob(&mut c, [5.5, 1.0, 4.5], MobKind::Cow);
            let mut sim = w21_open(&c);
            let egg = sim.name_mob(v, name).unwrap();
            assert_eq!(egg.is_some(), name == "Johnny");
            sim.step_ticks(120);
            assert_eq!(w21_hp(&sim, cow) < 10.0, name == "Johnny", "{name}");
        }
    }

    #[test]
    fn test_wave21_note_heads_cauldrons_and_channeling() {
        use crate::world_logic::{Biome, Weather, WorldEnvironment};
        // On versions without head sounds a covered note block is silent.
        let mut c = w21_floor(3, 1);
        c.set(Pos::new(1, 1, 0), Block::NoteBlock { powered: false, note: 3 });
        c.set(Pos::new(1, 2, 0), Block::custom("creeper_head", Default::default()));
        c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
        for (v, heads) in [(crate::versions::MinecraftVersion::Java1_21_4, true), (crate::versions::MinecraftVersion::Java1_16, false)] {
            let mut sim = Simulator::from_circuit_version(&c, v);
            sim.set_input("A", 1).unwrap();
            sim.step_ticks(4);
            assert_eq!(sim.last_note_played.map(|n| (n.instrument, n.note, n.is_mob_head)), heads.then_some(("creeper", 3, true)), "{v:?}");
        }

        for (biome, want) in [(Biome::Plains, "water"), (Biome::Desert, "empty"), (Biome::SnowyPlains, "powder_snow")] {
            let mut c = w21_floor(1, 1);
            c.set(Pos::new(0, 1, 0), Block::Container { kind: ContainerKind::Cauldron, signal: 0, items: 0 });
            c.environment = Some(WorldEnvironment { biome, weather: Weather::Rain, random_tick_speed: 4096, ..WorldEnvironment::default() });
            let mut sim = w21_open(&c);
            sim.step_ticks(10);
            let got = match &sim.blocks[&Pos::new(0, 1, 0)] {
                Block::Container { signal: 0, .. } => "empty",
                Block::Container { .. } => "water",
                b if b.kind_name() == "powder_snow_cauldron" => "powder_snow",
                _ => "other",
            };
            assert_eq!(got, want, "{biome:?}");
        }

        for channeling in [true, false] {
            let mut c = w21_floor(9, 3);
            let pig = w21_mob(&mut c, [5.5, 1.0, 1.5], MobKind::Pig);
            c.environment = Some(WorldEnvironment { weather: Weather::Thunder, ..WorldEnvironment::default() });
            let mut sim = w21_open(&c);
            sim.launch_trident([2.5, 1.5, 1.5], [1.0, 0.0, 0.0], 0, 0, channeling, None);
            sim.step_ticks(10);
            let struck = w21_find(&sim, MobKind::ZombifiedPiglin) == Some(pig);
            assert_eq!(struck, channeling, "only a Channeling trident calls lightning");
        }
    }

    #[test]
    fn test_wave21_riders_link_and_state_survives_seeking() {
        let mut c = w21_floor(40, 7);
        let camel = w21_mob(&mut c, [4.5, 1.0, 3.5], MobKind::Camel);
        let villager = w21_mob(&mut c, [4.5, 2.5, 3.5], MobKind::Villager);
        c.entity_meta.insert(camel, EntityMeta { saddled: true, passenger: Some(villager), ..EntityMeta::default() });
        let mut sim = w21_open(&c);
        assert_eq!(sim.entity_meta[&villager].vehicle, Some(camel));
        sim.step_ticks(3);
        assert!(sim.mount_action(camel, "dash", 1.0, None, Some(-90.0), None).unwrap().refused.is_none());
        sim.ring_bell(Pos::new(0, 0, 0));
        // A clone taken mid-dash must replay exactly.
        let mut copy = sim.clone();
        for _ in 0..30 {
            sim.step_tick();
            copy.step_tick();
        }
        let places = |s: &Simulator| s.entities.iter().map(|e| (e.id, e.pos)).collect::<Vec<_>>();
        assert_eq!(places(&sim), places(&copy));
        assert!(places(&sim)[1].1[0] > 10.0, "the rider went along: {:?}", places(&sim));
    }

    /// Two tamed adults of the given kinds, fed until in love, `gap` blocks apart on a big floor.
    fn w22_pair(version: crate::versions::MinecraftVersion, kinds: [MobKind; 2], gap: f64) -> (Simulator, [u32; 2]) {
        let mut c = w21_floor(24, 10);
        let ids = [0, 1].map(|i| w21_mob(&mut c, [4.5 + gap * i as f64, 1.0, 5.5], kinds[i]));
        for (i, id) in ids.iter().enumerate() {
            let meta = EntityMeta { tamed: true, horse_variant: 2 + i as u16, horse_speed: 0.2 + 0.05 * i as f32, horse_jump_strength: 0.6 + 0.2 * i as f32, ..EntityMeta::default() };
            c.entity_meta.insert(*id, meta);
        }
        let mut sim = Simulator::from_circuit_version(&c, version);
        sim.step_ticks(2);
        for (id, kind) in ids.iter().zip(kinds) {
            let food = if kind == MobKind::Camel { "cactus" } else { "golden_carrot" };
            assert_eq!(sim.feed_mob(*id, food).unwrap().0, "in_love", "{kind:?}");
            assert_eq!(sim.feed_mob(*id, food).unwrap().0, "noop", "already in love");
        }
        (sim, ids)
    }

    /// Steps until a baby appears and returns how long that took and its id.
    fn w22_birth(sim: &mut Simulator, limit: u32) -> Option<(u32, u32)> {
        (1..=limit).find_map(|t| {
            sim.step_tick();
            let baby = sim.entities.iter().find(|e| e.alive && matches!(e.kind, EntityKind::Mob { baby: true, .. }))?;
            Some((t, baby.id))
        })
    }

    #[test]
    fn test_wave22_horse_breeding() {
        use crate::versions::MinecraftVersion::*;
        let (mut sim, ids) = w22_pair(Java1_21_4, [MobKind::Horse, MobKind::Horse], 1.6);
        let (t, foal) = w22_birth(&mut sim, 200).expect("a foal");
        assert!((58..=62).contains(&t), "a pair courts for 60 ticks, took {t}");
        assert_eq!(sim.entities.iter().find(|e| e.id == foal).unwrap().mob_kind(), Some(MobKind::Horse));
        assert!(!sim.entity_meta[&foal].tamed, "foals are born wild");
        let orbs: Vec<u16> = sim.entities.iter().filter_map(|e| match e.kind { EntityKind::XpOrb { value } => Some(value), _ => None }).collect();
        assert!(orbs.len() == 1 && (1..=7).contains(&orbs[0]), "{orbs:?}");

        // Both parents wait 6000 ticks, and food does not change that.
        for id in ids {
            assert!(sim.entity_meta[&id].breed_cooldown >= 5998 && sim.entity_meta[&id].in_love_ticks == 0);
            assert_eq!(sim.feed_mob(id, "golden_apple").unwrap().0, "noop");
        }
        sim.step_ticks(1000);
        assert!((4990..=5001).contains(&sim.entity_meta[&ids[0]].breed_cooldown), "{}", sim.entity_meta[&ids[0]].breed_cooldown);

        // A foal grows faster when fed and stays close to an adult.
        let before = sim.entity_meta[&foal].baby_grow_ticks;
        assert_eq!(sim.feed_mob(foal, "golden_carrot").unwrap().0, "fed");
        assert_eq!(sim.entity_meta[&foal].baby_grow_ticks, before + 1200);
        assert_eq!(sim.entity_meta[&foal].in_love_ticks, 0);
        sim.entities.iter_mut().find(|e| e.id == foal).unwrap().pos = [18.5, 1.0, 5.5];
        sim.step_ticks(400);
        let at = |id: u32| sim.entities.iter().find(|e| e.id == id).unwrap().pos[0];
        assert!((at(foal) - at(ids[1])).abs() < 4.0, "the foal walked back, x={}", at(foal));
        sim.entity_meta.get_mut(&foal).unwrap().baby_grow_ticks = 23_999;
        sim.step_ticks(2);
        assert!(matches!(sim.entities.iter().find(|e| e.id == foal).unwrap().kind, EntityKind::Mob { baby: false, .. }));
    }

    #[test]
    fn test_wave22_who_can_breed() {
        use crate::versions::MinecraftVersion::*;
        for (kinds, foal) in [
            ([MobKind::Horse, MobKind::Donkey], MobKind::Mule),
            ([MobKind::Donkey, MobKind::Horse], MobKind::Mule),
            ([MobKind::Donkey, MobKind::Donkey], MobKind::Donkey),
            ([MobKind::Camel, MobKind::Camel], MobKind::Camel),
        ] {
            let (mut sim, _) = w22_pair(Java1_21_4, kinds, 1.8);
            let (t, id) = w22_birth(&mut sim, 200).unwrap_or_else(|| panic!("{kinds:?}"));
            assert_eq!(sim.entities.iter().find(|e| e.id == id).unwrap().mob_kind(), Some(foal));
            let due = if foal == MobKind::Camel { 58..=129 } else { 58..=62 };
            assert!(due.contains(&t), "{kinds:?} took {t}");
        }
        for kinds in [[MobKind::Mule, MobKind::Mule], [MobKind::Mule, MobKind::Horse], [MobKind::Camel, MobKind::Horse]] {
            let (mut sim, _) = w22_pair(Java1_21_4, kinds, 1.8);
            assert_eq!(w22_birth(&mut sim, 700), None, "{kinds:?} cannot breed");
            assert!(sim.entity_meta.values().all(|m| m.in_love_ticks == 0), "love wears off after 600 ticks");
        }

        // Nearby lovers walk to each other; past eight blocks they do not see each other.
        let (mut near, _) = w22_pair(Java1_21_4, [MobKind::Horse; 2], 7.0);
        let (t, _) = w22_birth(&mut near, 200).expect("seven blocks is close enough");
        assert!(t < 130, "{t}");
        let (mut far, _) = w22_pair(Java1_21_4, [MobKind::Horse; 2], 9.0);
        assert_eq!(w22_birth(&mut far, 620), None);

        // A wild, hurt or ridden horse is not a parent, and a hit ends the mood.
        let (mut sim, ids) = w22_pair(Java1_21_4, [MobKind::Horse; 2], 1.6);
        sim.damage_mob_ex(ids[0], 2.0);
        sim.step_tick();
        assert_eq!(sim.entity_meta[&ids[0]].in_love_ticks, 0);
        assert_eq!(w22_birth(&mut sim, 620), None);
        let mut c = w21_floor(6, 6);
        let wild = w21_mob(&mut c, [2.5, 1.0, 2.5], MobKind::Horse);
        let mut sim = w21_open(&c);
        assert_eq!(sim.feed_mob(wild, "golden_apple").unwrap().0, "fed");
        let meta = &sim.entity_meta[&wild];
        assert_eq!((meta.in_love_ticks, meta.temper), (0, 10), "a wild horse only warms to you");
    }

    #[test]
    fn test_wave22_foal_attributes_by_version() {
        use crate::versions::MinecraftVersion::*;
        let rolls = |version| -> Vec<(f32, f32, f32, u16)> {
            (0..60)
                .map(|seed| {
                    let (mut sim, _) = w22_pair(version, [MobKind::Horse; 2], 1.6);
                    sim.world_rng_state = 0x1234_5678 ^ (seed * 7919);
                    let (_, id) = w22_birth(&mut sim, 80).unwrap();
                    let EntityKind::Mob { max_health, health, .. } = sim.entities.iter().find(|e| e.id == id).unwrap().kind else { panic!() };
                    assert_eq!(health, max_health);
                    let m = &sim.entity_meta[&id];
                    (max_health, m.horse_jump_strength, m.horse_speed, m.horse_variant)
                })
                .collect()
        };
        // Parents: health 22 and 22, jump 0.6 and 0.8, speed 0.2 and 0.25, coats 2 and 3.
        let new = rolls(Java1_21_4);
        assert!(new.iter().all(|r| (19.75..=24.25).contains(&r.0)), "{new:?}");
        assert!(new.iter().all(|r| (0.51..=0.89).contains(&r.1) && (0.166..=0.284).contains(&r.2)));
        assert!(new.iter().any(|r| r.1 > 0.75), "a foal can come close to or beat its better parent");
        let from_parents = new.iter().filter(|r| matches!(r.3 & 0xff, 2 | 3)).count();
        assert!((45..60).contains(&from_parents), "about 8 in 9 foals keep a parent's coat, got {from_parents} of 60");
        // The old rule averages in a wild horse, so health spreads over (44 + 15..30) / 3.
        for version in [Java1_16, Bedrock1_21] {
            let old = rolls(version);
            assert!(old.iter().all(|r| (19.6..=24.7).contains(&r.0)));
            assert!(old.iter().all(|r| (r.0 * 3.0 - (r.0 * 3.0).round()).abs() < 1e-3), "whole-point wild rolls divided by 3");
        }
    }

    #[test]
    fn test_wave22_wandering_trader_trades() {
        let mut c = w21_floor(6, 6);
        let trader = w21_mob(&mut c, [2.5, 1.0, 2.5], MobKind::WanderingTrader);
        let cow = w21_mob(&mut c, [4.5, 1.0, 4.5], MobKind::Cow);
        let mut sim = w21_open(&c);
        sim.step_ticks(2);
        assert!(sim.trader_offers(cow).is_err());
        let offers = sim.trader_offers(trader).unwrap().clone();
        assert_eq!(offers.len(), 6);
        assert_eq!(*sim.trader_offers(trader).unwrap(), offers, "looking again does not reroll");
        assert!(sim.trade_with_trader(trader, 6, 1).is_err());

        let sale = sim.trade_with_trader(trader, 0, 2).unwrap();
        assert_eq!((sale.times, sale.offer.uses), (2, 2));
        assert!((6..=12).contains(&sale.xp_dropped), "3 to 6 points a trade, got {}", sale.xp_dropped);
        let rest = sim.trade_with_trader(trader, 0, 64).unwrap();
        assert_eq!(rest.times, offers[0].max_uses - 2);
        assert!(rest.offer.sold_out());
        sim.step_ticks(50);
        assert_eq!(sim.trade_with_trader(trader, 0, 1).unwrap().times, 0, "sold out for good");

        // Offers survive a JSON round trip.
        let mut snap = c.clone();
        snap.entity_meta = sim.entity_meta.clone().into_iter().collect();
        let back = crate::json::circuit_from_json(&crate::json::circuit_to_json(&snap)).unwrap();
        assert_eq!(back.entity_meta[&trader].trader_offers, sim.entity_meta[&trader].trader_offers);

        let mut old = Simulator::from_circuit_version(&c, crate::versions::MinecraftVersion::Java1_11);
        assert!(old.trader_offers(trader).is_err(), "1.11 has no wandering traders");
        let mut new = Simulator::from_circuit_version(&c, crate::versions::MinecraftVersion::Java26_1);
        assert_eq!(new.trader_offers(trader).unwrap().len(), 9);
    }

    /// Every counter must keep counting when a snapshot or a loaded circuit is the starting point.
    #[test]
    fn test_wave22_loaded_counters_tick() {
        type Counter = (&'static str, fn(&mut EntityMeta), fn(&EntityMeta) -> u32);
        let counters: [Counter; 12] = [
            ("strength", |m| m.strength_ticks = 90, |m| m.strength_ticks as u32),
            ("resistance", |m| m.resistance_ticks = 90, |m| m.resistance_ticks as u32),
            ("absorption", |m| m.absorption_ticks = 90, |m| m.absorption_ticks as u32),
            ("regeneration", |m| m.regeneration_ticks = 90, |m| m.regeneration_ticks as u32),
            ("evoker spell", |m| m.evoker_spell_cd = 90, |m| m.evoker_spell_cd as u32),
            ("evoker vex", |m| m.evoker_vex_cd = 90, |m| m.evoker_vex_cd as u32),
            ("evoker wololo", |m| m.evoker_wololo_cd = 90, |m| m.evoker_wololo_cd as u32),
            ("ravager attack", |m| m.ravager_attack_cd = 90, |m| m.ravager_attack_cd as u32),
            ("goat ram", |m| m.goat_ram_cd = 90, |m| m.goat_ram_cd as u32),
            ("bee anger", |m| m.bee_angry_ticks = 90, |m| m.bee_angry_ticks as u32),
            ("vex life", |m| m.vex_life_ticks = Some(90), |m| m.vex_life_ticks.unwrap_or(0) as u32),
            ("breeding", |m| m.breed_cooldown = 90, |m| m.breed_cooldown as u32),
        ];
        for (name, set, get) in counters {
            let mut c = w21_floor(4, 4);
            let cow = w21_mob(&mut c, [2.0, 1.0, 2.0], MobKind::Cow);
            set(c.entity_meta.entry(cow).or_default());
            let mut sim = w21_open(&c);
            sim.step_ticks(10);
            assert_eq!(get(&sim.entity_meta[&cow]), 80, "{name}");
        }
    }

    /// The same build with the same inputs gives the same world every time, also on buffers another run used.
    #[test]
    fn test_wave22_repeat_runs_are_identical() {
        use crate::versions::MinecraftVersion::{Java1_16, Java1_21_4, Java1_8};
        let c = crate::library::build_3x3_spiral_piston_door();
        for version in [Java1_8, Java1_16, Java1_21_4] {
            let run = || {
                let mut sim = Simulator::from_circuit_version(&c, version);
                (0..80)
                    .map(|gt| {
                        if gt == 3 || gt == 37 {
                            sim.set_input("CLOSE", if gt == 3 { 15 } else { 0 }).unwrap();
                        }
                        sim.step_ticks(1);
                        sim.state_hash()
                    })
                    .collect::<Vec<_>>()
            };
            let first = run();
            for again in 1..4 {
                assert_eq!(run(), first, "{version:?} run {again}");
            }
        }
    }

    #[test]
    fn test_wave21_templates() {
        use crate::library::{build_anvil_grindstone_composter_cauldron_workshop, build_equid_camel_tadpole_trader_lab, build_open_water_fishing_conduit_bell_rig};
        // #107
        let mut sim = w21_open(&build_equid_camel_tadpole_trader_lab());
        sim.step_ticks(5);
        assert_eq!((sim.read_output("OUT_DAY_LAMP"), sim.read_output("OUT_NIGHT_LAMP")), (Some(1), Some(0)));
        let (horse, camel) = (w21_find(&sim, MobKind::Horse).unwrap(), w21_find(&sim, MobKind::Camel).unwrap());
        for id in [horse, camel] {
            let e = sim.entities.iter().find(|e| e.id == id).unwrap();
            assert!((e.pos[0] - 1.5).abs() < 0.2, "{:?} wandered off", e);
        }
        assert_eq!(sim.mount_action(horse, "jump", 1.0, None, Some(-90.0), None).unwrap().refused, None);
        assert_eq!(sim.mount_action(camel, "dash", 1.0, None, Some(-90.0), None).unwrap().refused, None);
        sim.step_ticks(45);
        let at = |sim: &Simulator, id| sim.entities.iter().find(|e| e.id == id).unwrap().pos;
        assert_eq!(sim.read_output("OUT_HORSE_LANDED"), Some(1), "horse at {:?}", at(&sim, horse));
        assert_eq!(sim.read_output("OUT_CAMEL_DASHED"), Some(1), "camel at {:?}", at(&sim, camel));
        sim.step_ticks(10);
        assert!(w21_find(&sim, MobKind::Frog).is_some() && w21_find(&sim, MobKind::Tadpole).is_none());
        sim.set_input("DISPENSE_TADPOLE", 1).unwrap();
        sim.step_ticks(10);
        assert!(w21_find(&sim, MobKind::Tadpole).is_some());
        sim.set_environment_fields(None, None, None, Some(18_000), None, None, None, None, None).unwrap();
        sim.step_ticks(50);
        assert_eq!((sim.read_output("OUT_DAY_LAMP"), sim.read_output("OUT_NIGHT_LAMP")), (Some(0), Some(1)));
        assert!(sim.entity_meta[&w21_find(&sim, MobKind::WanderingTrader).unwrap()].invisibility_ticks > 0);
        sim.assert_fast_grid_in_sync();

        // #108
        let c = build_open_water_fishing_conduit_bell_rig();
        assert!(crate::sim::is_open_water(&c.blocks, &c.waterlogged, Pos::new(3, 2, 3)));
        let conduit = &crate::world_logic::analyze_conduits(&c.blocks, &c.waterlogged, crate::versions::MinecraftVersion::Java1_21_4)[0];
        assert!(conduit.active && conduit.frame_blocks == 42 && conduit.attacks_hostiles);
        let mut sim = w21_open(&c);
        let (drowned, pillager) = (w21_find(&sim, MobKind::Drowned).unwrap(), w21_find(&sim, MobKind::Pillager).unwrap());
        let water = |s: &Simulator| s.blocks.values().filter(|b| b.is_water()).count();
        let before = water(&sim);
        sim.set_input("PLAY_MOB_HEAD_NOTE", 1).unwrap();
        sim.set_input("RING_BELL", 1).unwrap();
        sim.step_ticks(10);
        assert_eq!((sim.read_output("OUT_MOB_HEAD_PLAYED"), sim.read_output("OUT_BELL_RUNG")), (Some(1), Some(1)));
        assert!(sim.last_note_played.unwrap().is_mob_head);
        sim.step_ticks(40);
        assert!(sim.entity_meta[&pillager].glowing_ticks > 0);
        sim.step_ticks(60);
        assert_eq!(water(&sim), before, "no leaks");
        assert!(w21_hp(&sim, drowned) < 20.0, "the conduit attacks the drowned");
        sim.step_ticks(390);
        assert!(!sim.blocks.contains_key(&Pos::new(12, 1, 9)), "Johnny breaks the door");
        assert_eq!(w21_find(&sim, MobKind::Sheep), None, "and kills the sheep");
        sim.assert_fast_grid_in_sync();

        // #109
        let mut sim = w21_open(&build_anvil_grindstone_composter_cauldron_workshop());
        sim.step_ticks(20);
        assert_eq!((sim.read_output("OUT_RAIN_CAULDRON_SS"), sim.read_output("OUT_ROOFED_CAULDRON_SS")), (Some(3), Some(0)));
        let mut peak = 0;
        for _ in 0..600 {
            sim.step_tick();
            peak = peak.max(sim.read_output("OUT_COMPOSTER_LEVEL").unwrap());
        }
        assert!(peak >= 7, "{peak}");
        assert!(sim.read_output("OUT_BONEMEAL_CHEST").unwrap() > 0);
        assert_eq!(sim.read_output("OUT_ANVIL_CHIPPED"), Some(0));
        let stick = crate::item_work::WorkItem::new("stick");
        let uses = (1..200).find(|i| sim.use_anvil(Pos::new(1, 1, 1), &stick, None, Some(&format!("s{i}")), false).unwrap().chipped);
        assert!(uses.is_some());
        sim.step_ticks(12);
        assert_eq!(sim.read_output("OUT_ANVIL_CHIPPED"), Some(1));
        sim.assert_fast_grid_in_sync();

        for c in [build_equid_camel_tadpole_trader_lab(), build_open_water_fishing_conduit_bell_rig(), build_anvil_grindstone_composter_cauldron_workshop()] {
            for v in [crate::versions::MinecraftVersion::Java1_21_4, crate::versions::MinecraftVersion::Bedrock1_21] {
                let rep = crate::drc::run_drc_for_version(&c, v);
                assert_eq!(rep.error_count, 0, "{} on {v:?}: {:?}", c.name, rep.issues);
            }
        }
    }

    // ---- Wave 23: the other animals, llamas, bats, enchanting, copper bulb variants ----------------------------

    /// The circuit with each copper bulb as block `id`, in the same state.
    fn w23_bulbs_as(c: &Circuit, id: &str) -> Circuit {
        let mut out = c.clone();
        for b in out.blocks.values_mut() {
            if let Block::CopperBulb { lit, powered } = *b {
                let props = [("lit", lit), ("powered", powered)].map(|(k, v)| (k.to_string(), v.to_string()));
                *b = Block::custom(id, props.into_iter().collect());
            }
        }
        out
    }

    #[test]
    fn test_wave23_copper_bulb_variants() {
        use crate::json::{block_from_json, block_to_json, Json};
        const IDS: [&str; 7] = [
            "exposed_copper_bulb", "weathered_copper_bulb", "oxidized_copper_bulb", "waxed_copper_bulb",
            "waxed_exposed_copper_bulb", "waxed_weathered_copper_bulb", "waxed_oxidized_copper_bulb",
        ];
        for id in IDS {
            let j = Json::parse(&format!(r#"{{"type":"{id}","lit":true}}"#)).unwrap();
            let b = block_from_json(&j).unwrap();
            assert_eq!(b.kind_name(), id, "the variant survives loading");
            assert_eq!(block_from_json(&block_to_json(&b)).unwrap(), b, "{id}");
        }
        // Every static template with a bulb does the same with each variant, in the simulator and compiled.
        let lit = |b: Option<&Block>| match b {
            Some(Block::CopperBulb { lit, powered }) => Some((*lit, *powered)),
            Some(Block::Custom { id, props, .. }) if id.ends_with("copper_bulb") => {
                let on = |k: &str| props.get(k).map(String::as_str) == Some("true");
                Some((on("lit"), on("powered")))
            }
            _ => None,
        };
        let mut checked = 0;
        for (n, (name, _)) in crate::library::list_templates().iter().enumerate() {
            let mut plain = crate::library::get_template(name).unwrap();
            let bulbs: Vec<Pos> = plain.blocks.iter().filter(|(_, b)| matches!(b, Block::CopperBulb { .. })).map(|(p, _)| *p).collect();
            if bulbs.is_empty() {
                continue;
            }
            let mut env = plain.environment.clone().unwrap_or_default();
            env.random_tick_speed = 0;
            plain.environment = Some(env);
            let id = IDS[n % IDS.len()];
            let other = w23_bulbs_as(&plain, id);
            let version = crate::versions::MinecraftVersion::Java1_21_4;
            assert_eq!(
                crate::compiler::compile_circuit(&plain, version).compiled.is_some(),
                crate::compiler::compile_circuit(&other, version).compiled.is_some(),
                "{name}"
            );
            let mut sims = [&plain, &other].map(|c| Simulator::from_circuit_version(c, version));
            for round in 0..6 {
                for input in &plain.inputs {
                    for sim in &mut sims {
                        sim.set_input(&input.name, (round % 2) * 15).unwrap();
                    }
                }
                for t in 0..30 {
                    sims.iter_mut().for_each(|s| s.step_tick());
                    for p in &bulbs {
                        assert_eq!(lit(sims[0].blocks.get(p)), lit(sims[1].blocks.get(p)), "{name} {id} {p} round {round} tick {t}");
                    }
                    for o in &plain.outputs {
                        assert_eq!(sims[0].read_output(&o.name), sims[1].read_output(&o.name), "{name} {id} {}", o.name);
                    }
                }
            }
            sims[1].assert_fast_grid_in_sync();
            checked += 1;
        }
        assert!(checked >= 20, "{checked}");
        // The T flip-flop compiles to the same program.
        let tff = build_copper_bulb_tff();
        assert!(crate::compiler::compile_circuit(&w23_bulbs_as(&tff, "waxed_oxidized_copper_bulb"), tff.version).compiled.is_some());
    }

    const W23_FOODS: [(MobKind, &str); 20] = [
        (MobKind::Cow, "wheat"), (MobKind::Mooshroom, "wheat"), (MobKind::Pig, "carrot"), (MobKind::Sheep, "wheat"),
        (MobKind::Chicken, "wheat_seeds"), (MobKind::Rabbit, "dandelion"), (MobKind::Wolf, "beef"), (MobKind::Cat, "cod"),
        (MobKind::Ocelot, "salmon"), (MobKind::Fox, "sweet_berries"), (MobKind::Bee, "poppy"), (MobKind::Strider, "warped_fungus"),
        (MobKind::Turtle, "seagrass"), (MobKind::Goat, "wheat"), (MobKind::Hoglin, "crimson_fungus"),
        (MobKind::Axolotl, "tropical_fish_bucket"), (MobKind::Frog, "slime_ball"), (MobKind::Armadillo, "spider_eye"),
        (MobKind::Sniffer, "torchflower_seeds"), (MobKind::Llama, "hay_block"),
    ];

    /// A tamed, fed pair `gap` blocks apart.
    fn w23_pair(mob: MobKind, food: &str, gap: f64, set: impl Fn(usize, &mut EntityMeta)) -> (Simulator, [u32; 2]) {
        let mut c = w21_floor(16, 12);
        let ids = [0, 1].map(|i| w21_mob(&mut c, [5.5 + gap * i as f64, 1.0, 5.5], mob));
        for (i, id) in ids.iter().enumerate() {
            let mut meta = EntityMeta { tamed: true, is_immune_to_zombification: true, ..EntityMeta::default() };
            set(i, &mut meta);
            c.entity_meta.insert(*id, meta);
        }
        let mut sim = w21_open(&c);
        sim.step_ticks(2);
        for id in ids {
            assert_eq!(sim.feed_mob(id, food).unwrap().0, "in_love", "{mob:?}");
        }
        (sim, ids)
    }

    #[test]
    fn test_wave23_every_animal_breeds() {
        for (mob, food) in W23_FOODS {
            let (mut sim, ids) = w23_pair(mob, food, 1.5, |_, _| {});
            let took = (1..=140).find(|_| {
                sim.step_tick();
                sim.entity_meta[&ids[0]].breed_cooldown > 0
            });
            assert!(took.is_some_and(|t| t >= 56), "{mob:?} took {took:?}");
            let xp = sim.entities.iter().filter(|e| matches!(e.kind, EntityKind::XpOrb { value: 1..=7 })).count();
            assert_eq!(xp, 1, "{mob:?}");
            let baby = sim.entities.iter().find(|e| matches!(e.kind, EntityKind::Mob { baby: true, .. })).map(|e| (e.id, e.mob_kind()));
            match mob {
                MobKind::Turtle => assert!(baby.is_none() && ids.iter().filter(|i| sim.entity_meta[i].has_egg).count() == 1),
                MobKind::Frog => assert!(baby.is_none()),
                MobKind::Sniffer => assert!(baby.is_none() && sim.entities.iter().any(|e| matches!(&e.kind, EntityKind::Item { name, .. } if name == "sniffer_egg"))),
                _ => {
                    let (baby, kind) = baby.unwrap_or_else(|| panic!("{mob:?} baby"));
                    assert_eq!(kind, Some(mob));
                    // Food takes a tenth off what is left, in whole seconds, and after 24000 ticks it is grown.
                    // (A cria's food counts for less, and a young ocelot has to trust you first.)
                    if !matches!(mob, MobKind::Llama | MobKind::Ocelot) {
                        let before = sim.entity_meta[&baby].baby_grow_ticks;
                        assert_eq!(sim.feed_mob(baby, food).unwrap().0, "fed");
                        assert_eq!(sim.entity_meta[&baby].baby_grow_ticks - before, (24_000 - before) / 200 * 20, "{mob:?}");
                    }
                    sim.entity_meta.get_mut(&baby).unwrap().baby_grow_ticks = 23_998;
                    sim.step_ticks(3);
                    assert!(matches!(sim.entities.iter().find(|e| e.id == baby).unwrap().kind, EntityKind::Mob { baby: false, .. }), "{mob:?}");
                }
            }
            assert_eq!(sim.feed_mob(ids[0], food).unwrap().0, "noop", "{mob:?} needs its 6000 ticks");
        }
        // Another food, another species or a wild pet does nothing.
        let (mut sim, ids) = w23_pair(MobKind::Cow, "wheat", 6.0, |_, _| {});
        assert!(w22_birth(&mut sim, 200).is_some(), "six blocks apart still meet");
        assert_eq!(sim.feed_mob(ids[0], "carrot").unwrap().0, "noop");
        let mut c = w21_floor(6, 6);
        let wolf = w21_mob(&mut c, [2.5, 1.0, 2.5], MobKind::Wolf);
        let mut sim = w21_open(&c);
        assert_eq!(sim.feed_mob(wolf, "beef").unwrap().0, "noop");
        let bones = (1..60).find(|_| sim.feed_mob(wolf, "bone").unwrap().0 == "tamed");
        assert!(bones.is_some());
        assert_eq!(w21_hp(&sim, wolf), 40.0);
        let mut old = Simulator::from_circuit_version(&c, crate::versions::MinecraftVersion::JavaBeta1_7);
        let cow = w21_mob(&mut c, [3.5, 1.0, 2.5], MobKind::Cow);
        old.entities.clone_from(&c.entities);
        assert_eq!(old.feed_mob(cow, "wheat").unwrap().0, "noop", "no breeding in Beta 1.7");
    }

    #[test]
    fn test_wave23_what_babies_inherit() {
        use crate::sim::mixed_dye;
        assert_eq!([mixed_dye(0, 14), mixed_dye(14, 4), mixed_dye(11, 13), mixed_dye(12, 14), mixed_dye(3, 3)], [Some(6), Some(1), Some(9), None, None]);
        let lamb = |a: u8, b: u8, seed: u64| {
            let (mut sim, _) = w23_pair(MobKind::Sheep, "wheat", 1.5, |i, m| m.sheep_color = [a, b][i]);
            sim.world_rng_state = seed;
            let (_, id) = w22_birth(&mut sim, 80).unwrap();
            sim.entity_meta[&id].sheep_color
        };
        assert!((0..8).all(|s| lamb(0, 11, s) == 3), "white and blue make light blue");
        let mixed: Vec<u8> = (0..24).map(|s| lamb(12, 14, s * 977)).collect();
        assert!(mixed.iter().all(|c| matches!(c, 12 | 14)) && mixed.contains(&12) && mixed.contains(&14), "{mixed:?}");

        let crias: Vec<(u8, u8)> = (0..40)
            .map(|s| {
                let (mut sim, _) = w23_pair(MobKind::Llama, "hay_block", 1.8, |i, m| (m.llama_strength, m.llama_variant) = [(2, 1), (4, 3)][i]);
                sim.world_rng_state = s * 7919 + 5;
                let (_, id) = w22_birth(&mut sim, 80).unwrap();
                let m = &sim.entity_meta[&id];
                (m.llama_strength, m.llama_variant)
            })
            .collect();
        assert!(crias.iter().all(|&(s, v)| (1..=5).contains(&s) && matches!(v, 1 | 3)), "{crias:?}");
        assert!((1..=4).all(|n| crias.iter().any(|c| c.0 == n)), "every strength up to the stronger parent: {crias:?}");

        // Turtle nest, frogspawn and sniffer egg.
        let mut c = w21_floor(12, 12);
        for x in 7..11 {
            for z in 3..8 {
                c.set(Pos::new(x, 0, z), Block::custom("sand", BTreeMap::new()));
            }
        }
        let turtle = w21_mob(&mut c, [6.5, 1.0, 5.5], MobKind::Turtle);
        c.entity_meta.insert(turtle, EntityMeta { has_egg: true, ..EntityMeta::default() });
        let mut sim = w21_open(&c);
        let laid = (1..1200).find(|_| {
            sim.step_tick();
            sim.blocks.values().any(|b| b.kind_name() == "turtle_egg")
        });
        assert!(laid.is_some_and(|t| t > 200), "{laid:?}");
        assert!(!sim.entity_meta[&turtle].has_egg);

        let mut c = w21_floor(12, 12);
        for z in 0..12 {
            c.set(Pos::new(8, -1, z), Block::solid());
            c.set(Pos::new(8, 0, z), Block::Fluid { kind: FluidKind::Water, level: 0 });
        }
        let frog = w21_mob(&mut c, [4.5, 1.0, 5.5], MobKind::Frog);
        c.entity_meta.insert(frog, EntityMeta { frog_pregnant: true, ..EntityMeta::default() });
        let mut sim = w21_open(&c);
        let laid = (1..1200).find(|_| {
            sim.step_tick();
            sim.blocks.values().any(|b| b.kind_name() == "frogspawn")
        });
        assert!(laid.is_some());
        let spawned = sim.gt;
        while w21_find(&sim, MobKind::Tadpole).is_none() && sim.gt < spawned + 12_100 {
            sim.step_ticks(20);
        }
        assert!((3600..12_020).contains(&(sim.gt - spawned)), "{}", sim.gt - spawned);
        let tadpoles = sim.entities.iter().filter(|e| e.mob_kind() == Some(MobKind::Tadpole)).count();
        assert!((2..=5).contains(&tadpoles), "{tadpoles}");

        let mut c = w21_floor(4, 4);
        c.set(Pos::new(1, 0, 1), Block::custom("moss_block", BTreeMap::new()));
        c.set(Pos::new(1, 1, 1), Block::custom("sniffer_egg", BTreeMap::new()));
        let mut sim = w21_open(&c);
        sim.step_ticks(4400);
        assert!(matches!(sim.blocks.get(&Pos::new(1, 1, 1)), Some(Block::Custom { props, .. }) if props["hatch"] == "1"));
        sim.step_ticks(8600);
        assert!(w21_find(&sim, MobKind::Sniffer).is_some() && !sim.blocks.contains_key(&Pos::new(1, 1, 1)));
    }

    #[test]
    fn test_wave23_llamas() {
        let mut c = w21_floor(40, 12);
        let llama = w21_mob(&mut c, [3.5, 1.0, 5.5], MobKind::Llama);
        c.entity_meta.insert(llama, EntityMeta { llama_strength: 5, ..EntityMeta::default() });
        let mut sim = w21_open(&c);
        sim.step_ticks(2);
        let act = |s: &mut Simulator, a: &str, item: Option<&str>| s.mount_action(llama, a, 1.0, item, None, None).unwrap().refused;
        assert!(act(&mut sim, "equip_chest", None).is_some(), "wild");
        // Wheat and hay calm it down; past 30 a ride always tames.
        for _ in 0..5 {
            assert_eq!(sim.feed_mob(llama, "hay_block").unwrap().0, "fed");
        }
        assert_eq!(sim.entity_meta[&llama].temper, 30);
        assert_eq!(act(&mut sim, "try_tame", None), None);
        assert_eq!(act(&mut sim, "equip_chest", None), None);
        assert_eq!(sim.entity_meta[&llama].mob_inventory.as_ref().unwrap().slots.len(), 15);
        assert_eq!(act(&mut sim, "equip_carpet", Some("red_carpet")), None);
        assert!(act(&mut sim, "saddle", None).is_some() && act(&mut sim, "jump", None).is_some());

        // Two more llamas line up behind one on a lead, and the lead snaps past ten blocks.
        let mut c = w21_floor(48, 12);
        let [lead, a, b] = [6.5, 10.0, 13.5].map(|x| w21_mob(&mut c, [x, 1.0, 5.5], MobKind::Llama));
        let guide = w21_mob(&mut c, [4.5, 1.0, 5.5], MobKind::IronGolem);
        let mut sim = w21_open(&c);
        assert_eq!(sim.leash_mob(lead, Some(guide), None).unwrap(), None);
        assert!(sim.leash_mob(lead, None, Some(Pos::new(1, 0, 1))).unwrap().is_some(), "not a fence");
        sim.step_ticks(6);
        assert_eq!((sim.entity_meta[&a].caravan_head, sim.entity_meta[&b].caravan_head), (Some(lead), Some(a)));
        let x = |s: &Simulator, id: u32| s.entities.iter().find(|e| e.id == id).unwrap().pos[0];
        for step in 0..260 {
            let to = 4.5 + step as f64 * 0.1;
            sim.entities.iter_mut().find(|e| e.id == guide).unwrap().pos = [to, 1.0, 8.5];
            sim.step_tick();
        }
        assert!(x(&sim, lead) > 20.0 && x(&sim, a) > 15.0 && x(&sim, b) > 12.0, "{} {} {}", x(&sim, lead), x(&sim, a), x(&sim, b));
        sim.entities.iter_mut().find(|e| e.id == guide).unwrap().pos = [45.5, 1.0, 1.5];
        sim.step_ticks(2);
        assert_eq!(sim.entity_meta[&lead].leash_holder, None);
        assert!(sim.entities.iter().any(|e| matches!(&e.kind, EntityKind::Item { name, .. } if name == "lead")));
        sim.step_ticks(4);
        assert_eq!(sim.entity_meta[&a].caravan_head, None, "no leashed llama in front, no caravan");

        // Spit: a wild wolf within four blocks, every 40 ticks, for half a heart. A tame one is left alone.
        for tame in [false, true] {
            let mut c = w21_floor(12, 12);
            w21_mob(&mut c, [3.5, 1.0, 5.5], MobKind::Llama);
            let wolf = w21_mob(&mut c, [6.5, 1.0, 5.5], MobKind::Wolf);
            c.entity_meta.insert(wolf, EntityMeta { tamed: tame, ..EntityMeta::default() });
            let mut sim = w21_open(&c);
            let first = (1..200).find(|_| {
                sim.step_tick();
                sim.entities.iter().any(|e| matches!(e.kind, EntityKind::Projectile { kind: ProjectileKind::LlamaSpit, .. }))
            });
            if tame {
                assert_eq!(first, None);
            } else {
                assert!(first.is_some_and(|t| (41..=140).contains(&t)), "{first:?}");
                sim.step_ticks(6);
                assert!([7.0, 8.0].contains(&w21_hp(&sim, wolf)), "{}", w21_hp(&sim, wolf));
            }
        }

        // A trader llama leaves when its time is up, goes by the trader's clock on his lead, and stays once tamed.
        let mut c = w21_floor(12, 12);
        let trader = w21_mob(&mut c, [5.5, 1.0, 5.5], MobKind::WanderingTrader);
        let [free, led, tame] = [2.5, 6.5, 9.5].map(|x| w21_mob(&mut c, [x, 1.0, 5.5], MobKind::TraderLlama));
        let meta = |t: u32| EntityMeta { trader_despawn_ticks: t, ..EntityMeta::default() };
        c.entity_meta.insert(trader, meta(300));
        c.entity_meta.insert(free, meta(30));
        c.entity_meta.insert(led, EntityMeta { leash_holder: Some(trader), ..meta(10) });
        c.entity_meta.insert(tame, EntityMeta { tamed: true, ..meta(10) });
        let mut sim = w21_open(&c);
        sim.step_ticks(40);
        let alive = |s: &Simulator, id: u32| s.entities.iter().any(|e| e.id == id && e.alive);
        assert_eq!([free, led, tame].map(|id| alive(&sim, id)), [false, true, true]);
        sim.step_ticks(262);
        assert_eq!([trader, led, tame].map(|id| alive(&sim, id)), [false, false, true]);
    }

    /// The layout of the recorded `llama_caravan_slow` and `llama_caravan_fast` probes.
    #[test]
    fn test_wave23_caravan_spacing() {
        for (pace, want) in [(0.1, [3.1, 3.3, 3.55, 3.15]), (0.2, [3.45, 3.55, 3.6, 3.75])] {
            let mut c = w21_floor(60, 14);
            let guide = w21_mob(&mut c, [7.5, 1.0, 5.5], MobKind::IronGolem);
            let herd = [[5.5, 5.5], [5.5, 9.5], [9.5, 11.5], [8.5, 0.5]].map(|[x, z]| w21_mob(&mut c, [x, 1.0, z], MobKind::Llama));
            for id in herd {
                c.entity_meta.insert(id, EntityMeta { tamed: true, llama_strength: 3, ..EntityMeta::default() });
            }
            let mut sim = w21_open(&c);
            assert_eq!(sim.leash_mob(herd[0], Some(guide), None).unwrap(), None);
            for step in 1..=200 {
                let g = sim.entities.iter_mut().find(|e| e.id == guide).unwrap();
                (g.pos, g.vel) = ([7.5 + step as f64 * pace, 1.0, 5.5], [0.0; 3]);
                sim.step_tick();
            }
            let x = |id: u32| sim.entities.iter().find(|e| e.id == id).unwrap().pos[0];
            let mut line = [x(guide), x(herd[0]), x(herd[1]), x(herd[2]), x(herd[3])];
            line.sort_by(|a, b| b.total_cmp(a));
            let gaps: Vec<f64> = line.windows(2).map(|w| w[0] - w[1]).collect();
            // They stop and go block by block, so single gaps sway by half a block; the whole line does not.
            let (ours, game) = (gaps.iter().sum::<f64>(), want.iter().sum::<f64>());
            assert!((ours - game).abs() < 0.8, "pace {pace}: {gaps:?}, game {want:?}");
            assert!(gaps.iter().all(|g| (2.9..4.2).contains(g)), "pace {pace}: {gaps:?}");
        }
    }

    /// `NoAI` mobs hang in the air, take no knockback and do nothing, but are still hurt and still in love.
    use crate::world_logic::WorldEnvironment;

    /// A lawn with its surface at y = 1.
    fn w24_lawn(half: i32, env: WorldEnvironment) -> Circuit {
        let mut c = Circuit::new("lawn");
        for x in -half..=half {
            for z in -half..=half {
                c.set(Pos::new(x, 0, z), Block::solid_mat(Material::Stone));
            }
        }
        c.environment = Some(WorldEnvironment { random_tick_speed: 0, ..env });
        c
    }

    #[test]
    fn test_wave24_traders_arrive_by_themselves() {
        let env = WorldEnvironment { player_pos: Some([0.5, 1.0, 0.5]), trader_spawning: true, ..WorldEnvironment::default() };
        let lawn = w24_lawn(49, env.clone());
        // Days between ten arrivals recorded in the real game.
        let game = [13, 5, 6, 16, 18, 27, 9, 2, 12, 7];
        let mut sim = w21_open(&lawn);
        let mut waits = Vec::new();
        let mut last = 0;
        while waits.len() < 200 {
            sim.step_ticks(24_000);
            if sim.entities.is_empty() {
                continue;
            }
            assert_eq!(sim.gt % 24_000, 0);
            waits.push(sim.gt / 24_000 - last);
            last = sim.gt / 24_000;
            sim.entities.clear();
            sim.entity_meta.clear();
        }
        let mean = |days: &[u64]| days.iter().sum::<u64>() as f64 / days.len() as f64;
        // A wait is close to geometric, so the mean of ten of them has an error of about a third.
        assert!((mean(&waits) - mean(&game)).abs() < 1.1 * mean(&game), "{} {}", mean(&waits), mean(&game));
        assert!((11.0..18.0).contains(&mean(&waits)), "{}", mean(&waits));

        // Same arrivals whether or not the quiet ticks are skipped.
        let (mut fast, mut slow) = (w21_open(&lawn), w21_open(&lawn));
        fast.step_ticks(30_001);
        for _ in 0..30_001 {
            slow.step_tick();
        }
        assert_eq!((fast.gt, fast.trader_spawner, &fast.entities), (slow.gt, slow.trader_spawner, &slow.entities));

        // A bell draws them to the village, and without one they come to the player.
        let mut village = lawn.clone();
        village.set(Pos::new(40, 1, 0), Block::custom("bell", Default::default()));
        let mut sim = w21_open(&village);
        let ids = (0..20).find_map(|_| sim.spawn_wandering_trader([0.5, 1.0, 0.5]).ok()).expect("the lawn has room");
        assert_eq!(ids.len(), 3);
        for &llama in &ids[1..] {
            assert_eq!(sim.entity_meta[&llama].leash_holder, Some(ids[0]));
        }
        let mut far = w21_open(&w24_lawn(3, env.clone()));
        assert!(far.spawn_wandering_trader([200.0, 1.0, 0.0]).is_err(), "no ground there");
        assert!(far.entities.is_empty());
        let mut old = Simulator::from_circuit_version(&lawn, crate::versions::MinecraftVersion::Java1_13);
        assert!(old.spawn_wandering_trader([0.5, 1.0, 0.5]).is_err());
    }

    #[test]
    fn test_wave25_water_runs_around_fences() {
        use crate::world_logic::Dimension;
        let level = |sim: &Simulator, x: i32, z: i32| match sim.blocks.get(&Pos::new(x, 1, z)) {
            Some(Block::Fluid { kind: FluidKind::Water, level }) => Some(*level),
            _ => None,
        };
        let mut c = w24_lawn(8, WorldEnvironment::default());
        c.set(Pos::new(0, 1, 0), Block::Fluid { kind: FluidKind::Water, level: 0 });
        c.set(Pos::new(1, 1, 0), Block::custom("oak_fence", BTreeMap::new()));
        c.set(Pos::new(-2, 1, 0), Block::custom("oak_pressure_plate", BTreeMap::new()));
        let mut sim = w21_open(&c);
        sim.step_ticks(60);
        assert!(!sim.waterlogged.contains(&Pos::new(1, 1, 0)), "flowing water does not enter a fence");
        assert_eq!(level(&sim, 2, 0), Some(4), "it goes around it");
        assert_eq!(level(&sim, -1, 0), Some(1));
        assert!(level(&sim, -2, 0).is_none(), "a pressure plate holds it back");

        // Lava loses two levels a block in the Overworld and one in the Nether.
        for (dimension, want) in [(Dimension::Overworld, 2), (Dimension::Nether, 1)] {
            let mut c = w24_lawn(4, WorldEnvironment { dimension, ..WorldEnvironment::default() });
            c.set(Pos::new(0, 1, 0), Block::Fluid { kind: FluidKind::Lava, level: 0 });
            let mut sim = w21_open(&c);
            sim.step_ticks(40);
            assert!(matches!(sim.blocks.get(&Pos::new(1, 1, 0)), Some(Block::Fluid { kind: FluidKind::Lava, level }) if *level == want));
        }
    }

    #[test]
    fn test_wave25_wall_posts() {
        use crate::versions::MinecraftVersion;
        use crate::walls::wall_shape;
        let rules = MinecraftVersion::Java1_21_4.rules();
        let wall = || Block::custom("cobblestone_wall", BTreeMap::new());
        let mut blocks: BTreeMap<Pos, Block> = (-1..=1).map(|x| (Pos::new(x, 0, 0), wall())).collect();
        let shape = |blocks: &BTreeMap<Pos, Block>, x| wall_shape(blocks, Pos::new(x, 0, 0), rules);
        assert_eq!((shape(&blocks, 0).up, shape(&blocks, 0).sides), (false, [0, 1, 0, 1]), "no post in a straight wall");
        assert!(shape(&blocks, 1).up, "but at its end");
        for x in -1..=1 {
            blocks.insert(Pos::new(x, 1, 0), Block::solid());
        }
        assert_eq!((shape(&blocks, 0).up, shape(&blocks, 0).sides), (false, [0, 2, 0, 2]), "full blocks above make the sides tall");
    }

    #[test]
    fn test_wave26_falling_blocks_start_in_the_middle_before_1_18() {
        use crate::versions::MinecraftVersion::*;
        for (version, want) in [(Java1_16, [2.97, 2.8908, 2.773184]), (Java1_18, [2.96, 2.8808, 2.763184])] {
            let mut c = w24_lawn(3, WorldEnvironment::default());
            c.set(Pos::new(0, 3, 0), Block::Falling { kind: GravityKind::Sand });
            let mut sim = Simulator::from_circuit_version(&c, version);
            let mut seen = Vec::new();
            for _ in 0..30 {
                sim.step_tick();
                seen.extend(sim.entities.iter().filter(|e| e.kind_name() == "falling_block").map(|e| e.pos[1]));
            }
            assert!(seen.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6) && seen.len() > 3, "{version:?}: {seen:?}");
            assert!(matches!(sim.blocks.get(&Pos::new(0, 1, 0)), Some(Block::Falling { .. })), "it lands all the same");
        }
    }

    /// `live_golden/sensor_timing.json`, recorded on Java 1.21.4: when sensors switch off, and how far something must reach in.
    #[test]
    fn test_wave26_sensor_timing_as_recorded() {
        let plate = |kind| Block::PressurePlate { kind, power: 0 };
        let rail = || Block::Rail { kind: RailKind::Detector, axis: RailAxis::EastWest, powered: false };
        let on = |sim: &Simulator| match &sim.blocks[&Pos::new(0, 1, 0)] {
            Block::PressurePlate { power, .. } => *power,
            Block::Rail { powered, .. } => *powered as u8,
            _ => 0,
        };
        // (on at tick, off at tick) -> the tick in which the block is off again; 20 for plates and rails, 10 for weighted plates.
        for (block, every) in [(plate(PlateKind::Stone), 20), (plate(PlateKind::Wood), 20), (rail(), 20), (plate(PlateKind::LightWeighted), 10), (plate(PlateKind::HeavyWeighted), 10)] {
            let is_rail = matches!(block, Block::Rail { .. });
            let mut c = w24_lawn(8, WorldEnvironment::default());
            c.set(Pos::new(0, 1, 0), block.clone());
            let id = if is_rail {
                c.entities.push(Entity::new_minecart(1, [6.5, 1.0, 6.5], [0.0; 3], RailAxis::EastWest, MinecartKind::Normal));
                1
            } else {
                let pig = w21_mob(&mut c, [6.5, 1.0, 6.5], MobKind::Pig);
                c.entity_meta.insert(pig, EntityMeta { no_ai: true, ..EntityMeta::default() });
                pig
            };
            let track = |stays: &[(u32, bool)]| {
                let mut sim = w21_open(&c);
                sim.step_ticks(25);
                let mut seen = Vec::new();
                for &(ticks, inside) in stays {
                    let e = sim.entities.iter_mut().find(|e| e.id == id).unwrap();
                    (e.pos, e.vel) = (if inside { [0.5, if is_rail { 1.0625 } else { 1.0 }, 0.5] } else { [6.5, 1.0, 6.5] }, [0.0; 3]);
                    for _ in 0..ticks {
                        sim.step_tick();
                        seen.push(on(&sim) > 0);
                    }
                }
                seen
            };
            for stay in [1, 5, 15, 19, 20, 21, 25, 39, 40, 41] {
                let seen = track(&[(stay, true), (70 - stay, false)]);
                let off = seen.iter().position(|s| !s).unwrap() as u32 + 1;
                assert_eq!(off, (stay + every - 1) / every * every + 1, "{block:?} held for {stay}");
                assert!(seen[off as usize..].iter().all(|s| !s));
            }
            // It comes back just before the look: no gap. Just after: off for one tick, and the count starts again.
            let gaps = |seen: Vec<bool>| seen.iter().enumerate().filter(|(_, s)| !**s).map(|(t, _)| t as u32 + 1).take(2).collect::<Vec<_>>();
            assert_eq!(gaps(track(&[(5, true), (every - 5, false), (5, true), (60, false)])), [2 * every + 1, 2 * every + 2], "{block:?}");
            assert_eq!(gaps(track(&[(5, true), (every - 4, false), (5, true), (60, false)])), [every + 1, 2 * every + 2], "{block:?}");
        }
        // How far the box must reach into the cell: more than 1/16 for a plate, more than 0.2 for a rail.
        for (from, sign) in [(0.0, -1.0), (1.0, 1.0)] {
            for (reach, want) in [(64.0 / 1024.0, 0), (65.0 / 1024.0, 1)] {
                let mut c = w24_lawn(8, WorldEnvironment::default());
                c.set(Pos::new(0, 1, 0), plate(PlateKind::Stone));
                let pig = w21_mob(&mut c, [from + sign * (0.45 - reach), 1.0, 0.5], MobKind::Pig);
                c.entity_meta.insert(pig, EntityMeta { no_ai: true, ..EntityMeta::default() });
                let mut sim = w21_open(&c);
                sim.step_ticks(2);
                assert_eq!(on(&sim).min(1), want, "plate, {reach} from {from}");
            }
            for (reach, want) in [(204.0 / 1024.0, 0), (205.0 / 1024.0, 1)] {
                let mut c = w24_lawn(8, WorldEnvironment::default());
                for x in -3..=3 {
                    c.set(Pos::new(x, 1, 0), if x == 0 { rail() } else { Block::Rail { kind: RailKind::Normal, axis: RailAxis::EastWest, powered: false } });
                }
                c.entities.push(Entity::new_minecart(1, [from + sign * (0.49 - reach), 1.0625, 0.5], [0.0; 3], RailAxis::EastWest, MinecartKind::Normal));
                let mut sim = w21_open(&c);
                sim.step_ticks(2);
                assert_eq!(on(&sim), want, "rail, {reach} from {from}");
            }
        }
    }

    #[test]
    fn test_wave26_counts_behind_sensors_as_recorded() {
        use crate::storage::{Inventory, ItemStack};
        // Weighted plates look every 10 ticks: one more comes after 3 ticks, one goes after 13.
        for (kind, first, want) in [(PlateKind::LightWeighted, 1, [1, 2, 1]), (PlateKind::HeavyWeighted, 1, [1, 1, 1]), (PlateKind::HeavyWeighted, 10, [1, 2, 1])] {
            let mut c = w24_lawn(8, WorldEnvironment::default());
            c.set(Pos::new(0, 1, 0), Block::PressurePlate { kind, power: 0 });
            let pigs: Vec<u32> = (0..=first).map(|_| w21_mob(&mut c, [6.5, 1.0, 6.5], MobKind::Pig)).collect();
            for &id in &pigs {
                c.entity_meta.insert(id, EntityMeta { no_ai: true, ..EntityMeta::default() });
            }
            let mut sim = w21_open(&c);
            sim.step_ticks(25);
            let mut seen = Vec::new();
            for t in 0..50 {
                for (n, &id) in pigs.iter().enumerate() {
                    let on = if n == 0 { t < 13 } else if n < first { true } else { t >= 3 };
                    sim.entities.iter_mut().find(|e| e.id == id).unwrap().pos = if on { [0.5, 1.0, 0.5] } else { [6.5, 1.0, 6.5] };
                }
                sim.step_tick();
                seen.push(match sim.blocks[&Pos::new(0, 1, 0)] { Block::PressurePlate { power, .. } => power, _ => 0 });
            }
            let game: Vec<u8> = (0..50).map(|t| want[usize::min(t / 10, 2)]).collect();
            assert_eq!(seen, game, "{kind:?} from {first}");
        }

        // A comparator reads the chest cart on a detector rail two ticks after the rail has looked, every 20 ticks.
        for stay in [5, 25, 45] {
            let mut c = w24_lawn(8, WorldEnvironment::default());
            c.set(Pos::new(0, 1, 0), Block::Rail { kind: RailKind::Detector, axis: RailAxis::EastWest, powered: false });
            c.set(Pos::new(0, 1, 1), Block::Comparator { facing: Dir::South, mode: ComparatorMode::Compare, output: 0 });
            c.set(Pos::new(0, 1, 2), Block::Dust { power: 0, dot: false });
            let full = |slots: usize| {
                let mut inv = Inventory::new(27);
                for s in 0..slots {
                    inv.slots[s] = Some(ItemStack::new("stone", 64));
                }
                inv
            };
            let id = c.add_entity([6.5, 1.0, 6.5], [0.0; 3], EntityKind::Minecart { axis: RailAxis::EastWest, variant: MinecartKind::Chest, inventory: Some(full(12)), fuse: None });
            let mut sim = w21_open(&c);
            sim.step_ticks(25);
            let (mut seen, mut game) = (Vec::new(), Vec::new());
            for t in 1..=90 {
                let cart = sim.entities.iter_mut().find(|e| e.id == id).unwrap();
                (cart.pos, cart.vel) = (if t <= stay { [0.5, 1.0625, 0.5] } else { [6.5, 1.0, 6.5] }, [0.0; 3]);
                if stay == 45 && (t == 9 || t == 29) {
                    if let EntityKind::Minecart { inventory, .. } = &mut cart.kind {
                        *inventory = Some(full(if t == 9 { 14 } else { 27 }));
                    }
                }
                sim.step_tick();
                seen.push([&Pos::new(0, 1, 1), &Pos::new(0, 1, 2)].map(|p| match sim.blocks[p] { Block::Comparator { output, .. } => output, Block::Dust { power, .. } => power, _ => 0 }));
                let looks = (stay + 19) / 20;
                let sig = if t < 3 || t > 20 * looks + 2 { 0 } else if stay < 45 { 7 } else { [7, 8, 15][(t as usize - 3) / 20] };
                game.push([sig; 2]);
            }
            assert_eq!(seen, game, "the cart stays {stay} ticks");
        }
    }

    /// 20 villagers, each between its bed and its composter, on one floor at y=1. With `cells` glass keeps each at its place.
    fn w26_bedrock_farm(beds: i32, cells: bool) -> Circuit {
        let mut c = w24_lawn(24, WorldEnvironment { time_of_day: 1000, ..WorldEnvironment::default() });
        for n in 0..20 {
            let (x, z) = (-10 + 2 * (n % 10), -4 + 8 * (n / 10));
            if n < beds {
                c.set(Pos::new(x, 1, z - 1), Block::custom("red_bed", BTreeMap::from([("part".into(), "head".into())])));
            }
            c.set(Pos::new(x, 1, z + 1), Block::custom("composter", BTreeMap::new()));
            for wall in [Pos::new(x - 1, 1, z), Pos::new(x + 1, 1, z), Pos::new(x - 1, 2, z), Pos::new(x + 1, 2, z)] {
                if cells {
                    c.set(wall, Block::custom("glass", BTreeMap::new()));
                }
            }
            for z in [z - 1, z + 1] {
                if cells {
                    c.set(Pos::new(x, 2, z), Block::custom("glass", BTreeMap::new()));
                }
            }
            w21_mob(&mut c, [x as f64 + 0.5, 1.0, z as f64 + 0.5], MobKind::Villager);
        }
        c
    }

    fn w26_golems(sim: &Simulator) -> Vec<[f64; 3]> {
        sim.entities.iter().filter(|e| e.alive && matches!(e.kind, EntityKind::Mob { mob_type: MobKind::IronGolem, .. })).map(|e| e.pos).collect()
    }

    #[test]
    fn test_wave26_bedrock_village_box_and_golems() {
        use crate::versions::MinecraftVersion::Bedrock1_21;
        let mut sim = Simulator::from_circuit_version(&w26_bedrock_farm(20, false), Bedrock1_21);
        sim.step_ticks(400);
        let v = sim.bedrock_village_reports();
        assert_eq!(v.len(), 1);
        let v = &v[0];
        assert_eq!((v.villagers, v.with_bed, v.worked, v.claimed[2].len()), (20, 20, 20, 20), "{:?}", v.blocked_by);
        assert_eq!(std::array::from_fn(|a| v.max[a] - v.min[a]), [64, 24, 64], "nothing stretches it");
        assert!(v.claimed[0].contains(&v.center), "its middle is one of the beds");
        for _ in 0..40 {
            sim.step_ticks(200);
        }
        let golems = w26_golems(&sim);
        assert_eq!(golems.len(), 2, "one for every ten villagers");
        for g in golems {
            assert!((g[0] - v.center.x as f64).abs() <= 9.5 && (g[2] - v.center.z as f64).abs() <= 9.5, "{g:?} around {:?}", v.center);
        }
        // One bed short: nobody comes, however long it takes.
        let mut sim = Simulator::from_circuit_version(&w26_bedrock_farm(19, false), Bedrock1_21);
        sim.step_ticks(6000);
        assert!(w26_golems(&sim).is_empty());
        let why = sim.bedrock_village_reports()[0].blocked_by.clone();
        assert!(why.contains(&"a villager without a bed") && why.contains(&"fewer than 20 beds"), "{why:?}");
        // In cells most get a composter that belongs to somebody else's cell, and never work.
        let mut sim = Simulator::from_circuit_version(&w26_bedrock_farm(20, true), Bedrock1_21);
        sim.step_ticks(2000);
        let v = &sim.bedrock_village_reports()[0];
        assert!(v.worked < 15 && v.claimed[2].len() == 20, "{} worked", v.worked);
    }

    #[test]
    fn test_wave26_only_claimed_blocks_move_a_bedrock_village() {
        use crate::versions::MinecraftVersion::Bedrock1_21;
        let run = |change: &dyn Fn(&mut Circuit)| {
            let mut c = w26_bedrock_farm(20, false);
            change(&mut c);
            let mut sim = Simulator::from_circuit_version(&c, Bedrock1_21);
            sim.step_ticks(600);
            sim.bedrock_village_reports()
        };
        let bed = || Block::custom("blue_bed", BTreeMap::from([("part".into(), "head".into())]));
        // Beds and workstations that nobody needs only go on the list.
        let plain = run(&|c| {
            for x in 12..16 {
                c.set(Pos::new(x, 1, 10), bed());
                c.set(Pos::new(x, 1, 12), Block::custom("loom", BTreeMap::new()));
            }
        });
        assert_eq!((plain.len(), plain[0].claimed[0].len(), plain[0].claimed[2].len()), (1, 20, 20));
        assert!(!plain[0].free[0].is_empty() && !plain[0].free[2].is_empty());
        assert_eq!(plain[0].max[0] - plain[0].min[0], 64);
        // A neighbour who sleeps 80 blocks away joins the village, and drags its middle along.
        let neighbour = |x: i32| {
            move |c: &mut Circuit| {
                c.set(Pos::new(x, 0, 0), Block::solid());
                c.set(Pos::new(x, 1, 1), bed());
                w21_mob(c, [x as f64 + 0.5, 1.0, 0.5], MobKind::Villager);
            }
        };
        let near = run(&neighbour(80));
        assert_eq!((near.len(), near[0].villagers, near[0].max[0]), (1, 21, 80));
        assert!(near[0].center.x > 15, "{:?}", near[0].center);
        // Far enough away it has a village of its own. The farm's last bed is at x=8, so its zone ends at 104 at most.
        let far = run(&neighbour(106));
        assert_eq!((far.len(), far[0].villagers.max(far[1].villagers)), (2, 20));
    }

    #[test]
    fn test_wave26_unknown_mobs_are_errors() {
        let parse = |json: &str| crate::json::entity_from_json(&crate::json::Json::parse(json).unwrap(), 1);
        assert!(parse(r#"{"type":"mob","mob":"minecraft:cow","pos":[0,0,0]}"#).is_ok());
        assert!(parse(r#"{"type":"mob","mob":"panda","pos":[0,0,0]}"#).unwrap_err().contains("panda"), "not a sheep");
        let mut sim = w21_open(&w24_lawn(3, WorldEnvironment::default()));
        assert!(sim.bucket_mob("release", None, Some([0.5, 1.0, 0.5]), Some("salmon"), None).is_err(), "not an axolotl");
    }

    #[test]
    fn test_wave25_crafter_looks_north_unless_told() {
        use crate::storage::{Inventory, ItemStack};
        let crafter = |json: &str| crate::json::block_from_json(&crate::json::Json::parse(json).unwrap()).unwrap();
        for (block, out) in [
            (crafter(r#"{"type":"crafter"}"#), Pos::new(1, 1, 0)),
            (crafter(r#"{"type":"crafter","orientation":"east_up"}"#), Pos::new(2, 1, 1)),
            (crafter(r#"{"type":"crafter","facing":"south"}"#), Pos::new(1, 1, 2)),
        ] {
            let mut c = w21_floor(4, 4);
            c.set(Pos::new(0, 1, 1), Block::Lever { attached: Dir::Down, powered: false });
            c.add_input("CRAFT", Pos::new(0, 1, 1), PortKind::Digital);
            c.set(Pos::new(1, 1, 1), block);
            let mut grid = Inventory::new(9);
            (0..9).for_each(|slot| grid.set_slot(slot, Some(ItemStack::new("iron_ingot", 1))));
            c.set_inventory(Pos::new(1, 1, 1), grid);
            let sides = [Pos::new(1, 1, 0), Pos::new(2, 1, 1), Pos::new(1, 1, 2)];
            for side in sides {
                c.set(side, Block::Container { kind: ContainerKind::Barrel, signal: 0, items: 0 });
                c.set_inventory(side, Inventory::new(27));
            }
            let mut sim = w21_open(&c);
            sim.set_input("CRAFT", 1).unwrap();
            sim.step_ticks(6);
            let got: Vec<Pos> = sides.into_iter().filter(|p| sim.inventories[p].count_item("iron_block") == 1).collect();
            assert_eq!(got, vec![out]);
        }
    }

    #[test]
    fn test_wave25_plates_look_again_every_20_ticks() {
        let mut c = w24_lawn(4, WorldEnvironment::default());
        let plate = Pos::new(0, 1, 0);
        c.set(plate, Block::PressurePlate { kind: PlateKind::Stone, power: 0 });
        let pig = w21_mob(&mut c, [0.5, 1.0, 0.5], MobKind::Pig);
        c.entity_meta.insert(pig, EntityMeta { no_ai: true, ..EntityMeta::default() });
        let on = |sim: &Simulator| matches!(sim.blocks[&plate], Block::PressurePlate { power, .. } if power > 0);
        // Whenever the pig leaves within the first 20 ticks, the plate lets go at the same moment.
        let releases: Vec<u64> = [3, 15].into_iter().map(|leaves| {
            let mut sim = w21_open(&c);
            sim.step_ticks(leaves);
            assert!(on(&sim));
            sim.entities.iter_mut().find(|e| e.id == pig).unwrap().pos = [3.5, 1.0, 3.5];
            (leaves + 1..60).find(|_| { sim.step_ticks(1); !on(&sim) }).unwrap()
        }).collect();
        assert_eq!(releases[0], releases[1]);
        assert!((20..=22).contains(&releases[0]), "{releases:?}");
    }

    #[test]
    fn test_wave25_silent_inputs() {
        let mut c = w24_lawn(4, WorldEnvironment::default());
        c.set(Pos::new(0, 1, 0), Block::Lever { attached: Dir::Down, powered: false });
        c.add_input("A", Pos::new(0, 1, 0), PortKind::Digital);
        c.set(Pos::new(3, 1, 0), Block::SculkSensor { calibrated: false, facing: Dir::North, power: 0, frequency: 0, cooldown: 0 });
        for silent in [false, true] {
            let mut sim = w21_open(&c);
            sim.silent_inputs = silent;
            sim.step_ticks(4);
            sim.set_input("A", 1).unwrap();
            let heard = (0..12).any(|_| {
                sim.step_ticks(1);
                matches!(sim.blocks[&Pos::new(3, 1, 0)], Block::SculkSensor { power, .. } if power > 0)
            });
            assert_eq!(heard, !silent);
        }
    }

    #[test]
    fn test_wave25_parrots_follow_and_walkers_are_faster_on_26_1() {
        use crate::versions::MinecraftVersion;
        let env = || WorldEnvironment { player_pos: Some([0.5, 1.0, 0.5]), ..WorldEnvironment::default() };
        let at = |sim: &Simulator, id: u32| sim.entities.iter().find(|e| e.id == id).unwrap().pos;
        let mut c = w24_lawn(16, env());
        let parrot = w21_mob(&mut c, [9.5, 1.0, 0.5], MobKind::Parrot);
        let sits = w21_mob(&mut c, [0.5, 1.0, 9.5], MobKind::Parrot);
        for (id, pet_sitting) in [(parrot, false), (sits, true)] {
            c.entity_meta.insert(id, EntityMeta { parrot_tamed: true, pet_sitting, owner: Some("a".into()), ..EntityMeta::default() });
        }
        let mut sim = w21_open(&c);
        sim.step_ticks(50);
        let p = at(&sim, parrot);
        assert!((4.0..7.0).contains(&p[0]) && (1.8..2.1).contains(&p[1]), "it flies a block above the ground: {p:?}");
        assert_eq!(at(&sim, sits), [0.5, 1.0, 9.5]);

        let mut c = w24_lawn(16, env());
        let wolf = w21_mob(&mut c, [11.5, 1.0, 0.5], MobKind::Wolf);
        c.entity_meta.insert(wolf, EntityMeta { tamed: true, owner: Some("a".into()), ..EntityMeta::default() });
        let way = [MinecraftVersion::Java1_21_4, MinecraftVersion::Java26_1].map(|version| {
            let mut sim = Simulator::from_circuit_version(&c, version);
            sim.step_ticks(30);
            11.5 - at(&sim, wolf)[0]
        });
        assert!((way[1] / way[0] - 1.0 / 0.98).abs() < 1e-3, "{way:?}");
    }

    #[test]
    fn test_wave24_pets_and_their_owner() {
        let mut c = w24_lawn(24, WorldEnvironment { player_pos: Some([0.5, 1.0, 0.5]), ..WorldEnvironment::default() });
        let pet = |owner: &str| EntityMeta { tamed: true, owner: Some(owner.into()), ..EntityMeta::default() };
        let wolf = w21_mob(&mut c, [11.5, 1.0, 0.5], MobKind::Wolf);
        let cat = w21_mob(&mut c, [0.5, 1.0, 11.5], MobKind::Cat);
        let far = w21_mob(&mut c, [-20.5, 1.0, 0.5], MobKind::Wolf);
        let other = w21_mob(&mut c, [0.5, 1.0, -11.5], MobKind::Wolf);
        let wild = w21_mob(&mut c, [5.5, 1.0, 5.5], MobKind::Wolf);
        for (id, owner) in [(wolf, "a"), (cat, "a"), (far, "a"), (other, "b")] {
            c.entity_meta.insert(id, pet(owner));
        }
        let away = |sim: &Simulator, id| {
            let p = sim.entities.iter().find(|e| e.id == id).unwrap().pos;
            (p[0] - 0.5).hypot(p[2] - 0.5)
        };
        let mut sim = w21_open(&c);
        assert!(sim.pet_action(wild, "sit").unwrap().is_some(), "a wild wolf does not listen");
        assert!(sim.pet_action(wolf, "dance").is_err());
        assert_eq!(sim.pet_action(other, "sit").unwrap(), None);
        sim.step_ticks(3);
        assert!(away(&sim, far) < 4.5, "from 12 blocks away it teleports");
        sim.step_ticks(200);
        assert!(away(&sim, wolf) < 3.0 && (3.5..5.6).contains(&away(&sim, cat)), "{} {}", away(&sim, wolf), away(&sim, cat));
        assert!((away(&sim, other) - 12.0).abs() < 1e-6, "told to sit, it stays");

        // Its owner leaves: all pets of that owner sit, and stay when the player walks off.
        assert_eq!(sim.pet_action(wolf, "owner_leaves").unwrap(), None);
        assert!(sim.entity_meta[&cat].owner_offline && !sim.entity_meta[&other].owner_offline);
        assert!(sim.pet_action(wolf, "stand").unwrap().is_some(), "nobody is there to tell it");
        sim.environment.player_pos = Some([20.5, 1.0, 0.5]);
        let before = away(&sim, wolf);
        sim.step_ticks(40);
        assert!((away(&sim, wolf) - before).abs() < 0.05);
        assert_eq!(sim.pet_action(wolf, "owner_returns").unwrap(), None);
        sim.step_ticks(40);
        assert!(away(&sim, wolf) > 14.0, "it follows again");

        // A standing cat may breed with one that sits, a wolf may not.
        for (kind, born) in [(MobKind::Cat, true), (MobKind::Wolf, false)] {
            let mut c = w24_lawn(5, WorldEnvironment::default());
            for (x, sits) in [(-0.5, false), (1.5, true)] {
                let id = w21_mob(&mut c, [x, 1.0, 0.5], kind);
                c.entity_meta.insert(id, EntityMeta { in_love_ticks: 600, pet_sitting: sits, ..pet("a") });
            }
            let mut sim = w21_open(&c);
            sim.step_ticks(200);
            assert_eq!(sim.entities.iter().any(|e| matches!(e.kind, EntityKind::Mob { baby: true, .. })), born, "{kind:?}");
        }
    }

    #[test]
    fn test_wave24_conduit_locks_on() {
        let mut c = Circuit::new("conduit");
        for (x, y, z) in (-7..=7i32).flat_map(|x| (-7..=7i32).flat_map(move |y| (-7..=7i32).map(move |z| (x, y, z)))) {
            let far = i32::max(i32::max(x.abs(), y.abs()), z.abs());
            let frame = far == 2 && (x == 0 || y == 0 || z == 0);
            let block = if frame { Block::custom("prismarine", Default::default()) } else { Block::Fluid { kind: FluidKind::Water, level: 0 } };
            c.set(Pos::new(x, y, z), if far == 0 { Block::custom("conduit", Default::default()) } else { block });
        }
        let ids: Vec<u32> = [[4.5, 0.0, 0.5], [-3.5, 0.0, 0.5], [0.5, 0.0, 5.5]].map(|p| w21_mob(&mut c, p, MobKind::Drowned)).to_vec();
        for &id in &ids {
            c.entity_meta.insert(id, EntityMeta { no_ai: true, ..EntityMeta::default() });
        }
        let mut sim = w21_open(&c);
        sim.step_ticks(160);
        let hp = |sim: &Simulator, id| sim.entities.iter().find(|e| e.id == id).map_or(0.0, |e| match e.kind {
            EntityKind::Mob { health, .. } => health,
            _ => 0.0,
        });
        let hurt: Vec<u32> = ids.iter().copied().filter(|&id| hp(&sim, id) < 20.0).collect();
        assert_eq!(hurt.len(), 1, "it stays with the one it picked");
        assert_eq!(hp(&sim, hurt[0]), 4.0);
        assert_eq!(sim.conduit_targets, vec![(Pos::new(0, 0, 0), hurt[0])]);
    }

    #[test]
    fn test_wave23_mobs_without_ai() {
        let mut c = w21_floor(16, 12);
        let still = |m: EntityMeta| EntityMeta { no_ai: true, ..m };
        let pig = w21_mob(&mut c, [3.5, 6.0, 5.5], MobKind::Pig);
        let zombie = w21_mob(&mut c, [6.5, 1.0, 5.5], MobKind::Zombie);
        let villager = w21_mob(&mut c, [7.3, 1.0, 5.5], MobKind::Villager);
        let cows = [10.0, 12.0].map(|x| w21_mob(&mut c, [x, 1.0, 5.5], MobKind::Cow));
        for id in [pig, zombie, villager] {
            c.entity_meta.insert(id, still(EntityMeta::default()));
        }
        for id in cows {
            c.entity_meta.insert(id, still(EntityMeta { in_love_ticks: 300, ..EntityMeta::default() }));
        }
        let mut sim = w21_open(&c);
        let before: Vec<[f64; 3]> = sim.entities.iter().map(|e| e.pos).collect();
        sim.entities.iter_mut().find(|e| e.id == zombie).unwrap().vel = [0.5, 0.4, 0.0];
        sim.step_ticks(200);
        assert_eq!(sim.entities.iter().map(|e| e.pos).collect::<Vec<_>>(), before);
        assert_eq!(w21_hp(&sim, villager), 20.0, "the zombie does not attack");
        assert_eq!(sim.entity_meta[&cows[0]].in_love_ticks, 100);
        let _ = sim.damage_mob_ex(pig, 4.0);
        assert!(w21_hp(&sim, pig) < 10.0);
    }

    #[test]
    fn test_wave23_bats() {
        let mut c = w21_floor(14, 14);
        for x in 0..14 {
            for z in 0..14 {
                c.set(Pos::new(x, 6, z), Block::solid());
                for y in 1..6 {
                    if x == 0 || z == 0 || x == 13 || z == 13 {
                        c.set(Pos::new(x, y, z), Block::solid());
                    }
                }
                if (1..13).contains(&x) && (1..13).contains(&z) {
                    c.set(Pos::new(x, 1, z), Block::PressurePlate { kind: PlateKind::Wood, power: 0 });
                }
            }
        }
        let bat = w21_mob(&mut c, [6.5, 5.1, 6.5], MobKind::Bat);
        let mut sim = w21_open(&c);
        sim.step_ticks(200);
        let at = |s: &Simulator| s.entities.iter().find(|e| e.id == bat && e.alive).unwrap().pos;
        assert_eq!(at(&sim), [6.5, 6.0 - 0.9, 6.5], "it hangs until something wakes it");
        sim.environment.player_pos = Some([6.5, 3.5, 6.5]);
        sim.step_ticks(2);
        assert!(sim.entity_meta[&bat].bat_flying);
        let (mut far, mut low) = (0.0_f64, 9.0_f64);
        for _ in 0..1200 {
            sim.step_tick();
            let p = at(&sim);
            // It settles under the roof every so often: stay close, so it never does for long.
            sim.environment.player_pos = Some(p);
            far = far.max((p[0] - 6.5).abs().max((p[2] - 6.5).abs()));
            low = low.min(p[1]);
            assert!(!sim.blocks.values().any(|b| matches!(b, Block::PressurePlate { power: 1.., .. })), "bats set off no plates");
        }
        assert!(far > 2.0 && low < 4.0, "it flies around: {far} {low}");
        assert_eq!(w21_hp(&sim, bat), 6.0);
    }

    #[test]
    fn test_wave23_enchanting_offers() {
        use crate::enchanting::{enchanting_offers, JavaRandom};
        use crate::versions::MinecraftVersion::*;
        // `new java.util.Random(42)`: nextInt(10) gives 0, 3, 8.
        let mut r = JavaRandom::new(42);
        assert_eq!([r.next_int(10), r.next_int(10), r.next_int(10)], [0, 3, 8]);
        let mut top = 0;
        for seed in 0..3000 {
            let offers = enchanting_offers("diamond_pickaxe", seed * 7919 - 9_000_000, 15, Java1_21_4).unwrap();
            assert_eq!(offers.len(), 3);
            assert_eq!(offers[2].level, 30, "15 shelves always offer level 30");
            assert!((2..=10).contains(&offers[0].level) && (5..=21).contains(&offers[1].level));
            for (i, o) in offers.iter().enumerate() {
                assert_eq!((o.lapis as usize, o.levels_spent as usize), (i + 1, i + 1));
                assert!(o.enchants.contains(&o.clue.unwrap()));
                let has = |id: &str| o.enchants.iter().any(|e| e.0 == id);
                assert!(!(has("fortune") && has("silk_touch")), "{o:?}");
                top = top.max(o.enchants.len());
            }
        }
        assert_eq!(top, 3, "efficiency, unbreaking and one of fortune or silk touch");
        // A book loses one enchantment when it rolls several; no shelves means cheap slots.
        let bare = enchanting_offers("minecraft:book", 77, 0, Java1_21_4).unwrap();
        assert!(bare.iter().all(|o| o.level <= 8));
        assert!(enchanting_offers("stick", 1, 15, Java1_21_4).is_err());
        assert!(enchanting_offers("mace", 1, 15, Java1_18).is_err());
        assert!(enchanting_offers("book", 1, 15, JavaBeta1_7).is_err());
        let old = enchanting_offers("bow", 5, 15, Java1_5).unwrap();
        assert_eq!((old[2].levels_spent, old[2].lapis), (30, 0), "before 1.8 the whole level is spent");
    }
}
