use std::fmt;

/// All major Minecraft Redstone Editions & Historical Eras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MinecraftVersion {
    /// Beta 1.7.3 (2011): Pistons & QC introduced; NO repeater locking, NO comparators, NO hoppers/slime/observers.
    JavaBeta1_7,
    /// Java 1.5–1.7 (Redstone Update): Comparators, Hoppers, Droppers, Redstone Blocks, Repeater Locking; NO slime/observers.
    Java1_5,
    /// Java 1.8–1.10 (Classic Technical Era): Slime blocks; NO observers, NO honey, NO target, pre-1.16 dust always cross.
    Java1_8,
    /// Java 1.11–1.15: Observers added; NO honey, NO target, pre-1.16 dust always cross.
    Java1_11,
    /// Java 1.16–1.20: Target blocks, Honey blocks, Sculk (1.19+), cross/dot dust toggle; NO Copper Bulb or Crafter.
    Java1_16,
    /// Java 1.21+ (Default Modern Technical): Copper Bulbs (0-GT), Crafters, Calibrated Sculk, all modern Java mechanics.
    Java1_21,
    /// Java 1.21.2+ Redstone Experiments: Mojang's deterministic direction-independent dust & update order!
    Java1_21Exp,
    /// Minecraft Bedrock Edition 1.21+: NO QC, NO sticky piston 1-tick block spitting, movable tile entities,
    /// Glass/Slab allows downward dust, dust redirects into pistons, non-deterministic piston update order!
    Bedrock1_21,
}

impl Default for MinecraftVersion {
    fn default() -> Self {
        MinecraftVersion::Java1_21
    }
}

impl MinecraftVersion {
    pub const ALL: [MinecraftVersion; 8] = [
        MinecraftVersion::JavaBeta1_7,
        MinecraftVersion::Java1_5,
        MinecraftVersion::Java1_8,
        MinecraftVersion::Java1_11,
        MinecraftVersion::Java1_16,
        MinecraftVersion::Java1_21,
        MinecraftVersion::Java1_21Exp,
        MinecraftVersion::Bedrock1_21,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            MinecraftVersion::JavaBeta1_7 => "java_beta_1_7",
            MinecraftVersion::Java1_5 => "java_1_5",
            MinecraftVersion::Java1_8 => "java_1_8",
            MinecraftVersion::Java1_11 => "java_1_11",
            MinecraftVersion::Java1_16 => "java_1_16",
            MinecraftVersion::Java1_21 => "java_1_21",
            MinecraftVersion::Java1_21Exp => "java_1_21_exp",
            MinecraftVersion::Bedrock1_21 => "bedrock_1_21",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().replace(['-', '.'], "_").as_str() {
            "java_beta_1_7" | "beta_1_7_3" | "beta_1_7" | "b1_7_3" | "beta" => {
                Some(MinecraftVersion::JavaBeta1_7)
            }
            "java_1_5" | "1_5" | "1_6" | "1_7" | "java_1_7" => Some(MinecraftVersion::Java1_5),
            "java_1_8" | "1_8" | "1_9" | "1_10" => Some(MinecraftVersion::Java1_8),
            "java_1_11" | "1_11" | "1_12" | "1_13" | "1_14" | "1_15" | "java_1_12" => {
                Some(MinecraftVersion::Java1_11)
            }
            "java_1_16" | "1_16" | "1_17" | "1_18" | "1_19" | "1_20" | "java_1_20" => {
                Some(MinecraftVersion::Java1_16)
            }
            "java_1_21" | "1_21" | "java" | "latest" => Some(MinecraftVersion::Java1_21),
            "java_1_21_exp" | "java_1_21_experimental" | "experimental" | "redstone_experiments" => {
                Some(MinecraftVersion::Java1_21Exp)
            }
            "bedrock_1_21" | "bedrock" | "mcbe" | "pe" | "be" => {
                Some(MinecraftVersion::Bedrock1_21)
            }
            _ => None,
        }
    }

    pub const fn is_bedrock(self) -> bool {
        matches!(self, MinecraftVersion::Bedrock1_21)
    }

    pub const fn rules(self) -> VersionRules {
        match self {
            MinecraftVersion::JavaBeta1_7 => VersionRules {
                version: self,
                quasi_connectivity: true,
                sticky_piston_spit: true,
                movable_tile_entities: false,
                transparent_blocks_downward_dust: true, // Glass/TopSlab upward-only diode
                dust_redirects_into_pistons: false,
                dust_dot_toggle: false,
                repeater_locking: false,
                comparator_through_solid_override_15: true,
                comparator_side_redstone_block: false,
                trapdoor_breaks_when_pushed: true,
                movable_noteblock: false,
                glass_supports_dust: false,
                dust_climb_transparent_bends: false,
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: false,
                piston_travel_gt: 3, // B36 materializes on tick +2 Ph3
                bedrock_random_order: false,
                has_comparators: false,
                has_hoppers_droppers: false,
                has_redstone_block: false,
                has_slime: false,
                has_observers: false,
                has_honey: false,
                has_target: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: false,
            },
            MinecraftVersion::Java1_5 => VersionRules {
                version: self,
                quasi_connectivity: true,
                sticky_piston_spit: true,
                movable_tile_entities: false,
                transparent_blocks_downward_dust: true,
                dust_redirects_into_pistons: false,
                dust_dot_toggle: false,
                repeater_locking: true,
                comparator_through_solid_override_15: true, // live-verified on 1.7.10!
                comparator_side_redstone_block: false,      // live-verified on 1.7.10: rejected!
                trapdoor_breaks_when_pushed: true,          // live-verified on 1.7.10: breaks!
                movable_noteblock: false,                   // live-verified on 1.7.10: TileEntity, blocked!
                glass_supports_dust: false,                 // live-verified on 1.7.10: cannot place dust on glass!
                dust_climb_transparent_bends: false,        // live-verified on 1.7.10: glowstone/slab climb doesn't bend bottom dust!
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: false,
                piston_travel_gt: 3,
                bedrock_random_order: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: false,
                has_observers: false,
                has_honey: false,
                has_target: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: false,
            },
            MinecraftVersion::Java1_8 => VersionRules {
                version: self,
                quasi_connectivity: true,
                sticky_piston_spit: true,
                movable_tile_entities: false,
                transparent_blocks_downward_dust: true,
                dust_redirects_into_pistons: false,
                dust_dot_toggle: false,
                repeater_locking: true,
                comparator_through_solid_override_15: true, // live-verified on 1.8.9!
                comparator_side_redstone_block: false,      // live-verified on 1.8.9: rejected!
                trapdoor_breaks_when_pushed: true,          // live-verified on 1.8.9: breaks!
                movable_noteblock: false,                   // live-verified on 1.8.9: blocked!
                glass_supports_dust: false,                 // live-verified on 1.8.9: cannot place dust on glass!
                dust_climb_transparent_bends: false,        // live-verified on 1.8.9!
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: false,
                piston_travel_gt: 3,
                bedrock_random_order: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: false,
                has_honey: false,
                has_target: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: false,
            },
            MinecraftVersion::Java1_11 => VersionRules {
                version: self,
                quasi_connectivity: true,
                sticky_piston_spit: true,
                movable_tile_entities: false,
                transparent_blocks_downward_dust: true,
                dust_redirects_into_pistons: false,
                dust_dot_toggle: false,
                repeater_locking: true,
                comparator_through_solid_override_15: true, // live-verified on 1.12.2!
                comparator_side_redstone_block: true,       // live-verified on 1.12.2: accepted (1.9+)!
                trapdoor_breaks_when_pushed: false,         // live-verified on 1.12.2: pushed (1.9+)!
                movable_noteblock: false,                   // live-verified on 1.12.2: still blocked until 1.13!
                glass_supports_dust: false,                 // live-verified on 1.12.2: blocked until 1.14!
                dust_climb_transparent_bends: false,        // live-verified on 1.12.2: pre-1.16!
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: false,
                piston_travel_gt: 3,
                bedrock_random_order: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: false,
                has_target: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: true, // 1.13+
            },
            MinecraftVersion::Java1_16 => VersionRules {
                version: self,
                quasi_connectivity: true,
                sticky_piston_spit: true,
                movable_tile_entities: false,
                transparent_blocks_downward_dust: true,
                dust_redirects_into_pistons: false,
                dust_dot_toggle: true,
                repeater_locking: true,
                comparator_through_solid_override_15: true, // live-verified on 1.16.5 & 1.20.4!
                comparator_side_redstone_block: true,
                trapdoor_breaks_when_pushed: false,
                movable_noteblock: true,                    // live-verified on 1.16.5 & 1.20.4!
                glass_supports_dust: true,                  // live-verified on 1.16.5 & 1.20.4!
                dust_climb_transparent_bends: true,         // live-verified on 1.16.5 & 1.20.4!
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: false,
                piston_travel_gt: 3,
                bedrock_random_order: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: true,
                has_target: true,
                has_sculk: true,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: true,
            },
            MinecraftVersion::Java1_21 | MinecraftVersion::Java1_21Exp => VersionRules {
                version: self,
                quasi_connectivity: true,
                sticky_piston_spit: true,
                movable_tile_entities: false,
                transparent_blocks_downward_dust: true,
                dust_redirects_into_pistons: false,
                dust_dot_toggle: true,
                repeater_locking: true,
                comparator_through_solid_override_15: true,
                comparator_side_redstone_block: true,
                trapdoor_breaks_when_pushed: false,
                movable_noteblock: true,
                glass_supports_dust: true,
                dust_climb_transparent_bends: true,
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: matches!(self, MinecraftVersion::Java1_21Exp),
                piston_travel_gt: 3,
                bedrock_random_order: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: true,
                has_target: true,
                has_sculk: true,
                has_copper_bulb: true,
                has_crafter: true,
                has_bubble_columns: true,
            },
            MinecraftVersion::Bedrock1_21 => VersionRules {
                version: self,
                quasi_connectivity: false,                  // live-verified on BDS: NO QC!
                sticky_piston_spit: false,                  // live-verified on BDS: NEVER spits!
                movable_tile_entities: true,                // live-verified on BDS: Chest/Barrel/Hopper/Dropper/Crafter/Lectern/Daylight movable (SculkSensor still immovable!)
                transparent_blocks_downward_dust: false,    // live-verified on BDS: Glass/CopperBulb/Piston allow downward; TopSlab/Glowstone still block!
                dust_redirects_into_pistons: true,          // live-verified on BDS!
                dust_dot_toggle: false,                     // Bedrock has no dust dot toggle
                repeater_locking: true,
                comparator_through_solid_override_15: false,// live-verified on BDS: container ALWAYS wins over solid power!
                comparator_side_redstone_block: false,      // live-verified on BDS: RedstoneBlock ignored on Comparator side!
                trapdoor_breaks_when_pushed: false,         // live-verified on BDS: moved!
                movable_noteblock: true,                    // live-verified on BDS: moved!
                glass_supports_dust: true,                  // live-verified on BDS!
                dust_climb_transparent_bends: true,         // live-verified on BDS!
                honey_is_conductor: true,                   // live-verified on BDS: Honey IS conductive & cuts wire!
                copper_bulb_cuts_wire: true,                // live-verified on BDS: Copper Bulb cuts climbing wire & allows downward!
                soft_inversion_piston_torch: true,          // live-verified on BDS: Torch on powered Piston turns OFF!
                experimental_wire_order: false,
                piston_travel_gt: 4,                        // Bedrock pistons are slower (extra C-tick cooldown)
                bedrock_random_order: true,                 // Simultaneous piston/consumer updates have randomized order!
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: true,
                has_target: true,
                has_sculk: true,
                has_copper_bulb: true,
                has_crafter: true,
                has_bubble_columns: true,
            },
        }
    }
}

impl fmt::Display for MinecraftVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parameterized vanilla rule table driving mechanics, simulation, DRC, and formal verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionRules {
    pub version: MinecraftVersion,
    pub quasi_connectivity: bool,
    pub sticky_piston_spit: bool,
    pub movable_tile_entities: bool,
    /// True in Java: transparent blocks (Glass/TopSlab/Glowstone) block downward dust signal (upward-only diode).
    /// False in Bedrock: dust signal passes both up and down over Glass!
    pub transparent_blocks_downward_dust: bool,
    /// True in Bedrock: redstone dust visually and electrically redirects directly into adjacent pistons.
    pub dust_redirects_into_pistons: bool,
    /// True in Java 1.16+: isolated single dust can be toggled between cross and dot.
    pub dust_dot_toggle: bool,
    pub repeater_locking: bool,
    pub comparator_through_solid_override_15: bool,
    /// True in Java 1.9+ (`java_1_11+`); FALSE in Java 1.5–1.8 AND Bedrock!
    pub comparator_side_redstone_block: bool,
    /// True in Java Beta 1.7.3 – 1.8.9 (pistons broke trapdoors before Java 1.9).
    pub trapdoor_breaks_when_pushed: bool,
    /// True in Java 1.13+ (`java_1_16+`) & Bedrock; FALSE in Java Beta 1.7.3 – 1.12.2 (NoteBlock was a TileEntity!).
    pub movable_noteblock: bool,
    /// True in Java 1.14+ (`java_1_16+`) & Bedrock; FALSE in Java Beta 1.7.3 – 1.12.2 (dust popped off Glass).
    pub glass_supports_dust: bool,
    /// True in Java 1.16+ & Bedrock; FALSE in pre-1.16 Java (climbing onto Glowstone/TopSlab didn't bend bottom wire).
    pub dust_climb_transparent_bends: bool,
    /// True on Bedrock (Honey IS conductive and cuts climbing wire); FALSE on Java.
    pub honey_is_conductor: bool,
    /// True on Bedrock (Copper Bulb cuts climbing wire & allows downward dust); FALSE on Java.
    pub copper_bulb_cuts_wire: bool,
    /// True on Bedrock (soft inversion: Redstone Torch attached to a powered Piston turns OFF!).
    pub soft_inversion_piston_torch: bool,
    /// True for Java 1.21.2+ `redstone_experiments` orientation-relative wire update order.
    pub experimental_wire_order: bool,
    /// Number of Phase-3 ticks before MovingPiston materializes (3 in Java = 2 GT travel, 4 in Bedrock).
    pub piston_travel_gt: u8,
    pub bedrock_random_order: bool,
    pub has_comparators: bool,
    pub has_hoppers_droppers: bool,
    pub has_redstone_block: bool,
    pub has_slime: bool,
    pub has_observers: bool,
    pub has_honey: bool,
    pub has_target: bool,
    pub has_sculk: bool,
    pub has_copper_bulb: bool,
    pub has_crafter: bool,
    pub has_bubble_columns: bool,
}
