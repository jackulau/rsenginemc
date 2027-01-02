use std::fmt;

/// All major Minecraft Redstone, Spawning, Lighting & Entity Eras (2011 Beta 1.7.3 through 2026 Java 26.1 + Bedrock 1.21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MinecraftVersion {
    /// Beta 1.7.3 (2011): Pistons & QC introduced; NO repeater locking, NO comparators, NO hoppers/slime/observers.
    JavaBeta1_7,
    /// Java 1.5–1.7 (Redstone Update): Comparators, Hoppers, Droppers, Redstone Blocks, Repeater Locking; water opacity 3; hostile light <= 7.
    Java1_5,
    /// Java 1.8–1.10 (Bountiful Update): Slime blocks, Armor Stands; NO observers, NO honey, NO target, pre-1.16 dust always cross.
    Java1_8,
    /// Java 1.11–1.12 (Exploration / World of Color): Observers, Shulker Boxes, Comparator side RS block (1.9+), Trapdoors pushable (1.9+); water opacity 3, hostile light <= 7.
    Java1_11,
    /// Java 1.13–1.15 (Update Aquatic / Village & Pillage / Buzzy Bees): Bubble columns, water opacity 3->1, movable NoteBlocks (1.13), Glass supports dust & Lecterns (1.14), Honey (1.15); pre-1.16 dust, hostile light <= 7.
    Java1_13,
    /// Java 1.16–1.17 (Nether / Caves Pt 1): Target blocks, dust cross/dot toggle, dust-climb bends transparent, Tinted Glass (1.17); hostile mobs STILL spawn at block_light <= 7!
    Java1_16,
    /// Java 1.18–1.20 (Caves Pt 2 / Wild / Trails): Hostile mobs require block_light == 0! World Y -64..320, Sculk Sensor & Allay & Chest Boat (1.19), Calibrated Sculk & Chiseled Bookshelf (1.20); NO Copper Bulb/Crafter yet.
    Java1_18,
    /// Java 1.21.0–1.21.1 (Tricky Trials): Copper Bulbs (0-GT), 1.21 Auto-Crafters, Wind Charges (wireless redstone toggling); Ender Pearls do NOT load chunks yet.
    Java1_21,
    /// Java 1.21.2–1.21.8 (Bundles / Garden Awakens / Spring to Life / Chase the Skies): Ender Pearl chunk loading (1.21.2+), Test Blocks (1.21.5), Copper Bulb, Crafter, Wind Charge.
    Java1_21_4,
    /// Java 1.21.2+ Redstone & Minecart Experiments: Orientation-relative wire update order + high-speed Minecart Improvements (`minecartMaxSpeed`).
    Java1_21Exp,
    /// Java 1.21.9–26.1 ("The Copper Age" / "Tiny Takeover", Latest 2026): Shelf (3-bit binary comparator 0..7), Copper Golem sorting, Copper Chest, Note Block Trumpet on Copper, Ender Pearl chunk loading.
    Java26_1,
    /// Minecraft Bedrock Edition 1.21+: NO QC, NO sticky piston 1-tick block spitting, movable tile entities,
    /// Glass allows downward dust, dust redirects into pistons, honey conductive, copper bulb cuts wire, random piston order!
    Bedrock1_21,
}

impl Default for MinecraftVersion {
    fn default() -> Self {
        MinecraftVersion::Java1_21_4
    }
}

impl MinecraftVersion {
    pub const ALL: [MinecraftVersion; 12] = [
        MinecraftVersion::JavaBeta1_7,
        MinecraftVersion::Java1_5,
        MinecraftVersion::Java1_8,
        MinecraftVersion::Java1_11,
        MinecraftVersion::Java1_13,
        MinecraftVersion::Java1_16,
        MinecraftVersion::Java1_18,
        MinecraftVersion::Java1_21,
        MinecraftVersion::Java1_21_4,
        MinecraftVersion::Java1_21Exp,
        MinecraftVersion::Java26_1,
        MinecraftVersion::Bedrock1_21,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            MinecraftVersion::JavaBeta1_7 => "java_beta_1_7",
            MinecraftVersion::Java1_5 => "java_1_5",
            MinecraftVersion::Java1_8 => "java_1_8",
            MinecraftVersion::Java1_11 => "java_1_11",
            MinecraftVersion::Java1_13 => "java_1_13",
            MinecraftVersion::Java1_16 => "java_1_16",
            MinecraftVersion::Java1_18 => "java_1_18",
            MinecraftVersion::Java1_21 => "java_1_21",
            MinecraftVersion::Java1_21_4 => "java_1_21_4",
            MinecraftVersion::Java1_21Exp => "java_1_21_exp",
            MinecraftVersion::Java26_1 => "java_26_1",
            MinecraftVersion::Bedrock1_21 => "bedrock_1_21",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            MinecraftVersion::JavaBeta1_7 => "Java Beta 1.7.3",
            MinecraftVersion::Java1_5 => "Java 1.5–1.7",
            MinecraftVersion::Java1_8 => "Java 1.8–1.10",
            MinecraftVersion::Java1_11 => "Java 1.11–1.12",
            MinecraftVersion::Java1_13 => "Java 1.13–1.15",
            MinecraftVersion::Java1_16 => "Java 1.16–1.17",
            MinecraftVersion::Java1_18 => "Java 1.18–1.20",
            MinecraftVersion::Java1_21 => "Java 1.21.0–1.21.1",
            MinecraftVersion::Java1_21_4 => "Java 1.21.2–1.21.8",
            MinecraftVersion::Java1_21Exp => "Java 1.21.2+ Experiments",
            MinecraftVersion::Java26_1 => "Java 1.21.9–26.1 (Latest)",
            MinecraftVersion::Bedrock1_21 => "Bedrock 1.21+",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().replace(['-', '.'], "_").as_str() {
            "java_beta_1_7" | "beta_1_7_3" | "beta_1_7" | "b1_7_3" | "beta" => {
                Some(MinecraftVersion::JavaBeta1_7)
            }
            "java_1_5" | "1_5" | "1_6" | "1_7" | "1_7_10" | "java_1_7" => {
                Some(MinecraftVersion::Java1_5)
            }
            "java_1_8" | "1_8" | "1_8_9" | "1_9" | "1_10" => Some(MinecraftVersion::Java1_8),
            "java_1_11" | "1_11" | "1_12" | "1_12_2" | "java_1_12" => {
                Some(MinecraftVersion::Java1_11)
            }
            "java_1_13" | "1_13" | "1_14" | "1_14_4" | "1_15" | "1_15_2" | "java_1_14"
            | "java_1_15" => Some(MinecraftVersion::Java1_13),
            "java_1_16" | "1_16" | "1_16_5" | "1_17" | "1_17_1" | "java_1_17" => {
                Some(MinecraftVersion::Java1_16)
            }
            "java_1_18" | "1_18" | "1_18_2" | "1_19" | "1_19_4" | "1_20" | "1_20_4"
            | "java_1_19" | "java_1_20" => Some(MinecraftVersion::Java1_18),
            "java_1_21" | "1_21" | "1_21_0" | "1_21_1" | "java_1_21_1" => {
                Some(MinecraftVersion::Java1_21)
            }
            "java_1_21_4" | "1_21_2" | "1_21_3" | "1_21_4" | "1_21_5" | "1_21_6" | "1_21_7"
            | "1_21_8" | "java_1_21_2" | "java_1_21_5" | "java_1_21_6" => {
                Some(MinecraftVersion::Java1_21_4)
            }
            "java_1_21_exp" | "java_1_21_experimental" | "experimental" | "redstone_experiments" => {
                Some(MinecraftVersion::Java1_21Exp)
            }
            "java_26_1" | "26_1" | "26_2" | "java_26" | "1_21_9" | "1_21_10" | "1_21_11"
            | "java_1_21_9" | "java_1_21_11" | "copper_age" | "tiny_takeover" | "java"
            | "latest" => Some(MinecraftVersion::Java26_1),
            "bedrock_1_21" | "bedrock" | "mcbe" | "pe" | "be" => {
                Some(MinecraftVersion::Bedrock1_21)
            }
            _ => None,
        }
    }

    pub const fn is_bedrock(self) -> bool {
        matches!(self, MinecraftVersion::Bedrock1_21)
    }

    /// Since 1.17 a mob looks for a new goal only every second tick. (1.17 is filed under `Java1_16` here, so
    /// the rule starts at `Java1_18`.)
    pub const fn goals_every_second_tick(self) -> bool {
        matches!(
            self,
            MinecraftVersion::Java1_18
                | MinecraftVersion::Java1_21
                | MinecraftVersion::Java1_21_4
                | MinecraftVersion::Java1_21Exp
                | MinecraftVersion::Java26_1
        )
    }

    /// How far above the bottom of its cell a falling block starts. It is 0.98 tall, and from 1.11 to 1.17 the game put
    /// it in the middle. (Recorded on 1.8.9, 1.12.2, 1.16.5 and 1.20.4; 1.17 is filed under `Java1_16`.)
    pub const fn falling_block_lift(self) -> f64 {
        match self {
            MinecraftVersion::Java1_11 | MinecraftVersion::Java1_13 | MinecraftVersion::Java1_16 => 0.01,
            _ => 0.0,
        }
    }

    /// From 12 blocks a pet teleports to its owner at once. In older versions it did so only if it found no way.
    /// (Recorded on 1.8.9, 1.12.2 and 1.16.5; nothing in between.)
    pub const fn pets_walk_from_afar(self) -> bool {
        matches!(
            self,
            MinecraftVersion::JavaBeta1_7 | MinecraftVersion::Java1_5 | MinecraftVersion::Java1_8 | MinecraftVersion::Java1_11
        )
    }

    /// How far something must reach into the cell of a pressure plate to press it. Recorded on 1.21.4; the value for
    /// older versions is from memory of their code and not recorded.
    pub const fn plate_inset(self) -> f64 {
        match self {
            MinecraftVersion::Java1_21 | MinecraftVersion::Java1_21_4 | MinecraftVersion::Java1_21Exp | MinecraftVersion::Java26_1 => 0.0625,
            _ => 0.125,
        }
    }

    pub const fn rules(self) -> VersionRules {
        match self {
            MinecraftVersion::JavaBeta1_7 => VersionRules {
                version: self,
                quasi_connectivity: true,
                sticky_piston_spit: true,
                movable_tile_entities: false,
                transparent_blocks_downward_dust: true,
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
                piston_travel_gt: 3,
                bedrock_random_order: false,
                water_light_opacity: 3,
                hostile_spawn_block_light_limit: 7,
                ender_pearl_loads_chunks: false,
                nether_portal_loads_chunks: false,
                minecart_speed_experiment: false,
                has_comparators: false,
                has_hoppers_droppers: false,
                has_redstone_block: false,
                has_slime: false,
                has_observers: false,
                has_honey: false,
                has_target: false,
                has_respawn_anchor: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: false,
                has_wind_charge: false,
                has_shelf_and_copper_golem: false,
                has_chest_boat: false,
                has_wallstone_pillar: false,
                waterloggable_rails: false,
                has_pale_garden: false,
                has_beacon: false,
                has_conduit: false,
                has_big_dripleaf: false,
                has_trial_spawner: false,
                has_furnace_minecart: true,
                sculk_catalyst_radius: 8,
                hopper_minecart_cooldown: 0,
                torch_burnout_recovery_gt: 160,
                lightning_rod_radius: 0,
                zero_tick_crop_growth: true,
                tnt_explosion_drop_decay: true, // Pre-1.14 Java: TNT explosions decayed drops by 1/power!
                villager_cure_discount_stacks: false,
                min_world_y: 0,
                charged_creeper_multi_head: false,
                brush_armadillo_durability: 16,
                zombified_piglin_angry_xp_drop: false,
                foal_stats_bounded_by_parents: false,
                has_sniffer: false,
                has_underwater_tnt: false,
                has_lingering_potion: false,
                has_evoker_and_totem: false,
                totem_grants_fire_resistance: false,
                has_bees: false,
                has_goat_horns: false,
                bedrock_potion_cauldron: false,
                bedrock_iron_golem_rules: false,
                has_chiseled_bookshelf: false,
                has_pufferfish: false,
                has_spectral_arrows: false,
                has_note_block_mob_heads: false,
                has_open_water_fishing: false,
                bedrock_impaling_wet: false,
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
                piston_travel_gt: 3,
                bedrock_random_order: false,
                water_light_opacity: 3,
                hostile_spawn_block_light_limit: 7,
                ender_pearl_loads_chunks: false,
                nether_portal_loads_chunks: false,
                minecart_speed_experiment: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: false,
                has_observers: false,
                has_honey: false,
                has_target: false,
                has_respawn_anchor: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: false,
                has_wind_charge: false,
                has_shelf_and_copper_golem: false,
                has_chest_boat: false,
                has_wallstone_pillar: false,
                waterloggable_rails: false,
                has_pale_garden: false,
                has_beacon: true,
                has_conduit: false,
                has_big_dripleaf: false,
                has_trial_spawner: false,
                has_furnace_minecart: true,
                sculk_catalyst_radius: 8,
                hopper_minecart_cooldown: 0,
                torch_burnout_recovery_gt: 160,
                lightning_rod_radius: 0,
                zero_tick_crop_growth: true,
                tnt_explosion_drop_decay: true,
                villager_cure_discount_stacks: false,
                min_world_y: 0,
                charged_creeper_multi_head: false,
                brush_armadillo_durability: 16,
                zombified_piglin_angry_xp_drop: false,
                foal_stats_bounded_by_parents: false,
                has_sniffer: false,
                has_underwater_tnt: false,
                has_lingering_potion: false,
                has_evoker_and_totem: false,
                totem_grants_fire_resistance: false,
                has_bees: false,
                has_goat_horns: false,
                bedrock_potion_cauldron: false,
                bedrock_iron_golem_rules: false,
                has_chiseled_bookshelf: false,
                has_pufferfish: false,
                has_spectral_arrows: false,
                has_note_block_mob_heads: false,
                has_open_water_fishing: false,
                bedrock_impaling_wet: false,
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
                piston_travel_gt: 3,
                bedrock_random_order: false,
                water_light_opacity: 3,
                hostile_spawn_block_light_limit: 7,
                ender_pearl_loads_chunks: false,
                nether_portal_loads_chunks: false,
                minecart_speed_experiment: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: false,
                has_honey: false,
                has_target: false,
                has_respawn_anchor: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: false,
                has_wind_charge: false,
                has_shelf_and_copper_golem: false,
                has_chest_boat: false,
                has_wallstone_pillar: false,
                waterloggable_rails: false,
                has_pale_garden: false,
                has_beacon: true,
                has_conduit: false,
                has_big_dripleaf: false,
                has_trial_spawner: false,
                has_furnace_minecart: true,
                sculk_catalyst_radius: 8,
                hopper_minecart_cooldown: 0,
                torch_burnout_recovery_gt: 160,
                lightning_rod_radius: 0,
                zero_tick_crop_growth: true,
                tnt_explosion_drop_decay: true,
                villager_cure_discount_stacks: false,
                min_world_y: 0,
                charged_creeper_multi_head: false,
                brush_armadillo_durability: 16,
                zombified_piglin_angry_xp_drop: false,
                foal_stats_bounded_by_parents: false,
                has_sniffer: false,
                has_underwater_tnt: false,
                has_lingering_potion: false,
                has_evoker_and_totem: false,
                totem_grants_fire_resistance: false,
                has_bees: false,
                has_goat_horns: false,
                bedrock_potion_cauldron: false,
                bedrock_iron_golem_rules: false,
                has_chiseled_bookshelf: false,
                has_pufferfish: false,
                has_spectral_arrows: false,
                has_note_block_mob_heads: false,
                has_open_water_fishing: false,
                bedrock_impaling_wet: false,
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
                comparator_through_solid_override_15: true,
                comparator_side_redstone_block: true,
                trapdoor_breaks_when_pushed: false,
                movable_noteblock: false,
                glass_supports_dust: false,
                dust_climb_transparent_bends: false,
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: false,
                piston_travel_gt: 3,
                bedrock_random_order: false,
                water_light_opacity: 3,
                hostile_spawn_block_light_limit: 7,
                ender_pearl_loads_chunks: false,
                nether_portal_loads_chunks: false,
                minecart_speed_experiment: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: false,
                has_target: false,
                has_respawn_anchor: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: false,
                has_wind_charge: false,
                has_shelf_and_copper_golem: false,
                has_chest_boat: false,
                has_wallstone_pillar: false,
                waterloggable_rails: false,
                has_pale_garden: false,
                has_beacon: true,
                has_conduit: false,
                has_big_dripleaf: false,
                has_trial_spawner: false,
                has_furnace_minecart: true,
                sculk_catalyst_radius: 8,
                hopper_minecart_cooldown: 0,
                torch_burnout_recovery_gt: 160,
                lightning_rod_radius: 0,
                zero_tick_crop_growth: true,
                tnt_explosion_drop_decay: true,
                villager_cure_discount_stacks: false,
                min_world_y: 0,
                charged_creeper_multi_head: false,
                brush_armadillo_durability: 16,
                zombified_piglin_angry_xp_drop: false,
                foal_stats_bounded_by_parents: false,
                has_sniffer: false,
                has_underwater_tnt: false,
                has_lingering_potion: true,
                has_evoker_and_totem: true,
                totem_grants_fire_resistance: false,
                has_bees: false,
                has_goat_horns: false,
                bedrock_potion_cauldron: false,
                bedrock_iron_golem_rules: false,
                has_chiseled_bookshelf: false,
                has_pufferfish: false,
                has_spectral_arrows: true,
                has_note_block_mob_heads: false,
                has_open_water_fishing: false,
                bedrock_impaling_wet: false,
            },
            MinecraftVersion::Java1_13 => VersionRules {
                version: self,
                quasi_connectivity: true,
                sticky_piston_spit: true,
                movable_tile_entities: false,
                transparent_blocks_downward_dust: true,
                dust_redirects_into_pistons: false,
                dust_dot_toggle: false,
                repeater_locking: true,
                comparator_through_solid_override_15: true,
                comparator_side_redstone_block: true,
                trapdoor_breaks_when_pushed: false,
                movable_noteblock: true,   // 1.13+
                glass_supports_dust: true, // 1.14+
                dust_climb_transparent_bends: false, // pre-1.16!
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: false,
                piston_travel_gt: 3,
                bedrock_random_order: false,
                water_light_opacity: 1, // 1.13 Update Aquatic: 3 -> 1!
                hostile_spawn_block_light_limit: 7,
                ender_pearl_loads_chunks: false,
                nether_portal_loads_chunks: true, // 1.14+ Nether Portal 300-GT chunk loader!
                minecart_speed_experiment: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: true, // 1.15+
                has_target: false,
                has_respawn_anchor: false,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: true, // 1.13+
                has_wind_charge: false,
                has_shelf_and_copper_golem: false,
                has_chest_boat: false,
                has_wallstone_pillar: false,
                waterloggable_rails: false,
                has_pale_garden: false,
                has_beacon: true,
                has_conduit: true, // 1.13+ Update Aquatic!
                has_big_dripleaf: false,
                has_trial_spawner: false,
                has_furnace_minecart: true,
                sculk_catalyst_radius: 8,
                hopper_minecart_cooldown: 0,
                torch_burnout_recovery_gt: 160,
                lightning_rod_radius: 0,
                zero_tick_crop_growth: true,
                tnt_explosion_drop_decay: true, // Java 1.13 pre-1.14 TNT drop decay!
                villager_cure_discount_stacks: true,
                min_world_y: 0,
                charged_creeper_multi_head: false,
                brush_armadillo_durability: 16,
                zombified_piglin_angry_xp_drop: false,
                foal_stats_bounded_by_parents: false,
                has_sniffer: false,
                has_underwater_tnt: false,
                has_lingering_potion: true,
                has_evoker_and_totem: true,
                totem_grants_fire_resistance: false,
                has_bees: true,
                has_goat_horns: false,
                bedrock_potion_cauldron: false,
                bedrock_iron_golem_rules: false,
                has_chiseled_bookshelf: false,
                has_pufferfish: true,
                has_spectral_arrows: true,
                has_note_block_mob_heads: false,
                has_open_water_fishing: false,
                bedrock_impaling_wet: false,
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
                comparator_through_solid_override_15: true,
                comparator_side_redstone_block: true,
                trapdoor_breaks_when_pushed: false,
                movable_noteblock: true,
                glass_supports_dust: true,
                dust_climb_transparent_bends: true,
                honey_is_conductor: false,
                copper_bulb_cuts_wire: false,
                soft_inversion_piston_torch: false,
                experimental_wire_order: false,
                piston_travel_gt: 3,
                bedrock_random_order: false,
                water_light_opacity: 1,
                hostile_spawn_block_light_limit: 7, // Pre-1.18: hostile mobs still spawn at block_light <= 7!
                ender_pearl_loads_chunks: false,
                nether_portal_loads_chunks: true,
                minecart_speed_experiment: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: true,
                has_target: true,
                has_respawn_anchor: true,
                has_sculk: false,
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: true,
                has_wind_charge: false,
                has_shelf_and_copper_golem: false,
                has_chest_boat: false,
                has_wallstone_pillar: true, // 1.16+ gapless vertical wallstone pillars!
                waterloggable_rails: false, // Pre-1.17: water broke rails instead of waterlogging!
                has_pale_garden: false,
                has_beacon: true,
                has_conduit: true,
                has_big_dripleaf: true, // 1.17 Caves & Cliffs Pt 1!
                has_trial_spawner: false,
                has_furnace_minecart: true,
                sculk_catalyst_radius: 8,
                hopper_minecart_cooldown: 0,
                torch_burnout_recovery_gt: 160,
                lightning_rod_radius: 128, // Java 1.17+ (1.16–1.17 bucket): 128-block radius!
                zero_tick_crop_growth: false, // Patched in Java 1.16 (20w12a)!
                tnt_explosion_drop_decay: false, // Java 1.14+: TNT drops 100% of destroyed blocks!
                villager_cure_discount_stacks: true, // Pre-1.20.2 MC-181190: up to 5 stacked curing discounts!
                min_world_y: 0, // Pre-1.18 world void at y < 0!
                charged_creeper_multi_head: false,
                brush_armadillo_durability: 16,
                zombified_piglin_angry_xp_drop: true,
                foal_stats_bounded_by_parents: false,
                has_sniffer: false,
                has_underwater_tnt: false,
                has_lingering_potion: true,
                has_evoker_and_totem: true,
                totem_grants_fire_resistance: true,
                has_bees: true,
                has_goat_horns: false,
                bedrock_potion_cauldron: false,
                bedrock_iron_golem_rules: false,
                has_chiseled_bookshelf: false,
                has_pufferfish: true,
                has_spectral_arrows: true,
                has_note_block_mob_heads: false,
                has_open_water_fishing: true,
                bedrock_impaling_wet: false,
            },
            MinecraftVersion::Java1_18 => VersionRules {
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
                experimental_wire_order: false,
                piston_travel_gt: 3,
                bedrock_random_order: false,
                water_light_opacity: 1,
                hostile_spawn_block_light_limit: 0, // 1.18+ Caves & Cliffs Pt 2: hostile spawns require block_light == 0!
                ender_pearl_loads_chunks: false,
                nether_portal_loads_chunks: true,
                minecart_speed_experiment: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: true,
                has_target: true,
                has_respawn_anchor: true,
                has_sculk: true, // 1.19–1.20
                has_copper_bulb: false,
                has_crafter: false,
                has_bubble_columns: true,
                has_wind_charge: false,
                has_shelf_and_copper_golem: false,
                has_chest_boat: true, // 1.19+ Chest Boat!
                has_wallstone_pillar: true,
                waterloggable_rails: true, // 1.17+ waterloggable rails!
                has_pale_garden: false,
                has_beacon: true,
                has_conduit: true,
                has_big_dripleaf: true,
                has_trial_spawner: false,
                has_furnace_minecart: true,
                sculk_catalyst_radius: 8,
                hopper_minecart_cooldown: 0,
                torch_burnout_recovery_gt: 160,
                lightning_rod_radius: 128,
                zero_tick_crop_growth: false,
                tnt_explosion_drop_decay: false,
                villager_cure_discount_stacks: true, // Pre-1.20.2 (1.18–1.20.1) MC-181190: stacked curing discounts!
                min_world_y: -64, // 1.18+ Caves & Cliffs Pt 2 world floor!
                charged_creeper_multi_head: false,
                brush_armadillo_durability: 16,
                zombified_piglin_angry_xp_drop: true,
                foal_stats_bounded_by_parents: true,
                has_sniffer: false,
                has_underwater_tnt: false,
                has_lingering_potion: true,
                has_evoker_and_totem: true,
                totem_grants_fire_resistance: true,
                has_bees: true,
                has_goat_horns: true,
                bedrock_potion_cauldron: false,
                bedrock_iron_golem_rules: false,
                has_chiseled_bookshelf: true,
                has_pufferfish: true,
                has_spectral_arrows: true,
                has_note_block_mob_heads: true,
                has_open_water_fishing: true,
                bedrock_impaling_wet: false,
            },
            MinecraftVersion::Java1_21
            | MinecraftVersion::Java1_21_4
            | MinecraftVersion::Java1_21Exp
            | MinecraftVersion::Java26_1 => VersionRules {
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
                water_light_opacity: 1,
                hostile_spawn_block_light_limit: 0,
                ender_pearl_loads_chunks: !matches!(self, MinecraftVersion::Java1_21),
                nether_portal_loads_chunks: true,
                minecart_speed_experiment: matches!(self, MinecraftVersion::Java1_21Exp),
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: true,
                has_target: true,
                has_respawn_anchor: true,
                has_sculk: true,
                has_copper_bulb: true,
                has_crafter: true,
                has_bubble_columns: true,
                has_wind_charge: true,
                has_shelf_and_copper_golem: matches!(self, MinecraftVersion::Java26_1),
                has_chest_boat: true,
                has_wallstone_pillar: true,
                waterloggable_rails: true,
                has_pale_garden: !matches!(self, MinecraftVersion::Java1_21),
                has_beacon: true,
                has_conduit: true,
                has_big_dripleaf: true,
                has_trial_spawner: true, // 1.21 Tricky Trials!
                has_furnace_minecart: true,
                sculk_catalyst_radius: 8,
                hopper_minecart_cooldown: 0,
                torch_burnout_recovery_gt: 160,
                lightning_rod_radius: 128,
                zero_tick_crop_growth: false,
                tnt_explosion_drop_decay: false,
                villager_cure_discount_stacks: false, // Java 1.20.2+ (MC-181190 fix): curing discount capped at 1 cure!
                min_world_y: -64,
                charged_creeper_multi_head: false,
                brush_armadillo_durability: 16,
                zombified_piglin_angry_xp_drop: !matches!(self, MinecraftVersion::Java26_1), // Java 1.16–1.21.4: angry ZP environmental deaths drop XP & gold_ingot; Java 26.1 (25w02a): requires direct player hit!
                foal_stats_bounded_by_parents: true,
                has_sniffer: true,
                has_underwater_tnt: false,
                has_lingering_potion: true,
                has_evoker_and_totem: true,
                totem_grants_fire_resistance: true,
                has_bees: true,
                has_goat_horns: true,
                bedrock_potion_cauldron: false,
                bedrock_iron_golem_rules: false,
                has_chiseled_bookshelf: true,
                has_pufferfish: true,
                has_spectral_arrows: true,
                has_note_block_mob_heads: true,
                has_open_water_fishing: true,
                bedrock_impaling_wet: false,
            },
            MinecraftVersion::Bedrock1_21 => VersionRules {
                version: self,
                quasi_connectivity: false,
                sticky_piston_spit: false,
                movable_tile_entities: true,
                transparent_blocks_downward_dust: false,
                dust_redirects_into_pistons: true,
                dust_dot_toggle: false,
                repeater_locking: true,
                comparator_through_solid_override_15: false,
                comparator_side_redstone_block: false,
                trapdoor_breaks_when_pushed: false,
                movable_noteblock: true,
                glass_supports_dust: true,
                dust_climb_transparent_bends: true,
                honey_is_conductor: true,
                copper_bulb_cuts_wire: true,
                soft_inversion_piston_torch: true,
                experimental_wire_order: false,
                piston_travel_gt: 4,
                bedrock_random_order: true,
                water_light_opacity: 1,
                hostile_spawn_block_light_limit: 0,
                ender_pearl_loads_chunks: false,
                nether_portal_loads_chunks: false,
                minecart_speed_experiment: false,
                has_comparators: true,
                has_hoppers_droppers: true,
                has_redstone_block: true,
                has_slime: true,
                has_observers: true,
                has_honey: true,
                has_target: true,
                has_respawn_anchor: true,
                has_sculk: true,
                has_copper_bulb: true,
                has_crafter: true,
                has_bubble_columns: true,
                has_wind_charge: true,
                has_shelf_and_copper_golem: false,
                has_chest_boat: true,
                has_wallstone_pillar: true,
                waterloggable_rails: true,
                has_pale_garden: true,
                has_beacon: true,
                has_conduit: true,
                has_big_dripleaf: true,
                has_trial_spawner: true,
                has_furnace_minecart: false, // Java-only!
                sculk_catalyst_radius: 10,   // Bedrock 10-block capture radius vs Java 8-block!
                hopper_minecart_cooldown: 1, // Bedrock 2-GT (10 items/s) vs Java 1-GT (20 items/s)!
                torch_burnout_recovery_gt: 80, // Bedrock torch burnout recovers in 80 GT (Java = 160 GT)!
                lightning_rod_radius: 64,        // Bedrock 64-block lightning rod redirection vs Java 128-block!
                zero_tick_crop_growth: false,
                tnt_explosion_drop_decay: false, // Bedrock 1.21+: TNT drops 100% of destroyed blocks!
                villager_cure_discount_stacks: false,
                min_world_y: -64,
                charged_creeper_multi_head: true,  // Bedrock 1.21+: single Charged Creeper drops heads for ALL killed eligible mobs!
                brush_armadillo_durability: 13,    // Bedrock 1.21+: Brushing Armadillo costs 13 durability (Java = 16)!
                zombified_piglin_angry_xp_drop: true,
                foal_stats_bounded_by_parents: false,
                has_sniffer: true,
                has_underwater_tnt: true, // Bedrock Education/Chemistry `underwater_tnt` destroys submerged blocks without Sand!
                has_lingering_potion: true,
                has_evoker_and_totem: true,
                totem_grants_fire_resistance: true,
                has_bees: true,
                has_goat_horns: true,
                bedrock_potion_cauldron: true,  // Bedrock-exclusive Potion Cauldrons & 16/32/64 tipped arrow dipping!
                bedrock_iron_golem_rules: true, // Bedrock: >=10 villagers, >=20 beds, >=75% worked (no Java 3-villager panic shortcut)!
                has_chiseled_bookshelf: true,
                has_pufferfish: true,
                has_spectral_arrows: false,  // Spectral Arrows (Glowing) are Java-exclusive!
                has_note_block_mob_heads: true,
                has_open_water_fishing: false,
                bedrock_impaling_wet: true,  // Bedrock Impaling boosts damage vs ANY wet/rain-exposed mob!
            },
        }
    }
}

impl fmt::Display for MinecraftVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parameterized vanilla rule table driving mechanics, simulation, lighting, spawning, DRC, and formal verification.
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
    /// True in Java 1.13+ & Bedrock; FALSE in Java Beta 1.7.3 – 1.12.2 (NoteBlock was a TileEntity!).
    pub movable_noteblock: bool,
    /// True in Java 1.14+ & Bedrock; FALSE in Java Beta 1.7.3 – 1.12.2 (dust popped off Glass).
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
    /// Water vertical/horizontal light attenuation: 3 in Java pre-1.13, 1 in Java 1.13+ & Bedrock.
    pub water_light_opacity: u8,
    /// Maximum block_light allowing Overworld hostile mob spawns: 7 in pre-1.18, 0 in Java 1.18+ & Bedrock 1.21.
    pub hostile_spawn_block_light_limit: u8,
    /// True in Java 1.21.2+: thrown Ender Pearls keep a 3×3 chunk-loading ticket around the pearl!
    pub ender_pearl_loads_chunks: bool,
    /// True in Java 1.14–26.1: entity crossing a Nether Portal keeps a 3×3 chunk ticket loaded for 300 GT (15s)!
    pub nether_portal_loads_chunks: bool,
    /// True in Java 1.21.2+ Minecart Improvements experiment (higher max velocity & smooth curves).
    pub minecart_speed_experiment: bool,
    pub has_comparators: bool,
    pub has_hoppers_droppers: bool,
    pub has_redstone_block: bool,
    pub has_slime: bool,
    pub has_observers: bool,
    pub has_honey: bool,
    pub has_target: bool,
    /// True in Java 1.16+ & Bedrock 1.21: Respawn Anchor charging & Overworld/End explosion!
    pub has_respawn_anchor: bool,
    pub has_sculk: bool,
    pub has_copper_bulb: bool,
    pub has_crafter: bool,
    pub has_bubble_columns: bool,
    /// True in 1.21+: Wind Charges wirelessly toggle Doors, Trapdoors, Fence Gates, Buttons, Levers & Copper Bulbs!
    pub has_wind_charge: bool,
    /// True in Java 1.21.9–26.1 ("The Copper Age" / "Tiny Takeover"): Shelf 3-bit binary comparator (0..7) + Copper Golem sorting + Copper Chest!
    pub has_shelf_and_copper_golem: bool,
    /// True in Java 1.19+ & Bedrock: Boats with Chests (27 slots, 1.375 wide -> 4-hopper unloader)!
    pub has_chest_boat: bool,
    /// True in Java 1.16+ & Bedrock: gapless vertical `*_wall` pillar instant 0-GT state propagation.
    pub has_wallstone_pillar: bool,
    /// True in Java 1.17+ (1.18+ bucket) & Bedrock: rails can be waterlogged instead of breaking in water.
    pub waterloggable_rails: bool,
    /// True in Java 1.21.4+ ("The Garden Awakens") & Bedrock 1.21+: Creaking Heart, Pale Oak & Creaking mob.
    pub has_pale_garden: bool,
    /// True in Java 1.4.2+ (`Java1_5+`) & Bedrock 1.21+: Beacon pyramids (1–4 layers) & sky-beam aura.
    pub has_beacon: bool,
    /// True in Java 1.13+ & Bedrock 1.21+: Conduit 3x3x3 water + 16–42 prismarine frame aura & hostile attack.
    pub has_conduit: bool,
    /// True in Java 1.17+ (`Java1_16+`) & Bedrock 1.21+: Big Dripleaf tilt state machine & redstone lock.
    pub has_big_dripleaf: bool,
    /// True in Java 1.21+ & Bedrock 1.21+: Trial Spawner & Vault state machines.
    pub has_trial_spawner: bool,
    /// True on Java Edition; FALSE on Bedrock (Furnace Minecart is Java-only!).
    pub has_furnace_minecart: bool,
    /// Sculk Catalyst XP capture radius in blocks (8 on Java, 10 on Bedrock).
    pub sculk_catalyst_radius: u8,
    /// Hopper Minecart container suction cooldown in GT (0 = 1/GT Java 20 ips, 1 = 2/GT Bedrock 10 ips).
    pub hopper_minecart_cooldown: u8,
    /// Torch burnout recovery cooldown in game ticks (160 GT Java, 80 GT Bedrock).
    pub torch_burnout_recovery_gt: u64,
    /// Lightning Rod sky-exposed redirection radius in blocks (`128` Java 1.17+, `64` Bedrock, `0` pre-1.17).
    pub lightning_rod_radius: i32,
    /// Pre-1.16 Java 0-tick forced plant growth (`MC-113809`, patched in 20w12a / Java 1.16 and absent on Bedrock).
    pub zero_tick_crop_growth: bool,
    /// Pre-1.14 Java TNT explosion drop decay (`1 / power`); FALSE in Java 1.14+ (`Java1_16+`) & Bedrock 1.21+ (100% block drops!).
    pub tnt_explosion_drop_decay: bool,
    /// Pre-1.20.2 Java (`MC-181190`): Villager zombie-curing gossip discounts stack up to 5×; FALSE in Java 1.20.2+ (`Java1_21+`) & Bedrock (capped at 1 cure).
    pub villager_cure_discount_stacks: bool,
    /// Minimum world Y before void (`0` pre-1.18, `-64` in 1.18+ & Bedrock).
    pub min_world_y: i32,
    /// True on Bedrock 1.21+ (a single Charged Creeper blast drops heads for ALL killed eligible mobs); FALSE on Java (at most 1 head per Charged Creeper).
    pub charged_creeper_multi_head: bool,
    /// Brush durability consumed per Armadillo scute (`16` Java 1.20.5+, `13` Bedrock 1.21+).
    pub brush_armadillo_durability: u8,
    /// True in Java 1.16–1.21.4 & Bedrock 1.21 (angry Zombified Piglin environmental deaths still grant XP & rare gold loot);
    /// FALSE in Java 26.1 / 1.21.5+ (`25w02a` AFK Gold Farm nerf).
    pub zombified_piglin_angry_xp_drop: bool,
    /// 1.19.4+: a foal's health, jump and speed centre on its parents and can beat both. Before that, and on
    /// Bedrock, they are the average of both parents and a random wild horse.
    pub foal_stats_bounded_by_parents: bool,
    /// True in Java 1.20+/1.21+ & Bedrock 1.21: Sniffer digging (`torchflower_seeds`/`pitcher_pod`).
    pub has_sniffer: bool,
    /// True on Bedrock 1.21: `underwater_tnt` explodes underwater destroying blocks without Sand capping.
    pub has_underwater_tnt: bool,
    /// True in Java 1.9/1.11+ & Bedrock 1.21: Lingering Potions, Dragon Breath `AreaEffectCloud` & status-Creeper clouds.
    pub has_lingering_potion: bool,
    /// True in Java 1.11+ & Bedrock 1.21: Evoker Fangs/Vex/Wololo & Totem of Undying resurrection.
    pub has_evoker_and_totem: bool,
    /// True in Java 1.16+ & Bedrock 1.21: Totem of Undying grants Fire Resistance I (800 GT) in addition to Regen II & Absorption II.
    pub totem_grants_fire_resistance: bool,
    /// True in Java 1.15 (`Java1_13+`) & Bedrock 1.21: Bees, nectar crop growth & campfire beehive pacification.
    pub has_bees: bool,
    /// True in Java 1.19 (`Java1_18+`) & Bedrock 1.21: Goat ramming & `#snaps_goat_horn` drops.
    pub has_goat_horns: bool,
    /// True ONLY on Bedrock 1.21: Potion storage inside cauldrons, cross-potion fizz evaporation & 16/32/64 tipped arrow dipping!
    pub bedrock_potion_cauldron: bool,
    /// True ONLY on Bedrock 1.21: Iron Golems require >=10 villagers, >=20 valid beds, >=75% worked (no Java 3-villager panic shortcut).
    pub bedrock_iron_golem_rules: bool,
    /// True in Java 1.20 (`Java1_18+`) & Bedrock 1.21: Chiseled Bookshelf slot-indexed `1..=6` comparator readout.
    pub has_chiseled_bookshelf: bool,
    /// True in Java 1.13+ & Bedrock 1.21: Pufferfish 3-stage proximity hitbox expansion & sting.
    pub has_pufferfish: bool,
    /// True in Java 1.9/1.11–26.1; FALSE on pre-1.9 Java AND Bedrock (Spectral Arrows apply Glowing only on Java!).
    pub has_spectral_arrows: bool,
    /// Java 1.19.3+ and Bedrock: a mob head on top of a note block plays that mob's sound. Before that the head just mutes the block.
    pub has_note_block_mob_heads: bool,
    /// Java 1.16+: fishing treasure needs 5x4x5 open water. Older Java and Bedrock give treasure in any water.
    pub has_open_water_fishing: bool,
    /// True ONLY on Bedrock 1.21: Trident Impaling applies bonus damage to ANY mob in water or rain (Java = aquatic mobs only!).
    pub bedrock_impaling_wet: bool,
}
